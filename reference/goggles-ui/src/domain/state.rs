//! BRIEF §6. One state, derived from `status` alone. Pure functions only.
use super::status::{Firmware, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppState {
    BackendMissing,
    NoDevice,
    NoAdb,
    NoPrivilege,
    NoPlatform,
    BootcountPending,
    Ready,
}

pub const ALL_STATES: [AppState; 7] = [
    AppState::BackendMissing,
    AppState::NoDevice,
    AppState::NoAdb,
    AppState::NoPrivilege,
    AppState::NoPlatform,
    AppState::BootcountPending,
    AppState::Ready,
];

/// What the single primary action does. Labels are literal (BRIEF §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryAction {
    Reconnect,
    Rescan,
    ReVerify,
    InstallPlatform,
    Acknowledge,
    AddPlugins,
}

impl PrimaryAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Reconnect => "Reconnect",
            Self::Rescan => "Rescan",
            Self::ReVerify => "Re-verify",
            Self::InstallPlatform => "Install platform",
            Self::Acknowledge => "Acknowledge",
            Self::AddPlugins => "Add plugins",
        }
    }
}

impl AppState {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::BackendMissing => "backend-missing",
            Self::NoDevice => "no-device",
            Self::NoAdb => "no-adb",
            Self::NoPrivilege => "no-privilege",
            Self::NoPlatform => "no-platform",
            Self::BootcountPending => "bootcount-pending",
            Self::Ready => "ready",
        }
    }

    pub fn primary(self) -> PrimaryAction {
        match self {
            Self::BackendMissing => PrimaryAction::Reconnect,
            Self::NoDevice => PrimaryAction::Rescan,
            Self::NoAdb => PrimaryAction::ReVerify,
            Self::NoPrivilege => PrimaryAction::ReVerify,
            Self::NoPlatform => PrimaryAction::InstallPlatform,
            Self::BootcountPending => PrimaryAction::Acknowledge,
            Self::Ready => PrimaryAction::AddPlugins,
        }
    }

    /// Human label for headers. `name()` stays the §6 identifier.
    pub fn title(self) -> &'static str {
        match self {
            Self::BackendMissing => "Backend not running",
            Self::NoDevice => "No device",
            Self::NoAdb => "ADB off",
            Self::NoPrivilege => "Not rooted",
            Self::NoPlatform => "Platform not installed",
            Self::BootcountPending => "Last boot failed",
            Self::Ready => "Ready",
        }
    }

    /// The one sentence for the Overview "Next step" card.
    pub fn next_step(self) -> &'static str {
        match self {
            Self::BackendMissing => "The backend is not running. Reconnect to start it again.",
            Self::NoDevice => "No goggles detected. Connect them over USB, then rescan.",
            Self::NoAdb => {
                "Connect your ADB-configured goggles over USB, then select Re-verify."
            }
            Self::NoPrivilege => {
                "The session does not have root and a working exec probe. Re-verify after rooting."
            }
            Self::NoPlatform => "Root is confirmed. Install the mod platform next.",
            Self::BootcountPending => {
                "The last boot did not complete. Review the logs, then acknowledge."
            }
            Self::Ready => "The platform is running. Add plugins to install them.",
        }
    }

    /// Reason shown on disabled mutating controls in this state.
    pub fn block_reason(self) -> &'static str {
        match self {
            Self::BackendMissing => "Backend is not running",
            Self::NoDevice => "No device connected",
            Self::NoAdb => "ADB is off on the device",
            Self::NoPrivilege => "Root is not verified",
            Self::NoPlatform => "Platform is not installed",
            Self::BootcountPending => {
                "Bootcount is pending; use recovery controls and review the logs"
            }
            Self::Ready => "Not available in the current state",
        }
    }
}

/// Device states 1-6 from `status` alone. `None` when a field the decision
/// needs was not received: the app then claims nothing.
#[cfg_attr(not(test), allow(dead_code))] // the app uses derive_session
pub fn derive(status: &Status) -> Option<AppState> {
    derive_inner(status, false)
}

fn derive_inner(st: &Status, ignore_bootcount: bool) -> Option<AppState> {
    let _ = ignore_bootcount; // Acknowledgement hides a banner; it never lifts the device gate.
    if st.platform.bootcount_pending == Some(true) {
        return Some(AppState::BootcountPending);
    }
    if !st.device.present? {
        return Some(AppState::NoDevice);
    }
    if !st.session.adb? {
        return Some(AppState::NoAdb);
    }
    if !st.privileged()? {
        return Some(AppState::NoPrivilege);
    }
    st.platform.bootcount_pending?;
    if !st.platform.installed? {
        return Some(AppState::NoPlatform);
    }
    Some(AppState::Ready)
}

