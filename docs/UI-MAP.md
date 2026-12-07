# UI-MAP — goggles-ui `src/ui/` + `src/app.rs`

Source of truth: `reference/goggles-ui/src/`. Line numbers are to that tree.

**Verified 2026-12-06** by reading the files and grepping the symbols named below. Every claim
carries a file:line that was observed in this tree; **SPECIFIED** means the code was read and does
what the row says, **UNKNOWN** means the claim is a judgement (paint order, "most-used") that a
static read cannot settle. Line numbers in the previous revision of this document were stale by
+4 to +29 in several places — they were remeasured here, not adjusted.

Grading rule for this file: a row that names behaviour carries the line that implements it. A row
with no line is UNKNOWN and is marked so.

## 1. Theme constants (`src/ui/theme.rs`)

All are `pub const`; colours as written (`Color32::from_rgb(...)`). Values SPECIFIED at the line
given. The "verified use" column names one call site that was read — it is *a* use, not a census.

| Name | Value | Line | Verified use |
|---|---|---|---|
| `BG` | `0x0B, 0x0D, 0x10` | 11 | `widgets/mod.rs:70` (untoned chip fill), `theme.rs:146` `v.panel_fill` |
| `SURFACE` | `0x14, 0x18, 0x1D` | 12 | `widgets/mod.rs:98` card fill, `top.rs:136` strip frame |
| `SURFACE_RAISE` | `0x1B, 0x20, 0x27` | 13 | `rail.rs:30` selected row, `widgets/mod.rs:168` selected tab |
| `BORDER` | `0x26, 0x2D, 0x36` | 14 | `status_cell.rs:64` cell vline, `activity.rs:146` table frame |
| `BORDER_STRONG` | `0x37, 0x40, 0x4C` | 15 | `widgets/mod.rs:70` chip stroke, `overview.rs:287` next-step card |
| `HOVER` | `0x23, 0x2A, 0x33` | 16 | `rail.rs:37`, `drawer.rs:46`, `status_cell.rs:59` |
| `PRESSED` | `0x2A, 0x32, 0x3D` | 17 | `theme.rs:185-186` only (`w.active`); no panel reads it |
| `CODE_BG` | `0x05, 0x07, 0x0A` | 18 | `code_pane.rs:48` |
| `TEXT` | `0xE6, 0xEA, 0xF0` | 20 | `top.rs:170` brand galley, `widgets/mod.rs:114` card title |
| `TEXT_DIM` | `0x8B, 0x95, 0xA5` | 21 | `widgets/mod.rs:70`, `drawer.rs:55` |
| `TEXT_FAINT` | `0x5B, 0x65, 0x75` | 22 | `status_cell.rs:76` cell label, `activity.rs:195` row time |
| `ACCENT_DEFAULT` | `0x4C, 0x8D, 0xFF` | 24 | `theme.rs:134` `Theme::default().accent` |
| `SUCCESS` | `0x2F, 0xBF, 0x71` | 25 | `controls.rs:81` "Completed", `:111` step "Done" |
| `WARN` | `0xF2, 0xA9, 0x3B` | 26 | `controls.rs:297` validation warning, `:446` log level `warn` |
| `DANGER` | `0xE5, 0x48, 0x4D` | 27 | `top.rs:252` banner tint, `drawer.rs:120` failed row, `controls.rs:445` log level `error` |
| `IDLE` | `0x5B, 0x65, 0x75` | 28 | `widgets/mod.rs:32` `Tone::Idle` only |
| `STEP_PENDING` | `= BORDER_STRONG` | 31 | `setup.rs:217` |
| `STEP_DONE` | `= SUCCESS` | 33 | `setup.rs:215` |
| `STEP_FAILED` | `= DANGER` | 35 | none — `#[allow(dead_code)]` |
| `FS_11` | `11.0` | 38 | `status_cell.rs:76`, `code_pane.rs:29` subtitle, `overview.rs:291` "NEXT STEP" |
| `FS_12` | `12.0` | 39 | `rail.rs` labels, `activity.rs:194` row time, `code_pane.rs:23` title |
| `FS_13` | `13.0` | 40 | `widgets/mod.rs:111` card title, `top.rs:163` brand |
| `FS_15` | `15.0` | 41 | `central.rs:58` heading, `overview.rs:309` next-step text |
| `S1` | `4.0` | 44 | `widgets/mod.rs:117` card title gap, `status_cell.rs:73` |
| `S2` | `8.0` | 45 | `activity.rs:51`, `widgets/mod.rs:174` underline inset |
| `S3` | `12.0` | 46 | `status_cell.rs:67` text offset, `top.rs:213` reconnect inset |
| `S4` | `16.0` | 47 | `top.rs:156` brand dot, `:169` text |
| `S6` | `24.0` | 48 | `central.rs:31` width clamp, `setup.rs:199` step dot |
| `R_CONTROL` | `4` | 50 | `widgets/mod.rs:75` chip, `primary_action.rs:14` |
| `R_CARD` | `8` | 51 | `widgets/mod.rs:100` card_frame, `theme.rs:149` window radius |
| `STRIP_H` | `48.0` | 53 | `top.rs:134` `exact_height` |
| `RAIL_W` | `200.0` | 54 | `rail.rs` `exact_width`; `top.rs:143-147` brand width at ≥ 1000 px |
| `ROW` | `32.0` | 55 | `primary_action.rs:15` min height, `activity.rs:185` rows |
| `ROW_DRAWER` | `28.0` | 56 | `drawer.rs:30`, `:43`, `:167` |
| `DRAWER_H` | `180.0` | 57 | `drawer.rs:31` open-height cap |

