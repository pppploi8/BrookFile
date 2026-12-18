import { fs, log, fileRef, uploadRef, hash, background, push, channel, config } from 'bf';

const KEY = 'notes';
const INDEX_PATH = '.brookfile/notes-notebooks.json';
const SEARCH_DIR = '.brookfile/notes-index';
const QUICK_NOTE_SETTING_PATH = '.brookfile/quick-note-widget.json';
const SYNC_SETTING_PATH = '.brookfile/note-sync.json';
const collabSeeding = {};

function fail(message, code) {
  const err = new Error(message);
  err.code = code || 'APP_METHOD_FAILED';
  throw err;
}

function cleanPath(value) {
  const rel = String(value || '').replace(/\\/g, '/').replace(/\0/g, '').trim();
  if (!rel || rel.startsWith('/') || rel.includes('..')) fail('路径非法', 'INVALID_FILE_PATH');
  return rel;
}

function optionalPath(value) {
  const rel = String(value || '').replace(/\\/g, '/').trim();
  if (rel === '/' || rel === '') return '';
  return cleanPath(rel);
}

function baseName(path) {
  const index = path.lastIndexOf('/');
  return index < 0 ? path : path.slice(index + 1);
}

function dirName(path) {
  const index = path.lastIndexOf('/');
  return index < 0 ? '' : path.slice(0, index);
}

function titleOf(name) {
  return String(name || '').replace(/\.md$/i, '');
}

function exists(path) {
  try { return fs.stat(KEY, path); } catch (e) { return null; }
}

function nowText() {
  return new Date().toISOString().replace('T', ' ').slice(0, 19);
}

function encodeKey(value) {
  return String(value || '').replace(/[^A-Za-z0-9_-]/g, '_').slice(0, 120);
}

function readIndex() {
  try {
    const raw = fs.read(KEY, INDEX_PATH);
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed.notebooks) ? parsed.notebooks : [];
  } catch (e) {
    return [];
  }
}

function writeIndex(entries) {
  fs.write(KEY, INDEX_PATH, JSON.stringify({ notebooks: entries }, null, 2));
}

function signatureText(path) {
  try { return fs.read(KEY, path + '/.notebook.sig'); } catch (e) { return ''; }
}

function readNotebookMeta(path) {
  try {
    const raw = fs.read(KEY, path + '/.notebook.json');
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object' ? parsed : {};
  } catch (e) {
    return {};
  }
}

function notebookEntry(path, indexEntry) {
  const stat = exists(path);
  if (!stat || stat.type !== 'dir') return null;
  const meta = readNotebookMeta(path);
  const name = String((indexEntry && indexEntry.name) || meta.name || baseName(path));
  const description = String((indexEntry && indexEntry.description) || meta.description || '');
  const encrypted = !!exists(path + '/.notebook.sig');
  return {
    id: path,
    name: name,
    description: description,
    path: path,
    encrypted: encrypted,
    created_at: (indexEntry && indexEntry.created_at) || meta.created_at || nowText(),
    updated_at: (indexEntry && indexEntry.updated_at) || nowText()
  };
}

function listNotebooksRaw() {
  const entries = readIndex();
  const map = new Map();
  for (const entry of entries) {
    if (entry && entry.path) map.set(entry.path, entry);
  }
  const result = [];
  for (const entry of map.values()) {
    const restored = notebookEntry(entry.path, entry);
    if (restored) result.push(restored);
  }
  result.sort(function (a, b) { return a.name.localeCompare(b.name); });
  return { notebooks: result, index: Array.from(map.values()) };
}

export async function notebookList() {
  const data = listNotebooksRaw();
  return { success: true, notebooks: data.notebooks };
}

export async function notebookCreate(payload) {
  const path = cleanPath(payload.path);
  const name = String(payload.name || '').trim();
  if (!name) return { success: false, fail_code: 'INVALID_PARAM' };
  const stat = exists(path);
  if (stat && stat.type !== 'dir') return { success: false, fail_code: 'PATH_NOT_FOUND' };
  if (stat) {
    let items = [];
    try { items = fs.list(KEY, path); } catch (e) {}
    if (items.length > 0) return { success: false, fail_code: 'PATH_NOT_EMPTY' };
  } else {
    fs(KEY).mkdir(path);
  }
  fs.write(KEY, path + '/.notebook.json', JSON.stringify({ name: name, description: String(payload.description || ''), created_at: nowText() }));
  if (payload.encrypted && payload.signature) {
    fs.write(KEY, path + '/.notebook.sig', String(payload.signature));
  }
  const entries = readIndex();
  const next = entries.filter(function (e) { return e.path !== path; });
  next.push({ path: path, name: name, description: String(payload.description || ''), encrypted: !!payload.encrypted, created_at: nowText(), updated_at: nowText() });
  writeIndex(next);
  try { background.submit('buildNoteIndex', { notebookId: path }); } catch (e) {}
  return { success: true, id: path };
}

