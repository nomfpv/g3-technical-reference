# WATCHDOG — the boot counter's lifecycle, and the one action each state allows

Work order `workorders/F-safe-install.md` §7 item 7, from §5. The native counter model is in
`src/backup.rs`. The shipped backend's observation and recovery rules are in §9.

**Grading** follows the rest of `docs/`: **SPECIFIED** = a file at the cited line shows it
· **REPORTED-BY-SOURCE** = a quoted third party says it and we have not reproduced it
· **INFERRED** = a neighbouring fact says it · **UNKNOWN** = nothing we hold addresses it, and
§8 names what settles it. **UNVERIFIED-DEVICE** marks behavior that depends on a real headset.
The source audit and offline tests used no headset.

Every `file:line` below was read on 2026-12-07. `src/dispatch.rs` and
`integrations/toolya/device.rs` were being edited by other workers while this was written, so each
row names the enclosing function as well as the line: the function is stable, the line drifts.
Paths without `src/`, `integrations/`, `references/` or `scripts/` are repo-root relative.

## 1 · The counter in one paragraph

**UNVERIFIED-DEVICE** for the counter format on a headset, loader timing, and launch lifecycle.

`/data/.natartos_bootcount` is a four-byte little-endian `u32`. Exactly one thing increments it —
the natartos loader, on a *modded launch* — and everything else that touches it only zeroes it (§2).
The loader's constructor increments it before it loads a single mod, and its health thread zeroes it
thirty seconds later if the process is still alive.
So a non-zero value does not mean "the device is broken"; it means "the last launch of
`dji_glasses` through our launcher did not reach the thirty-second mark, or is still inside it".
That is the whole mechanism: an ordinary crash loop becomes visible on the next observation,
before anything else is asked to write.

It is **ours**. The vendor keeps its own counters in a different store, and §7 lists what that
difference forbids us to assume.

## 2 · Every writer

**UNVERIFIED-DEVICE** for every device write, its persistence, and its effects in this section.

| # | Writer | Where | What it writes | When |
|---|---|---|---|---|
| W-1 | loader constructor, `natartos_init` | `references/natartos-source/src/natartos_loader.c:427` → `write_bootcount` at `:198-203` | `count + 1`, four bytes native-endian, `O_WRONLY\|O_CREAT\|O_TRUNC` `0644` | every launch through our launcher, unconditionally — **including** the launch that then decides to enter safe mode (`:416-435` returns after the write) |
| W-2 | loader health thread, `health_thread_fn` | `natartos_loader.c:250`, thread created at `:461`, delay `HEALTH_DELAY_SEC 30` at `:26`/`:244` | `0` | thirty seconds after the constructor **finished**. The safe-mode branch at `:430-435` returns before `:461`, so a safe-mode launch never reaches W-2 |
| W-3 | Toolya `recover()` | `integrations/toolya/device.rs:245`, write at `:250` (`:249` refuses a symlink, `:251` reads it back) | four zero bytes + `sync` | direct helper invocation. Backend `platform.recover` refuses to call it without live tree verification (§9) |
| W-4 | `restore.sh` | `integrations/toolya/restore.sh:136-139` | four zero bytes + `sync` | after the script's three verification calls, before flag removal (`:142-145`). See `docs/BRICK-PATH-HUNT.md` M02–M07 for limits of those checks |
| W-5 | ordered restore model | `src/backup.rs:649`, phase `ClearBootcount` in `restore_steps` | four zero bytes + `sync` in the generated step | after `Phase::Verify`, before `Phase::LeaveSafeMode`. The backend has no runner for these steps |

The loader is the only automatic writer in the shipped paths described here.

W-1 and W-2 have a consequence worth stating plainly: **the counter is cleared by a timer, not by
a check.** A headset whose mods all failed to load but whose `dji_glasses` process stays alive for
thirty seconds ends with a zero counter and the status word `healthy-alive`
(`natartos_loader.c:251-257`). A zero counter is evidence that the process survived, never
evidence that the mods work.

## 3 · Every reader

**UNVERIFIED-DEVICE** for how device reads, file-presence checks, and native decisions behave on
hardware. The host mappings and refusals are source- and test-backed.

