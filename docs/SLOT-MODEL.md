# SLOT-MODEL — the A/B slots, and what they change about brick risk

Read-only collation of third-party evidence on the same hardware. Nothing on a device was touched
to produce this. The evidence tree is
`reference,research/goggles3-community/dji-goggles3-display-unit-master/` (`COMM` below); our own
claims cite `workorders/F-safe-install.md` (`F`) and `docs/` as usual.

**SPECIFIED** = a quoted file shows it, or a command in the source script reads/writes exactly that
key · **REPORTED-BY-SOURCE** = the community author states it from their own unit and we have not
reproduced it · **INFERRED** = a name or a neighbouring fact says it · **UNKNOWN** = nothing we hold
addresses it, and §6 names the one command that settles it.

The whole section rests on one fact about provenance: the community unit is a **display/donor unit**
carrying an engineering build on slot 1. A retail unit sold to a customer may ship with both slots
retail. Nothing below should be read as "your unit has an engineering fallback" — §5 is explicit
about that difference, and it is the difference that decides whether this is a safety net or only a
second copy.

## 1 · What the source says

| Claim | Grade | Where |
|---|---|---|
| The device has two full firmware slots — `system` / `system_2`, and the rest of the partition set suffixes the same way | REPORTED-BY-SOURCE | `COMM/README.md:37-39` |
| Slot state lives in named keys: `slot_1.status_active`, `slot_1.status_bootable`, `slot_1.status_successful`, same for `slot_2` | SPECIFIED — read and written by name | `COMM/set_active_slot.ps1:33-37`, `:70-75` |
| The keys are read and written with `unrd -g` / `unrd -s` | SPECIFIED | `COMM/set_active_slot.ps1:34`, `:65-70` |
| The booted slot is `ro.boot.slot_suffix` | SPECIFIED — the scripts refuse to run unless it matches their expectation | `COMM/set_active_slot.ps1:31`, `COMM/RUNBOOK.md:107` |
| Flipping slots is one write per slot plus `boot.mode none` | SPECIFIED | `COMM/set_active_slot.ps1:65-70` |
| **"nothing is irreversible until you flip the active slot AND reboot"** | REPORTED-BY-SOURCE | `COMM/RUNBOOK.md:58-60` |
| `bootarea.img` is the bootloader and flashing it is a hard-brick risk; the scripts never write it | REPORTED-BY-SOURCE | `COMM/flash_retail_to_inactive_slot.ps1:28-29`, `COMM/README.md:284` |
| A boot that fails can be reverted without reflashing, by setting `status_active` back | REPORTED-BY-SOURCE | `COMM/RUNBOOK.md:163-166`, `COMM/README.md:290-293` |
| The same keys carry an OTA force flag and two counters: `force_ota`, `crash_counter`, `wipe_counter` | SPECIFIED — written by the slot script | `COMM/set_active_slot.ps1:67-70` |
| `status_successful` exists and is read but never written by these scripts | SPECIFIED — read at `:36`, absent from the write plan | `COMM/set_active_slot.ps1:33-37` |
| `unrd` exists on a **retail** unit | **UNKNOWN** | — §6 |

The four writes in the flip, verbatim from `COMM/set_active_slot.ps1:65-70`:

```sh
unrd -s slot_1.status_active 0
unrd -s slot_2.status_active 1
unrd -s boot.mode none
unrd -s force_ota no
unrd -s crash_counter 0
unrd -s wipe_counter 0
```

Two of those are not about slots at all. `force_ota no` clears a pending-OTA request, and
`crash_counter 0` / `wipe_counter 0` are the vendor's own left-over-recovery counters. A slot flip
that leaves them set is a flip into a slot the bootloader still considers suspect.

## 2 · Why this matters more than the backup

Our install path writes three things into `/vendor/natartos` and one process into `/data`
(`F` §1, §4). None of those is a bootloader, so none of them is unbootable on its own — the loader
is, and that is exactly why the loader is the first item in every restore order.

The slot model adds a layer the backup cannot: **a whole second firmware image that was never
touched by our writes.** If the vendor tree on the booted slot reaches a state where the loader
panics before `inject.sh` can be prevented from running, the backup path needs a shell to run the
restore — and a device that panics on every boot never gives one. A slot flip does not need a
shell on the booted slot: it needs `unrd`, which is the vendor's own tool and, per §6, is the one
thing here not yet confirmed on retail.

So the two mechanisms are not redundant, and neither replaces the other:

| Failure | Backup + restore (§4 of `F`) | Slot flip |
|---|---|---|
| Loader broken, device still boots far enough for adb | yes — restores the three files and clears the flag | also yes, and it restores the vendor tree wholesale |
| Loader panics before our process can be stopped | **no shell to run the script in** | yes, if `unrd` is reachable from the bootloader's fallback path |
| `/vendor` filesystem damage, partition-level | no — the backup was taken from the same filesystem | yes, the other slot has its own copy |
| A write that was correct but wrong for this build | yes | yes |

