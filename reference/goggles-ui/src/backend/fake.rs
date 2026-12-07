//! Fake in-process backend replaying recorded envelopes (BRIEF §12 step 1).
//! It speaks exactly the §2 wire format, so everything above it is the same
//! code path the real process will use.
use super::transport::{Recv, Transport, BACKEND_EXE};
use crate::domain::state::AppState;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    State(AppState),
    /// Accepts writes, never replies (criterion 8).
    Hang,
}

impl Scenario {
    pub fn label(self) -> String {
        match self {
            Self::State(s) => format!("{} · {}", s.index(), s.name()),
            Self::Hang => "never responds".to_owned(),
        }
    }
}

/// Recorded `status` payloads, one per state.
fn status_fixture(s: AppState) -> Value {
    let none = json!({"installed":false,"version":"","bootcount_pending":false,"safe_mode":false});
    let no_session = json!({"adb":false,"uid":-1,"selinux":"","exec_probe":false});
    let device = json!({"present":true,"serial":"29020A3F1C","build":"V01.02.0300"});
    let root = json!({"adb":true,"uid":0,"selinux":"permissive","exec_probe":true});
    let installed =
        json!({"installed":true,"version":"v0.1.0","bootcount_pending":false,"safe_mode":false});
    match s {
        AppState::BackendMissing | AppState::Ready => {
            json!({"device":device,"session":root,"platform":installed})
        }
        AppState::NoDevice => {
            json!({"device":{"present":false,"serial":"","build":""},"session":no_session,"platform":none})
        }
        AppState::NoAdb => json!({"device":device,"session":no_session,"platform":none}),
        AppState::NoPrivilege => {
            json!({"device":device,"session":{"adb":true,"uid":2000,"selinux":"enforcing","exec_probe":false},"platform":none})
        }
        AppState::NoPlatform => json!({"device":device,"session":root,"platform":none}),
        AppState::BootcountPending => json!({"device":device,"session":root,
            "platform":{"installed":true,"version":"v0.1.0","bootcount_pending":true,"safe_mode":true}}),
    }
}

fn ok(data: Value) -> String {
    json!({"ok":true,"data":data}).to_string()
}
fn err(code: &str, msg: &str, raw: &str) -> String {
    json!({"ok":false,"error":{"code":code,"msg":msg,"raw":raw}}).to_string()
}

pub struct FakeTransport {
    scenario: Scenario,
    latency: f32,
    running: bool,
    pending: Option<(Instant, String, String)>,
    status: Value,
}

impl FakeTransport {
    pub fn new(scenario: Scenario, latency: f32) -> Self {
        let st = match scenario {
            Scenario::State(s) => s,
            Scenario::Hang => AppState::Ready,
        };
        Self {
            scenario,
            latency,
            running: false,
            pending: None,
            status: status_fixture(st),
        }
    }

    fn reply_for(&mut self, line: &str) -> (u64, String) {
        let req: Value = serde_json::from_str(line).unwrap_or(Value::Null);
        let cmd = req.get("cmd").and_then(Value::as_str).unwrap_or("");
        match cmd {
            "status" => (120, ok(self.status.clone())),
            "mods.list" => (
                150,
                ok(json!([
                    {"id":"doom","name":"Doom","enabled":true,"path":"/vendor/natartos/mods/mod_doom.so"},
                    {"id":"osd_clock","name":"OSD clock","enabled":false,"path":"/vendor/natartos/mods/mod_osd_clock.so"}
                ])),
            ),
            "platform.install" => {
                if let Some(p) = self.status.get_mut("platform") {
                    *p = json!({"installed":true,"version":"v0.1.0","bootcount_pending":false,"safe_mode":false});
                }
                (2500, ok(json!({})))
            }
            "platform.uninstall" | "safe.set" | "mods.set" | "reboot" => (600, ok(json!({}))),
            _ => (
                50,
                err("E_UNKNOWN_CMD", &format!("Unknown command {cmd}"), line),
            ),
        }
    }
}

impl Transport for FakeTransport {
    fn name(&self) -> String {
        format!("fake: {}", self.scenario.label())
    }

    fn start(&mut self) -> Result<(), String> {
        if self.scenario == Scenario::State(AppState::BackendMissing) {
            return Err(format!(
                "{BACKEND_EXE} not found in the app's runtime folder or development locations (fake)"
            ));
        }
        self.running = true;
        Ok(())
    }

    fn write_line(&mut self, line: &str) -> Result<(), String> {
        if !self.running {
            return Err("fake backend is not running".to_owned());
        }
        if self.scenario == Scenario::Hang {
            return Ok(());
        }
        let (ms, reply) = self.reply_for(line);
        let cmd = serde_json::from_str::<Value>(line)
            .ok()
            .and_then(|v| v.get("cmd").and_then(Value::as_str).map(str::to_owned));
        let stderr = format!("[fake] handling {}\n", cmd.unwrap_or_default());
        let delay = Duration::from_millis((ms as f32 * self.latency) as u64);
        self.pending = Some((Instant::now() + delay, reply, stderr));
        Ok(())
    }

    fn recv(&mut self, wait: Duration) -> Recv {
        let Some((at, _, _)) = &self.pending else {
            std::thread::sleep(wait);
            return Recv::Pending;
        };
        let now = Instant::now();
        if *at > now + wait {
            std::thread::sleep(wait);
            return Recv::Pending;
        }
        std::thread::sleep(at.saturating_duration_since(now));
        match self.pending.take() {
            Some((_, stdout, stderr)) => Recv::Line { stdout, stderr },
            None => Recv::Pending,
        }
    }

    fn stop(&mut self) {
        self.running = false;
        self.pending = None;
    }
}