| # | Reader | Where | What it decides |
|---|---|---|---|
| R-1 | loader constructor | `natartos_loader.c:411` → `read_bootcount` `:189-196`; threshold `count >= SAFE_THRESHOLD` (`:25` = **5**) at `:416-419` | whether this launch skips the mods. Unreadable is read as `0` (`:192`, `count` stays zero) |
| R-2 | `protocol::bootcount_pending` | `src/protocol.rs:365-368` | `Option<bool>` from exactly four bytes as LE `u32`; any other width is `None`, never `false` |
| R-3 | `boot_pending` | `integrations/toolya/device.rs:36-39` | absent path → `Ok(false)` (checked with `flag()` first); present but not four bytes → `Err("Bootcount format is unknown")` |
| R-4 | `clear_boot` | `device.rs:40` | refuses every caller when the counter is pending. Callers: `safe(off)` `:135`, `start()` `:148`, `install()` `:165`, `push()` `:188`, `mods load` `:280`, `uninstall` `:290`, `reboot` `:298` |
| R-5 | `observe()` (status) | `device.rs:113` | publishes `bootcount_pending`; a format error becomes `None`, which is "unknown", not "clear" |
| R-6 | `Backend::pending` | `src/dispatch.rs:320-329` | the cheap refusal before a re-observation |
| R-7 | `Backend::gate` | `src/dispatch.rs` → `bootcount_clear` | `Some(true)` → `E_BOOTCOUNT_PENDING`; **`None` → `E_STATE_UNKNOWN`**; `Some(false)` → proceed. The recovery gate permits safe-on and lets confirmed recover reach the verification requirement. Mod unload has a separate counter check in R-8 |
| R-8 | `ModsSet` | `src/dispatch.rs:470-476` | since the F-9 change, disabling no longer skips the counter: the observation is re-checked after the gate too |
| R-9 | `health` | `src/dispatch.rs:794` | success requires `bootcount_pending == Some(false)`: a launch that never cleared its counter cannot be admitted as healthy |
| R-10 | backup listing | `src/backup.rs:305` prints `BOOT <hex>`, parsed at `:439-446`, stored as `Record.bootcount` (`:149`, `:806`) | records the pre-transaction value so a restore can put back state instead of guessing |
| R-11 | `preflight.ps1` check 6 | `scripts/preflight.ps1:90`, `:560-567`, `:605` | the human-runnable gate; a torn counter is reported as `UNKNOWN`, not `FAIL`, and not `PASS` |

Two readers disagree on purpose and the disagreement is the contract: **R-1 treats an absent or
unreadable file as zero** (it has to — the loader runs before any host exists and must not refuse
to boot), while **R-3/R-7 treat unreadable as unknown and refuse** (they can ask again later, so
they must not guess). Any future reader belongs to one of those two camps and has to say which.

## 4 · The lifecycle as a state machine

**UNVERIFIED-DEVICE** for the transitions performed by the native loader, Toolya, and the restore
script. The table describes the pure decision model.

```
   (absent) --W-1--> n = 1 --W-1--> n = 2 ... n = 5 --(R-1: mods refused)--> word "safe"
                       |
                       +--W-2 (process alive 30 s)--> 0000
                       +--W-3 / W-4 / W-5 (a person, or a verified restore)--> 0000
                       +--process dies before 30 s--> n stays; the next launch adds one
```

The `next_action` function in `src/backup.rs` implements the table below. Its tests assert the
selected actions and the boundaries of their restore plans. §9 gives the shipped backend rules.

| # | Counter | Flag | Boot word (`/data/.natartos_status`) | Restorable backup | Action | Device writes |
|---|---|---|---|---|---|---|
| S-1 | unreadable (present, not 4 bytes) | any | any | any | `Refused(CounterUnreadable)` | **none** — no restore, no clear, no start |
| S-2 | absent or `0000` | absent | any, including a stale `safe` | any | `Idle` | none; nothing is pending (decision 4) |
| S-3 | absent or `0000` | **present** | any | any | `Held` | none; the flag is a person's switch (or a finished `SafeOnly`) and is not ours to clear |
| S-4 | `n >= 1` | any | `active` | any | `Wait` | none; the count belongs to a launch inside its window |
| S-5 | `n == 1` | absent | anything but `active` | `verified` | `Heal(txid)` | all of `restore_steps`: flag on → loader → launcher → manifest → verify → count zeroed → flag off → `start` → health |
| S-6 | `n == 1` | **present** | anything but `active` | `verified` | `Repair(txid)` | `restore_steps` **cut before `Phase::LeaveSafeMode`**: tree repaired, count zeroed, safe mode left on, no start |
| S-7 | `n == 1` | absent | anything but `active` | none / unverified | `SafeOnly(NoBackup \| BackupUnverified)` | flag on, count zeroed, flag **left on** — the work order's §5 step 4, "a working headset, not a brick" |
| S-8 | `n >= 2` | any | anything but `active` | `verified` | `Escalated { backup: Some(txid) }` | `restore_steps` cut before `Phase::ClearBootcount`: tree restored, count **left pending**, no start |
| S-9 | `n >= 2` | any | anything but `active` | none / unverified | `Escalated { backup: None }` | flag on only; count left pending so the two failures stay visible |

