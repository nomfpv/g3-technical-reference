# WIP: Setup panel (design note)

**Status: design note for the Setup panel.**

## Goal
A guided setup flow in the app (`goggles-ui`): the user clicks through the stages
until the headset is ready for plugins. The user does not care about internal
architecture — they want the guided UX.

## Decision
The whole "stock → ready" journey already exists, but one-state-at-a-time on the
Overview "Next step" card. Build a dedicated **Setup** panel that lays the
journey out as a vertical stepper and lights up one action button per step,
reusing the existing gated, frozen-contract commands. No backend/contract change,
no `transport-research` USB stack (that native executor is unimplemented + hardware-blocked
per `transport-research/00-STATUS.md`; can't be verified from here).

The real journey maps to the §6 state machine (`domain/state.rs`):
backend-missing → no-device → no-adb (the Enable ADB step calls the existing
`adb.enable` backend command)
→ no-privilege(Re-verify) → no-platform(Install platform) → ready(Add plugins).
The Enable ADB step re-dispatches the same `Request::AdbEnable` the Overview
panel already sends today.

## Plan (implement next)
1. **New `ui/panels/setup.rs`** with:
   - `pub fn perform_action(app, action: PrimaryAction)` — the action dispatch
     match currently inlined in `overview.rs` `next_step()` (Reconnect / Rescan /
     ReVerify→refresh_status / Acknowledge / AddPlugins→route Plugins /
     EnableAdb→ask_confirmation "enable-adb" / InstallPlatform→ask_confirmation
     "install" with `local` from controls.platform_dir).
   - `pub fn action_reason(app, state, action) -> Option<String>` — the disabled
     reason logic, also currently inlined in `overview.rs` (uses `gate(Mutation::
     PlatformInstall,…)`, health-not-alive, busy "Waiting for …").
   - `pub fn show(app, ui)` — header + state pill (copy overview style), one-line
     intro, bootcount recovery card when `state()==Some(BootcountPending)`
     (Recover = `PlatformRecover{confirm}` expected "recover" + Review logs link),
     then a 6-step stepper. Steps 0..5:
     0 Backend running, 1 Goggles connected, 2 Enable ADB,
     3 Privileges verified, 4 Mod platform installed, 5 Ready for plugins.
   - Rank: BackendMissing0 NoDevice1 NoAdb2 NoPrivilege3 NoPlatform4 Ready5;
     BootcountPending = off-path (None). `done = rank > i`, `current = rank == i`.
     Current step renders the button via `perform_action(app, state.primary())`
     + in-flight elapsed (iterate `app.records`, match `app.busy`) + inline
     failure (code chip + msg + "Raw output" link → `app.open_record`).
   - Glyphs: done = filled SUCCESS circle + white check; current = accent ring +
     number; pending = STEP_PENDING hollow + faint number. Faint vertical
     connector between glyphs (store prev center).
2. **Refactor `overview.rs`** `next_step()` to call the two shared fns (don't
   duplicate the match / reason logic).
3. **Wire the route:**
   - `app.rs`: add `Route::Setup`; add to `ROUTES` as the FIRST entry (array
     len 7 → 8); set initial `route: Route::Setup` in `App::new`.
   - `ui/panels/mod.rs`: `pub mod setup;`
   - `ui/panels/central.rs`: add a `Route::Setup =>` arm (call
     `setup::show` + `controls::failure(app,ui,"adb.enable")` +
     `controls::failure(app,ui,"platform.install")`, like Overview). Match is
     exhaustive, so this arm is required to compile.
   - Rail picks it up automatically from `ROUTES`.

## Honesty / constraints to keep (BRIEF)
- Gate stays the single source of truth (reuse `domain::state::gate`); no path skips §6.
- No fake progress; in-flight = live elapsed only. Failures one click from raw.
- Keep the typed confirmations (ask_confirmation) — real brick-risk guardrail.
- NOTE: BRIEF §6 says "one primary action, in Overview and nowhere else." The
  Setup panel deliberately adds actions elsewhere — this is an explicit
  owner-requested product change. Mention in the report.

## Useful refs (already read)
- `src/app.rs` dispatch/send_control/ask_confirmation/pump.
- `src/domain/state.rs` AppState/PrimaryAction/gate/Mutation.
- `src/ui/panels/overview.rs` `next_step()` = the code to factor out.
- `src/ui/widgets/mod.rs` card/card_frame/chip/fact/dot/Tone;
  `primary_action::primary_action`.
- `src/control_state.rs` Controls (platform_dir, confirmation, operation).
- `src/backend/protocol.rs` Request variants (AdbEnable, PlatformInstall{confirm,
  local}, PlatformRecover{confirm}); `fmt_duration`.
- Theme: S1..S6, ROW, R_CARD/R_CONTROL, STEP_PENDING/STEP_DONE, colors, fonts.

Not yet verified: `cargo check` after changes. User tests the app themselves.
