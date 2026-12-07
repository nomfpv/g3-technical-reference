# Brief: Goggles 3 Control — native Windows desktop application

**You are building the UI layer only.** A separate backend executable, written elsewhere, does every device interaction. Your application is a renderer and a controller for that backend. It never touches USB, ADB, the goggles, or any file on the device.

Read this document completely before writing code. Every requirement here is testable.

---

## 0. What this is, and what it is not

**Is:** a single native Windows executable, written entirely in Rust, that lets one person root a DJI Goggles 3, install a mod platform, and drop plugin files onto the device — while seeing exactly what each step did.

**Is not:**
- **Not a web application.** No HTML, no CSS, no JavaScript, no WebView, no embedded browser, no `tauri`, no `wry`, no `electron`, no `dioxus-web`. This is a hard requirement, not a preference.
- Not a device client. No USB, ADB, serial, or filesystem access to the goggles.
- Not a plugin authoring tool. It moves files the user already built.
- Not a wizard. It does not hide steps behind "Next".

**The product promise:** at any moment the user can answer *"what is happening, what just happened, and what did the device actually say"* without leaving the window — and every pixel that states a fact is drawn directly from a value that was received.

---

## 1. Stack

**Rust. `eframe` + `egui`. Nothing else renders.**

```toml
[dependencies]
eframe      = "0.32"          # native window, GPU renderer, no webview
egui        = "0.32"
egui_extras = "0.32"          # TableBuilder, syntax highlight, image loaders
serde       = { version = "1", features = ["derive"] }
serde_json  = "1"
tokio       = { version = "1", features = ["rt-multi-thread", "io-util", "process", "sync", "time"] }
anyhow      = "1"
```

Constraints:
- `eframe` with **`glow` or `wgpu`** renderer. No `web` feature. Do not enable `persistence` unless you want egui's own state save — we persist our own config.
- **No HTTP client crate.** This binary makes zero network calls.
- **No `tauri`, `wry`, `webview2`, `winit`-with-web, `wasm-bindgen`.** If a dependency pulls one in, remove the dependency.
- No asset loaded from a URL. Fonts and icons are `include_bytes!` at compile time.
- `#![deny(unsafe_code)]` unless the Win32 job-object call in §10.4 forces an exception — and then only in that one module, with a comment naming the API.

**Why egui, so you do not relitigate it:** immediate mode means the rendered frame is a pure function of application state. There is no retained view that can go stale, no diffing layer, no DOM. For an application whose entire value proposition is *"show the user exactly what happened"*, that property is the architecture, not a convenience. It also keeps the whole program in one language and one binary with no system component to install.

Read the egui docs and examples before writing UI code. Version-pinned API names matter: `corner_radius` replaced `rounding` in 0.31; `egui::Modal` exists from 0.31. **`cargo doc --open` is the authority — do not guess field names.**

---

## 2. The backend contract — frozen

The backend is a separate process, `gogglesctl-backend.exe`. Communication is **newline-delimited JSON**: one request object per line on its stdin, one response object per line on its stdout. stderr is free-form diagnostics: capture it, never parse it.

You may not add commands. You may not add fields. You may not rename fields. If you believe a field must change, stop and report it — the backend is being written in parallel against this exact document.

### Requests

```
{"cmd":"status"}
{"cmd":"mods.list"}
{"cmd":"mods.set","id":"doom","enabled":false}
{"cmd":"plugin.validate","path":"C:\\…\\mod_x.so"}
{"cmd":"plugin.install","path":"C:\\…\\mod_x.so","safe_mode_first":true}
{"cmd":"platform.install"}
{"cmd":"platform.uninstall"}
{"cmd":"safe.set","on":true}
{"cmd":"reboot"}
{"cmd":"logs.tail","n":200}
{"cmd":"snapshot","out":"C:\\…\\snap.png"}
```

### Response envelope

Exactly one of:

```json
{"ok":true,"data":{ … }}
{"ok":false,"error":{"code":"E_SOMETHING","msg":"one sentence","raw":"verbatim output"}}
```

`error.code` is stable and `SCREAMING_SNAKE`. `error.raw` is never omitted, never truncated.

### Payload shapes

