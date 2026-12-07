# Plugin cookbook — writing a mod against `natartos_common.h`

Citation keys: `loader.c` = `reference/goggles-backend/references/natartos-source/src/natartos_loader.c` · `common.h` = `.../references/natartos-source/include/natartos_common.h` · `D` = `workorders/D-plugin-platform.md`.

## 1. Entry points

| Symbol | Kind | Exact signature | When the loader calls it | Return value |
|---|---|---|---|---|
| `natartos_mod_init` | `STT_FUNC`, global/weak, default or protected visibility (`D` §Loader ABI; `D` §Validation) | `int natartos_mod_init(void *(*resolve)(void *, const char *))` — the argument is the process `dlsym` function pointer itself (`loader.c:333-336`) | Immediately after `dlopen(path, RTLD_LAZY \| RTLD_GLOBAL)` succeeds on that mod, once per scan (`loader.c:329-336`) | Discarded — `mod_init(dlsym);` is called as a statement (`loader.c:336`) |
| `natartos_mod_init` (fallback) | same | same | Reached through `dlsym(RTLD_DEFAULT, "natartos_mod_init")` when the mod's own `dlopen` failed, i.e. the mod is already a preload module (`loader.c:352-357`) | Discarded (`loader.c:357`) |
| `natartos_mod_register` | `STT_FUNC`, optional | `int natartos_mod_register(void *(*resolve)(void *, const char *))` (`loader.c:376-381`) | After the entire directory scan finishes, once per retained handle, only for mods whose `dlopen` succeeded (`loader.c:449-455`, `loader.c:378`) | Discarded — `reg(dlsym);` (`loader.c:381`) |
| `natartos_health_signal` | `STT_OBJECT`, optional, 4-byte `volatile unsigned int` (`D` §Loader ABI) | object, not a function; resolved by name only (`loader.c:341`) | Resolved once during the scan for the **first** mod that exports it; cached in `g_health_signal_ptr` and never re-resolved (`loader.c:339-346`) | Read by the health thread at 30 s: `> 0` → status `healthy`, otherwise `healthy-alive` (`loader.c:244-256`) |

The menu ABI is a mod-exported symbol the menu reference consumes, not a loader entry: `int (*natartos_menu_register_fn)(const natartos_menu_entry *entry)` (`common.h:265`; `D` §Loader ABI).

## 2. Header helpers

All helpers are `static inline`, no runtime dependency, no `.so` needed (`common.h:3`).

