# natartos startup map — what starts, in what order, where the seams are

Paths are relative to `reference/goggles-backend/`; `README.md` is that crate's, and
`ARCHITECTURE.md` is `docs/ARCHITECTURE.md` at the repository root. `loader.c` =
`references/natartos-source/src/natartos_loader.c`; `inject-once.sh` = `integrations/toolya/inject-once.sh`;
`device.rs` = `integrations/toolya/device.rs`.

## 1. Boot sequence, power-on to a mod init returning

1. **Android init parses `/vendor/etc/init/*.rc` and starts a service named `dji_glasses`.** SPECIFIED the name is an init verb target: `stop dji_glasses` (`inject-once.sh:16`), upstream logging `stopped init service dji_glasses` (`references/natartos-v0.1.0/inject.sh:29-30`), and `backup` naming `/vendor/etc/init/dji_glasses_custom.rc` (`references/natartos-v0.1.0/manifest.json:108`). INFERRED that rc defines the service and init owns its restart policy.
2. **Stock argv is `/system/bin/dji_glasses -g -f`.** SPECIFIED (`inject-once.sh:29`); the loader searches that substring in `/proc/self/cmdline` (`loader.c:388-401`). On a stock boot there is no `LD_PRELOAD`.
3. **Our path begins on an explicit `start`, not at boot.** `dispatch.rs:651-667` → `argv("start")` → `device.rs:222` → `start()` (`device.rs:130-146`). SPECIFIED our install writes nothing under `/vendor/etc`: `README.md:59-64` ("does not remount, patch SELinux, rewrite stock init … or provision persistent boot integration") and no such write site in `device.rs`. INFERRED a reboot returns the unpreloaded stock process.
4. **`start()` gates in order:** uid 0 (`device.rs:41`), `clear_boot()` refuses a pending counter (`device.rs:40,131`), safe mode off (`:131`), `inject.sh` under `/vendor/natartos` and not a symlink (`:132,134`). SPECIFIED.
5. **Generation marker, then a detached launcher.** `printf '<gen>' > /data/local/tmp/gogglesctl-generation && setsid sh /vendor/natartos/inject.sh </dev/null >/data/local/tmp/natartos_inject.log 2>&1 &` (`device.rs:137`), then a 30 s `pidof` poll (`:138-145`). SPECIFIED; the marker is read only by `status` (`:106`) and appears nowhere in `inject-once.sh` — SPECIFIED.
6. **Launcher guards, then stops stock.** pidfile digits-check plus exact cmdline `/vendor/natartos/inject.sh` before `kill` (`inject-once.sh:8-15`); `stop dji_glasses`, `sleep 1`, numeric-checked `kill $PIDS` (`:16-20`). SPECIFIED.
7. **The kill switch short-circuits.** `[ ! -e /data/.natartos_disabled ]` (`:21`) under `set -eu` (`:4`) exits before `exec`. SPECIFIED.
8. **Preload list uses the loader's own predicate:** loader first, then each `/vendor/natartos/mods/*.so` with a matching `enabled/<name>` (`:22-27`), `export LD_PRELOAD` (`:28`). SPECIFIED both sides — `loader.c:317-325` tests `faccessat("/vendor/natartos/enabled/<name>")`.
9. **`exec /system/bin/dji_glasses -g -f`** (`:29`) replaces the shell; no parent loop survives. SPECIFIED.
10. **The linker maps `natartos_loader.so` and runs its `INIT_ARRAY` entry.** SPECIFIED it is a constructor (`loader.c:403-405`) and first in `LD_PRELOAD` (`inject-once.sh:22`). INFERRED its timing against the app's first frame: nothing here measures it.
11. **Loader self-gate and log.** `loader.c:405,388-401`; log opened append at `/data/local/tmp/natartos.log` (`:32,149`). SPECIFIED.
12. **Anti-brick decision, before any mod.** Read 4 bytes of `/data/.natartos_bootcount` (`:189-196`); safe if `count >= 5` (`:25,416-419`) or `/data/.natartos_disabled` exists (`:421-424`); **then write `count+1`** (`:427`, `:198-203`). Safe mode writes `safe` and returns (`:430-435`). SPECIFIED.
13. **Host symbols, then `libdl` global.** `dlsym(RTLD_DEFAULT,"dlopen")`/`"dlerror"`/`"pthread_create"` (`:231-238`), failure writes `error` (`:438-442`), then `dlopen("libdl.so", RTLD_LAZY|RTLD_GLOBAL)` (`:446`). SPECIFIED.
14. **Scan:** `openat("/vendor/natartos/mods")` + `getdents64` (`:282-292`); `.so` suffix (`:135-139,297`); path build (`:304-307`); enabled test (`:317-325`); `dlopen(path, RTLD_LAZY|RTLD_GLOBAL)` (`:329`); `dlsym(handle,"natartos_mod_init")` (`:333`); call with the process's own `dlsym` as sole argument (`:331-336`). A failed open instead resolves `natartos_mod_init` via `RTLD_DEFAULT` and calls it (`:352-357`). SPECIFIED.
15. **An init returning resumes step 14's loop, then:** register pass over retained handles (`:374-384` via `:455`), `write_status("active")` (`:457`), `pthread_create(health_thread_fn)` (`:461`), constructor returns, the app's own code runs for the first time (`:449-467`). SPECIFIED.

