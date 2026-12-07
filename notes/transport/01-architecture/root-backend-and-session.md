# Root backend and capability sessions — accepted revision, 2026-12-02

## Stage 1: reuse Toolya and verify its result

Stage 1 is integration of an existing public ADB-enable mechanism for E3T zv902,
not research into whether stock root is possible. Pin Toolya to commit
`62ad6ab50431ee711fc8c3356bfe6cfcd58458cf`:
https://github.com/grom-labs/toolya/tree/62ad6ab50431ee711fc8c3356bfe6cfcd58458cf

The upstream README reports stock root adbd, working firmware versions and loss
of ADB on reboot. These are upstream results, not tests performed on this user's
unit. Unit verification remains necessary; discovering a new escalation does not.

The neighboring display-unit repository distinguishes its engineering-unit
upgrade procedure from retail ADB enablement. Do not import its flash scripts:
https://github.com/ggurov/dji-goggles3-display-unit/blob/master/RETAIL_ROOT.md
wtfos is related framework experience for older goggles, not proof of G3 ABI
compatibility: https://github.com/fpv-wtf/wtfos

One app carries pluggable root backends above USB/protocol operations. Their
output is an attempt outcome followed by independent capability verification.
Keep the existing `LaunchBackend` in g3-dcs unchanged: it assumes root and is
not the privilege-acquisition API. JSON transport primitives remain host-side.

## Source integration and AGPL

For this private, local application, link the pinned native `toolya-core` into
the app behind `g3-root-toolya`. There is no need to invent a process boundary
as a licensing workaround. AGPL section 2 permits private use and modification;
section 13 concerns modified versions used through remote network interaction.
This app does not expose a network service.

If the combined executable is later conveyed, plan on AGPL coverage for the
combined work under sections 5–6, with corresponding source, applicable build
and installation materials, original notices and modification notices. A change
of distribution scope needs that review before release. A subprocess alone is
not a blanket exemption: the relationship between the programs matters.

Toolya's package metadata says `AGPL-3.0-or-later`. Its NOTICE also imposes an
attribution term under section 7(b): preserve `toolya — https://toolya.dev`, the
NOTICE, and the attribution in version/about notices where displayed. The CLI's
new `--version` output includes it. Do not relabel upstream code as external.

Source snapshots and hashes are under `07-references/upstream/toolya`. The
native vendored core retains the three original Rust files, LICENSE and NOTICE.
Only its Cargo manifest changes: local metadata, native library only, no optional
WASM dependency. The upstream manifest and modification record are retained.
No upstream executable has been run.

The general Toolya CLI is not the runtime dependency. At the pinned revision it
includes a telemetry path, HTTP dependencies and commands beyond ADB enablement.
The pure core has no I/O. Implement direct USB transport around its enable plan
and use direct USB ADB afterwards. Do not spawn adb.exe, start an ADB TCP server,
serve a local website, download mods, switch to RNDIS or import SELinux patches.
The inspected CLI's `--no-telemetry` is useful for manual comparison, but removing
the network-capable CLI from this application's dependency graph is stronger.

## Protocol and enable boundary

Toolya builds a different header dialect: its source uses HOST 0x2a and its own
sequence/ack layout. These are not replacements for the SPECIFIED vendor companion
codec or explanations of that codec's opaque bytes 7/8. Keep both serializers
separate. No changes were made to g3-duml, its CRCs or its geometry.

The adapter exposes upstream's handshake and primary enable packet. Fallback
candidate scanning is excluded by default; it requires explicit selection and
firmware-specific validation. It is an active command sequence, not passive
discovery. The upstream known packet is a regression fixture, not evidence that
the local unit accepted it. `g3ctl toolya-plan` only prints the plan.

A future native executor must require an explicitly selected physical target,
matching descriptors and the validated handshake. Upstream's CLI chooses the
first matching VID/PID; do not copy that selection policy. Resolve endpoints
from descriptors, not interface-number guesses, and diagnose driver bindings
before transmission. Initial DUML and subsequent ADB functions may need different
Windows bindings. Package driver inputs offline; do not replace the composite
parent driver indiscriminately.