The row that matters is the second one, and it is the row nobody has tested. §6 lists it.

## 3 · What the model says about our own writes

Three consequences for the install path as written.

1. **Our writes never reach a slot's boot decision.** `inject.sh`, `natartos_loader.so`,
   `manifest.json`, `apps/*`, `icons/*` all live under `/vendor/natartos`, which is a directory
   inside the running slot's vendor partition. Nothing we ship writes `status_active`,
   `status_bootable`, `boot.mode` or any partition image. So our install cannot switch slots, and
   the brick surface in `F` §2 (B-1…B-9) is unchanged by this document. What changes is the
   **recovery** half.
2. **A slot flip is not a rollback, it is a time machine.** The other slot is whatever firmware it
   was last flashed with — on the community unit that is the engineering build. Flipping to it does
   not undo an install into `/vendor/natartos` on the *other* slot; it boots firmware that has
   never seen our files. That is a recovery, and it is also a downgrade: the pins in
   `docs/FIRMWARE-PIN.md` are written against one build, and the pin check (P-3) fails on the
   engineering slot. Expected, and it must be expected before it happens, not after.
3. **The slot model gives P-3 a second source.** `F` §3.0 corrects P-3: `ro.build.display.id` can
   report a staged update rather than the booted build. `ro.boot.slot_suffix` cannot — it is set by
   the bootloader for the boot in progress. Reading both, and refusing when the slot's own
   `status_successful` is not set, is a stronger identity check than either property alone.

## 4 · The counters are part of the model

`crash_counter` and `wipe_counter` are written by the vendor's own slot script, which means they
are load-bearing for the bootloader's decision. Two things follow:

- **A preflight that reads `bootcount` and stops there is reading the wrong counter.** `bootcount`
  (`/data/.natartos_bootcount`) is ours; `crash_counter` is the vendor's, and the vendor's is the
  one that decides whether the next boot is allowed to be a normal boot.
- **`F` §5's watchdog and the vendor's counters have to agree.** Our counter is cleared after a
  verified restore. If the vendor's `crash_counter` is left non-zero by the same failure that set
  ours, clearing ours leaves the device still flagged. The preflight check for both is a gap in the
  work order, not a defect in this document.

## 5 · The unit you actually own

This is the part that decides whether §2's second row is real.

- On the community **display unit**, slot 1 holds an engineering build and is treated as
  untouchable. That gives them a fallback that was shipped by DJI and never written by them.
- On a **retail** unit, we hold no evidence that slot 1 is anything but retail. It would still be a
  complete firmware image that our writes never touched, which is enough for the third row of §2's
  table. It is **not** a fallback with different characteristics, and it will not run a build the
  pins accept.
- **Do not assume the community unit's slot roles transfer.** The one thing that must be measured
  before any recovery plan depends on it is which build each slot holds on the unit in hand —
  `getprop ro.build.version.incremental` while booted on each. That is a read, it costs one reboot,
  and it is the difference between "we have a fallback" and "we have a copy of the same firmware".

## 6 · What settles the unknowns

Four reads and one write-pair. All of them cost nothing and none of them touches a partition.

```sh
# 1. do the slots exist at all on this unit?
adb shell ls /dev/block/by-name/ | grep -E 'system(_2)?|vendor(_2)?'

# 2. is the vendor's slot tool present on retail firmware?  (settles the biggest UNKNOWN)
adb shell which unrd; adb shell unrd 2>&1 | head -5

# 3. what does each slot claim about itself, and which is booted?
adb shell getprop ro.boot.slot_suffix
adb shell unrd -g slot_1.status_active; adb shell unrd -g slot_1.status_bootable
adb shell unrd -g slot_1.status_successful
adb shell unrd -g slot_2.status_active; adb shell unrd -g slot_2.status_bootable
adb shell unrd -g slot_2.status_successful

# 4. the two counters, which are the vendor's and not ours
adb shell unrd -g crash_counter; adb shell unrd -g wipe_counter; adb shell unrd -g boot.mode
```

Then one measurement that needs a reboot per slot, and is the only way to answer §5:

```sh
# while booted on each slot in turn:
adb shell getprop ro.boot.slot_suffix
adb shell getprop ro.build.version.incremental
adb shell getprop ro.build.display.id
```

Record the three values per slot. Two identical `incremental` values mean there is no distinct
fallback on this unit and the slot model is a copy, not a net.

## 7 · What is NOT claimed here

- No claim that a slot flip recovers a device whose bootloader refuses to start — `bootarea` is
  never written by anyone in this tree, and that is deliberate.
- No claim that `unrd` survives a wiped `/data`. It is a reference component; the community scripts call
  it through a normal shell, so it needs a boot that reached a shell to be useful.
- No claim that the retail `status_successful` semantics match the engineering build's. It is read
  by the vendor's script and never written by it, which means something else sets it — and that
  something is the boot that finished. Our preflight must treat a missing value as `UNKNOWN`, never
  as healthy.
