//! The toolya child process: spawn, deadline, capture, kill, with `READ_DEADLINE` and
//! `MUTATE_DEADLINE` as the only timeouts. Windows only — elsewhere every call fails with
//! `Internal` — and the child gets neither stdin nor the ADB environment.
//! It is created suspended and resumed only after joining the job object, and the job is
//! killed before the inherited pipes are joined, so neither escapes the deadline.
use crate::error::{ErrorCode, WireError};
use serde::Serialize;
use std::{
    collections::VecDeque,
    future::Future,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
pub const READ_DEADLINE: Duration = Duration::from_secs(30);
pub const MUTATE_DEADLINE: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, Serialize)]
pub struct Output {
    pub argv: Vec<String>,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}
impl Output {
    pub fn raw(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
    pub fn json(argv: Vec<String>, data: serde_json::Value) -> Self {
        Self {
            argv,
            exit_code: Some(0),
            stdout: serde_json::json!({"schema":1,"data":data}).to_string(),
            stderr: String::new(),
        }
    }
}
#[derive(Debug, Clone)]
pub struct ToolError {
    pub code: ErrorCode,
    pub output: Output,
}
impl ToolError {
    pub fn wire(self) -> WireError {
        let msg = match self.code {
            ErrorCode::ToolyaMissing => "Toolya executable was not found",
            ErrorCode::ToolyaTimeout => "Toolya exceeded its deadline",
            ErrorCode::Internal => "Toolya process supervision failed",
            _ => "Toolya exited unsuccessfully",
        };
        let mut result = WireError::from_output(self.code, msg, vec![self.output]);
        if self.code == ErrorCode::Internal {
            result
                .raw
                .push_str(concat!("\n", file!(), ": process supervision"));
        }
        result
    }
}
pub trait Tool: Send + Sync + 'static {
    fn run(
        &self,
        args: &[String],
        deadline: Duration,
    ) -> impl Future<Output = Result<Output, ToolError>> + Send;
}
pub fn argv(command: &str, rest: &[&str]) -> Vec<String> {
    let mut args = vec!["backend-v1".into(), command.into()];
    args.extend(rest.iter().map(|s| s.to_string()));
    args.push("--no-telemetry".into());
    args
}
#[derive(Clone)]
pub struct ToolyaProcess {
    executable: PathBuf,
}
impl ToolyaProcess {
    pub fn new(executable: impl Into<PathBuf>) -> Self {
        Self {
            executable: executable.into(),
        }
    }
}
struct Cancellation(Arc<AtomicBool>);
impl Drop for Cancellation {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}
impl Tool for ToolyaProcess {
    async fn run(&self, args: &[String], deadline: Duration) -> Result<Output, ToolError> {
        let exe = self.executable.clone();
        let args = args.to_vec();
        let failure_args = args.clone();
        let cancellation = Cancellation(Arc::new(AtomicBool::new(false)));
        let flag = cancellation.0.clone();
        match tokio::task::spawn_blocking(move || run_process(&exe, args, deadline, flag)).await {
            Ok(output) => output,
            Err(cause) => Err(ToolError {
                code: ErrorCode::Internal,
                output: Output {
                    argv: failure_args,
                    exit_code: None,
                    stdout: String::new(),
                    stderr: format!("{}:{}: {cause}", file!(), line!()),
                },
            }),
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::{io, mem, os::windows::io::AsRawHandle, process::Child};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject, TerminateJobObject,
        },
    };
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtResumeProcess(handle: HANDLE) -> i32;
    }
    pub struct Job(HANDLE);
    impl Job {
        pub fn new() -> io::Result<Self> {
            // SAFETY: null security/name are valid; Job exclusively owns the returned handle.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Self(handle);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { mem::zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let okay = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as *const _,
                    mem::size_of_val(&limits) as u32,
                )
            };
            if okay == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }
        pub fn assign_and_resume(&self, child: &Child) -> io::Result<()> {
            let handle = child.as_raw_handle();
            // The child is suspended, so it cannot create unowned descendants before assignment.
            if unsafe { AssignProcessToJobObject(self.0, handle) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let status = unsafe { NtResumeProcess(handle) };
            if status < 0 {
                return Err(io::Error::other(format!(
                    "NtResumeProcess NTSTATUS {status:#x}"
                )));
            }
            Ok(())
        }
        pub fn kill(&self) {
            unsafe { TerminateJobObject(self.0, 1) };
        }
    }
    impl Drop for Job {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }
}
fn capture(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}

