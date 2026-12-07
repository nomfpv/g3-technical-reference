# Plugin ABI quick reference — writing a natartos mod today

One page. Every row is grounded in tool output from this tree; nothing here is re-derived from another doc.
Grades: **SPECIFIED** = the quoted output shows it · **INFERRED** = names/neighbours/firmware semantics only · **UNKNOWN** = the check that settles it is named in §10.

## 0. Citation keys

| Key | Path (relative to repo root) |
|---|---|
| `loader.c` | `reference/goggles-backend/references/natartos-source/src/natartos_loader.c` (468 lines) |
| `common.h` | `reference/goggles-backend/references/natartos-source/include/natartos_common.h` (267 lines) |
| `O/` | `reference/goggles-backend/references/natartos-offline/` — the 7 shipped `.so` |
| `hw` | `reference/goggles-backend/target/plugin-sdk/hello_world.so` (2312 bytes) |
| `probe.rs` / `package.rs` | `reference/goggles-backend/src/` |
| `device.rs` / `inject.sh` | `reference/goggles-backend/integrations/toolya/` |
| tools | `/c/Program Files/LLVM/bin/llvm-{nm,readobj,objreadout,strings}.exe` |

Note: `C:\src\c-modules` exists but carries nothing for plugins — `ls -la include/` → `total 4` with no entries, and `grep -rl "natartos\|menu_entry" --include=*.c --include=*.h` over it → no hits. The only shipped header is `common.h`, and it is what `hw` compiles against (`Build-Hello.ps1`: `-Ireferences/natartos-source/include`). SPECIFIED.

## 1. ELF contract — what the loader's `dlopen` and the host validator require

| Requirement | Evidence (verbatim) | Grade |
|---|---|---|
| `ET_DYN` (e_type 3) | `hw`: `Type: SharedObject (0x3)` | SPECIFIED |
| `EM_AARCH64` (0xB7) | `hw`: `Machine: EM_AARCH64 (0xB7)` | SPECIFIED |
| ELFCLASS64 + ELFDATA2LSB | `hw`: `Class: 64-bit (0x2)` / `DataEncoding: LittleEndian (0x1)` | SPECIFIED |
| No `PT_INTERP` | validator: `fail!(PluginWrongArch, "ELF has a PT_INTERP program header")` (`probe.rs:155-157`) | SPECIFIED |
| No `DF_1_PIE` | `fail!(PluginWrongArch, "ELF has the DF_1_PIE dynamic flag")` (`probe.rs:174-181`) | SPECIFIED |
| `PT_LOAD` alignment 65536 | `hw` PT_LOAD `Alignment: 65536 ×3`; `O/mod_doom.so`, `O/hook_menu.so`, `O/natartos_loader.so` each `65536 ×2` | SPECIFIED |
| Entry symbol exported in **`.dynsym`** (not `.symtab`) | the loader calls `dlsym(handle, …)` (`loader.c:333`), which reads dynsym only | SPECIFIED |
| `st_other & 3 ∈ {0,3}` — DEFAULT or PROTECTED visibility | `!matches!(st_other & 3, 0 \| 3) → continue` (`probe.rs:196`); `hw` dynsym entry `Other: 0` | SPECIFIED |
| `STB_GLOBAL` or `STB_WEAK` | `!matches!(st_info >> 4, 1 \| 2) → continue` (`probe.rs:195`) | SPECIFIED |
| Build with `-fvisibility=hidden` **plus** `__attribute__((visibility("default")))` on the entry | `Build-Hello.ps1` passes `-fvisibility=hidden`; `plugin-sdk/hello_world.c:4` carries the attribute | SPECIFIED |
| `DT_NEEDED` is not required | all 7 `O/*.so` report `NeededLibraries [ ]`; `hw` too. `grep` for `DT_NEEDED` in `probe.rs` = 0 checks | SPECIFIED |
| ELF class/data/machine are re-checked bytewise before parse | `bytes[4] != 2 \|\| bytes[5] != 1 \|\| …e_machine != 183 \|\| …e_type != 3` (`probe.rs:137-146`) | SPECIFIED |
| `e_ident[7]` (OSABI) and `EI_VERSION` | never compared — `probe.rs:137-146` reads idx 4,5,16,17,18,19 only | SPECIFIED absent |

## 2. Entry and optional symbols

| Symbol | ELF type seen | Exact signature | When called | Return |
|---|---|---|---|---|
| `natartos_mod_init` | `T … Function (0x2)` `Binding: Global (0x1)` `Size: 120` `Section: .text` (`hw`) | `int natartos_mod_init(void *(*resolve)(void *, const char *))` — `loader.c:331-332` declares `typedef int (*mod_init_fn)(void *(*)(void *, const char *))` and `:336` passes `dlsym` itself as the argument | once per launch, after your own `.init_array`, from `blr x9` at `0x734` — see §3a for the ordering and the `RTLD_DEFAULT` second call site at `0x7ac` | **discarded** — `:336` is a bare statement |
| `natartos_mod_register` | `Function (0x2)` (`O/mod_doom.so` 0x4b0, `O/hook_bitmap.so` 0x9d0, `O/hook_menu.so` 0x25d0) | same shape (`loader.c:375`) | after the whole directory scan, once per **retained** handle (`loader.c:374-384`, called at `:455`) | **discarded** |
| `natartos_health_signal` | `Object (0x1)` `B` at `0x20070` (`O/hook_overlay.so`) | 4-byte `volatile unsigned int` (`loader.c:340-341` cast); object, not a function | resolved during the scan for the **first** exporter only (`loader.c:339-346`); read once at +30 s: `> 0` → `healthy`, else `healthy-alive` (`:251-257`) | n/a |