`STEP_PENDING`/`STEP_DONE` still carry `#[allow(dead_code)]` (theme.rs:30, `:32`) although
`setup.rs:215-217` uses both — the attribute is stale, not a usage claim.

Public functions: `medium(size)` 62, `semibold(size)` 65, `regular(size)` 68, `mono(size)` 71 →
`FontId`; `tint(c, alpha)` 76 → `Color32` (`alpha * 255` unmultiplied); `install_fonts(ctx)` 83
(bundled Inter + Cascadia Mono, `theme.rs:83-124`); `apply(ctx, theme)` 141.
`Theme { accent: Color32, mono_size: f32 }` 127; `Default` 132 = `ACCENT_DEFAULT`, `FS_12`.

## 2. Widgets

`widgets/mod.rs`
- `pub enum Tone { Ok, Warn, Bad, Active, Idle, Unknown }` 16-23; `Tone::color(self, accent)` 26-35 → `SUCCESS/WARN/DANGER/accent/IDLE/TEXT_FAINT`.
- `paint_dot(ui, center, tone, accent)` 38-48 — filled `r=4.0`; `Tone::Unknown` draws a hollow `r=3.5` `TEXT_FAINT` stroke instead.
- `dot(ui, tone, accent)` 50-55 — 10×10 `Sense::hover()` area, `paint_dot` at its centre.
- `galley_trunc(ui, text, font, color, max_w)` 57-62 — single-line `LayoutJob`, `truncate_at_width(max_w.max(1.0))`.
- `chip(ui, text, tone, accent)` 64-89 — mono `FS_11`, selectable, radius `R_CONTROL`, margin `Margin::symmetric(6, 2)`. **Correction:** the toned branch is `Some(t) if t != Tone::Unknown && t != Tone::Idle` (66); `Idle` and `Unknown` chips fall to `TEXT_DIM`-on-`BG` with a `BORDER_STRONG` stroke (70), so a "neutral" chip is textually identical to an untoned one.
- `unknown(ui, cmd)` 91-94 — `"—"` in `TEXT_FAINT`, hover `Unknown. Established by {cmd}`.
- `card_frame()` 96-102 — `SURFACE`, 1px `BORDER`, radius `R_CARD`, margin 16.
- `card(ui, title, add)` 105-118 — `card_frame`, `set_width(available_width)`, `semibold(FS_13)` `TEXT` title, `S1` gap.
- `kv(ui, key, value)` 121-138 — 104×20 key column, `regular(FS_13)` `TEXT_DIM`, galley-truncated to the column width, then `value(ui)`.
- `tabs<T: Copy + PartialEq>(ui, current, options, accent)` 141-190 — `BG` fill, `BORDER` stroke, radius `R_CONTROL`, margin 2; selected `SURFACE_RAISE` + accent `hline` inset by `S2` (169-173); hovered `HOVER` (175); label `medium/regular(FS_12)` (159). **Correction:** returns `Some` only for a tab that is not already current (187) — clicking the active tab yields `None`, so a caller cannot treat a click on the current tab as a new selection.
- `fact(ui, tone, text, accent)` 194-208 — `dot` + label in `TEXT` (`TEXT_FAINT` when `Tone::Unknown`), 6 px spacing.