**`status`**
```json
{
  "device":   {"present":true,"serial":"…","build":"…"},
  "session":  {"adb":true,"uid":0,"selinux":"enforcing","exec_probe":true},
  "platform": {"installed":true,"version":"v0.1.0",
               "bootcount_pending":false,"safe_mode":false}
}
```

**`mods.list`**
```json
[{"id":"doom","name":"Doom","enabled":true,
  "path":"/vendor/natartos/mods/mod_doom.so"}]
```

**`mods.set` / `platform.install` / `platform.uninstall` / `safe.set` / `reboot`** → `{}`

**`plugin.validate`** — always `ok:true`; validity is data
```json
{"valid":true,"id":"x","abi":"natartos",
 "exports":["natartos_mod_init"],"machine":"aarch64",
 "has_descriptor":true,"warnings":[]}
```
```json
{"valid":false,"reason_code":"E_PLUGIN_WRONG_ARCH",
 "reason":"ELF machine is x86_64, expected aarch64","warnings":[]}
```

**`plugin.install`**
```json
{"installed":true,"id":"x","loaded":true,
 "steps":["safe_on","validated","pushed","restarted","health_ok"]}
```

**`logs.tail`** → `[{"t":"2026-12-02T18:04:11Z","level":"info","msg":"…"}]`

**`snapshot`** → `{"path":"C:\\…\\snap.png"}`

### Transport rules

- One request in flight at a time. The protocol is not multiplexed.
- Every request carries a UI-side id and an elapsed measurement.
- **30 s** deadline for read-only commands, **180 s** for mutating. On expiry: `E_TIMEOUT` naming the pending command, and the backend marked unresponsive — do not kill it.
- Backend exit → every in-flight request fails with `E_BACKEND_EXITED` carrying the exit code and captured stderr.
- Never auto-respawn while an operation was in flight. Show the failure and offer an explicit **Reconnect** control.
- A malformed line produces a synthetic `E_BAD_ENVELOPE` record. Never panic, never drop the line silently.

---

## 3. Screens

One window. Five regions. **No modal dialogs except the confirmations in §9.2.**

```
┌──────────────────────────────────────────────────────────────┐
│  ● Goggles 3 · 29020 · ADB on · root ok        [Reconnect]   │ top panel, 48px
├────────────┬─────────────────────────────────────────────────┤
│  Overview  │                                                 │
│  Platform  │                                                 │
│  Plugins   │              central panel                      │
│  Activity  │                                                 │
│  Logs      │                                                 │
│  Tools     │                                                 │
│  Settings  │                                                 │
├────────────┴─────────────────────────────────────────────────┤
│  activity drawer — last 5 backend calls, expandable          │ bottom panel, 0/180px
└──────────────────────────────────────────────────────────────┘
```

Structure it as `TopBottomPanel::top` → `TopBottomPanel::bottom` → `SidePanel::left` → `CentralPanel`, in that order. Panels do not resize themselves; only the drawer collapses.

### 3.1 Status strip (always visible)

Six live cells, each tri-state: **ok / warn / unknown**. Never a guess, never a stale value.

| Cell | Source |
|---|---|
| Device | `status.device.present`, `serial` |
| Build | `status.device.build` |
| ADB | `status.session.adb` |
| Privilege | `uid` + `selinux` + `exec_probe` |
| Platform | `platform.installed` + `version` |
| Safe mode | `platform.safe_mode` |

**Clicking any cell opens the Activity entry that most recently established it**, with the raw request and response expanded. This is the single most important affordance in the application: every claim is one click from its evidence.

### 3.2 Overview

Three stacked cards:

1. **Device** — serial, build, ADB state, the single primary action for the current state.
2. **Platform** — installed version or "not installed", safe-mode state, the bootcount warning if set.
3. **Next step** — one sentence naming the single most useful action available now, derived from §6. Never more than one action.

### 3.3 Platform

`platform.install`, `platform.uninstall`, `safe.set`, version. Any install operation renders its `steps[]` as a named checklist with per-step state.

### 3.4 Plugins