| Name | Signature | What it does | Syscall wrapped |
|---|---|---|---|
| `sys_openat` | `long sys_openat(int dirfd, const char *path, int flags, int mode)` (`common.h:41`) | Raw `openat`, returns fd or negative errno | `__NR_openat` 56 (`common.h:41`) |
| `sys_read` | `long sys_read(int fd, void *buf, long count)` (`common.h:86`) | Raw read | `__NR_read` 63 (`common.h:20`) |
| `sys_write_raw` | `long sys_write_raw(int fd, const void *buf, long count)` (`common.h:51`) | Raw write; named `_raw` to keep clear of any libc `write` | `__NR_write` 64 (`common.h:20`) |
| `sys_close` | `long sys_close(int fd)` (`common.h:60`) | Raw close | `__NR_close` 57 (`common.h:20`) |
| `sys_lseek` | `long sys_lseek(int fd, long offset, int whence)` (`common.h:95`) | Raw seek | `__NR_lseek` 62 (`common.h:23`) |
| `sys_mprotect` | `long sys_mprotect(void *addr, long len, int prot)` (`common.h:67`) | Raw page-protection change | `__NR_mprotect` 226 (`common.h:25`) |
| `sys_faccessat` | `long sys_faccessat(int dirfd, const char *path, int mode)` (`common.h:76`) | Existence/permission probe; `x3` is forced to 0 | `__NR_faccessat` 48 (`common.h:25`) |
| `sys_nanosleep` | `long sys_nanosleep(const struct timespec_t *req, struct timespec_t *rem)` (`common.h:112`) | Sleep on a two-long struct (`common.h:29`) | `__NR_nanosleep` 101 (`common.h:25`) |
| `sys_nanosleep_ms` | `void sys_nanosleep_ms(int ms)` (`common.h:104`) | Millisecond sleep; builds `long ts[2]` inline, splits `ms/1000` and `(ms%1000)*1000000L` | `__NR_nanosleep` 101 (`common.h:104`) |
| `natartos_strlen` | `int natartos_strlen(const char *s)` (`common.h:122`) | Byte count to NUL | none |
| `natartos_strncmp` | `int natartos_strncmp(const char *a, const char *b, int n)` (`common.h:128`) | Bounded compare, unsigned-char diff, stops at NUL | none |
| `natartos_strcpy` | `void natartos_strcpy(char *dst, const char *src)` (`common.h:136`) | Unbounded copy, NUL included | none |
| `natartos_memset` | `void natartos_memset(void *dst, int c, long n)` (`common.h:140`) | Byte fill | none |
| `natartos_memcpy` | `void natartos_memcpy(void *dst, const void *src, long n)` (`common.h:145`) | Byte copy | none |
| `natartos_log_raw` | `void natartos_log_raw(const char *prefix, const char *msg)` (`common.h:160`) | Writes `"[prefix] msg\n"` to `/data/local/tmp/natartos.log`; prefix truncated at 18 chars, whole line capped near 256, one `openat`+`write`+`close` per line so `O_APPEND` stays atomic (`common.h:151-177`) | openat, write, close |
| `natartos_log_raw_hex` | `void natartos_log_raw_hex(const char *prefix, const char *label, unsigned long val)` (`common.h:179`) | `label` + `0x` + lowercase hex with leading zeros skipped | via `natartos_log_raw` |
| `natartos_log_raw_int` | `void natartos_log_raw_int(const char *prefix, const char *label, int val)` (`common.h:197`) | `label` + decimal, negative sign handled | via `natartos_log_raw` |
| `NTLOG` | `#define NTLOG(msg)` (`common.h:214`) | `natartos_log_raw(NTLOG_PREFIX, msg)`; only defined when `NTLOG_PREFIX` is defined before the include (`common.h:213`) | via `natartos_log_raw` |
| `NTLOG_HEX` | `#define NTLOG_HEX(label, v)` (`common.h:215`) | Hex logger bound to `NTLOG_PREFIX` | via `natartos_log_raw` |
| `NTLOG_INT` | `#define NTLOG_INT(label, v)` (`common.h:216`) | Int logger bound to `NTLOG_PREFIX` | via `natartos_log_raw` |
| `natartos_log_to` | `void natartos_log_to(const char *path, const char *msg)` (`common.h:220`) | Legacy path-targeted logger, no prefix, appends `"\n"` as a second write | openat, write, close |
| `natartos_patch_vmt` | `int natartos_patch_vmt(void **vmt, int slot, void *new_fn, void **out_orig)` (`common.h:232`) | Saves the old entry, `mprotect`s the two pages spanning the slot to `PROT_READ\|PROT_WRITE`, writes, restores `PROT_READ` only. `-1` = null args, `-2` = mprotect failed, `0` = patched (`common.h:232-245`) | `__NR_mprotect` 226 |
| `natartos_flag_exists` | `int natartos_flag_exists(const char *path)` (`common.h:247`) | 1 when `faccessat(F_OK)` returns 0, else 0 | `__NR_faccessat` 48 |
| `natartos_menu_entry` | struct with `id`, `name`, `subtitle`, `icon_path`, `command`, `void (*on_action)(void)`, `int priority` (`common.h:253-261`) | One menu row; `priority` lower = higher; `command` wins over `on_action` when non-NULL (`common.h:257-259`) | none |
| `NATARTOS_MAX_MENU_ITEMS` | `8` (`common.h:263`) | Declared menu ceiling | — |
| `natartos_menu_register_fn` | `typedef int (*natartos_menu_register_fn)(const natartos_menu_entry *entry)` (`common.h:265`) | Type of the menu-side registration call | none |

Constants block: `AT_FDCWD -100`, `PROT_READ 1`, `PROT_WRITE 2`, `PAGE_SIZE 4096`, `RTLD_DEFAULT NULL`, `F_OK 0`, `R_OK 4` (`common.h:13-19`) and `O_RDONLY/O_WRONLY/O_CREAT/O_APPEND/O_TRUNC/O_LARGEFILE` (`common.h:21-26`). There is no `O_RDWR` and no `dlopen` wrapper in the header.

## 3. Build recipe

`aarch64-linux-gnu` is the target family in the pinned loader's own build comment (`loader.c:6`); LLD is the ELF linker and the 64 KiB segment page size matches the inspected Doom mod (`D` §SDK and wire acceptance).

```
clang.exe --target=aarch64-linux-gnu     # ELF AArch64 object family the loader build names (loader.c:6)
  -fuse-ld=lld                           # LLD writes ELF; no MSVC link.exe, no sysroot
  -std=c11                               # C11 inline/asm semantics the header assumes
  -O2                                    # matches the shipped loader's own -O2 build line (loader.c:6)
  -ffreestanding                         # no hosted libc assumptions in a -nostdlib object
  -fno-builtin                           # keeps compiler from replacing the header's own string loops
  -fno-stack-protector                   # no __stack_chk_fail to link against
  -fvisibility=hidden                    # only explicitly marked symbols export (loader.c:329 loads RTLD_GLOBAL)
  -fPIC                                  # ET_DYN shared object, position independent
  -nostdlib                              # zero DT_NEEDED; the mod must carry no libc dependency
  -shared                                # emits the ET_DYN the validator requires (D §Validation)
  -Wl,--no-undefined                     # link fails on any unresolved symbol instead of emitting a soft reference
  -Wl,-soname,hello_world.so             # records the mod's own soname in DT_SONAME
  -Wl,-z,max-page-size=65536             # 64 KiB segment alignment, the inspected Doom mod's page size
  -Wl,--hash-style=both                  # both .hash and .gnu.hash so either loader lookup works
  -Ireferences/natartos-source/include    # pulls natartos_common.h
  plugin-sdk/hello_world.c -o target/plugin-sdk/hello_world.so
```