export async function notebookOpen(payload) {
  const path = cleanPath(payload.path);
  const stat = exists(path);
  if (!stat || stat.type !== 'dir') return { success: false, fail_code: 'PATH_NOT_FOUND' };
  const encrypted = !!exists(path + '/.notebook.sig');
  if (payload.encrypted && !encrypted) return { success: false, fail_code: 'INVALID_PARAM' };
  const entries = readIndex();
  if (!entries.some(function (e) { return e.path === path; })) {
    entries.push({ path: path, name: String(payload.name || baseName(path)), description: String(payload.description || ''), encrypted: encrypted, created_at: nowText(), updated_at: nowText() });
    writeIndex(entries);
  }
  try { background.submit('buildNoteIndex', { notebookId: path }); } catch (e) {}
  return { success: true, id: path };
}

export async function notebookUpdate(payload) {
  const id = cleanPath(payload.id);
  const entries = readIndex();
  const next = entries.filter(function (e) { return e.path !== id; });
  next.push({ path: id, name: String(payload.name || baseName(id)), description: String(payload.description || ''), encrypted: !!exists(id + '/.notebook.sig'), created_at: nowText(), updated_at: nowText() });
  writeIndex(next);
  return { success: true };
}

export async function notebookDelete(payload) {
  const id = cleanPath(payload.id);
  const entries = readIndex().filter(function (e) { return e.path !== id; });
  writeIndex(entries);
  return { success: true };
}

function treeNodes(notebookId, rel, insideAttachment) {
  const nodes = [];
  let items = [];
  try { items = fs.list(KEY, rel); } catch (e) { return nodes; }
  for (const item of items) {
    if (item.name.startsWith('.') || item.name === '.notebook.json' || item.name === '.notebook.sig') continue;
    const path = rel === notebookId ? item.name : rel.slice(notebookId.length + 1) + '/' + item.name;
    if (item.type === 'dir') {
      nodes.push({ name: item.name, path: path, is_dir: true, children: treeNodes(notebookId, item.path, insideAttachment || item.name === 'attachment') });
    } else if (insideAttachment || /\.md$/i.test(item.name)) {
      nodes.push({ name: item.name, path: path, is_dir: false });
    }
  }
  nodes.sort(function (a, b) {
    if (a.is_dir !== b.is_dir) return a.is_dir ? -1 : 1;
    return a.name.localeCompare(b.name);
  });
  return nodes;
}

export async function noteTree(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const stat = exists(notebookId);
  if (!stat || stat.type !== 'dir') return { success: false, fail_code: 'NOTEBOOK_NOT_FOUND' };
  return { success: true, tree: treeNodes(notebookId, notebookId, false) };
}

function noteFullPath(notebookId, path) {
  return cleanPath(notebookId) + '/' + cleanPath(path);
}

function syncKey(notebookId, path) {
  return cleanPath(notebookId) + '/' + cleanPath(path);
}

function readSyncSettings() {
  try {
    const parsed = JSON.parse(fs.read(KEY, SYNC_SETTING_PATH));
    const disabled = Array.isArray(parsed && parsed.disabled)
      ? parsed.disabled.filter(function (item) { return typeof item === 'string' && item; })
      : [];
    return { disabled: disabled };
  } catch (e) {
    return { disabled: [] };
  }
}

function writeSyncSettings(settings) {
  try { fs(KEY).mkdir('.brookfile'); } catch (e) {}
  const disabled = [];
  for (const item of (settings && settings.disabled) || []) {
    if (typeof item === 'string' && item && disabled.indexOf(item) < 0) disabled.push(item);
  }
  fs.write(KEY, SYNC_SETTING_PATH, JSON.stringify({ disabled: disabled }, null, 2));
}

function notebookEncrypted(notebookId) {
  return !!exists(cleanPath(notebookId) + '/.notebook.sig');
}