- Table via `egui_extras::TableBuilder`: `name`, `id`, `enabled` (switch), `path`. Fixed 32 px rows.
- Toggling calls `mods.set`. The switch is **optimistic-void**: indeterminate immediately, settles only on response. On failure it snaps back and the row shows the error code inline.
- **Drop zone** across the top of the central panel. Accepts `.so` files and folders via `ctx.input(|i| &i.raw.dropped_files)`. On drop:
  1. `plugin.validate` per file, sequentially.
  2. Render a review list: filename, verdict, `id`, `machine`, `exports`, `has_descriptor`, warnings.
  3. Invalid entries show their reason and are excluded — not silently dropped.
  4. Install is a separate explicit action per file. Never automatic on drop.
- A new mod appears in the table only once `mods.list` confirms it. Never insert optimistically.

### 3.5 Activity

Every backend call, newest first, in a `TableBuilder`:

| time | cmd | ok | ms | code |

Expanding a row opens three panes side by side: **request JSON** / **response JSON** / **raw stdout + stderr**. Monospace, pretty-printed, selectable (`TextEdit::multiline` read-only), copy button per pane.

In-flight calls appear immediately with a live elapsed counter. **There is no state in which the app is busy and this list is empty.**

### 3.6 Logs

`logs.tail`, virtualised with `ScrollArea::vertical().show_rows(...)` — not a plain scroll. Level chips colour-coded. Auto-follow toggle; pause on manual scroll with a **jump to live** affordance. Copy-all and export-to-file.

### 3.7 Tools

`snapshot` (write PNG, then display it inline via `egui_extras` image loader, plus reveal-in-Explorer), `reboot`, stream start/stop, key injection. **Each tool shows its exact command and the raw response inline.** Tools are never fire-and-forget.

### 3.8 Settings

This is the "customizable" requirement, and it is real, not decorative:

- **Accent colour** — picker, applied to `Visuals` live.
- **Density** — `Compact` / `Comfortable`, changing row height (28/32) and item spacing.
- **Monospace size** — 11–15 px, for Activity and Logs panes.
- **Drawer default** — open or collapsed at start.
- **Backend path** — override for `gogglesctl-backend.exe`.

Persist to `%APPDATA%\goggles-ui\config.json`. Load on start; **a corrupt config must fall back to defaults, not fail to launch.**

---

## 4. Visual design

The application must not look like default egui. Default egui looks like a debug overlay. This is the specification that fixes it.

### 4.1 Palette

Define once as constants, apply via `Visuals`.

```rust
bg            #0B0D10
surface       #14181D
surface_raise #1B2027
border        #262D36
border_strong #37404C

text          #E6EAF0
text_dim      #8B95A5
text_faint    #5B6575

accent        #4C8DFF   // default; user-overridable
success       #2FBF71
warn          #F2A93B
danger        #E5484D
idle          #5B6575

step_pending  #37404C
step_active   accent
step_done     #2FBF71
step_failed   #E5484D
```

Map into `Visuals`:
- `visuals.panel_fill = bg`
- `visuals.window_fill = surface`
- `visuals.faint_bg_color = surface_raise`
- `visuals.extreme_bg_color = #05070A` (for code panes)
- `visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border)`
- `visuals.widgets.inactive.bg_fill = surface_raise`, `.bg_stroke = Stroke::new(1.0, border)`
- `visuals.widgets.hovered.bg_fill = #232A33`, `.bg_stroke = Stroke::new(1.0, border_strong)`
- `visuals.widgets.active.bg_fill = #2A323D`
- `visuals.selection.bg_fill = accent.gamma_multiply(0.35)`, `.stroke = Stroke::new(1.0, accent)`
- `visuals.window_shadow = Shadow::NONE` except the modal

### 4.2 Type

Bundle two fonts with `include_bytes!` and install via `FontDefinitions`. **Do not ship with egui's default fonts.**

- **UI:** Inter (variable or regular + medium). Fall back to `Segoe UI Variable` if Inter is unavailable — but prefer bundling so the look does not vary by machine.
- **Mono:** JetBrains Mono or Cascadia Code.

Scale, in egui points: `11.0`, `12.0`, `13.0`, `15.0`, `20.0`, `28.0`.
Body is `13.0`. **UI text never exceeds `15.0`.** Headings get weight, not size — use colour and weight to rank, not scale.

