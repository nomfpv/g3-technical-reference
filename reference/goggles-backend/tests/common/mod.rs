#![allow(dead_code)]
use gogglesctl_backend::{
    dispatch::{Backend, Config, preflight},
    error::ErrorCode,
    package::Stage,
    protocol::Request,
    tool::{Output, Replay, ReplayTool, ToolError, argv},
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}
pub fn healthy() -> Value {
    // `healthy` has to carry a graded firmware verdict: since the pin landed (`FIRMWARE-PIN.md`),
    // both install paths refuse an unobserved build as `E_STATE_UNKNOWN` before any write, so a
    // status without `device.firmware` is not a healthy device any more, it is an unobserved one.
    json!({"status":{"device":{"present":true,"serial":"test-serial","build":"v01.00.1600","firmware":{"pin":"match","expected":"1600","observed":"ro.build.display.id=Some(\"v01.00.1600\"), ro.build.version.incremental=unreadable"}},"session":{"adb":true,"uid":0,"selinux":"enforcing","exec_probe":true},"platform":{"installed":true,"version":"v0.1.0","bootcount_pending":false,"safe_mode":false}},"generation":"old","loaded":[]})
}
pub fn absent() -> Value {
    let mut status = healthy();
    status["status"]["device"]["present"] = json!(false);
    status["status"]["session"]["adb"] = json!(false);
    status
}
/// argv the test backends run the preflight gate with. It goes through a clone of the same
/// `ReplayTool`, so its place in `calls()` relative to `backup` and `safe on` is observable.
pub fn preflight_argv() -> Vec<String> {
    vec!["preflight.ps1".into(), "-Json".into()]
}
pub fn backend() -> Backend<ReplayTool> {
    let tool = ReplayTool::default();
    Backend::new(
        tool.clone(),
        Config {
            health_deadline: Duration::from_secs(60),
            poll_interval: Duration::from_secs(1),
            preflight: std::sync::Arc::new(preflight::Command {
                tool,
                argv: preflight_argv(),
            }),
            ..Default::default()
        },
    )
}
/// A `scripts/preflight.ps1 -Json` document in the shape the script prints, with the pinned row
/// names and one result per row. Summary and exit code follow the script's own rule.
pub fn preflight_document(results: [&str; 9]) -> (Value, i32) {
    let count = |word: &str| results.iter().filter(|r| **r == word).count();
    let exit = i32::from(count("FAIL") + count("UNKNOWN") > 0);
    let checks: Vec<Value> = preflight::ROWS
        .iter()
        .zip(results)
        .map(|((id, check), result)| {
            json!({"id":id,"check":check,"result":result,"observed":format!("row {id} observed"),
                   "command":"","device_command":"","device_command_verified":true,"note":""})
        })
        .collect();
    let doc = json!({"schema":1,"generated_utc":"2026-12-07T00:00:00Z","host":"test","powershell":"5.1",
        "adb":{"path":null,"version":"not found","devices":[]},
        "params":{"json":true,"skip_space":false},"checks":checks,
        "summary":{"pass":count("PASS"),"fail":count("FAIL"),"unknown":count("UNKNOWN"),"skipped":count("SKIP"),"exit_code":exit},
        "warnings":[]});
    (doc, exit)
}
/// Queue the gate's reply: `stdout` verbatim with `exit_code`. A non-zero exit is an `Err`, the
/// way `ToolyaProcess` reports the script's normal refusal exit.
pub fn preflight_raw(be: &Backend<ReplayTool>, stdout: String, exit: Option<i32>) {
    let output = Output {
        argv: preflight_argv(),
        exit_code: exit,
        stdout,
        stderr: String::new(),
    };
    let result = match exit {
        Some(0) => Ok(output),
        Some(_) => Err(ToolError {
            code: ErrorCode::ToolyaFailed,
            output,
        }),
        None => Err(ToolError {
            code: ErrorCode::ToolyaMissing,
            output,
        }),
    };
    be.tool.push_replay(Replay {
        argv: preflight_argv(),
        result,
        delay: Duration::ZERO,
        effect: None,
    });
}
pub fn preflight_results(be: &Backend<ReplayTool>, results: [&str; 9]) {
    let (doc, exit) = preflight_document(results);
    preflight_raw(be, doc.to_string(), Some(exit));
}
/// All nine rows PASS, exit 0: the only reply that opens the gate.
pub fn preflight_passed(be: &Backend<ReplayTool>) {
    preflight_results(be, ["PASS"; 9]);
}
pub async fn request(be: &Backend<ReplayTool>, value: Value) -> Value {
    let request = Request::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
    serde_json::to_value(be.handle(request).await).unwrap()
}
pub fn observe(be: &Backend<ReplayTool>, data: Value) {
    be.tool.push(argv("status", &[]), data);
}
pub fn ack(be: &Backend<ReplayTool>, command: &str, args: &[&str]) {
    be.tool.push(argv(command, args), json!({}));
}
/// argv of the backup both install transactions take before `safe on`. The platform path hands
/// over its staged manifest, which the replay checks is a real file.
pub fn backup_args<'a>(kind: &'a str, version: &'a str) -> Vec<&'a str> {
    let mut args = vec!["--kind", kind, "--version", version];
    if kind == "platform.install" {
        args.extend(["--manifest", "<file>"]);
    }
    args
}
/// A verified backup reply, in the shape the toolya `backup` verb prints.
pub fn backed_up(be: &Backend<ReplayTool>, kind: &str, version: &str) {
    be.tool.push(
        argv("backup", &backup_args(kind, version)),
        json!({"txid":"tx-1790000000-0","verified":true,"items":3,"restore":"/data/local/tmp/natartos-restore.sh"}),
    );
}
pub fn fail(be: &Backend<ReplayTool>, command: &str, args: &[&str], code: ErrorCode) {
    let args = argv(command, args);
    be.tool.push_replay(Replay {
        argv: args.clone(),
        result: Err(ToolError {
            code,
            output: Output {
                argv: args,
                exit_code: Some(1),
                stdout: "partial stdout\r\n".into(),
                stderr: "partial stderr\n".into(),
            },
        }),
        delay: Duration::ZERO,
        effect: None,
    });
}
pub fn plugin(descriptor: Option<&[u8]>) -> Stage {
    let stage = Stage::new().unwrap();
    stage
        .write("x.so", &std::fs::read(fixture("valid.so")).unwrap())
        .unwrap();
    if let Some(bytes) = descriptor {
        stage.write("x.json", bytes).unwrap();
    }
    stage
}
pub fn plugin_request(stage: &Stage) -> Value {
    json!({"cmd":"plugin.install","path":stage.path().join("x.so"),"confirm":"x","safe_mode_first":true})
}
pub fn offline_package() -> Stage {
    let stage = Stage::new().unwrap();
    // `package::prepare` pins the loader and `/vendor/natartos/inject.sh` to the bundled bytes,
    // so this fixture has to ship exactly those; a stub of either is no longer a conforming
    // package. `fixture("valid.so")` stays for plugin packages, which are arbitrary by design.
    let bundled = |name: &str| {
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("references/natartos-offline/{name}")))
            .unwrap()
    };
    let elf = bundled("natartos_loader.so");
    let script = bundled("inject.sh");
    stage.write("natartos_loader.so", &elf).unwrap();
    stage.write("inject.sh", &script).unwrap();
    let art = |file: &str, bytes: &[u8], mode: &str| json!({"file":file,"device_path":format!("/vendor/natartos/{file}"),"sha256":gogglesctl_backend::probe::sha256(bytes),"mode":mode});
    let manifest = json!({"schema":1,"natartos_version":"v0.1.0","loader":art("natartos_loader.so",&elf,"0644"),"files":[art("inject.sh",&script,"0755")],"mods":[]});
    stage
        .write("manifest.json", &serde_json::to_vec(&manifest).unwrap())
        .unwrap();
    stage
}
pub fn no_calls(be: &Backend<ReplayTool>) {
    assert!(be.tool.calls().is_empty());
    be.tool.assert_finished();
}
