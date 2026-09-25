//! 子进程生命周期：可执行文件解析、启动、输出采集、取消。
//!
//! 设计要点：
//! - 三个 Agent 都是 Node CLI，在 Windows 上多为 `.cmd` 入口，必须自己按 PATHEXT
//!   解析出真实路径，否则 `CreateProcess` 找不到。
//! - Windows 下加 `CREATE_NO_WINDOW`，避免每次调用弹控制台窗口。
//! - 取消要杀**进程树**：Agent 会再拉起子进程，只杀直接子进程会留下孤儿。
//! - 探测 / 枚举是一次性采集，用同步 `std::process::Command`（调用方放进阻塞池）；
//!   只有真正跑模型的那次调用才用异步流式进程。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Windows 下允许继承的环境变量白名单（其余一律不传，避免把宿主机敏感变量交给子进程）。
#[cfg(windows)]
const PASSTHROUGH_ENV: &[&str] = &[
    "SystemRoot",
    "SystemDrive",
    "windir",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "COMSPEC",
    "PATHEXT",
];

#[cfg(not(windows))]
const PASSTHROUGH_ENV: &[&str] = &["HOME", "TMPDIR", "TMP", "TEMP", "XDG_DATA_HOME", "XDG_CONFIG_HOME"];

/// 在 PATH 中解析可执行文件，Windows 上按 PATHEXT 顺序补后缀。
pub fn resolve_program(program: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string())
            .split(';')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        vec![String::new()]
    };

    for dir in std::env::split_paths(&path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        for ext in &exts {
            let candidate = dir.join(format!("{program}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn apply_env_std(cmd: &mut std::process::Command, envs: &HashMap<String, String>) {
    cmd.env_clear();
    if let Some(path) = std::env::var_os("PATH") {
        cmd.env("PATH", path);
    }
    for key in PASSTHROUGH_ENV {
        if let Ok(value) = std::env::var(key) {
            cmd.env(key, value);
        }
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn apply_env_tokio(cmd: &mut Command, envs: &HashMap<String, String>) {
    cmd.env_clear();
    if let Some(path) = std::env::var_os("PATH") {
        cmd.env("PATH", path);
    }
    for key in PASSTHROUGH_ENV {
        if let Ok(value) = std::env::var(key) {
            cmd.env(key, value);
        }
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.as_std_mut().creation_flags(CREATE_NO_WINDOW);
    }
}

/// 同步采集式运行（探测 / 枚举模型 / 读版本）：返回 (退出码, stdout, stderr)。
///
/// 调用方须放在阻塞线程里（`web::block`）。
pub fn run_capture(
    program_path: &Path,
    args: &[String],
    cwd: Option<&Path>,
    envs: &HashMap<String, String>,
) -> Result<(i32, String, String), String> {
    let mut cmd = std::process::Command::new(program_path);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    apply_env_std(&mut cmd, envs);
    let out = cmd.output().map_err(|e| format!("启动失败: {}", e))?;
    Ok((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

/// 进程控制句柄：可重复调用 `kill`，杀掉整棵进程树。
#[derive(Clone)]
pub struct ProcessControl {
    pid: Arc<Mutex<Option<u32>>>,
    child: Arc<Mutex<Option<Child>>>,
}

/// 进程退出信息。
pub struct ExitInfo {
    pub exit_code: i32,
    pub error: Option<String>,
}

impl ProcessControl {
    pub fn new(pid: Option<u32>, child: Child) -> Self {
        ProcessControl {
            pid: Arc::new(Mutex::new(pid)),
            child: Arc::new(Mutex::new(Some(child))),
        }
    }

    /// 等待进程结束并取退出信息；若已被 `kill` 取走则返回 None。
    pub async fn exit_status(&self) -> Option<ExitInfo> {
        let mut guard = self.child.lock().await;
        let mut child = guard.take()?;
        match child.wait().await {
            Ok(status) => Some(ExitInfo {
                exit_code: status.code().unwrap_or(-1),
                error: None,
            }),
            Err(e) => Some(ExitInfo {
                exit_code: -1,
                error: Some(e.to_string()),
            }),
        }
    }

    /// 杀掉进程树。幂等。
    pub async fn kill(&self) {
        let pid = *self.pid.lock().await;
        if let Some(pid) = pid {
            #[cfg(windows)]
            {
                // taskkill /T 才能带走 Agent 拉起的子进程
                let mut cmd = std::process::Command::new("taskkill");
                cmd.args(["/F", "/T", "/PID", &pid.to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(CREATE_NO_WINDOW);
                }
                let _ = cmd.status();
            }
            #[cfg(not(windows))]
            {
                let _ = std::process::Command::new("kill")
                    .args(["-TERM", &format!("-{}", pid)])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.kill().await;
        }
    }
}

/// 流式进程：stdout / stderr 均已接管为按行读取。
///
/// 用 `Option` 是为了让实现侧能 `take()` 走所有权、放到消费任务里，
/// 而不用造一个类型不同的空流去占位。
pub struct StreamingProcess {
    pub stdout: Option<tokio::io::Lines<BufReader<tokio::process::ChildStdout>>>,
    pub stderr: Option<tokio::io::Lines<BufReader<tokio::process::ChildStderr>>>,
    /// 用户消息从这里写入，**不作为命令行参数**（原因见 `spawn_streaming` 的注释）
    pub stdin: Option<tokio::process::ChildStdin>,
    pub control: ProcessControl,
}

/// 把本轮消息写进子进程 stdin 并关闭（关闭即 EOF，CLI 据此知道消息结束）。
pub async fn write_message(stdin: &mut Option<tokio::process::ChildStdin>, text: &str) {
    use tokio::io::AsyncWriteExt;
    if let Some(mut pipe) = stdin.take() {
        let _ = pipe.write_all(text.as_bytes()).await;
        let _ = pipe.flush().await;
        let _ = pipe.shutdown().await;
    }
}

/// 启动一个流式子进程。环境变量与 `run_capture` 同口径构造。
///
/// **用户消息必须走 stdin，不能拼进命令行**：三个 Agent 在 Windows 上都是 npm 生成的
/// `.cmd` 入口，而 Rust 对 `.bat` / `.cmd` 的参数只允许安全字符——参数里一旦出现换行
/// （多行输入、或业务上下文前缀里的空行）或英文引号，spawn 会直接报
/// `batch file arguments are invalid`。走 stdin 后命令行里只剩下路径、模型 id、等级、
/// 工具名这类由网盘自己生成的字段。三个 CLI 都支持「无位置参数 + stdin 传消息」。
pub fn spawn_streaming(
    program_path: &Path,
    args: &[String],
    cwd: &Path,
    envs: &HashMap<String, String>,
) -> Result<StreamingProcess, String> {
    let mut cmd = Command::new(program_path);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(false);
    apply_env_tokio(&mut cmd, envs);

    let mut child = cmd.spawn().map_err(|e| format!("启动失败: {}", e))?;
    let pid = child.id();
    let stdin = child.stdin.take();
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法接管 stdout".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "无法接管 stderr".to_string())?;
    Ok(StreamingProcess {
        stdout: Some(BufReader::new(stdout).lines()),
        stderr: Some(BufReader::new(stderr).lines()),
        stdin,
        control: ProcessControl::new(pid, child),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_known_program_on_path() {
        let name = if cfg!(windows) { "cmd" } else { "sh" };
        assert!(resolve_program(name).is_some());
        assert!(resolve_program("definitely-not-a-real-program-xyz").is_none());
    }
}