function quickNoteSyncKey() {
  const selection = readQuickNoteSetting();
  return selection ? syncKey(selection.notebookId, selection.path) : '';
}

function getNoteSyncState(notebookId, path) {
  const encrypted = notebookEncrypted(notebookId);
  if (encrypted) return { sync_enabled: false, sync_forced: false };
  const key = syncKey(notebookId, path);
  const forced = quickNoteSyncKey() === key;
  const settings = readSyncSettings();
  return {
    sync_enabled: forced || settings.disabled.indexOf(key) < 0,
    sync_forced: forced
  };
}

function moveSyncKey(oldKey, newKey) {
  const settings = readSyncSettings();
  const index = settings.disabled.indexOf(oldKey);
  if (index >= 0) {
    settings.disabled.splice(index, 1);
    if (settings.disabled.indexOf(newKey) < 0) settings.disabled.push(newKey);
    writeSyncSettings(settings);
  }
  const selection = readQuickNoteSetting();
  if (selection && syncKey(selection.notebookId, selection.path) === oldKey) {
    const slash = newKey.indexOf('/');
    if (slash > 0) {
      const notebookId = newKey.slice(0, slash);
      const path = newKey.slice(slash + 1);
      try { fs(KEY).mkdir('.brookfile'); } catch (e) {}
      fs.write(KEY, QUICK_NOTE_SETTING_PATH, JSON.stringify({ notebook_id: notebookId, note_path: path }, null, 2));
      return true;
    }
  }
  return false;
}

function removeSyncKeys(keys) {
  const remove = new Set(keys);
  const settings = readSyncSettings();
  const kept = settings.disabled.filter(function (item) { return !remove.has(item); });
  if (kept.length !== settings.disabled.length) writeSyncSettings({ disabled: kept });
}

function notifyQuickNoteChanged() {
  try { push.send({ type: 'notes.quick_note_changed' }); } catch (e) {}
}

export async function noteRead(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const path = cleanPath(payload.path);
  const full = noteFullPath(notebookId, path);
  if (!exists(full)) return { success: false, fail_code: 'NOTE_NOT_FOUND' };
  try {
    const content = fs.read(KEY, full);
    const result = hash.file(KEY, full, 'sha256');
    const sync = getNoteSyncState(notebookId, path);
    return {
      success: true,
      content: content,
      hash: result.hash,
      sync_enabled: sync.sync_enabled,
      sync_forced: sync.sync_forced
    };
  } catch (e) {
    return { success: false, fail_code: 'FILE_READ_ERROR' };
  }
}

export async function noteSyncSet(payload) {
  payload = payload || {};
  const notebookId = cleanPath(payload.notebookId);
  const path = cleanPath(payload.path);
  const full = noteFullPath(notebookId, path);
  if (!exists(full)) return { success: false, fail_code: 'NOTE_NOT_FOUND' };
  if (notebookEncrypted(notebookId)) return { success: false, fail_code: 'ENCRYPTED_NOTEBOOK' };
  const enabled = payload.enabled !== false;
  const key = syncKey(notebookId, path);
  if (!enabled && quickNoteSyncKey() === key) {
    return { success: false, fail_code: 'QUICK_NOTE_WIDGET_IN_USE' };
  }
  const settings = readSyncSettings();
  let disabled = settings.disabled.filter(function (item) { return item !== key; });
  if (!enabled) disabled.push(key);
  writeSyncSettings({ disabled: disabled });
  const sync = getNoteSyncState(notebookId, path);
  return { success: true, sync_enabled: sync.sync_enabled, sync_forced: sync.sync_forced };
}

export async function noteSave(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const path = cleanPath(payload.path);
  const full = noteFullPath(notebookId, path);
  const content = String(payload.content == null ? '' : payload.content);
  const previousHash = String(payload.hash || '');
  if (previousHash && exists(full)) {
    try {
      const current = hash.file(KEY, full, 'sha256');
      if (current.hash !== previousHash) {
        return { success: false, fail_code: 'CONFLICT_DETECTED', server_content: fs.read(KEY, full), server_hash: current.hash };
      }
    } catch (e) {}
  }
  const parent = dirName(full);
  if (parent) fs(KEY).mkdir(parent);
  fs.write(KEY, full, content);
  try { fs.delete(KEY, full.replace(/\.md$/i, '.yjs')); } catch (e) {}
  let hashValue = '';
  try { hashValue = hash.file(KEY, full, 'sha256').hash; } catch (e) {}
  try { background.submit('buildNoteIndex', { notebookId: notebookId }); } catch (e) {}
  return { success: true, hash: hashValue };
}