`widgets/code_pane.rs`
- `code_pane(ui, id, title, subtitle, text, height)` 10 — header `semibold(FS_12)` `TEXT_DIM` title (23), optional `regular(FS_11)` `TEXT_FAINT` subtitle (29), right-aligned "Copy" (`regular(FS_11)`, `add_enabled(!text.is_empty())`, copies via `ctx.copy_text` 34-45). Body `CODE_BG` + `BORDER` + `R_CONTROL`, margin 8, `height - 16.0` floored at 48 (47-56), own `ScrollArea::both().id_salt(id)` (56-59), read-only `TextEdit::multiline` in Monospace (61-66).

`widgets/primary_action.rs`
- `primary_action(ui, label, reason, accent) -> bool` 6 — full width, `semibold(FS_13)` white on `accent`, radius `R_CONTROL`, height `ROW` (15); enabled iff `reason.is_none()`, reason becomes `on_disabled_hover_text` (18).
- `gated_button(ui, label, reason) -> bool` 25 — default-styled, same radius and disable-with-reason rule (31).

`widgets/status_cell.rs`
- `pub enum Tri { Ok(String), Warn(String), Idle(String), Unknown }` 12-17; `text()` 29-35 → the string or `"—"`; `tone()` 21-28 (private).
- `status_cell(ui, rect, label, value, detail, evidence, accent) -> Response` 38 — `Sense::click()` only when `evidence` (48-56); `HOVER` fill on hover when `evidence` (58-60); 1px `BORDER` vline at `right() - 0.5` (61-65); dot at `left + S3 + 4` (67-73); label `regular(FS_11)` `TEXT_FAINT` over value `regular(FS_12)` in `TEXT`, or `TEXT_FAINT` when `Unknown` (76-84). Hover: `"{label}: {value}"` or `"{label}: unknown. Established by status"`, then `detail`, then a click hint when `evidence` (86-96).

## 3. Panels