## 2. Who calls whom

| Process | Stock or ours | Starts | Sees |
|---|---|---|---|
| `init` | stock | `dji_glasses` service (§1.1: SPECIFIED name, INFERRED rc link) | `/vendor/etc/init/*.rc`, `dji_glasses_custom.rc` (`manifest.json:108`) |
| `/vendor/natartos/inject.sh` (`sh`) | ours, replaces upstream (`references/natartos-offline/PROVENANCE.txt:3`) | `exec` of `dji_glasses` (`inject-once.sh:29`) | pidfile, `/data/.natartos_disabled`, `enabled/`, `/proc/<pid>/cmdline` |
| `dji_glasses -g -f` | stock binary, our argv and env | its preloaded `INIT_ARRAY`s (`:28-29`) | `/proc/self/cmdline` (`loader.c:390`), `/data/local/tmp`, `/data/.natartos_*` |
| `natartos_loader.so` ctor | upstream binary, our manifest (`manifest.json:5-10`) | mods (`loader.c:329-336`), register pass (`:374-384`), health thread (`:461`) | mods dir, enabled markers, counter, status, log |
| `*.so` mods | ours | child apps per manifest text — `doom_goggles`, `fb_receiver` (`manifest.json:58,99`); INFERRED behaviour | resolver `dlsym` pointer, global namespace, process files |
| `gogglesctl-backend` | ours | `toolya.exe` (`ARCHITECTURE.md:46,53`) | JSONL stdio; device state only via toolya |
| `toolya.exe` (direct USB) | ours | one-shot `sh` scripts through ADB APIs (`device.rs:19-24`) | one Goggles 3 (`integrations/toolya/README.md:20-23`), uid, SELinux, `/proc/<pid>/maps` (`device.rs:98,112-114`) |

## 3. The seams

| Seam | Component | What a mod gets | Grade |
|---|---|---|---|
| `LD_PRELOAD` list | `inject-once.sh:22-28` | mapping inside `dji_glasses`, same enable predicate as the loader | SPECIFIED (`:26` vs `loader.c:321`) |
| Constructor ordering | `loader.c:403-405` | code before the executable's initialisers; app not up yet | SPECIFIED attribute; INFERRED ordering |
| cmdline gate | `loader.c:388-401` | inert in any process not named `dji_glasses` | SPECIFIED |
| Resolver ABI | `loader.c:331-336` | `int natartos_mod_init(void *(*)(void*,const char*))`, return discarded (`workorders/D-plugin-platform.md:9`) | SPECIFIED |
| Register pass | `loader.c:374-384` | second call after all inits returned | SPECIFIED |
| Global namespace | `loader.c:446,329` | exports visible to later mods and the host (`RTLD_GLOBAL`) | SPECIFIED flags; INFERRED collisions |
| Health slot | `loader.c:339-346` | first `natartos_health_signal` wins, later ones inert | SPECIFIED |
| Enabled marker | `inject-once.sh:26`, `loader.c:317-325` | on/off fixed at launch; no runtime toggle in either file | SPECIFIED |
| Residency, no finalizer | `loader.c:264,348` | handle kept, never `dlclose`d (`workorders/D-plugin-platform.md:14`) | SPECIFIED |
| Descriptor sidecar | `device.rs:78-81` | host metadata only; the loader never reads `*.json` (`workorders/D-plugin-platform.md:10`) | SPECIFIED |
| Load evidence | `device.rs:112-114` | exact `/proc/<pid>/maps` path is the only "loaded" proof | SPECIFIED |
| Caps / order | `loader.c:264-265,300-303,290` | 16 handles, 256-byte path, `getdents64` order | SPECIFIED; ordering unspecified |
| Generation marker | `device.rs:133-137` | host correlation string only | SPECIFIED unused by launcher and loader |

