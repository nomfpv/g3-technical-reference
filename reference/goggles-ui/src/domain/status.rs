//! The `status` payload: parsed by hand rather than derived, so a key that is absent,
//! null or the wrong type becomes `None`, never `false`, `0` or `""` — and the firmware
//! verdict defaults to `Unknown`, never `Match`. Nothing is defaulted in from this side.
//! `privileged()` stays `None` unless both `session.uid` and `session.exec_probe`
//! arrived, so "not received" is reported as unknown, never as "not privileged".
use serde_json::Value;

/// Verdict for the pinned stock build, mirroring `device.firmware.pin` on the wire
/// (`goggles-backend/src/protocol.rs`).
///
/// Fail-closed by construction: `Default` is [`FirmwarePin::Unknown`], and anything the
/// wire does not spell `match`/`mismatch` parses as unknown, so a missing or mistyped
/// verdict can never be read as a pass (`docs/FIRMWARE-PIN.md` §2.2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FirmwarePin {
    /// A readable property carries the pinned build.
    Match,
    /// A property was readable and none carries the pin: both install paths refuse.
    Mismatch,
    /// No verdict arrived. The backend refuses it as `E_STATE_UNKNOWN`, never a pass.
    #[default]
    Unknown,
}

impl FirmwarePin {
    fn from_value(v: Option<&Value>) -> Self {
        match v.and_then(Value::as_str) {
            Some("match") => Self::Match,
            Some("mismatch") => Self::Mismatch,
            _ => Self::Unknown,
        }
    }

    /// The wire spelling, for hover text and test re-emission.
    pub fn name(self) -> &'static str {
        match self {
            Self::Match => "match",
            Self::Mismatch => "mismatch",
            Self::Unknown => "unknown",
        }
    }
}

/// `device.firmware`: the backend's verdict plus the two readings behind it.
///
/// The string alone is not evidence — a staged update can leave the display id stale
/// (`docs/FIRMWARE-PIN.md` §2.2) — so every renderer takes its tone from [`Self::pin`]
/// and never from the build text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Firmware {
    pub pin: FirmwarePin,
    /// The pinned build the verdict was graded against (`"1600"` today).
    pub expected: Option<String>,
    /// Both observation sites, verbatim, as the backend reported them.
    pub observed: Option<String>,
}

impl Firmware {
    fn from_value(v: Option<&Value>) -> Self {
        let text = |key: &str| {
            v.and_then(|v| v.get(key))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .filter(|s| !s.is_empty())
        };
        Self {
            pin: FirmwarePin::from_value(v.and_then(|v| v.get("pin"))),
            expected: text("expected"),
            observed: text("observed"),
        }
    }

    /// What to show for this verdict: the observed display id when one arrived.
    ///
    /// `None` means there is nothing readable to show, and the caller renders unknown
    /// rather than inventing a value.
    pub fn text<'a>(&'a self, build: Option<&'a str>) -> Option<&'a str> {
        build.filter(|b| !b.is_empty()).or(match self.pin {
            FirmwarePin::Match => self.expected.as_deref(),
            FirmwarePin::Mismatch => Some("not the pinned build"),
            FirmwarePin::Unknown => None,
        })
    }

    /// Why both write paths will refuse, or `None` on a match.
    ///
    /// Same rule *and the same sentences* as `dispatch::firmware_requirement`
    /// (`goggles-backend/src/dispatch.rs`): only `Match` proceeds, and an unreadable
    /// property is refused rather than assumed. The UI gates its buttons and its
    /// confirm dialog on this one string, so what the user reads is what the backend
    /// would have replied.
    pub fn refusal(&self) -> Option<String> {
        let pinned = match self.expected.as_deref().filter(|e| !e.is_empty()) {
            Some(expected) => format!("the pinned {expected} build"),
            None => "the pinned build".to_owned(),
        };
        match self.pin {
            FirmwarePin::Match => None,
            FirmwarePin::Mismatch => Some(match self.observed.as_deref() {
                Some(observed) => format!("Device firmware does not match {pinned}: {observed}"),
                None => format!("Device firmware does not match {pinned}"),
            }),
            FirmwarePin::Unknown => Some(format!(
                "Device firmware is unknown; {pinned} must be observed before a write"
            )),
        }
    }
}

