# g3workbench — module map

## 1. Three crates

| Crate | Language / edition | Binary name | Purpose |
|---|---|---|---|
| `goggles-ui` (`reference/goggles-ui`) | Rust, 2021 | `goggles-ui` (from package name; `main.rs` sets window title "Goggles 3 Control") | Native egui/eframe window that spawns the backend, drives it one request at a time, and renders its replies (`goggles-ui/Cargo.toml`, `src/main.rs`). |
| `gogglesctl-backend` (`reference/goggles-backend`) | Rust, 2024 | `gogglesctl-backend` (`default-run`, `[[package]] name`) | JSON-Lines stdin/stdout server: parses commands, runs `toolya.exe` for device work, answers with one envelope per request (`Cargo.toml`, `src/main.rs`, `src/wire.rs`). |
| `g3ctl` workspace (`reference/transport-baseline`) | Rust, 2021, resolver 2 | `g3ctl` (bin target of `g3-cli`) | Separate, dependency-free protocol stack for talking to a rooted Goggles 3 directly: four member crates `g3-usb`, `g3-duml`, `g3-dcs`, `g3-cli` (`g3ctl/Cargo.toml`, `crates/g3-cli/Cargo.toml`). |

The `g3ctl` workspace is not referenced by either goggle crate; no `Cargo.toml` above lists it as a dependency (UNKNOWN whether a packaging step later links them).

## 2. goggles-ui

- `src/main.rs` — owns process startup: `#![deny(unsafe_code)]`, module declarations, `eframe::run_native` → `app::App::new`. Must not do device or JSON work.
- `src/app.rs` — owns all UI state, the route table, the event pump (`pump`), the dispatch gate call, and panel composition; "the frame is a pure function of this state; nothing rendered is cached." Must not block on I/O or write to the child directly.
- `src/config.rs` — owns the persisted `Saved` struct (backend path, platform dir, accent, mono size, compact, drawer). No doc comment; must not perform I/O on the render thread (UNKNOWN whether it does).
- `src/control_state.rs` — owns `Confirmation` (typed confirm), `Operation` (step list, success, rollback), `Controls` (mods, validations, logs, paths). No doc comment; must not send requests itself.
- `src/domain/mod.rs` — index only; states the rule that JSON becomes typed values once, at the boundary, and a bad field becomes `None`, never a panic.
- `src/domain/state.rs` — owns `AppState` (7 states), `derive_session`, `Mutation`, `PrimaryAction`, and `gate`: "One state, derived from `status` alone. Pure functions only." Must not hold device data.
- `src/domain/status.rs` — owns the typed `Status`/`Device`/`Session`/`Platform` mirror of the `status` payload; every field optional, absent means unknown.
- `src/domain/control.rs` — owns the deserialisable mods / validation / log record types. No doc comment.
- `src/backend/mod.rs` — owns the worker thread, the FIFO of requests ("one in flight at a time"), deadlines, `Health`, and the event channel. Must not run on the render thread.
- `src/backend/transport.rs` — owns `Recv` and the `Transport` trait plus the real child-process transport (stdin/stdout pipes). Blocking by design; must never be touched by the UI thread.
- `src/backend/protocol.rs` — owns the frozen `Request` set, `ActivityRecord`, and `DEADLINE_READ` / `DEADLINE_MUTATING`: "No egui, no threads, no I/O."
- `src/backend/job.rs` — owns the Windows job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; "the only module allowed `unsafe`" in the crate.
- `src/backend/fake.rs` — owns the in-process fake backend replaying recorded envelopes in the same wire format; must not diverge from that format.
- `src/ui/mod.rs` — index only (`panels`, `theme`, `widgets`).
- `src/ui/theme.rs` — owns palette, bundled fonts, spacing, radii; "Default egui visuals are never shipped."
- `src/ui/panels/mod.rs` — index only.
- `src/ui/panels/top.rs` — owns the status strip and the boot-count banner; missing fields render unknown.
- `src/ui/panels/rail.rs` — owns the 200 px fixed left rail (routes, source, fake scenarios); never scrolls.
- `src/ui/panels/central.rs` — owns the single scrolling central region and route selection into `overview` / `activity`.
- `src/ui/panels/overview.rs` — owns the "next step leads" overview and the primary action.
- `src/ui/panels/setup.rs` — owns the setup sequence and per-state headers.
- `src/ui/panels/controls.rs` — owns the connected control panels; "All device work goes through the backend transport."
- `src/ui/panels/activity.rs` — owns the activity table (request/response/raw streams) and the stderr view.
- `src/ui/panels/drawer.rs` — owns the last-five-calls drawer, the only animated element besides an indeterminate indicator.
- `src/ui/widgets/mod.rs` — owns the hand-built widgets and shared atoms (dots, galleys, tone, cards, kv).
- `src/ui/widgets/code_pane.rs` — owns the read-only selectable monospace pane; each pane is its own single scroll container.
- `src/ui/widgets/primary_action.rs` — owns the single primary button; disabled state must carry its reason as hover text.
- `src/ui/widgets/status_cell.rs` — owns one tri-state status cell (ok / neutral / warn) and its click-through to evidence.

## 3. goggles-backend