fn run_process(
    executable: &Path,
    args: Vec<String>,
    deadline: Duration,
    cancelled: Arc<AtomicBool>,
) -> Result<Output, ToolError> {
    let started = Instant::now();
    let mut output = Output {
        argv: args.clone(),
        exit_code: None,
        stdout: String::new(),
        stderr: String::new(),
    };
    #[cfg(windows)]
    let job = windows::Job::new().map_err(|cause| {
        output.stderr = cause.to_string();
        ToolError {
            code: ErrorCode::Internal,
            output: output.clone(),
        }
    })?;
    let mut command = Command::new(executable);
    command
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("NATARTOS_ADB_HOST")
        .env_remove("ADB_SERVER_SOCKET")
        .env("DO_NOT_TRACK", "1")
        .env("TOOLYA_NO_TELEMETRY", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::{
            CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, CREATE_SUSPENDED,
        };
        command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | CREATE_SUSPENDED);
    }
    #[cfg(not(windows))]
    {
        let _ = (command, started, cancelled);
        output.stderr = "Windows job-object supervision is required".into();
        return Err(ToolError {
            code: ErrorCode::Internal,
            output,
        });
    }
    #[cfg(windows)]
    {
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(cause) => {
                let code = if cause.kind() == io::ErrorKind::NotFound {
                    ErrorCode::ToolyaMissing
                } else {
                    ErrorCode::ToolyaFailed
                };
                eprintln!("Could not launch toolya: {cause}");
                return Err(ToolError { code, output });
            }
        };
        if let Err(cause) = job.assign_and_resume(&child) {
            let _ = child.kill();
            let _ = child.wait();
            job.kill();
            output.stderr = cause.to_string();
            return Err(ToolError {
                code: ErrorCode::Internal,
                output,
            });
        }
        let stdout = capture(child.stdout.take().expect("piped stdout"));
        let stderr = capture(child.stderr.take().expect("piped stderr"));
        let mut failure = None;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    output.exit_code = status.code();
                    if !status.success() {
                        failure = Some(ErrorCode::ToolyaFailed);
                    }
                    break;
                }
                Err(_) => {
                    failure = Some(ErrorCode::Internal);
                    break;
                }
                Ok(None) => {}
            }
            if started.elapsed() >= deadline || cancelled.load(Ordering::Acquire) {
                failure = Some(ErrorCode::ToolyaTimeout);
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        // Descendants are killed even on normal parent exit, before waiting for inherited pipes.
        job.kill();
        let _ = child.wait();
        match (stdout.join(), stderr.join()) {
            (Ok(Ok(out)), Ok(Ok(err))) => {
                output.stdout = String::from_utf8_lossy(&out).into_owned();
                output.stderr = String::from_utf8_lossy(&err).into_owned();
            }
            _ => {
                failure = Some(ErrorCode::Internal);
            }
        }
        if let Some(code) = failure {
            Err(ToolError { code, output })
        } else {
            Ok(output)
        }
    }
}

#[derive(Clone, Default)]
pub struct ReplayTool {
    state: Arc<Mutex<ReplayState>>,
}
#[derive(Default)]
struct ReplayState {
    replies: VecDeque<Replay>,
    calls: Vec<Vec<String>>,
}
pub type ReplayEffect = Box<dyn FnOnce(&[String]) + Send>;
pub struct Replay {
    pub argv: Vec<String>,
    pub result: Result<Output, ToolError>,
    pub delay: Duration,
    pub effect: Option<ReplayEffect>,
}
impl ReplayTool {
    pub fn push(&self, argv: Vec<String>, data: serde_json::Value) {
        self.push_replay(Replay {
            result: Ok(Output::json(argv.clone(), data)),
            argv,
            delay: Duration::ZERO,
            effect: None,
        });
    }
    pub fn push_effect(&self, argv: Vec<String>, data: serde_json::Value, effect: ReplayEffect) {
        self.push_replay(Replay {
            result: Ok(Output::json(argv.clone(), data)),
            argv,
            delay: Duration::ZERO,
            effect: Some(effect),
        });
    }
    pub fn push_replay(&self, replay: Replay) {
        self.state.lock().unwrap().replies.push_back(replay);
    }
    pub fn calls(&self) -> Vec<Vec<String>> {
        self.state.lock().unwrap().calls.clone()
    }
    pub fn assert_finished(&self) {
        assert!(
            self.state.lock().unwrap().replies.is_empty(),
            "unconsumed replay outputs"
        );
    }
}
impl Tool for ReplayTool {
    async fn run(&self, args: &[String], deadline: Duration) -> Result<Output, ToolError> {
        let replay = {
            let mut state = self.state.lock().unwrap();
            state.calls.push(args.to_vec());
            state.replies.pop_front()
        };
        let Some(mut replay) = replay else {
            return Err(ToolError {
                code: ErrorCode::Internal,
                output: Output {
                    argv: args.to_vec(),
                    exit_code: None,
                    stdout: String::new(),
                    stderr: format!(
                        "{}:{}: unexpected ReplayTool invocation: {args:?}",
                        file!(),
                        line!()
                    ),
                },
            });
        };
        assert_eq!(
            replay.argv.len(),
            args.len(),
            "ReplayTool argv length mismatch"
        );
        for (expected, actual) in replay.argv.iter().zip(args) {
            match expected.as_str() {
                "<file>" => assert!(
                    Path::new(actual).is_file(),
                    "expected staged file: {actual}"
                ),
                "<dir>" => assert!(
                    Path::new(actual).is_dir(),
                    "expected staged directory: {actual}"
                ),
                "<path>" => assert!(!actual.is_empty(), "expected path"),
                _ => assert_eq!(expected, actual, "ReplayTool argv mismatch"),
            }
        }
        if let Some(effect) = replay.effect.take() {
            effect(args);
        }
        if replay.delay > deadline {
            tokio::time::sleep(deadline).await;
            let mut output = match replay.result {
                Ok(out) => out,
                Err(fail) => fail.output,
            };
            output.exit_code = None;
            return Err(ToolError {
                code: ErrorCode::ToolyaTimeout,
                output,
            });
        }
        tokio::time::sleep(replay.delay).await;
        match &mut replay.result {
            Ok(out) => out.argv = args.to_vec(),
            Err(fail) => fail.output.argv = args.to_vec(),
        };
        replay.result
    }
}
