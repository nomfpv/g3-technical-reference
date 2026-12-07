# g3 terms — what they oblige, and what we do instead

Source: `docs/source/g3-terms.txt` (verbatim capture, 2026-12-07). g3 is the
external plugin vendor on the same hardware. Their terms are not our contract;
they are the reference for two things: what we must never touch, and where our
design deliberately answers a risk they only warn about.

Paths below are repo-root relative. "We" means g3workbench.

## 1. The one prohibition that binds us

> "Do not redistribute paid packages or access credentials, impersonate another
> account, or bypass another person's licence."

**Verdict: comply, permanently.** No g3 binary, plugin package, token or account
credential may enter `dist/`. Checked on 2026-12-07: `find dist -iname "*g3*"`
returns nothing; the package carries `g3workbench.exe`, `g3workbench-backend.exe`,
`g3workbench-device.exe` (Toolya), and `runtime/natartos-dist` only. The carved
`g3Companion-Windows-x64.exe` lives under `reference,research/` as evidence and
must stay there — `scripts/package-release.ps1` must never learn that path.

## 2. Their open-source carve-out protects our toolchain

> "Nothing here restricts rights granted by applicable open-source licences or
> mandatory rights concerning interoperability, study, lawful modification, use or
> transfer."

**Verdict: no conflict.** Toolya and natartos are AGPL-3.0 from grom-labs, a
different vendor. Our obligations there are unchanged by g3's terms: keep the
licences and the `toolya — https://toolya.dev` attribution, offer source on
conveyance.

## 3. What they charge for, and what we ship free

Their list prices, from `docs/source/g3-announcements.txt`: Native Video Output
$100, PiP $50, Mobile Bitrate $30, Simulator $20, Custom Fonts $10. One token per
goggles pair; transfer of a token requires manual review.

**Verdict: depart by design.** g3workbench has no token, no account and no per-device
fee. That is a product decision, not a licence problem — but it means we may never
reimplement their paid plugin binaries, only the mechanisms.

## 4. Their risk warnings are our feature list

> "Installing, updating or removing it can fail … Possible consequences include loss
> of settings or data, unavailable features, an unusable device … Recovery is not
> guaranteed in every situation."
> "Do not install, update or test software while flying."

**Verdict: mirror the warning, answer the risk.** Lane F exists because of this
paragraph: read-only preflight with nine rows and a fail-closed `GATE CLOSED`,
verified backup before the first reference write, safe mode asserted device-side
before any byte lands, watchdog after. Their answer is a warning and a support
address; ours is a gate that refuses.

**Open item.** Neither clause is in our `dist/g3workbench/START HERE.txt` today: it
covers launch, the flight-log baseline, recovery and removal, and says nothing about
charging the headset or about installing while flying. Two lines to add, quoted from
their wording.

## 5. Their identity gate is weaker than ours on one axis, stronger on another

They gate on `(ro.product.device, ro.build.version.incremental)` against a compiled
allowlist of four pairs, plus six required `sys_perf_common.conf` values and one
`emmc_index` byte. We pin `1600`/`38460` on the same properties (`docs/FIRMWARE-PIN.md`).

**Verdict: mirror the shape.** Their sys_perf and `emmc_index` checks exist for the
log-rotation injection path they use; we do not use that path, so those checks are
not ours to copy. Our addition is the pin refusal at the dispatch boundary, which
they also do but with a different failure surface.

## 6. The clause that is really about us

> "An indefinite software licence does not itself guarantee that these online
> services will operate forever … If we plan permanent closure of an essential
> online service, we will give at least 90 days' notice."
> "We do not promise an offline installation or recovery method that has not been
> supplied."

**Verdict: this is the competitive argument, and it is true of our design.** Their
install path needs an account and a live service; ours runs from a folder with no
network. Every one of their 90-day notices is an argument for the offline package.
Record it here so it is not rediscovered as a surprise when a customer asks.

## 7. Disclaimer we must carry too

> "g3 is not supplied, approved or endorsed by DJI."

**Verdict: copy — and we have not.** Checked on 2026-12-07: `dist/g3workbench/README.md`
contains no occurrence of `DJI`, `endors` or `affiliat`, and `START HERE.txt` has
none either. The package ships without any statement of independence from DJI. That
is a gap to close before the release is handed to anyone else, and an endorsement
claim remains the one sentence that could end the project.

## 8. Not applicable

Support SLAs (three business days), Creem checkout, withdrawal rights, consumer
guarantees, account closure, and the 18-year eligibility rule apply to a paid
account service. g3workbench has no accounts and takes no payment; nothing in this
document creates those obligations, and none of it should be quoted to a user as
if it did.
