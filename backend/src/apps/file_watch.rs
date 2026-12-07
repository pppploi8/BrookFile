use crate::apps::hub::AppHub;
use crate::apps::manifest::FileHookDecl;
use crate::apps::registry::{self, AppRecord};
use notify::event::{ModifyKind, RenameMode};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

struct WatchMessage {
    user_id: String,
    event: Event,
}

#[derive(Clone, Debug)]
struct Change {
    path: PathBuf,
    old_path: Option<PathBuf>,
    op: String,
    is_dir: bool,
}

struct AppTarget {
    app_id: String,
    hooks: Vec<FileHookDecl>,
    bindings: HashMap<String, PathBuf>,
}

/// 监听所有用户根目录，把文件变化转发给启用了 file_hooks 的应用。
pub fn start(hub: Arc<AppHub>) {
    std::thread::spawn(move || run(hub));
}

fn run(hub: Arc<AppHub>) {
    let (tx, rx) = mpsc::channel::<WatchMessage>();
    let mut watchers: HashMap<String, (PathBuf, RecommendedWatcher)> = HashMap::new();
    let mut last_sync = Instant::now() - Duration::from_secs(10);

    loop {
        if last_sync.elapsed() >= Duration::from_secs(1) {
            sync_watchers(&hub, &tx, &mut watchers);
            last_sync = Instant::now();
        }

        let first = match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(message) => message,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        let mut messages = vec![first];
        let deadline = Instant::now() + Duration::from_millis(500);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            match rx.recv_timeout(remaining) {
                Ok(message) => messages.push(message),
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        dispatch(&hub, messages);
    }
}

fn sync_watchers(hub: &AppHub, tx: &mpsc::Sender<WatchMessage>, watchers: &mut HashMap<String, (PathBuf, RecommendedWatcher)>) {
    let users = match hub.models.user_model.list_users() {
        Ok(users) => users,
        Err(_) => return,
    };
    let mut current = HashSet::new();
    for user in users {
        let Some(root) = user.root_path else {
            continue;
        };
        let root = PathBuf::from(root);
        if !root.is_dir() {
            continue;
        }
        current.insert(user.id.clone());
        if watchers.get(&user.id).map(|(path, _)| path == &root).unwrap_or(false) {
            continue;
        }

        let sender = tx.clone();
        let callback_user = user.id.clone();
        let watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
            if let Ok(event) = result {
                let _ = sender.send(WatchMessage {
                    user_id: callback_user.clone(),
                    event,
                });
            }
        });
        if let Ok(mut watcher) = watcher {
            if watcher.watch(&root, RecursiveMode::Recursive).is_ok() {
                watchers.insert(user.id, (root, watcher));
            }
        }
    }
    watchers.retain(|user_id, _| current.contains(user_id));
}

fn dispatch(hub: &Arc<AppHub>, messages: Vec<WatchMessage>) {
    let records: HashMap<String, AppRecord> = registry::scan()
        .into_iter()
        .map(|record| (record.app_id.clone(), record))
        .collect();
    let mut changes_by_user: HashMap<String, BTreeMap<String, Change>> = HashMap::new();

    for message in messages {
        let Some(root) = user_root(hub, &message.user_id) else {
            continue;
        };
        for change in normalize_event(message.event) {
            if !change.path.starts_with(&root) {
                continue;
            }
            let key = change.path.to_string_lossy().to_string();
            let bucket = changes_by_user.entry(message.user_id.clone()).or_default();
            if let Some(existing) = bucket.get_mut(&key) {
                merge_change(existing, change);
            } else {
                bucket.insert(key, change);
            }
        }
    }

    for changes in changes_by_user.values_mut() {
        let new_dirs: Vec<PathBuf> = changes
            .values()
            .filter(|change| change.is_dir && matches!(change.op.as_str(), "create" | "rename"))
            .map(|change| change.path.clone())
            .collect();
        for dir in new_dirs {
            scan_new_directory(&dir, changes, 0);
        }
    }

    let mut batches: BTreeMap<(String, String, usize), Vec<Value>> = BTreeMap::new();
    for (user_id, changes) in changes_by_user {
        let targets = app_targets(hub, &user_id, &records);
        for change in changes.values() {
            for target in &targets {
                for (hook_index, hook) in target.hooks.iter().enumerate() {
                    if !hook.events.is_empty() && !hook.events.iter().any(|event| event == &change.op) {
                        continue;
                    }
                    let Some(base) = target.bindings.get(&hook.dir) else {
                        continue;
                    };
                    let Some(relative) = relative_path(base, &change.path) else {
                        continue;
                    };
                    let relative = relative.to_string_lossy().replace('\\', "/");
                    if relative.is_empty() {
                        continue;
                    }
                    let old_relative = change
                        .old_path
                        .as_ref()
                        .and_then(|old_path| relative_path(base, old_path))
                        .map(|path| path.to_string_lossy().replace('\\', "/"))
                        .filter(|path| !path.is_empty());

                    let mut item = json!({
                        "dir": hook.dir,
                        "path": relative,
                        "op": change.op,
                        "is_dir": change.is_dir,
                    });
                    if let Some(old_path) = old_relative {
                        item["old_path"] = json!(old_path);
                    }
                    batches
                        .entry((user_id.clone(), target.app_id.clone(), hook_index))
                        .or_default()
                        .push(item);
                }
            }
        }
    }

    for ((user_id, app_id, hook_index), changes) in batches {
        let Some(hook) = records
            .get(&app_id)
            .and_then(|record| record.manifest.file_hooks.get(hook_index))
            .cloned()
        else {
            continue;
        };
        hub.invoke_file_hook(&app_id, &user_id, &hook, json!({ "changes": changes }));
    }
}