## 4. Rules of the road

- **No `dlclose`, no finalizer.** The loader stores up to 16 handles in `g_mod_handles` (`loader.c:264`, `loader.c:348`) and never closes a mod; the only `sys_close` in `load_mods` is the directory fd (`loader.c:369`). There is no mod finalizer lookup and no `dlclose` path anywhere in the inspected loader (`D` §Loader ABI). Code, statics and callbacks are resident until process exit; a disable applies on the next launch (`D` §Loader ABI, INFERRED).
- **`RTLD_GLOBAL` visibility.** Mods are opened with `RTLD_LAZY | RTLD_GLOBAL` (`loader.c:329`) after `libdl.so` is itself preloaded globally (`loader.c:446`), so every symbol you export enters the global namespace for every mod scanned later and for the host process. Build with `-fvisibility=hidden` and mark only the ABI symbols `__attribute__((visibility("default")))` (`D` §SDK and wire acceptance). Export names are the load-bearing surface: `natartos_mod_init`, `natartos_mod_register`, `natartos_health_signal`.
- **The failed-open fallback is not your entry.** When `dlopen` fails, the loader resolves `natartos_mod_init` through `RTLD_DEFAULT` and calls it anyway (`loader.c:352-357`). That path can invoke another module's global init on your behalf; never carry state that assumes "the init call I got was for my own module".
- **Health-signal ownership is first-come and sticky.** The loader caches the first `natartos_health_signal` pointer it sees and skips the lookup for every later mod (`loader.c:339-346`), so a second exporter is inert. Omission is safe: the thread still resets the counter and writes `healthy-alive` (`loader.c:255`). The signal is described in the source as "a bonus check, not a gate" (`loader.c:248-249`).
- **Bootcount belongs to the loader.** It reads `/data/.natartos_bootcount` (`loader.c:189-197`), increments and rewrites it before the mods are considered (`loader.c:427`), and the health thread zeroes it after 30 s of process survival (`loader.c:244-250`). A mod must not write that file and must not assume a nonzero count.
- **A mod that crashes on init walks the headset toward safe mode.** `count >= 5` sets safe mode and skips every mod (`loader.c:25`, `loader.c:416-419`), and the counter is incremented before that decision's skip (`loader.c:427-433`); the `DISABLED_PATH` flag does the same (`loader.c:421-424`). Init and register must return, because the loader continues the scan and then the register pass on the same call stack (`loader.c:336`, `loader.c:449-455`).
- **Scan order is unspecified.** Order comes from `getdents64` over `/vendor/natartos/mods` (`loader.c:290-292`; `D` §Loader ABI: "Treat scan order as unspecified"). Depend on no ordering, no ordinal position, and no guarantee that a `natartos_mod_register` call sees every other mod already initialized — init for all mods completes before any register call (`loader.c:449-455`).
- **Loading is opt-in by exact basename.** A mod only loads when `/vendor/natartos/enabled/<name>` exists for its entry name, `.so` included (`loader.c:309-321`). Path assembly is capped at 256 bytes and anything longer is skipped silently (`loader.c:265`, `loader.c:300-303`).
- **Init runs before the health thread exists.** The loader's own constructor is the entry (`loader.c:403-405`), gated on `/proc/self/cmdline` containing `dji_glasses` (`loader.c:392-400`), and `pthread_create` happens last (`loader.c:461`). A mod initialising at that point cannot rely on the health thread, on the 30 s grace, or on any post-startup service.
- **`natartos_patch_vmt` drops execute permission.** It restores `PROT_READ` only (`common.h:243`), so a slot patched out of a `PROT_READ|PROT_EXEC` page leaves that page non-executable; the caller owns re-adding `PROT_EXEC` if the table's page holds code.

## 5. Minimal example

`plugin-sdk/hello_world.c` — one exported init, header-only logging, ignored resolver, return zero (`D` §SDK and wire acceptance).

```c
#define NTLOG_PREFIX "hello_world"
#include "natartos_common.h"

#define HELLO_MARKER "/data/local/tmp/hello.world"

__attribute__((visibility("default")))
int natartos_mod_init(void *(*resolve)(void *, const char *)) {
    (void)resolve;                    /* signature is the ABI; unused here */
    NTLOG("hello from natartos");

    /* marker file, so a host-side capture can prove this ran */
    int fd = (int)sys_openat(AT_FDCWD, HELLO_MARKER,
                             O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd >= 0) {
        sys_write_raw(fd, "hello\n", 6);
        sys_close(fd);
    }
    return 0;
}
```