function safeCleanPath(value) {
  try { return cleanPath(value); } catch (e) { return ''; }
}

function notebookName(path) {
  const entries = readIndex();
  for (const entry of entries) {
    if (entry && entry.path === path) return String(entry.name || baseName(path));
  }
  const meta = readNotebookMeta(path);
  return String(meta.name || baseName(path));
}

function readQuickNoteSetting() {
  try {
    const parsed = JSON.parse(fs.read(KEY, QUICK_NOTE_SETTING_PATH));
    const notebookId = safeCleanPath(parsed && parsed.notebook_id);
    const notePath = safeCleanPath(parsed && parsed.note_path);
    if (!notebookId || !notePath) return null;
    return { notebookId: notebookId, path: notePath };
  } catch (e) {
    return null;
  }
}

function resolveQuickNote(selection) {
  if (!selection) return { ok: false, error: 'QUICK_NOTE_NOT_SELECTED' };
  const stat = exists(selection.notebookId);
  if (!stat || stat.type !== 'dir') return { ok: false, error: 'NOTEBOOK_NOT_FOUND' };
  if (exists(selection.notebookId + '/.notebook.sig')) return { ok: false, error: 'NOTEBOOK_ENCRYPTED' };
  if (!/\.md$/i.test(selection.path) || selection.path === 'attachment' || selection.path.startsWith('attachment/')) {
    return { ok: false, error: 'NOTE_NOT_FOUND' };
  }
  const full = selection.notebookId + '/' + selection.path;
  const noteStat = exists(full);
  if (!noteStat || noteStat.type === 'dir') return { ok: false, error: 'NOTE_NOT_FOUND' };
  return {
    ok: true,
    notebookId: selection.notebookId,
    path: selection.path,
    full: full,
    notebookName: notebookName(selection.notebookId),
    title: titleOf(baseName(selection.path))
  };
}

function collectQuickNoteFiles(notebookId, rel, list) {
  let items = [];
  try { items = fs.list(KEY, rel); } catch (e) { return; }
  for (const item of items) {
    if (!item || String(item.name || '').startsWith('.')) continue;
    if (item.type === 'dir') {
      if (item.name === 'attachment') continue;
      collectQuickNoteFiles(notebookId, item.path, list);
    } else if (/\.md$/i.test(item.name)) {
      const relPath = item.path.slice(notebookId.length + 1);
      list.push({ path: relPath, title: titleOf(item.name), folder: dirName(relPath) });
    }
  }
  list.sort(function (a, b) { return a.title.localeCompare(b.title) || a.path.localeCompare(b.path); });
}

export async function quickNoteOptions() {
  const data = listNotebooksRaw();
  const notebooks = [];
  for (const nb of data.notebooks) {
    if (nb.encrypted) continue;
    const notes = [];
    collectQuickNoteFiles(nb.id, nb.id, notes);
    notebooks.push({ id: nb.id, name: nb.name, notes: notes });
  }
  const selection = readQuickNoteSetting();
  const resolved = resolveQuickNote(selection);
  return {
    success: true,
    notebooks: notebooks,
    selected: selection ? { notebook_id: selection.notebookId, note_path: selection.path } : null,
    selection_valid: !selection || resolved.ok
  };
}

export async function quickNoteSelect(payload) {
  const notebookId = safeCleanPath(payload && payload.notebookId);
  const notePath = safeCleanPath(payload && payload.path);
  if (!notebookId || !notePath) return { success: false, fail_code: 'NOTE_NOT_FOUND' };
  const resolved = resolveQuickNote({ notebookId: notebookId, path: notePath });
  if (!resolved.ok) {
    return { success: false, fail_code: resolved.error === 'QUICK_NOTE_NOT_SELECTED' ? 'NOTE_NOT_FOUND' : resolved.error };
  }
  try { fs(KEY).mkdir('.brookfile'); } catch (e) {}
  fs.write(KEY, QUICK_NOTE_SETTING_PATH, JSON.stringify({ notebook_id: notebookId, note_path: notePath }, null, 2));
  const key = syncKey(notebookId, notePath);
  const settings = readSyncSettings();
  const disabled = settings.disabled.filter(function (item) { return item !== key; });
  if (disabled.length !== settings.disabled.length) writeSyncSettings({ disabled: disabled });
  notifyQuickNoteChanged();
  return {
    success: true,
    notebook_id: notebookId,
    note_path: notePath,
    notebook_name: resolved.notebookName,
    title: resolved.title,
    sync_enabled: true,
    sync_forced: true
  };
}