/// `status` payload (BRIEF §2). Every field is optional: absent or mistyped
/// means "not received", which the UI renders as unknown.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub device: Device,
    pub session: Session,
    pub platform: Platform,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    pub present: Option<bool>,
    pub serial: Option<String>,
    /// `ro.build.display.id`: the property shown as "Firmware". Stale-able, so it is
    /// never graded on its own (`docs/FIRMWARE-PIN.md` §2.2).
    pub build: Option<String>,
    /// `ro.build.version.incremental`: the property the vendor's own bootstrap tests.
    pub build_incremental: Option<String>,
    /// The pinned-build verdict. Absent on the wire means unknown, never a pass.
    pub firmware: Firmware,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Session {
    pub adb: Option<bool>,
    pub uid: Option<i64>,
    pub selinux: Option<String>,
    pub exec_probe: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Platform {
    pub installed: Option<bool>,
    pub version: Option<String>,
    pub bootcount_pending: Option<bool>,
    pub safe_mode: Option<bool>,
}

fn get<'a>(v: &'a Value, obj: &str, key: &str) -> Option<&'a Value> {
    v.get(obj)?.get(key)
}
fn b(v: &Value, o: &str, k: &str) -> Option<bool> {
    get(v, o, k)?.as_bool()
}
fn s(v: &Value, o: &str, k: &str) -> Option<String> {
    get(v, o, k)?.as_str().map(str::to_owned)
}
fn i(v: &Value, o: &str, k: &str) -> Option<i64> {
    get(v, o, k)?.as_i64()
}

impl Status {
    pub fn from_value(v: &Value) -> Status {
        Status {
            device: Device {
                present: b(v, "device", "present"),
                serial: s(v, "device", "serial"),
                build: s(v, "device", "build"),
                build_incremental: s(v, "device", "build_incremental"),
                firmware: Firmware::from_value(get(v, "device", "firmware")),
            },
            session: Session {
                adb: b(v, "session", "adb"),
                uid: i(v, "session", "uid"),
                selinux: s(v, "session", "selinux"),
                exec_probe: b(v, "session", "exec_probe"),
            },
            platform: Platform {
                installed: b(v, "platform", "installed"),
                version: s(v, "platform", "version"),
                bootcount_pending: b(v, "platform", "bootcount_pending"),
                safe_mode: b(v, "platform", "safe_mode"),
            },
        }
    }

