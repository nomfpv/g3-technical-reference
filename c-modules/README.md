# c-modules — freestanding C building blocks

Small freestanding C modules and their host tests. Each module is self-contained,
allocates nothing, and is written so it can be linked into a bigger application later.

## Layout

```
include/     shared headers (natartos_common.h syscalls, nt_menu_abi.h)

font/        NTA1 bitmap font atlas parser + text renderer into a u32 canvas
pip/         picture-in-picture placement, blitting and scaling (nt_img)
color/       pixel format conversion: RGBA8888 <-> BGRA8888, RGB888 -> NV12, and
             nt_canvas (A,B,G,R) -> display sink (B,G,R,A) in one pass
analog/      FPV 5.8 GHz analog video band plan (A B E F R L)
crc/         CRC-8 (0x07, 0x31) and CRC-16 (0x1021) checksums, table + bitwise
stream/      NTF1 frame-record stream parser (framing + validation)
simdisp/     fixed-rate frame clock (clock.c) and interval statistics (stats.c)
mod_badge/   link-only (no plugin entry point): NC01 icon + BGRA fb_shared frame,
             built on font, pip and color (menu_art.c); the writer half of
             /data/local/tmp fb_shared (fb_shared.c, aarch64 only)

docs/         format and protocol reference (docs/FORMATS.md)
tools/        make-atlas.ps1 (renders an installed font to NTA1), embed-blob.ps1
build.ps1     build a module for the target, or a host binary for tests
run-tests.ps1 build and run every module's test binary
out/          build output
```

## Building

Target build — aarch64, `-O2`, freestanding, no libc, no `DT_NEEDED`. It is the
default; `-Target64` states it explicitly, and `-Host64`/`-Target64` are exclusive:

```powershell
.\build.ps1 -Name mod_font -Src font\font_mod.c -Extra font\atlas.c -Include include,font -Target64
```

A module that *uses* another module's source links it in, so its whole dependency set is
named on the command line — `mod_badge` needs three:

```powershell
.\build.ps1 -Name mod_badge -Src mod_badge\menu_art.c,mod_badge\fb_shared.c `
  -Extra font\atlas.c,pip\compositor.c,color\color.c -Include include,mod_badge,font,pip,color -Target64
```

Host build — x64, real libc, `-Wall -Wextra -Werror`, for running tests:

```powershell
.\build.ps1 -Name test_font -Src font\atlas_test.c -Extra font\atlas.c -Include font -Host64 -Exe
.\out\test_font.exe
```

## Loadable, and what is linked in

Nothing in this workspace implements the loader's entry point
`int natartos_mod_init(void *(*resolve)(void *, const char *))` (signature from
`loader.c:331-332`, see `docs/PLUGIN-ABI-QUICKREF.md` in the g3workbench repo). The modules here
are building blocks: a plugin owns the entry, links these object files into its own `.so`,
and calls them.

`mod_badge` is the one directory whose name suggests otherwise, so it says it explicitly in
`menu_art.h` and `fb_shared.h`: it is link-only and `out/mod_badge.so` is never loaded on its
own. It exports no entry because an entry gets only the loader's `resolve` callback, and
`nt_art_build` needs an atlas that nothing supplies at launch — an entry there could only
register a menu row and return, satisfying the host validator without doing the module's
work. `font/font_mod.c` is the one file here with a `__attribute__((visibility("default")))`
entry, and it is a probe (`font_mod_init(const unsigned char *, unsigned long)`), not the
loader ABI.

An empty dynamic symbol table is not on its own the smell it looks like: `build.ps1` compiles
every module with `-fvisibility=hidden`, so `llvm-nm -D --defined-only` prints nothing for
`mod_color.so`, `mod_pip.so`, `mod_simdisp.so` and `mod_stream.so` as well. Only `analog/`
(`AVC_EXPORT`), `crc/` (`CRC_EXPORT`) and `font/font_mod.c` (an explicit `visibility("default")`)
annotate exports. `mod_badge`'s link-only status is about the missing loader entry, not about
the empty export table.

The menu struct that a linking plugin must fill in is `nt_menu_entry`
(`include/nt_menu_abi.h`). Its layout is checked against the vendored
`natartos_common.h` at compile time by `mod_badge/abi_check.c`, which is assert-only and
empty on the host:

```powershell
& 'C:\Program Files\LLVM\bin\clang.exe' --target=aarch64-linux-gnu -std=c11 `
  -fsyntax-only -Iinclude mod_badge\abi_check.c
```

## Standards

- C11. No allocation in the module sources. No libc in anything that goes into a target
  build — pass-in buffers and caller-owned storage only.
- Every read and every write is bounded by a size the caller supplied. A malformed input
  is refused with a distinct negative code; it never produces a partial result.
- Integer overflow is checked before any multiply that feeds an index.
- No global mutable state. Nothing spins, nothing blocks indefinitely.
- Host builds run with `-Werror`: warnings are fixed in the code, never silenced in the
  flags.
- A test binary returns 0 on success and non-zero on failure, prints one line per case,
  and constructs its inputs in memory — no fixture files, no environment.

## Testing

Each module owns a `*_test.c` with a `main`. Build it with `-Host64 -Exe` and run the
binary. There is no test framework and none is wanted: an assertion that fails prints the
case name, the expected value and the actual value, then returns 1.

`run-tests.ps1` puts every module directory on the include path, so a header from a
sibling module resolves. A test that also needs a sibling module's *source* declares
it in its header block, and the sweep links that file:

```c
/* NT_TEST_DEPS: font/atlas.c pip/compositor.c color/color.c */
```

`mod_badge/menu_art_test.c` is the one test that uses this. It is the only place
where font, pip and color meet, and it pins the pixel byte order each of them
expects.

`font\atlas_generated_test.c` is the one test that reads a file: it parses
`out\font.atlas`, which `tools\make-atlas.ps1` writes. A missing atlas is a **failure**,
not a skip — otherwise the sweep would report the generator's output as verified when it
was never checked. Produce it before sweeping:

```powershell
.\run-tests.ps1 -GenerateAtlas      # runs tools\make-atlas.ps1 only if out\font.atlas is absent
```
