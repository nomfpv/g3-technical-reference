//! The execution probe's three values must survive the gate: `Some(false)` is the
//! device's own refusal, `None` is a probe that never got an answer. These fixtures
//! pin both ends — the mutation gate that must tell them apart, and the recovery
//! exemption that deliberately ignores both.
mod common;
use common::*;
use gogglesctl_backend::tool::argv;
use serde_json::{Value, json};

fn code(value: &Value) -> String {
    value
        .get("error")
        .and_then(|error| error.get("code"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("expected a typed failure code in {value}"))
        .into()
}

fn with_probe(answer: Value) -> Value {
    let mut status = healthy();
    status["status"]["session"]["exec_probe"] = answer;
    status
}

#[tokio::test(start_paused = true)]
async fn a_refused_probe_and_an_unanswered_probe_are_different_failures() {
    let be = backend();
    observe(&be, with_probe(json!(false)));
    let refused = request(&be, json!({"cmd":"reboot","confirm":"reboot"})).await;
    assert_eq!(code(&refused), "E_EXEC_PROBE_FAILED", "{refused}");
    assert_eq!(be.tool.calls(), vec![argv("status", &[])]);
    be.tool.assert_finished();

    let be = backend();
    observe(&be, with_probe(Value::Null));
    let unanswered = request(&be, json!({"cmd":"reboot","confirm":"reboot"})).await;
    assert_eq!(
        code(&unanswered),
        "E_STATE_UNKNOWN",
        "a probe we could not ask must not be reported as the device saying no: {unanswered}"
    );
    assert_ne!(
        code(&unanswered),
        code(&refused),
        "refusal and no answer must stay distinguishable at the gate"
    );
    assert_eq!(be.tool.calls(), vec![argv("status", &[])]);
    be.tool.assert_finished();
}

#[tokio::test(start_paused = true)]
async fn recovery_may_run_when_the_probe_answer_is_unknown_or_refused() {
    // Deliberate exemption kept as it was: disabling a mod, clearing the bootcount and
    // entering safe mode are the un-brick actions, so neither answer blocks them. The
    // command itself reports a real write failure.
    for answer in [json!(false), Value::Null] {
        let be = backend();
        observe(&be, with_probe(answer.clone()));
        be.tool.push(
            argv("mods", &[]),
            json!([{"id":"x","name":"X","enabled":true,"path":"/vendor/natartos/mods/x.so"}]),
        );
        ack(&be, "mods", &["unload", "x"]);
        let reply = request(&be, json!({"cmd":"mods.set","id":"x","enabled":false})).await;
        assert_eq!(reply["ok"], true, "exec_probe={answer}: {reply}");
        assert_eq!(be.tool.calls().last(), Some(&argv("mods", &["unload", "x"])));
        be.tool.assert_finished();
    }
    for answer in [json!(false), Value::Null] {
        let be = backend();
        observe(&be, with_probe(answer.clone()));
        ack(&be, "safe", &["on"]);
        let reply = request(&be, json!({"cmd":"safe.set","on":true})).await;
        assert_eq!(reply["ok"], true, "exec_probe={answer}: {reply}");
        be.tool.assert_finished();
    }
}
