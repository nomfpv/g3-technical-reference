#![cfg(windows)]
use gogglesctl_backend::{
    error::ErrorCode,
    package::Stage,
    tool::{Tool, ToolyaProcess},
};
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::OnceLock,
    time::{Duration, Instant},
};

fn helper() -> PathBuf {
    static HELPER: OnceLock<PathBuf> = OnceLock::new();
    HELPER.get_or_init(||{
        let directory=std::env::temp_dir().join(format!("gogglesctl-process-fixture-{}",std::process::id()));std::fs::create_dir_all(&directory).unwrap();
        let source=directory.join("fixture.rs");let executable=directory.join("fixture.exe");
        std::fs::write(&source,r#"
use std::{io::Write,process::{Command,Stdio},time::Duration};
fn main(){
    let args:Vec<String>=std::env::args().collect();
    if args.iter().any(|a|a=="grandchild"){loop{std::thread::sleep(Duration::from_secs(60));}}
    let me=std::env::current_exe().unwrap();let mut command=Command::new(&me);command.arg("grandchild").stdin(Stdio::null()).stdout(Stdio::inherit()).stderr(Stdio::inherit());
    use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);
    let child=command.spawn().unwrap();
    std::fs::write(me.with_extension("pids.tmp"),format!("{} {}",std::process::id(),child.id())).unwrap();
    std::fs::rename(me.with_extension("pids.tmp"),me.with_extension("pids")).unwrap();
    println!("partial stdout");std::io::stdout().flush().unwrap();eprintln!("partial stderr");
    if args.iter().any(|a|a=="normal"){return;}
    loop{std::thread::sleep(Duration::from_secs(60));}
}
"#).unwrap();
        let result=Command::new("rustc").arg("--edition=2024").arg(&source).arg("-o").arg(&executable).output().unwrap();assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));executable
    }).clone()
}
fn copy_helper() -> (Stage, PathBuf) {
    let stage = Stage::new().unwrap();
    let path = stage.path().join("fake-toolya.exe");
    std::fs::copy(helper(), &path).unwrap();
    (stage, path)
}
fn pids(path: &std::path::Path) -> Vec<u32> {
    std::fs::read_to_string(path.with_extension("pids"))
        .unwrap()
        .split_whitespace()
        .map(|s| s.parse().unwrap())
        .collect()
}
fn gone(pid: u32) -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, WAIT_OBJECT_0},
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    };
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return true;
    }
    let result = unsafe { WaitForSingleObject(handle, 0) };
    unsafe { CloseHandle(handle) };
    result == WAIT_OBJECT_0
}
fn assert_tree_gone(ids: &[u32]) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while ids.iter().any(|id| !gone(*id)) {
        assert!(
            Instant::now() < deadline,
            "surviving fixture process: {ids:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[tokio::test]
async fn timeout_kills_descendants_and_keeps_both_partial_streams() {
    let (_stage, path) = copy_helper();
    let tool = ToolyaProcess::new(&path);
    let failure = tool.run(&[], Duration::from_millis(500)).await.unwrap_err();
    assert_eq!(failure.code, ErrorCode::ToolyaTimeout);
    assert!(failure.output.stdout.contains("partial stdout"));
    assert!(failure.output.stderr.contains("partial stderr"));
    assert_tree_gone(&pids(&path));
}
#[tokio::test]
async fn normal_exit_also_kills_children_holding_output_pipes() {
    let (_stage, path) = copy_helper();
    let result = ToolyaProcess::new(&path)
        .run(&["normal".into()], Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(result.exit_code, Some(0));
    assert_tree_gone(&pids(&path));
}
#[test]
fn backend_crash_closes_the_job_and_kills_its_tree() {
    let (_stage, path) = copy_helper();
    let mut command = Command::new(env!("CARGO_BIN_EXE_gogglesctl-backend"));
    command
        .arg("--toolya")
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    use std::os::windows::process::CommandExt;
    command.creation_flags(0x08000000);
    let mut backend = command.spawn().unwrap();
    backend
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"{\"cmd\":\"status\"}\n")
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !path.with_extension("pids").exists() {
        if Instant::now() >= deadline {
            let _ = backend.kill();
            let _ = backend.wait();
            panic!("fixture did not start");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let ids = pids(&path);
    backend.kill().unwrap();
    backend.wait().unwrap();
    assert_tree_gone(&ids);
}