## 4. Timing

- **Where the 30 s sits:** inside the loader, after the register pass. `HEALTH_DELAY_SEC 30` (`loader.c:26`), `nanosleep` first in the thread (`:244-245`), then `write_bootcount(0)` (`:250`), then `healthy` when a signal pointer exists else `healthy-alive` (`:251-257`). The thread is created last (`:461`), so the window opens only after every mod's init **and** register returned. SPECIFIED.
- **Three separate budgets, not one timer:** the loader's 30 s above; `start()`'s 30 s launcher-observation poll (`device.rs:138`); host `READ_DEADLINE` 30 s (`src/tool.rs:16`) and `health_deadline` 60 s at 1 s `poll_interval` (`src/dispatch.rs:78-79`, loop `:669-713`). SPECIFIED.
- **What the bootcount clear writes and when:** 4 zero bytes, native endian, at `/data/.natartos_bootcount` opened `O_WRONLY|O_CREAT|O_TRUNC` `0644` (`loader.c:198-202`), at ≥30 s survival, unconditionally. Host agrees on format: `printf '\000\000\000\000'` + `sync` + read-back (`device.rs:185-186`); reader needs exactly 4 bytes as LE `u32` (`src/protocol.rs:262-265`). SPECIFIED. `README.md:31-34` says the backend never writes the counter; `device.rs:185` (`recover`) does.
- **If a mod blocks:** the constructor never returns, `pthread_create` at `loader.c:461` is never reached, nothing clears the counter, and it stays `count+1`; five such launches trip `count >= 5` (`:416-419`). SPECIFIED by code order. Host side: `start()` still succeeds on the new pid (`device.rs:139-141`), then `health()` expires at 60 s because `bootcount_pending` is not `Some(false)` (`src/dispatch.rs:691-694`) → `E_PLUGIN_NOT_LOADED` (`workorders/D-plugin-platform.md:34`). SPECIFIED. The app never reaches its entry point, so no display path runs — INFERRED from §1.15.

## 5. Reverse seams

