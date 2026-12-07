//! Lane F item 4 — safe mode must survive the writer dying.
//!
//! The guard is `/data/.natartos_disabled` on the device. These tests pin the host half of the
//! contract by call ordering: the guard is asserted before the first reference write, a member of
//! the transaction that dies half-way leaves it set, and a completed transaction clears it.
//! The device half is `force_safe` in `integrations/toolya/device.rs`, which re-forces the same
//! flag before its first reference byte so the guarantee does not depend on this process.

mod common;
use common::*;
use gogglesctl_backend::{error::ErrorCode, tool::argv};
use serde_json::{Value, json};

/// argv shape: `["backend-v1", command, …, "--no-telemetry"]`.
fn command(call: &[String]) -> Option<&str> {
    call.get(1).map(String::as_str)
}
fn is_safe(call: &[String], mode: &str) -> bool {
    command(call) == Some("safe") && call.get(2).map(String::as_str) == Some(mode)
}
fn writes_references(call: &[String]) -> bool {
    matches!(command(call), Some("push" | "install"))
}
fn position(calls: &[Vec<String>], predicate: impl Fn(&[String]) -> bool, what: &str) -> usize {
    calls
        .iter()
        .position(|call| predicate(call))
        .unwrap_or_else(|| panic!("{what} was never issued: {calls:?}"))
}

