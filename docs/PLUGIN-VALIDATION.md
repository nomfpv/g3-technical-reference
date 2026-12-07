# Plugin validation — what the code actually accepts

Paths are relative to `reference/goggles-backend/`.

## 1. `plugin.validate` — order of checks

`plugin.validate` is served by `probe::report` (`src/dispatch.rs:357`), which is `probe::validate` (`src/probe.rs:106`) plus serialization. Request-level shape is checked first (`src/protocol.rs:96-103`): empty `path`, `path` containing NUL, or a `sha256` that is not 64 lowercase hex → `E_BAD_REQUEST`. Contract: `CONTRACT.md:96-99`.

| # | Check | Source | Failure code |
|---|---|---|---|
| 1 | Path opens as a regular file (symlinks followed, target must be a file, whole file read) | `src/probe.rs:124-127`, `src/probe.rs:15-25` | `E_PLUGIN_NOT_FOUND` |
| 2 | First 4 bytes are `\x7fELF` | `src/probe.rs:128-130` | `E_PLUGIN_NOT_ELF` |
| 3 | File is at least 20 bytes (header complete) | `src/probe.rs:131-133` | `E_PLUGIN_NOT_ELF` |
| 4 | `e_ident[4]==2`, `e_ident[5]==1`, `e_machine==183`, `e_type==3` | `src/probe.rs:134-142` | `E_PLUGIN_WRONG_ARCH` |
| 5 | `object::File::parse` accepts the section/dynamic tables | `src/probe.rs:144-148` | `E_PLUGIN_NOT_ELF` |
| 6 | A surviving dynamic symbol named `natartos_mod_init` with type `STT_FUNC` exists | `src/probe.rs:151-179` | `E_PLUGIN_NO_ENTRY` |
| 7 | Health signal absent → warning only (never fatal) | `src/probe.rs:182-184` | — |
| 8 | Sibling `.json` descriptor: absent → warning; present → must parse and be valid; other read errors → failure | `src/probe.rs:185-206` | `E_PLUGIN_DESCRIPTOR_INVALID` |
| 9 | Optional `sha256` argument equals `sha256(bytes)` | `src/probe.rs:207-209` | `E_PLUGIN_HASH_MISMATCH` |

Warnings, not failures: missing descriptor (`src/probe.rs:203`), no `natartos_health_signal` (`src/probe.rs:183`), descriptor `id` ≠ filename stem (`src/probe.rs:191-196`).

`plugin.install` re-runs the identical validator before any device work, and maps its `reason_code` straight through (`src/dispatch.rs:542-548`).

## 2. ELF requirements — exactly what is inspected

Header, compared as raw byte fields before parsing (`src/probe.rs:128-142`):

- `bytes[0..4] == 7f 45 4c 46` — magic.
- `bytes[4] == 2` — `ELFCLASS64`.
- `bytes[5] == 1` — `ELFDATA2LSB` (little-endian).
- `bytes[16..18]` as LE `u16 == 3` — `ET_DYN`.
- `bytes[18..20]` as LE `u16 == 183` — `EM_AARCH64`.
- length ≥ 20.
- Reported success values are literals: `abi:"natartos"`, `machine:"aarch64"` (`src/probe.rs:213-217`).

Symbol table — dynamic symbols only (`src/probe.rs:151`), each symbol must pass:

- `symbol.is_definition()` (`src/probe.rs:158`).
- binding `st_info >> 4` ∈ {1 (GLOBAL), 2 (WEAK)} (`src/probe.rs:159`).
- visibility `st_other & 3` ∈ {0 (DEFAULT), 3 (PROTECTED)} (`src/probe.rs:160`).
- `natartos_mod_init` needs `st_info & 15 == 2` (`STT_FUNC`) (`src/probe.rs:167-169`).
- `natartos_health_signal` needs `st_info & 15 == 1` (`STT_OBJECT`) and only suppresses a warning (`src/probe.rs:170-172`).
- Every symbol that passes the filter and starts with `natartos_` is reported in `exports`, sorted and deduplicated (`src/probe.rs:164-166`, `src/probe.rs:180-181`).

## 3. Deferred sidecar — the sibling `.json`

Path is `plugin_path.with_extension("json")` (`src/probe.rs:185`).

- Deserialized shape (`src/probe.rs:66-77`): `id:string`, `name:string`, `type:string` (renamed to `kind`), `menu:Option<Menu>` with `action:string`. The three scalars have no `serde(default)` and are therefore required; extra JSON keys are accepted and ignored.
- Validity (`src/probe.rs:78-86`): `valid_id(id)` (`src/protocol.rs:50-55` — non-empty, lowercase `a-z`, `0-9`, `_`, and `-` only after the first byte), `!name.trim().is_empty()` (whitespace-only rejected), `type` ∈ `app|tweak|theme|hook`, and `menu` absent/null or `action` ∈ `launch|toggle|submenu|info`.
- Absent (`io::ErrorKind::NotFound`): validation succeeds, `has_descriptor:false`, warning pushed (`src/probe.rs:201-204`).
- Malformed JSON or invalid fields: `E_PLUGIN_DESCRIPTOR_INVALID` (`src/probe.rs:188-190`). Unreadable/not-a-file: same code (`src/probe.rs:205`).
- Valid: `id` becomes the report id (`src/probe.rs:198`); raw bytes are preserved for later push (`src/probe.rs:211`, `src/dispatch.rs:563-569`).