export async function quickNoteClear() {
  let hadSelection = false;
  try { hadSelection = !!fs.read(KEY, QUICK_NOTE_SETTING_PATH); } catch (e) {}
  try { fs.delete(KEY, QUICK_NOTE_SETTING_PATH); } catch (e) {}
  if (hadSelection) notifyQuickNoteChanged();
  return { success: true };
}

export async function quickNoteWidgetGet() {
  const selection = readQuickNoteSetting();
  const resolved = resolveQuickNote(selection);
  if (!resolved.ok) {
    return {
      success: true,
      configured: false,
      reason: resolved.error,
      notebook_id: selection ? selection.notebookId : '',
      note_path: selection ? selection.path : ''
    };
  }
  try {
    const content = fs.read(KEY, resolved.full);
    const digest = hash.file(KEY, resolved.full, 'sha256');
    return {
      success: true,
      configured: true,
      notebook_id: resolved.notebookId,
      notebook_name: resolved.notebookName,
      note_path: resolved.path,
      title: resolved.title,
      content: content,
      hash: digest.hash,
      sync_enabled: true,
      sync_forced: true
    };
  } catch (e) {
    return { success: true, configured: false, reason: 'NOTE_NOT_FOUND' };
  }
}

export async function quickNoteWidgetSave() {
  return { success: false, fail_code: 'REALTIME_SYNC_ONLY' };
}

export async function noteSaveConflict(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const path = cleanPath(payload.path);
  const full = noteFullPath(notebookId, path);
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\.\d+Z$/, '');
  const stem = full.replace(/\.md$/i, '');
  const conflictPath = stem + ' (冲突 ' + stamp + ').md';
  const conflictRel = conflictPath.slice(notebookId.length + 1);
  fs.write(KEY, conflictPath, String(payload.content == null ? '' : payload.content));
  let hashValue = '';
  try { hashValue = hash.file(KEY, conflictPath, 'sha256').hash; } catch (e) {}
  return { success: true, conflict_path: conflictRel, hash: hashValue };
}

export async function noteCreateFolder(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const rel = cleanPath(payload.path);
  if (rel === 'attachment' || rel.startsWith('attachment/')) return { success: false, fail_code: 'INVALID_PARAM' };
  const full = noteFullPath(notebookId, rel);
  if (exists(full)) return { success: false, fail_code: 'FOLDER_ALREADY_EXISTS' };
  try { fs(KEY).mkdir(full); return { success: true }; } catch (e) { return { success: false, fail_code: 'FILE_WRITE_ERROR' }; }
}

export async function noteRename(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const oldPath = cleanPath(payload.oldPath);
  const newName = String(payload.newName || '').trim();
  if (!newName || newName.includes('/') || newName.includes('\\') || newName === '.' || newName === '..') return { success: false, fail_code: 'INVALID_PARAM' };
  const full = noteFullPath(notebookId, oldPath);
  if (!exists(full)) return { success: false, fail_code: 'NOTE_NOT_FOUND' };
  if (newName === baseName(full)) return { success: true, new_path: oldPath };
  const newPath = dirName(oldPath) ? dirName(oldPath) + '/' + newName : newName;
  try {
    fs.rename(KEY, full, newName);
  } catch (e) {
    return { success: false, fail_code: 'FILE_WRITE_ERROR' };
  }
  try { fs.rename(KEY, full.replace(/\.md$/i, '.yjs'), newName.replace(/\.md$/i, '.yjs')); } catch (e) {}
  const quickChanged = moveSyncKey(syncKey(notebookId, oldPath), syncKey(notebookId, newPath));
  if (quickChanged) notifyQuickNoteChanged();
  return { success: true, new_path: newPath };
}