#[tokio::test(start_paused = true)]
async fn guard_is_forced_before_the_first_reference_write_when_safe_mode_was_skipped() {
    let be = backend();
    let file = plugin(None);
    // The client claims safe mode is already on, so it asks to skip safe-mode entry.
    let mut already_safe = healthy();
    already_safe["status"]["platform"]["safe_mode"] = json!(true);
    observe(&be, already_safe);
    preflight_passed(&be);
    backed_up(&be, "plugin.install", "x");
    ack(&be, "safe", &["on"]);
    ack(&be, "push", &["<file>"]);
    ack(&be, "safe", &["off"]);
    be.tool.push(argv("start", &[]), json!({"generation":"new"}));
    let mut done = healthy();
    done["generation"] = json!("new");
    done["loaded"] = json!(["x"]);
    observe(&be, done);
    be.tool.push(argv("logs", &[]), json!([]));

    let mut value = plugin_request(&file);
    value["safe_mode_first"] = json!(false);
    let reply = request(&be, value).await;
    assert_eq!(reply["ok"], true, "{reply}");
    be.tool.assert_finished();

    let calls = be.tool.calls();
    let guard = position(&calls, |c| is_safe(c, "on"), "safe on");
    let reference = position(&calls, writes_references, "reference write");
    assert!(
        guard < reference,
        "the guard must be set first, got guard at {guard} and reference at {reference}: {calls:?}"
    );
    // Nothing may reach the device to write references before the guard is in place.
    assert!(
        !calls[..guard].iter().any(|c| writes_references(c)),
        "an reference write preceded the guard: {calls:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn platform_install_forces_the_guard_before_the_install_reference_call() {
    let be = backend();
    let package = offline_package();
    observe(&be, healthy());
    preflight_passed(&be);
    backed_up(&be, "platform.install", "v0.1.0");
    ack(&be, "safe", &["on"]);
    ack(&be, "install", &["--local", "<dir>", "--yes"]);
    ack(&be, "safe", &["off"]);
    be.tool.push(argv("start", &[]), json!({"generation":"new"}));
    let mut done = healthy();
    done["generation"] = json!("new");
    observe(&be, done);
    be.tool.push(argv("logs", &[]), json!([]));

    let reply = request(
        &be,
        json!({"cmd":"platform.install","confirm":"install","local":package.path()}),
    )
    .await;
    assert_eq!(reply["ok"], true, "{reply}");
    be.tool.assert_finished();

    let calls = be.tool.calls();
    let guard = position(&calls, |c| is_safe(c, "on"), "safe on");
    let reference = position(&calls, writes_references, "install");
    assert!(
        guard < reference,
        "the guard must be set before `install --local`: {calls:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_transaction_that_dies_mid_way_leaves_the_guard_set() {
    let be = backend();
    let file = plugin(None);
    observe(&be, healthy());
    preflight_passed(&be);
    backed_up(&be, "plugin.install", "x");
    ack(&be, "safe", &["on"]);
    fail(&be, "push", &["<file>"], ErrorCode::ToolyaFailed);
    // No replay is queued for the compensating `safe on`: the process is gone, so nothing runs it.
    let reply = request(&be, plugin_request(&file)).await;
    assert_ne!(reply["ok"], true, "{reply}");

    let calls = be.tool.calls();
    let guard = position(&calls, |c| is_safe(c, "on"), "safe on");
    let reference = position(&calls, writes_references, "push");
    assert!(
        guard < reference,
        "the guard must already be set when the reference write fails: {calls:?}"
    );
    // Nothing ever cleared it: the last instruction about safe mode is "on", so a backend that
    // dies here leaves the device guarded.
    let last_safe = calls
        .iter()
        .rev()
        .find(|c| command(c) == Some("safe"))
        .unwrap_or_else(|| panic!("no safe call at all: {calls:?}"));
    assert!(
        is_safe(last_safe, "on"),
        "the guard must still be set after a mid-way death: {calls:?}"
    );
    assert!(
        !calls.iter().any(|c| is_safe(c, "off")),
        "safe mode must never be switched off on the failure path: {calls:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_completed_transaction_clears_the_guard() {
    let be = backend();
    let file = plugin(None);
    observe(&be, healthy());
    preflight_passed(&be);
    backed_up(&be, "plugin.install", "x");
    ack(&be, "safe", &["on"]);
    ack(&be, "push", &["<file>"]);
    ack(&be, "safe", &["off"]);
    be.tool.push(argv("start", &[]), json!({"generation":"new"}));
    let mut done = healthy();
    done["generation"] = json!("new");
    done["loaded"] = json!(["x"]);
    observe(&be, done);
    be.tool.push(argv("logs", &[]), json!([]));

    let reply = request(&be, plugin_request(&file)).await;
    assert_eq!(reply["ok"], true, "{reply}");
    assert!(
        reply["error"].is_null(),
        "a completed transaction must not report a rollback: {reply}"
    );
    be.tool.assert_finished();

    let calls = be.tool.calls();
    let guard = position(&calls, |c| is_safe(c, "on"), "safe on");
    let reference = position(&calls, writes_references, "push");
    let clear = position(&calls, |c| is_safe(c, "off"), "safe off");
    let start = position(&calls, |c| command(c) == Some("start"), "start");
    assert!(
        guard < reference && reference < clear && clear < start,
        "order must be guard -> reference -> clear -> start: {calls:?}"
    );
    // The flag is cleared before `start` can run (it refuses while still in safe mode), so
    // `health` cannot confirm while a stale flag survives.
    let last_safe = calls.iter().rev().find(|c| command(c) == Some("safe")).unwrap();
    assert!(
        is_safe(last_safe, "off"),
        "the completed transaction must leave the guard cleared: {calls:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn the_guard_flag_is_what_health_reads_to_admit_success() {
    // A device still reporting safe mode on cannot reach a confirmed health state, so a flag
    // left behind by a dead transaction is cleared by the next successful one rather than
    // needing a human. Proven here: the same transaction fails when the guard is still on.
    let be = backend();
    let file = plugin(None);
    observe(&be, healthy());
    preflight_passed(&be);
    backed_up(&be, "plugin.install", "x");
    ack(&be, "safe", &["on"]);
    ack(&be, "push", &["<file>"]);
    ack(&be, "safe", &["off"]);
    be.tool.push(argv("start", &[]), json!({"generation":"new"}));
    let mut still_safe = healthy();
    still_safe["generation"] = json!("new");
    still_safe["status"]["platform"]["safe_mode"] = json!(true);
    still_safe["loaded"] = json!(["x"]);
    observe(&be, still_safe);
    be.tool.push(argv("logs", &[]), json!([]));

    let value: Value = json!({"cmd":"plugin.install","path":file.path().join("x.so"),"confirm":"x"});
    let reply = request(&be, value).await;
    assert_ne!(
        reply["ok"], true,
        "health must refuse to confirm while the guard is set: {reply}"
    );
}