- **SPECIFIED**: `hw`'s entry is the only defined dynsym besides a section symbol — `llvm-readobj --dyn-symbols hw` → `Symbol { Name: natartos_mod_init (1) Value: 0x102A0 Size: 120 … Type: Function (0x2) Section: .text (0x6) }`, and `llvm-nm -D --defined-only hw` → `00000000000102a0 T natartos_mod_init`.
- **SPECIFIED**: a plugin need not implement the entry at all. `llvm-nm -D --defined-only O/hook_bitmap.so` = `natartos_mod_register`, `open`, `open64`, `openat`, `openat64` — no `natartos_mod_init`.
- **SPECIFIED contradiction**: the host validator makes the entry mandatory anyway — `fail!(PluginNoEntry, "Dynamic symbols lack a defined natartos_mod_init function")` (`probe.rs:210-215`). So the *shipped* `hook_bitmap.so` would be rejected by `plugin.validate` (`E_PLUGIN_NO_ENTRY`) while the *loader* loads it. Export a stub `natartos_mod_init` if you want `plugin.install` to accept your `.so`.

## 2a. `natartos_menu_entry` — exact layout and `sizeof`

Defined once, at `common.h:252-261`. Seven members, six of them pointers:

| Offset | Member | Type | Bytes |
|---|---|---|---|
| 0 | `id` | `const char *` | 8 |
| 8 | `name` | `const char *` | 8 |
| 16 | `subtitle` | `const char *` | 8 |
| 24 | `icon_path` | `const char *` | 8 |
| 32 | `command` | `const char *` | 8 |
| 40 | `on_action` | `void (*)(void)` | 8 |
| 48 | `priority` | `int` | 4 |
| 52 | — | **tail padding** | 4 |

**`sizeof(natartos_menu_entry)` = 56 bytes on aarch64.** Six 8-byte members take 0..47, `priority` sits at 48..51, and 4 pad bytes bring the struct up to its own 8-byte alignment. The same definition is **56 on x86-64** (8-byte members, 8-byte alignment — identical layout), and **28 on arm32**, where every member is 4-byte aligned: 6×4 + 4 = 28 with align 4 and no padding at all. `NATARTOS_MAX_MENU_ITEMS` is 8, so an array is 448 bytes (aarch64/x86-64) or 224 (arm32).

SPECIFIED by compiling, not by arithmetic — `_Static_assert` on `sizeof` plus all seven `offsetof`s, against the real header:

```
$ clang --target=aarch64-linux-gnu -std=c11 -O2 -ffreestanding -fno-builtin -fPIC -nostdlib \
      -c -Ireferences/natartos-source/include a64.c -o a64.o
COMPILED OK (all static asserts held)          # sizeof==56, offsets 0,8,16,24,32,40,48

$ llvm-nm --print-size a64.o
0000000000000000 0000000000000038 B sz_size      # sizeof(natartos_menu_entry) = 0x38 = 56
0000000000000038 0000000000000008 B sz_align     # _Alignof                    = 8
0000000000000040 00000000000001c0 B sz_arr       # entry[NATARTOS_MAX_MENU_ITEMS] = 0x1c0 = 448
0000000000000200 0000000000000030 B off_prio     # offsetof(priority)           = 0x30 = 48
```

Same struct body, other ABIs (`clang -c` for each target, symbols sized by `llvm-nm`):

| target | `sizeof` | `_Alignof` | array[8] | `offsetof(priority)` |
|---|---|---|---|---|
| `aarch64-linux-gnu` | `0x38` = **56** | 8 | `0x1c0` = 448 | `0x30` = 48 |
| `x86_64-linux-gnu` | `0x38` = **56** | 8 | `0x1c0` = 448 | `0x30` = 48 |
| `armv7-linux-gnueabihf` | `0x1c` = **28** | 4 | `0xe0` = 224 | `0x18` = 24 |

`common.h` as a whole only compiles for aarch64 — its `sys_*` wrappers pin `x0`–`x8` in `__asm__`, so any other target dies with `unknown register name 'x0' in asm`. The arm32/x86-64 numbers above therefore come from the struct body copied verbatim out of `common.h:252-261`.

