mod common;
use common::*;
use gogglesctl_backend::{
    error::ErrorCode,
    protocol::{Envelope, Request, Status},
    tool::argv,
    wire::encode_response,
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, time::Duration};
fn code(value: &Value) -> String {
    value
        .get("error")
        .and_then(|v| v.get("code"))
        .or_else(|| value.get("data").and_then(|v| v.get("reason_code")))
        .and_then(Value::as_str)
        .expect("typed failure code")
        .into()
}

#[tokio::test(start_paused = true)]
async fn every_contract_code_is_reachable_without_toolya_or_hardware() {
    let mut reached = BTreeSet::new();
    for line in [b"{".as_slice(), br#"{"cmd":"unknown"}"#] {
        let cause = Request::parse(line).unwrap_err();
        let value = serde_json::to_value(cause.code).unwrap();
        reached.insert(value.as_str().unwrap().to_owned());
    }
    struct Broken;
    impl serde::Serialize for Broken {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("injected"))
        }
    }
    reached.insert(code(
        &serde_json::from_slice::<Value>(&encode_response(&Envelope::success(Broken))).unwrap(),
    ));
    for c in [
        ErrorCode::ToolyaMissing,
        ErrorCode::ToolyaFailed,
        ErrorCode::ToolyaTimeout,
    ] {
        let be = backend();
        fail(&be, "status", &[], c);
        reached.insert(code(&request(&be, json!({"cmd":"mods.list"})).await));
        be.tool.assert_finished();
    }
    for (field, value) in [
        ("present", json!(false)),
        ("adb", json!(false)),
        ("uid", json!(2000)),
        ("exec_probe", json!(false)),
        ("bootcount_pending", Value::Null),
    ] {
        let be = backend();
        let mut state = healthy();
        let section = if field == "present" {
            "device"
        } else if field == "bootcount_pending" {
            "platform"
        } else {
            "session"
        };
        state["status"][section][field] = value;
        observe(&be, state);
        reached.insert(code(
            &request(&be, json!({"cmd":"reboot","confirm":"reboot"})).await,
        ));
        be.tool.assert_finished();
    }
    let be = backend();
    let mut state = healthy();
    state["status"]["platform"]["installed"] = json!(false);
    observe(&be, state);
    reached.insert(code(&request(&be, json!({"cmd":"mods.list"})).await));
    for (confirm, expected) in [
        (None, "E_CONFIRM_REQUIRED"),
        (Some("Reboot"), "E_CONFIRM_MISMATCH"),
    ] {
        let be = backend();
        let mut value = json!({"cmd":"reboot"});
        if let Some(value_confirm) = confirm {
            value["confirm"] = json!(value_confirm);
        }
        let reply = request(&be, value).await;
        assert_eq!(code(&reply), expected);
        reached.insert(code(&reply));
        no_calls(&be);
    }
    let be = backend();
    observe(&be, healthy());
    fail(&be, "safe", &["on"], ErrorCode::ToolyaFailed);
    reached.insert(code(
        &request(&be, json!({"cmd":"safe.set","on":true})).await,
    ));
    for name in ["missing.so", "not_elf.so", "x86_64.so", "no_entry.so"] {
        let be = backend();
        reached.insert(code(
            &request(&be, json!({"cmd":"plugin.validate","path":fixture(name)})).await,
        ));
        no_calls(&be);
    }
    let file = plugin(Some(b"invalid descriptor"));
    let be = backend();
    reached.insert(code(
        &request(
            &be,
            json!({"cmd":"plugin.validate","path":file.path().join("x.so")}),
        )
        .await,
    ));
    no_calls(&be);
    let file = plugin(None);
    let be = backend();
    reached.insert(code(&request(&be,json!({"cmd":"plugin.validate","path":file.path().join("x.so"),"sha256":"0".repeat(64)})).await));
    let be = backend();
    let mut state = healthy();
    state["status"]["platform"]["bootcount_pending"] = json!(true);
    be.state
        .update(serde_json::from_value::<Status>(state["status"].clone()).unwrap());
    reached.insert(code(&request(&be, plugin_request(&file)).await));
    no_calls(&be);
    let be = backend();
    observe(&be, healthy());
    preflight_passed(&be);
    backed_up(&be, "plugin.install", "x");
    ack(&be, "safe", &["on"]);
    fail(&be, "push", &["<file>"], ErrorCode::ToolyaFailed);
    ack(&be, "safe", &["on"]);
    let reply = request(&be, plugin_request(&file)).await;
    reached.insert(code(&reply));
    assert_eq!(reply["error"]["rollback"]["safe_mode"], true);
    be.tool.assert_finished();
    let mut be = backend();
    be.config.health_deadline = Duration::ZERO;
    observe(&be, healthy());
    preflight_passed(&be);
    backed_up(&be, "plugin.install", "x");
    ack(&be, "safe", &["on"]);
    ack(&be, "push", &["<file>"]);
    ack(&be, "safe", &["off"]);
    be.tool
        .push(argv("start", &[]), json!({"generation":"new"}));
    ack(&be, "safe", &["on"]);
    let reply = request(&be, plugin_request(&file)).await;
    reached.insert(code(&reply));
    assert_eq!(be.tool.calls().last(), Some(&argv("safe", &["on"])));
    be.tool.assert_finished();
    let be = backend();
    observe(&be, healthy());
    be.tool.push(argv("mods", &[]), json!([]));
    reached.insert(code(
        &request(
            &be,
            json!({"cmd":"mods.set","id":"missing","enabled":false}),
        )
        .await,
    ));
    let be = backend();
    reached.insert(code(&request(&be,json!({"cmd":"platform.install","confirm":"install","local":file.path().join("absent")})).await));
    no_calls(&be);
    let be = backend();
    let out = file.write("existing.png", b"existing").unwrap();
    reached.insert(code(
        &request(&be, json!({"cmd":"snapshot","out":out})).await,
    ));
    no_calls(&be);
    let be = backend();
    let accepted = be
        .accept(Request::parse(&serde_json::to_vec(&plugin_request(&file)).unwrap()).unwrap())
        .unwrap();
    let reply = request(&be, plugin_request(&file)).await;
    reached.insert(code(&reply));
    assert!(
        reply["error"]["raw"]
            .as_str()
            .unwrap()
            .contains("blocking operation: plugin.install")
    );
    drop(accepted);
    no_calls(&be);
    let be = backend();
    observe(&be, healthy());
    preflight_passed(&be);
    fail(
        &be,
        "backup",
        &backup_args("plugin.install", "x"),
        ErrorCode::ToolyaFailed,
    );
    reached.insert(code(&request(&be, plugin_request(&file)).await));
    be.tool.assert_finished();
    let specified: BTreeSet<String> = include_str!("../CONTRACT.md")
        .lines()
        .filter_map(|line| {
            line.strip_prefix("| `")
                .and_then(|s| s.split('`').next())
                .filter(|s| s.starts_with("E_"))
                .map(str::to_owned)
        })
        .collect();
    assert_eq!(
        reached, specified,
        "every stable code must have a real decision-path fixture"
    );
}