/// Full derivation including backend liveness (state 0) and the per-session
/// bootcount acknowledgement. `None` = alive but nothing decisive received yet.
pub fn derive_session(
    backend_alive: bool,
    status: Option<&Status>,
    boot_acked: bool,
) -> Option<AppState> {
    if !backend_alive {
        return Some(AppState::BackendMissing);
    }
    derive_inner(status?, boot_acked)
}

/// Mutating commands, BRIEF §2. Defined here so the gate stays pure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mutation {
    ModsSet,
    PluginInstall,
    PlatformInstall,
    PlatformUninstall,
    SafeSet,
    Reboot,
    SafeOn,
    ModsDisable,
    EnableAdb,
    Recover,
}

/// The single dispatch gate. `Err(reason)` when the command must not be sent.
/// Used for the hover reason on disabled controls *and* at dispatch, so a
/// keyboard path cannot get around it (BRIEF §11.10).
pub fn gate(m: Mutation, state: Option<AppState>) -> Result<(), &'static str> {
    let Some(state) = state else {
        return Err("No status received yet");
    };
    let allowed: &[AppState] = match m {
        Mutation::PlatformInstall => &[AppState::NoPlatform, AppState::Ready],
        Mutation::Reboot => &[AppState::NoPrivilege, AppState::NoPlatform, AppState::Ready],
        Mutation::ModsSet
        | Mutation::PluginInstall
        | Mutation::PlatformUninstall
        | Mutation::SafeSet => &[AppState::Ready],
        Mutation::SafeOn => &[
            AppState::BootcountPending,
            AppState::Ready,
            AppState::NoPlatform,
            AppState::NoPrivilege,
        ],
        Mutation::ModsDisable => &[AppState::Ready, AppState::NoPrivilege],
        Mutation::Recover => &[
            AppState::BootcountPending,
            AppState::Ready,
            AppState::NoPlatform,
        ],
        Mutation::EnableAdb => &[
            AppState::NoAdb,
            AppState::NoPrivilege,
            AppState::NoPlatform,
            AppState::BootcountPending,
            AppState::Ready,
        ],
    };
    if allowed.contains(&state) {
        Ok(())
    } else {
        Err(state.block_reason())
    }
}

/// The writes the backend refuses unless the pin is `Match`
/// (`goggles-backend/src/dispatch.rs::firmware_requirement`, called at the head of both
/// install transactions). ADB enable, mod toggles and recovery stay open on purpose: a
/// wrong-build headset must still be reachable, or it can never be brought back to the pin.
pub fn firmware_gated(m: Mutation) -> bool {
    matches!(
        m,
        Mutation::PluginInstall | Mutation::PlatformInstall | Mutation::ModsSet | Mutation::SafeSet
    )
}