Upstream's `send_and_wait` and scan treat general write/read errors as enable
success. In this application they mean a transition to inspect, never a trusted
session. Distinguish access denied, busy, timeout and actual disappearance.
Release claims, wait a bounded time for the same selected physical target, locate
its ADB function, open direct USB ADB and verify actual commands. Re-enumeration
alone is insufficient. Ambiguous outcomes must not cause automatic replay or
automatic fallback escalation. Already-enabled ADB goes directly to verification.

## Capability verification

`g3-session` owns the command transport and records:

- Physical USB path and USB serial, distinct from Android/production serials.
- Connection generation, effective UID, SELinux domain and enforcement state.
- Product/build and kernel boot ID.
- A direct USB command channel demonstrated by a fresh host nonce round-trip.
- Writable executable location only after a separate native probe.
- Reconnection behavior as untested until a dedicated reconnect test exists.

The verifier requires known command exit status, bounded replies and deadlines.
It reads boot ID and domain around the other checks to reject mixed observations.
The target must have a nonempty pin; product/build must match expectations.
SELinux Enforcing is recorded and accepted, not disabled. UID 0 grants no implicit
execution, mount, input, video, HUD, persistence or recovery capability.

For writable execution, a native transport must create a new private scratch
directory under `/data/local/tmp`, reject preexisting files/symlinks, write a
reviewed native helper for the observed device ABI, verify its digest and execute
the binary directly. It must return the nonce, actual euid and SELinux domain and
clean up its owned files. A script interpreted by sh, chmod success or `test -x`
does not prove native execution. The verifier checks the report and revalidates
the session afterwards. Unsupported/denied probes grant nothing.

The native helper and transport are not implemented in this change. Failure to
read required evidence is an explicit verification failure, not a permissive
default. A challenge provides freshness/correlation against accidental stale
output; it does not remotely attest a hostile kernel. Session trust is scoped to
the selected local device and audited host transport.

Before each consequential operation, revalidate binding, boot and context on the
same transport. A failed revalidation or disconnect invalidates previous proofs.
Reopening USB requires a new verified session. Physical-port/serial continuity is
an operational anti-swap check, not cryptographic device authentication. If a
firmware changes its USB serial across modes, add an explicitly verified mapping;
do not equate unrelated identifiers or silently relax the pin.

## Milestones and acceptance

1. Reuse Toolya's pinned enable path, implement direct USB/ADB and independently
   verify a capability session on the user's unit. No stock escalation research.
2. Run an independent broker and one heartbeat worker; prove crash, hang and
   resource-limit behavior while stock operation continues.
3. Validate recovery access and a boot anchor independently; test persistence
   across reboot, with plugins disabled until explicitly enabled.
4. **Video/HUD adapter: separate milestone with explicit risk acceptance before
   live hot-path integration.** A bridge inside DJI's display/video process can
   crash that process. Heartbeat isolation proves none of the bridge's safety.
   Define bench latency/drop budgets, disable/recovery behavior and stock-video
   failure tests before integrating. Do not fold this into milestone 2 or 3.

The second milestone may precede persistence. Never interpret ADB re-enable after
reboot as proof the on-device daemon persisted. No enforcement bypass or partition
write is part of Stage 1 integration.

## Checklist and staging corrections

Use `06-build/g3ctl/tools/discover-device.sh` inside the existing device shell,
capturing output on the host. It uses PATH applets (normally Android toybox),
records missing commands and preserves permission errors. The vendor's embedded
`/system/xbin/busybox` strings remain static evidence about its script; they are
not proof that BusyBox exists on this unit.

The earlier checklist already labels most uncertain claims INFERRED/UNTESTED.
The substantive corrections are to its implications, especially its outcome
table: plaintext is not proof of absent signature policy; finding a decryption
key does not grant signing authority; absent mappings do not prove encryption;
mutation failures do not isolate a cause without controls. Preserve the existing
provenance labels rather than claiming the research plan presented hardware results.

`stock.stage.begin/chunk` assemble a host temporary file. Only commit reaches the
device transfer engine. Neither commit nor transfer success proves a persistent
install or an irreversible operation. Evaluate damage at the actual device writes
and startup changes. Do not describe the host staging interval as a flashing window.