#[tokio::test(start_paused = true)]
async fn status_absence_and_failed_observations_always_succeed() {
    let be = backend();
    observe(&be, absent());
    let reply = request(&be, json!({"cmd":"status"})).await;
    assert_eq!(reply["ok"], true);
    assert_eq!(reply["data"]["device"]["present"], false);
    for c in [
        ErrorCode::ToolyaMissing,
        ErrorCode::ToolyaTimeout,
        ErrorCode::ToolyaFailed,
    ] {
        fail(&be, "status", &[], c);
        let reply = request(&be, json!({"cmd":"status"})).await;
        assert_eq!(reply["ok"], true);
        assert!(reply["data"]["device"]["present"].is_null());
    }
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn plugin_transaction_pushes_validated_copies_and_descriptor_then_confirms_new_generation() {
    let file = plugin(Some(br#"{"id":"x","name":"X","type":"hook","menu":null}"#));
    let be = backend();
    observe(&be, healthy());
    preflight_passed(&be);
    backed_up(&be, "plugin.install", "x");
    ack(&be, "safe", &["on"]);
    let original = file.path().join("x.so");
    let expected = std::fs::read(&original).unwrap();
    be.tool.push_effect(
        argv("push", &["<file>", "<file>"]),
        json!({}),
        Box::new(move |args| {
            assert_eq!(std::fs::read(&args[2]).unwrap(), expected);
            assert!(
                std::fs::read_to_string(&args[3])
                    .unwrap()
                    .contains("\"id\":\"x\"")
            );
            std::fs::write(original, b"changed after validation").unwrap();
        }),
    );
    ack(&be, "safe", &["off"]);
    be.tool
        .push(argv("start", &[]), json!({"generation":"new"}));
    let mut state = healthy();
    state["generation"] = json!("new");
    state["loaded"] = json!(["x"]);
    observe(&be, state);
    be.tool.push(argv("logs", &[]), json!([]));
    let reply = request(&be, plugin_request(&file)).await;
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(
        reply["data"]["steps"],
        json!([
            "validated",
            "preflight_ok",
            "backed_up",
            "safe_on",
            "pushed",
            "safe_off",
            "restarted",
            "health_ok"
        ])
    );
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn stale_generation_is_not_health_and_compensation_failure_is_honest() {
    let file = plugin(None);
    let mut be = backend();
    be.config.health_deadline = Duration::from_secs(1);
    be.config.poll_interval = Duration::from_secs(1);
    observe(&be, healthy());
    preflight_passed(&be);
    backed_up(&be, "plugin.install", "x");
    ack(&be, "safe", &["on"]);
    ack(&be, "push", &["<file>"]);
    ack(&be, "safe", &["off"]);
    be.tool
        .push(argv("start", &[]), json!({"generation":"new"}));
    let mut old = healthy();
    old["loaded"] = json!(["x"]);
    observe(&be, old);
    be.tool.push(
        argv("logs", &[]),
        json!([{"t":null,"level":"unknown","msg":"old x loaded"}]),
    );
    fail(&be, "safe", &["on"], ErrorCode::ToolyaFailed);
    let reply = request(&be, plugin_request(&file)).await;
    assert_eq!(code(&reply), "E_PLUGIN_NOT_LOADED");
    assert!(reply["error"]["rollback"]["safe_mode"].is_null());
    assert_eq!(reply["error"]["rollback"]["code"], "E_SAFE_MODE_FAILED");
    assert!(
        reply["error"]["raw"]
            .as_str()
            .unwrap()
            .contains("partial stderr")
    );
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn platform_transaction_and_other_commands_have_real_replay_paths() {
    let be = backend();
    let package = offline_package();
    observe(&be, healthy());
    preflight_passed(&be);
    backed_up(&be, "platform.install", "v0.1.0");
    ack(&be, "safe", &["on"]);
    ack(&be, "install", &["--local", "<dir>", "--yes"]);
    ack(&be, "safe", &["off"]);
    be.tool
        .push(argv("start", &[]), json!({"generation":"new"}));
    let mut state = healthy();
    state["generation"] = json!("new");
    observe(&be, state);
    be.tool.push(argv("logs", &[]), json!([]));
    assert_eq!(
        request(
            &be,
            json!({"cmd":"platform.install","confirm":"install","local":package.path()})
        )
        .await["ok"],
        true
    );
    observe(&be, healthy());
    be.tool.push(
        argv("mods", &[]),
        json!([{"id":"x","name":"X","enabled":false,"path":"/vendor/natartos/mods/x.so"}]),
    );
    assert_eq!(
        request(&be, json!({"cmd":"mods.list"})).await["data"][0]["id"],
        "x"
    );
    observe(&be, healthy());
    be.tool.push(
        argv("mods", &[]),
        json!([{"id":"x","name":"X","enabled":false,"path":"/vendor/natartos/mods/x.so"}]),
    );
    ack(&be, "mods", &["load", "x"]);
    assert_eq!(
        request(&be, json!({"cmd":"mods.set","id":"x","enabled":true})).await["ok"],
        true
    );
    observe(&be, healthy());
    be.tool.push(
        argv("logs", &[]),
        json!([{"t":null,"level":"unknown","msg":"a"},{"t":null,"level":"info","msg":"b"}]),
    );
    assert_eq!(
        request(&be, json!({"cmd":"logs.tail","n":1})).await["data"][0]["msg"],
        "b"
    );
    observe(&be, healthy());
    ack(&be, "safe", &["off"]);
    assert_eq!(
        request(
            &be,
            json!({"cmd":"safe.set","on":false,"confirm":"safe-off"})
        )
        .await["ok"],
        true
    );
    observe(&be, healthy());
    preflight_passed(&be);
    be.tool.push(
        argv(
            "backup",
            &["--kind", "platform.install", "--version", "v0.1.0"],
        ),
        json!({"txid":"tx-1790000000-0","verified":true,"items":3,"restore":"/data/local/tmp/natartos-restore.sh"}),
    );
    ack(&be, "safe", &["on"]);
    ack(&be, "uninstall", &["--yes"]);
    assert_eq!(
        request(
            &be,
            json!({"cmd":"platform.uninstall","confirm":"uninstall"})
        )
        .await["ok"],
        true
    );
    observe(&be, healthy());
    ack(&be, "reboot", &["--yes"]);
    assert_eq!(
        request(&be, json!({"cmd":"reboot","confirm":"reboot"})).await["ok"],
        true
    );
    be.tool.push(
        vec!["adb".into(), "--yes".into(), "--no-telemetry".into()],
        json!({}),
    );
    assert_eq!(
        request(&be, json!({"cmd":"adb.enable","confirm":"enable-adb"})).await["ok"],
        true
    );
    be.tool.assert_finished();
}

fn no_safe_call(be: &gogglesctl_backend::dispatch::Backend<gogglesctl_backend::tool::ReplayTool>) {
    let calls = be.tool.calls();
    assert!(
        !calls.iter().any(|c| c.get(1).map(String::as_str) == Some("safe")),
        "a refused backup must stop the transaction before `safe on`: {calls:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_refused_backup_fails_both_installs_before_safe_on() {
    // Plugin: the backup answers non-zero.
    let file = plugin(None);
    let be = backend();
    observe(&be, healthy());
    preflight_passed(&be);
    fail(
        &be,
        "backup",
        &backup_args("plugin.install", "x"),
        ErrorCode::ToolyaFailed,
    );
    let reply = request(&be, plugin_request(&file)).await;
    assert_eq!(code(&reply), "E_BACKUP_FAILED", "{reply}");
    assert_eq!(reply["error"]["steps"], json!(["validated", "preflight_ok"]));
    assert!(reply["error"]["rollback"].is_null(), "{reply}");
    assert!(reply["error"]["raw"].as_str().unwrap().contains("partial stderr"));
    be.tool.assert_finished();
    no_safe_call(&be);

    // Platform: same refusal, the staged manifest still went along.
    let package = offline_package();
    let be = backend();
    observe(&be, healthy());
    preflight_passed(&be);
    fail(
        &be,
        "backup",
        &backup_args("platform.install", "v0.1.0"),
        ErrorCode::ToolyaFailed,
    );
    let reply = request(
        &be,
        json!({"cmd":"platform.install","confirm":"install","local":package.path()}),
    )
    .await;
    assert_eq!(code(&reply), "E_BACKUP_FAILED", "{reply}");
    assert_eq!(reply["error"]["steps"], json!(["prepared", "preflight_ok"]));
    assert!(reply["error"]["rollback"].is_null(), "{reply}");
    be.tool.assert_finished();
    no_safe_call(&be);

    // A zero exit is not enough: a reply that is not a verified, restorable transaction refuses.
    for bad in [
        json!({"txid":"tx-1790000000-0","verified":false,"items":3,"restore":"/data/local/tmp/natartos-restore.sh"}),
        json!({"txid":"../etc","verified":true,"items":3,"restore":"/data/local/tmp/natartos-restore.sh"}),
        json!({"txid":"tx-1790000000-0","verified":true,"items":2,"restore":"/data/local/tmp/natartos-restore.sh"}),
        json!({"txid":"tx-1790000000-0","verified":true,"items":3,"restore":"/tmp/other.sh"}),
        json!({}),
    ] {
        let be = backend();
        observe(&be, healthy());
        preflight_passed(&be);
        be.tool
            .push(argv("backup", &backup_args("plugin.install", "x")), bad.clone());
        let reply = request(&be, plugin_request(&file)).await;
        assert_eq!(code(&reply), "E_BACKUP_FAILED", "{bad} -> {reply}");
        be.tool.assert_finished();
        no_safe_call(&be);
    }
}

#[tokio::test(start_paused = true)]
async fn disabling_a_mod_is_refused_while_the_bootcount_is_pending_or_unknown() {
    for (pending, expected) in [
        (json!(true), "E_BOOTCOUNT_PENDING"),
        (Value::Null, "E_STATE_UNKNOWN"),
    ] {
        for enabled in [false, true] {
            let be = backend();
            let mut state = healthy();
            state["status"]["platform"]["bootcount_pending"] = pending.clone();
            observe(&be, state);
            let reply = request(
                &be,
                json!({"cmd":"mods.set","id":"x","enabled":enabled}),
            )
            .await;
            assert_eq!(code(&reply), expected, "enabled={enabled}: {reply}");
            // Refused on the observation alone: no `mods` read, no `mods unload`.
            assert_eq!(be.tool.calls(), vec![argv("status", &[])]);
            be.tool.assert_finished();
        }
    }
}

/// `docs/FIRMWARE-PIN.md` §5: the two activation transitions outside the installs —
/// `mods.set enabled:true` and `safe.set on:false` — refuse an off-pin or unread build before any
/// write, exactly like the installs. Their recovery directions stay unpinned.
#[tokio::test(start_paused = true)]
async fn activations_refuse_an_off_pin_or_unread_firmware_but_recovery_directions_do_not() {
    fn with_firmware(firmware: Value) -> Value {
        let mut state = healthy();
        state["status"]["device"]["firmware"] = firmware;
        state
    }
    let mismatch = json!({"pin":"mismatch","expected":"1600","observed":"v01.00.1700"});
    let enable = json!({"cmd":"mods.set","id":"x","enabled":true});
    let safe_off = json!({"cmd":"safe.set","on":false,"confirm":"safe-off"});
    for (firmware, expected) in [
        (mismatch.clone(), "E_FIRMWARE_MISMATCH"),
        (Value::Null, "E_STATE_UNKNOWN"),
    ] {
        for activation in [&enable, &safe_off] {
            let be = backend();
            observe(&be, with_firmware(firmware.clone()));
            let reply = request(&be, activation.clone()).await;
            assert_eq!(code(&reply), expected, "{activation} -> {reply}");
            // Refused on the observation alone: no `mods` read, no `mods load`, no `safe off`.
            assert_eq!(be.tool.calls(), vec![argv("status", &[])], "{activation}");
            be.tool.assert_finished();
        }
    }

    // Recovery directions keep working on an off-pin build.
    let be = backend();
    observe(&be, with_firmware(mismatch.clone()));
    be.tool.push(
        argv("mods", &[]),
        json!([{"id":"x","name":"X","enabled":true,"path":"/vendor/natartos/mods/x.so"}]),
    );
    ack(&be, "mods", &["unload", "x"]);
    let reply = request(&be, json!({"cmd":"mods.set","id":"x","enabled":false})).await;
    assert_eq!(reply["ok"], true, "{reply}");
    be.tool.assert_finished();

    let be = backend();
    observe(&be, with_firmware(mismatch));
    ack(&be, "safe", &["on"]);
    let reply = request(&be, json!({"cmd":"safe.set","on":true})).await;
    assert_eq!(reply["ok"], true, "{reply}");
    be.tool.assert_finished();
}

fn pending_boot() -> Value {
    let mut observation = healthy();
    observation["status"]["platform"]["bootcount_pending"] = json!(true);
    observation
}

#[tokio::test(start_paused = true)]
async fn pending_status_reports_the_code_and_blocks_a_mutation() {
    let be = backend();
    observe(&be, pending_boot());
    let reply = request(&be, json!({"cmd":"status"})).await;
    assert_eq!(reply["ok"], true);
    assert_eq!(reply["data"]["platform"]["bootcount_pending"], true);
    assert_eq!(reply["data"]["watchdog"]["state"], "pending");
    assert_eq!(
        reply["data"]["watchdog"]["reason_code"],
        "E_BOOTCOUNT_PENDING"
    );

    let reply = request(&be, json!({"cmd":"reboot","confirm":"reboot"})).await;
    assert_eq!(code(&reply), "E_BOOTCOUNT_PENDING");
    assert_eq!(be.tool.calls(), vec![argv("status", &[])]);
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn second_consecutive_pending_observation_escalates_without_writes() {
    let be = backend();
    for state in ["pending", "escalated", "escalated"] {
        observe(&be, pending_boot());
        let reply = request(&be, json!({"cmd":"status"})).await;
        assert_eq!(reply["data"]["watchdog"]["state"], state);
        assert_eq!(
            reply["data"]["watchdog"]["reason_code"],
            "E_BOOTCOUNT_PENDING"
        );
    }
    let reply = request(&be, json!({"cmd":"reboot","confirm":"reboot"})).await;
    assert_eq!(code(&reply), "E_BOOTCOUNT_PENDING");
    assert_eq!(be.tool.calls(), vec![argv("status", &[]); 3]);
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn clear_unknown_and_changed_device_observations_reset_the_pending_streak() {
    let be = backend();
    for pending in [json!(false), Value::Null] {
        observe(&be, pending_boot());
        let reply = request(&be, json!({"cmd":"status"})).await;
        assert_eq!(reply["data"]["watchdog"]["state"], "pending");

        let mut observation = healthy();
        observation["status"]["platform"]["bootcount_pending"] = pending;
        observe(&be, observation);
        let reply = request(&be, json!({"cmd":"status"})).await;
        assert!(reply["data"].get("watchdog").is_none());
    }
    observe(&be, pending_boot());
    let reply = request(&be, json!({"cmd":"status"})).await;
    assert_eq!(reply["data"]["watchdog"]["state"], "pending");

    let mut other = pending_boot();
    other["status"]["device"]["serial"] = json!("another-serial");
    observe(&be, other);
    let reply = request(&be, json!({"cmd":"status"})).await;
    assert_eq!(reply["data"]["watchdog"]["state"], "pending");
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn recover_refuses_when_the_live_tree_is_unverified() {
    for installed in [true, false] {
        let be = backend();
        let mut observation = pending_boot();
        observation["status"]["platform"]["installed"] = json!(installed);
        observe(&be, observation);
        let reply = request(&be, json!({"cmd":"platform.recover","confirm":"recover"})).await;
        assert_eq!(code(&reply), "E_STATE_UNKNOWN", "{reply}");
        assert_eq!(be.state.observed().platform.bootcount_pending, Some(true));
        assert_eq!(be.tool.calls(), vec![argv("status", &[])]);
        be.tool.assert_finished();
    }
}

#[tokio::test(start_paused = true)]
async fn recovery_plan_reports_the_missing_verification_without_spawning() {
    let mut be = backend();
    be.config.plan = true;
    let reply = request(&be, json!({"cmd":"platform.recover","confirm":"recover"})).await;
    assert_eq!(reply["ok"], true);
    assert_eq!(reply["data"]["argv"], json!([argv("status", &[])]));
    assert_eq!(
        reply["data"]["validation"]["reason_code"],
        "E_STATE_UNKNOWN"
    );
    no_calls(&be);
}

#[tokio::test(start_paused = true)]
async fn missing_or_inexact_confirmation_never_spawns() {
    for cmd in [
        "platform.install",
        "platform.uninstall",
        "reboot",
        "adb.enable",
    ] {
        for confirm in [None, Some("wrong")] {
            let be = backend();
            let mut value = json!({"cmd":cmd});
            if let Some(confirm) = confirm {
                value["confirm"] = json!(confirm);
            }
            let reply = request(&be, value).await;
            assert!(matches!(
                code(&reply).as_str(),
                "E_CONFIRM_REQUIRED" | "E_CONFIRM_MISMATCH"
            ));
            no_calls(&be);
        }
    }
    let be = backend();
    let reply = request(
        &be,
        json!({"cmd":"safe.set","on":false,"confirm":"safe-off "}),
    )
    .await;
    assert_eq!(code(&reply), "E_CONFIRM_MISMATCH");
    no_calls(&be);
}

#[tokio::test(start_paused = true)]
async fn plan_validates_confirmation_but_never_spawns() {
    let mut be = backend();
    be.config.plan = true;
    let reply = request(&be, json!({"cmd":"adb.enable","confirm":"enable-adb"})).await;
    assert_eq!(
        reply["data"]["argv"],
        json!([["adb", "--yes", "--no-telemetry"]])
    );
    no_calls(&be);
}

#[test]
fn native_counter_and_status_shapes_are_explicit() {
    use gogglesctl_backend::protocol::{bootcount_pending, loader_state};
    assert_eq!(bootcount_pending(&0u32.to_le_bytes()), Some(false));
    assert_eq!(bootcount_pending(&1u32.to_le_bytes()), Some(true));
    assert_eq!(bootcount_pending(b"unknown"), None);
    for bytes in [
        b"safe".as_slice(),
        b"active",
        b"healthy",
        b"healthy-alive",
        b"error",
    ] {
        assert!(loader_state(bytes).is_some());
    }
    assert!(loader_state(b"looks healthy to me").is_none());
}


// ---------------------------------------------------------------------------------------------
// Preflight gate (workorders/F-safe-install.md item 1): `scripts/preflight.ps1 -Json` runs after
// the firmware pin and before the backup, and anything but nine PASS rows refuses.
// ---------------------------------------------------------------------------------------------

/// Calls that change the headset. Everything else in the replay log is a read (`status`) or the
/// gate itself.
fn device_writes(calls: &[Vec<String>]) -> Vec<Vec<String>> {
    calls
        .iter()
        .filter(|c| {
            matches!(
                c.get(1).map(String::as_str),
                Some("backup" | "safe" | "install" | "push" | "start" | "mods" | "uninstall")
            )
        })
        .cloned()
        .collect()
}
fn platform_request(package: &gogglesctl_backend::package::Stage) -> Value {
    json!({"cmd":"platform.install","confirm":"install","local":package.path()})
}
/// A refusal stops at the gate: the log is exactly `status` then the gate, nothing was written,
/// there is no rollback because nothing mutated, and `steps` never reaches `preflight_ok`.
fn assert_refused_before_any_write(
    be: &gogglesctl_backend::dispatch::Backend<gogglesctl_backend::tool::ReplayTool>,
    reply: &Value,
    first_step: &str,
) {
    assert_eq!(code(reply), "E_PREFLIGHT_REFUSED", "{reply}");
    assert_eq!(reply["error"]["steps"], json!([first_step]), "{reply}");
    assert!(reply["error"]["rollback"].is_null(), "{reply}");
    let calls = be.tool.calls();
    assert_eq!(calls, vec![argv("status", &[]), preflight_argv()]);
    assert!(device_writes(&calls).is_empty(), "{calls:?}");
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn a_failing_preflight_row_refuses_both_installs_before_any_write() {
    let mut results = ["PASS"; 9];
    results[6] = "FAIL";
    let expected = json!([{"row":7,"check":"Not half-installed / boot bytes","result":"FAIL","observed":"row 7 observed"}]);

    let package = offline_package();
    let be = backend();
    observe(&be, healthy());
    preflight_results(&be, results);
    let reply = request(&be, platform_request(&package)).await;
    assert_refused_before_any_write(&be, &reply, "prepared");
    assert_eq!(reply["error"]["preflight"]["refused"], expected, "{reply}");
    assert_eq!(
        reply["error"]["msg"],
        "Preflight refused the install: row 7 'Not half-installed / boot bytes' is FAIL"
    );
    // The script's own output is the evidence, carried verbatim.
    assert!(reply["error"]["raw"].as_str().unwrap().contains("\"Not half-installed / boot bytes\""));

    let file = plugin(None);
    let be = backend();
    observe(&be, healthy());
    preflight_results(&be, results);
    let reply = request(&be, plugin_request(&file)).await;
    assert_refused_before_any_write(&be, &reply, "validated");
    assert_eq!(reply["error"]["preflight"]["refused"], expected, "{reply}");
}

#[tokio::test(start_paused = true)]
async fn an_unknown_preflight_row_refuses_before_the_backup_and_safe_on() {
    // Row 9 is the row the shipped script can never report PASS, so this is the refusal a real
    // headset gets today. One FAIL among UNKNOWNs is the one the message names.
    let package = offline_package();
    let be = backend();
    observe(&be, healthy());
    let mut results = ["PASS"; 9];
    results[8] = "UNKNOWN";
    preflight_results(&be, results);
    let reply = request(&be, platform_request(&package)).await;
    assert_refused_before_any_write(&be, &reply, "prepared");
    assert_eq!(
        reply["error"]["preflight"]["refused"],
        json!([{"row":9,"check":"Flight log provably closed","result":"UNKNOWN","observed":"row 9 observed"}])
    );
    assert_eq!(
        reply["error"]["msg"],
        "Preflight refused the install: row 9 'Flight log provably closed' is UNKNOWN"
    );

    let be = backend();
    observe(&be, healthy());
    let mut results = ["UNKNOWN"; 9];
    results[0] = "FAIL";
    preflight_results(&be, results);
    let reply = request(&be, platform_request(&package)).await;
    assert_refused_before_any_write(&be, &reply, "prepared");
    assert_eq!(reply["error"]["preflight"]["refused"].as_array().unwrap().len(), 9);
    assert_eq!(
        reply["error"]["msg"],
        "Preflight refused the install: row 1 'Device present / identified' is FAIL (8 more refusing rows in error.preflight)"
    );
}

#[tokio::test(start_paused = true)]
async fn an_unreadable_or_drifted_preflight_contract_refuses_as_unknown() {
    let (good, _) = preflight_document(["PASS"; 9]);
    let mut cases: Vec<(&str, String, Option<i32>)> = vec![
        ("script or PowerShell missing", String::new(), None),
        ("not JSON", "PREFLIGHT - checks that must pass".into(), Some(0)),
        ("empty stdout, exit 0", String::new(), Some(0)),
    ];
    let mut drift = |what: &'static str, edit: &dyn Fn(&mut Value), exit: i32| {
        let mut doc = good.clone();
        edit(&mut doc);
        cases.push((what, doc.to_string(), Some(exit)));
    };
    drift("schema 2", &|d| d["schema"] = json!(2), 0);
    drift("space rows waived", &|d| d["params"]["skip_space"] = json!(true), 0);
    drift("a row dropped", &|d| {
        d["checks"].as_array_mut().unwrap().pop();
        d["summary"]["pass"] = json!(8);
    }, 0);
    drift("a row renamed", &|d| d["checks"][3]["check"] = json!("Free space (approx)"), 0);
    drift("rows renumbered", &|d| d["checks"][0]["id"] = json!(0), 0);
    drift("a SKIP the backend never asked for", &|d| {
        d["checks"][3]["result"] = json!("SKIP");
        d["summary"]["pass"] = json!(8);
        d["summary"]["skipped"] = json!(1);
    }, 0);
    drift("an unrecognised result word", &|d| d["checks"][2]["result"] = json!("pass"), 0);
    drift("summary disagrees with nine PASS rows", &|d| d["summary"]["exit_code"] = json!(1), 1);
    drift("exit code disagrees with the summary", &|_| {}, 1);
    let package = offline_package();
    for (what, stdout, exit) in cases {
        let be = backend();
        observe(&be, healthy());
        preflight_raw(&be, stdout, exit);
        let reply = request(&be, platform_request(&package)).await;
        assert_refused_before_any_write(&be, &reply, "prepared");
        let refused = reply["error"]["preflight"]["refused"].as_array().unwrap();
        assert!(
            refused.iter().all(|r| r["result"] == "UNKNOWN"),
            "{what}: {reply}"
        );
        assert!(!refused.is_empty(), "{what}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_clean_preflight_proceeds_to_the_backup_and_the_install() {
    let package = offline_package();
    let be = backend();
    observe(&be, healthy());
    preflight_passed(&be);
    backed_up(&be, "platform.install", "v0.1.0");
    ack(&be, "safe", &["on"]);
    ack(&be, "install", &["--local", "<dir>", "--yes"]);
    ack(&be, "safe", &["off"]);
    be.tool.push(argv("start", &[]), json!({"generation":"new"}));
    let mut state = healthy();
    state["generation"] = json!("new");
    observe(&be, state);
    be.tool.push(argv("logs", &[]), json!([]));
    let reply = request(&be, platform_request(&package)).await;
    assert_eq!(reply["ok"], true, "{reply}");
    be.tool.assert_finished();
    let calls = be.tool.calls();
    let at = |what: &[String]| calls.iter().position(|c| c.as_slice() == what).unwrap();
    let gate = at(&preflight_argv());
    let first_write = calls
        .iter()
        .position(|c| !device_writes(std::slice::from_ref(c)).is_empty())
        .unwrap();
    assert_eq!(calls[first_write][1], "backup");
    assert!(gate < first_write && gate > at(&argv("status", &[])), "{calls:?}");
    // The gate answers once per transaction, not per write.
    assert_eq!(calls.iter().filter(|c| **c == preflight_argv()).count(), 1);
}

#[tokio::test(start_paused = true)]
async fn the_production_runner_fails_closed_when_powershell_or_the_script_is_missing() {
    use gogglesctl_backend::dispatch::preflight::Script;
    let nowhere = std::env::temp_dir().join("no-such-dir-preflight").join("preflight.ps1");
    for runner in [
        Script::at(None, vec![nowhere.clone()]),
        Script::at(Some("C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe".into()), vec![nowhere.clone()]),
    ] {
        let mut be = backend();
        be.config.preflight = std::sync::Arc::new(runner);
        observe(&be, healthy());
        let reply = request(&be, platform_request(&offline_package())).await;
        assert_eq!(code(&reply), "E_PREFLIGHT_REFUSED", "{reply}");
        let refused = &reply["error"]["preflight"]["refused"];
        assert_eq!(refused[0]["row"], Value::Null, "{reply}");
        assert_eq!(refused[0]["result"], "UNKNOWN");
        assert!(refused[0]["observed"].as_str().unwrap().contains("could not be run"));
        // Nothing reached the replay after `status`: no backup, no safe flag.
        assert_eq!(be.tool.calls(), vec![argv("status", &[])]);
        be.tool.assert_finished();
    }
}

/// The anti-drift check: the real `scripts/preflight.ps1` must emit a document this backend can
/// read row for row. An empty USB fixture keeps this test disconnected even when the owner
/// is using the headset. Every refusal must name a row from the actual script.
#[tokio::test]
async fn the_shipped_script_is_read_row_for_row_and_refuses_with_no_headset() {
    use gogglesctl_backend::dispatch::preflight::{self, Runner, Script};
    use gogglesctl_backend::{package::Stage, tool::{Tool, ToolyaProcess}};
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/preflight.ps1");
    let powershell = std::env::var_os("SystemRoot")
        .map(|root| std::path::PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .expect("Windows PowerShell path");
    let stage = Stage::new().expect("test staging");
    let empty = stage.write("usb.json", b"[]").expect("empty USB fixture");
    let runner = Script::at(Some(powershell.clone()), vec![script]);
    let mut args = runner.describe();
    args.extend(["-PnpFixture".into(), empty.to_string_lossy().into_owned()]);
    let (process, failure) = match ToolyaProcess::new(powershell).run(&args[1..], preflight::DEADLINE).await {
        Ok(process) => (process, None),
        Err(cause) => (cause.output, Some(cause.code)),
    };
    let refused = preflight::verdict(&process, failure).expect_err("the shipped gate must not open");
    assert!(
        refused.iter().all(|row| row.row.is_some()),
        "the live script drifted from preflight::ROWS: {refused:?}\nstdout: {}\nstderr: {}",
        process.stdout,
        process.stderr
    );
    assert_eq!(refused.len(), 9, "{refused:?}");
}