**Confirmed against a real consumer.** The loader never touches this struct — it only hands `dlsym` to your entry (`loader.c:336`). The consumer is `O/hook_menu.so`'s `natartos_menu_register` at `0x11d0`, and it reads the caller's struct at exactly these offsets: `ldr x5,[x0]` (id), `ldr x10,[x0,#0x8]` (name), `ldr x2,[x11,#0x10]` (subtitle), `[x11,#0x18]` (icon_path), `[x11,#0x20]` (command), `ldr x2,[x11,#0x28]` (on_action), `ldr w1,[x11,#0x30]` (priority — a **32-bit** load at 48). Bytes 52..55 are never read: the padding is ABI-visible but unused. Capacity agrees with the header — `ldr w8,[x12,#0x8]; cmp w8,#0x7; b.gt` (`0x11f4-0x11fc`) cuts off at 8 items. It returns `-1` for a NULL entry, NULL `id` or NULL `name` (`cbz x0/x5/x10 → 0x1adc: mov w0,#-1; ret`).

**Correction to the old §10 claim**: `g_slots` was **never** an array of `natartos_menu_entry`. `llvm-nm --print-size O/hook_menu.so` → `0000000000060070 0000000000002540 b g_slots`, i.e. `8 × 0x4A8` — hook_menu's own internal slot record, stride literal at `0x1254` (`mov w3,#0x4a8`) and `0x1244` (`add x4,x4,#0x4a8`). It holds fixed-size char arrays copied out of your entry: id at `+0x0`, name at `+0x40`, subtitle at `+0x80`, icon_path at `+0xc0`, command at `+0x140`. `0x2540 / 0x4A8 = 8` exactly, so the old "does not divide evenly" premise was simply wrong.

**What this means when you write a menu mod**: don't hand-roll the struct; include `common.h` or copy it verbatim. Your strings are copied and truncated per field — 63 chars for `id`/`name`/`subtitle` (`cmp x0,#0x3f` at `0x1298`, `0x12d0`, `0x1308`), 127 for `icon_path` (`#0x7f` at `0x1340`), 511 for `command` (`#0x1ff` at `0x1378`) — so the pointers need not outlive the call, but the 9th registration is dropped.


## 3. How the loader finds and loads a plugin

`natartos_loader.so` is constructor-only: `__attribute__((constructor)) static void natartos_init(void)` (`loader.c:403-404`); its dynsym table holds no defined symbol at all (`llvm-nm -D --defined-only O/natartos_loader.so` → empty output) and `.init_array` is 8 bytes (`--dynamic-table`: `INIT_ARRAY 0x1FE80`, `INIT_ARRAYSZ 8`).

| # | Step | `loader.c` | Log line it writes |
|---|---|---|---|
| 1 | Gate: `/proc/self/cmdline` must contain `dji_glasses`, else return immediately | `:388-401`, `:405` | — |
| 2 | `openat`+`read` 4 bytes of `/data/.natartos_bootcount`; safe if `count >= 5` or `/data/.natartos_disabled` exists | `:189-196`, `:416-424` | `SAFE MODE: boot count >= threshold` / `SAFE MODE: kill-switch active` |
| 3 | Write `count+1` (unconditionally, before any mod) | `:427` → `:198-203` | — |
| 4 | Safe mode: `write_status("safe")`, return, **no mods** | `:430-435` | `mods skipped, running stock` |
| 5 | Resolve `dlopen`/`dlerror`/`pthread_create` by `dlsym(RTLD_DEFAULT, …)`; failure → `write_status("error")`, return | `:231-238`, `:438-443` | `FAIL: cannot resolve dlopen/pthread` |
| 6 | `dlopen("libdl.so", RTLD_LAZY\|RTLD_GLOBAL)` so mods can resolve `dlsym` | `:446` | — |
| 7 | `getdents64` over `/vendor/natartos/mods`; `.so` suffix filter; build `<dir>/<d_name>` into a 256-byte buffer (longer names skipped) | `:282-292`, `:135-139`, `:300-307` | `mods: dir not found` |
| 8 | Opt-in: `faccessat("/vendor/natartos/enabled/<d_name>")` must succeed | `:317-326` (`MAX_MODS 16`, `PATH_BUF 256` at `:264-265`) | `check: /vendor/natartos/enabled/…` then `skip: <name>` |
| 9 | `dlopen(<abs path>, RTLD_LAZY \| RTLD_GLOBAL)` | `:329` | `load: <name>` |
| 10 | `dlsym(handle,"natartos_mod_init")` → call with `dlsym` | `:331-336` | `  init: <name>` |
| 11 | First `natartos_health_signal` wins | `:339-346` | `  health signal found` |
| 12 | Retain handle (max 16; the 17th is dropped) | `:348-349` | — |
| 13 | After the loop, `dlsym(handle,"natartos_mod_register")` on every retained handle → call | `:374-384`, `:455` | `  calling mod_register` |
| 14 | `write_status("active")`, then `pthread_create(health_thread_fn)` | `:457`, `:461` | `health thread started` / `health thread FAILED` |