    /// Privilege is established only when uid and exec_probe were both received.
    pub fn privileged(&self) -> Option<bool> {
        Some(self.session.uid? == 0 && self.session.exec_probe?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Test-only re-emission of a parsed `Status` back into the BRIEF §2 shape.
    /// `Status` carries no `Serialize` impl and adding one would be a non-test
    /// change, so the round-trip comparison lives here.
    fn to_value(st: &Status) -> serde_json::Value {
        json!({
            "device": {
                "present": st.device.present,
                "serial": st.device.serial,
                "build": st.device.build,
                "build_incremental": st.device.build_incremental,
                "firmware": {
                    "pin": st.device.firmware.pin.name(),
                    "expected": st.device.firmware.expected,
                    "observed": st.device.firmware.observed,
                },
            },
            "session": {
                "adb": st.session.adb,
                "uid": st.session.uid,
                "selinux": st.session.selinux,
                "exec_probe": st.session.exec_probe,
            },
            "platform": {
                "installed": st.platform.installed,
                "version": st.platform.version,
                "bootcount_pending": st.platform.bootcount_pending,
                "safe_mode": st.platform.safe_mode,
            },
        })
    }

    #[test]
    fn missing_and_mistyped_fields_become_none() {
        let st = Status::from_value(&json!({"device":{"present":"yes","serial":"X"},"session":{}}));
        assert_eq!(st.device.present, None);
        assert_eq!(st.device.serial.as_deref(), Some("X"));
        assert_eq!(st.session.uid, None);
        assert_eq!(st.platform, Platform::default());
        assert_eq!(st.privileged(), None);
    }

    // One test per struct: a key that never arrives stays `None`, and is never
    // filled in from a default such as `false`, `0` or `""`.

    #[test]
    fn device_missing_fields_are_none_not_defaults() {
        let st = Status::from_value(&json!({"device": {"present": false}}));
        assert_eq!(st.device.present, Some(false));
        assert_eq!(st.device.serial, None);
        assert_eq!(st.device.build, None);
        // `None` is not the empty string the reference backend sends when it has
        // nothing to report: only a received string counts as received.
        assert_ne!(st.device.serial, Some(String::new()));
        assert_ne!(st.device.build, Some(String::new()));
        // A whole section that never arrives leaves every field unknown.
        let absent = Status::from_value(&json!({"session": {}}));
        assert_eq!(absent.device, Device::default());
        assert_eq!(absent.device.present, None);
    }

    #[test]
    fn session_missing_fields_are_none_not_defaults() {
        let st = Status::from_value(&json!({"session": {"adb": true}}));
        assert_eq!(st.session.adb, Some(true));
        assert_eq!(st.session.uid, None);
        assert_eq!(st.session.selinux, None);
        assert_eq!(st.session.exec_probe, None);
        // Privilege needs both of the fields that went missing.
        assert_eq!(st.privileged(), None);
        // A received `uid` of 0 is a value, not a default for "missing".
        let root = Status::from_value(&json!({"session": {"uid": 0}}));
        assert_eq!(root.session.uid, Some(0));
        assert_eq!(root.session.adb, None);
    }

    #[test]
    fn platform_missing_fields_are_none_not_defaults() {
        let st = Status::from_value(&json!({"platform": {"installed": false}}));
        assert_eq!(st.platform.installed, Some(false));
        assert_eq!(st.platform.version, None);
        assert_eq!(st.platform.bootcount_pending, None);
        assert_eq!(st.platform.safe_mode, None);
        assert_ne!(st.platform.version, Some(String::new()));
        assert_eq!(st.platform, Platform {
            installed: Some(false),
            version: None,
            bootcount_pending: None,
            safe_mode: None,
        });
    }

    #[test]
    fn mistyped_fields_become_none_without_panicking() {
        // Every leaf key is present and every one has the wrong type: numbers
        // and strings where booleans belong, own-type mismatches for `uid`,
        // `null` anywhere, and non-object sections. Each accessor must yield
        // `None` rather than panic or coerce.
        let st = Status::from_value(&json!({
            "device": {"present": 1, "serial": 42, "build": false},
            "session": {"adb": "true", "uid": "0", "selinux": 7, "exec_probe": null},
            "platform": {"installed": 0, "version": ["v0.1.0"], "bootcount_pending": 0.0, "safe_mode": "no"}
        }));
        assert_eq!(st, Status::default());
        assert_eq!(st.privileged(), None);

        // Sections that are not objects at all.
        let st = Status::from_value(&json!({"device": [], "session": "x", "platform": null}));
        assert_eq!(st, Status::default());

        // A float is not an integer and a quoted integer is not a number.
        let st = Status::from_value(&json!({"session": {"uid": 0.0}}));
        assert_eq!(st.session.uid, None);
        let st = Status::from_value(&json!({"session": {"uid": "0"}}));
        assert_eq!(st.session.uid, None);
        assert_eq!(st.privileged(), None);
    }

    #[test]
    fn empty_object_yields_all_none() {
        let st = Status::from_value(&json!({}));
        assert_eq!(st, Status::default());
        assert_eq!(st.device.present, None);
        assert_eq!(st.device.serial, None);
        assert_eq!(st.device.build, None);
        assert_eq!(st.session.adb, None);
        assert_eq!(st.session.uid, None);
        assert_eq!(st.session.selinux, None);
        assert_eq!(st.session.exec_probe, None);
        assert_eq!(st.platform.installed, None);
        assert_eq!(st.platform.version, None);
        assert_eq!(st.platform.bootcount_pending, None);
        assert_eq!(st.platform.safe_mode, None);
        assert_eq!(st.privileged(), None);
    }

    #[test]
    fn privileged_is_true_only_for_uid_zero_with_a_passing_exec_probe() {
        // Both fields received and both satisfied.
        let st = Status::from_value(&json!({"session": {"uid": 0, "exec_probe": true}}));
        assert_eq!(st.privileged(), Some(true));
        // The other session fields are evidence, not inputs to the decision.
        let st = Status::from_value(&json!(
            {"session": {"adb": false, "uid": 0, "selinux": "enforcing", "exec_probe": true}}
        ));
        assert_eq!(st.privileged(), Some(true));
    }

    #[test]
    fn privileged_is_false_when_uid_or_exec_probe_is_unsatisfied() {
        let cases = [
            json!({"session": {"uid": 2000, "exec_probe": true}}),
            json!({"session": {"uid": -1, "exec_probe": true}}),
            json!({"session": {"uid": 0, "exec_probe": false}}),
            json!({"session": {"adb": true, "uid": 0, "selinux": "permissive", "exec_probe": false}}),
        ];
        for case in cases {
            let st = Status::from_value(&case);
            assert_eq!(st.privileged(), Some(false), "{case}");
        }
    }

    #[test]
    fn privileged_is_unknown_when_uid_or_exec_probe_was_not_received() {
        // "Not received" is not "not privileged": the UI must claim nothing.
        let cases = [
            json!({}),
            json!({"session": {}}),
            json!({"session": {"exec_probe": true}}),
            json!({"session": {"uid": 0}}),
            json!({"session": {"uid": "0", "exec_probe": true}}),
            json!({"session": {"uid": 0, "exec_probe": null}}),
        ];
        for case in cases {
            let st = Status::from_value(&case);
            assert_eq!(st.privileged(), None, "{case}");
        }
    }

    #[test]
    fn full_status_json_round_trips_with_every_field_preserved() {
        // A realistic `status` reply, in the shape and with the values the
        // reference backend sends for a ready device (BRIEF §2).
        let payload = json!({
            "device": {
                "present": true,
                "serial": "29020STUB",
                "build": "V01.02.0300",
                "build_incremental": "29020",
                "firmware": {
                    "pin": "mismatch",
                    "expected": "1600",
                    "observed": "ro.build.display.id=\"V01.02.0300\", ro.build.version.incremental=\"29020\""
                },
            },
            "session": {"adb": true, "uid": 0, "selinux": "permissive", "exec_probe": true},
            "platform": {"installed": true, "version": "v0.1.0", "bootcount_pending": false, "safe_mode": false}
        });

        let st = Status::from_value(&payload);

        // Explicit per-field checks, so a mistake in the test-local `to_value`
        // cannot hide a field the parser dropped.
        assert_eq!(st.device.present, Some(true));
        assert_eq!(st.device.serial.as_deref(), Some("29020STUB"));
        assert_eq!(st.device.build.as_deref(), Some("V01.02.0300"));
        assert_eq!(st.device.build_incremental.as_deref(), Some("29020"));
        assert_eq!(st.device.firmware.pin, FirmwarePin::Mismatch);
        assert_eq!(st.device.firmware.expected.as_deref(), Some("1600"));
        assert!(st.device.firmware.observed.as_deref().unwrap_or("").contains("display.id"));
        assert_eq!(st.session.adb, Some(true));
        assert_eq!(st.session.uid, Some(0));
        assert_eq!(st.session.selinux.as_deref(), Some("permissive"));
        assert_eq!(st.session.exec_probe, Some(true));
        assert_eq!(st.platform.installed, Some(true));
        assert_eq!(st.platform.version.as_deref(), Some("v0.1.0"));
        // A received `false` must stay `Some(false)`, not collapse to `None`.
        assert_eq!(st.platform.bootcount_pending, Some(false));
        assert_eq!(st.platform.safe_mode, Some(false));
        assert_eq!(st.privileged(), Some(true));

        // Whole payload preserved.
        assert_eq!(to_value(&st), payload);

        // Receiving it again from the re-emitted value yields the same struct.
        assert_eq!(Status::from_value(&to_value(&st)), st);
    }

    // One test per verdict, because the whole point of carrying `firmware` is that the
    // three outcomes are distinguishable at the boundary (`docs/FIRMWARE-PIN.md` §2.2).

    #[test]
    fn every_firmware_verdict_survives_the_boundary() {
        for (wire, want) in [
            ("match", FirmwarePin::Match),
            ("mismatch", FirmwarePin::Mismatch),
            ("unknown", FirmwarePin::Unknown),
        ] {
            let st = Status::from_value(&json!({
                "device": {"firmware": {"pin": wire, "expected": "1600", "observed": "ro.build.display.id=\"x\""}}
            }));
            assert_eq!(st.device.firmware.pin, want, "{wire}");
            assert_eq!(st.device.firmware.expected.as_deref(), Some("1600"), "{wire}");
            assert_eq!(
                st.device.firmware.observed.as_deref(),
                Some("ro.build.display.id=\"x\""),
                "{wire}"
            );
        }
    }

    #[test]
    fn missing_firmware_field_is_unknown_never_a_match() {
        // An older toolya does not send the verdict at all; that is "unobserved", and
        // unobserved is refused, so it must never arrive as `Match`.
        let st = Status::from_value(&json!({
            "device": {"present": true, "build": "v01.00.1600", "build_incremental": "38460"}
        }));
        assert_eq!(st.device.firmware.pin, FirmwarePin::Unknown);
        assert_eq!(st.device.firmware, Firmware::default());
        assert_ne!(st.device.firmware.pin, FirmwarePin::Match);
        assert!(st.device.firmware.refusal().is_some());
    }

    #[test]
    fn a_mistyped_or_unrecognised_verdict_is_unknown() {
        // Fail-closed on the value, not just on its absence: no spelling other than the
        // wire's own may be read as a pass.
        for bad in [
            json!(null),
            json!("MATCH"),
            json!("Match"),
            json!("matched"),
            json!(1),
            json!(true),
            json!(["match"]),
            json!({"pin": "match"}),
        ] {
            let st = Status::from_value(&json!({"device": {"firmware": {"pin": bad}}}));
            assert_eq!(st.device.firmware.pin, FirmwarePin::Unknown, "{bad}");
        }
    }

    #[test]
    fn build_incremental_survives_the_boundary_and_is_not_confused_with_the_build() {
        let st = Status::from_value(&json!({
            "device": {"build": "V01.02.0300", "build_incremental": "29020"}
        }));
        assert_eq!(st.device.build.as_deref(), Some("V01.02.0300"));
        assert_eq!(st.device.build_incremental.as_deref(), Some("29020"));
        // A mistyped incremental is "not received", not the build by another name.
        let st = Status::from_value(&json!({"device": {"build_incremental": 29020}}));
        assert_eq!(st.device.build_incremental, None);
    }

    #[test]
    fn refusal_is_absent_on_a_match_and_names_the_pin_otherwise() {
        let matched = Status::from_value(&json!({
            "device": {"firmware": {"pin": "match", "expected": "1600", "observed": "x"}}
        }));
        assert_eq!(matched.device.firmware.refusal(), None);

        let mismatched = Status::from_value(&json!({
            "device": {"firmware": {"pin": "mismatch", "expected": "1600", "observed": "x"}}
        }));
        let reason = mismatched.device.firmware.refusal().expect("a refusal");
        // Verbatim the backend's `firmware_requirement` sentence, so the button, the
        // dialog and the wire refusal all read alike.
        assert_eq!(
            reason,
            "Device firmware does not match the pinned 1600 build: x"
        );

        let unread = Status::from_value(&json!({"device": {}}));
        let reason = unread.device.firmware.refusal().expect("a refusal");
        // No `expected` on the wire: the sentence must still be grammatical.
        assert_eq!(
            reason,
            "Device firmware is unknown; the pinned build must be observed before a write"
        );
    }

    #[test]
    fn text_prefers_the_observed_build_and_never_invents_one() {
        let st = Status::from_value(&json!({
            "device": {"build": "V01.02.0300", "firmware": {"pin": "mismatch", "expected": "1600"}}
        }));
        assert_eq!(st.device.firmware.text(st.device.build.as_deref()), Some("V01.02.0300"));

        // No build string: a match falls back to the pin, a mismatch says so, and an
        // unknown verdict offers nothing to show.
        let matched = Status::from_value(&json!({"device": {"firmware": {"pin": "match", "expected": "1600"}}}));
        assert_eq!(matched.device.firmware.text(None), Some("1600"));
        let mismatched = Status::from_value(&json!({"device": {"firmware": {"pin": "mismatch", "expected": "1600"}}}));
        assert_eq!(mismatched.device.firmware.text(None), Some("not the pinned build"));
        let unobserved = Status::from_value(&json!({"device": {}}));
        assert_eq!(unobserved.device.firmware.text(None), None);
        // An empty string is not a value.
        assert_eq!(unobserved.device.firmware.text(Some("")), None);
    }
}