/// The verdict gate for one write: `Some(sentence)` when the pin blocks it.
///
/// Fail-closed like the backend: no firmware reading at all grades as `Unknown`, never as
/// a pass. The sentence is [`Firmware::refusal`], the mirror of the backend's own reply,
/// so the disabled button, the confirm dialog and the wire error all say the same thing.
pub fn pin_refusal(firmware: Option<&Firmware>, m: Mutation) -> Option<String> {
    if !firmware_gated(m) {
        return None;
    }
    match firmware {
        Some(firmware) => firmware.refusal(),
        None => Firmware::default().refusal(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::status::{Device, Firmware, Platform, Session};

    fn ready() -> Status {
        Status {
            device: Device {
                present: Some(true),
                serial: Some("29020".into()),
                build: Some("V01".into()),
                build_incremental: None,
                // No verdict: the pin is not what these state fixtures test, and an
                // unobserved verdict must stay `Unknown` rather than be faked as a match.
                firmware: Firmware::default(),
            },
            session: Session {
                adb: Some(true),
                uid: Some(0),
                selinux: Some("permissive".into()),
                exec_probe: Some(true),
            },
            platform: Platform {
                installed: Some(true),
                version: Some("v0.1.0".into()),
                bootcount_pending: Some(false),
                safe_mode: Some(false),
            },
        }
    }

    #[test]
    fn row_0_backend_missing() {
        assert_eq!(
            derive_session(false, Some(&ready()), false),
            Some(AppState::BackendMissing)
        );
        assert_eq!(
            derive_session(false, None, false),
            Some(AppState::BackendMissing)
        );
    }

    #[test]
    fn row_1_no_device() {
        let mut s = ready();
        s.device.present = Some(false);
        assert_eq!(derive(&s), Some(AppState::NoDevice));
    }

    #[test]
    fn row_2_no_adb() {
        let mut s = ready();
        s.session.adb = Some(false);
        assert_eq!(derive(&s), Some(AppState::NoAdb));
    }

    #[test]
    fn row_3_no_privilege_uid_or_exec_probe() {
        let mut s = ready();
        s.session.uid = Some(2000);
        assert_eq!(derive(&s), Some(AppState::NoPrivilege));
        let mut s = ready();
        s.session.exec_probe = Some(false);
        assert_eq!(derive(&s), Some(AppState::NoPrivilege));
    }

    #[test]
    fn row_4_no_platform() {
        let mut s = ready();
        s.platform.installed = Some(false);
        assert_eq!(derive(&s), Some(AppState::NoPlatform));
    }

    #[test]
    fn row_5_bootcount_outranks_no_platform_and_no_device() {
        let mut s = ready();
        s.platform.installed = Some(false);
        s.platform.bootcount_pending = Some(true);
        assert_eq!(derive(&s), Some(AppState::BootcountPending));
        s.device.present = Some(false);
        assert_eq!(derive(&s), Some(AppState::BootcountPending));
        // ...but not backend-missing.
        assert_eq!(
            derive_session(false, Some(&s), false),
            Some(AppState::BackendMissing)
        );
        // Acknowledgement never bypasses the device boot gate.
        assert_eq!(
            derive_session(true, Some(&s), true),
            Some(AppState::BootcountPending)
        );
    }

    #[test]
    fn row_6_ready() {
        assert_eq!(derive(&ready()), Some(AppState::Ready));
    }

    #[test]
    fn missing_field_claims_nothing() {
        let mut s = ready();
        s.session.adb = None;
        assert_eq!(derive(&s), None);
        assert_eq!(derive_session(true, None, false), None);
    }

    #[test]
    fn primary_actions_match_table() {
        let labels = [
            "Reconnect",
            "Rescan",
            "Re-verify",
            "Re-verify",
            "Install platform",
            "Acknowledge",
            "Add plugins",
        ];
        for (st, l) in ALL_STATES.iter().zip(labels) {
            assert_eq!(st.primary().label(), l);
        }
    }

    #[test]
    fn gate_blocks_every_mutation_while_bootcount_pending() {
        use Mutation::*;
        for m in [
            ModsSet,
            ModsDisable,
            PluginInstall,
            PlatformInstall,
            PlatformUninstall,
            SafeSet,
            Reboot,
        ] {
            assert!(gate(m, Some(AppState::BootcountPending)).is_err());
            assert!(gate(m, Some(AppState::BackendMissing)).is_err());
            assert!(gate(m, None).is_err());
            assert!(gate(m, Some(AppState::Ready)).is_ok());
        }
        assert!(gate(PlatformInstall, Some(AppState::NoPlatform)).is_ok());
    }

    fn pinned(pin: crate::domain::status::FirmwarePin, observed: &str) -> Firmware {
        Firmware {
            pin,
            expected: Some("1600".into()),
            observed: Some(observed.into()),
        }
    }

    #[test]
    fn pin_refusal_blocks_operations_that_arm_or_activate_plugins() {
        use Mutation::*;
        let mismatched = pinned(crate::domain::status::FirmwarePin::Mismatch, "V01.02.0300");
        for m in [PluginInstall, PlatformInstall, ModsSet, SafeSet] {
            assert!(pin_refusal(Some(&mismatched), m).is_some(), "{m:?}");
        }
        // A wrong-build headset must stay reachable: recovery writes are not pin-gated.
        for m in [EnableAdb, Recover, ModsDisable, SafeOn, Reboot] {
            assert_eq!(pin_refusal(Some(&mismatched), m), None, "{m:?}");
        }
        // Uninstalling is how you leave a wrong build, so it is not gated either.
        assert_eq!(pin_refusal(Some(&mismatched), PlatformUninstall), None);
    }

    #[test]
    fn pin_refusal_is_absent_on_a_match_and_fails_closed_without_a_reading() {
        use Mutation::PlatformInstall;
        let matched = pinned(crate::domain::status::FirmwarePin::Match, "1600");
        assert_eq!(pin_refusal(Some(&matched), PlatformInstall), None);
        // No firmware object on the wire at all: unknown, never a pass.
        let sentence = pin_refusal(None, PlatformInstall).expect("a refusal");
        assert_eq!(
            sentence,
            "Device firmware is unknown; the pinned build must be observed before a write"
        );
    }
}
