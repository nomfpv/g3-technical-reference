//! The backend pump. One worker thread owns the transport and a FIFO of
//! requests: one in flight at a time (§2), deadlines enforced here, results
//! posted to the UI over a channel. The render loop never blocks on I/O.
//!
//! Plain threads and std channels instead of tokio: one child, one request in
//! flight, blocking pipe reads. An async runtime would add crates and buy nothing.
pub mod fake;
pub mod job;
pub mod protocol;
pub mod transport;

use protocol::{codes, fmt_duration, ActivityRecord, BackendError, Request};
use serde_json::Value;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};
use transport::{Recv, Transport};

const SLICE: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, PartialEq)]
pub enum Health {
    Starting,
    Alive,
    Missing(String),
    /// A deadline passed. Not killed (§2); nothing more is sent until Reconnect,
    /// because a late reply would otherwise be read as the next request's answer.
    Unresponsive {
        cmd: String,
        after: Duration,
    },
    Exited {
        code: Option<i32>,
        stderr: String,
    },
}

impl Health {
    pub fn alive(&self) -> bool {
        matches!(self, Health::Alive)
    }
    pub fn describe(&self) -> String {
        match self {
            Health::Starting => "Backend is starting".to_owned(),
            Health::Alive => "Backend is running".to_owned(),
            Health::Missing(r) => r.clone(),
            Health::Unresponsive { cmd, after } => format!(
                "Backend unresponsive: {cmd} got no reply within {}",
                fmt_duration(*after)
            ),
            Health::Exited { code, .. } => match code {
                Some(c) => format!("Backend exited with code {c}"),
                None => "Backend exited".to_owned(),
            },
        }
    }
}

pub type Ticket = u64;

/// Which transport Reconnect starts. The real process is the default; the
/// fake states exist for development and are offered only in dev builds.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Process(Option<std::path::PathBuf>),
    Fake(fake::Scenario),
}

impl Source {
    pub fn label(&self) -> String {
        match self {
            Source::Process(_) => "Real backend".to_owned(),
            Source::Fake(s) => format!("Fake · {}", s.label()),
        }
    }
    pub fn factory(&self) -> TransportFactory {
        match self.clone() {
            Source::Process(p) => {
                Box::new(move || Box::new(transport::ProcessTransport::new(p.as_deref())))
            }
            Source::Fake(s) => Box::new(move || Box::new(fake::FakeTransport::new(s, 1.0))),
        }
    }
}

#[derive(Debug)]
pub enum Event {
    /// Insert or replace by `id`. Sent at creation and on completion.
    Record(ActivityRecord),
    Health(Health, String),
    /// Backend stderr written while no request was in flight.
    Stderr(String),
    Done {
        ticket: Ticket,
        request: Request,
        record_id: String,
        result: Result<Value, BackendError>,
    },
}

pub type TransportFactory = Box<dyn FnOnce() -> Box<dyn Transport> + Send>;

enum Ctl {
    Connect(TransportFactory),
    Shutdown,
}

struct Job {
    ticket: Ticket,
    req: Request,
}

pub struct Backend {
    jobs: Sender<Job>,
    ctl: Sender<Ctl>,
    pub events: Receiver<Event>,
    next_ticket: Ticket,
    worker: Option<JoinHandle<()>>,
}

