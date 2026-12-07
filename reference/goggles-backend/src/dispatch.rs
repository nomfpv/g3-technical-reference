//! Command router: `handle` accepts a request, takes the operation slot when it mutates, then
//! runs it under `protect` so a panic becomes an envelope instead of a dead process.
//!
//! Both gates live here: `confirmation` matches the typed word before any mutable step, `gate`
//! re-observes and refuses on absent, ADB-unreachable or bootcount-pending state rather than
//! trust the cache, and `health` waits for the loader generation to come back confirmed. Every
//! path out returns an `Envelope`, success or failure.

use crate::{
    backup,
    error::{ErrorCode, Preflight, PreflightResult, Rollback, WireError},
    package::{self, Stage},
    probe::{self, FsReader},
    protocol::{
        self, Envelope, FirmwarePin, Log, Mod, Observation, Request, Status,
        PINNED_FIRMWARE_BUILD,
    },
    state::{Operation, State},
    tool::{MUTATE_DEADLINE, Output, READ_DEADLINE, Tool, argv},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{
    future::{Future, poll_fn},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{Arc, Once},
    task::Poll,
    time::Duration,
};

thread_local! {static PANIC_SITE:std::cell::RefCell<Option<String>>=const{std::cell::RefCell::new(None)};}
pub fn install_panic_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            PANIC_SITE.with(|site| *site.borrow_mut() = Some(info.to_string()));
            previous(info);
        }));
    });
}
async fn protect<F: Future>(future: F) -> Result<F::Output, WireError> {
    tokio::pin!(future);
    poll_fn(
        |cx| match catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(cx))) {
            Ok(Poll::Ready(value)) => Poll::Ready(Ok(value)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(payload) => {
                let detail = PANIC_SITE
                    .with(|site| site.borrow_mut().take())
                    .unwrap_or_else(|| {
                        let message = payload
                            .downcast_ref::<String>()
                            .map(String::as_str)
                            .or_else(|| payload.downcast_ref::<&str>().copied())
                            .unwrap_or("unclassified panic");
                        format!("{}:{}: {message}", file!(), line!())
                    });
                Poll::Ready(Err(WireError::internal(detail)))
            }
        },
    )
    .await
}