export async function noteMove(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const sourcePath = cleanPath(payload.sourcePath);
  const targetFolder = optionalPath(payload.targetFolder);
  const full = noteFullPath(notebookId, sourcePath);
  if (!exists(full)) return { success: false, fail_code: 'NOTE_NOT_FOUND' };
  const name = baseName(sourcePath);
  const destination = (targetFolder ? targetFolder + '/' : '') + name;
  const target = noteFullPath(notebookId, destination);
  if (exists(target)) return { success: false, fail_code: 'FILE_ALREADY_EXISTS' };
  const content = fs.read(KEY, full);
  const parent = dirName(target);
  if (parent) fs(KEY).mkdir(parent);
  fs.write(KEY, target, content);
  const sourceYjs = full.replace(/\.md$/i, '.yjs');
  const targetYjs = target.replace(/\.md$/i, '.yjs');
  try {
    if (exists(sourceYjs)) fs.write(KEY, targetYjs, fs.read(KEY, sourceYjs, 'base64'), 'base64');
  } catch (e) {}
  fs.delete(KEY, full);
  try { fs.delete(KEY, sourceYjs); } catch (e) {}
  const quickChanged = moveSyncKey(syncKey(notebookId, sourcePath), syncKey(notebookId, destination));
  if (quickChanged) notifyQuickNoteChanged();
  return { success: true, new_path: destination };
}

export async function noteBatchDelete(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const paths = Array.isArray(payload.paths) ? payload.paths : [];
  const removedKeys = [];
  const quickKey = quickNoteSyncKey();
  let quickAffected = false;
  for (const item of paths) {
    const full = noteFullPath(notebookId, item);
    const key = syncKey(notebookId, item);
    removedKeys.push(key);
    if (quickKey === key) quickAffected = true;
    try { fs.delete(KEY, full); } catch (e) {}
    try { fs.delete(KEY, full.replace(/\.md$/i, '.yjs')); } catch (e) {}
  }
  removeSyncKeys(removedKeys);
  if (quickAffected) notifyQuickNoteChanged();
  try { background.submit('buildNoteIndex', { notebookId: notebookId }); } catch (e) {}
  return { success: true };
}

export async function noteDeleteFolder(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const rel = cleanPath(payload.path);
  if (rel === 'attachment' || rel.startsWith('attachment/')) return { success: false, fail_code: 'INVALID_PARAM' };
  const full = noteFullPath(notebookId, rel);
  if (!exists(full)) return { success: false, fail_code: 'PATH_NOT_FOUND' };
  const prefix = syncKey(notebookId, rel) + '/';
  const removedKeys = readSyncSettings().disabled.filter(function (item) {
    return item === syncKey(notebookId, rel) || item.indexOf(prefix) === 0;
  });
  const quickKey = quickNoteSyncKey();
  const quickAffected = quickKey === syncKey(notebookId, rel) || quickKey.indexOf(prefix) === 0;
  removeSyncKeys(removedKeys);
  fs.delete(KEY, full);
  if (quickAffected) notifyQuickNoteChanged();
  try { background.submit('buildNoteIndex', { notebookId: notebookId }); } catch (e) {}
  return { success: true };
}

function uniqueAttachmentPath(notebookId, path, fileName) {
  const rel = cleanPath(path || 'attachment');
  if (!rel.startsWith('attachment')) return null;
  let target = notebookId + '/' + rel;
  if (exists(target)) {
    const stem = rel.replace(/\.([^.\/]+)$/, '');
    const extMatch = rel.match(/\.([^.\/]+)$/);
    const ext = extMatch ? '.' + extMatch[1] : '';
    let index = 1;
    do {
      target = notebookId + '/' + stem + '-' + index + ext;
      index += 1;
    } while (exists(target) && index < 100);
  }
  return target;
}

export async function prepareAttachment(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const path = cleanPath(payload.path);
  const target = uniqueAttachmentPath(notebookId, path, payload.fileName);
  if (!target) fail('附件路径非法', 'INVALID_FILE_PATH');
  const parent = dirName(target);
  if (parent) fs(KEY).mkdir(parent);
  return uploadRef(KEY, target, { name: baseName(target), create: true });
}

function collectAttachments(notebookId, rel, list) {
  let items = [];
  try { items = fs.list(KEY, rel); } catch (e) { return; }
  for (const item of items) {
    if (item.type === 'dir') {
      collectAttachments(notebookId, item.path, list);
    } else {
      const relPath = item.path.slice(notebookId.length + 1);
      list.push({ path: relPath, size: Number(item.size || 0) || 0, mime: /\.(png|jpg|jpeg|webp|gif)$/i.test(item.name) ? 'image/*' : 'application/octet-stream' });
    }
  }
}