Four decisions in that table are mine, not the work order's, and each one is a place
`F-safe-install.md` §5 is silent or self-contradictory:

1. **S-4 waits.** The work order's §5 step 1 says "if non-zero, the previous boot did not complete".
   That is true of a reading taken after a boot, and false while a launch is loading mods: the
   loader writes `active` only after `load_mods` returns (`natartos_loader.c:457`), and a mod that
   blocks past thirty seconds leaves the counter pending with the process healthy
   (`docs/STARTUP-MAP.md` §6 unknown 6). Restoring under a live launch races the thread that is
   about to clear the counter, so the counter is not called pending until the status word agrees.
2. **S-6 repairs without starting.** With the flag already set, clearing it and starting the mods
   would silently turn off a switch the user may have set, on the strength of an old failure.
   The work order's §5 step 3 ends with `start`; it does not distinguish the two reasons a flag can
   be present.
3. **S-8 and S-9 do not zero the counter.** The work order's §5 step 5 says "never auto-clear twice"
   and also "restore only, never start". Zeroing the counter is the automatic clear, so at
   `n >= 2` it does not happen: the escalation stays on the device where the next reader sees it,
   and `platform.recover` — the one typed-confirm path that clears it deliberately — is the way
   out. Between `n = 2` and `n = 4` the loader keeps trying on its own (R-1 trips at 5); that is
   why the host's ladder is the shorter of the two.
4. **S-2 ignores a stale status word.** `safe` beside a clear counter and no flag is reachable: the
   loader wrote `safe` at `natartos_loader.c:431`, a person pressed `recover`, and the file still
   holds the old word until the next modded launch. Acting on it would put a working headset into
   safe mode on stale evidence. `Idle` claims only that nothing is pending — never that the mods
   are running; `start` stays an ordinary request.

## 5 · What a non-zero value means at each event

**UNVERIFIED-DEVICE** for boot, mutation, and restore outcomes on hardware.

| Event | Code that runs | What non-zero means | What we do |
|---|---|---|---|
| **Next boot** | `inject-once.sh:21` → `loader.c:411-427` | Nothing at that moment: the flag decides whether the launcher runs at all. If the launcher does run, `n + 1` is written and the mods load with the failure still recorded. At `n >= 5` the loader stops loading mods by itself and boots stock with the counter climbing by one per launch (`:416-431`). A *stock* boot never touches the file, so a pending count survives an ordinary reboot forever | nothing. The loader's threshold is its own last resort and needs no host |
| **Next install** | `device.rs:165` `install()` → `clear_boot` `:40`; gate `dispatch.rs:373` | The install is refused before the first reference byte. Forced safe mode (`device.rs:138-146`) is not even reached, because `clear_boot` refuses first | refuse, and offer restore instead (the work order's §5 step 2) — this is S-5…S-9, not an install |
| **Next restore** | `restore.sh:136-139`, `src/backup.rs:649` | Both place the zero write after their verification steps. The manual script's verification gaps are tracked in `docs/BRICK-PATH-HUNT.md` M02–M07 | refuse backend recovery while the live tree remains unverified |
| **Next uninstall** | `device.rs:289-292` (`rm -rf /vendor/natartos`) → `clear_boot` `:40` | The uninstall is refused while the count is pending. It stays refused until the count clears | report `E_BOOTCOUNT_PENDING` |

Safe-on and ADB enable remain available as recovery controls. Neither clears the count. Mod
enable and disable, safe-off, install, uninstall, and reboot refuse pending or unknown counters.

## 6 · The decision function

In `src/backup.rs`, next to `select`, `staleness` and `retention`, and free of device I/O for the
same reason those are: the part that decides whether a headset stays bootable is the part that has
to be testable on a desk.

```rust
pub fn next_action(flag: bool, counter: Counter, previous: &Previous, boot: Boot) -> Action

impl Counter  { pub fn observed(bytes: Option<&[u8]>) -> Self; pub fn pending(&self) -> Option<bool> }
impl Boot     { pub fn from_status(word: Option<&str>) -> Self }
impl Action   { pub fn reason(&self) -> String }
impl Why      { pub fn reason(&self) -> &'static str }
```

| Type | Values | Where the caller gets it |
|---|---|---|
| `Counter` | `Absent` · `Value(u32)` · `Unreadable` | Use `Counter::observed(None)` after confirming absence, pass the bytes after a successful read, and use `Unreadable` for a failed read. The width check matches `protocol::bootcount_pending` byte for byte (asserted) |
| `Boot` | `Completed` · `InFlight` · `Stopped` · `Unknown` | `Boot::from_status(protocol::loader_state(status_bytes))` |
| `Previous` | `None` · `Unverified` · `Restorable(txid)` | `select` + `staleness`: `Restorable` means `select` accepted the record **and** `staleness` did not answer `Foreign` |
| `Action` | `Idle` · `Held` · `Wait` · `Refused(Why)` · `Heal{txid}` · `Repair{txid}` · `SafeOnly(Why)` · `Escalated{backup}` | run it, or print `Action::reason()` |

Three more pure functions enforce the table at the call sites the module already owns:

| Function | Rule it enforces |
|---|---|
| `restore_for(&Action, &Record) -> Result<Vec<Step>, Refusal>` | Cuts `restore_steps` to the action: `Heal` all phases, `Repair` before `LeaveSafeMode`, `Escalated{Some}` before `ClearBootcount`. Every other action (`Idle`, `Held`, `Wait`, `Refused`, `SafeOnly`, `Escalated{None}`), a txid the decision did not name, and an unverified record return `Err` and no steps |
| `prune(records, keep, flag, counter, protect) -> Vec<String>` | Returns nothing unless the counter reads `Absent`/`Value(0)` **and** the flag is off; otherwise `retention` with `protect` removed. A pending, unreadable or flagged headset keeps every transaction |
| `healthy(counter, boot) -> bool` | True only for `Value(0)` + `Boot::Completed`. A non-zero, unreadable **or absent** counter is never healthy |

`healthy` is stricter than `dispatch.rs`'s health check (R-9 accepts `Some(false)`, which includes an
absent file). That difference is deliberate and **not yet reconciled** — see §9.

