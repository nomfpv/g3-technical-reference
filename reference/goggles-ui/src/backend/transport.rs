//! Line transports the worker drives, and the real child process (BRIEF §10.4).
//! Blocking by design: transports live on the worker thread, never on the UI thread.
use super::job::Job;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub enum Recv {
    /// One stdout line (newline stripped) plus stderr captured since the last take.
    Line { stdout: String, stderr: String },
    /// The process exited. Carries stderr captured since the last take.
    Exit { code: Option<i32>, stderr: String },
    /// Nothing yet within the wait slice.
    Pending,
}

pub trait Transport: Send {
    /// Shown in the rail footer and in Activity details.
    fn name(&self) -> String;
    fn start(&mut self) -> Result<(), String>;
    fn write_line(&mut self, line: &str) -> Result<(), String>;
    /// Wait at most `wait` for the next reply. Never longer: the worker slices
    /// time so it can honour deadlines and Reconnect.
    fn recv(&mut self, wait: Duration) -> Recv;
    /// stderr captured since the last take, outside any reply.
    fn take_stderr(&mut self) -> String {
        String::new()
    }
    fn stop(&mut self);
}

pub(super) const BACKEND_EXE: &str = "g3workbench-backend.exe";
const DEV_BACKEND_EXE: &str = "gogglesctl-backend.exe";

/// An explicit override wins, including when it fails. Otherwise search for the
/// bundled backend, then for development builds near the app and on PATH.
pub fn resolve_backend(override_path: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = override_path {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        return Err(format!(
            "{} does not exist (set as the backend path)",
            p.display()
        ));
    }
    let exe = std::env::current_exe().ok();
    discover_backend(
        exe.as_deref().and_then(Path::parent),
        std::env::var_os("PATH").as_deref(),
    )
}

fn discover_backend(app_dir: Option<&Path>, path: Option<&OsStr>) -> Result<PathBuf, String> {
    let mut searched = Vec::new();
    if let Some(dir) = app_dir {
        let runtime = dir.join("runtime");
        for candidate in [
            runtime.join(BACKEND_EXE),
            dir.join(DEV_BACKEND_EXE),
            runtime.join(DEV_BACKEND_EXE),
        ] {
            if candidate.is_file() {
                return Ok(candidate);
            }
            searched.push(candidate.display().to_string());
        }
    }
    if let Some(path) = path {
        for dir in std::env::split_paths(path) {
            let p = dir.join(DEV_BACKEND_EXE);
            if p.is_file() {
                return Ok(p);
            }
        }
        searched.push(format!("{DEV_BACKEND_EXE} on PATH"));
    }
    if searched.is_empty() {
        return Err(format!(
            "{BACKEND_EXE} not found. App directory and PATH unavailable"
        ));
    }
    Err(format!(
        "{BACKEND_EXE} not found. Looked in: {}",
        searched.join("; ")
    ))
}

enum Out {
    Line(String),
    Eof,
}

/// The backend child: no console window, own process group,
/// inside a kill-on-close job.
pub struct ProcessTransport {
    path: Option<PathBuf>,
    resolve_error: Option<String>,
    child: Option<Child>,
    job: Option<Job>,
    stdin: Option<ChildStdin>,
    lines: Option<Receiver<Out>>,
    stderr: Arc<Mutex<String>>,
    exit: Option<Option<i32>>,
}

impl ProcessTransport {
    pub fn new(override_path: Option<&Path>) -> Self {
        let (path, resolve_error) = match resolve_backend(override_path) {
            Ok(p) => (Some(p), None),
            Err(e) => (None, Some(e)),
        };
        Self {
            path,
            resolve_error,
            child: None,
            job: None,
            stdin: None,
            lines: None,
            stderr: Arc::default(),
            exit: None,
        }
    }

    fn take(&self) -> String {
        self.stderr
            .lock()
            .map(|mut s| std::mem::take(&mut *s))
            .unwrap_or_default()
    }

    /// stdout hit EOF: the process is ending. Give it a moment to report a code.
    fn reap(&mut self) -> Recv {
        if self.exit.is_none() {
            let mut code = None;
            if let Some(c) = self.child.as_mut() {
                let until = Instant::now() + Duration::from_millis(500);
                loop {
                    match c.try_wait() {
                        Ok(Some(st)) => {
                            code = st.code();
                            break;
                        }
                        Ok(None) if Instant::now() < until => {
                            std::thread::sleep(Duration::from_millis(10))
                        }
                        _ => break,
                    }
                }
            }
            // Let the stderr reader drain what the process wrote last.
            std::thread::sleep(Duration::from_millis(50));
            self.exit = Some(code);
        }
        Recv::Exit {
            code: self.exit.flatten(),
            stderr: self.take(),
        }
    }
}

impl Transport for ProcessTransport {
    fn name(&self) -> String {
        match &self.path {
            Some(p) => p.display().to_string(),
            None => BACKEND_EXE.to_owned(),
        }
    }