- `src/main.rs` — owns argument parsing (`--toolya`, `--plan`, `--version`), the `current_thread` tokio runtime, `--toolya` defaulting to `toolya.exe` beside the exe, and the call into `wire::serve` over real stdin/stdout.
- `src/lib.rs` — index only: `dispatch`, `error`, `package`, `probe`, `protocol`, `state`, `tool`, `wire`.
- `src/wire.rs` — owns the transport loop: read one line, parse, accept, spawn, then drain tasks **in input order** and write each envelope whole (`encode_response`), flushing per reply; also `report_io_failure` (diagnostics on stderr only).
- `src/dispatch.rs` — owns the request router, `Config`, `Backend`, `Accepted`, the transaction step/rollback bookkeeping, the `tool_lock` (toolya takes the USB interface exclusively), the panic site, and `confirmation`. No doc comment.
- `src/protocol.rs` — owns `Request` (`tag = "cmd"`, `deny_unknown_fields`), `Envelope`, `Status`, `Mod`, `Observation`, `valid_id` / `valid_hash`.
- `src/state.rs` — owns the cached `Status` and the single-operation slot: `reserve` refuses a second mutation while one is live, and `Operation`'s `Drop` releases it.
- `src/error.rs` — owns `ErrorCode` (explicit wire spellings, independent of Rust names), `WireError` (`code`, `msg`, `raw`, `output`, optional `steps` / `rollback`), `Rollback`.
- `src/tool.rs` — owns `Tool` trait, `ToolyaProcess`, `argv` (`backend-v1 <cmd> … --no-telemetry`), `READ_DEADLINE` (30 s) / `MUTATE_DEADLINE` (180 s), output capture, and the job object that kills toolya with the backend.
- `src/probe.rs` — owns in-process ELF inspection: `ByteReader`/`FsReader` (symlink-resolving, regular-file-only), `descriptor`, `fallback_id`, `sha256`, `validate`, `report`. No device access.
- `src/package.rs` — owns the offline platform package: `Stage` (unique temp dir), `allowed_remote` (the `/vendor/natartos/` containment rule), `prepare` (manifest schema 1, canonicalised under root).

## 4. g3ctl

- `crates/g3-duml` — owns DUML V1 frame encode/decode with bounded length, CRC-8 header and CRC-16 body, and the seed/length data in `FrameSpec` (`VERIFIED_V1` vs public `PUBLIC_V1`). Explicitly does not own the command-set allowlist, sequence allocation, retransmission or encryption.
- `crates/g3-dcs` — owns the DCS file-transfer rules: `fragment`, `push`, `pull`, `staging`, `md5`. Both state machines are pure — "they never touch USB and never read a clock"; `opcode::role` returns `Unsupported` rather than guessing the `vb?` tokens.
- `crates/g3-usb` — owns device identity/bounds (`target`), the DUSS descriptor model and command-role selection (`descriptor`), bounded bulk-frame checks (`bulk`), and the `usb.bind`/`bulk.open`/`bulk.exchange` seam with a fail-closed `Unavailable` backend (`transport`). The one crate where `unsafe` will be needed; currently contains none.
- `crates/g3-cli` — owns the `g3ctl` binary and its subcommands (`devices`, `doctor`, `push`, `pull`, `exec`) plus `--dry-run`; returns a typed error naming the gap instead of sending a speculative frame, and never writes a partial file.

## 5. Data flow

1. `goggles-ui` `main` builds `eframe::NativeOptions` and calls `app::App::new` (`src/main.rs`).
2. `App::new` → `reconnect()` → `backend.connect(self.source.factory())` (`src/app.rs`).
3. `Backend::connect` sends `Ctl::Connect(factory)` to the worker thread, which owns the transport (`src/backend/mod.rs`).
4. The worker starts the child, assigns it to the kill-on-close job object, and emits `Event::Health` (`src/backend/transport.rs`, `src/backend/job.rs`).
5. `App::pump` sees health go alive and calls `refresh_status`, which sends `Request::Status` via `Backend::send`, records the ticket in `pending` as `Purpose::Status` (`src/app.rs`).
6. The worker serialises the request to one line, writes it to the child's stdin, and starts the request's deadline watchdog (`src/backend/mod.rs`).
7. Backend `wire::serve` reads that line, parses it, and calls `Backend::accept`, which reserves the operation slot only when the request mutates (`src/wire.rs`, `src/dispatch.rs`).
8. The accepted request is spawned; `dispatch::execute` produces one `Envelope`, calling `Tool::run` under `tool_lock` for any device work (`src/dispatch.rs`, `src/tool.rs`).
9. `wire::serve` awaits tasks in input order and writes exactly one flushed response line per request (`src/wire.rs`).
10. The worker's `recv` returns the stdout line, which is folded into an `ActivityRecord`, emitted as `Event::Record`, then `Event::Done` with the ticket (`src/backend/mod.rs`).
11. `App::pump` stores the record and resolves the ticket: `Purpose::Status` → `Status::from_value` into a `StatusSnap`; `Purpose::Control` → `control_result` (`src/app.rs`).
12. A mutation's reply clears `busy`, drops the cached status, and re-issues `refresh_status`, so the next `status` reflects the new reality (`src/app.rs`).
13. The frame renders from that state: `derive_session` / `gate` over `Status`, then the panels (`src/domain/state.rs`, `src/ui/panels/`).

## 6. Boundaries

- One request in flight; a passed deadline does not kill the backend and stops all further sends until Reconnect, so a late reply can never be read as the next answer — `goggles-ui/src/backend/mod.rs` (`Health::Unresponsive`).
- A second concurrent mutation is refused, not queued — `goggles-backend/src/state.rs` (`State::reserve`, reached from `dispatch.rs::accept`).
- `confirm` is compared exactly, case-sensitively, before any subprocess for that request — `goggles-backend/src/dispatch.rs` (`confirmation`).
- The backend cannot outlive the UI and toolya cannot outlive the backend (job objects) — `goggles-ui/src/backend/job.rs`, `goggles-backend/src/tool.rs`.
