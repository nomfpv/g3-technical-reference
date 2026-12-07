//! The App: state, event pump, dispatch gate, panel composition. The frame is
//! a pure function of this state; nothing rendered is cached.
use crate::backend::protocol::{codes, ActivityRecord, BackendError, Request};
use crate::backend::{Backend, Event, Health, Source, Ticket};
use crate::control_state::{Confirmation, Controls, Operation};
use crate::domain::state::{derive_session, gate, pin_refusal, AppState};
use crate::domain::status::Status;
use crate::ui::panels;
use crate::ui::theme::{self, Theme};
use std::collections::HashMap;
use std::time::Instant;
use std::time::{Duration, SystemTime};

/// One chunk of backend stderr, for the Activity console.
#[derive(Debug, Clone)]
pub struct ConsoleChunk {
    pub t: SystemTime,
    /// The command it arrived during, or None between requests.
    pub cmd: Option<String>,
    pub record_id: Option<String>,
    pub text: String,
}

const CONSOLE_MAX: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Setup,
    Overview,
    Platform,
    Plugins,
    Activity,
    Logs,
    Tools,
    Settings,
}

pub const ROUTES: [(Route, &str); 8] = [
    (Route::Setup, "Setup"),
    (Route::Overview, "Overview"),
    (Route::Platform, "Platform"),
    (Route::Plugins, "Plugins"),
    (Route::Activity, "Activity"),
    (Route::Logs, "Logs"),
    (Route::Tools, "Tools"),
    (Route::Settings, "Settings"),
];

/// Why a request was sent, so its result lands where it belongs (§7 inline tier).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Status,
    Control,
}

#[derive(Debug, Clone)]
pub struct StatusSnap {
    pub status: Status,
    /// The Activity record that established it (click-to-evidence).
    pub record_id: String,
}

/// An inline failure: what the control shows, plus the record holding the raw text.
#[derive(Debug, Clone)]
pub struct Failure {
    pub error: BackendError,
    pub record_id: Option<String>,
}

