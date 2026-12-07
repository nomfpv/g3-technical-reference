//! The dry run is the only part of the service the owner can exercise with no headset
//! attached: `--plan` answers each request with the argv it would run and the offline
//! validation evidence it would act on, and spawns nothing at all. `tests/domain.rs` pins
//! that decision inside the library; these tests pin it over the real process boundary,
//! because the dry run is also a promise to the user about a *configured* device — the
//! ordinary install/uninstall/mod/safe-mode commands must name their arguments and refuse a
//! missing typed word without opening a USB interface. The `--toolya` path is deliberately
//! nonexistent: a plan that quietly ran a tool would answer `E_TOOLYA_MISSING`, and a plan
//! that quietly called a device would not answer at all.
mod common;

use common::fixture;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

/// No tool exists here, and nothing in plan mode may look for one.
const MISSING_TOOLYA: &str = r"C:\gogglesctl-test-missing\toolya.exe";
/// Replies are queued by the reader thread; 10 s is the same budget `tests/process.rs` allows a
/// response, and it is generous for work that does no I/O beyond one fixture read.
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

/// The backend under test, driven as the UI drives it: one JSON line in, one envelope out.
struct Plan {
    child: Child,
    input: Option<ChildStdin>,
    replies: Receiver<std::io::Result<String>>,
}