#[derive(Clone)]
pub struct Config {
    pub plan: bool,
    pub platform_dir: PathBuf,
    pub health_deadline: Duration,
    pub poll_interval: Duration,
    /// Runs `scripts/preflight.ps1 -Json` for both install transactions (see [`preflight`]).
    pub preflight: Arc<dyn preflight::Runner>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            plan: false,
            platform_dir: std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.join("natartos-dist")))
                .unwrap_or_else(|| PathBuf::from("natartos-dist")),
            health_deadline: Duration::from_secs(60),
            poll_interval: Duration::from_secs(1),
            preflight: Arc::new(preflight::Script::locate()),
        }
    }
}
pub struct Backend<T: Tool> {
    pub tool: T,
    pub state: State,
    pub config: Config,
    /// Toolya claims the USB interface exclusively, so invocations never overlap.
    tool_lock: tokio::sync::Mutex<()>,
    /// Serializes observations through publication and remembers the preceding pending sample.
    pending_boot: tokio::sync::Mutex<Option<PendingBoot>>,
}
struct PendingBoot {
    serial: Option<String>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum WatchdogState {
    Pending,
    Escalated,
}

const RECOVERY_UNVERIFIED: &str =
    "Recovery requires live tree verification, which this Toolya interface does not provide";

pub struct Accepted {
    request: Request,
    _operation: Option<Operation>,
}
#[derive(Default)]
struct Transaction {
    steps: Vec<String>,
    output: Vec<Output>,
    mutated: bool,
    failed_initial_safe: bool,
}
impl Transaction {
    fn step(&mut self, step: &str) {
        self.steps.push(step.into());
    }
}
/// Refuse a device write unless the observed build carries [`PINNED_FIRMWARE_BUILD`].
///
/// Fail-closed on purpose: an unreadable property is `E_STATE_UNKNOWN` (`FIRMWARE-PIN.md` §5,
/// last row), never a pass. Called after `gate` has re-observed and before the first write of
/// each install transaction, so a wrong build costs one `status` call and no device mutation.
fn firmware_requirement(s: &Status, output: &[Output]) -> Result<(), WireError> {
    let firmware = match s.device.firmware.as_ref() {
        Some(firmware) if firmware.pin == FirmwarePin::Match => return Ok(()),
        Some(firmware) if firmware.pin == FirmwarePin::Mismatch => firmware,
        _ => {
            return Err(WireError::from_output(
                ErrorCode::StateUnknown,
                format!("Device firmware is unknown; the pinned {PINNED_FIRMWARE_BUILD} build must be observed before a write"),
                output.to_vec(),
            ));
        }
    };
    Err(WireError::from_output(
        ErrorCode::FirmwareMismatch,
        format!(
            "Device firmware does not match the pinned {} build: {}",
            firmware.expected, firmware.observed
        ),
        output.to_vec(),
    ))
}
impl<T: Tool> Backend<T> {
    pub fn new(tool: T, config: Config) -> Self {
        Self {
            tool,
            state: State::default(),
            config,
            tool_lock: tokio::sync::Mutex::new(()),
            pending_boot: tokio::sync::Mutex::new(None),
        }
    }
    pub fn accept(&self, request: Request) -> Result<Accepted, WireError> {
        let operation = if request.mutates() {
            match self.state.reserve(request.name()) {
                Ok(op) => Some(op),
                Err(cause) => {
                    return Err(if request.is_transaction() {
                        cause.transaction(Vec::new(), None)
                    } else {
                        cause
                    });
                }
            }
        } else {
            None
        };
        Ok(Accepted {
            request,
            _operation: operation,
        })
    }
    pub async fn handle(&self, request: Request) -> Envelope<Value> {
        match self.accept(request) {
            Ok(accepted) => self.execute(accepted).await,
            Err(cause) => Envelope::failure(cause),
        }
    }
    pub async fn execute(&self, accepted: Accepted) -> Envelope<Value> {
        let request = accepted.request;
        let transaction = request.is_transaction();
        let outcome = if self.config.plan {
            protect(self.plan(request)).await
        } else {
            protect(self.inner(request)).await
        };
        match outcome.and_then(|outcome| outcome) {
            Ok(data) => Envelope::success(data),
            Err(mut cause) => {
                if transaction && cause.steps.is_none() {
                    cause = cause.transaction(Vec::new(), None);
                }
                Envelope::failure(cause)
            }
        }
        // accepted._operation stays alive across the entire async handler and compensation.
    }
    async fn call(
        &self,
        args: Vec<String>,
        deadline: Duration,
        output: &mut Vec<Output>,
    ) -> Result<Output, WireError> {
        let result = {
            let _exclusive = self.tool_lock.lock().await;
            self.tool.run(&args, deadline).await
        };
        match result {
            Ok(value) => {
                output.push(value.clone());
                Ok(value)
            }
            Err(cause) => {
                let mut wire = cause.wire();
                output.extend(wire.output.clone());
                wire.output = output.clone();
                let site = if wire.code == ErrorCode::Internal {
                    format!("\n{}:{}: process invocation", file!(), line!())
                } else {
                    String::new()
                };
                wire.raw = format!(
                    "{}{site}",
                    output.iter().map(Output::raw).collect::<String>()
                );
                Err(wire)
            }
        }
    }
    async fn data<D: DeserializeOwned>(
        &self,
        args: Vec<String>,
        deadline: Duration,
        output: &mut Vec<Output>,
    ) -> Result<D, WireError> {
        let result = self.call(args, deadline, output).await?;
        protocol::structured(&result.stdout).ok_or_else(|| {
            WireError::from_output(
                ErrorCode::ToolyaFailed,
                "Toolya returned an unrecognised structured response",
                output.clone(),
            )
        })
    }
    async fn ack(&self, args: Vec<String>, output: &mut Vec<Output>) -> Result<(), WireError> {
        self.ack_with(args, MUTATE_DEADLINE, output).await
    }
    async fn ack_with(
        &self,
        args: Vec<String>,
        deadline: Duration,
        output: &mut Vec<Output>,
    ) -> Result<(), WireError> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Ack {}
        let _: Ack = self.data(args, deadline, output).await?;
        Ok(())
    }
    /// Run the nine-row preflight gate and refuse with `E_PREFLIGHT_REFUSED` unless every row is
    /// PASS. Holds `tool_lock`: the script talks to the same headset over ADB, and an overlapping
    /// toolya call would make both observations unreliable. The script's own stdout and stderr go
    /// into `output`, so `raw` on a refusal is the evidence the row was graded from.
    async fn preflight(&self, output: &mut Vec<Output>) -> Result<(), WireError> {
        let ran = {
            let _exclusive = self.tool_lock.lock().await;
            self.config.preflight.run(preflight::DEADLINE).await
        };
        let (process, failure) = match ran {
            Ok(process) => (process, None),
            Err(cause) => (cause.output, Some(cause.code)),
        };
        output.push(process.clone());
        match preflight::verdict(&process, failure) {
            Ok(()) => Ok(()),
            Err(refused) => {
                let first = refused
                    .iter()
                    .find(|row| row.result == PreflightResult::Fail)
                    .or_else(|| refused.first())
                    .expect("verdict never refuses with an empty list");
                let named = match first.row {
                    Some(id) => format!("row {id} '{}'", first.check),
                    None => format!("'{}'", first.check),
                };
                let result = match first.result {
                    PreflightResult::Fail => "FAIL",
                    PreflightResult::Unknown => "UNKNOWN",
                };
                let more = match refused.len() {
                    1 => String::new(),
                    n => format!(" ({} more refusing rows in error.preflight)", n - 1),
                };
                let mut cause = WireError::from_output(
                    ErrorCode::PreflightRefused,
                    format!("Preflight refused the install: {named} is {result}{more}"),
                    output.clone(),
                );
                cause.preflight = Some(Preflight { refused });
                Err(cause)
            }
        }
    }
    /// Take the on-device backup that a failed install restores from (`backup::run_backup`, run
    /// by the toolya `backup` verb). It sits after every free refusal and before the first write:
    /// an install with no verified copy of what it replaces must never start, so any refusal,
    /// timeout or reply that does not describe a verified transaction is `E_BACKUP_FAILED`.
    async fn backup(
        &self,
        kind: &str,
        version: &str,
        manifest: Option<&Path>,
        output: &mut Vec<Output>,
    ) -> Result<String, WireError> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Taken {
            txid: String,
            verified: bool,
            items: usize,
            restore: String,
        }
        let manifest = manifest.map(|path| path.to_string_lossy().into_owned());
        let mut rest = vec!["--kind", kind, "--version", version];
        if let Some(path) = manifest.as_deref() {
            rest.extend(["--manifest", path]);
        }
        let taken: Taken = match self.data(argv("backup", &rest), MUTATE_DEADLINE, output).await {
            Ok(taken) => taken,
            Err(mut cause) => {
                cause.code = ErrorCode::BackupFailed;
                cause.msg = "Could not take a verified backup before the install".into();
                return Err(cause);
            }
        };
        // The reply is re-checked rather than trusted: a txid the restore script would refuse,
        // or a record missing an item, is a backup that cannot be restored from.
        if !taken.verified
            || !backup::valid_txid(&taken.txid)
            || taken.items != backup::ITEMS.len()
            || taken.restore != backup::RESTORE_SCRIPT
        {
            return Err(WireError::from_output(
                ErrorCode::BackupFailed,
                "Backup reply does not describe a verified transaction",
                output.clone(),
            ));
        }
        Ok(taken.txid)
    }
    async fn observe(
        &self,
        deadline: Duration,
        output: &mut Vec<Output>,
    ) -> Result<Observation, WireError> {
        self.observe_watchdog(deadline, output, false)
            .await
            .map(|(observation, _)| observation)
    }
    async fn observe_watchdog(
        &self,
        deadline: Duration,
        output: &mut Vec<Output>,
        reset_status_on_error: bool,
    ) -> Result<(Observation, Option<WatchdogState>), WireError> {
        let mut pending = self.pending_boot.lock().await;
        let observation = match self
            .data::<Observation>(argv("status", &[]), deadline, output)
            .await
        {
            Ok(observation) => observation,
            Err(cause) => {
                *pending = None;
                if reset_status_on_error {
                    self.state.update(Status::unknown());
                }
                return Err(cause);
            }
        };
        if !matches!(
            observation.status.session.selinux.as_str(),
            "unknown" | "enforcing" | "permissive"
        ) || observation.loaded.iter().any(|id| !protocol::valid_id(id))
        {
            *pending = None;
            self.state.update(Status::unknown());
            return Err(WireError::from_output(
                ErrorCode::ToolyaFailed,
                "Toolya returned invalid observation values",
                output.clone(),
            ));
        }
        let status = &observation.status;
        let watchdog = if status.platform.bootcount_pending == Some(true)
            && status.device.present == Some(true)
        {
            let serial = &status.device.serial;
            let same_device = pending
                .as_ref()
                .is_some_and(|previous| previous.serial == *serial);
            *pending = Some(PendingBoot {
                serial: serial.clone(),
            });
            Some(if same_device {
                WatchdogState::Escalated
            } else {
                WatchdogState::Pending
            })
        } else {
            *pending = None;
            None
        };
        self.state.update(observation.status.clone());
        Ok((observation, watchdog))
    }
    fn pending(&self) -> Result<(), WireError> {
        if self.state.observed().platform.bootcount_pending == Some(true) {
            Err(WireError::new(
                ErrorCode::BootcountPending,
                "Bootcount is pending",
                "",
            ))
        } else {
            Ok(())
        }
    }
    async fn gate(
        &self,
        platform: bool,
        recovery: bool,
        mutation: bool,
        output: &mut Vec<Output>,
    ) -> Result<Observation, WireError> {
        if mutation && !recovery {
            self.pending()?;
        }
        let observation = self.observe(READ_DEADLINE, output).await?;
        let s = &observation.status;
        fn require(
            value: Option<bool>,
            code: ErrorCode,
            msg: &'static str,
            output: &[Output],
        ) -> Result<(), WireError> {
            match value {
                Some(true) => Ok(()),
                Some(false) => Err(WireError::from_output(code, msg, output.to_vec())),
                None => Err(WireError::from_output(
                    ErrorCode::StateUnknown,
                    "Required device state is unknown",
                    output.to_vec(),
                )),
            }
        }
        require(
            s.device.present,
            ErrorCode::DeviceAbsent,
            "Device is absent",
            output,
        )?;
        require(
            s.session.adb,
            ErrorCode::AdbDisabled,
            "ADB is not reachable",
            output,
        )?;
        if mutation {
            if !recovery {
                bootcount_clear(s, output)?;
            }
            match s.session.uid {
                Some(0) => {}
                Some(_) => {
                    return Err(WireError::from_output(
                        ErrorCode::NoPrivilege,
                        "Device session does not have root privilege",
                        output.clone(),
                    ));
                }
                None => {
                    return Err(WireError::from_output(
                        ErrorCode::StateUnknown,
                        "Effective uid is unknown",
                        output.clone(),
                    ));
                }
            }
            // `exec_probe` is three-valued and this is the only place that reads it.
            // `Some(false)` is the device's own answer and stays `E_EXEC_PROBE_FAILED`;
            // `None` is "we could not ask" — no script created, transport gone, reply
            // unreadable — which `require` reports as `E_STATE_UNKNOWN` so a probe that
            // never ran is never blamed on the device, and never reads as a refusal.
            //
            // Recovery operations use their own preconditions. For example, entering
            // safe mode remains available even when the shell cannot write a probe script.
            if !recovery {
                require(
                    s.session.exec_probe,
                    ErrorCode::ExecProbeFailed,
                    "Device execution probe failed",
                    output,
                )?;
            }
        }
        if platform {
            require(
                s.platform.installed,
                ErrorCode::PlatformMissing,
                "Platform is not installed",
                output,
            )?;
        }
        Ok(observation)
    }
    async fn inner(&self, request: Request) -> Result<Value, WireError> {
        let mut output = Vec::new();
        match request {
            Request::Status {} => {
                let (status, watchdog) = match self
                    .observe_watchdog(READ_DEADLINE, &mut output, true)
                    .await
                {
                    Ok((observation, watchdog)) => (observation.status, watchdog),
                    Err(cause) => {
                        eprintln!("{}", cause.msg);
                        (Status::unknown(), None)
                    }
                };
                let mut data = json!(status);
                if let Some(state) = watchdog {
                    data["watchdog"] = json!({
                        "state": state,
                        "reason_code": ErrorCode::BootcountPending,
                    });
                }
                Ok(data)
            }
            Request::PluginValidate { path, sha256 } => Ok(json!(probe::report(
                Path::new(&path),
                sha256.as_deref(),
                &FsReader
            ))),
            Request::PluginInstall {
                path,
                safe_mode_first,
                sha256,
                confirm,
            } => {
                self.install_plugin(
                    &path,
                    safe_mode_first,
                    sha256.as_deref(),
                    confirm.as_deref(),
                )
                .await
            }
            Request::PlatformInstall { confirm, local } => {
                self.install_platform(confirm.as_deref(), local.as_deref())
                    .await
            }
            Request::ModsList {} => {
                self.gate(true, false, false, &mut output).await?;
                let mut mods: Vec<Mod> = self
                    .data(argv("mods", &[]), READ_DEADLINE, &mut output)
                    .await?;
                validate_mods(&mods, &output)?;
                mods.sort_by(|a, b| a.id.cmp(&b.id));
                Ok(json!(mods))
            }
            Request::ModsSet { id, enabled } => {
                let observation = self.gate(true, !enabled, true, &mut output).await?;
                // Disabling keeps its exec-probe exemption but not a bootcount one: a pending
                // counter means the last boot never finished, and changing the mod set on that
                // tree moves it away from what a restore expects. `platform.recover` is the
                // one mutation that is allowed in that state.
                bootcount_clear(&observation.status, &output)?;
                // Enabling is an activation: the loader preloads every enabled SO into
                // `dji_glasses` on the next start, so it takes the same firmware pin as the
                // installs (`docs/FIRMWARE-PIN.md` §5, `mods.set load`). Disabling stays the
                // recovery direction and is not pinned.
                if enabled {
                    firmware_requirement(&observation.status, &output)?;
                }
                let mods: Vec<Mod> = self
                    .data(argv("mods", &[]), READ_DEADLINE, &mut output)
                    .await?;
                validate_mods(&mods, &output)?;
                let item = mods.iter().find(|m| m.id == id).ok_or_else(|| {
                    WireError::from_output(
                        ErrorCode::ModNotFound,
                        "Requested mod is not installed",
                        output.clone(),
                    )
                })?;
                if item.enabled != Some(enabled) {
                    self.ack(
                        argv("mods", &[if enabled { "load" } else { "unload" }, &id]),
                        &mut output,
                    )
                    .await?;
                }
                Ok(json!({}))
            }
            Request::PlatformUninstall { confirm } => {
                confirmation(confirm.as_deref(), "uninstall")?;
                let observation = self.gate(true, false, true, &mut output).await?;
                // Same prefix, same order, same refusals as both install paths: preflight first
                // (it refuses for free, before anything is written), then a verified copy of the
                // tree this uninstall is about to delete, then the guard, then the mutation.
                // `uninstall --yes` is `rm -rf /vendor/natartos`, so without this it was the only
                // destructive path in the family with nothing to restore from.
                self.preflight(&mut output).await?;
                // `KIND_PLATFORM` is the same three files the install path backs up (loader,
                // `inject.sh`, `manifest.json`) and `Record.kind` is a label nothing branches on;
                // there is no uninstall-specific kind, and the record is what a restore
                // re-installs. No staged manifest: an uninstall intends no new reference.
                let version = observation
                    .status
                    .platform
                    .version
                    .clone()
                    .unwrap_or_else(|| "unknown".into());
                self.backup(backup::KIND_PLATFORM, &version, None, &mut output)
                    .await?;
                self.safe(true, &mut output).await?;
                self.ack(argv("uninstall", &["--yes"]), &mut output).await?;
                self.state.update(Status::unknown());
                Ok(json!({}))
            }
            Request::PlatformRecover { confirm } => {
                confirmation(confirm.as_deref(), "recover")?;
                self.gate(false, true, true, &mut output).await?;
                // Status checks presence and version, and backup checks that its copies match
                // their sources. Neither verifies the live tree before the counter write.
                Err(WireError::from_output(
                    ErrorCode::StateUnknown,
                    RECOVERY_UNVERIFIED,
                    output,
                ))
            }
            Request::SafeSet { on, confirm } => {
                if !on {
                    confirmation(confirm.as_deref(), "safe-off")?;
                }
                let observation = self.gate(!on, on, true, &mut output).await?;
                // `safe off` re-arms the launcher for the installed tree, so it is pinned like
                // `mods.set load` (`docs/FIRMWARE-PIN.md` §5). `safe on` is never pinned: it is
                // the recovery direction and must stay available on any build.
                if !on {
                    firmware_requirement(&observation.status, &output)?;
                }
                self.safe(on, &mut output).await?;
                Ok(json!({}))
            }
            Request::Reboot { confirm } => {
                confirmation(confirm.as_deref(), "reboot")?;
                self.gate(false, false, true, &mut output).await?;
                self.ack(argv("reboot", &["--yes"]), &mut output).await?;
                self.state.update(Status::unknown());
                Ok(json!({}))
            }
            Request::AdbEnable { confirm } => {
                confirmation(confirm.as_deref(), "enable-adb")?;
                self.call(
                    vec!["adb".into(), "--yes".into(), "--no-telemetry".into()],
                    MUTATE_DEADLINE,
                    &mut output,
                )
                .await?;
                self.state.update(Status::unknown());
                Ok(json!({}))
            }
            Request::LogsTail { n } => {
                self.gate(false, false, false, &mut output).await?;
                let mut logs: Vec<Log> = self
                    .data(argv("logs", &[]), READ_DEADLINE, &mut output)
                    .await?;
                if logs.iter().any(|line| {
                    !matches!(
                        line.level.as_str(),
                        "info" | "warn" | "debug" | "error" | "unknown"
                    )
                }) {
                    return Err(WireError::from_output(
                        ErrorCode::ToolyaFailed,
                        "Toolya returned invalid log records",
                        output,
                    ));
                }
                logs.drain(..logs.len().saturating_sub(n as usize));
                Ok(json!(logs))
            }
            Request::Snapshot { out } => self.snapshot(&out, &mut output).await,
        }
    }
    async fn safe(&self, on: bool, output: &mut Vec<Output>) -> Result<(), WireError> {
        if let Err(mut cause) = self
            .ack(argv("safe", &[if on { "on" } else { "off" }]), output)
            .await
        {
            cause.code = ErrorCode::SafeModeFailed;
            cause.msg = "Could not change safe mode".into();
            return Err(cause);
        }
        let mut status = self.state.observed();
        status.platform.safe_mode = Some(on);
        self.state.update(status);
        Ok(())
    }
    async fn finish_transaction(
        &self,
        result: Result<Value, WireError>,
        mut tx: Transaction,
    ) -> Result<Value, WireError> {
        match result {
            Ok(data) => Ok(data),
            Err(mut cause) => {
                let rollback = if tx.mutated {
                    if tx.failed_initial_safe {
                        Some(Rollback {
                            attempted: true,
                            safe_mode: None,
                            code: Some(ErrorCode::SafeModeFailed),
                        })
                    } else {
                        let compensation = self.safe(true, &mut tx.output).await;
                        Some(Rollback {
                            attempted: true,
                            safe_mode: if compensation.is_ok() {
                                Some(true)
                            } else {
                                None
                            },
                            code: compensation.err().map(|e| e.code),
                        })
                    }
                } else {
                    None
                };
                let raw = tx.output.iter().map(Output::raw).collect::<String>();
                if cause.code == ErrorCode::Internal {
                    cause.raw = format!("{raw}\n{}", cause.raw);
                } else {
                    cause.raw = raw;
                }
                cause.output = tx.output;
                Err(cause.transaction(tx.steps, rollback))
            }
        }
    }
    async fn install_plugin(
        &self,
        path: &str,
        safe_mode_first: bool,
        hash: Option<&str>,
        confirm: Option<&str>,
    ) -> Result<Value, WireError> {
        let mut tx = Transaction::default();
        let result = protect(async {
            let validated =
                probe::validate(Path::new(path), hash, &FsReader).map_err(|invalid| {
                    WireError::new(invalid.reason_code, "Plugin validation failed", "")
                })?;
            confirmation(confirm, &validated.report.id)?;
            self.pending()?;
            tx.step("validated");
            let observation = self.gate(true, false, true, &mut tx.output).await?;
        firmware_requirement(&observation.status, &tx.output)?;
            if !safe_mode_first && observation.status.platform.safe_mode != Some(true) {
                return Err(WireError::new(
                    ErrorCode::ConfirmRequired,
                    "Safe mode must already be on when skipping safe mode entry",
                    "",
                ));
            }
            let stage = Stage::new().map_err(WireError::internal)?;
            let id = validated.report.id;
            let so = stage
                .write(&format!("{id}.so"), &validated.bytes)
                .map_err(WireError::internal)?;
            let mut files = vec![so];
            if let Some(bytes) = validated.descriptor {
                files.push(
                    stage
                        .write(&format!("{id}.json"), &bytes)
                        .map_err(WireError::internal)?,
                );
            }
            // The backup is the first device write, so the preflight gate goes here: after the
            // free refusals above, before anything lands on `/data` or the safe flag.
            self.preflight(&mut tx.output).await?;
            tx.step("preflight_ok");
            self.backup(backup::KIND_PLUGIN, &id, None, &mut tx.output)
                .await?;
            tx.step("backed_up");
            // The guard is set before the push no matter what the client asked for. Skipping
            // `safe_mode_first` only means "safe mode is already on" (enforced at `:570`), and
            // `safe on` is idempotent, so re-asserting it costs one call and removes the window
            // where a host death leaves the tree unguarded. The device writer forces the same
            // flag again before its first reference byte (`device.rs` `force_safe`).
            tx.mutated = true;
            if let Err(cause) = self.safe(true, &mut tx.output).await {
                tx.failed_initial_safe = true;
                return Err(cause);
            }
            tx.step("safe_on");
            tx.mutated = true;
            let mut args = argv("push", &[]);
            args.pop();
            args.extend(files.iter().map(|p| p.to_string_lossy().into_owned()));
            args.push("--no-telemetry".into());
            if let Err(mut cause) = self.ack(args, &mut tx.output).await {
                cause.code = ErrorCode::PluginInstallFailed;
                cause.msg = "Could not push plugin files".into();
                return Err(cause);
            }
            tx.step("pushed");
            // Success path clears the guard. This is also the self-heal for a flag left set by a
            // transaction that died half-way: `health` only admits success when the observed
            // `safe_mode` is `Some(false)`, so a stale flag is cleared here before it can confirm.
            self.safe(false, &mut tx.output).await?;
            tx.step("safe_off");
            let generation = self.start(&mut tx.output).await?;
            tx.step("restarted");
            self.health(Some(&id), None, &generation, &mut tx.output)
                .await?;
            tx.step("health_ok");
            Ok(json!({"installed":true,"id":id,"loaded":true,"steps":tx.steps}))
        })
        .await
        .and_then(|v| v);
        self.finish_transaction(result, tx).await
    }
    async fn install_platform(
        &self,
        confirm: Option<&str>,
        local: Option<&str>,
    ) -> Result<Value, WireError> {
        let mut tx = Transaction::default();
        let result = protect(async {
            confirmation(confirm, "install")?;
            self.pending()?;
            let prepared =
                package::prepare(local.map(Path::new).unwrap_or(&self.config.platform_dir))?;
            tx.step("prepared");
            let observation = self.gate(false, false, true, &mut tx.output).await?;
        firmware_requirement(&observation.status, &tx.output)?;
            // Last refusal before the first device write (the backup, then `safe on`).
            self.preflight(&mut tx.output).await?;
            tx.step("preflight_ok");
            // The staged manifest goes along so the record names what this transaction intends
            // to write, which is what lets a half-finished install be completed, not only undone.
            self.backup(
                backup::KIND_PLATFORM,
                &prepared.version,
                Some(&prepared.stage.path().join("manifest.json")),
                &mut tx.output,
            )
            .await?;
            tx.step("backed_up");
            tx.mutated = true;
            if let Err(cause) = self.safe(true, &mut tx.output).await {
                tx.failed_initial_safe = true;
                return Err(cause);
            }
            tx.step("safe_on");
            self.ack(
                argv(
                    "install",
                    &["--local", &prepared.stage.path().to_string_lossy(), "--yes"],
                ),
                &mut tx.output,
            )
            .await?;
            tx.step("installed");
            // Same self-heal as the plugin path: clearing the guard is part of reaching a
            // confirmed-health state, never a separate manual step.
            self.safe(false, &mut tx.output).await?;
            tx.step("safe_off");
            let generation = self.start(&mut tx.output).await?;
            tx.step("restarted");
            self.health(None, Some(&prepared.version), &generation, &mut tx.output)
                .await?;
            tx.step("health_ok");
            Ok(json!({}))
        })
        .await
        .and_then(|v| v);
        self.finish_transaction(result, tx).await
    }
    async fn start(&self, output: &mut Vec<Output>) -> Result<String, WireError> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Started {
            generation: String,
        }
        let started: Started = self
            .data(argv("start", &[]), MUTATE_DEADLINE, output)
            .await?;
        if started.generation.is_empty() {
            return Err(WireError::from_output(
                ErrorCode::ToolyaFailed,
                "Loader generation is missing",
                output.clone(),
            ));
        }
        Ok(started.generation)
    }
    async fn health(
        &self,
        id: Option<&str>,
        version: Option<&str>,
        generation: &str,
        output: &mut Vec<Output>,
    ) -> Result<(), WireError> {
        let deadline = tokio::time::Instant::now() + self.config.health_deadline;
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            let observed = self.observe(remaining.min(READ_DEADLINE), output).await?;
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            let _: Vec<Log> = self
                .data(argv("logs", &[]), remaining.min(READ_DEADLINE), output)
                .await?;
            if observed.generation.as_deref() == Some(generation)
                && observed.status.platform.safe_mode == Some(false)
                && observed.status.platform.installed == Some(true)
                && observed.status.platform.bootcount_pending == Some(false)
                && id.is_none_or(|id| observed.loaded.iter().any(|loaded| loaded == id))
                && version.is_none_or(|version| {
                    observed.status.platform.version.as_deref() == Some(version)
                })
            {
                return Ok(());
            }
            tokio::time::sleep(
                self.config
                    .poll_interval
                    .min(deadline.saturating_duration_since(tokio::time::Instant::now())),
            )
            .await;
        }
        Err(WireError::from_output(
            ErrorCode::PluginNotLoaded,
            "Loader did not confirm the requested load",
            output.clone(),
        ))
    }
    async fn snapshot(&self, out: &str, output: &mut Vec<Output>) -> Result<Value, WireError> {
        fn bad() -> WireError {
            WireError::new(ErrorCode::SnapshotFailed, "Could not publish snapshot", "")
        }
        let absolute = std::path::absolute(out).map_err(|_| bad())?;
        if absolute.exists()
            || absolute
                .extension()
                .and_then(|e| e.to_str())
                .is_none_or(|e| !e.eq_ignore_ascii_case("png"))
        {
            return Err(bad());
        }
        let parent = absolute.parent().ok_or_else(bad)?;
        let stage = Stage::under(parent).map_err(|_| bad())?;
        let capture = stage.path().join("snapshot.png");
        self.gate(true, false, false, output).await?;
        if let Err(mut cause) = self
            .ack_with(
                argv("snap", &["-o", &capture.to_string_lossy()]),
                READ_DEADLINE,
                output,
            )
            .await
        {
            cause.code = ErrorCode::SnapshotFailed;
            cause.msg = "Could not capture snapshot".into();
            return Err(cause);
        }
        let bytes = std::fs::read(&capture).map_err(|_| {
            WireError::from_output(
                ErrorCode::SnapshotFailed,
                "Snapshot file is missing",
                output.clone(),
            )
        })?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(WireError::from_output(
                ErrorCode::SnapshotFailed,
                "Snapshot is not a PNG image",
                output.clone(),
            ));
        }
        // Hard-link publication is atomic and refuses an existing destination, including races.
        std::fs::hard_link(&capture, &absolute).map_err(|_| {
            WireError::from_output(
                ErrorCode::SnapshotFailed,
                "Could not publish snapshot",
                output.clone(),
            )
        })?;
        Ok(json!({"path":absolute.to_string_lossy()}))
    }
    async fn plan(&self, request: Request) -> Result<Value, WireError> {
        let mut validation = Value::Null;
        let mut calls = Vec::new();
        match request {
            Request::Status {} => calls.push(argv("status", &[])),
            Request::ModsList {} => {
                calls.push(argv("status", &[]));
                calls.push(argv("mods", &[]));
            }
            Request::ModsSet { id, enabled } => {
                calls.push(argv("status", &[]));
                calls.push(argv("mods", &[]));
                calls.push(argv(
                    "mods",
                    &[if enabled { "load" } else { "unload" }, &id],
                ));
            }
            Request::PluginValidate { path, sha256 } => {
                validation = json!(probe::report(
                    Path::new(&path),
                    sha256.as_deref(),
                    &FsReader
                ))
            }
            Request::PluginInstall {
                path,
                sha256,
                confirm,
                safe_mode_first,
            } => {
                let valid = probe::validate(Path::new(&path), sha256.as_deref(), &FsReader)
                    .map_err(|e| WireError::new(e.reason_code, "Plugin validation failed", ""))?;
                confirmation(confirm.as_deref(), &valid.report.id)?;
                calls.push(argv("status", &[]));
                calls.push(argv(
                    "backup",
                    &["--kind", backup::KIND_PLUGIN, "--version", &valid.report.id],
                ));
                validation = json!(valid.report);
                if safe_mode_first {
                    calls.push(argv("safe", &["on"]));
                }
                let mut push = argv("push", &["<staged-plugin.so>"]);
                if valid.descriptor.is_some() {
                    push.insert(push.len() - 1, "<staged-plugin.json>".into());
                }
                calls.push(push);
                calls.push(argv("safe", &["off"]));
                calls.push(argv("start", &[]));
                calls.push(argv("status", &[]));
                calls.push(argv("logs", &[]));
            }
            Request::PlatformInstall { confirm, local } => {
                confirmation(confirm.as_deref(), "install")?;
                let prepared = package::prepare(
                    local
                        .as_deref()
                        .map(Path::new)
                        .unwrap_or(&self.config.platform_dir),
                )?;
                calls.push(argv("status", &[]));
                calls.push(argv(
                    "backup",
                    &[
                        "--kind",
                        backup::KIND_PLATFORM,
                        "--version",
                        &prepared.version,
                        "--manifest",
                        "<staged-manifest>",
                    ],
                ));
                calls.push(argv("safe", &["on"]));
                calls.push(argv(
                    "install",
                    &["--local", "<validated-package>", "--yes"],
                ));
                calls.push(argv("safe", &["off"]));
                calls.push(argv("start", &[]));
                calls.push(argv("status", &[]));
                calls.push(argv("logs", &[]));
            }
            Request::PlatformUninstall { confirm } => {
                confirmation(confirm.as_deref(), "uninstall")?;
                calls.push(argv("status", &[]));
                // The uninstall transaction takes the same backup before its first write; the
                // version is the one observed on the device, so the dry run names it.
                calls.push(argv(
                    "backup",
                    &[
                        "--kind",
                        backup::KIND_PLATFORM,
                        "--version",
                        "<installed-version>",
                    ],
                ));
                calls.push(argv("safe", &["on"]));
                calls.push(argv("uninstall", &["--yes"]));
            }
            Request::PlatformRecover { confirm } => {
                confirmation(confirm.as_deref(), "recover")?;
                calls.push(argv("status", &[]));
                validation = json!({
                    "reason_code": ErrorCode::StateUnknown,
                    "msg": RECOVERY_UNVERIFIED,
                });
            }
            Request::SafeSet { on, confirm } => {
                if !on {
                    confirmation(confirm.as_deref(), "safe-off")?;
                }
                calls.push(argv("status", &[]));
                calls.push(argv("safe", &[if on { "on" } else { "off" }]));
            }
            Request::Reboot { confirm } => {
                confirmation(confirm.as_deref(), "reboot")?;
                calls.push(argv("status", &[]));
                calls.push(argv("reboot", &["--yes"]));
            }
            Request::AdbEnable { confirm } => {
                confirmation(confirm.as_deref(), "enable-adb")?;
                calls.push(vec!["adb".into(), "--yes".into(), "--no-telemetry".into()]);
            }
            Request::LogsTail { .. } => {
                calls.push(argv("status", &[]));
                calls.push(argv("logs", &[]));
            }
            Request::Snapshot { out } => {
                calls.push(argv("status", &[]));
                calls.push(argv("snap", &["-o", &out]));
            }
        }
        Ok(json!({
            "argv": calls,
            "validation": validation,
            "firmware_pin": {
                "expected": PINNED_FIRMWARE_BUILD,
                "enforced": "before the first device write of plugin.install and platform.install, and before mods.set with enabled:true and safe.set with on:false",
                "unreadable": "E_STATE_UNKNOWN",
            },
            // Not a toolya call, so it is not in `argv`: the dry run names the gate instead of
            // running it, because running it would talk to the headset.
            "preflight": {
                "argv": self.config.preflight.describe(),
                "enforced": "after the firmware pin and before the backup of plugin.install, platform.install and platform.uninstall",
                "refuses": "any row that is not PASS, or a contract that cannot be read",
                "code": "E_PREFLIGHT_REFUSED",
            }
        }))
    }
}
/// `None` refuses too: an unreadable counter cannot prove the last boot completed.
fn bootcount_clear(s: &Status, output: &[Output]) -> Result<(), WireError> {
    match s.platform.bootcount_pending {
        Some(false) => Ok(()),
        Some(true) => Err(WireError::from_output(
            ErrorCode::BootcountPending,
            "Bootcount is pending",
            output.to_vec(),
        )),
        None => Err(WireError::from_output(
            ErrorCode::StateUnknown,
            "Bootcount state is unknown",
            output.to_vec(),
        )),
    }
}
fn validate_mods(mods: &[Mod], output: &[Output]) -> Result<(), WireError> {
    let mut ids = std::collections::HashSet::new();
    if mods.iter().any(|m| {
        !protocol::valid_id(&m.id)
            || !package::allowed_remote(&m.path)
            || !m.path.starts_with("/vendor/natartos/mods/")
            || !ids.insert(m.id.clone())
    }) {
        Err(WireError::from_output(
            ErrorCode::ToolyaFailed,
            "Toolya returned invalid mod records",
            output.to_vec(),
        ))
    } else {
        Ok(())
    }
}
pub fn confirmation(actual: Option<&str>, expected: &str) -> Result<(), WireError> {
    match actual {
        None => Err(WireError::new(
            ErrorCode::ConfirmRequired,
            "Confirmation is required",
            "",
        )),
        Some(value) if value != expected => Err(WireError::new(
            ErrorCode::ConfirmMismatch,
            "Confirmation does not match",
            "",
        )),
        Some(_) => Ok(()),
    }
}

