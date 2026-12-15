use std::io::{Read, Write};
use std::process::{Child, ChildStdin};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub struct ProcessBuffer {
    data: Vec<u8>,
    base: u64,
    total: u64,
    cap: usize,
    eof: bool,
}

impl ProcessBuffer {
    pub fn new(cap: usize) -> Self {
        ProcessBuffer {
            data: Vec::new(),
            base: 0,
            total: 0,
            cap: cap.max(1024),
            eof: false,
        }
    }

    fn append(&mut self, bytes: &[u8]) {
        self.data.extend_from_slice(bytes);
        self.total += bytes.len() as u64;
        if self.data.len() > self.cap {
            let drop = self.data.len() - self.cap;
            self.data.drain(0..drop);
            self.base += drop as u64;
        }
    }

    fn mark_eof(&mut self) {
        self.eof = true;
    }

    pub fn read(&self, offset: u64, max_bytes: usize) -> (String, u64, bool, bool) {
        let truncated = offset < self.base;
        let start = if truncated {
            0
        } else {
            (offset - self.base).min(self.data.len() as u64) as usize
        };
        let take = max_bytes.max(1).min(self.data.len().saturating_sub(start));
        let chunk = &self.data[start..start + take];
        let next = if truncated {
            self.base + (start + take) as u64
        } else {
            offset + take as u64
        };
        (
            String::from_utf8_lossy(chunk).to_string(),
            next,
            self.eof && start + take >= self.data.len(),
            truncated,
        )
    }
}

pub struct ManagedProcess {
    pub id: String,
    pub app_id: String,
    pub user_id: String,
    pub pid: u32,
    pub started: Instant,
    child: Arc<Mutex<Child>>,
    stdin: Mutex<Option<ChildStdin>>,
    stdout: Arc<Mutex<ProcessBuffer>>,
    stderr: Arc<Mutex<ProcessBuffer>>,
    exit_code: Arc<Mutex<Option<i32>>>,
}

impl ManagedProcess {
    pub fn new(
        id: String,
        app_id: String,
        user_id: String,
        mut child: Child,
        stdin: Option<ChildStdin>,
        capture: bool,
        buffer_bytes: usize,
    ) -> Arc<Self> {
        let stdout_buffer = Arc::new(Mutex::new(ProcessBuffer::new(buffer_bytes)));
        let stderr_buffer = Arc::new(Mutex::new(ProcessBuffer::new(buffer_bytes)));
        if capture {
            if let Some(mut pipe) = child.stdout.take() {
                let buffer = Arc::clone(&stdout_buffer);
                thread::spawn(move || {
                    let mut chunk = [0u8; 8192];
                    loop {
                        match pipe.read(&mut chunk) {
                            Ok(0) => break,
                            Ok(n) => {
                                if let Ok(mut guard) = buffer.lock() {
                                    guard.append(&chunk[..n]);
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    if let Ok(mut guard) = buffer.lock() {
                        guard.mark_eof();
                    }
                });
            } else {
                stdout_buffer.lock().unwrap_or_else(|e| e.into_inner()).mark_eof();
            }
            if let Some(mut pipe) = child.stderr.take() {
                let buffer = Arc::clone(&stderr_buffer);
                thread::spawn(move || {
                    let mut chunk = [0u8; 8192];
                    loop {
                        match pipe.read(&mut chunk) {
                            Ok(0) => break,
                            Ok(n) => {
                                if let Ok(mut guard) = buffer.lock() {
                                    guard.append(&chunk[..n]);
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    if let Ok(mut guard) = buffer.lock() {
                        guard.mark_eof();
                    }
                });
            } else {
                stderr_buffer.lock().unwrap_or_else(|e| e.into_inner()).mark_eof();
            }
        } else {
            stdout_buffer.lock().unwrap_or_else(|e| e.into_inner()).mark_eof();
            stderr_buffer.lock().unwrap_or_else(|e| e.into_inner()).mark_eof();
        }

        let pid = child.id();
        let child = Arc::new(Mutex::new(child));
        let exit_code = Arc::new(Mutex::new(None));
        let wait_child = Arc::clone(&child);
        let wait_exit = Arc::clone(&exit_code);
        thread::spawn(move || loop {
            let status = {
                let mut guard = wait_child.lock().unwrap_or_else(|e| e.into_inner());
                guard.try_wait()
            };
            match status {
                Ok(Some(status)) => {
                    *wait_exit.lock().unwrap_or_else(|e| e.into_inner()) = status.code();
                    break;
                }
                Ok(None) => thread::sleep(Duration::from_millis(50)),
                Err(_) => break,
            }
        });

        Arc::new(ManagedProcess {
            id,
            app_id,
            user_id,
            pid,
            started: Instant::now(),
            child,
            stdin: Mutex::new(stdin),
            stdout: stdout_buffer,
            stderr: stderr_buffer,
            exit_code,
        })
    }

    pub fn read(&self, stream: &str, offset: u64, max_bytes: usize) -> (String, u64, bool, bool) {
        let buffer = if stream == "stderr" { &self.stderr } else { &self.stdout };
        let guard = buffer.lock().unwrap_or_else(|e| e.into_inner());
        guard.read(offset, max_bytes)
    }

    pub fn write(&self, data: &str) -> Result<usize, String> {
        let mut guard = self.stdin.lock().unwrap_or_else(|e| e.into_inner());
        let stdin = guard.as_mut().ok_or_else(|| "STDIN_UNAVAILABLE".to_string())?;
        stdin
            .write_all(data.as_bytes())
            .map_err(|e| e.to_string())?;
        stdin.flush().map_err(|e| e.to_string())?;
        Ok(data.len())
    }

    pub fn exit_code(&self) -> Option<i32> {
        *self.exit_code.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn stop(&self) -> Result<Option<i32>, String> {
        {
            let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) => {
                    *self.exit_code.lock().unwrap_or_else(|e| e.into_inner()) = status.code();
                    return Ok(status.code());
                }
                None => {
                    child.kill().map_err(|e| e.to_string())?;
                    let status = child.wait().map_err(|e| e.to_string())?;
                    *self.exit_code.lock().unwrap_or_else(|e| e.into_inner()) = status.code();
                    return Ok(status.code());
                }
            }
        }
    }
}

pub struct ProcessRegistry {
    items: Mutex<std::collections::HashMap<String, Arc<ManagedProcess>>>,
}

impl ProcessRegistry {
    pub fn new() -> Self {
        ProcessRegistry {
            items: Mutex::new(std::collections::HashMap::new()),
        }
    }

    pub fn insert(&self, process: Arc<ManagedProcess>) {
        self.items
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(process.id.clone(), process);
    }

    pub fn get(&self, id: &str, app_id: &str, user_id: &str) -> Option<Arc<ManagedProcess>> {
        let guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .get(id)
            .filter(|item| item.app_id == app_id && item.user_id == user_id)
            .cloned()
    }

    pub fn stop_app(&self, app_id: &str) {
        let items: Vec<Arc<ManagedProcess>> = {
            let guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .values()
                .filter(|item| item.app_id == app_id)
                .cloned()
                .collect()
        };
        for item in items {
            let _ = item.stop();
        }
    }

    pub fn stop_user_app(&self, user_id: &str, app_id: &str) {
        let items: Vec<Arc<ManagedProcess>> = {
            let guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .values()
                .filter(|item| item.user_id == user_id && item.app_id == app_id)
                .cloned()
                .collect()
        };
        for item in items {
            let _ = item.stop();
        }
    }
}
