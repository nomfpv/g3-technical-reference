//! `platform.uninstall` must take the same gate as the install paths.
//!
//! `uninstall --yes` is `rm -rf /vendor/natartos`. Before this, it was the only destructive path
//! in the family with no preflight in front of it and no verified copy of what it deletes. These
//! tests pin the order and both refusals: preflight, then backup, then the guard, then the call.

mod common;
use common::*;
use gogglesctl_backend::{error::ErrorCode, tool::argv};
use serde_json::{Value, json};

fn error_code(reply: &Value) -> String {
    reply
        .get("error")
        .and_then(|value| value.get("code"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("expected a typed failure, got {reply}"))
        .to_string()
}

fn is(call: &[String], command: &str) -> bool {
    call.get(1).map(String::as_str) == Some(command)
}

/// The backup argv for an uninstall: the platform file set, the installed version, no staged
/// manifest (an uninstall intends no new reference, so there is nothing to describe).
fn uninstall_backup_argv() -> Vec<String> {
    argv(
        "backup",
        &["--kind", "platform.install", "--version", "v0.1.0"],
    )
}

fn uninstall_backup_reply() -> Value {
    json!({
        "txid": "tx-1790000000-0",
        "verified": true,
        "items": 3,
        "restore": "/data/local/tmp/natartos-restore.sh",
    })
}

fn uninstall_request() -> Value {
    json!({"cmd":"platform.uninstall","confirm":"uninstall"})
}

#[tokio::test(start_paused = true)]
async fn a_refused_preflight_never_reaches_the_uninstall_argv() {
    let be = backend();
    observe(&be, healthy());
    // Row 3 (firmware identity) FAILs; the rest pass.
    preflight_results(
        &be,
        ["PASS", "PASS", "FAIL", "PASS", "PASS", "PASS", "PASS", "PASS", "PASS"],
    );

    let reply = request(&be, uninstall_request()).await;
    assert_eq!(error_code(&reply), "E_PREFLIGHT_REFUSED", "{reply}");
    assert_eq!(
        reply["error"]["preflight"]["refused"][0]["check"],
        "Firmware identity"
    );

    // Preflight refuses for free: the gate observed, nothing was backed up, guarded or removed.
    assert_eq!(
        be.tool.calls(),
        vec![argv("status", &[]), preflight_argv()],
        "a refused preflight must be the last thing the device hears about"
    );
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn a_refused_backup_never_reaches_the_uninstall_argv() {
    let be = backend();
    observe(&be, healthy());
    preflight_passed(&be);
    fail(
        &be,
        "backup",
        &["--kind", "platform.install", "--version", "v0.1.0"],
        ErrorCode::ToolyaFailed,
    );

    let reply = request(&be, uninstall_request()).await;
    assert_eq!(error_code(&reply), "E_BACKUP_FAILED", "{reply}");

    let calls = be.tool.calls();
    assert_eq!(
        calls,
        vec![argv("status", &[]), preflight_argv(), uninstall_backup_argv()],
        "a refused backup must stop before `safe on` and before the removal: {calls:?}"
    );
    assert!(
        !calls.iter().any(|call| is(call, "uninstall")),
        "the platform must never be removed without a verified copy: {calls:?}"
    );
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn a_clean_uninstall_records_preflight_backup_safe_then_uninstall() {
    let be = backend();
    observe(&be, healthy());
    preflight_passed(&be);
    be.tool
        .push(uninstall_backup_argv(), uninstall_backup_reply());
    ack(&be, "safe", &["on"]);
    ack(&be, "uninstall", &["--yes"]);

    let reply = request(&be, uninstall_request()).await;
    assert_eq!(reply["ok"], true, "{reply}");

    // The whole transaction, in order. This is the assertion the finding asked for:
    // preflight -> backup -> safe -> uninstall, with nothing in front of preflight but the gate.
    assert_eq!(
        be.tool.calls(),
        vec![
            argv("status", &[]),
            preflight_argv(),
            uninstall_backup_argv(),
            argv("safe", &["on"]),
            argv("uninstall", &["--yes"]),
        ]
    );
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn a_dry_run_names_the_backup_it_would_take() {
    // `--plan` must not describe a smaller transaction than the real one: an operator reading the
    // dry run has to see the backup that now precedes the removal.
    let mut be = backend();
    be.config.plan = true;
    let reply = request(&be, uninstall_request()).await;
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(
        reply["data"]["argv"],
        json!([
            argv("status", &[]),
            argv(
                "backup",
                &["--kind", "platform.install", "--version", "<installed-version>"]
            ),
            argv("safe", &["on"]),
            argv("uninstall", &["--yes"]),
        ])
    );
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn a_platform_that_is_not_installed_is_refused_before_the_gate_costs_anything() {
    // The gate already required `platform.installed`; this pins that the requirement still holds
    // now that the arm has more steps behind it, and that nothing is backed up for a platform
    // that is not there.
    let be = backend();
    let mut absent_platform = healthy();
    absent_platform["status"]["platform"]["installed"] = json!(false);
    observe(&be, absent_platform);

    let reply = request(&be, uninstall_request()).await;
    assert_eq!(error_code(&reply), "E_PLATFORM_MISSING", "{reply}");
    assert_eq!(be.tool.calls(), vec![argv("status", &[])]);
    be.tool.assert_finished();
}