export async function attachmentManifest(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const list = [];
  collectAttachments(notebookId, notebookId + '/attachment', list);
  return { items: list };
}

export async function readAttachment(payload) {
  const notebookId = cleanPath(payload.notebookId);
  const path = cleanPath(payload.path);
  const full = notebookId + '/' + path;
  if (!exists(full)) return null;
  return fileRef(KEY, full, { name: baseName(path), mime: /\.png$/i.test(path) ? 'image/png' : (/\.jpg|\.jpeg$/i.test(path) ? 'image/jpeg' : 'application/octet-stream') });
}

export async function browse(payload) {
  const rel = optionalPath(payload.path);
  const items = fs.list(KEY, rel);
  return {
    files: items.map(function (item) {
      return {
        name: item.name,
        file_type: item.type === 'dir' ? 'directory' : 'file',
        size: Number(item.size || 0) || 0,
        modified: item.mtime || ''
      };
    })
  };
}

function buildIndexNow(notebookId, withLines) {
  const notes = [];
  const encrypted = !!exists(notebookId + '/.notebook.sig');
  if (encrypted) return notes;
  function walk(rel) {
    let items = [];
    try { items = fs.list(KEY, rel); } catch (e) { return; }
    for (const item of items) {
      if (item.name.startsWith('.') || item.name === '.notebook.json' || item.name === '.notebook.sig') continue;
      if (item.type === 'dir') {
        if (item.name !== 'attachment') walk(item.path);
      } else if (/\.md$/i.test(item.name)) {
        const relPath = item.path.slice(notebookId.length + 1);
        let lines = [];
        if (withLines) {
          let content = '';
          try { content = fs.read(KEY, item.path); } catch (e) { content = ''; }
          lines = content.split('\n').slice(0, 4000);
        }
        notes.push({ path: relPath, title: titleOf(item.name), lines: lines, modified: item.mtime || '' });
      }
    }
  }
  walk(notebookId);
  return notes;
}

function indexFile(notebookId) {
  return SEARCH_DIR + '/' + encodeKey(notebookId) + '.json';
}

function readSearchIndex(notebookId) {
  try {
    const parsed = JSON.parse(fs.read(KEY, indexFile(notebookId)));
    return Array.isArray(parsed.notes) ? parsed.notes : null;
  } catch (e) {
    return null;
  }
}

function fulltextEnabled() {
  try {
    return config.get('fulltext_search_enabled').value !== false;
  } catch (e) {
    return true;
  }
}

export async function buildNoteIndex(payload) {
  if (!fulltextEnabled()) return { indexed: 0, disabled: true };
  const notebookId = cleanPath(payload.notebookId);
  const notes = buildIndexNow(notebookId, true);
  fs(KEY).mkdir(SEARCH_DIR);
  fs.write(KEY, indexFile(notebookId), JSON.stringify({ notebookId: notebookId, updated_at: nowText(), notes: notes }));
  push.send({ job_id: payload.job_id, progress: { total: notes.length, completed: notes.length, notebookId: notebookId } });
  return { indexed: notes.length };
}

function notebookForPath(path) {
  const data = listNotebooksRaw();
  let matched = '';
  for (const entry of data.index) {
    const candidate = String(entry.path || '').replace(/\/+$/, '');
    if (!candidate) continue;
    if ((path === candidate || path.startsWith(candidate + '/')) && candidate.length > matched.length) {
      matched = candidate;
    }
  }
  return matched;
}

function collectChangedNotebooks(change, notebookIds) {
  const path = String((change && change.path) || '').replace(/\\/g, '/');
  if (!path || path.split('/').some(function (part) { return part.startsWith('.'); })) return;
  const oldPath = String((change && change.old_path) || '').replace(/\\/g, '/');
  const notebookId = notebookForPath(path);
  const shouldRebuild = change.is_dir || /\.md$/i.test(path) || (change.op === 'delete' && !!notebookId);
  if (!shouldRebuild) return;
  if (notebookId) notebookIds.add(notebookId);
  if (/\.md$/i.test(oldPath)) {
    const oldNotebookId = notebookForPath(oldPath);
    if (oldNotebookId) notebookIds.add(oldNotebookId);
  }
}

