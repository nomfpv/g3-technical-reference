//! Rust shape of the wire contract in `CONTRACT.md`: `Request` in, `Envelope` out, with the
//! status, mod, log and observation payloads nested inside them.
//!
//! Unknown fields are rejected everywhere, so a misspelled field fails as `E_BAD_REQUEST`
//! instead of silently parsing with a default. `Request::parse` resolves the command name
//! before deserialising, which is what keeps `E_UNKNOWN_CMD` distinct from a malformed line.

use crate::error::{ErrorCode, WireError};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "cmd", deny_unknown_fields)]
pub enum Request {
    #[serde(rename = "status")]
    Status {},
    #[serde(rename = "mods.list")]
    ModsList {},
    #[serde(rename = "mods.set")]
    ModsSet { id: String, enabled: bool },
    #[serde(rename = "plugin.validate")]
    PluginValidate {
        path: String,
        sha256: Option<String>,
    },
    #[serde(rename = "plugin.install")]
    PluginInstall {
        path: String,
        #[serde(default = "yes")]
        safe_mode_first: bool,
        sha256: Option<String>,
        confirm: Option<String>,
    },
    #[serde(rename = "platform.install")]
    PlatformInstall {
        confirm: Option<String>,
        local: Option<String>,
    },
    #[serde(rename = "platform.uninstall")]
    PlatformUninstall { confirm: Option<String> },
    #[serde(rename = "platform.recover")]
    PlatformRecover { confirm: Option<String> },
    #[serde(rename = "safe.set")]
    SafeSet { on: bool, confirm: Option<String> },
    #[serde(rename = "reboot")]
    Reboot { confirm: Option<String> },
    #[serde(rename = "logs.tail")]
    LogsTail { n: u64 },
    #[serde(rename = "snapshot")]
    Snapshot { out: String },
    #[serde(rename = "adb.enable")]
    AdbEnable { confirm: Option<String> },
}
fn yes() -> bool {
    true
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().enumerate().all(|(i, b)| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || (i > 0 && b == b'-')
        })
}
pub fn valid_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
impl Request {
    pub fn parse(line: &[u8]) -> Result<Self, WireError> {
        let bad = || WireError::new(ErrorCode::BadRequest, "Invalid request", "");
        let value: serde_json::Value = serde_json::from_slice(line).map_err(|_| bad())?;
        let cmd = value
            .get("cmd")
            .and_then(|cmd| cmd.as_str())
            .ok_or_else(bad)?;
        if !matches!(
            cmd,
            "status"
                | "mods.list"
                | "mods.set"
                | "plugin.validate"
                | "plugin.install"
                | "platform.install"
                | "platform.uninstall"
                | "platform.recover"
                | "safe.set"
                | "reboot"
                | "logs.tail"
                | "snapshot"
                | "adb.enable"
        ) {
            return Err(WireError::new(ErrorCode::UnknownCmd, "Unknown command", ""));
        }
        if value
            .as_object()
            .is_some_and(|o| o.values().any(|v| v.is_null()))
        {
            return Err(bad());
        }
        let request: Self = serde_json::from_slice(line).map_err(|_| bad())?;
        match &request {
            Self::PluginValidate { path, sha256 } | Self::PluginInstall { path, sha256, .. } => {
                if path.is_empty()
                    || path.contains('\0')
                    || sha256.as_deref().is_some_and(|s| !valid_hash(s))
                {
                    return Err(bad());
                }
            }
            Self::ModsSet { id, .. } if !valid_id(id) => return Err(bad()),
            Self::LogsTail { n } if *n > 10000 => return Err(bad()),
            Self::Snapshot { out } if out.is_empty() || out.contains('\0') => return Err(bad()),
            Self::PlatformInstall {
                local: Some(path), ..
            } if path.is_empty() || path.contains('\0') => return Err(bad()),
            _ => {}
        }
        Ok(request)
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Status {} => "status",
            Self::ModsList {} => "mods.list",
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
    pub fn mutates(&self) -> bool {
        !matches!(
            self,
            Self::Status {}
                | Self::ModsList {}
                | Self::PluginValidate { .. }
                | Self::LogsTail { .. }
                | Self::Snapshot { .. }
        )
    }
    pub fn is_transaction(&self) -> bool {
        matches!(
            self,
            Self::PluginInstall { .. } | Self::PlatformInstall { .. }
        )
    }
}

#[derive(Debug, Serialize)]
pub struct Envelope<T: Serialize> {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<WireError>,
}
impl<T: Serialize> Envelope<T> {
    pub fn success(data: T) -> Self {
        Self {
            ok: true,
            data: Some(data),
            error: None,
        }
    }
    pub fn failure(error: WireError) -> Self {
        Self {
            ok: false,
            data: None,
            error: Some(error),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    pub device: Device,
    pub session: Session,
    pub platform: Platform,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Device {
    pub present: Option<bool>,
    pub serial: Option<String>,
    /// `ro.build.display.id`: the property this product has always read and shown as "Firmware".
    pub build: Option<String>,
    /// `ro.build.version.incremental`: the property the vendor's own bootstrap tests.
    ///
    /// New in v1 (`FIRMWARE-PIN.md` §2); absent on an older toolya, so it defaults to `None`,
    /// which grades as unknown rather than as a pass.
    #[serde(default)]
    pub build_incremental: Option<String>,
    /// Verdict for the two properties above. Absent means unobserved, never a pass.
    #[serde(default)]
    pub firmware: Option<Firmware>,
}
/// The only stock build this product is tested against.
///
/// Source: `docs/source/g3-announcements.txt:22` ("please make sure to update your goggles to
/// 1600 ahead of the installation"), `:29` ("Please ensure your goggles 3 are on firmware
/// v01.00.1600") and `:73` ("Currently: DJI Goggles 3 .1600 firmware only"). The announcements
/// name no property, so [`firmware_pin`] reads both candidate properties and refuses only when
/// neither carries this build.
pub const PINNED_FIRMWARE_BUILD: &str = "1600";

/// Other spellings of the same pinned build on `ro.build.version.incremental`.
///
/// Source: `notes/transport/04-vendor-behaviour/on-device-checklist.md:124` quotes
/// the vendor bundle's allowlist as `{38460, v01.00.1600, 01.00.1600}`. The bundle itself
/// (`vs/app.js`) is not in this tree, so this alias is INFERRED where [`PINNED_FIRMWARE_BUILD`]
/// is PROVEN.
pub const PINNED_FIRMWARE_ALIASES: &[&str] = &["38460"];

/// Does an observed stock build string carry [`PINNED_FIRMWARE_BUILD`]?
///
/// True when the value is exact as a whole (`38460`) or has any dot/dash/underscore/space
/// separated component equal to the pin, so `v01.00.1600` and `01.00.1600` match while
/// `V01.02.0300` and `1600001` do not.
pub fn build_matches_pin(observed: &str) -> bool {
    let observed = observed.trim();
    !observed.is_empty()
        && (PINNED_FIRMWARE_ALIASES
            .iter()
            .any(|alias| observed.eq_ignore_ascii_case(alias))
            || observed
                .split(['.', '-', '_', ' '])
                .any(|part| part.eq_ignore_ascii_case(PINNED_FIRMWARE_BUILD)))
}

/// Verdict for the pinned build, carried at `device.firmware.pin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirmwarePin {
    /// A readable property carries the pinned build.
    Match,
    /// A property was readable and none carries the pin. Refused by both install paths.
    Mismatch,
    /// No property could be read. Refused as `E_STATE_UNKNOWN`, never treated as a pass.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Firmware {
    pub pin: FirmwarePin,
    /// The pinned build this verdict was graded against.
    pub expected: String,
    /// Both observation sites verbatim, so a refusal can name what it saw.
    pub observed: String,
}

/// Grade both candidate properties; `None` means that property could not be read.
///
/// Either property matching is a pass, because which one carries the pin is unresolved
/// (`FIRMWARE-PIN.md` §7 item 1). Refusal needs at least one readable property, so an unreadable
/// device is [`FirmwarePin::Unknown`] and every caller treats that as fail-closed.
pub fn firmware_pin(display: Option<&str>, incremental: Option<&str>) -> Firmware {
    let value = |candidate: Option<&str>| {
        candidate
            .map(str::trim)
            .filter(|candidate| !candidate.is_empty())
            .map(str::to_owned)
    };
    let observed = |candidate: &Option<String>| match candidate {
        Some(found) => format!("{found:?}"),
        None => "unreadable".to_owned(),
    };
    let (display, incremental) = (value(display), value(incremental));
    let pin = match (display.as_deref(), incremental.as_deref()) {
        (None, None) => FirmwarePin::Unknown,
        (display, incremental)
            if display.is_some_and(build_matches_pin)
                || incremental.is_some_and(build_matches_pin) =>
        {
            FirmwarePin::Match
        }
        _ => FirmwarePin::Mismatch,
    };
    Firmware {
        pin,
        expected: PINNED_FIRMWARE_BUILD.into(),
        observed: format!(
            "ro.build.display.id={}, ro.build.version.incremental={}",
            observed(&display),
            observed(&incremental)
        ),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub adb: Option<bool>,
    pub uid: Option<u32>,
    pub selinux: String,
    pub exec_probe: Option<bool>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Platform {
    pub installed: Option<bool>,
    pub version: Option<String>,
    pub bootcount_pending: Option<bool>,
    pub safe_mode: Option<bool>,
}
impl Status {
    pub fn unknown() -> Self {
        Self {
            device: Device::default(),
            session: Session {
                adb: None,
                uid: None,
                selinux: "unknown".into(),
                exec_probe: None,
            },
            platform: Platform::default(),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mod {
    pub id: String,
    pub name: String,
    pub enabled: Option<bool>,
    pub path: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Log {
    pub t: Option<String>,
    pub level: String,
    pub msg: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub status: Status,
    pub generation: Option<String>,
    pub loaded: Vec<String>,
}

pub fn structured<T: serde::de::DeserializeOwned>(bytes: &str) -> Option<T> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Surface<T> {
        schema: u32,
        data: T,
    }
    let surface: Surface<T> = serde_json::from_str(bytes).ok()?;
    (surface.schema == 1).then_some(surface.data)
}

/// Native natartos stores a little-endian u32 and resets its value, not its existence.
pub fn bootcount_pending(bytes: &[u8]) -> Option<bool> {
    let value: [u8; 4] = bytes.try_into().ok()?;
    Some(u32::from_le_bytes(value) != 0)
}
pub fn loader_state(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        b"safe" => Some("safe"),
        b"active" => Some("active"),
        b"healthy" => Some("healthy"),
        b"healthy-alive" => Some("healthy-alive"),
        b"error" => Some("failed"),
        _ => None,
    }
}

#[cfg(test)]
mod pin_tests {
    use super::*;

    #[test]
    fn either_property_may_carry_the_pin() {
        for (display, incremental) in [
            (Some("V01.00.1600"), None),
            (Some("v01.00.1600"), Some("01.00.1600")),
            (None, Some("v01.00.1600")),
            (None, Some("38460")),
            (Some(" 01.00.1600 "), None),
        ] {
            let verdict = firmware_pin(display, incremental);
            assert_eq!(verdict.pin, FirmwarePin::Match, "{display:?}/{incremental:?}");
            assert_eq!(verdict.expected, PINNED_FIRMWARE_BUILD);
        }
    }

    #[test]
    fn a_readable_wrong_build_is_a_mismatch_naming_both_values() {
        let verdict = firmware_pin(Some("V01.02.0300"), Some("99999"));
        assert_eq!(verdict.pin, FirmwarePin::Mismatch);
        assert!(verdict.observed.contains("V01.02.0300"), "{}", verdict.observed);
        assert!(verdict.observed.contains("99999"), "{}", verdict.observed);
        assert!(verdict.observed.contains("ro.build.display.id"));
        assert!(verdict.observed.contains("ro.build.version.incremental"));
    }

    #[test]
    fn an_unreadable_property_is_unknown_never_a_pass() {
        for (display, incremental) in [
            (None, None),
            (Some(""), Some("   ")),
            (Some(""), None),
        ] {
            let verdict = firmware_pin(display, incremental);
            assert_eq!(verdict.pin, FirmwarePin::Unknown, "{display:?}/{incremental:?}");
            assert!(verdict.observed.contains("unreadable"), "{}", verdict.observed);
        }
    }

    #[test]
    fn the_pin_is_a_component_not_a_substring() {
        assert!(build_matches_pin("V01.00.1600"));
        assert!(build_matches_pin("01.00.1600"));
        assert!(build_matches_pin("38460"));
        assert!(!build_matches_pin("V01.02.0300"));
        assert!(!build_matches_pin("1600001"));
        assert!(!build_matches_pin(""));
    }
}