### 4.3 Space and shape

- `spacing.item_spacing = vec2(8.0, 8.0)`
- `spacing.button_padding = vec2(10.0, 5.0)`
- `spacing.interact_size.y = 24.0`
- Allowed padding steps: `4, 8, 12, 16, 24, 32, 48`. No arbitrary values.
- `corner_radius`: `4` for controls, `8` for cards, `0` for table cells.
- Borders are always `1.0`. Never `2.0`.
- Row heights: **32 px** in tables, **28 px** in the activity drawer. Set on the `TableBuilder`, not globally.

### 4.4 Layout rules

- The left rail is 200 px, fixed, never scrolls, never resizes.
- The status strip is 48 px, fixed.
- Only the central panel scrolls.
- Default window `1100×760`, minimum `880×620`. Set on `NativeOptions.viewport`.
- No nested scroll areas. One scroll container per pane.
- Never centre-align text in tables. Left-align names, right-align durations.

### 4.5 Motion

Not available in the same way as retained UI, and that is fine:

- **Animate nothing but the drawer open/close** and the indeterminate progress indicator. Use `ctx.animate_bool_with_time` at `0.15`.
- No entrance animations, no hover scaling, no fade-ins.
- An indeterminate bar is an indeterminate bar. **Never animate a fake percentage.**

### 4.6 Custom widgets to build

Each as a small `fn ui(&mut self, ui: &mut Ui)` in `src/ui/widgets/`:

- `status_cell(ui, label, value: Tri)` — pill, dot + text, tri-state colouring, `on_hover_text` naming the command that would establish the value.
- `primary_action(ui, label, enabled, reason)` — full-width button; when disabled, the reason is the hover text.
- `step_list(ui, steps: &[Step])` — glyph per state, elapsed timer on the active step.
- `code_pane(ui, title, text)` — monospace, `extreme_bg_color`, read-only `TextEdit`, copy button in the header.
- `mod_row(ui, …)` — the plugin table row with the optimistic-void switch.
- `confirm_modal(...)` — see §9.2.

---

## 5. Transparency model

This is the reason the application exists. Implement it literally.

### 5.1 ActivityRecord

Created **before** the call is sent, completed after:

```rust
struct ActivityRecord {
    id: String,            // uuid v4
    t_start: SystemTime,
    t_end: Option<SystemTime>,
    cmd: String,
    request: serde_json::Value,   // exact bytes sent, parsed
    response: Option<serde_json::Value>,
    ok: Option<bool>,             // None while in flight
    error_code: Option<String>,
    stdout_raw: String,           // verbatim
    stderr_raw: String,           // verbatim
}
```

`None` means in flight. It is rendered as in flight, with a live counter. It is never rendered as success, failure, or blank.

### 5.2 Operations

`plugin.install` and `platform.install` render as an **Operation**: a checklist derived from the response's `steps[]`.

- Steps render `pending` immediately.
- They settle in order as the response arrives.
- **If the backend reports no progress, invent none.** An incomplete step is `active` with an elapsed timer, never a fraction.
- A failed step stops the list; later steps stay `pending`, not `failed` — they did not run.

### 5.3 Honesty rules

Engineering requirements, not tone guidance:

- **Never render a value you have not received.** `unknown` is a first-class state: dimmed `—`, hover text naming the command that would establish it.
- **Never draw a determinate progress bar** for work whose progress you were not given.
- **Never settle an optimistic update.** Optimistic rendering is allowed only for the *pending* state.
- **Every failure is one interaction from its raw text.**
- **The status strip is never more confident than the last successful response.** One missed poll cycle and every cell degrades to `unknown`.

### 5.4 Polling

`status` on mount, then every 5 s while focused, paused when unfocused (`ctx.input(|i| i.focused)`). Any successful mutating call forces an immediate refresh. A poll never runs concurrently with an in-flight mutating call — queue it.

Use a dedicated tokio task driving the backend process and posting results into the app over a channel. **The render loop never blocks on I/O.** `ctx.request_repaint()` when a result arrives.

---

## 6. State machine

Exactly one state, derived from `status` alone. No parallel booleans.

