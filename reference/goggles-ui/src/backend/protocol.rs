//! BRIEF §2 wire format and §5.1 ActivityRecord. No egui, no threads, no I/O:
//! bytes in, typed values out. Fully unit-tested.
use crate::domain::state::Mutation;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, SystemTime};

/// The frozen request set. Serialises with `cmd` first, then fields in
/// declaration order, matching the brief's examples byte for byte.
// The whole frozen set is defined now; steps 4-6 send the rest.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "cmd")]
pub enum Request {
    #[serde(rename = "status")]
    Status,
    #[serde(rename = "mods.list")]
    ModsList,
    #[serde(rename = "mods.set")]
    ModsSet { id: String, enabled: bool },
    #[serde(rename = "plugin.validate")]
    PluginValidate {
        path: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        sha256: Option<String>,
    },
    #[serde(rename = "plugin.install")]
    PluginInstall {
        path: String,
        safe_mode_first: bool,
        confirm: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        sha256: Option<String>,
    },
    #[serde(rename = "platform.install")]
    PlatformInstall {
        confirm: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        local: Option<String>,
    },
    #[serde(rename = "platform.uninstall")]
    PlatformUninstall { confirm: String },
    #[serde(rename = "platform.recover")]
    PlatformRecover { confirm: String },
    #[serde(rename = "safe.set")]
    SafeSet {
        on: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        confirm: Option<String>,
    },
    #[serde(rename = "reboot")]
    Reboot { confirm: String },
    #[serde(rename = "logs.tail")]
    LogsTail { n: u32 },
    #[serde(rename = "snapshot")]
    Snapshot { out: String },
    #[serde(rename = "adb.enable")]
    AdbEnable { confirm: String },
}

pub const DEADLINE_READ: Duration = Duration::from_secs(65);
pub const DEADLINE_MUTATING: Duration = Duration::from_secs(1200);