impl Plan {
    fn start() -> Self {
        // No CREATE_NO_WINDOW flag: the executable itself is a Windows GUI subsystem binary.
        let mut child = Command::new(env!("CARGO_BIN_EXE_gogglesctl-backend"))
            .args(["--toolya", MISSING_TOOLYA, "--plan"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("backend binary spawns");
        let stdout = child.stdout.take().unwrap();
        let (sender, replies) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let input = child.stdin.take();
        Self {
            child,
            input,
            replies,
        }
    }

    /// One request, one reply, in order — the same guarantee the contract makes to the UI.
    fn ask(&mut self, request: Value) -> Value {
        let input = self.input.as_mut().expect("stdin is open until finish");
        writeln!(input, "{request}").unwrap();
        input.flush().unwrap();
        let line = self
            .replies
            .recv_timeout(REPLY_TIMEOUT)
            .unwrap_or_else(|_| panic!("no dry-run reply to {request}"))
            .unwrap();
        serde_json::from_str(&line).unwrap_or_else(|_| panic!("reply is not JSON: {line}"))
    }

    /// EOF must drain and exit cleanly, with nothing left over and no panic on stderr.
    fn finish(mut self) {
        drop(self.input.take());
        let deadline = Instant::now() + REPLY_TIMEOUT;
        loop {
            if let Some(exit) = self.child.try_wait().unwrap() {
                assert!(exit.success(), "plan session exited with {exit}");
                break;
            }
            assert!(Instant::now() < deadline, "backend did not exit after EOF");
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            self.replies.try_recv().is_err(),
            "unsolicited reply after EOF"
        );
        let mut diagnostics = String::new();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut diagnostics)
            .unwrap();
        assert!(
            !diagnostics.contains("panicked"),
            "backend panicked during the dry run: {diagnostics}"
        );
    }
}

/// The backend gets killed if a test fails mid-conversation, so a broken test cannot leave a
/// process holding the fixtures open.
impl Drop for Plan {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The argv the toolya child would receive, spelled the way the backend spells it: the
/// `backend-v1` surface, the command, its arguments, then the mandatory telemetry opt-out.
fn toolya(words: &[&str]) -> Value {
    let mut argv = vec!["backend-v1"];
    argv.extend_from_slice(words);
    argv.push("--no-telemetry");
    json!(argv)
}

/// The dry run answers `{"argv":[…],"validation":…}`; every caller reads those two keys, so a
/// reply that stopped being a v1 success envelope fails before its arguments do.
fn data_of(reply: Value, request: &str) -> Value {
    assert_eq!(reply["ok"], true, "{request} answered {reply}");
    assert!(
        reply.get("error").is_none(),
        "a successful dry run must not carry an error body: {reply}"
    );
    let data = reply["data"].clone();
    assert!(data["argv"].is_array(), "{request} named no argv: {reply}");
    assert!(
        data.get("validation").is_some(),
        "{request} omitted validation evidence: {reply}"
    );
    data
}

fn code(reply: &Value) -> String {
    reply["error"]["code"]
        .as_str()
        .unwrap_or_else(|| panic!("expected a typed failure code in {reply}"))
        .into()
}

/// `path` as the wire takes it: a Windows string, never a `Path`.
fn wire_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The offline distribution the dry run validates: the release reference tree this repository
/// ships, not the `<backend exe directory>/natartos-dist` default, which does not exist in a
/// test build.
fn offline_distribution() -> String {
    wire_path(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("references")
            .join("natartos-offline"),
    )
}

fn missing_distribution() -> String {
    let path = PathBuf::from(offline_distribution());
    wire_path(&path.with_file_name("natartos-offline-absent"))
}

#[test]
fn dry_run_validates_a_plugin_offline_and_names_the_install_it_would_run() {
    let mut plan = Plan::start();

    // Validation is the only command that answers with no argv: it reads the fixture's bytes.
    let validate = data_of(
        plan.ask(json!({"cmd":"plugin.validate","path":wire_path(&fixture("valid.so"))})),
        "plugin.validate",
    );
    assert_eq!(
        validate["argv"],
        json!([]),
        "validation runs no tool: {validate}"
    );
    let report = &validate["validation"];
    assert_eq!(report["valid"], true, "{report}");
    assert_eq!(report["id"], "valid", "the fallback id is the file stem");
    assert_eq!(report["abi"], "natartos");
    assert_eq!(report["machine"], "aarch64");
    assert_eq!(report["has_descriptor"], false);
    assert_eq!(
        report["warnings"],
        json!(["no descriptor"]),
        "a missing descriptor is a warning, not a refusal"
    );
    assert!(
        report["exports"]
            .as_array()
            .unwrap()
            .contains(&json!("natartos_mod_init")),
        "the entry point is exported: {report}"
    );

    // The same offline check, refusing: evidence is payload data, so the envelope stays ok.
    let refused = data_of(
        plan.ask(json!({
            "cmd":"plugin.validate",
            "path":wire_path(&fixture("valid.so")),
            "sha256":"0".repeat(64)
        })),
        "plugin.validate with a wrong hash",
    );
    assert_eq!(refused["validation"]["valid"], false, "{refused}");
    assert_eq!(refused["validation"]["reason_code"], "E_PLUGIN_HASH_MISMATCH");
    assert_eq!(refused["validation"]["id"], "valid");

    // Install: validation, then the confirmation, then the argv the transaction would run.
    let install = data_of(
        plan.ask(json!({
            "cmd":"plugin.install",
            "path":wire_path(&fixture("valid.so")),
            "confirm":"valid"
        })),
        "plugin.install",
    );
    assert_eq!(install["validation"]["valid"], true, "{install}");
    assert_eq!(
        install["argv"],
        json!([
            toolya(&["status"]),
            // The backup names the command it protects, not the reference class.
            toolya(&["backup", "--kind", "plugin.install", "--version", "valid"]),
            toolya(&["safe", "on"]),
            // No descriptor fixture, so no staged descriptor is pushed beside the shared object.
            toolya(&["push", "<staged-plugin.so>"]),
            toolya(&["safe", "off"]),
            toolya(&["start"]),
            toolya(&["status"]),
            toolya(&["logs"]),
        ]),
        "plugin.install arguments: {install}"
    );

    plan.finish();
}

#[test]
fn dry_run_names_the_platform_state_and_mod_arguments_without_a_device() {
    let mut plan = Plan::start();

    let install = data_of(
        plan.ask(json!({
            "cmd":"platform.install",
            "confirm":"install",
            "local":offline_distribution()
        })),
        "platform.install",
    );
    assert_eq!(
        install["argv"],
        json!([
            toolya(&["status"]),
            // The version comes from the validated manifest, so the dry run names the release
            // the user selected rather than a placeholder.
            toolya(&[
                "backup",
                "--kind",
                "platform.install",
                "--version",
                "v0.1.0",
                "--manifest",
                "<staged-manifest>",
            ]),
            toolya(&["safe", "on"]),
            toolya(&["install", "--local", "<validated-package>", "--yes"]),
            toolya(&["safe", "off"]),
            toolya(&["start"]),
            toolya(&["status"]),
            toolya(&["logs"]),
        ]),
        "platform.install arguments: {install}"
    );
    assert_eq!(
        install["validation"],
        Value::Null,
        "platform.install validates no plugin"
    );

    let uninstall = data_of(
        plan.ask(json!({"cmd":"platform.uninstall","confirm":"uninstall"})),
        "platform.uninstall",
    );
    assert_eq!(
        uninstall["argv"],
        json!([
            toolya(&["status"]),
            toolya(&[
                "backup",
                "--kind",
                "platform.install",
                "--version",
                "<installed-version>",
            ]),
            toolya(&["safe", "on"]),
            toolya(&["uninstall", "--yes"]),
        ]),
        "platform.uninstall arguments: {uninstall}"
    );

    // Safe mode on needs no typed word; off does, and the dry run still names both directions.
    let safe_on = data_of(plan.ask(json!({"cmd":"safe.set","on":true})), "safe.set on");
    assert_eq!(
        safe_on["argv"],
        json!([toolya(&["status"]), toolya(&["safe", "on"])])
    );
    let safe_off = data_of(
        plan.ask(json!({"cmd":"safe.set","on":false,"confirm":"safe-off"})),
        "safe.set off",
    );
    assert_eq!(
        safe_off["argv"],
        json!([toolya(&["status"]), toolya(&["safe", "off"])])
    );

    // Disabling a mod is the recovery direction, so the dry run names the unload and the
    // observation pair that finds the id. Whether that direction also grows a typed word is
    // under separate review, so both answers are accepted here — what this pins is that the
    // recovery path is answered offline either way.
    let mods = plan.ask(json!({"cmd":"mods.set","id":"doom","enabled":false}));
    if mods["ok"] == true {
        let mods = data_of(mods, "mods.set");
        assert_eq!(
            mods["argv"],
            json!([
                toolya(&["status"]),
                toolya(&["mods"]),
                toolya(&["mods", "unload", "doom"]),
            ]),
            "mods.set arguments: {mods}"
        );
    } else {
        assert_eq!(code(&mods), "E_CONFIRM_REQUIRED", "{mods}");
        assert_eq!(mods["error"]["output"], json!([]), "{mods}");
    }

    plan.finish();
}

#[test]
fn dry_run_refuses_a_missing_typed_word_and_a_bad_payload_before_naming_the_device() {
    let mut plan = Plan::start();

    // A transaction's refusal still carries the v1 step/rollback pair, emptied and null: no step
    // completed and no mutation started.
    for (confirm, expected) in [
        (None, "E_CONFIRM_REQUIRED"),
        (Some("wrong"), "E_CONFIRM_MISMATCH"),
    ] {
        let mut request = json!({
            "cmd":"plugin.install",
            "path":wire_path(&fixture("valid.so"))
        });
        if let Some(confirm) = confirm {
            request["confirm"] = json!(confirm);
        }
        let reply = plan.ask(request.clone());
        assert_eq!(code(&reply), expected, "{request}: {reply}");
        assert_eq!(reply["error"]["steps"], json!([]), "{reply}");
        assert_eq!(reply["error"]["rollback"], Value::Null, "{reply}");
        assert_eq!(reply["error"]["output"], json!([]), "{reply}");
        assert_eq!(reply["error"]["raw"], "", "{reply}");
    }

    // Validation precedes the typed word, so an unloadable file is named as such.
    let bad = plan.ask(json!({
        "cmd":"plugin.install",
        "path":wire_path(&fixture("not_elf.so")),
        "confirm":"not_elf"
    }));
    assert_eq!(code(&bad), "E_PLUGIN_NOT_ELF", "{bad}");
    assert_eq!(bad["error"]["steps"], json!([]), "{bad}");

    // A missing offline distribution is refused before any device step, with no steps completed.
    let package = plan.ask(json!({
        "cmd":"platform.install",
        "confirm":"install",
        "local":missing_distribution()
    }));
    assert_eq!(code(&package), "E_PLATFORM_PACKAGE_INVALID", "{package}");
    assert_eq!(package["error"]["steps"], json!([]), "{package}");

    // A missing typed word on the other transaction keeps the same emptied step pair.
    let platform = plan.ask(json!({"cmd":"platform.install"}));
    assert_eq!(code(&platform), "E_CONFIRM_REQUIRED", "{platform}");
    assert_eq!(platform["error"]["steps"], json!([]), "{platform}");
    assert_eq!(platform["error"]["rollback"], Value::Null, "{platform}");

    for request in [
        json!({"cmd":"platform.uninstall"}),
        json!({"cmd":"safe.set","on":false}),
    ] {
        let reply = plan.ask(request.clone());
        assert_eq!(code(&reply), "E_CONFIRM_REQUIRED", "{request}: {reply}");
        assert_eq!(reply["error"]["output"], json!([]), "{reply}");
        // Only the two install transactions carry `steps` and `rollback`.
        assert!(
            reply["error"].get("steps").is_none(),
            "a command that is not a transaction reports no steps: {reply}"
        );
        assert!(
            reply["error"].get("rollback").is_none(),
            "a command that is not a transaction reports no rollback: {reply}"
        );
    }

    // None of the refusals above was the answer a missing tool or an absent device gives, and
    // the session is still healthy afterwards.
    let status = data_of(plan.ask(json!({"cmd":"status"})), "status");
    assert_eq!(status["argv"], json!([toolya(&["status"])]));

    plan.finish();
}