| # | State | Condition | Primary action |
|---|---|---|---|
| 0 | `backend-missing` | sidecar not found / exited | Reconnect |
| 1 | `no-device` | `device.present == false` | Rescan |
| 2 | `no-adb` | present && `!session.adb` | Enable ADB |
| 3 | `no-privilege` | adb && (`uid != 0` \|\| `!exec_probe`) | Re-verify |
| 4 | `no-platform` | privilege ok && `!platform.installed` | Install platform |
| 5 | `bootcount-pending` | `platform.bootcount_pending` | Acknowledge |
| 6 | `ready` | all above satisfied | Add plugins |

Rules:
- Exactly one primary action at a time, in the Overview "Next step" card and nowhere else.
- States 0–5 disable mutating controls **with a reason in the hover text** — never a grey mystery.
- `bootcount-pending` outranks everything except `backend-missing`.
- The layout does not change between states. Only cell content and the primary action change.

---

## 7. Error presentation

| Tier | Where | Contains |
|---|---|---|
| **Inline** | on the control that failed | code chip + `msg` |
| **Drawer** | activity drawer | the record, in flight or complete |
| **Detail** | expand the record | request / response / raw streams |

Rules:
- Codes are monospace chips, always selectable.
- `msg` renders as received: never reworded, never prefixed with "Error:".
- `raw` is **visible by default** in the detail pane when the call failed. Not behind a second click.
- No toast, no snackbar. Failures live where the thing that failed lives.

---

## 8. Copy rules

- No marketing language. No exclamation marks. No "Oops".
- Sentence case for buttons and labels: `Enable ADB`, `Install platform`, `Add plugins`.
- A button says what it sends. `Install platform` sends `platform.install`.
- Units always shown. Under 1000 ms show `ms`, above show `1.4 s`.
- Empty states are one sentence naming the action that fills them.
- No emoji. No icon-only control without a hover text.

---

## 9. Safety

### 9.1 Boot-count banner

When `status.platform.bootcount_pending` is true, a full-width strip directly beneath the status strip, `danger` at low alpha:

> **The last boot did not complete.** The device fell back to stock. A plugin installed on the previous run is the likely cause. Review the logs before installing anything else.

One **Acknowledge** button clears it locally and unlocks mutation **for this session only**. It does not touch the device and is never persisted.

### 9.2 Destructive confirmations

`platform.uninstall`, `reboot`, and `plugin.install` over an existing id require `egui::Modal`:

- Title states the exact consequence in one sentence.
- Body lists what changes, as device paths or a plain statement.
- Confirmation requires **typing the mod id or the word `uninstall`**. A checkbox is insufficient.
- Confirm button is `danger` and reads the verb: `Uninstall platform`.
- `Esc` cancels. The modal is the only place a shadow is drawn.

### 9.3 The `/system` rule

The application must contain no control, command, or path that could write to `/system`, remount a partition, or address a block device. **Not disabled — absent.** If you find yourself adding one, the feature does not exist.

Upstream states plainly: dm-verity mode 2 bricks this device and no recovery exists.

---

## 10. Engineering

### 10.1 Module layout

```
src/
  main.rs              eframe::run_native, NativeOptions, viewport
  app.rs               the App: state, update(), panel composition
  backend/
    mod.rs             Backend: spawn, channel pump, request queue
    protocol.rs        request builders, envelope parse, ActivityRecord
    transport.rs       child process, JSON lines, deadlines, kill tree
  domain/
    status.rs          Status, Session, Platform — typed
    mods.rs            ModEntry
    plugin.rs          ValidateReport, InstallReport
    state.rs           the §6 state machine — a pure fn of Status
  ui/
    theme.rs           §4 palette, Visuals, FontDefinitions
    widgets/
      status_cell.rs  primary_action.rs  step_list.rs
      code_pane.rs    mod_row.rs         confirm_modal.rs
    panels/
      top.rs  drawer.rs  overview.rs  platform.rs
      plugins.rs  activity.rs  logs.rs  tools.rs  settings.rs
  config.rs            %APPDATA% config load/save with fallback
```

### 10.2 Purity