pub fn shared<T: Tool>(tool: T, config: Config) -> Arc<Backend<T>> {
    Arc::new(Backend::new(tool, config))
}

/// The preflight gate both install transactions pass before their first device write.
///
/// MECHANISM: (c), one JSON contract. On every install the backend runs
/// `scripts/preflight.ps1 -Json` fresh and reads the schema-1 document from its stdout strictly.
/// The script is the only implementation of the nine checks, and this module is the only reader
/// of its verdict. The three options were weighed on one question: can the backend's notion of
/// "preflight passed" drift away from the script's without anyone noticing?
///
/// - (b) Reimplementing P-1..P-9 in Rust was rejected because it makes two implementations of
///   the same nine checks. They already disagree once in this tree: the script's row 3 reads four
///   firmware properties and `firmware_requirement` reads two (`workorders/F-safe-install.md`,
///   "Done means"). A third copy would drift silently, because each would pass its own tests.
/// - (a) Shelling out and trusting the exit code, or scraping the table, was rejected because
///   exit 0 is the only bit it carries. A script that lost a row, renamed one or returned `SKIP`
///   still exits 0, and the text table has no schema, so a layout change reads as a pass or as
///   garbage with nothing in between.
/// - (c) with a file the script wrote earlier was rejected as well. A saved verdict can come from
///   another session, before a reboot, or from another headset. So the backend produces the
///   document itself, immediately before the backup, and never reads it from disk.
///
/// What makes (c) unable to drift silently is that the reader is closed. The schema must be 1.
/// [`ROWS`] pins each row id to its check name, so a renumbered, renamed, missing or extra row
/// refuses. Waived rows refuse too: the backend never passes `-SkipSpace`, and a `SKIP` it did
/// not ask for is `UNKNOWN`. The summary counts and the process exit code must agree with the
/// rows. Every one of those mismatches is a refusal that names itself. None of them is a pass,
/// so a change to the script changes this gate's answer to "refuse" until [`ROWS`] is updated
/// on purpose.
///
/// Fail closed: a missing script, a missing PowerShell, a timeout or a non-JSON stdout is a
/// contract row with `row: null` and `result: UNKNOWN`, which refuses. With no headset attached
/// the script itself reports row 1 as `FAIL` and rows 2-9 as `UNKNOWN`, so the gate refuses on
/// the script's own grading. Nothing here can skip the gate and continue.
pub mod preflight {
    use crate::{
        error::{ErrorCode, PreflightResult, PreflightRow},
        tool::{Output, Tool, ToolError, ToolyaProcess},
    };
    use serde::Deserialize;
    use std::{
        future::Future,
        path::{Path, PathBuf},
        pin::Pin,
        time::Duration,
    };