- **What the launcher replaced** (upstream `references/natartos-v0.1.0/inject.sh`, swapped per `references/natartos-offline/PROVENANCE.txt:3`): respawn loop `MAX_CRASHES=5` / `WINDOW_SEC=120` (`:4-5,48-83`); 3 s settle + `rm -f /data/local/tmp/fb_shared` (`:27-28`); `stop`+`kill` with sleeps (`:29-34`); pidfile write (`:25`) and PPID-tree `kill -9` (`:18-21`); per-iteration `rm -f /data/local/tmp/fb_stop /data/local/tmp/fb_override` (`:52`) whose comment says a stale `fb_stop` makes the overlay "run cleanup→restart on every boot forever" (`:49-51`); and the `natartos_restart` branch (`:62-66`). `inject-once.sh` contains none of these. SPECIFIED by absence.
- **Consequence — nothing respawns.** `exec` replaces the shell (`inject-once.sh:29`) and no loop remains, so if `dji_glasses` exits the display stays down until another `start` or a reboot. SPECIFIED. The overlay's own restart path also loses its partner: `overlay_cleanup` (0x16c0) runs a fallback written for the upstream loop — on repaint failure it executes `touch /data/local/tmp/natartos_restart; (sleep 1; kill $(pidof dji_glasses))` (`.rodata` 0x3340 `cleanup: poke failed -> restart fallback`, 0x3370 `touch …`; `1934: add x0,x0,#0x370` · `1938: blr x23`). Upstream `inject.sh:62-66` respawns on that marker; `inject-once.sh` has none, so this path leaves the display down until `start`, a reboot, or an init respawn (§6.1). It runs when `fb_stop` appears or `fb_override` disappears while injecting (`1dd0`-`1ddc`, `1e04`-`1e10`). SPECIFIED code path; how often the poke fails is UNKNOWN. To settle: run Stream, long-press BACK, then `adb shell 'grep -a "cleanup:" /data/local/tmp/natartos.log; pidof dji_glasses'`.
- **Consequence — `fb_*` flags are no longer cleared,** so a stale `fb_override`/`fb_stop` survives a relaunch. SPECIFIED for the missing `rm`; the overlay's behaviour is INFERRED from `inject.sh:49-51`, not measured.
- **What to restore, and why that is safe:** the boot path was never modified (`README.md:59-64`), so stock returns by letting init start the unpreloaded service — reboot via `device.rs:231` (`sync`, `RebootType::System`). SPECIFIED that no `/vendor/etc` write exists here; INFERRED that init's own service is what returns. In-place alternative: kill the preloaded process and let init restart it — UNKNOWN (§6.1).
- **What makes it unsafe:** `rm -rf /vendor/natartos` (`device.rs:227`) unmaps nothing already resident (no `dlclose`, `workorders/D-plugin-platform.md:14`) and deletes the script `start()` demands, so the next `start` fails before that check: uninstall switched safe mode on (`device.rs:225`), so `start` returns "Safe mode is still on" at `device.rs:131`; with safe mode cleared it fails at `:134` (`[ -f /vendor/natartos/inject.sh ]`), because `confined()`'s `[ ! -L … ]` test passes for a missing path. The old process keeps serving mods. SPECIFIED both halves. `inject-once.sh:21` refuses to launch behind `/data/.natartos_disabled`, so safe mode is the only switch that works over a half-deleted tree. SPECIFIED.

## 6. Unknowns, ranked, each with the observation that settles it

1. **Which rc starts the stock service, and does init restart it?** `adb shell 'grep -rn dji_glasses /vendor/etc/init /system/etc/init'`, then `adb shell 'kill -9 $(pidof dji_glasses); sleep 3; pidof dji_glasses'` — a returned pid means init respawns without our launcher.
2. **Does `stop` alone clear the process on this firmware** (the script also `kill`s)? `adb shell 'stop dji_glasses; sleep 1; pidof dji_glasses'`.
3. **Do the rc flags (`oneshot`/`disabled`) make `stop` permanent?** `adb shell 'cat /vendor/etc/init/dji_glasses_custom.rc'` — same file settles 1 and 3.
4. **Does the constructor really precede the app's first frame?** `adb shell 'cat /proc/$(pidof dji_glasses)/maps'` during a launch, compared with the first `[loader]` line and the first `logcat` line timestamp.
5. **Does a launcher-preloaded mod get a second init from `dlopen(path)`?** A hello mod appending one byte to a marker; `od` after one launch — one byte, not two.
6. **Does a blocking init keep the counter pending?** A mod sleeping 40 s in `natartos_mod_init`, then `od -An -tu4 /data/.natartos_bootcount` before and after; expect ≥1 and no `healthy*`.
7. **Scan order.** `ls -U /vendor/natartos/mods` against `check:`/`load:` line order in `/data/local/tmp/natartos.log`.
8. **Do stale `fb_stop`/`fb_override` now bite?** `ls -l /data/local/tmp/fb_*` after two launches, one display observation per file; `inject.sh:49-51` predicts a restart loop.
9. **Is the installed loader this build?** `sha256sum /vendor/natartos/natartos_loader.so` against `manifest.json:9` (`41aa8197…`), per `workorders/D-plugin-platform.md:151-157`.
10. **Writable `/vendor` and the launcher's uid/SELinux context.** `adb shell 'id; getenforce; ls -ld /vendor/natartos; touch /vendor/natartos/.probe'` — `README.md:127-138` lists this as unverified.

## Review

Independent pass, 2026-12-06. Every `file:line` read with `sed -n`; overlay behaviour checked with `llvm-readobj -d` and `-s -j .rodata`.

**Verdict: PASS-WITH-CORRECTIONS.** About 64 cites checked; all but two land on what is claimed. One failure is attributed to the wrong gate, and one fact that bears on respawn is missing.