- `top.rs` — `pub fn cells(st: Option<&Status>) -> [(&'static str, Tri); 6]` 20: `Device, Build, ADB, Privilege, Platform, Safe mode` (18-23 when no status, 83-88 returned). No status ⇒ all `Tri::Unknown`. `grade()` (29-36) turns every graded fact into `Tri::Idle` when `device.present == Some(false)`. `details()` 92 is private and prints the raw fields behind each cell. `pub fn show` 131: strip (`TopBottomPanel::top("strip")`, `STRIP_H`, `SURFACE` 133-136), brand block with health dot (156) and `Goggles 3` (163, painted 169, closed by a vline at 177; 141-181), six `status_cell`s sharing `width - brand_w - 104.0` (183-208), `gated_button("Reconnect")` disabled while `app.busy` (210-229), then the boot banner when `app.bootcount_banner()` (231-265). Reads `app.theme.accent`, `app.health`, `app.live_status()`, `app.busy`, `app.bootcount_banner()`. Mutates `app.open_record(id)`, `app.reconnect()`, `app.boot_acked`, `app.route` (`Route::Logs`). **The `Build` cell is ungraded — see §6.**
- `drawer.rs` — `pub fn record_tone(&ActivityRecord) -> Tone` 13 (None→Active, true→Ok, false→Bad); `pub fn clock(SystemTime) -> String` 21 (`"%H:%M:%S"` after `chrono::Local` conversion, 22); `pub fn show` 26. Height `animate_bool_with_time("drawer-open", app.drawer_open, 0.15)` (27), `min(records.len(), 5)` rows (29), capped at `DRAWER_H` (31). Right side shows `app.health.describe()` when the backend is not alive (115-118) or call counts (128). Mutates `app.drawer_open`, `app.open_record`.
- `rail.rs` — `pub fn show` 14. `in_flight` 21, `for (route, label) in ROUTES` 22; selected = `app.route == route` (27) filled `SURFACE_RAISE` (30) with a 2 px accent bar (31-35); hover `HOVER` (37); `Route::Activity && in_flight > 0` draws the count in `mono(FS_11)` accent (56-63); click sets `app.route = route` (66). Footer: backend tone dot (131) + short health text (159) and the transport file name (143-146); dev-only `ComboBox` over `Source::Fake(Scenario::State(_))` / `Scenario::Hang` (85-113) calling `app.switch_source(pick)` (113). Row height uses `theme::ROW`; the whole rail is `exact_width(RAIL_W)` (17).
- `central.rs` — `pub fn show` 7; `pub fn heading(ui, title)` 55 (`semibold(FS_15)` `TEXT`). Early returns: `Route::Activity` (13) → `activity::show` in a `Margin::same(24)` frame (14); `Route::Logs` (21) → `controls::logs` likewise (22). Otherwise one `ScrollArea::vertical()` (27) with page width `(available - 2.0 * S6).clamp(0.0, 1040.0)` (31), and the route match (35): `Setup | Overview` → `setup::show` (36) else `overview::show`, plus `controls::failure(app, ui, "adb.enable")` and `"platform.install"` (41-42); `Platform | Plugins | Tools | Settings` → `controls::show` (44); `Activity`, `Logs` → `{}` (47-48).
- `overview.rs` — `pub fn show` 14: header, next-step card, then two columns when `ui.available_width() >= 600.0` (21), else stacked. Private: `text_or_unknown` 36, `tri_fact` 50, `source_line` 62, `device_card` 93, `platform_card` 172, `next_step` 227. The Device card's **`Firmware` row is 116-118** — see §6. Mutates `app.open_record` (via `source_line`), and through `setup::perform_action` (274).
- `setup.rs` — `pub(super) fn header` 14, `pub(super) fn feedback` 36, `pub fn perform_action` 67, `pub fn action_reason` 94, `pub fn rank` 126, `pub fn step_status` 139, `pub fn show` 146. Renders header, the boot-recovery card when `state == Some(AppState::BootcountPending)` (150), then the six-stage `STEPS` list (115-122) with dots and `stage.primary()` on the current stage only (225). Reads `app.theme.accent`, `app.state()`, `app.health`, `app.busy`, `app.records` (via `feedback`), `app.primary_failure`, `app.controls.platform_dir`. Mutates `app.route`, `app.boot_acked`, and calls `app.reconnect/refresh_status/ask_confirmation`.
- `activity.rs` — `pub enum View { Calls, Failed, Stderr }` 21-26 (default `Calls`); `pub fn clock_ms` 28 (`"%H:%M:%S%.3f"`, also `chrono::Local`, 29); `pub fn show` 43; `pub fn raw_text` 360; `stderr_view` 386. Header: `heading`, health tone (52), `tabs` with `All calls  {n}` / `Failed  {n}` / `Backend stderr  {n}` (67-78; two spaces, not one). Table (150) at `(total_h * 0.40).clamp(ROW * 4.0, ROW * 10.0)` (117), header 28 px (166) with columns `Time, Command, Result, Duration, Code` (167), rows at `ROW` (185) with the time cell `mono(FS_12)` `TEXT_FAINT` (191-195). Under it: three `code_pane`s titled `Request` / `Response` / `Raw` (343-350) or the stderr console (94-95). Reads `app.records`, `app.in_flight()` (46), `app.health`, `app.activity_view`, `app.selected_record`, `app.activity_scroll_to`, `app.console`, `app.theme.accent`.
- `controls.rs` — `failure` 48, `operation` 61 (private), `platform` 133, `plugins` 214, `logs` 355, `tools` 457, `settings` 516, `confirmation` 565, `show` 601. `confirmation` is a text-confirm `egui::Modal` (571) with a `TextEdit::singleline` on `pending.typed` (575) and Escape cancelling (590). `show` dispatches on `app.route` (602: `Platform`, `Plugins`, `Logs`, `Tools`, `Settings`, `_ => {}` 608). Reads `app.controls{platform_dir, plugin_path, sha256, validations, mods, logs, log_count, follow_logs, export_path, snapshot_path, snapshot, snapshot_saved, compact, backend_path, operation, notice, confirmation}`, `app.live_status()`, `app.theme`, `app.failures`, `app.busy`, `app.health`.

