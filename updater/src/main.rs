use serde::Deserialize;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Deserialize)]
struct UpdateJob {
    target_version: String,
    old_pid: u32,
    main_exe: String,
    working_dir: String,
    health_port: u16,
    health_path: String,
}

fn log(message: &str) {
    println!("[updater] {}", message);
    let _ = std::io::stdout().flush();
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle as usize == 0 {
            return false;
        }
        let result = WaitForSingleObject(handle, 0);
        CloseHandle(handle);
        if result == WAIT_OBJECT_0 {
            false
        } else if result == WAIT_TIMEOUT {
            true
        } else {
            false
        }
    }
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    let result = unsafe { libc::kill(pid as i32, 0) };
    if result == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(not(any(windows, unix)))]
fn process_alive(_pid: u32) -> bool {
    false
}

fn health_version(port: u16, path: &str) -> Option<String> {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(400)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));
    let request = format!(
        "POST {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        path, port
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).ok()?;
    let text = String::from_utf8_lossy(&response);
    let (_, body) = text.split_once("\r\n\r\n")?;
    let value: serde_json::Value = serde_json::from_str(body.trim()).ok()?;
    if value.get("success").and_then(|item| item.as_bool()) != Some(true) {
        return None;
    }
    value.get("version").and_then(|item| item.as_str()).map(str::to_string)
}

fn spawn_main(job: &UpdateJob) -> Result<u32, String> {
    let mut command = Command::new(&job.main_exe);
    command
        .current_dir(&job.working_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x00000008 | 0x00000200);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    let child = command.spawn().map_err(|e| e.to_string())?;
    Ok(child.id())
}

fn parse_job_path() -> Option<PathBuf> {
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--job" {
            return args.next().map(PathBuf::from);
        }
    }
    None
}

fn main() {
    let Some(job_path) = parse_job_path() else {
        eprintln!("[updater] missing --job argument");
        std::process::exit(2);
    };
    let job_text = match fs::read_to_string(&job_path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("[updater] read job failed: {}", e);
            std::process::exit(2);
        }
    };
    let job: UpdateJob = match serde_json::from_str(&job_text) {
        Ok(job) => job,
        Err(e) => {
            eprintln!("[updater] parse job failed: {}", e);
            std::process::exit(2);
        }
    };
    log(&format!(
        "started, target_version={}, old_pid={}",
        job.target_version, job.old_pid
    ));

    let old_wait_start = Instant::now();
    while process_alive(job.old_pid) {
        if old_wait_start.elapsed() >= Duration::from_secs(10) {
            log("old process still alive after 10s, continue waiting for new version");
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    log("old process exited");

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(version) = health_version(job.health_port, &job.health_path) {
            if version == job.target_version {
                log(&format!("new version {} is healthy, exit silently", version));
                return;
            }
        }
        if Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(250));
    }

    if let Some(version) = health_version(job.health_port, &job.health_path) {
        if version == job.target_version {
            log(&format!("new version {} is healthy, exit silently", version));
            return;
        }
    }

    log("new version not started within 5s, spawning main executable");
    match spawn_main(&job) {
        Ok(pid) => log(&format!("spawned main pid={}", pid)),
        Err(e) => log(&format!("spawn main failed: {}", e)),
    }
}