impl Request {
    pub fn cmd(&self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::ModsList => "mods.list",
            Self::ModsSet { .. } => "mods.set",
            Self::PluginValidate { .. } => "plugin.validate",
            Self::PluginInstall { .. } => "plugin.install",
            Self::PlatformInstall { .. } => "platform.install",
            Self::PlatformUninstall { .. } => "platform.uninstall",
            Self::PlatformRecover { .. } => "platform.recover",
            Self::SafeSet { .. } => "safe.set",
            Self::Reboot { .. } => "reboot",
            Self::LogsTail { .. } => "logs.tail",
            Self::Snapshot { .. } => "snapshot",
            Self::AdbEnable { .. } => "adb.enable",
        }
    }

    pub fn mutation(&self) -> Option<Mutation> {
        Some(match self {
            Self::ModsSet { enabled: false, .. } => Mutation::ModsDisable,
            Self::ModsSet { .. } => Mutation::ModsSet,
            Self::PluginInstall { .. } => Mutation::PluginInstall,
            Self::PlatformInstall { .. } => Mutation::PlatformInstall,
            Self::PlatformUninstall { .. } => Mutation::PlatformUninstall,
            Self::PlatformRecover { .. } => Mutation::Recover,
            Self::SafeSet { on: true, .. } => Mutation::SafeOn,
            Self::SafeSet { .. } => Mutation::SafeSet,
            Self::Reboot { .. } => Mutation::Reboot,
            Self::AdbEnable { .. } => Mutation::EnableAdb,
            Self::Status
            | Self::ModsList
            | Self::PluginValidate { .. }
            | Self::LogsTail { .. }
            | Self::Snapshot { .. } => return None,
        })
    }

    pub fn deadline(&self) -> Duration {
        // A transaction contains several bounded tool calls plus health and compensation.
        // This is a transport watchdog, not the deadline of an individual tool invocation.
        if matches!(
            self,
            Self::PluginInstall { .. } | Self::PlatformInstall { .. }
        ) {
            return Duration::from_secs(1200);
        }
        if self.mutation().is_some() {
            DEADLINE_MUTATING
        } else {
            DEADLINE_READ
        }
    }

    /// One line for stdin, without the trailing newline.
    pub fn to_line(&self) -> String {
        // Serialising a plain enum of strings/bools/ints cannot fail.
        serde_json::to_string(self).unwrap_or_else(|_| format!("{{\"cmd\":\"{}\"}}", self.cmd()))
    }

    pub fn confirmed(mut self, value: String) -> Self {
        match &mut self {
            Self::PluginInstall { confirm, .. }
            | Self::PlatformInstall { confirm, .. }
            | Self::PlatformUninstall { confirm }
            | Self::PlatformRecover { confirm }
            | Self::Reboot { confirm }
            | Self::AdbEnable { confirm } => *confirm = value,
            Self::SafeSet { confirm, .. } => *confirm = Some(value),
            _ => {}
        }
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackendError {
    pub code: String,
    pub msg: String,
    pub raw: String,
    pub steps: Vec<String>,
    pub rollback: Option<Rollback>,
}
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Rollback {
    pub attempted: bool,
    pub safe_mode: Option<bool>,
    pub code: Option<String>,
}

/// `cmd` of a record created for a line nobody asked for.
pub const UNSOLICITED: &str = "(no request)";

/// UI-synthesised codes. The backend never sends these.
pub mod codes {
    pub const TIMEOUT: &str = "E_TIMEOUT";
    pub const EXITED: &str = "E_BACKEND_EXITED";
    pub const BAD_ENVELOPE: &str = "E_BAD_ENVELOPE";
    pub const NOT_RUNNING: &str = "E_BACKEND_NOT_RUNNING";
    pub const BLOCKED: &str = "E_BLOCKED";
}

fn is_screaming_snake(s: &str) -> bool {
    !s.is_empty()
        && s.starts_with(|c: char| c.is_ascii_uppercase())
        && s.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Parse one stdout line. `Ok(Ok(data))` / `Ok(Err(backend error))` for a
/// well-formed envelope, `Err(reason)` for anything malformed.
pub fn parse_envelope(value: &Value) -> Result<Result<Value, BackendError>, String> {
    let obj = value.as_object().ok_or("envelope is not an object")?;
    match obj.get("ok") {
        Some(Value::Bool(true)) => obj
            .get("data")
            .cloned()
            .map(Ok)
            .ok_or_else(|| "ok envelope has no data".to_owned()),
        Some(Value::Bool(false)) => {
            let e = obj
                .get("error")
                .and_then(Value::as_object)
                .ok_or("error envelope has no error object")?;
            let field = |k: &str| e.get(k).and_then(Value::as_str).map(str::to_owned);
            let code = field("code").ok_or("error.code missing")?;
            if !is_screaming_snake(&code) {
                return Err(format!("error.code {code:?} is not SCREAMING_SNAKE"));
            }
            let msg = field("msg").ok_or("error.msg missing")?;
            let raw = field("raw").ok_or("error.raw missing")?;
            let steps = match e.get("steps") {
                Some(value) => {
                    serde_json::from_value(value.clone()).map_err(|_| "error.steps is invalid")?
                }
                None => Vec::new(),
            };
            let rollback = match e.get("rollback") {
                Some(value) => serde_json::from_value(value.clone())
                    .map_err(|_| "error.rollback is invalid")?,
                None => None,
            };
            Ok(Err(BackendError {
                code,
                msg,
                raw,
                steps,
                rollback,
            }))
        }
        _ => Err("envelope.ok is not a boolean".to_owned()),
    }
}

/// BRIEF §5.1. `ok == None` means in flight.
#[derive(Debug, Clone, PartialEq)]
pub struct ActivityRecord {
    pub id: String,
    pub t_start: SystemTime,
    pub t_end: Option<SystemTime>,
    pub cmd: String,
    /// Exact bytes sent, parsed.
    pub request: Value,
    /// Exact line written to stdin, without the newline (UI-side addition).
    pub request_raw: String,
    pub response: Option<Value>,
    pub ok: Option<bool>,
    pub error_code: Option<String>,
    pub stdout_raw: String,
    pub stderr_raw: String,
    /// The error as it was shown inline, for the detail pane (UI-side addition).
    pub error: Option<BackendError>,
}

impl ActivityRecord {
    /// Created before the call is sent. Returns the record and the line to write.
    pub fn begin(id: String, req: &Request, now: SystemTime) -> (Self, String) {
        let line = req.to_line();
        let request = serde_json::from_str(&line).unwrap_or(Value::Null);
        let rec = Self {
            id,
            t_start: now,
            t_end: None,
            cmd: req.cmd().to_owned(),
            request,
            request_raw: line.clone(),
            response: None,
            ok: None,
            error_code: None,
            stdout_raw: String::new(),
            stderr_raw: String::new(),
            error: None,
        };
        (rec, line)
    }

    /// A stdout line that arrived with no request in flight. Never dropped:
    /// it becomes a failed record of its own (BRIEF §2, malformed lines).
    pub fn unsolicited(id: String, stdout: &str, stderr: &str, now: SystemTime) -> Self {
        let mut rec = Self {
            id,
            t_start: now,
            t_end: Some(now),
            cmd: UNSOLICITED.to_owned(),
            request: Value::Null,
            request_raw: String::new(),
            response: serde_json::from_str(stdout).ok(),
            ok: None,
            error_code: None,
            stdout_raw: stdout.to_owned(),
            stderr_raw: stderr.to_owned(),
            error: None,
        };
        rec.fail(
            codes::BAD_ENVELOPE,
            "The backend wrote a line while no request was in flight".to_owned(),
            stdout.to_owned(),
        );
        rec
    }

    /// Complete from a stdout line. Never panics; malformed input yields E_BAD_ENVELOPE.
    #[allow(clippy::result_large_err)] // error stays inline: it is cloned into records verbatim
    pub fn finish_line(
        &mut self,
        stdout: &str,
        stderr: &str,
        now: SystemTime,
    ) -> Result<Value, BackendError> {
        self.stdout_raw = stdout.to_owned();
        self.stderr_raw.push_str(stderr);
        self.t_end = Some(now);
        let parsed: Value = match serde_json::from_str(stdout) {
            Ok(v) => v,
            Err(e) => {
                return Err(self.fail(
                    codes::BAD_ENVELOPE,
                    format!("Response to {} is not JSON ({e})", self.cmd),
                    stdout.to_owned(),
                ));
            }
        };
        self.response = Some(parsed.clone());
        match parse_envelope(&parsed) {
            Ok(Ok(data)) => {
                self.ok = Some(true);
                Ok(data)
            }
            Ok(Err(be)) => {
                self.ok = Some(false);
                self.error_code = Some(be.code.clone());
                self.error = Some(be.clone());
                Err(be)
            }
            Err(reason) => Err(self.fail(
                codes::BAD_ENVELOPE,
                format!("Malformed envelope: {reason}"),
                stdout.to_owned(),
            )),
        }
    }

    /// Complete with a UI-synthesised failure (timeout, exit, not running).
    pub fn fail(&mut self, code: &str, msg: String, raw: String) -> BackendError {
        if self.t_end.is_none() {
            self.t_end = Some(SystemTime::now());
        }
        let e = BackendError {
            code: code.to_owned(),
            msg,
            raw,
            ..Default::default()
        };
        self.ok = Some(false);
        self.error_code = Some(e.code.clone());
        self.error = Some(e.clone());
        e
    }

    pub fn elapsed(&self, now: SystemTime) -> Duration {
        self.t_end
            .unwrap_or(now)
            .duration_since(self.t_start)
            .unwrap_or_default()
    }
}

/// BRIEF §8: `ms` under 1000, then `1.4 s`.
pub fn fmt_duration(d: Duration) -> String {
    let ms = d.as_millis();
    if ms < 1000 {
        format!("{ms} ms")
    } else {
        format!("{:.1} s", d.as_secs_f64())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_match_contract_bytes() {
        let cases = [
            (Request::Status, r#"{"cmd":"status"}"#),
            (Request::ModsList, r#"{"cmd":"mods.list"}"#),
            (
                Request::ModsSet {
                    id: "doom".into(),
                    enabled: false,
                },
                r#"{"cmd":"mods.set","id":"doom","enabled":false}"#,
            ),
            (
                Request::PluginValidate {
                    path: r"C:\x\mod_x.so".into(),
                    sha256: None,
                },
                r#"{"cmd":"plugin.validate","path":"C:\\x\\mod_x.so"}"#,
            ),
            (
                Request::PluginInstall {
                    path: r"C:\x\mod_x.so".into(),
                    safe_mode_first: true,
                    confirm: "x".into(),
                    sha256: None,
                },
                r#"{"cmd":"plugin.install","path":"C:\\x\\mod_x.so","safe_mode_first":true,"confirm":"x"}"#,
            ),
            (
                Request::PlatformInstall {
                    confirm: "install".into(),
                    local: None,
                },
                r#"{"cmd":"platform.install","confirm":"install"}"#,
            ),
            (
                Request::PlatformUninstall {
                    confirm: "uninstall".into(),
                },
                r#"{"cmd":"platform.uninstall","confirm":"uninstall"}"#,
            ),
            (
                Request::SafeSet {
                    on: true,
                    confirm: None,
                },
                r#"{"cmd":"safe.set","on":true}"#,
            ),
            (
                Request::Reboot {
                    confirm: "reboot".into(),
                },
                r#"{"cmd":"reboot","confirm":"reboot"}"#,
            ),
            (
                Request::LogsTail { n: 200 },
                r#"{"cmd":"logs.tail","n":200}"#,
            ),
            (
                Request::Snapshot {
                    out: r"C:\s.png".into(),
                },
                r#"{"cmd":"snapshot","out":"C:\\s.png"}"#,
            ),
        ];
        for (req, line) in cases {
            assert_eq!(req.to_line(), line);
            let v: Value = serde_json::from_str(line).unwrap();
            assert_eq!(v["cmd"], req.cmd());
        }
    }

    #[test]
    fn round_trip_records_exact_bytes() {
        let (mut rec, line) = ActivityRecord::begin(
            "id".into(),
            &Request::ModsSet {
                id: "doom".into(),
                enabled: true,
            },
            SystemTime::UNIX_EPOCH,
        );
        assert_eq!(rec.request_raw, line);
        assert_eq!(rec.ok, None);
        let reply = r#"{"ok":true,"data":{}}"#;
        let data = rec
            .finish_line(reply, "diag\n", SystemTime::UNIX_EPOCH)
            .unwrap();
        assert_eq!(data, serde_json::json!({}));
        assert_eq!(rec.stdout_raw, reply);
        assert_eq!(rec.stderr_raw, "diag\n");
        assert_eq!(rec.ok, Some(true));
        // Pretty-printing preserves key order (preserve_order): same JSON as the wire.
        assert_eq!(
            serde_json::to_string(rec.response.as_ref().unwrap()).unwrap(),
            reply
        );
    }

    #[test]
    fn backend_error_kept_verbatim() {
        let (mut rec, _) =
            ActivityRecord::begin("id".into(), &Request::Status, SystemTime::UNIX_EPOCH);
        let line = r#"{"ok":false,"error":{"code":"E_NO_DEVICE","msg":"No device on USB","raw":"adb: no devices\n"}}"#;
        let e = rec
            .finish_line(line, "", SystemTime::UNIX_EPOCH)
            .unwrap_err();
        assert_eq!(
            e,
            BackendError {
                code: "E_NO_DEVICE".into(),
                msg: "No device on USB".into(),
                raw: "adb: no devices\n".into(),
                ..Default::default()
            }
        );
        assert_eq!(rec.error_code.as_deref(), Some("E_NO_DEVICE"));
    }

    #[test]
    fn malformed_lines_become_bad_envelope() {
        for line in [
            "not json",
            "",
            r#"[1,2]"#,
            r#"{"ok":"yes"}"#,
            r#"{"ok":true}"#,
            r#"{"ok":false,"error":{"code":"lower","msg":"m","raw":""}}"#,
            r#"{"ok":false,"error":{"code":"E_X","msg":"m"}}"#,
        ] {
            let (mut rec, _) =
                ActivityRecord::begin("id".into(), &Request::Status, SystemTime::UNIX_EPOCH);
            let e = rec
                .finish_line(line, "", SystemTime::UNIX_EPOCH)
                .unwrap_err();
            assert_eq!(e.code, codes::BAD_ENVELOPE, "line {line:?}");
            assert_eq!(rec.stdout_raw, line);
            assert_eq!(rec.ok, Some(false));
        }
    }

    #[test]
    fn deadlines() {
        assert_eq!(Request::Status.deadline(), DEADLINE_READ);
        assert_eq!(
            Request::PluginValidate {
                path: String::new(),
                sha256: None
            }
            .deadline(),
            DEADLINE_READ
        );
        assert_eq!(
            Request::Reboot {
                confirm: "reboot".into()
            }
            .deadline(),
            DEADLINE_MUTATING
        );
        assert_eq!(
            Request::PlatformInstall {
                confirm: "install".into(),
                local: None
            }
            .deadline(),
            DEADLINE_MUTATING
        );
    }

    #[test]
    fn duration_format() {
        assert_eq!(fmt_duration(Duration::from_millis(999)), "999 ms");
        assert_eq!(fmt_duration(Duration::from_millis(1400)), "1.4 s");
    }
}