Same `descriptor()` is reused by the package path, where absence is also tolerated but an reference `id` that disagrees with the descriptor is fatal (`src/package.rs:180-213`).

## 4. Manifest rules — `package::prepare`

Every rejection below is `E_PLATFORM_PACKAGE_INVALID` (`src/package.rs:111-117`, `CONTRACT.md:290`).

Manifest-level (`src/package.rs:125-135`):

| Requirement | Source |
|---|---|
| `schema == 1` | `src/package.rs:125` |
| `natartos_version` non-empty | `src/package.rs:126` |
| `init_rc` absent entirely (typed as free JSON but any value is fatal) | `src/package.rs:127`, `src/package.rs:94` |
| `loader` present (no `serde(default)`) with `device_path == "/vendor/natartos/natartos_loader.so"` | `src/package.rs:88`, `src/package.rs:128` |
| `files` contains an reference with `device_path == "/vendor/natartos/inject.sh"` | `src/package.rs:129-132` |
| `files`, `mods` default to empty when absent | `src/package.rs:92-94` |

Per reference, over `loader` then `files` then `mods` (`src/package.rs:139-175`):

| Requirement | Source |
|---|---|
| `file != "manifest.json"`, non-empty, not `.`/`..`, bytes all `[A-Za-z0-9_.-]` | `src/package.rs:143-150` |
| `allowed_remote(device_path)`: prefix `/vendor/natartos/`, every segment non-empty, not `.`/`..`, bytes all `[A-Za-z0-9_-.]` | `src/package.rs:151`, `src/package.rs:100-108` |
| `sha256` is 64 lowercase hex | `src/package.rs:152`, `src/protocol.rs:56-61` |
| `mode` ∈ `0644`, `0755` | `src/package.rs:153` (default `0644`, `src/package.rs:72`, `src/package.rs:81-83`) |
| `file` unique across all references | `src/package.rs:154` |
| `device_path` unique across all references | `src/package.rs:155` |
| `id` empty or `valid_id` (`name`, `default` never inspected) | `src/package.rs:156` |
| canonicalized source stays under the package root | `src/package.rs:160-163` |
| on-disk bytes hash equals declared `sha256` | `src/package.rs:164-167` |
| loader only: length ≥ 20 and header `\x7fELF\x02\x01` with `e_type==3`, `e_machine==183` | `src/package.rs:168-174` |

Normalization after the loop: descriptor siblings are staged and hashed (`src/package.rs:191-216`), descriptor `device_path` gets its extension swapped to `.json` (`src/package.rs:201-204`), mode forced to `0644`, `id`/`name`/`default` cleared (`src/package.rs:206-209`), descriptors appended to `files` (`src/package.rs:216`), and the rewritten manifest is written into the stage (`src/package.rs:218-223`).

## 5. Not checked

- No ELF inspection of any non-loader reference: the header test is gated on `device_path == "/vendor/natartos/natartos_loader.so"` (`src/package.rs:168`). `inject.sh` and all `files`/`mods` are content-hash-checked only.
- `e_ident[6]` (EI_VERSION), `e_ident[7]` (OSABI) and `e_version` in the plugin header are never compared (`src/probe.rs:128-142`).
- Symlinks are followed, not refused — plugin and descriptor may resolve outside the given directory (`src/probe.rs:16-24`).
- No file-mode, ownership, or size ceiling on the plugin read path (`src/probe.rs:15-25`).
- `Manifest` sets no `deny_unknown_fields` (`src/package.rs:84-95`), so a misspelled key is silently dropped by `serde_json::from_slice` (`src/package.rs:124`) and absent from the rewritten manifest (`src/package.rs:218-223`).
- Duplicate descriptor file names are silently skipped rather than rejected (`src/package.rs:195-197`).
- Descriptor fields beyond `id`/`name`/`type`/`menu.action` are never read, only carried as bytes (`src/probe.rs:66-86`, `src/probe.rs:211`).
- The staged manifest's own `sha256`/`mode` for the rewritten `manifest.json` are never declared or re-verified downstream (`src/package.rs:218-223`).
- Descriptor-vs-filename mismatch is a warning in `plugin.validate` (`src/probe.rs:191-196`) and no check at all in the package path.
- Duplicate dynamic symbol names collapse into one export entry (`src/probe.rs:180-181`).

## 6. Contract versus code

No contradiction found between `src/probe.rs`, `src/package.rs` and `CONTRACT.md:96-150`, `CONTRACT.md:252-291`. Three places where the code is stricter than the contract text (documented above, not conflicts): the trimmed-name rule (`src/probe.rs:81` vs `CONTRACT.md:102`), the symbol binding and visibility filters (`src/probe.rs:159-160`, unmentioned in `CONTRACT.md:100`), and the `natartos_*` export dedup (`src/probe.rs:181`).