pub struct App {
    pub backend: Backend,
    pub records: Vec<ActivityRecord>,
    record_index: HashMap<String, usize>,
    pub health: Health,
    pub transport_name: String,
    status: Option<StatusSnap>,
    pub boot_acked: bool,
    pub route: Route,
    pub selected_record: Option<String>,
    pub drawer_open: bool,
    pub theme: Theme,
    pub source: Source,
    pub console: Vec<ConsoleChunk>,
    pub activity_scroll_to: Option<String>,
    pub activity_view: crate::ui::panels::activity::View,
    pub dev_tools: bool,
    pending: HashMap<Ticket, Purpose>,
    pub busy: Option<&'static str>,
    pub primary_failure: Option<Failure>,
    pub controls: Controls,
    pub failures: HashMap<&'static str, Failure>,
    next_poll: Instant,
    next_log_poll: Instant,
    status_received: Option<Instant>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        theme::install_fonts(&ctx);
        let (saved, notice) = crate::config::load();
        let theme = Theme {
            accent: egui::Color32::from_rgb(saved.accent[0], saved.accent[1], saved.accent[2]),
            mono_size: saved.mono_size,
        };
        theme::apply(&ctx, &theme);
        let wake_ctx = ctx.clone();
        let backend = Backend::spawn(Box::new(move || wake_ctx.request_repaint()));
        let mut app = Self {
            backend,
            records: Vec::new(),
            record_index: HashMap::new(),
            health: Health::Starting,
            transport_name: String::new(),
            status: None,
            boot_acked: false,
            route: Route::Setup,
            selected_record: None,
            drawer_open: saved.drawer_open,
            theme,
            source: Source::Process(std::env::var_os("GOGGLES_BACKEND").map(Into::into).or_else(
                || (!saved.backend_path.is_empty()).then(|| saved.backend_path.clone().into()),
            )),
            console: Vec::new(),
            activity_scroll_to: None,
            activity_view: Default::default(),
            dev_tools: cfg!(debug_assertions) || std::env::var_os("GOGGLES_UI_DEV").is_some(),
            pending: HashMap::new(),
            busy: None,
            primary_failure: None,
            controls: Controls {
                backend_path: saved.backend_path,
                platform_dir: saved.platform_dir,
                compact: saved.compact,
                notice,
                ..Default::default()
            },
            failures: HashMap::new(),
            next_poll: Instant::now(),
            next_log_poll: Instant::now(),
            status_received: None,
        };
        app.reconnect();
        app
    }

    // ---------- derived, read by panels ----------

    /// Status as the UI may show it: never more confident than a live backend (§5.3).
    pub fn live_status(&self) -> Option<&StatusSnap> {
        if self.health.alive()
            && self
                .status_received
                .is_some_and(|at| at.elapsed() < Duration::from_secs(10))
        {
            self.status.as_ref()
        } else {
            None
        }
    }

    pub fn state(&self) -> Option<AppState> {
        derive_session(
            self.health.alive(),
            self.live_status().map(|s| &s.status),
            self.boot_acked,
        )
    }

    pub fn bootcount_banner(&self) -> bool {
        !self.boot_acked
            && self
                .live_status()
                .and_then(|s| s.status.platform.bootcount_pending)
                == Some(true)
    }

    pub fn record(&self, id: &str) -> Option<&ActivityRecord> {
        self.record_index.get(id).and_then(|&i| self.records.get(i))
    }

    pub fn in_flight(&self) -> usize {
        self.records.iter().filter(|r| r.ok.is_none()).count()
    }

    // ---------- actions ----------

    pub fn reconnect(&mut self) {
        self.status = None;
        self.status_received = None;
        self.busy = None;
        self.pending.clear();
        self.primary_failure = None;
        self.backend.connect(self.source.factory());
    }

    pub fn switch_source(&mut self, s: Source) {
        self.source = s;
        self.boot_acked = false;
        self.reconnect();
    }

    pub fn refresh_status(&mut self) {
        if !self.health.alive()
            || self.busy.is_some()
            || self.pending.values().any(|p| *p == Purpose::Status)
        {
            return;
        }
        let t = self.backend.send(Request::Status);
        self.pending.insert(t, Purpose::Status);
    }

    /// Every send goes through here. Mutations are gated against the current
    /// state, so no path (mouse, keyboard, future shortcut) can bypass §6.
    #[allow(clippy::result_large_err)]
    pub fn dispatch(&mut self, req: Request, purpose: Purpose) -> Result<Ticket, BackendError> {
        if let Some(m) = req.mutation() {
            let recovery = matches!(
                &req,
                Request::AdbEnable { .. }
                    | Request::SafeSet { on: true, .. }
                    | Request::PlatformRecover { .. }
            );
            let allowed = if recovery && self.health.alive() {
                Ok(())
            } else {
                gate(m, self.state())
            };
            if let Err(reason) = allowed {
                return Err(BackendError {
                    code: codes::BLOCKED.into(),
                    msg: reason.into(),
                    raw: format!("refused before dispatch: {}", req.to_line()),
                    ..Default::default()
                });
            }
            // The firmware pin, checked here rather than only on the button, so the
            // confirm modal (and any future shortcut) cannot submit a write the backend
            // would refuse. A stale or absent status reads as unknown: fail closed.
            if let Some(reason) =
                pin_refusal(self.live_status().map(|s| &s.status.device.firmware), m)
            {
                return Err(BackendError {
                    code: codes::BLOCKED.into(),
                    msg: reason,
                    raw: format!("refused before dispatch: {}", req.to_line()),
                    ..Default::default()
                });
            }
            if let Some(b) = self.busy {
                return Err(BackendError {
                    code: codes::BLOCKED.into(),
                    msg: format!("Waiting for {b}"),
                    raw: String::new(),
                    ..Default::default()
                });
            }
            self.busy = Some(req.cmd());
        }
        let t = self.backend.send(req);
        self.pending.insert(t, purpose);
        Ok(t)
    }

    pub fn open_record(&mut self, id: &str) {
        self.selected_record = Some(id.to_owned());
        self.activity_scroll_to = Some(id.to_owned());
        if self.activity_view == crate::ui::panels::activity::View::Stderr {
            self.activity_view = crate::ui::panels::activity::View::Calls;
        }
        self.route = Route::Activity;
    }

    pub fn send_control(&mut self, request: Request) {
        let cmd = request.cmd();
        if matches!(
            &request,
            Request::PluginInstall { .. } | Request::PlatformInstall { .. }
        ) {
            self.controls.operation = Some(Operation {
                cmd,
                steps: Vec::new(),
                success: None,
                rollback: None,
            });
        }
        match self.dispatch(request, Purpose::Control) {
            Ok(_) => {
                self.failures.remove(cmd);
            }
            Err(error) => {
                self.failures.insert(
                    cmd,
                    Failure {
                        error,
                        record_id: None,
                    },
                );
                if let Some(op) = self.controls.operation.as_mut().filter(|o| o.cmd == cmd) {
                    op.success = Some(false);
                }
            }
        }
    }
    pub fn ask_confirmation(&mut self, request: Request, expected: &str, title: &str) {
        self.controls.confirmation = Some(Confirmation {
            request,
            expected: expected.into(),
            typed: String::new(),
            title: title.into(),
        });
    }
    pub fn save_settings(&mut self) {
        let color = self.theme.accent;
        let settings = crate::config::Saved {
            backend_path: self.controls.backend_path.clone(),
            platform_dir: self.controls.platform_dir.clone(),
            accent: [color.r(), color.g(), color.b()],
            mono_size: self.theme.mono_size,
            compact: self.controls.compact,
            drawer_open: self.drawer_open,
        };
        self.controls.notice = match crate::config::save(&settings) {
            Ok(()) => Some("Settings saved".into()),
            Err(cause) => Some(format!("Could not save settings: {cause}")),
        };
    }
    fn control_result(
        &mut self,
        request: &Request,
        result: &Result<serde_json::Value, BackendError>,
        record_id: &str,
        ctx: &egui::Context,
    ) {
        let cmd = request.cmd();
        match result {
            Err(error) => {
                self.failures.insert(
                    cmd,
                    Failure {
                        error: error.clone(),
                        record_id: Some(record_id.into()),
                    },
                );
                if cmd == "logs.tail" {
                    self.controls.follow_logs = false;
                }
                if let Some(operation) = self.controls.operation.as_mut().filter(|o| o.cmd == cmd) {
                    operation.steps = error.steps.clone();
                    operation.success = Some(false);
                    operation.rollback = error.rollback.clone();
                }
            }
            Ok(data) => {
                self.failures.remove(cmd);
                let parse: Result<(), String> = (|| {
                    match request {
                        Request::ModsList => {
                            self.controls.mods =
                                serde_json::from_value(data.clone()).map_err(|e| e.to_string())?
                        }
                        Request::PluginValidate { path, .. } => {
                            let report =
                                serde_json::from_value(data.clone()).map_err(|e| e.to_string())?;
                            self.controls.validations.insert(path.clone(), report);
                        }
                        Request::LogsTail { .. } => {
                            self.controls.logs =
                                serde_json::from_value(data.clone()).map_err(|e| e.to_string())?
                        }
                        Request::Snapshot { .. } => {
                            let path = data
                                .get("path")
                                .and_then(|v| v.as_str())
                                .ok_or("Snapshot path was not returned")?;
                            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
                            let image = image::load_from_memory_with_format(
                                &bytes,
                                image::ImageFormat::Png,
                            )
                            .map_err(|e| e.to_string())?
                            .to_rgba8();
                            let pixels = egui::ColorImage::from_rgba_unmultiplied(
                                [image.width() as usize, image.height() as usize],
                                image.as_raw(),
                            );
                            self.controls.snapshot = Some(ctx.load_texture(
                                "snapshot",
                                pixels,
                                egui::TextureOptions::LINEAR,
                            ));
                            self.controls.snapshot_saved = Some(path.into());
                        }
                        _ => {}
                    }
                    Ok(())
                })();
                if let Err(msg) = parse {
                    self.failures.insert(
                        cmd,
                        Failure {
                            error: BackendError {
                                code: codes::BAD_ENVELOPE.into(),
                                msg,
                                raw: data.to_string(),
                                ..Default::default()
                            },
                            record_id: Some(record_id.into()),
                        },
                    );
                }
                if let Some(operation) = self.controls.operation.as_mut().filter(|o| o.cmd == cmd) {
                    operation.success = Some(true);
                    operation.steps = data
                        .get("steps")
                        .and_then(|v| serde_json::from_value(v.clone()).ok())
                        .unwrap_or_default();
                }
                if matches!(
                    request,
                    Request::ModsSet { .. } | Request::PluginInstall { .. }
                ) {
                    self.send_control(Request::ModsList);
                }
            }
        }
    }

    fn push_console(&mut self, cmd: Option<String>, record_id: Option<String>, text: String) {
        self.console.push(ConsoleChunk {
            t: SystemTime::now(),
            cmd,
            record_id,
            text,
        });
        if self.console.len() > CONSOLE_MAX {
            let extra = self.console.len() - CONSOLE_MAX;
            self.console.drain(..extra);
        }
    }

    // ---------- event pump ----------

    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.backend.events.try_recv() {
            match ev {
                Event::Stderr(text) => self.push_console(None, None, text),
                Event::Record(rec) => {
                    if rec.ok.is_some()
                        && !rec.stderr_raw.is_empty()
                        && self
                            .record(&rec.id)
                            .is_none_or(|old| old.stderr_raw != rec.stderr_raw)
                    {
                        self.push_console(
                            Some(rec.cmd.clone()),
                            Some(rec.id.clone()),
                            rec.stderr_raw.clone(),
                        );
                    }
                    match self.record_index.get(&rec.id) {
                        Some(&i) => {
                            if let Some(slot) = self.records.get_mut(i) {
                                *slot = rec;
                            }
                        }
                        None => {
                            self.record_index.insert(rec.id.clone(), self.records.len());
                            self.records.push(rec);
                        }
                    }
                }
                Event::Health(h, name) => {
                    let became_alive = h.alive() && !self.health.alive();
                    if !h.alive() {
                        self.busy = None;
                    }
                    self.health = h;
                    self.transport_name = name;
                    if became_alive {
                        self.refresh_status();
                    }
                }
                Event::Done {
                    ticket,
                    request,
                    record_id,
                    result,
                } => {
                    let purpose = self.pending.remove(&ticket);
                    if request.mutation().is_some() {
                        self.busy = None;
                        self.status = None;
                        self.status_received = None;
                    }
                    match purpose {
                        Some(Purpose::Status) => {
                            self.status = match result {
                                Ok(v) => {
                                    self.status_received = Some(Instant::now());
                                    Some(StatusSnap {
                                        status: Status::from_value(&v),
                                        record_id,
                                    })
                                }
                                Err(_) => None,
                            };
                        }
                        Some(Purpose::Control) => {
                            self.control_result(&request, &result, &record_id, ctx)
                        }
                        None => {}
                    }
                    if request.mutation().is_some() {
                        self.refresh_status();
                    }
                }
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.pump(ctx);
        if ctx.input(|i| i.focused) && self.busy.is_none() {
            if Instant::now() >= self.next_poll {
                self.refresh_status();
                self.next_poll = Instant::now() + Duration::from_secs(5);
            }
            if self.route == Route::Logs
                && self.controls.follow_logs
                && Instant::now() >= self.next_log_poll
                && !self.pending.values().any(|p| *p == Purpose::Control)
            {
                self.send_control(Request::LogsTail {
                    n: self.controls.log_count,
                });
                self.next_log_poll = Instant::now() + Duration::from_secs(2);
            }
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            if let Some(path) = file.path {
                let files = if path.is_dir() {
                    std::fs::read_dir(path)
                        .ok()
                        .into_iter()
                        .flatten()
                        .filter_map(Result::ok)
                        .map(|e| e.path())
                        .collect::<Vec<_>>()
                } else {
                    vec![path]
                };
                for path in files {
                    if path
                        .extension()
                        .and_then(|p| p.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("so"))
                    {
                        self.route = Route::Plugins;
                        self.send_control(Request::PluginValidate {
                            path: path.to_string_lossy().into_owned(),
                            sha256: None,
                        });
                    }
                }
            }
        }
        // Live elapsed counters tick while anything is in flight.
        if self.in_flight() > 0 {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        // §3: top → bottom → left → central.
        panels::top::show(self, ctx);
        panels::drawer::show(self, ctx);
        panels::rail::show(self, ctx);
        panels::central::show(self, ctx);
        panels::controls::confirmation(self, ctx);
    }
}