Nothing panics: a refusal is a value, and `Action::reason()` gives the one wire line for every
variant, including the two `Escalated` shapes, which read differently because one restores and one
asks for a human.

Tests added to `backup::tests` (all passing, `cargo test --offline`):

- `the_counter_bytes_read_the_same_way_the_status_path_reads_them`
- `an_absent_counter_is_clear_and_a_torn_one_refuses_every_write`
- `the_loaders_own_words_map_to_the_four_boot_verdicts`
- `a_launch_inside_its_health_window_is_waited_out_not_repaired`
- `one_incomplete_boot_restores_and_starts_when_a_backup_verified`
- `one_incomplete_boot_without_a_usable_backup_leaves_safe_mode_on`
- `an_unverified_backup_is_never_a_restore_source`
- `safe_mode_already_on_repairs_the_tree_without_starting_the_mods`
- `a_second_incomplete_boot_restores_only_and_leaves_the_count_pending`
- `a_clear_counter_with_no_flag_is_idle_whatever_the_loader_said`
- `every_action_reports_one_line_naming_what_it_will_do`
- `every_input_combination_obeys_the_counter_invariants` (all 168 combinations)
- `the_ambiguous_pending_count_is_treated_as_dead_not_as_alive_or_fine` (§8)
- `a_restore_refuses_every_action_that_is_not_a_restore`
- `each_restoring_action_runs_exactly_its_own_prefix_of_the_order`
- `a_pending_unreadable_or_flagged_headset_prunes_nothing`
- `only_a_written_zero_with_a_finished_launch_is_healthy`

The first and third assert against `protocol::bootcount_pending` and `protocol::loader_state`
rather than against literals, so a second opinion about what the bytes mean fails the build instead
of shipping.

## 7 · The vendor's counters — what our code must not assume

**UNVERIFIED-DEVICE** for vendor counter availability and behavior, bootloader decisions, and
whether mounts and data are shared across slots.

`bootcount` is not the only counter on this hardware. `unrd` carries `crash_counter` and
`wipe_counter`, written by the vendor's own slot script alongside `slot_N.status_active` and
`boot.mode` (`docs/SLOT-MODEL.md` §1, §4; **SPECIFIED** that the script writes them, **UNKNOWN**
whether `unrd` exists on a retail unit — `SLOT-MODEL.md` §6). Ours is cleared by W-2…W-5 only.
Therefore:

1. **Zeroing ours does not make the next boot normal.** If `crash_counter` is non-zero, the
   bootloader still considers the last boot suspect. A `SafeOnly` action that reports "safe mode
   restored" describes *our* layer only; it must never claim the device is unflagged.
2. **A non-zero `crash_counter` is not evidence our loader ran.** The loader never touches it, and
   a torn `natartos_loader.so` that panics inside `INIT_ARRAY` may not even get far enough to
   increment ours. The two counters can disagree in both directions, and neither is a proxy.