## 4. Routes

`app.rs:27` `pub enum Route { Setup, Overview, Platform, Plugins, Activity, Logs, Tools, Settings }`
(27-36). `app.rs:38` `pub const ROUTES: [(Route, &str); 8]` (38-48) in that order, labels equal to
the variant names.

`rail.rs:22` iterates `ROUTES`; `rail.rs:27` compares, `:56` badges Activity, `:66` assigns.
`central.rs:13/21` are the early returns; `central.rs:35` is the route match that delegates
`Platform | Plugins | Tools | Settings` to `controls::show` (44), whose own match is
`controls.rs:602`.

## 5. State-driven branches (`AppState`)

- `setup.rs:21` — `Some(AppState::Ready)` → `Tone::Ok`.
- `setup.rs:22-23` — `Some(BackendMissing) | Some(BootcountPending)` → `Tone::Bad`.
- `setup.rs:25` — any other `Some(s)` → `Tone::Warn`.
- `setup.rs:26` — `None` → `Tone::Unknown`, text `"Waiting for status"`.
- `setup.rs:122-130` — the `PrimaryAction` → `Mutation` mapping (125-127) is gated first
  (`gate`, 128), then `pin_refusal` (129) refuses `EnableAdb`/`InstallPlatform` on a
  non-matching pin. Only the install carries a pin rule; the backend leaves ADB open.
- `setup.rs:142` — `STEPS` maps the six ranked states to titles.
- `setup.rs:177` — `state == Some(AppState::BootcountPending)` → boot-recovery card.
- `setup.rs:153` — `rank()` = `STEPS.position(...)`; `step_status` (166) drives `current` (210) and `done` (211).
- `setup.rs:252` — `stage.primary()` is called for the current stage only.
- `overview.rs:295` — `state` is `None` → "Starting the backend." (297) / "Waiting for the first status response." (299).
- `overview.rs:313` — `state == AppState::BackendMissing` → prints `app.health.describe()` (316).
- `overview.rs:327` — `state.primary()` selects the single action; `setup::action_reason` (`setup.rs:95`) gates it (328-331), now including the firmware pin for the install.

## 6. What the firmware cells show today (settles P-3 in `workorders/F-safe-install.md`)

