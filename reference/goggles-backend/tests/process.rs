use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;

struct Backend(Child);
impl Drop for Backend {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn binary_flushes_in_order_while_stdin_is_open_and_exits_on_eof() {
    // No CREATE_NO_WINDOW flag: the executable itself must be a Windows GUI subsystem binary.
    let mut backend = Backend(
        Command::new(env!("CARGO_BIN_EXE_gogglesctl-backend"))
            .args(["--toolya", "C:\\gogglesctl-test-missing\\toolya.exe"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let stdout = backend.0.stdout.take().unwrap();
    let (sender, receiver) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let mut input = backend.0.stdin.take().unwrap();
    for (request, expected_code) in [
        ("not json", Some("E_BAD_REQUEST")),
        (r#"{"cmd":"missing"}"#, Some("E_UNKNOWN_CMD")),
        (r#"{"cmd":"status"}"#, None),
        (r#"{"cmd":"status"}"#, None),
    ] {
        writeln!(input, "{request}").unwrap();
        input.flush().unwrap();
        let line = receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("response before stdin closes")
            .unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        match expected_code {
            Some(code) => assert_eq!(reply["error"]["code"], code),
            None => assert_eq!(reply["ok"], true),
        }
    }
    drop(input);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(exit) = backend.0.try_wait().unwrap() {
            assert!(exit.success());
            break;
        }
        assert!(Instant::now() < deadline, "backend did not exit after EOF");
        thread::sleep(Duration::from_millis(10));
    }
    reader.join().unwrap();
    assert!(
        receiver.try_recv().is_err(),
        "unsolicited response after EOF"
    );
    let mut diagnostics = String::new();
    backend
        .0
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut diagnostics)
        .unwrap();
    assert!(!diagnostics.contains("panicked"));
}

#[cfg(windows)]
#[test]
fn windows_binary_has_the_no_console_subsystem() {
    let image = std::fs::read(env!("CARGO_BIN_EXE_gogglesctl-backend")).unwrap();
    assert_eq!(&image[..2], b"MZ");
    let pe = u32::from_le_bytes(image[0x3c..0x40].try_into().unwrap()) as usize;
    assert_eq!(&image[pe..pe + 4], b"PE\0\0");
    let optional_header = pe + 24;
    let subsystem = u16::from_le_bytes(
        image[optional_header + 68..optional_header + 70]
            .try_into()
            .unwrap(),
    );
    assert_eq!(
        subsystem, 2,
        "IMAGE_SUBSYSTEM_WINDOWS_GUI prevents a console window"
    );
}
