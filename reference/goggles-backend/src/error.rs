//! Wire-facing error shapes: `ErrorCode` (stable BRIEF §3 spellings pinned by
//! `#[serde(rename)]`, so a Rust rename cannot change the wire), the `WireError` body
//! and `Rollback`. Construction only — no logging, no exit codes.
//! `transaction` stores `Some(None)` when there was nothing to undo, distinct from
//! `None` meaning "not a transaction"; absent `steps`/`rollback` are omitted entirely.
use serde::Serialize;

/// Stable codes from BRIEF.md §3; wire spelling is explicit and independent of Rust names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ErrorCode {
    #[serde(rename = "E_UNKNOWN_CMD")]
    UnknownCmd,
    #[serde(rename = "E_BAD_REQUEST")]
    BadRequest,
    #[serde(rename = "E_BAD_ENVELOPE")]
    BadEnvelope,
    #[serde(rename = "E_TOOLYA_MISSING")]
    ToolyaMissing,
    #[serde(rename = "E_TOOLYA_FAILED")]
    ToolyaFailed,
    #[serde(rename = "E_TOOLYA_TIMEOUT")]
    ToolyaTimeout,
    #[serde(rename = "E_DEVICE_ABSENT")]
    DeviceAbsent,
    #[serde(rename = "E_ADB_DISABLED")]
    AdbDisabled,
    #[serde(rename = "E_NO_PRIVILEGE")]
    NoPrivilege,
    #[serde(rename = "E_EXEC_PROBE_FAILED")]
    ExecProbeFailed,
    #[serde(rename = "E_PLATFORM_MISSING")]
    PlatformMissing,
    #[serde(rename = "E_BOOTCOUNT_PENDING")]
    BootcountPending,
    #[serde(rename = "E_FIRMWARE_MISMATCH")]
    FirmwareMismatch,
    #[serde(rename = "E_CONFIRM_REQUIRED")]
    ConfirmRequired,
    #[serde(rename = "E_CONFIRM_MISMATCH")]
    ConfirmMismatch,
    #[serde(rename = "E_SAFE_MODE_FAILED")]
    SafeModeFailed,
    #[serde(rename = "E_PLUGIN_NOT_FOUND")]
    PluginNotFound,
    #[serde(rename = "E_PLUGIN_NOT_ELF")]
    PluginNotElf,
    #[serde(rename = "E_PLUGIN_WRONG_ARCH")]
    PluginWrongArch,
    #[serde(rename = "E_PLUGIN_NO_ENTRY")]
    PluginNoEntry,
    #[serde(rename = "E_PLUGIN_DESCRIPTOR_INVALID")]
    PluginDescriptorInvalid,
    #[serde(rename = "E_PLUGIN_HASH_MISMATCH")]
    PluginHashMismatch,
    #[serde(rename = "E_PLUGIN_INSTALL_FAILED")]
    PluginInstallFailed,
    #[serde(rename = "E_PLUGIN_NOT_LOADED")]
    PluginNotLoaded,
    #[serde(rename = "E_STATE_UNKNOWN")]
    StateUnknown,
    #[serde(rename = "E_MOD_NOT_FOUND")]
    ModNotFound,
    #[serde(rename = "E_PLATFORM_PACKAGE_INVALID")]
    PlatformPackageInvalid,
    #[serde(rename = "E_SNAPSHOT_FAILED")]
    SnapshotFailed,
    #[serde(rename = "E_BACKUP_FAILED")]
    BackupFailed,
    /// `scripts/preflight.ps1 -Json` reported a row other than PASS, or its contract could not
    /// be read at all. Raised before the backup, so nothing on the device was written.
    #[serde(rename = "E_PREFLIGHT_REFUSED")]
    PreflightRefused,
    #[serde(rename = "E_INTERNAL")]
    Internal,
}

#[derive(Debug, Clone, Serialize)]
pub struct WireError {
    pub code: ErrorCode,
    /// Carries both observed values on `E_FIRMWARE_MISMATCH`, so it is owned rather than
    /// `&'static str`; construction still accepts a literal unchanged.
    pub msg: String,
    pub raw: String,
    pub output: Vec<crate::tool::Output>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rollback: Option<Option<Rollback>>,
    /// Present only on `E_PREFLIGHT_REFUSED`: which preflight rows refused. A new field, so the
    /// v1 envelope is unchanged for every other code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preflight: Option<Preflight>,
}

/// The rows that closed the preflight gate, in script row order.
#[derive(Debug, Clone, Serialize)]
pub struct Preflight {
    pub refused: Vec<PreflightRow>,
}

/// One refusing row. `row` is the script's own row id (1..=9); it is `null` when the refusal is
/// about the contract itself — script or PowerShell missing, a timeout, unreadable JSON, a
/// renamed or missing row, or a summary that disagrees with its rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreflightRow {
    pub row: Option<u8>,
    pub check: String,
    pub result: PreflightResult,
    pub observed: String,
}

/// Only the two refusing results exist here: a PASS row is never reported, and anything that is
/// neither PASS nor FAIL (`UNKNOWN`, a waived `SKIP`, an unrecognised word) is `UNKNOWN`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PreflightResult {
    #[serde(rename = "FAIL")]
    Fail,
    #[serde(rename = "UNKNOWN")]
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
pub struct Rollback {
    pub attempted: bool,
    pub safe_mode: Option<bool>,
    pub code: Option<ErrorCode>,
}

impl WireError {
    pub fn new(code: ErrorCode, msg: impl Into<String>, raw: impl Into<String>) -> Self {
        Self {
            code,
            msg: msg.into(),
            raw: raw.into(),
            output: Vec::new(),
            steps: None,
            rollback: None,
            preflight: None,
        }
    }

    pub fn from_output(
        code: ErrorCode,
        msg: impl Into<String>,
        output: Vec<crate::tool::Output>,
    ) -> Self {
        let raw = output.iter().map(|item| item.raw()).collect::<String>();
        Self {
            code,
            msg: msg.into(),
            raw,
            output,
            steps: None,
            rollback: None,
            preflight: None,
        }
    }

    pub fn transaction(mut self, steps: Vec<String>, rollback: Option<Rollback>) -> Self {
        self.steps = Some(steps);
        self.rollback = Some(rollback);
        self
    }

    #[track_caller]
    pub fn internal(detail: impl std::fmt::Display) -> Self {
        Self::new(
            ErrorCode::Internal,
            "Backend operation failed",
            format!("{}: {detail}", std::panic::Location::caller()),
        )
    }
}