3. **The two move on different clocks.** Ours is incremented by a userspace constructor per
   *launch of our launcher* and cleared by a timer; the vendor's is written by a slot flip and by
   the bootloader's own accounting. Nothing synchronises them, so no action here may be gated on
   "the other one is now clear".
4. **`status_successful` is not a substitute for our counter.** It is per slot and is read by the
   vendor's script but never written by it (`SLOT-MODEL.md` §1, §7), which means something else
   sets it. Our watchdog must treat a missing value as `UNKNOWN`, exactly as `SLOT-MODEL.md` §7
   says of preflight.
5. **`/data` is shared between slots, `/vendor/natartos` is not.** After a slot flip, a pending
   count in `/data` describes a launch that happened on the *other* slot, and a backup under
   `/data/.natartos_backup/<txid>/` was taken from the other slot's `/vendor` tree. Neither is a
   description of the slot we are now booted on. Until item 10 establishes the slot model, the
   watchdog must read `ro.boot.slot_suffix` before it trusts either, and a mismatch is a refusal —
   not a repair.
6. **No repair path may write `crash_counter` or `wipe_counter`.** That needs `unrd`, which our
   install path never calls, which §5 of `SLOT-MODEL.md` says may hold a different firmware than we
   expect, and which is `UNKNOWN` on retail. Clearing a vendor counter to un-stick a boot is a
   different work item with a different ceiling, and this document does not authorise it.

## 8 · The one unresolved ambiguity

**UNVERIFIED-DEVICE** for timing and the relation between the loader's status word and the
running launch.

**A pending count carries no generation and no timestamp, so it cannot say whether it belongs to a
launch that is still alive or to one that died.** §4 resolves as much of that as the evidence
allows — `Boot::InFlight` defers the decision — but `active` is written *after* `load_mods`
returns (`natartos_loader.c:457`), so a launch that dies inside the mod scan leaves the previous
launch's word in place, and `Completed` beside a pending count is then stale rather than
contradictory. Consequences: S-4 can only recognise a live launch that got as far as loading mods,
and every other pending count is treated as dead — which is the safe direction, since the wrong
answer there costs a needless restore rather than a hidden failure.

What settles it, cheapest first: the observation in `docs/STARTUP-MAP.md` §6 unknown 6 (a mod that
sleeps 40 s in `natartos_mod_init`, then `od -An -tu4 /data/.natartos_bootcount` before and after,
expecting `>= 1` and no `healthy*`), plus the timestamp the loader does not currently write. If the
counter is ever widened, a launch nonce is worth more than a timestamp: it makes "this count is
mine" answerable by comparison instead of by inference.

## 9 · Backend observations and confirmed recovery

`status` retains `platform.bootcount_pending` and adds `watchdog` for an observed pending
counter. `watchdog.reason_code` is `E_BOOTCOUNT_PENDING`, the same code used by the existing
unsafe-mutation gate. `watchdog.state` is `pending` on the first observation and `escalated` on
the second consecutive pending observation of the same serial and on subsequent pending
observations in that streak. Toolya returns a Boolean, so two observations can describe a single
launch. Two missing serials are treated as the same single connected headset. A clear or
unknown reading, a failed observation, absence, or a serial change ends the streak.
The streak lives in memory for the lifetime of the backend and includes observations from
guards and health polls. There is no separate startup poll.

Escalation is report-only. It preserves the counter and runs no automatic restore, counter clear,
safe-mode change, or start. An ordinary pending mutation still receives `E_BOOTCOUNT_PENDING`.
`next_action` implements the separate native-count rule in §4 and can produce an escalated
restore plan that stops before counter clear. The shipped observation path cannot supply its
numeric count, native boot word, or trusted backup and does not run that plan.

Confirmed `platform.recover` requires proof that the live tree verifies before touching the
counter. The existing Toolya status reports loader presence and a manifest version. Its
`backup` receipt proves copy fidelity and cannot prove that the copied live tree is sound.
The existing Toolya `recover` verb clears without verification. The backend therefore returns
`E_STATE_UNKNOWN` and leaves the counter pending. The dry run reports the same verification
requirement. Completion needs verification of the live tree and the clear in the same Toolya
operation. The direct Toolya verb and manual restore remain separate paths (§2).

**UNVERIFIED-DEVICE** for status sampling, recovery preconditions and counter read-back on a
headset, the effect of the safe flag on boot, actual restore, and power-loss behavior. ReplayTool
checks the wire code, streak, and refusal without contacting a device.