- **Search order**: none. The path is absolute (`/vendor/natartos/mods/<d_name>`), so `LD_LIBRARY_PATH`, `DT_RUNPATH` and `ld.so.cache` are never consulted. SPECIFIED from `:304-307`.
- **The marker is keyed on the filename including `.so`**: `loader.c:317-319` copies `d->d_name` wholesale; the launcher and host agree — `inject.sh` does `name=${so##*/}; if [ -f "/vendor/natartos/enabled/$name" ]`, `device.rs:178` does `format!("{ROOT}/enabled/{basename}")`, `device.rs:81` reads `/vendor/natartos/enabled/{stem}.so`. SPECIFIED.
- **The same mods are also `LD_PRELOAD`ed** (`inject-once.sh:22-28`), so step 9's `dlopen` returns the already-mapped object and does **not** re-run `.init_array`. Both sides use the same `enabled/` predicate — SPECIFIED (`inject-once.sh:26` vs `loader.c:321`). The "no re-init" half is guaranteed by POSIX `dlopen` semantics; see §3a for the call counts.
- **Global visibility**: `RTLD_GLOBAL` at `:329` puts every mod's exports into the process global namespace, reachable by later mods and by the app. SPECIFIED flags; INFERRED collision behaviour.

## 3a. Init ordering and call count, from the instruction reference

`O/natartos_loader.so`, `llvm-readobj -d`. This is the whole init path, in order:

| # | What runs | Address | Proof |
|---|---|---|---|
| 1 | the **loader's own** `.init_array[0]` → `natartos_init` | `0x900` | `.init_array` is a single 8-byte slot: `llvm-readobj --dynamic-table` → `INIT_ARRAY 0x1FE80`, `INIT_ARRAYSZ 8`; `.rela.dyn` → `0x1FE80 R_AARCH64_RELATIVE - 0x900`; section bytes `1fe80 00090000 00000000`. There is **no `DT_INIT`** |
| 2 | safe-mode gate, bootcount, then `dlopen("libdl.so", RTLD_LAZY\|RTLD_GLOBAL)` | `0xa50` (`mov w1,#0x101` at `0xa44`, `blr x2` at `0xa50`) | — |
| 3 | `load_mods()` | `0xa54` (`bl 0x4b0 <load_mods>`) | — |
| 4 | per enabled mod: `dlopen(<abs path>, RTLD_LAZY\|RTLD_GLOBAL)` | `0x6f8` (`mov w1,#0x101`) → `blr x2` at **`0x6fc`**, where `x2 = [x23+0x808] = 0x20818 = my_dlopen` | **your `.init_array` runs here**, inside `dlopen`, before it returns |
| 5 | `dlsym(handle,"natartos_mod_init")` | `0x710` (`bl dlsym@plt`; name string at `.rodata` `0xff8`) | — |
| 6 | **your `natartos_mod_init(dlsym)`** | **`0x734`** (`blr x9`; `x0` = `&dlsym` from GOT `0x1ffe0`, loaded at `0x72c-0x730`) | reached only after step 4 returned |
| 7 | after the whole scan: `dlsym(handle,"natartos_mod_register")` → call | `0xac4` (`bl dlsym@plt`) → `blr x9` at **`0xadc`** | loop over `g_mod_handles` at `[x19+0x820]`, count at `[x19+0x800]` |

**So: `.init_array` first, `natartos_mod_init` second — always.** Either your constructor already ran at process startup (you were preloaded), or it runs inside the `dlopen` at `0x6fc`. The entry call at `0x734` is never earlier. SPECIFIED from code order plus `dlopen` semantics.

Some shipped mods have a constructor and some do not — `INIT_ARRAY`/`INIT_ARRAYSZ 8` is present in `hook_popen.so`, `hook_overlay.so`, `mod_doom.so`, `mod_stream.so`, and absent (`grep -c INIT_ARRAY` = 0) in `hook_menu.so` and `hook_bitmap.so`. Both shapes load.

**Safe-mode trap.** The launcher preloads an enabled mod regardless of the bootcount (`inject-once.sh:26`), but the loader returns early at `0xb7c` (`cbnz w19, 0xb7c`, `w19` = safe_mode) *before* `load_mods` at `0xa54`. So a mod's `.init_array` can run while `natartos_mod_init` never does. **Put setup in the entry, not the constructor.** SPECIFIED from source. Where your preloaded constructor lands relative to the loader's `0x900` is `ld.so`'s preload init order, recorded in no ELF here — that residue is §10.

### Does the entry fire once or twice?

**Once per launch in the normal case — but there are two call sites and the second is a real double-call hazard.** SPECIFIED.

| Site | Instruction | Reached when | Argument passed |
|---|---|---|---|
| A — post-`dlopen` | `blr x9` @ **`0x734`** | `dlopen` returned non-NULL (`cbz x0, 0x780` at `0x704` not taken) and `dlsym` non-NULL (`cbz x0, 0x738` at `0x718` not taken) | `x0 = &dlsym` (GOT `0x1ffe0`) |
| B — `RTLD_DEFAULT` fallback | `blr x9` @ **`0x7ac`** | `dlopen` returned **NULL**, so `dlsym(0, "natartos_mod_init")` at `0x788`; `x0` is still `0` = `RTLD_DEFAULT` | `x0 = &dlsym`, same GOT slot |