    /// Host-side budget for the whole script. It makes about ten ADB round trips, and the UI
    /// allows 1200 s for a mutation (`goggles-ui/src/backend/protocol.rs`), so 120 s leaves room
    /// for the install that follows.
    pub const DEADLINE: Duration = Duration::from_secs(120);
    /// `schema` in the `-Json` document (`scripts/preflight.ps1`, the `$doc` literal).
    pub const SCHEMA: u64 = 1;
    /// Row ids and check names exactly as `scripts/preflight.ps1` emits them (`Add-Row -Id N
    /// -Check '…'`). Produced by: `grep -n "Add-Row -Id" scripts/preflight.ps1`. Row ids are the
    /// script's own, not the P-numbers of `workorders/F-safe-install.md` §3.
    pub const ROWS: [(u8, &str); 9] = [
        (1, "Device present / identified"),
        (2, "ADB reachable / root"),
        (3, "Firmware identity"),
        (4, "Free space"),
        (5, "Active flight log"),
        (6, "Bootcount / last install"),
        (7, "Not half-installed / boot bytes"),
        (8, "Free space per mount"),
        (9, "Flight log provably closed"),
    ];
    /// `check` of a refusal about the contract itself rather than one row.
    pub const CONTRACT: &str = "preflight contract";

    pub type Run<'a> = Pin<Box<dyn Future<Output = Result<Output, ToolError>> + Send + 'a>>;