fn app_targets(hub: &AppHub, user_id: &str, records: &HashMap<String, AppRecord>) -> Vec<AppTarget> {
    let prefs = hub.models.pref_model.list(user_id).unwrap_or_default();
    let mut targets = Vec::new();
    for record in records.values() {
        if record.manifest.file_hooks.is_empty() || hub.status_of(&record.app_id) != "active" {
            continue;
        }
        let enabled = prefs
            .iter()
            .find(|pref| pref.app_id == record.app_id)
            .map(|pref| pref.enabled)
            .unwrap_or_else(|| record.is_builtin());
        if !enabled {
            continue;
        }
        targets.push(AppTarget {
            app_id: record.app_id.clone(),
            hooks: record.manifest.file_hooks.clone(),
            bindings: hub
                .binding_paths(user_id, &record.app_id)
                .into_iter()
                .map(|(key, (_, path))| (key, path))
                .collect(),
        });
    }
    targets
}

fn user_root(hub: &AppHub, user_id: &str) -> Option<PathBuf> {
    hub.models
        .user_model
        .get_user_full(user_id)
        .ok()
        .flatten()
        .and_then(|user| user.root_path)
        .map(PathBuf::from)
}

fn merge_change(existing: &mut Change, incoming: Change) {
    if existing.op == "create" && incoming.op == "update" {
        existing.is_dir |= incoming.is_dir;
        return;
    }
    *existing = incoming;
}

/// 新目录刚建立时，里面紧随其后写入的文件可能早于递归监听生效。
/// 补扫一次目录内容，避免漏掉这类创建事件。
fn scan_new_directory(dir: &Path, changes: &mut BTreeMap<String, Change>, depth: usize) {
    if depth > 16 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if is_internal(&path) {
            continue;
        }
        let is_dir = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
        if is_dir {
            scan_new_directory(&path, changes, depth + 1);
            continue;
        }
        let key = path.to_string_lossy().to_string();
        changes.entry(key).or_insert(Change {
            path,
            old_path: None,
            op: "create".to_string(),
            is_dir: false,
        });
    }
}

fn relative_path(base: &Path, path: &Path) -> Option<PathBuf> {
    let base = base.canonicalize().unwrap_or_else(|_| base.to_path_buf());
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    path.strip_prefix(&base).ok().map(Path::to_path_buf)
}

fn normalize_event(event: Event) -> Vec<Change> {
    let kind = event.kind;
    match kind {
        EventKind::Access(_) => Vec::new(),
        EventKind::Create(_) => changes_for_paths(event.paths, "create", None),
        EventKind::Remove(_) => changes_for_paths(event.paths, "delete", None),
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => {
            if event.paths.len() >= 2 {
                let old_path = event.paths[0].clone();
                let new_path = event.paths[1].clone();
                changes_for_paths(vec![new_path], "rename", Some(old_path))
            } else {
                changes_for_paths(event.paths, "update", None)
            }
        }
        EventKind::Modify(_) => changes_for_paths(event.paths, "update", None),
        _ => changes_for_paths(event.paths, "update", None),
    }
}

fn changes_for_paths(paths: Vec<PathBuf>, op: &str, old_path: Option<PathBuf>) -> Vec<Change> {
    paths
        .into_iter()
        .filter(|path| !is_internal(path))
        .map(|path| {
            let is_dir = path.is_dir();
            Change {
                old_path: old_path.clone().filter(|old| !is_internal(old)),
                path,
                op: op.to_string(),
                is_dir,
            }
        })
        .collect()
}

fn is_internal(path: &Path) -> bool {
    path.components().any(|component| {
        matches!(component.as_os_str().to_str(), Some(".brookfile") | Some(".git"))
    })
}