A and B are mutually exclusive *for one directory entry*, so no single mod is called twice by its own pass. But B resolves `RTLD_DEFAULT` — **the first `natartos_mod_init` in the process global scope, not the mod whose `dlopen` failed** (the source says so: `/* dlopen failed — try RTLD_DEFAULT (LD_PRELOAD module) */`, `loader.c:351`). The loader exports no such symbol (`llvm-nm -D --defined-only natartos_loader.so` → empty), so that winner is the first preloaded mod that exports the entry. Therefore:

- all enabled mods healthy → each entry called **exactly once**, at A;
- one enabled `.so` that fails `dlopen` (corrupt, wrong arch, bad relocation) → **the preloaded winner's entry is called a second time, at B**, once per failing `.so`. **Make your entry idempotent** or guard it with a static flag.

## 3b. Interposition — `LD_PRELOAD` is the mechanism, not the `dlopen`

The shipped mods interpose **by symbol name**, which their exports show (`llvm-nm -D --defined-only`, `O/`):

| `.so` | interposing exports |
|---|---|
| `hook_bitmap.so` | `open`, `open64`, `openat`, `openat64` |
| `hook_popen.so` | `popen` |
| `hook_overlay.so` | `ioctl`, `duss_hal_display_push_frame` |
| `hook_menu.so` | `MxBindableAbstractMenu_Reload` (the vendor C++ symbol) |

That cannot come from the loader's `dlopen`. `inject-once.sh:22-28` builds `PRELOAD=/vendor/natartos/natartos_loader.so:$so` for every enabled mod and `export LD_PRELOAD` at `:28`, which puts those objects **earlier in the global lookup scope than libc** — that is why `open`/`popen` bind to them. The loader's `dlopen(<abs path>, RTLD_LAZY|RTLD_GLOBAL)` at `0x6fc` places the object *after* the executable and libc in the global scope and never revisits an already-bound GOT slot.

**Consequence for a plugin author**: a mod that the loader `dlopen`s but that is absent from `LD_PRELOAD` **cannot** interpose `open`, `popen` or `ioctl`; it can only supply symbols that nothing earlier in the scope defines. Ship interposing hooks as preloaded mods — i.e. keep the `enabled/<name>.so` marker in place, since that marker is what puts you in `LD_PRELOAD`. Grade: SPECIFIED that the mods reach the scope only via `LD_PRELOAD` and that `RTLD_LAZY|RTLD_GLOBAL` (`mov w1,#0x101`) is the only other load; the scope-ordering argument is standard ELF and INFERRED on this firmware.

The old §10 capture for this was **not runnable**: "mod present but its `enabled/<name>.so` absent from the `LD_PRELOAD` list" cannot occur, because the same predicate gates both sides (`inject-once.sh:26` vs `loader.c:321`) — drop the marker and the loader skips the mod too. To actually upgrade the INFERRED to SPECIFIED, hand-edit the launcher to keep the marker but omit that `.so` from the `PRELOAD` string, then check whether the hook still fires (`/data/local/tmp/natartos.log`, plus `cat /proc/$(pidof dji_glasses)/maps`).

## 4. What happens on a missing or failing symbol

| Condition | Loader behaviour | Log | Probe check |
|---|---|---|---|
| `dlsym(handle,"natartos_mod_init")` == NULL | no call, **no message**, handle still retained at `:348` → the register pass still runs on it | nothing | `probe.rs:210-215` rejects it (`E_PLUGIN_NO_ENTRY`) |
| `dlsym(handle,"natartos_mod_register")` == NULL | skipped by `if (reg)` at `:379-381` | nothing | not checked |
| no `natartos_health_signal` | health thread still runs, reports `healthy-alive` (`:255-256`) | `health: process alive 30s, counter reset` | warning only: `warnings.push("no exported health signal")` (`probe.rs:219`) |
| the mod's own `dlopen` **fails** | falls back to `dlsym(RTLD_DEFAULT,"natartos_mod_init")` and calls **that** (`:351-360`) — i.e. whichever mod's entry happens to be globally visible, not necessarily this one's | `  preload: <name>` or `  FAIL: <name><dlerror>` | n/a |
| entry returns non-zero | ignored — `mod_init(dlsym);` at `:336`, no branch on the value | nothing | n/a |
| entry blocks | constructor never returns → `pthread_create` at `:461` never runs → bootcount stays `count+1`; five launches reach `count >= 5` and safe mode | nothing after `  init:` | `E_PLUGIN_NOT_LOADED` after the host's 60 s health deadline (`dispatch.rs:701`) |
| more than 16 enabled `.so` | 17th+ handle dropped by `if (g_mod_count < MAX_MODS)` (`:348`) — mapped, but never registered | nothing | n/a |

## 5. Sidecar metadata — the descriptor `.json`