- `backend/protocol.rs` has **no egui and no tokio** in its types. It converts bytes to `ActivityRecord` and back. Fully unit-testable.
- `domain/state.rs` is `fn derive(status: &Status) -> AppState` — a pure function. Table-driven tests for all seven states.
- `ui/` never parses JSON. It reads typed values only. A missing field becomes `None` at the boundary, never `unwrap()`.

### 10.3 Never panic on input

- No `unwrap()`, `expect()`, or indexing on anything derived from the backend, a file, or a path in `ui/` or `domain/`. `unwrap` is acceptable only in tests and on `include_bytes!`.
- A corrupt config, a malformed line, a missing field, and a killed backend are all renderable states, not crashes.

### 10.4 Process handling

- Spawn with `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`. No console flash.
- Register a Windows job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` so the backend cannot outlive the UI, including on crash.
- On window close, close stdin, then wait up to 2 s, then terminate the job.
- The child is owned by a tokio task. The UI communicates with it only through channels.

### 10.5 Persistence

`%APPDATA%\goggles-ui\config.json`. Load failure → defaults, plus one non-blocking notice in the drawer. Never a launch failure.

---

## 11. Acceptance criteria

Each is a test. Ship nothing that fails one.

1. `cargo tree` contains no `tauri`, `wry`, `webview2`, `wasm-bindgen`, `reqwest`, `ureq`, or any crate that opens a socket.
2. With the backend binary absent, the app launches, renders the full layout, shows `backend-missing`, and disables every mutating control with a reason. No panic, no blank window.
3. With a stub backend replying to `status` with `present:false`, the app reaches `no-device` and shows no error styling.
4. `domain::state::derive` has a test per row of the §6 table, including that `bootcount-pending` outranks `no-platform`.
5. `backend::protocol` round-trips a request to bytes and an envelope from bytes with no egui or tokio types in the signature.
6. A `plugin.validate` response with `valid:false` renders an inline rejection with `reason_code` visible and the file excluded from the install list.
7. A `plugin.install` whose `steps[]` stops at `pushed` renders `safe_on`/`validated`/`pushed` done, the next `failed`, the rest `pending` — never `failed`.
8. A backend that never replies produces an `E_TIMEOUT` record at 30 s / 180 s with a live elapsed counter visible throughout.
9. Every Activity row, expanded, shows request and response JSON byte-identical to what crossed the pipe.
10. With `bootcount_pending: true`, no mutating command can be dispatched — not by mouse, not by keyboard.
11. A corrupt `config.json` still launches with defaults.
12. The window is fully usable at 880×620 with no clipped controls and no nested scrollbars.
13. The binary is a single file with no runtime dependency beyond the Windows system libraries (`readoutbin /dependents` shows no WebView2, no Edge, no .NET).

---

## 12. Build order

Each step ends in something runnable.

1. **Shell** — `eframe` window at 1100×760, the five-region layout, §4 theme and fonts, all-seven-states dev switcher, a fake in-process backend replaying fixtures. No real process yet.
2. **Transport** — process spawn, JSON lines, `ActivityRecord`, channel pump, Activity drawer and Activity panel.
3. **Status** — polling, `domain::state::derive`, status strip with click-to-evidence, Overview with the single primary action.
4. **Plugins** — `mods.list`, `mods.set` with optimistic-void switching, drop zone, `plugin.validate` review list.
5. **Install** — `plugin.install` as an Operation with step rendering, then `platform.install` / `platform.uninstall` with the §9.2 modal.
6. **Logs, Tools, Settings.**

Do not start step *n+1* before step *n* passes its acceptance criteria. Report what you built, what you skipped, and which criteria now pass.

---

## 13. What not to do

- Do not add a command, rename a field, or change a code.
- Do not introduce a webview, a browser, HTML, CSS, or JavaScript. Not for styling, not for a "simple" panel, not for an embedded help page.
- Do not parse `error.raw` to decide anything.
- Do not retry automatically.
- Do not fall back to a different mechanism on failure.
- Do not hide a step behind a wizard.
- Do not draw a percentage you were not given.
- Do not render `unknown` as a failure.
- Do not style the app by leaving `Visuals` at their defaults.
- Do not build a plugin editor, a mod authoring tool, an ABI browser, or a device explorer.
- Do not touch USB, ADB, or the device.