    fn start(&mut self) -> Result<(), String> {
        let path = match &self.path {
            Some(p) => p.clone(),
            None => {
                return Err(self
                    .resolve_error
                    .clone()
                    .unwrap_or_else(|| format!("{BACKEND_EXE} not found")))
            }
        };
        let mut cmd = Command::new(&path);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = path.parent() {
            cmd.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Could not start {}: {e}", path.display()))?;
        let job = match Job::adopt(&child) {
            Ok(j) => j,
            Err(e) => {
                // Without the job the backend could outlive the UI. Refuse to run it.
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "Started {} but could not bind it to the app: {e}",
                    path.display()
                ));
            }
        };

        let (tx, rx) = mpsc::channel();
        if let Some(out) = child.stdout.take() {
            std::thread::Builder::new()
                .name("backend-stdout".into())
                .spawn(move || {
                    let mut r = BufReader::new(out);
                    let mut buf = Vec::new();
                    loop {
                        buf.clear();
                        match r.read_until(b'\n', &mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {
                                while matches!(buf.last(), Some(b'\n' | b'\r')) {
                                    buf.pop();
                                }
                                if tx
                                    .send(Out::Line(String::from_utf8_lossy(&buf).into_owned()))
                                    .is_err()
                                {
                                    return;
                                }
                            }
                        }
                    }
                    let _ = tx.send(Out::Eof);
                })
                .map_err(|e| e.to_string())?;
        }
        if let Some(mut err) = child.stderr.take() {
            let sink = Arc::clone(&self.stderr);
            std::thread::Builder::new()
                .name("backend-stderr".into())
                .spawn(move || {
                    let mut buf = [0u8; 4096];
                    while let Ok(n) = err.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        if let Ok(mut s) = sink.lock() {
                            s.push_str(&String::from_utf8_lossy(&buf[..n]));
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
        }
        self.stdin = child.stdin.take();
        self.lines = Some(rx);
        self.child = Some(child);
        self.job = Some(job);
        self.exit = None;
        Ok(())
    }

    fn write_line(&mut self, line: &str) -> Result<(), String> {
        let stdin = self.stdin.as_mut().ok_or("stdin is closed")?;
        stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.write_all(b"\n"))
            .and_then(|_| stdin.flush())
            .map_err(|e| format!("write to backend stdin failed: {e}"))
    }

    fn recv(&mut self, wait: Duration) -> Recv {
        if self.exit.is_some() {
            return self.reap();
        }
        let Some(rx) = self.lines.as_ref() else {
            std::thread::sleep(wait);
            return Recv::Pending;
        };
        let got = if wait.is_zero() {
            rx.try_recv()
                .map_err(|e| matches!(e, mpsc::TryRecvError::Disconnected))
        } else {
            rx.recv_timeout(wait)
                .map_err(|e| matches!(e, RecvTimeoutError::Disconnected))
        };
        match got {
            Ok(Out::Line(stdout)) => Recv::Line {
                stdout,
                stderr: self.take(),
            },
            Ok(Out::Eof) | Err(true) => self.reap(),
            Err(false) => Recv::Pending,
        }
    }

    fn take_stderr(&mut self) -> String {
        self.take()
    }

    /// Close stdin, wait up to 2 s, then terminate the job (BRIEF §10.4).
    fn stop(&mut self) {
        self.stdin = None;
        if let Some(mut c) = self.child.take() {
            let until = Instant::now() + Duration::from_secs(2);
            while Instant::now() < until {
                if let Ok(Some(_)) = c.try_wait() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            if let Ok(None) = c.try_wait() {
                if let Some(j) = &self.job {
                    j.terminate();
                }
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        self.job = None;
        self.lines = None;
    }
}

impl Drop for ProcessTransport {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn packaged_backend_precedes_all_legacy_development_locations() {
        let root = std::env::temp_dir().join(format!("g3workbench-discovery-{}", uuid::Uuid::new_v4()));
        let app = root.join("app");
        let runtime = app.join("runtime");
        let path_dir = root.join("dev");
        fs::create_dir_all(&runtime).unwrap();
        fs::create_dir_all(&path_dir).unwrap();
        let path = std::env::join_paths([&path_dir]).unwrap();
        let candidates = [
            runtime.join(BACKEND_EXE),
            app.join(DEV_BACKEND_EXE),
            runtime.join(DEV_BACKEND_EXE),
            path_dir.join(DEV_BACKEND_EXE),
        ];
        for candidate in &candidates {
            fs::write(candidate, "").unwrap();
        }

        assert_eq!(
            resolve_backend(Some(&candidates[1])).unwrap(),
            candidates[1]
        );
        let missing = root.join("missing.exe");
        assert!(resolve_backend(Some(&missing))
            .unwrap_err()
            .contains(&missing.display().to_string()));
        for candidate in candidates {
            assert_eq!(
                discover_backend(Some(&app), Some(&path)).unwrap(),
                candidate
            );
            fs::remove_file(candidate).unwrap();
        }
        let error = discover_backend(Some(&app), Some(&path)).unwrap_err();
        assert!(error.contains(BACKEND_EXE));
        assert!(error.contains(DEV_BACKEND_EXE));
        fs::remove_dir_all(root).unwrap();
    }
}