| Property | Value | Evidence | Grade |
|---|---|---|---|
| Name | `<stem>.json`, sibling of `<stem>.so` | `path.with_extension("json")` (`probe.rs:221`); on device `/vendor/natartos/mods/{stem}.json` (`device.rs:78`) | SPECIFIED |
| Required members | `id`, `name`, `type`, `menu` | `struct Descriptor { pub id, pub name, #[serde(rename="type")] kind, pub menu: Option<Menu> }` (`probe.rs:72-86`) | SPECIFIED |
| `id` | must pass `valid_id` | `probe.rs:83` | SPECIFIED |
| `name` | `!d.name.trim().is_empty()` | `probe.rs:84` | SPECIFIED |
| `type` | one of `"app" \| "tweak" \| "theme" \| "hook"` | `probe.rs:85` | SPECIFIED |
| `menu` | `null`, or `{"action": "launch"\|"toggle"\|"submenu"\|"info"}` | `probe.rs:86-89` | SPECIFIED |
| Unknown members | silently dropped — no `deny_unknown_fields` anywhere in `Descriptor` | `probe.rs:72-86` | SPECIFIED |
| Device mode | `0644` | `device.rs:177` | SPECIFIED |
| Missing file | warning `"no descriptor"`, **not fatal** | `probe.rs:237-239` | SPECIFIED |
| `id` ≠ filename stem | warning only | `probe.rs:226-232` | SPECIFIED |
| Malformed JSON | fatal `E_PLUGIN_DESCRIPTOR_INVALID` | `probe.rs:224-226`, `:241` | SPECIFIED |
| Read by the loader? | **No.** `grep -c json loader.c` = `0` | — | SPECIFIED |
| Shipped examples | `{"id":"background","name":"Custom Background","type":"hook","menu":null}` … `{"id":"doom","name":"Doom","type":"app","menu":null}` | `O/*.json`, 76–96 bytes | SPECIFIED |

`plugin-sdk/hello_world.json` in full — the minimal valid descriptor:

```json
{"id":"hello_world","name":"Hello World","type":"tweak","menu":null}
```

## 6. Version and envelope fields

| Layer | Field | Value in this tree | Enforced by | Grade |
|---|---|---|---|---|
| package manifest | `schema` | `1` (int; `2`, `0`, `3` and `"1"` all rejected) | `package.rs:125`, tests `:386-399` | SPECIFIED |
| package manifest | `natartos_version` | `"v0.1.0"` (must be non-empty) | `package.rs:126` | SPECIFIED |
| package manifest | `loader.device_path` | pinned `/vendor/natartos/natartos_loader.so` | `package.rs:128` | SPECIFIED |
| package manifest | `files[]` must contain `/vendor/natartos/inject.sh` | yes | `package.rs:129-132` | SPECIFIED |
| package manifest | `gogglesctl_overlay` | `"one-shot-no-retry"` | **nothing** — no such field in `struct Manifest` (`package.rs:85-95`), so serde drops it | SPECIFIED |
| package reference | `sha256` 64 lowercase hex, `mode` ∈ {`0644`,`0755`} | loader `41aa8197…`, `0244`, `0755` | `package.rs:151-155` | SPECIFIED |
| ELF | `DT_SONAME` | `hello_world.so`, `natartos_loader.so`, one per shipped mod | `llvm-readobj --dynamic-table`; **not checked by anything** — the loader opens by absolute path | SPECIFIED present, SPECIFIED unchecked |
| ELF | any ABI/version number | **none exists** — no version symbol, no `.note` ABI, no `DT_*` version need (`hw` dynamic table has 8 entries, all SONAME/hash/strtab/symtab) | `llvm-readobj --dynamic-table hw` | SPECIFIED absent |
| validator report | `"abi": "natartos"` | constant string, **not read from the file** | `probe.rs:250` | SPECIFIED |
| runtime banner | loader identity | `"=== natartos loader v2 ==="` written to the log at every start | `loader.c:408` | SPECIFIED |
| binary identity | loader sha256 | `41aa8197741560612efa0483e24b15851bd07d502abb0287ddde0056fa85214e` | `O/manifest.json` `loader.sha256` | SPECIFIED |

There is **no numeric ABI version handshake**. A plugin cannot ask the loader what version it is: the constructor signature carries one function pointer and nothing else.

## 7. What a plugin may call back into

**SPECIFIED**: the loader exports nothing. `llvm-nm -D --defined-only O/natartos_loader.so` prints **no output**; `--dyn-symbols` shows only local section symbols plus one global undefined `dlsym`. So there is no `natartos_*` host API to resolve, no loader callback table, no logging function to call.

