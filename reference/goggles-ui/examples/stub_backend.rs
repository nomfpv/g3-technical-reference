//! A stand-in for `gogglesctl-backend.exe`, for testing the UI's process
//! transport (BRIEF §11 criteria 2, 3, 8). Speaks the frozen §2 protocol.
//! Never touches a device.
//!
//!   cargo build --example stub_backend
//!   set GOGGLES_BACKEND=target\debug\examples\stub_backend.exe
//!
//! Behaviour is chosen with STUB_MODE:
//!   ready (default) | no-device | no-adb | no-privilege | no-platform | bootcount
//!   hang            never answers
//!   garbage         answers status with a malformed line
//!   exit-after-1    exits with code 3 after the first request
use serde_json::{json, Value};
use std::io::{BufRead, Write};

fn status(mode: &str) -> Value {
    let device = json!({"present":true,"serial":"29020STUB","build":"V01.02.0300"});
    let root = json!({"adb":true,"uid":0,"selinux":"permissive","exec_probe":true});
    let none = json!({"installed":false,"version":"","bootcount_pending":false,"safe_mode":false});
    let inst =
        json!({"installed":true,"version":"v0.1.0","bootcount_pending":false,"safe_mode":false});
    let no_ses = json!({"adb":false,"uid":-1,"selinux":"","exec_probe":false});
    match mode {
        "no-device" => {
            json!({"device":{"present":false,"serial":"","build":""},"session":no_ses,"platform":none})
        }
        "no-adb" => json!({"device":device,"session":no_ses,"platform":none}),
        "no-privilege" => {
            json!({"device":device,"session":{"adb":true,"uid":2000,"selinux":"enforcing","exec_probe":false},"platform":none})
        }
        "no-platform" => json!({"device":device,"session":root,"platform":none}),
        "bootcount" => {
            json!({"device":device,"session":root,"platform":{"installed":true,"version":"v0.1.0","bootcount_pending":true,"safe_mode":true}})
        }
        _ => json!({"device":device,"session":root,"platform":inst}),
    }
}

fn main() {
    let mode = std::env::var("STUB_MODE").unwrap_or_else(|_| "ready".into());
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    eprintln!("stub backend started, mode={mode}");
    let mut n = 0;
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        n += 1;
        eprintln!("got request {n}: {line}");
        if mode == "hang" {
            continue;
        }
        let req: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let cmd = req.get("cmd").and_then(Value::as_str).unwrap_or("");
        let reply = match cmd {
            "status" if mode == "garbage" => "this is not json".to_owned(),
            "status" => json!({"ok":true,"data":status(&mode)}).to_string(),
            "mods.list" => json!({"ok":true,"data":[]}).to_string(),
            "logs.tail" => json!({"ok":true,"data":[]}).to_string(),
            _ => json!({"ok":false,"error":{"code":"E_STUB_UNSUPPORTED","msg":format!("The stub does not implement {cmd}"),"raw":line}}).to_string(),
        };
        std::thread::sleep(std::time::Duration::from_millis(80));
        let _ = writeln!(out, "{reply}");
        let _ = out.flush();
        if mode == "exit-after-1" {
            eprintln!("exiting on purpose");
            std::process::exit(3);
        }
    }
    eprintln!("stdin closed, exiting");
}