impl Backend {
    /// `wake` is called after every event so the UI can repaint.
    pub fn spawn(wake: Box<dyn Fn() + Send>) -> Self {
        let (jobs_tx, jobs_rx) = mpsc::channel();
        let (ctl_tx, ctl_rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("backend-pump".into())
            .spawn(move || Worker::new(jobs_rx, ctl_rx, ev_tx, wake).run())
            .ok();
        Self {
            jobs: jobs_tx,
            ctl: ctl_tx,
            events: ev_rx,
            next_ticket: 1,
            worker,
        }
    }

    pub fn connect(&self, factory: TransportFactory) {
        let _ = self.ctl.send(Ctl::Connect(factory));
    }

    /// Queue a request. Returns its ticket. The caller gates mutations first.
    pub fn send(&mut self, req: Request) -> Ticket {
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        let _ = self.jobs.send(Job { ticket, req });
        ticket
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        let _ = self.ctl.send(Ctl::Shutdown);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

struct Worker {
    jobs: Receiver<Job>,
    ctl: Receiver<Ctl>,
    ev: Sender<Event>,
    wake: Box<dyn Fn() + Send>,
    transport: Option<Box<dyn Transport>>,
    health: Health,
    /// Timed-out record still waiting for a late reply to attach.
    late: Option<ActivityRecord>,
    shutdown: bool,
}

impl Worker {
    fn new(
        jobs: Receiver<Job>,
        ctl: Receiver<Ctl>,
        ev: Sender<Event>,
        wake: Box<dyn Fn() + Send>,
    ) -> Self {
        Self {
            jobs,
            ctl,
            ev,
            wake,
            transport: None,
            health: Health::Starting,
            late: None,
            shutdown: false,
        }
    }

    fn emit(&self, e: Event) {
        let _ = self.ev.send(e);
        (self.wake)();
    }

    fn set_health(&mut self, h: Health) {
        self.health = h.clone();
        let name = self
            .transport
            .as_ref()
            .map(|t| t.name())
            .unwrap_or_default();
        self.emit(Event::Health(h, name));
    }

    fn run(mut self) {
        while !self.shutdown {
            self.poll_ctl();
            if self.shutdown {
                break;
            }
            self.poll_idle();
            match self.jobs.recv_timeout(SLICE) {
                Ok(job) => self.run_job(job),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        if let Some(mut t) = self.transport.take() {
            t.stop();
        }
    }

    /// Returns true if a Connect/Shutdown arrived (an in-flight call is then abandoned).
    fn poll_ctl(&mut self) -> bool {
        let mut hit = false;
        while let Ok(c) = self.ctl.try_recv() {
            hit = true;
            match c {
                Ctl::Shutdown => self.shutdown = true,
                Ctl::Connect(factory) => {
                    if let Some(mut t) = self.transport.take() {
                        t.stop();
                    }
                    self.late = None;
                    // Requests queued for the old session are not silently replayed on the new one.
                    while let Ok(job) = self.jobs.try_recv() {
                        self.refuse(job, "Abandoned by Reconnect before it was sent");
                    }
                    self.health = Health::Starting;
                    let mut t = factory();
                    let name = t.name();
                    self.emit(Event::Health(Health::Starting, name));
                    let started = t.start();
                    self.transport = Some(t);
                    match started {
                        Ok(()) => self.set_health(Health::Alive),
                        Err(reason) => self.set_health(Health::Missing(reason)),
                    }
                }
            }
        }
        hit
    }

    /// Between requests: forward stderr, attach a late reply to its timed-out
    /// record, surface stray lines (never dropped silently), notice an exit.
    fn poll_idle(&mut self) {
        if !matches!(self.health, Health::Alive | Health::Unresponsive { .. }) {
            return;
        }
        let Some(t) = self.transport.as_mut() else {
            return;
        };
        let idle_err = t.take_stderr();
        let got = t.recv(Duration::ZERO);
        if !idle_err.is_empty() {
            self.emit(Event::Stderr(idle_err));
        }
        match got {
            Recv::Line { stdout, stderr } => match self.late.take() {
                Some(mut rec) => {
                    // Attach to the timed-out record; the record stays a failure.
                    rec.stdout_raw = stdout.clone();
                    rec.stderr_raw.push_str(&stderr);
                    rec.response = serde_json::from_str(&stdout).ok();
                    self.emit(Event::Record(rec));
                }
                None => {
                    let rec = ActivityRecord::unsolicited(
                        uuid::Uuid::new_v4().to_string(),
                        &stdout,
                        &stderr,
                        SystemTime::now(),
                    );
                    self.emit(Event::Record(rec));
                }
            },
            Recv::Exit { code, stderr } => {
                if let Some(mut rec) = self.late.take() {
                    rec.stderr_raw.push_str(&stderr);
                    self.emit(Event::Record(rec));
                } else if !stderr.is_empty() {
                    self.emit(Event::Stderr(stderr.clone()));
                }
                self.set_health(Health::Exited { code, stderr });
            }
            Recv::Pending => {}
        }
    }

    fn new_record(&self, req: &Request) -> (ActivityRecord, String) {
        ActivityRecord::begin(uuid::Uuid::new_v4().to_string(), req, SystemTime::now())
    }

    fn finish(
        &self,
        ticket: Ticket,
        req: Request,
        rec: ActivityRecord,
        result: Result<Value, BackendError>,
    ) {
        let record_id = rec.id.clone();
        self.emit(Event::Record(rec));
        self.emit(Event::Done {
            ticket,
            request: req,
            record_id,
            result,
        });
    }

    fn refuse(&self, job: Job, why: &str) {
        let (mut rec, _) = self.new_record(&job.req);
        let e = rec.fail(
            codes::NOT_RUNNING,
            format!("Not sent: {why}"),
            format!("request not written to stdin\nreason: {why}"),
        );
        self.finish(job.ticket, job.req, rec, Err(e));
    }

    fn run_job(&mut self, job: Job) {
        if !self.health.alive() {
            let why = self.health.describe();
            self.refuse(job, &why);
            return;
        }
        let (mut rec, line) = self.new_record(&job.req);
        // Created before the call is sent (§5.1): the drawer shows it at once.
        self.emit(Event::Record(rec.clone()));

        let Some(t) = self.transport.as_mut() else {
            let e = rec.fail(
                codes::NOT_RUNNING,
                "Not sent: no transport".into(),
                String::new(),
            );
            self.finish(job.ticket, job.req, rec, Err(e));
            return;
        };
        // stderr written before this request belongs to no request.
        let before = t.take_stderr();
        let write = t.write_line(&line);
        if !before.is_empty() {
            self.emit(Event::Stderr(before));
        }
        if let Err(w) = write {
            let e = rec.fail(
                codes::EXITED,
                format!("Could not write {} to the backend", job.req.cmd()),
                w.clone(),
            );
            self.finish(job.ticket, job.req, rec, Err(e));
            self.set_health(Health::Exited {
                code: None,
                stderr: w,
            });
            return;
        }

        let deadline = job.req.deadline();
        let started = Instant::now();
        loop {
            if self.poll_ctl() {
                let e = rec.fail(
                    codes::EXITED,
                    format!(
                        "{} abandoned: backend was restarted before it replied",
                        job.req.cmd()
                    ),
                    "reply abandoned by Reconnect".into(),
                );
                self.finish(job.ticket, job.req, rec, Err(e));
                return;
            }
            let Some(t) = self.transport.as_mut() else {
                return;
            };
            match t.recv(SLICE) {
                Recv::Line { stdout, stderr } => {
                    let result = rec.finish_line(&stdout, &stderr, SystemTime::now());
                    self.finish(job.ticket, job.req, rec, result);
                    return;
                }
                Recv::Exit { code, stderr } => {
                    rec.stderr_raw.push_str(&stderr);
                    let code_s = code.map_or("unknown".to_owned(), |c| c.to_string());
                    let e = rec.fail(
                        codes::EXITED,
                        format!("Backend exited with code {code_s} during {}", job.req.cmd()),
                        format!("exit code: {code_s}\n--- stderr ---\n{stderr}"),
                    );
                    self.finish(job.ticket, job.req, rec, Err(e));
                    self.set_health(Health::Exited { code, stderr });
                    return;
                }
                Recv::Pending => {
                    if started.elapsed() >= deadline {
                        let e = rec.fail(
                            codes::TIMEOUT,
                            format!(
                                "No response to {} after {}",
                                job.req.cmd(),
                                fmt_duration(deadline)
                            ),
                            format!(
                                "request {} written to stdin; no stdout line within {} ms",
                                rec.id,
                                deadline.as_millis()
                            ),
                        );
                        self.late = Some(rec.clone());
                        let cmd = job.req.cmd().to_owned();
                        self.finish(job.ticket, job.req, rec, Err(e));
                        self.set_health(Health::Unresponsive {
                            cmd,
                            after: deadline,
                        });
                        return;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{FakeTransport, Scenario};
    use super::*;
    use crate::domain::state::AppState;

    fn collect_until_done(
        b: &Backend,
        ticket: Ticket,
    ) -> (Vec<Event>, Result<Value, BackendError>) {
        let mut seen = Vec::new();
        loop {
            match b.events.recv_timeout(Duration::from_secs(5)) {
                Ok(Event::Done {
                    ticket: t, result, ..
                }) if t == ticket => return (seen, result),
                Ok(e) => seen.push(e),
                Err(_) => panic!("no Done for ticket {ticket}"),
            }
        }
    }

    #[test]
    fn missing_backend_refuses_without_panicking() {
        let mut b = Backend::spawn(Box::new(|| {}));
        b.connect(Box::new(|| {
            Box::new(FakeTransport::new(
                Scenario::State(AppState::BackendMissing),
                0.0,
            ))
        }));
        let t = b.send(Request::Status);
        let (_, r) = collect_until_done(&b, t);
        assert_eq!(r.unwrap_err().code, codes::NOT_RUNNING);
    }

    #[test]
    fn status_round_trip_through_the_pump() {
        let mut b = Backend::spawn(Box::new(|| {}));
        b.connect(Box::new(|| {
            Box::new(FakeTransport::new(Scenario::State(AppState::NoDevice), 0.0))
        }));
        // Like the app: send only once the backend reports alive (Reconnect drops older queued jobs).
        while !matches!(
            b.events.recv_timeout(Duration::from_secs(5)),
            Ok(Event::Health(Health::Alive, _))
        ) {}
        let t = b.send(Request::Status);
        let (events, r) = collect_until_done(&b, t);
        let st = crate::domain::status::Status::from_value(&r.unwrap());
        assert_eq!(crate::domain::state::derive(&st), Some(AppState::NoDevice));
        // The record was emitted in flight first, then completed.
        let recs: Vec<_> = events
            .iter()
            .filter_map(|e| {
                if let Event::Record(r) = e {
                    Some(r.ok)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(recs.first(), Some(&None));
    }

    // ---- real child process, against examples/stub_backend.rs ----

    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn stub() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("debug")
            .join("examples")
            .join("stub_backend.exe")
    }

    /// Connect to the stub in `mode`; returns the backend once its health settles.
    fn process(mode: &str) -> (Backend, Health) {
        std::env::set_var("STUB_MODE", mode);
        let b = Backend::spawn(Box::new(|| {}));
        b.connect(Source::Process(Some(stub())).factory());
        loop {
            match b.events.recv_timeout(Duration::from_secs(10)) {
                Ok(Event::Health(Health::Starting, _)) => {}
                Ok(Event::Health(h, _)) => return (b, h),
                Ok(_) => {}
                Err(_) => panic!("no health"),
            }
        }
    }

    #[test]
    fn process_missing_binary_is_backend_missing() {
        let mut b = Backend::spawn(Box::new(|| {}));
        b.connect(Source::Process(Some(r"C:\nope\gogglesctl-backend.exe".into())).factory());
        let h = loop {
            if let Ok(Event::Health(h, _)) = b.events.recv_timeout(Duration::from_secs(5)) {
                if h != Health::Starting {
                    break h;
                }
            }
        };
        assert!(matches!(h, Health::Missing(_)), "{h:?}");
        let t = b.send(Request::Status);
        assert_eq!(
            collect_until_done(&b, t).1.unwrap_err().code,
            codes::NOT_RUNNING
        );
    }

    #[test]
    fn process_status_no_device() {
        let _g = SERIAL.lock();
        let (mut b, h) = process("no-device");
        assert_eq!(h, Health::Alive);
        let t = b.send(Request::Status);
        let (events, r) = collect_until_done(&b, t);
        let st = crate::domain::status::Status::from_value(&r.unwrap());
        assert_eq!(crate::domain::state::derive(&st), Some(AppState::NoDevice));
        // stderr from the call is attached to its record, verbatim.
        let last = events
            .iter()
            .rev()
            .find_map(|e| {
                if let Event::Record(r) = e {
                    Some(r.clone())
                } else {
                    None
                }
            })
            .unwrap();
        assert!(
            last.stderr_raw
                .contains("got request 1: {\"cmd\":\"status\"}"),
            "{:?}",
            last.stderr_raw
        );
        assert_eq!(last.request_raw, r#"{"cmd":"status"}"#);
    }

    #[test]
    fn process_malformed_line_is_bad_envelope() {
        let _g = SERIAL.lock();
        let (mut b, _) = process("garbage");
        let t = b.send(Request::Status);
        let e = collect_until_done(&b, t).1.unwrap_err();
        assert_eq!(e.code, codes::BAD_ENVELOPE);
        assert_eq!(e.raw, "this is not json");
    }

    #[test]
    fn process_exit_fails_in_flight_and_later_requests() {
        let _g = SERIAL.lock();
        let (mut b, _) = process("exit-after-1");
        let t = b.send(Request::Status);
        assert!(collect_until_done(&b, t).1.is_ok());
        // The exit is noticed between requests; the next request is refused, not hung.
        let mut exited = None;
        while let Ok(e) = b.events.recv_timeout(Duration::from_secs(5)) {
            if let Event::Health(h @ Health::Exited { .. }, _) = e {
                exited = Some(h);
                break;
            }
        }
        match exited {
            Some(Health::Exited { code, stderr }) => {
                assert_eq!(code, Some(3));
                assert!(stderr.contains("exiting on purpose") || stderr.is_empty());
            }
            other => panic!("expected exit, got {other:?}"),
        }
        let t = b.send(Request::Status);
        assert_eq!(
            collect_until_done(&b, t).1.unwrap_err().code,
            codes::NOT_RUNNING
        );
    }
}