| What you can reach | How | Evidence | Grade |
|---|---|---|---|
| `dlsym` itself | handed to you as the sole argument; then usable for anything | `loader.c:336` passes `dlsym`; `libdl.so` is `RTLD_GLOBAL` at `:446` | SPECIFIED |
| anything already in the process global namespace (`libc`, `libduss*`, the DJI engine) | `resolve(RTLD_NULL, "<name>")` | `O/hook_menu.so` resolves by name `EwNewStringAnsi`, `EwCreateBitmap`, `EwLockBitmap`, `EwUnlockBitmap`, `EwNewObjectIndirect`, `CoreVerticalList_OnSetNoOfItems`, `MxBindableAbstractMenu_AddItemFromData`, `__vmt_DuThemedControlsMoreMenu`, `__vmt_ResourcesBitmap`, `system` (`llvm-strings -n 6`) | SPECIFIED |
| `RTLD_NEXT` interposition | call `resolve((void *)-1, "name")` | `O/hook_overlay.so` strings: `WARN: push_frame not found via RTLD_NEXT`, `real push_frame=` | SPECIFIED |
| other mods' exports (because every mod is `RTLD_GLOBAL`) | `resolve(RTLD_NULL,"natartos_menu_register")` | `O/hook_bitmap.so` imports neither, but calls it — string `natartos_menu_register` present, and `O/hook_menu.so` exports it at `0x11d0`; `O/mod_doom.so` logs `menu_register not found` when absent | SPECIFIED |
| nothing from the loader | — | see above | SPECIFIED |

Dependency direction, stated once: `natartos_menu_register` is a **mod-provided** symbol consumed by another mod (`common.h` `typedef int (*natartos_menu_register_fn)(const natartos_menu_entry *entry);`), not a loader entry point. If `hook_menu.so` is not installed, your menu items go nowhere — `O/mod_doom.so` handles that case by logging `menu_register not found`.

## 8. Alignment, threading, lifetime

| Rule | What it means for you | Evidence | Grade |
|---|---|---|---|
| Load alignment is 64 KiB | build with `-z max-page-size=65536`; `hw` PT_LOAD `Alignment: 65536` ×3 and every sampled shipped `.so` matches | `--program-headers` | SPECIFIED |
| No struct crosses the loader boundary | the only argument is one function pointer, so there is no layout/alignment/padding negotiation with the loader at all | `loader.c:331-336`; `hw` dynsym has exactly one entry symbol | SPECIFIED |
| `natartos_menu_entry` alignment is a **cross-mod** contract, not a loader one | 7 members (`id`,`name`,`subtitle`,`icon_path`,`command`,`on_action`,`priority`), natural 8-byte alignment, **`sizeof` = 56** on aarch64 and x86-64, **28** on arm32 (§2a); array capped at `NATARTOS_MAX_MENU_ITEMS 8` = 448 bytes. `hook_menu.so`'s own array `g_slots` is `0000000000060070 0000000000002540` = 8 × `0x4A8` — an *internal* 1192-byte record type, not this struct, so it says nothing about this `sizeof` | `common.h:252-261`; `_Static_assert` compile of §2a; `llvm-nm -S --defined-only O/hook_menu.so` | SPECIFIED |
| Frame sidecar has a 64-byte header | pixels start at `mapping + 0x40`; `fb_shared` is `ftruncate64`'d to `0xFD2040` = 64 + 2×1920×1080×4 | `llvm-readobj fb_receiver` `4005f0: mov x1,#0x2040` + `movk x1,#0xfd,lsl #16`; `400638: add x4, x0, #0x40` | SPECIFIED |
| `init` and `register` run on the process's main thread, inside a constructor | do not spawn-and-wait, do not block; long work belongs in a thread you create yourself | `loader.c:403-404` attribute SPECIFIED; ordering vs the app's first frame INFERRED | SPECIFIED / INFERRED |
| You may create threads; the loader will not join them | `O/hook_overlay.so` resolves `pthread_create` by name (strings `pthread_create`, `watcher: pthread_create not found`, `watcher: pthread_create ret=`) | same | SPECIFIED |
| One health thread, created last | sleeps 30 s, then `write_bootcount(0)` and a status word — so *your* first 30 s must not crash and must not block the constructor | `loader.c:244-258`, `:461` | SPECIFIED |
| No unload, ever | `grep -c dlclose loader.c` = `0`; handles are kept in `g_mod_handles[16]` (`:278`, `:348`) and never released. There is **no fini/unload hook in the ABI** — plan on process exit only | — | SPECIFIED absence |
| Process-global side effects are yours to arbitrate | the loader installs no signal handler; `O/hook_overlay.so` installs several (`sigwinch_handler`, `sigurg_handler`, `sigusr1_handler`) | `llvm-nm` symbols | SPECIFIED presence / INFERRED conflict |
| No `.init_array` is required | `hw` has none (`grep -c INIT` over its dynamic table = `0`), and `O/hook_bitmap.so` / `O/hook_menu.so` have no `.init_array` section either; `O/mod_doom.so`, `O/hook_overlay.so`, `O/hook_popen.so` and the loader each do | `--sections` | SPECIFIED |

## 9. Minimal skeleton to copy

Source (`plugin-sdk/hello_world.c`, 10 lines — this exact file is what produced `hw`):