export async function onFileChange(payload) {
  const changes = Array.isArray(payload && payload.changes) ? payload.changes : [];
  const notebookIds = new Set();
  for (const change of changes) collectChangedNotebooks(change, notebookIds);
  const indexed = [];
  for (const notebookId of notebookIds) {
    const result = await buildNoteIndex({ notebookId: notebookId });
    indexed.push({ notebookId: notebookId, count: Number(result.indexed || 0) });
  }
  return { success: true, indexed: indexed };
}

export async function noteSearch(payload) {
  const keyword = String(payload.keyword || '').trim().toLowerCase();
  if (!keyword) return { success: true, results: [] };
  const fulltext = fulltextEnabled();
  const data = listNotebooksRaw();
  const results = [];
  for (const nb of data.notebooks) {
    if (nb.encrypted) continue;
    let notes = fulltext ? readSearchIndex(nb.id) : null;
    if (!notes) {
      notes = buildIndexNow(nb.id, fulltext);
      if (fulltext) {
        try { background.submit('buildNoteIndex', { notebookId: nb.id }); } catch (e) {}
      }
    }
    for (const note of notes) {
      const titleMatched = String(note.title || '').toLowerCase().indexOf(keyword) >= 0;
      const matches = [];
      if (fulltext) {
        for (let i = 0; i < note.lines.length; i++) {
          const line = String(note.lines[i] || '');
          if (line.toLowerCase().indexOf(keyword) >= 0) {
            matches.push({ line_number: i + 1, content: line.slice(0, 240) });
            if (matches.length >= 5) break;
          }
        }
      }
      if (!titleMatched && matches.length === 0) continue;
      results.push({
        notebook_id: nb.id,
        notebook_name: nb.name,
        note_path: note.path,
        title: note.title,
        title_matched: titleMatched,
        matches: matches,
        match_count: matches.length,
        modified: note.modified || null
      });
      if (results.length >= 200) break;
    }
    if (results.length >= 200) break;
  }
  return { success: true, fulltext: fulltext, results: results };
}

function collabKey(notebookId, path) {
  return notebookId + '/' + path;
}

function normalizeCollabTarget(target) {
  if (!target || typeof target !== 'object') return null;
  if (target.kind && target.kind !== 'notebook') return null;
  const id = safeCleanPath(target.id);
  const path = safeCleanPath(target.path);
  if (!id || !path || !/\.md$/i.test(path)) return null;
  if (path === 'attachment' || path.startsWith('attachment/')) return null;
  return { target: { kind: 'notebook', id: id, path: path }, full: collabKey(id, path) };
}

channel.on('notes', function (data, from) {
  if (!data || typeof data !== 'object') return;
  const parsed = normalizeCollabTarget(data.target);
  if (!parsed) return;
  const full = parsed.full;
  const target = parsed.target;
  if (data.type === 'join') {
    const statePath = full.replace(/\.md$/i, '.yjs');
    let text = '';
    let state = '';
    try { text = fs.read(KEY, full); } catch (e) {}
    try { state = fs.read(KEY, statePath, 'base64'); } catch (e) {}
    if (state) {
      delete collabSeeding[full];
      channel.send(from, { type: 'snapshot', target: target, state: state });
      return;
    }
    if (!text) {
      delete collabSeeding[full];
      channel.send(from, { type: 'snapshot', target: target, state: '', text: '' });
      return;
    }
    const now = Date.now();
    const seed = collabSeeding[full];
    if (seed && seed.peer !== from && now - seed.at < 3000) {
      channel.send(from, { type: 'wait', target: target });
      return;
    }
    collabSeeding[full] = { peer: from, at: now };
    channel.send(from, { type: 'snapshot', target: target, state: '', text: text, initialize: true });
    return;
  }
  if (data.type === 'snapshot') {
    const parent = dirName(full);
    if (parent) fs(KEY).mkdir(parent);
    const statePath = full.replace(/\.md$/i, '.yjs');
    if (typeof data.text === 'string') {
      fs.write(KEY, full, data.text);
      try { background.submit('buildNoteIndex', { notebookId: target.id }); } catch (e) {}
    }
    if (typeof data.state === 'string' && data.state) {
      fs.write(KEY, statePath, data.state, 'base64');
    }
    delete collabSeeding[full];
    channel.send(from, { type: 'ack', target: target, seq: Number(data.seq) || 0 });
    return;
  }
});

export function init() {
  return { ok: true };
}