    /// How the gate is run. Object-safe so `Config` can hold one without a second type parameter
    /// on `Backend`.
    pub trait Runner: Send + Sync {
        fn run(&self, deadline: Duration) -> Run<'_>;
        /// The argv a dry run reports instead of running it.
        fn describe(&self) -> Vec<String>;
    }

    /// Any [`Tool`] with a fixed argv. Tests pass a clone of the backend's `ReplayTool`, so the
    /// gate shows up in the same ordered call log as the toolya calls on either side of it.
    pub struct Command<T: Tool> {
        pub tool: T,
        pub argv: Vec<String>,
    }
    impl<T: Tool> Runner for Command<T> {
        fn run(&self, deadline: Duration) -> Run<'_> {
            Box::pin(self.tool.run(&self.argv, deadline))
        }
        fn describe(&self) -> Vec<String> {
            self.argv.clone()
        }
    }

    /// The production runner: Windows PowerShell 5.1 by absolute path, so a `powershell.exe`
    /// earlier on `PATH` cannot stand in for it, running the script under the same job-object
    /// supervision and deadline as toolya (`ToolyaProcess`).
    pub struct Script {
        powershell: Option<PathBuf>,
        candidates: Vec<PathBuf>,
    }
    impl Script {
        /// The script is found at run time rather than at start-up, so a script restored while
        /// the backend runs is picked up and one deleted while it runs refuses. Candidates, in
        /// order: the release layout `scripts/package-release.ps1` writes (`runtime\` holds the
        /// backend, `tools\preflight.ps1` beside it), then this source tree's copy.
        pub fn locate() -> Self {
            let powershell = std::env::var_os("SystemRoot").map(|root| {
                PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
            });
            let mut candidates = Vec::new();
            if let Some(dir) = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_path_buf))
            {
                candidates.push(dir.join("..").join("tools").join("preflight.ps1"));
            }
            candidates.push(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("..")
                    .join("..")
                    .join("scripts")
                    .join("preflight.ps1"),
            );
            Self::at(powershell, candidates)
        }
        pub fn at(powershell: Option<PathBuf>, candidates: Vec<PathBuf>) -> Self {
            Self {
                powershell,
                candidates,
            }
        }
        fn script(&self) -> Option<&PathBuf> {
            self.candidates.iter().find(|path| path.is_file())
        }
        fn args(script: &Path) -> Vec<String> {
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                &script.to_string_lossy(),
                "-Json",
            ]
            .map(String::from)
            .to_vec()
        }
    }
    impl Runner for Script {
        fn run(&self, deadline: Duration) -> Run<'_> {
            Box::pin(async move {
                let missing = |stderr: String| {
                    Err(ToolError {
                        code: ErrorCode::ToolyaMissing,
                        output: Output {
                            argv: self.describe(),
                            exit_code: None,
                            stdout: String::new(),
                            stderr,
                        },
                    })
                };
                let Some(powershell) = self.powershell.as_ref() else {
                    return missing("SystemRoot is not set, so powershell.exe cannot be located".into());
                };
                let Some(script) = self.script() else {
                    return missing(format!(
                        "preflight.ps1 not found; tried {}",
                        self.candidates
                            .iter()
                            .map(|p| p.display().to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                };
                ToolyaProcess::new(powershell.clone())
                    .run(&Self::args(script), deadline)
                    .await
            })
        }
        fn describe(&self) -> Vec<String> {
            let script = self
                .script()
                .or_else(|| self.candidates.first())
                .cloned()
                .unwrap_or_else(|| PathBuf::from("preflight.ps1"));
            let mut argv = vec![
                self.powershell
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "powershell.exe".into()),
            ];
            argv.extend(Self::args(&script));
            argv
        }
    }

    #[derive(Deserialize)]
    struct Document {
        schema: u64,
        params: Params,
        checks: Vec<Row>,
        summary: Summary,
    }
    #[derive(Deserialize)]
    struct Params {
        skip_space: bool,
    }
    #[derive(Deserialize)]
    struct Row {
        id: u64,
        check: String,
        result: String,
        #[serde(default)]
        observed: Option<String>,
    }
    #[derive(Deserialize, PartialEq, Debug)]
    struct Summary {
        pass: u64,
        fail: u64,
        unknown: u64,
        skipped: u64,
        exit_code: i64,
    }

    fn contract(observed: String) -> Vec<PreflightRow> {
        vec![PreflightRow {
            row: None,
            check: CONTRACT.into(),
            result: PreflightResult::Unknown,
            observed,
        }]
    }
    fn excerpt(text: &str) -> String {
        let text = text.trim();
        match text.char_indices().nth(300) {
            Some((cut, _)) => format!("{}…", &text[..cut]),
            None => text.to_owned(),
        }
    }

    /// `Ok` only when all nine pinned rows are PASS and the summary and exit code agree. `failure`
    /// is the process outcome: `ToolyaFailed` is the script's normal non-zero exit on a refusal
    /// and is graded from stdout. Any other failure means no verdict exists.
    pub fn verdict(process: &Output, failure: Option<ErrorCode>) -> Result<(), Vec<PreflightRow>> {
        match failure {
            None | Some(ErrorCode::ToolyaFailed) => {}
            Some(ErrorCode::ToolyaTimeout) => {
                return Err(contract(format!(
                    "the script exceeded its {} s deadline and was killed, so there is no verdict",
                    DEADLINE.as_secs()
                )));
            }
            Some(_) => {
                return Err(contract(format!(
                    "the script could not be run: {}",
                    excerpt(&process.stderr)
                )));
            }
        }
        let text = process.stdout.trim_start_matches('\u{feff}').trim();
        let doc: Document = match serde_json::from_str(text) {
            Ok(doc) => doc,
            Err(cause) => {
                return Err(contract(format!(
                    "stdout is not the -Json document (exit_code={:?}): {cause}; stderr: {}",
                    process.exit_code,
                    excerpt(&process.stderr)
                )));
            }
        };
        if doc.schema != SCHEMA {
            return Err(contract(format!(
                "schema {} is not the {SCHEMA} this backend reads",
                doc.schema
            )));
        }
        if doc.params.skip_space {
            return Err(contract(
                "the space rows were waived (-SkipSpace); the backend never waives a row".into(),
            ));
        }
        if doc.checks.len() != ROWS.len() {
            return Err(contract(format!(
                "{} rows, expected exactly {}",
                doc.checks.len(),
                ROWS.len()
            )));
        }
        for (row, (id, name)) in doc.checks.iter().zip(ROWS) {
            if row.id != u64::from(id) || row.check != name {
                return Err(contract(format!(
                    "row {} '{}' is where row {id} '{name}' is pinned",
                    row.id, row.check
                )));
            }
        }
        let mut refused = Vec::new();
        let mut tally = Summary {
            pass: 0,
            fail: 0,
            unknown: 0,
            skipped: 0,
            exit_code: 0,
        };
        for (row, (id, name)) in doc.checks.iter().zip(ROWS) {
            let observed = row.observed.clone().unwrap_or_default();
            let (result, observed) = match row.result.as_str() {
                "PASS" => {
                    tally.pass += 1;
                    continue;
                }
                "FAIL" => {
                    tally.fail += 1;
                    (PreflightResult::Fail, observed)
                }
                "UNKNOWN" => {
                    tally.unknown += 1;
                    (PreflightResult::Unknown, observed)
                }
                "SKIP" => {
                    tally.skipped += 1;
                    (
                        PreflightResult::Unknown,
                        format!("waived (SKIP), which is not a pass: {observed}"),
                    )
                }
                other => (
                    PreflightResult::Unknown,
                    format!("unrecognised result '{other}': {observed}"),
                ),
            };
            refused.push(PreflightRow {
                row: Some(id),
                check: name.into(),
                result,
                observed,
            });
        }
        // The script's own rule: exit 1 on any FAIL or UNKNOWN, else 0.
        tally.exit_code = i64::from(tally.fail + tally.unknown > 0);
        if doc.summary != tally || process.exit_code.map(i64::from) != Some(doc.summary.exit_code) {
            refused.extend(contract(format!(
                "summary {:?} and process exit_code {:?} disagree with the rows, which give {:?}",
                doc.summary, process.exit_code, tally
            )));
        }
        if refused.is_empty() {
            Ok(())
        } else {
            Err(refused)
        }
    }
}