```c
#define NTLOG_PREFIX "hello_world"
#include "natartos_common.h"

__attribute__((visibility("default")))
int natartos_mod_init(void *(*resolve)(void *, const char *)) {
    (void)resolve;
    NTLOG("hello from natartos");
    return 0;
}
```

Build (verbatim from `plugin-sdk/Build-Hello.ps1`, one command):

```
clang --target=aarch64-linux-gnu -fuse-ld=lld -std=c11 -O2 ^
  -ffreestanding -fno-builtin -fno-stack-protector -fvisibility=hidden ^
  -fPIC -nostdlib -shared ^
  "-Wl,--no-undefined,-soname,hello_world.so,-z,max-page-size=65536,--hash-style=both" ^
  -Ireferences/natartos-source/include plugin-sdk/hello_world.c -o target/plugin-sdk/hello_world.so
```

What this produces, checked: `NeededLibraries [ ]`, `PT_LOAD Alignment: 65536`, no `DT_INIT`/`INIT_ARRAY` (`grep -c INIT` = `0`), no undefined symbols (`llvm-nm -u` = empty), one dynsym entry `natartos_mod_init` size 120 in `.text` at `0x102A0`, and `.rodata` = `0260 5b68656c 6c6f5f77 6f726c64 5d206865 | [hello_world] he` / `0270 6c6c6f20 66726f6d 206e6174 6172746f | llo from natarto` / `0280 2f646174 612f6c6f 63616c2f 746d702f | /data/local/tmp/` / `0290 6e617461 72746f73 2e6c6f67 00 | natartos.log.` — i.e. the 32-byte prefix `[hello_world] hello from natarto`, the `s`+`\n` tail synthesised by `mov w10,#0xa73` + `strh` (`llvm-readobj -s --section=.rodata`), giving the runtime line `[hello_world] hello from natartos`.

The `NTLOG` path in `common.h` is a bare `openat(…, O_WRONLY|O_CREAT|O_APPEND, 0644)` + one `write` + `close` against `NATARTOS_LOG_PATH "/data/local/tmp/natartos.log"`; `hw`'s instruction reference confirms the syscall sequence (`mov w2,#0x441` = `O_WRONLY|O_CREAT|O_APPEND`, `mov w3,#0x1a4` = `0644`, `mov w8,#0x38`/`#0x40`/`#0x39` = openat/write/close). SPECIFIED.

Install, in the only order the host accepts (`plugin.install` → `dispatch.rs:575-600`, `device.rs:167-178`): safe mode **on** first, then `push`, then safe mode off, then `start`. `push` itself refuses without safe mode — `if !flag(dev,DISABLED)? {return Err("Safe mode must be on before pushing")}` (`device.rs:169`) — caps at two files (SO + descriptor, `device.rs:170`), requires `plugin.validate` to pass, writes `{ROOT}/mods/{basename}` at `0644`, the descriptor at `{ROOT}/mods/{stem}.json` at `0644`, then `touch {ROOT}/enabled/{basename}` (`device.rs:176-178`).

## 10. Not determinable from these references

Four former rows here are now answered in place, from source and instruction reference — do not treat them as unknown: `sizeof(natartos_menu_entry)` and the `hook_menu.so` slot stride → **§2a**; `.init_array` vs entry ordering → **§3a**; once-or-twice → **§3a**; non-preload interposition → **§3b**. What genuinely needs the device:

| UNKNOWN | Why | One check that settles it |
|---|---|---|
| whether the entry is visible to `dlsym(handle,…)` when exported `STV_PROTECTED` rather than `STV_DEFAULT` | `probe.rs:196` accepts both (`st_other & 3 ∈ {0,3}`), and every shipped exporter uses `Other: 0` — `hook_menu.so` (`natartos_mod_init` @ `0x2084`), `mod_doom.so` (@ `0x4a0`), `hook_popen.so` (@ `0x5f0`) — so there is no PROTECTED instance to point at | export `natartos_mod_init` at `STV_PROTECTED` and confirm `  init:` appears in `/data/local/tmp/natartos.log` |
| where a *preloaded* mod's `.init_array` lands relative to the loader's `0x900` constructor | `ld.so` preload init order is recorded in no ELF in this tree (§3a) | a mod whose constructor appends `C` and whose `natartos_mod_init` appends `E` to one marker file; `od -c` it after a launch — `CE` either way, but the *count of loader log lines already present* distinguishes before/after |
| the exact 17th-mod behaviour beyond "handle dropped" | `MAX_MODS 16` truncates silently (`cmp w0,#0xf; b.gt` at `0x744-0x748`) | 17 marker files + count `load:` lines in `/data/local/tmp/natartos.log` |
| whether `hook_bitmap.so` really installs (`plugin.validate` rejects it, `manifest.json` ships it) | the install path in use was `install --local` over `manifest.json`, which bypasses `probe::validate` on non-loader references (`package.rs:168` gates ELF checks on the loader path only) | `adb shell sha256sum /vendor/natartos/mods/hook_bitmap.so` vs `manifest.json` `d484629b…` |