| # | Body claim | Finding | Evidence (verbatim) | Grade |
|---|---|---|---|---|
| 1 | §6.10 "`README.md:68-69` calls this unverified" | `:68-69` are build prerequisites. The unverified list is `README.md:127-138` | `README.md:127: Unverified hardware integration lines/functions:` · `:133: \| integrations/toolya/device.rs:64 exec_probe \| Real writable/executable device path and SELinux behavior \|` | SPECIFIED |
| 2 | §5 "the next `start` fails `confined` (`device.rs:132`)" | `confined()` only checks each prefix with `[ ! -L … ]`, which a missing path passes. After uninstall, `start` fails earlier at `:131`, because uninstall switched safe mode on at `:225`. With safe mode cleared it fails at `:134` | `device.rs:46: … checks.push(format!("[ ! -L {prefix} ]"));` · `:131: … if flag(dev,DISABLED)?{return Err("Safe mode is still on".into());}` · `:225: root(&mut dev)?;clear_boot(&mut dev)?;safe(&mut dev,true)?;` · `:134: checked(dev,&format!("[ -f /vendor/natartos/inject.sh ] …` | SPECIFIED |
| 3 | §5 "nothing respawns": the overlay's own kill is missing | `overlay_cleanup` has a restart fallback written for the upstream loop. On repaint failure it runs `touch /data/local/tmp/natartos_restart; (sleep 1; kill $(pidof dji_glasses))`. Upstream `inject.sh:62-66` respawns on that marker. `inject-once.sh` has no loop, so this path leaves the display down until `start`, a reboot, or an init respawn (§6.1). `overlay_cleanup` runs when `fb_stop` appears or `fb_override` disappears while injecting (`1dd0`-`1ddc`, `1e04`-`1e10`) | `.rodata 3340 cleanup: poke failed -> restart fallback`; `3370 touch /data/loca…`; `1934: add x0, x0, #0x370` · `1938: blr x23` | SPECIFIED code path. How often the poke fails is UNKNOWN. To settle: run Stream, long-press BACK, then `adb shell 'grep -a "cleanup:" /data/local/tmp/natartos.log; pidof dji_glasses'` |
| 4 | §2 `*.so mods` "child apps per manifest text … INFERRED behaviour" | The commands are in the binaries themselves: `mod_doom.so` 0x728 `nohup sh -c 'touch /data/local/tmp/fb_override; …doom_goggles…'` and `mod_stream.so` 0x740 `…mkfifo /data/local/tmp/fb_pipe; …fb_receiver…` | `llvm-strings -a -t x` | SPECIFIED (grade upgrade) |

**Verified correct:** `inject-once.sh:4`, `:8-15`, `:16-20`, `:21`, `:22-27`, `:28`, `:29`, byte-identical to `natartos-offline/inject.sh` (`cmp` → SAME); `natartos-v0.1.0/inject.sh:4-5`, `:18-21`, `:25`, `:27-28`, `:29-34`, `:48-83`, `:49-51`, `:52`, `:62-66`; v0.1.0 `manifest.json:108` (`dji_glasses_custom.rc`); offline `manifest.json:5-10`, `:9`, `:58`, `:99`; `PROVENANCE.txt:3`; `natartos_loader.c:25-26`, `:32`, `:149`, `:189-203`, `:231-238`, `:244-258`, `:264-265`, `:282-307`, `:290`, `:300-303`, `:317-325` (`ENABLED_DIR "/vendor/natartos/enabled/"` at :311), `:329-357`, `:374-384`, `:388-405`, `:416-442`, `:446`, `:455-467`; `device.rs:19-24`, `:40-41`, `:78-81`, `:98`, `:106`, `:112-114`, `:130-146`, `:185-186`, `:222`, `:227`, `:231`; `src/dispatch.rs:78-79`, `:651-667`, `:669-713`, `:690-694`, `:709` (`ErrorCode::PluginNotLoaded`); `src/tool.rs:16`; `src/protocol.rs:262-265`; `README.md:31-34`, `:59-64`; `integrations/toolya/README.md:20-23`; `D-plugin-platform.md:9`, `:14`, `:34`, `:151-157`. The `README.md:31-34` vs `device.rs:185` tension the body reports is real.