**Implemented.** The verdict survives the boundary and both render sites grade on it. The
display string is still shown, but it is no longer evidence: only `Match` may paint green
(`docs/FIRMWARE-PIN.md` §2.2 — the string can be a staged update's leftover).

**Boundary** — `domain/status.rs`: `FirmwarePin { Match, Mismatch, Unknown }` (15, `Default` =
`Unknown`, parses only the wire's `match`/`mismatch`) and `Firmware { pin, expected, observed }`
(50). `Device` now carries `build_incremental` (127) and `firmware` (129), filled by
`Status::from_value` (162; the device block is 168-169). Fail-closed: a missing, null, mistyped or unrecognised `pin`
lands as `Unknown` — `Firmware::from_value` (59) has no path to `Match` except the literal.

**Render rule, status strip cell `Build`** — `top.rs:49-55`:

| Pin | Cell | Meaning |
|---|---|---|
| `Match` | `Tri::Ok` (green dot) | the observed build (49-50); the pin itself when no string arrived |
| `Mismatch` | `Tri::Warn` (amber dot) | the same string that used to paint green, or `not the pinned build` |
| `Unknown` | `Tri::Unknown` (hollow, faint, `—`) | no verdict: a string alone never greens this cell (55) |

The cell's hover text now names the evidence: `device.build`, `device.build_incremental`,
`device.firmware.pin`, `.expected`, `.observed` (`top.rs` `details`, index 1).

**Render rule, overview `Firmware` row** — `overview.rs:174` → `firmware_value` (75):
the value is toned by `firmware_tone` (64: `Match`→`Tone::Ok`, `Mismatch`→`Tone::Warn`,
`Unknown`→`Tone::Unknown`), the pinned build is shown beneath it as `pinned build {expected}`
(85-91), the headset's own reading is shown when it differs from that pin as
`headset reported {observed}` (94-108, truncated to one line, full text on hover), and when the
pin is not a match the row states why both write paths refuse (`Firmware::refusal`,
`domain/status.rs:92`; rendered 109-115).

`device.build` remains `getprop ro.build.display.id` (`device.rs:104` in the backend's toolya
integration, documented at `goggles-backend/src/protocol.rs:194`). The backend's own refusal is
unchanged: `dispatch::firmware_requirement` (`dispatch.rs:115-134`) refuses on `Mismatch` or
`Unknown` before the first write (`:636`, `:711`); the UI now says so in advance instead of only
after the attempt.

**Where the UI enforces the verdict** — one rule and one sentence, three call sites.
`domain::state::firmware_gated` (`state.rs:233`) names the two writes the backend refuses
(`PluginInstall`, `PlatformInstall`); ADB enable, mod toggles, uninstall and recovery deliberately
stay open, so a wrong-build headset is still reachable and can be brought back. `pin_refusal`
(`state.rs:242`) turns a pin into the refusal sentence, fail-closed to `Unknown` when no firmware
reading arrived at all.

| Site | Effect |
|---|---|
| `setup::refusal_chain` (`setup.rs:114`) through `action_reason` (95) | Overview's primary action and the Setup step button are disabled on `Mismatch`/`Unknown`, with the pin's sentence as the reason |
| `controls::confirm_button` (`controls.rs:34`) and the typed-confirmation modal (`controls.rs:580-583`) | an install button cannot arm a confirmation, and `Confirm` stays disabled with the sentence shown under it |
| `App::dispatch` (`app.rs:239-251`) | last line: no path — modal, shortcut or future one — puts a pin-refused write on the wire |

The sentence itself is `Firmware::refusal` (`domain/status.rs:92`), worded to match the backend's
`firmware_requirement` verbatim, so the disabled button, the dialog, the overview row and the wire
error all read alike. A stale status (older than 10 s, `app.rs:154`) counts as no reading, hence
`Unknown`, hence refused.

## 7. Gaps and verdict wiring — status per row

Every row is either wired (with the code that wires it) or still absent, marked rather than
deleted.

| What | Backend has it | UI today | Status |
|---|---|---|---|
| Pin verdict `device.firmware.pin` (`Match/Mismatch/Unknown`) | `protocol.rs:242-258` | carried (`domain/status.rs:15,129`) and shown in the strip and the overview row | **DONE** |
| Both property values `expected`/`observed` | `protocol.rs:247-258` | `expected` as `pinned build {expected}` and `observed` as `headset reported {observed}` in the overview row (`overview.rs:85-108`), both in the strip's hover | **DONE** |
| `device.build_incremental` (`ro.build.version.incremental`) | `protocol.rs:196-204`, `device.rs:105` | survives the boundary (`domain/status.rs:127`), shown in the strip's hover, not in a row of its own | **DONE at the boundary, PARTIAL on screen** |
| Refusal reason before attempting an install | `dispatch.rs:115-134` | the overview row names it (`domain/status.rs:92`, `overview.rs:109-115`), and the same sentence disables the button, the modal and the dispatch (`state.rs:242`, `app.rs:239-251`) | **DONE** |
| Install button disabled when the pin is not a match | verdict exists | `setup::action_reason` (`setup.rs:95`) consults `pin_refusal` for the install, Overview's action and the Setup step button are disabled with the pin's sentence, and `App::dispatch` refuses the write regardless | **DONE** |
| Graded `Build` cell (green only on a pin match) | verdict exists | `top.rs:49-55` | **DONE** |

## 8. Row grades

| Section | Grade | Evidence |
|---|---|---|
| §1 constants and values | SPECIFIED | `theme.rs:11-57` |
| §1 `STEP_FAILED` unused | SPECIFIED | `theme.rs:34-35`; no reader in `src/` |
| §1 "most-used in" | SPECIFIED for the one call site named, not a census — treat the column as a sample | each row's line |
| §2 `Tone`, `paint_dot`, `dot`, `galley_trunc`, `unknown`, `card_frame`, `card`, `kv`, `fact` | SPECIFIED | `widgets/mod.rs:16-208` |
| §2 `chip` Idle/Unknown fallback | SPECIFIED | `widgets/mod.rs:66,70` |
| §2 `tabs` click-on-current returns `None` | SPECIFIED | `widgets/mod.rs:187` |
| §2 `code_pane`, `primary_action`, `gated_button`, `Tri`, `status_cell` | SPECIFIED | `code_pane.rs:10-66`, `primary_action.rs:6-32`, `status_cell.rs:12-96` |
| §3 panel function lists, reads and mutations | SPECIFIED | lines cited per panel |
| §3 which panel draws first / overlaps | UNKNOWN | paint order is egui runtime state; not statically provable |
| §4 route table and delegation | SPECIFIED | `app.rs:27-48`, `central.rs:13-48`, `controls.rs:623` |
| §5 state branches | SPECIFIED | lines cited |
| §6 strip cell grades on the pin, never on the string | SPECIFIED | `top.rs:49-55`; tests `build_cell_is_green_only_on_a_matching_pin`, `build_cell_cannot_go_green_on_the_string_alone`, `build_cell_never_greens_a_mismatch_even_without_a_string` |
| §6 overview `Firmware` row is toned, names the pin, the headset's reading and the refusal | SPECIFIED | `overview.rs:64,75-117`; tests `tone_follows_the_pin_for_all_three_verdicts`, `mismatch_and_unknown_name_the_expected_build_in_the_refusal`, `absent_firmware_object_is_unknown_with_a_refusal_never_a_match` |
| §6 the verdict survives the UI boundary, absent reads `Unknown` never `Match` | SPECIFIED | `domain/status.rs:15-42,50-117,162`; tests `every_firmware_verdict_survives_the_boundary`, `missing_firmware_field_is_unknown_never_a_match`, `a_mistyped_or_unrecognised_verdict_is_unknown`, `refusal_is_absent_on_a_match_and_names_the_pin_otherwise` |
| §6 pin-refused installs are gated at the button, the modal and the dispatch | SPECIFIED | `state.rs:233,242`, `setup.rs:114`, `controls.rs:34,580`, `app.rs:239-251`; tests `pin_refusal_blocks_only_the_install_transactions`, `install_button_is_enabled_on_a_matching_pin`, `install_button_refuses_a_mismatch_with_the_pins_own_sentence`, `install_button_refuses_an_unknown_pin`, `adb_enable_is_not_pin_gated_so_a_wrong_build_stays_reachable` |
| §6 property behind `device.build` | SPECIFIED | backend `protocol.rs:194`, `device.rs:104` |
| §7 rows | SPECIFIED — wired rows by the code and tests cited; PARTIAL rows by absence in the panels | greps over `src/` |
