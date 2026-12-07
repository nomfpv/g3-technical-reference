# Spec: outer launcher `g3-companion.exe` (g3 Companion 0.1.20)

Source binary: `X:\g3\g3-companion.exe` (reference instance `876210665f4d`).
PE32+ x64, **GUI subsystem (2)**, MSVC linker 14.44, TimeDateStamp `0x6AFE3511`, stack reserve 1 MiB,
DllCharacteristics `0x8160` (HIGH_ENTROPY_VA | DYNAMIC_BASE | NX_COMPAT | TERMINAL_SERVER_AWARE).
Written in Rust (std only, no crates besides a hand-written JSON parser in `..\..\src\json.rs`).
Imports: kernel32, user32, gdi32, shell32 (`ShellExecuteW` only), ntdll, api-ms-win-core-synch-l1-2-0.
App code lives in 0x140001000-0x14000A960; the rest is Rust std / MSVC CRT.

Functions renamed in the IDB (original `sub_` address in brackets):

| Name | Addr | Role |
|---|---|---|
| `launcher_main` | 0x140004832 | Rust `fn main` (CLI dispatch, single instance, window, message loop) |
| `prepare_runtime_cache` | 0x14000611D | create/validate `%LOCALAPPDATA%\g3\Companion\0.1.20-4d3a7a905e22ac3f`, extract embedded files |
| `ensure_cache_dir` | 0x140006F68 | create dir if missing, reject links / non-dirs |
| `worker_run_child` | 0x140007482 | worker thread body: prepare cache, Job object, spawn core, start gate, wait |
| `status_reader_thread` | 0x140007E80 | reads child stdout, parses `g3_EVENT ` lines into events |
| `json_parse_value` / `json_parse_string` / `json_skip_ws` | 0x140003406 / 0x14000427E / 0x1400047FD | minimal JSON parser |
| `json_obj_get` / `json_obj_get_str` | 0x1400032E5 / 0x1400033B9 | object lookup helpers |
| `event_queue_push` / `event_queue_pop` | 0x14000150A / 0x14000A17A | bounded queue between threads and UI |
| `ui_refresh` | 0x1400017B9 | drain queue, apply events to UI state, update controls |
| `ui_expire_pairing_code` | 0x140001228 | expire pairing code when deadline passed |
| `ui_on_child_exited` | 0x1400012DC | "Disconnected" handling |
| `ui_shutdown_worker` | 0x14000175D | stop flag + join worker |
| `ui_create_font` / `ui_create_control` | 0x14000142D / 0x140002978 | GDI font / child control creation |
| `wndproc` | 0x140002AE8 | window procedure (paint, owner draw, colours) |
| `is_valid_pairing_code` | 0x1400060B5 | `XXXXX-XXXXX` check against the code alphabet |
| `child_guard_drop` | 0x140009813 | terminate job + kill/wait child + close job |
| `thread_main_worker` / `thread_main_reader` | 0x140009009 / 0x1400090FE | std thread trampolines |

All user-visible strings below are UTF-8 Rust `&str`; "len" is the **byte** length used by the binary
(`…` U+2026 = 3 bytes, `·` U+00B7 = 2 bytes, `—` U+2014 = 3 bytes). Windows APIs receive them converted to
NUL-terminated UTF-16 (`str_to_wide_nul`, 0x14000160E).

---------------------------------------------------------------------------------------------------

## 1. Embedded payload and runtime cache

### 1.1 Embedded file table

`EMBEDDED_FILES` at VA `0x1402D0D60` (`.rdata`): 7 entries x 32 bytes `{name_ptr, name_len, data_ptr, data_len}`.
Files are stored **raw (no compression, no encryption)**; each name string is immediately followed by its data.
`.rdata` mapping: file offset = VA - 0x140001000.

| # | name (verbatim, `/` separator) | name VA | data VA | file offset | size (bytes) | SHA-256 of data |
|---|---|---|---|---|---|---|
| 0 | `g3-companion.exe` (19) | 0x14005107D | 0x140051553 | 0x50553 | 2 531 840 (0x26A200) | `484c3935c482b5a0b3b33806a3994e7c30bf3906b22feeb056c913057ac89774` |
| 1 | `libusb0.dll` (11) | 0x1402BB753 | 0x1402BB75E | 0x2BA75E | 76 384 (0x12A60) | `4f18b5d2c28aa66b648c8683c6d09b52b92cbbee85984bbefad5f38a64bc2a14` |
| 2 | `licenses/libusb-LGPL.txt` (24) | 0x1402CE1BE | 0x1402CE1D6 | 0x2CD1D6 | 7 651 | `da7eabb7bafdf7d3ae5e9f223aa5bdc1eece45ac569dc21b3b037520b4464768` |
| 3 | `licenses/nlohmann-LICENSE.txt` (29) | 0x1402CFFB9 | 0x1402CFFD6 | 0x2CEFD6 | 1 076 | `86b998c792894ccb911a1cb7994f7a9652894e7a094c0b5e45be2f553f45cf14` |
| 4 | `README.txt` (10) | 0x1402D040A | 0x1402D0414 | 0x2CF414 | 1 338 | `1d1908579f5ef53c0e30a94db26f50025ca9f70d4509b32e41a1a6bdaac3d8bb` |
| 5 | `Start g3 Companion.cmd` (25) | 0x1402D094E | 0x1402D0967 | 0x2CF967 | 105 | `eb9e6d5b545d3506b81d354eca30f60ce1604cb80b320c901464d1cda232ccca` |
| 6 | `manifest.json` (13) | 0x1402D09D0 | 0x1402D09DD | 0x2CF9DD | 896 | `4d3a7a905e22ac3f6040be761083ea89b5231caa192f6078ac48b9f1a8f8ec14` |

All 7 files were recorded byte-exact to `X:\g3\recovered\notes\launcher_embedded\` (same relative names) so
phase 2 can embed them verbatim (e.g. `include_bytes!`).

Notes:
- The carved core `X:\g3\components\embedded_50553.exe` is byte-identical to entry 0.
- The carved `X:\g3\components\embedded_2ba75e.exe` (68 096 bytes) is **truncated**: it is the first 68 096
  bytes of entry 1 and lacks the 8 288-byte Authenticode certificate (security directory at 68096/8288).
  Use `launcher_embedded\libusb0.dll` (76 384 bytes) instead.
- The cache-directory suffix `4d3a7a905e22ac3f` is the first 16 hex digits of SHA-256(`manifest.json`).
  The binary does **not** compute it; it is the literal `0.1.20-4d3a7a905e22ac3f` (len 23, 0x14005153C).
- `manifest.json` (`"kind": "unsigned-development-thin-relay"`) lists SHA-256 for files 0-5, but **the launcher
  never hashes anything** (no SHA-256 code/constants in launcher code; the SHA constants in the file lie
  inside the embedded core). Validation is exact byte comparison with the embedded copy.
- `Start g3 Companion.cmd` content (CRLF): `@echo off` / `cd /d "%~dp0"` /
  `"%~dp0g3-companion.exe" connect --server "https://example.invalid` / `pause`.

### 1.2 `prepare_runtime_cache()` -> `io::Result<PathBuf>` (0x14000611D)

Used by GUI worker thread and by `--verify`. Errors are `io::Error`; "custom" errors are created by
`io_error_other` (0x1400073C9): `io::Error::new(kind byte 40 (= ErrorKind::Other in this std), String)`;
their `Display` is just the message.

```
base = env::var_os("LOCALAPPDATA")                          // key len 12
    else Err(custom "Windows profile unavailable")          // len 27
dir = PathBuf::from(base)
for comp in ["g3", "Companion", "0.1.20-4d3a7a905e22ac3f"]:
    dir.push(comp)
    ensure_cache_dir(&dir)?                                 // each level validated
for (name, data) in EMBEDDED_FILES (order of table above):
    path = dir.join(name)                                   // "licenses/x.txt": '/' is a separator on Windows
    if let Some(parent) = path.parent() {
        if parent != dir (Path component-wise equality) { ensure_cache_dir(parent)? }   // creates "licenses"
    }
    match fs::symlink_metadata(&path) {
      Err(e) if e.kind() == NotFound =>      // Win32 2,3,15,53,67
          f = OpenOptions{write:true, create_new:true}.open(&path)?   // share mode 7 (default)
          f.write_all(data)?                 // retries ErrorKind::Interrupted; 0-byte write -> WriteZero error
          FlushFileBuffers(f) else Err(last OS error)
          close; continue                    // written file is NOT re-read/verified
      Err(e) => return Err(e)
      Ok(md):
          if md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT (0x400):
               return Err(custom "Linked runtime file rejected")                    // len 28
          if md.file_attributes() & FILE_ATTRIBUTE_DIRECTORY (0x10):
               return Err(custom "Companion runtime cache differs from this release") // len 49
          bytes = fs::read(&path)?          // File::open (read) + read_to_end (size hint = file size)
          if bytes != data: return Err(custom "Companion runtime cache differs from this release")
    }
return Ok(dir)
```

`ensure_cache_dir(p)` (0x140006F68):
```
if !p.exists() {                 // std fs::metadata(p) (follows links); ANY error counts as "missing"
    CreateDirectoryW(p, NULL) else return Err(last OS error)     // NOT create_dir_all
}
md = fs::symlink_metadata(p)?
if md.file_attributes() & 0x400 (reparse point): Err(custom "Companion cache must not be a link")  // len 34
if md.file_attributes() & 0x10 (directory):      Ok(())
else:                                            Err(custom "Companion cache is not a directory")  // len 34
```

Consequences to preserve:
- Cache layout: `%LOCALAPPDATA%\g3\Companion\0.1.20-4d3a7a905e22ac3f\{g3-companion.exe, libusb0.dll,
  README.txt, Start g3 Companion.cmd, manifest.json, licenses\libusb-LGPL.txt, licenses\nlohmann-LICENSE.txt}`.
- Missing files are (re)created; existing files must match exactly; nothing is ever overwritten or deleted.
  A truncated/modified file makes every start fail until the user deletes it.
- Extra files in the directory are ignored. No locking; concurrent instances are prevented by the mutex (3.2).

---------------------------------------------------------------------------------------------------

## 2. Command line (launcher_main, 0x140004832)

`args = std::env::args().skip(1).collect::<Vec<String>>()` (exact, case-sensitive comparisons).

| Condition | Behaviour | Exit code |
|---|---|---|
| `args == ["--help"]` | `print!` to **stdout**: `"g3 Companion 0.1.20\nRun this executable to connect to https://example.invalid checks the embedded runtime without accessing USB.\n"` | 0 |
| `args == ["--verify"]` | `prepare_runtime_cache()`; Ok -> stdout `"g3 Companion 0.1.20: embedded runtime verified\n"`; Err -> error path | 0 / 1 |
| any other non-empty args | error `custom "Unsupported launcher argument"` (len 29) -> error path | 1 |
| no args | GUI (section 3) | 0 / 1 |

Format pieces (verbatim): help = `"g3 Companion "`(16) + `"0.1.20"` + `"\nRun this executable to connect to "`(35)
+ `"https://example.invalid` + `".\n--verify checks the embedded runtime without accessing USB.\n"`(62)
(fmt at 0x1400511D8). Verify = `"g3 Companion "` + `"0.1.20"` + `": embedded runtime verified\n"`(28) (0x140051140).
Note `--verify` DOES create/extract the cache (the text "without accessing USB" only means the core is not run).

**Error path** (any `Err(e)` from main): write to **stderr** `"g3 Companion: {e}\n"` (pieces at 0x140051370:
`"g3 Companion: "`(17), `"\n"`; `e` = `io::Error` Display, i.e. custom message, or OS message + ` (os error N)`).
Then, **only if the process was started with no arguments** (`env::args_os().len() == 1`):
`MessageBoxW(NULL, "The companion could not open its window. Please download a fresh copy and try again."(84),
"g3 Companion"(15), MB_ICONERROR 0x10)`. Exit code 1.
Because the exe is GUI-subsystem, stdout/stderr output is only visible when redirected.

---------------------------------------------------------------------------------------------------

## 3. GUI startup

### 3.1 Sequence (no arguments)
```
name = "Local\\g3CompanionDesktop"                    // len 27
m = CreateMutexW(NULL, FALSE, name)   ; err = GetLastError()
if m == NULL: return Err(last OS error)                   // -> error path
if err == ERROR_ALREADY_EXISTS (183):
    w = FindWindowW("g3CompanionDesktopV1", NULL)      // class name, len 23
    if w: ShowWindow(w, SW_RESTORE 9); SetForegroundWindow(w)
    else: MessageBoxW(NULL, "g3 Companion is already starting. Check your taskbar for its window."(71),
                      "g3 Companion", MB_ICONINFORMATION 0x40)
    CloseHandle(m); return Ok  (exit 0)
SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4)   // result ignored
dpi = GetDpiForSystem(); if dpi < 97: dpi = 96              // only system DPI is used, never re-queried except in WM_PAINT
allocate queue (3.4), stop flag Arc<AtomicBool>(false), UiState (section 5) with dpi
RegisterClassW{style 0, lpfnWndProc=wndproc, hInstance=GetModuleHandleW(NULL), hIcon NULL,
               hCursor=LoadCursorW(NULL, IDC_ARROW), hbrBackground NULL, menu NULL,
               class "g3CompanionDesktopV1"}  == 0  -> Err(last OS error)
rect = {0,0, 640*dpi/96, 440*dpi/96}; AdjustWindowRectEx(&rect, 0x02CA0000, FALSE, 0)
hwnd = CreateWindowExW(0, class, "g3 Companion", 0x02CA0000 /*WS_CLIPCHILDREN|WS_CAPTION|WS_SYSMENU|WS_MINIMIZEBOX*/,
                       CW_USEDEFAULT, CW_USEDEFAULT, rect.w, rect.h, NULL, NULL, hInst, NULL)
       == NULL -> Err(last OS error)   (class string freed; UiState dropped; mutex closed)
icon = CreateIconFromResourceEx(ICON_PNG, 0x10AD4, TRUE, 0x00030000, 0, 0, LR_DEFAULTCOLOR)   // 256x256 PNG, see 7
if icon: SendMessageW(hwnd, WM_SETICON, ICON_BIG, icon); SendMessageW(hwnd, WM_SETICON, ICON_SMALL, icon)
fonts (order): f16 = font(16,400); f13 = font(13,400); f24 = font(24,600); f32 = font(32,600)
create the 13 child controls (section 4.2)
start worker (3.3)
ui_refresh()
SetTimer(hwnd, 1, 250, NULL)
ShowWindow(hwnd, SW_SHOW 5); UpdateWindow(hwnd)
message loop (3.5)
after loop: ui_shutdown_worker(); DestroyIcon(icon) if any; DeleteObject(each font); drop state; CloseHandle(mutex); exit 0
```
Window is not resizable and has no maximize box. There is no WM_DPICHANGED handling.

### 3.2 Fonts (`ui_create_font`, 0x14000142D)
`CreateFontW(-(dpi*size)/96 /*i32, truncating*/, 0,0,0, weight, FALSE,FALSE,FALSE, DEFAULT_CHARSET 1,
OUT_DEFAULT_PRECIS 0, CLIP_DEFAULT_PRECIS 0, CLEARTYPE_QUALITY 5, DEFAULT_PITCH|FF_DONTCARE 0, "Segoe UI")`.
Handles are pushed into a Vec and deleted on exit.

### 3.3 Worker start (inside launcher_main, before first refresh)
```
state.generation += 1            // u64, starts at 0 -> 1 (only ever one worker in practice)
state.running = true; state.paired = false; state.installing = false; state.blocked = false
state.code = ""; state.code_deadline = None
state.pill_kind = "waiting"; state.pill_text.clear()
state.title = "Connecting"(10); state.detail = "Connect one pair of goggles. Preparing the companion…"(55)
state.stop = new Arc<AtomicBool>(false)
state.worker = Some(std::thread::spawn(move || worker_run_child(stop, queue, generation)))  // unnamed thread,
                         // stack from RUST_MIN_STACK or 2 MiB default; spawn failure panics "failed to spawn thread"
```

### 3.4 Event queue (`event_queue_push` 0x14000150A / `event_queue_pop` 0x14000A17A)
`Arc<Mutex<VecDeque<(u64 generation, Event)>>>`, 64-byte items. Push: lock; if `len >= 32` pop_front (drop
oldest); push_back. If the mutex is poisoned the item is dropped. UI pops everything on each refresh.
The UI is **not** notified by message; it polls every 250 ms (WM_TIMER).

### 3.5 Message loop and custom messages
```
while GetMessageW(&msg, NULL, 0, 0) > 0:
    if msg.hwnd == hwnd and 0x8001 <= msg.message <= 0x8003:
        0x8001 (close request):  if !state.running -> close()
                                 else r = MessageBoxW(hwnd, CLOSE_TEXT, "Close companion"(15), 0x134 /*MB_YESNO|MB_ICONWARNING|MB_DEFBUTTON2*/)
                                      if r == IDYES (6): close()
                 close() = ui_shutdown_worker(); DestroyWindow(hwnd)
        0x8002 (command, wParam = control id):
            101 'Copy code'  : ui_expire_pairing_code(now); if is_valid_pairing_code(state.code) && OpenClipboard(hwnd):
                               w = UTF-16 of code + NUL (24 bytes); h = GlobalAlloc(GMEM_MOVEABLE, 2*w.len)
                               if h: p = GlobalLock(h); if !p or (memcpy, GlobalUnlock, !EmptyClipboard()) or
                                     !SetClipboardData(CF_UNICODETEXT 13, h): GlobalFree(h)
                               CloseClipboard()        // all failures silent
            102 'Open website': ShellExecuteW(hwnd, "open", "https://example.invalid NULL, NULL, SW_SHOWNORMAL 1)
            104 'Quit'        : PostMessageW(hwnd, WM_CLOSE, 0, 0)
            105 'Download DJI Assistant': only if state.driver_issue:
                               ShellExecuteW(hwnd, "open", "https://www.dji.com/downloads/softwares/dji-assistant-2-consumer-drones-series"(78), NULL, NULL, 1)
            other ids: ignored
        0x8003 (timer): ui_refresh()
    elif !IsDialogMessageW(hwnd, &msg): TranslateMessage; DispatchMessageW
```
CLOSE_TEXT (len 143): `"Closing disconnects the website. If an installation is running, keep USB and power connected and wait for its result.\n\nClose the companion now?"`

`ui_shutdown_worker` (0x14000175D): `stop.store(true)`; take `state.worker` and `join()` it (blocks the UI thread
until the worker notices the flag, at most ~100 ms + child teardown); then `ui_on_child_exited(state.generation)`.

---------------------------------------------------------------------------------------------------

## 4. Window, controls, painting

All coordinates are DIPs at 96 dpi; every value v is scaled as `(dpi * v) / 96` (i32 division).
COLORREF values are given as `0x00BBGGRR` with the equivalent `#RRGGBB`.

### 4.1 `wndproc` (0x140002AE8)
| Msg | Action |
|---|---|
| WM_DESTROY (2) | KillTimer(hwnd,1); PostQuitMessage(0); return 0 |
| WM_PAINT (0xF) | see 4.3; return 0 |
| WM_CLOSE (0x10) | PostMessageW(hwnd, 0x8001, 0, 0); return 0 (never DefWindowProc) |
| WM_DRAWITEM (0x2B) | see 4.4; return TRUE |
| WM_COMMAND (0x111) | if `wParam < 0x10000` (HIWORD == 0): PostMessageW(hwnd, 0x8002, wParam, 0); return 0. Else DefWindowProc |
| WM_TIMER (0x113) | PostMessageW(hwnd, 0x8003, 0, 0); return 0 |
| WM_CTLCOLOREDIT (0x133) / WM_CTLCOLORSTATIC (0x138) | id = GetDlgCtrlID(lParam); bg = id in 201..=204 ? 0x2A1714 (#14172A) : 0x0F0807 (#07080F); SetBkColor(hdc,bg); text = id in {201,210} ? 0xFBF1EE (#EEF1FB) : id==203 ? 0xFF8C6C (#6C8CFF) : 0xC0A09A (#9AA0C0); SetTextColor; SetDCBrushColor(hdc,bg); return GetStockObject(DC_BRUSH) |
| other | DefWindowProcW |

### 4.2 Child controls (`ui_create_control` 0x140002978)
`CreateWindowExW(0, class, text, style | WS_CHILD|WS_VISIBLE (0x50000000) | (class=="STATIC" ? SS_NOPREFIX 0x80 : 0),
x,y,w,h (scaled), hwnd, (HMENU)id, hInst, NULL)` then `SendMessageW(ctrl, WM_SETFONT, font, TRUE)`. Creation order:

| # | class | initial text (len) | x,y,w,h | style bits | id | font | role / stored in |
|---|---|---|---|---|---|---|---|
| 1 | STATIC | `g3` (5) | 94,23,300,31 | SS_LEFT 0 | 210 | f24 (600) | brand |
| 2 | STATIC | `COMPANION` (9) | 95,60,300,20 | 0 | 0 | f13 | brand subtitle |
| 3 | STATIC | `0.1.20` (6) | 414,93,202,22 | SS_RIGHT 2 | 0 | f13 | version |
| 4 | STATIC | `Not connected` (13) | 460,30,156,40 | SS_OWNERDRAW 0x0D | 212 | f13 | status pill (`state.h_pill`) |
| 5 | STATIC | `https://example.invalid` (24) | 24,93,380,22 | 0 | 0 | f13 | URL text (not clickable) |
| 6 | STATIC | `Connecting` (10) | 44,148,552,32 | 0 | 201 | f24 (600) | title (`h_title`) |
| 7 | STATIC | `` (0) | 44,190,552,52 | 0 | 202 | f16 | detail (`h_detail`, wraps) |
| 8 | EDIT | `—` (3) | 44,252,342,46 | ES_READONLY\|ES_CENTER 0x801 | 203 | f32 (600) | pairing code (`h_code`) |
| 9 | BUTTON | `Copy code` (9) | 406,252,190,44 | WS_TABSTOP\|BS_OWNERDRAW 0x1000B | 101 | f16 | (`h_copy`) |
| 10 | BUTTON | `Download DJI Assistant` (22) | 44,252,280,44 | 0x1000B | 105 | f16 | (`h_dji`) overlaps code+copy |
| 11 | STATIC | `` (0) | 44,309,552,22 | 0 | 204 | f13 | code expiry / hint (`h_hint`) |
| 12 | BUTTON | `Open website` (12) | 24,364,190,44 | 0x1000B | 102 | f16 | |
| 13 | BUTTON | `Quit` (4) | 506,364,110,44 | 0x1000B | 104 | f16 | |

Client area 640x440. The EDIT has no border style (no WS_BORDER / ES_AUTOHSCROLL).

### 4.3 WM_PAINT
```
hdc = BeginPaint; dpi = max(GetDpiForSystem(), 96 if <97); S(v) = dpi*v/96
FillRect(client, 0x0F0807 #07080F)                                     // fill = SetDCBrushColor + DC_BRUSH
FillRect({S24,S124,S616,S344}, 0x2A1714 #14172A)                       // card
FillRect({S24,S124,S320,S127}, 0xFF8C6C #6C8CFF)                       // accent bar left half
FillRect({S320,S124,S616,S127}, 0xFF6CB1 #B16CFF)                      // accent bar right half
icon = SendMessageW(hwnd, WM_GETICON, ICON_BIG, 0); if icon: DrawIconEx(hdc, S24, S24, icon, S56, S56, 0, NULL, DI_NORMAL)
EndPaint
```

### 4.4 WM_DRAWITEM
**Status pill** (`CtlID == 212`, checked first):
```
SaveDC; r = rcItem; s = (r.bottom - r.top) as f32 / 40.0
FillRect(r, 0x281A15 #151A28)
pen = CreatePen(PS_SOLID, 1, 0x533E36 #363E53); select pen + GetStockObject(HOLLOW_BRUSH)
RoundRect(r.left, r.top, r.right, r.bottom, (6*s) as i32, (6*s) as i32); restore pen; DeleteObject(pen)
idx = GetWindowLongPtrW(pill, GWLP_USERDATA)
if idx in 1..=3: fill = [0x807068 #687080, 0x5BB8E9 #E9B85B, 0x8DC34F #4FC38D][idx-1]; ring = 0x8DC34F (#4FC38D)
else:            fill = 0x807068 (#687080);                                            ring = 0x8B776B (#6B778B)
cx = r.left + (18*s) as i32; cy = (r.top + r.bottom)/2
rr = (7*s) as i32; pen = CreatePen(PS_SOLID, max(2*s,1.0) as i32, ring); Ellipse(cx-rr, cy-rr, cx+rr, cy+rr)  // hollow
br = CreateSolidBrush(fill); select br + GetStockObject(NULL_PEN 8)
d = (2.7*s) as i32; Ellipse(cx-d, cy-d, cx+d+1, cy+d+1)
text = GetWindowTextW(pill, buf[80]); tr = r; tr.left += (33*s) as i32; tr.right -= (8*s) as i32
SetBkMode(TRANSPARENT); SetTextColor(0xFBF1EE #EEF1FB); SelectObject(WM_GETFONT of pill)
DrawTextW(text, tr, DT_RIGHT|DT_VCENTER|DT_SINGLELINE|DT_END_ELLIPSIS)   (0x8022)
RestoreDC; return TRUE
```
(float->int casts are Rust saturating `as i32`.)

**Owner-draw buttons** (`CtlType == ODT_BUTTON 4`; else DefWindowProc):
```
SaveDC; st = itemState
if st & ODS_DISABLED(4): bg = 0x2A1714 (#14172A); fg = 0xC0A09A (#9AA0C0)
else: bg = (st & ODS_SELECTED(1)) ? 0x834E43 (#434E83) : (CtlID == 102 ? 0xD66C50 (#506CD6) : 0x402B25 (#252B40))
      fg = 0xFBF1EE (#EEF1FB)
FillRect(rcItem, bg); SetBkMode(TRANSPARENT); SetTextColor(fg); select WM_GETFONT font if non-null
DrawTextW(GetWindowTextW(buf[80]), rcItem, DT_CENTER|DT_VCENTER|DT_SINGLELINE)
if st & ODS_FOCUS(0x10): rc = rcItem; InflateRect(rc,-4,-4); DrawFocusRect
RestoreDC; return TRUE
```
So "Open website" (102) is the accent (blue) button; others are dark.

---------------------------------------------------------------------------------------------------

## 5. UI state (`UiState`, heap, 280 bytes)

| Off | Field | Type | Initial |
|---|---|---|---|
| 0 | `code` (pairing code) | String | "" |
| 24 | `title` | String | "" then "Connecting" |
| 48 | `detail` | String | "" then "Connect one pair of goggles. Preparing the companion…" |
| 72 | `pill_kind` | String: "waiting" / "checking" / "usb_problem" / "stock" / "g3" | "" then "waiting" |
| 96 | `pill_text` (goggles serial; stored, never displayed) | String | "" |
| 120 | `code_deadline` | Option<Instant> (nanos==1e9 = None) | None |
| 136 | `generation` | u64 | 0 then 1 |
| 144 | `running` | bool | false then true |
| 145 | `paired` | bool | false |
| 146 | `installing` | bool | false |
| 147 | `driver_issue` (show DJI button) | bool | false |
| 148 | `blocked` (an error/"not connected" message is showing) | bool | false |
| 152 | fonts | Vec<HFONT> | |
| 176 | queue | Arc<Mutex<VecDeque<(u64,Event)>>> | |
| 184 | stop | Arc<AtomicBool> | |
| 192 | worker | Option<JoinHandle<()>> | None |
| 216..264 | h_title(201), h_detail(202), h_code(203), h_hint(204), h_copy(101), h_dji(105), h_pill(212) | HWND | |
| 272 | dpi | u32 | |

---------------------------------------------------------------------------------------------------

## 6. Child process (`worker_run_child`, 0x140007482, runs on the worker thread)

```
dir = match prepare_runtime_cache() { Ok(d) => d, Err(_) => { push(gen, RuntimeUnavailable); push(gen, ChildExited); return } }
if stop.load(): push(gen, ChildExited); return
job = CreateJobObjectW(NULL, NULL)                          else -> FAIL
JOBOBJECT_EXTENDED_LIMIT_INFORMATION (0x90 bytes, zeroed) with BasicLimitInformation.LimitFlags =
      JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE (0x2000)
SetInformationJobObject(job, JobObjectExtendedLimitInformation 9, &info, 0x90)  else CloseHandle(job) -> FAIL
cmd = Command::new(dir.join("g3-companion.exe"))
        .current_dir(&dir)
        .args(["connect", "--server", "https://example.invalid "--desktop"])
        .stdin(Stdio::piped()) .stdout(Stdio::piped()) .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW 0x08000000)
      // environment inherited unchanged; no env vars added
child = cmd.spawn()                                          else CloseHandle(job) -> FAIL
if !AssignProcessToJobObject(job, child.process_handle):
      err = last OS error; child.kill() (TerminateProcess 1); child.wait(); drop child; CloseHandle(job) -> FAIL(err)
guard = ChildGuard{child, job}
stdin = guard.child.stdin.take()  else -> FAIL(custom "missing start gate")         // len 18
stdin.write_all(b"start\n")  (6 bytes; Interrupted retried) ; drop(stdin) /* CloseHandle -> child sees EOF */
                                                             on error -> FAIL
stdout = guard.child.stdout.take() else -> FAIL(custom "missing status pipe")       // len 19
reader = thread::spawn(move || status_reader_thread(queue.clone(), stdout, gen))   // unnamed
loop {
    if stop.load(): break(Ok)
    match child.try_wait() {                  // WaitForSingleObject(h,0)
        WAIT_TIMEOUT        => thread::sleep(100 ms)          // std high-res waitable timer, fallback Sleep(100)
        WAIT_OBJECT_0       => GetExitCodeProcess (value IGNORED; failure -> error) ; break(Ok)
        WAIT_FAILED         => break(Err(last OS error))
    }
}
Ok:  drop(guard) ; reader.join() ; push(gen, ChildExited)
Err: reader detached (handle closed, not joined); drop(guard); push(gen, RuntimeUnavailable); push(gen, ChildExited)
FAIL(any error above): push(gen, RuntimeUnavailable); push(gen, ChildExited)   // error value itself is discarded
```
`drop(ChildGuard)` (`child_guard_drop` 0x140009813): `TerminateJobObject(job, 1)`; `child.kill()`
(`TerminateProcess(h,1)`; ERROR_ACCESS_DENIED tolerated if already exited); `child.wait()` (closes any remaining
stdin, `WaitForSingleObject(INFINITE)` + `GetExitCodeProcess`, result ignored); close process/thread/pipe handles;
`CloseHandle(job)`.

Resulting command line (Rust std quoting: program always quoted, args without spaces unquoted):
`"%LOCALAPPDATA%\g3\Companion\0.1.20-4d3a7a905e22ac3f\g3-companion.exe" connect --server https://example.invalid --desktop`
(`CreateProcessW` with bInheritHandles=TRUE, STARTF_USESTDHANDLES, flags CREATE_NO_WINDOW|CREATE_UNICODE_ENVIRONMENT,
lpEnvironment NULL, cwd = cache dir; stderr handle = `\\.\NUL`). Std pipes: Rust `anon_pipe` (parent end
overlapped, hence `WriteFileEx`/`ReadFileEx` + alertable `SleepEx` in the binary).

Protocol contract with the core ("start gate"/"status pipe"):
- **start gate** = child stdin. The process is created *not* suspended and assigned to the kill-on-close job
  afterwards; the launcher then writes exactly `start\n` and closes stdin. The core (with `--desktop`) must wait for
  that line before doing anything (so it never runs outside the job). See core spec for the core side.
- **status pipe** = child stdout; carries `g3_EVENT <json>\n` lines (section 7). Anything else is ignored.
- Exit codes of the core are never inspected. There is **no restart**: after the core exits the UI shows
  "Disconnected" and the user must reopen the app.

---------------------------------------------------------------------------------------------------

## 7. g3_EVENT protocol as consumed (`status_reader_thread`, 0x140007E80)

### 7.1 Line framing
- BufReader capacity 8192 (0x2000); reads via `ReadFileEx(stdout, buf, 0x2000)`. Read error BROKEN_PIPE
  (ErrorKind 11) or 0 bytes = EOF; any other error also ends the thread. A partial last line at EOF is dropped.
- A line is the bytes up to and including `\n`. If the accumulated raw line (incl. `\n`) would exceed **257**
  bytes, the whole line is discarded (bytes skipped until the next `\n`).
- Line must be valid UTF-8 (else ignored). Trailing `\r`/`\n` characters are trimmed (`trim_end_matches(['\r','\n'])`).
- Trimmed length must be <= **256** bytes and the line must start with `g3_EVENT ` (12 bytes, one space).
  The JSON text is the rest of the line after these 12 bytes (no further trimming; leading/trailing JSON
  whitespace is allowed by the parser).
- Pre-scan of the JSON text (outside strings, tracking `"` and `\` escapes inside strings): `[`/`{` increase depth,
  reaching depth **65** -> reject ("JSON nesting limit exceeded"); `]`/`}` at depth 0 -> reject
  ("unbalanced JSON delimiters"). These messages are internal only (line silently ignored).
- Parse one value, skip whitespace, must be at end ("trailing JSON data") else ignored.
  Root must be an **object**. Valid events are pushed as `(gen, Event)` to the queue; invalid lines are ignored.

### 7.2 JSON parser semantics (`json.rs`)
- Whitespace: space, `\t`, `\n`, `\r`.
- Values: `null`, `true`, `false` (prefix match of the literal; following chars are not checked here),
  numbers, strings, arrays, objects. Value model: Null, Bool, Number(f64), String, Array(Vec), Object(BTreeMap<String,Value>).
- Number: take the maximal run of `[0-9+\-.eE]` and parse with Rust `f64::from_str` (so `+1`, `1.`, `.5`, `01`
  are accepted; failure -> "bad number").
- Strings: raw bytes copied (control characters NOT rejected); escapes `\" \\ \/ \b \f \n \r \t \uXXXX`;
  `\u` takes exactly 4 chars parsed by `u32::from_str_radix(_,16)` (a leading `+` is tolerated, `-` rejected);
  surrogates / invalid scalars become U+FFFD (no surrogate-pair joining). Result = `String::from_utf8_lossy`.
  Other escapes -> "bad escape"; missing quote -> "unterminated string".
- Objects: keys must be strings, `:` required, duplicate keys: **last value wins** (key count not increased).
- Error strings (internal): `unexpected end`, `bad literal`, `expected ',' or ']'`, `expected ',' or '}'`,
  `expected ':'`, `bad number`, `unterminated string`, `bad escape`, `bad \u`, `expected string`.
- Helper `get_str(obj,key)` returns the string value or "" if missing/not a string.

### 7.3 Event mapping (all keys exact; `n` = number of keys in the root object)
`kind = get_str("kind")`, checked in this order:

| kind | Required shape | Event (internal tag) |
|---|---|---|
| `usb_problem` | `n == 2`; `code` string in {`driver_missing`, `driver_problem`, `interface_missing`, `not_responding`, `multiple`, `unknown`} | `UsbProblem{code}` (6) |
| `installation` | `n == 2`; `active` is a bool | `Installation{active}` (5) |
| `pairing` | `expires_in` is a Number, integral, 1 <= x <= 300; `n == 3`; `user_code` string passes `is_valid_pairing_code` | `Pairing{user_code, expires_in as u64}` (3) |
| `device_status` | `n == 4`; `g3_installed` is a bool; `goggles_sn` = get_str, length 8..=32, only `[0-9A-Z]`; `g3_version` = get_str, length <= 32 (may be empty/missing-as-"" if some other 4th key exists), only `[0-9A-Za-z.+-]` | `DeviceStatus{goggles_sn, g3_version, g3_installed}` (7) |
| any other | `n == 1` (only `kind`) and kind is one of: `waiting_for_goggles`(0) `connecting`(1) `connected`(2) `paired`(4) `discovery_unavailable`(8) `device_unavailable`(9) `website_unavailable`(10) `runtime_unavailable`(11) `reconnecting`(12) `stopped`(13) | simple event |

Anything not matching is ignored. Launcher-internal events: `ChildExited` (14) pushed by the worker
(and `RuntimeUnavailable` (11) on any worker failure). Examples:
```
g3_EVENT {"kind":"connecting"}
g3_EVENT {"kind":"pairing","user_code":"ABCDE-FGH23","expires_in":300}
g3_EVENT {"kind":"device_status","goggles_sn":"1ABCD2345678","g3_version":"1.2.0","g3_installed":true}
g3_EVENT {"kind":"usb_problem","code":"driver_missing"}
g3_EVENT {"kind":"installation","active":true}
```

### 7.4 Pairing code format (`is_valid_pairing_code`, 0x1400060B5)
Valid iff byte length == 11, byte[5] == `-`, and every other byte is in the 32-char alphabet
`ABCDEFGHJKLMNPQRSTUVWXYZ23456789` (0x140051390; Crockford-like: no `I`, `O`, `0`, `1`). I.e. `XXXXX-XXXXX`.
The launcher only validates (events + Copy button); it never generates codes.

---------------------------------------------------------------------------------------------------

## 8. Applying events to the UI (`ui_refresh`, 0x1400017B9; called on every 250 ms timer and once at startup)

```
ui_expire_pairing_code(Instant::now())
lock queue (if poisoned: skip draining)
while let Some((gen, ev)) = queue.pop_front():
    if ev == ChildExited: ui_on_child_exited(gen); continue
    if gen != state.generation or !state.running: drop ev; continue
    if state.installing and ev in {WaitingForGoggles, Connecting, Connected, UsbProblem, DeviceStatus, DeviceUnavailable}:
        drop ev; continue                         // bitmask 711 = bits 0,1,2,6,7,9
    if ev is UsbProblem: handle (below); continue
    state.driver_issue = false
    apply ev (table below)
unlock
if state.worker is finished: join it (take)
ui_expire_pairing_code(Instant::now())
render (8.3)
```

### 8.1 Per-event effects
"T"=title, "D"=detail, "kind"=pill_kind. Unlisted fields unchanged. "clear code" = `code=""; code_deadline=None`.

| Event | Effects |
|---|---|
| WaitingForGoggles (0) | kind="waiting"; pill_text=""; blocked=false; T=`Waiting for goggles`(19); D=`The companion is running. Connect and power on one pair of goggles to continue.`(79) |
| Connecting (1) | kind="checking"; T=`Checking for g3…`(21); D=`Keep your goggles connected.`(28) |
| Connected (2) | T=`Companion ready`(15); D=`Open Live Management on the website to connect.`(47) |
| Pairing{c,e} (3) | paired=false; code=c; code_deadline = now.checked_add(e seconds) (None on overflow); blocked=false; T=`Companion ready`; D=`Open Live Management, or enter this code in manual connection.`(62) |
| Paired (4) | paired=true; clear code; T=`Waiting for goggles`(19); D=`Keep this window open while managing your goggles on the website.`(65) |
| Installation{active} (5) | installing=active. If active: blocked=false; T=`Installing g3`(16); D=`Keep this window open and your goggles connected. This may take a few minutes.`(78). If !active and !blocked: T=`Companion connected`(19); D=`Follow the installation result on the website. Keep your goggles connected.`(75). If !active and blocked: nothing else |
| UsbProblem{code} (6) | kind="usb_problem"; blocked=true; pill_text=""; driver_issue = code in {driver_missing, driver_problem}; T/D by code (table 8.2). Code is NOT cleared |
| DeviceStatus{sn,ver,installed} (7) | pill_text=sn; blocked=false. installed: kind="g3"; T=`g3 connected`(15); D=`format!("g3 {}", ver)` (piece `"g3 "`, 6). Not installed: kind="stock"; T=`Goggles connected`(17); D=`Keep this window open and your goggles connected. Follow the installation status on the website.`(96) |
| DiscoveryUnavailable (8) | D=`Automatic discovery is unavailable. Copy the code into manual pairing on the website.`(85) (title unchanged) |
| DeviceUnavailable (9) | blocked=true; clear code; T=`Goggles not found`(17); D=`Connect and power on one pair of goggles. The connection is checked automatically.`(82) |
| WebsiteUnavailable (10) | was = installing; installing=false; if T == `Pairing code expired`: stop (ignore). Else blocked=true; clear code; if was: T=`Installation needs checking`(27), D=`Delivery is unavailable. Keep the same goggles connected and check the result on the website. Installation is not confirmed.`(124); else T=`Website connection ended`(24), D=`Check your internet connection. Keep this window open while the connection is restored.`(87) |
| RuntimeUnavailable (11) | blocked=true; clear code; T=`Could not start companion`(25); D=`The local runtime could not be prepared or started. Download a fresh copy; if this persists, contact support.`(109) |
| Reconnecting (12) | paired=false; installing=false; blocked=false; clear code; kind="waiting" (pill_text kept); T=`Reconnecting`(12); D=`Keep this window open and your goggles connected. Checking the connection automatically.`(88) |
| Stopped (13) | installing=false; if blocked or T == `Pairing code expired`: ignore. Else blocked=true; clear code; T=`Connection ended`(16); D=`Check USB and your internet connection. Keep this window open while the connection is restored.`(95) |

(For 10 and 13 the earlier `driver_issue=false` has already been applied even when the event is then ignored.)

`ui_on_child_exited(gen)` (0x1400012DC), only if `gen == state.generation`:
`running=false; installing=false; clear code;` then if `T != "Pairing code expired"` and `!blocked`:
T=`Disconnected`(12); D = paired ?
`Companion stopped unexpectedly. Close and reopen it, then check the website. Interrupted actions are not repeated automatically.`(128)
: `Companion stopped unexpectedly. Close and reopen it, then check the website for the result of any interrupted action.`(117).

`ui_expire_pairing_code(now)` (0x140001228): if `code_deadline` is Some and `deadline <= now`:
`code=""; code_deadline=None; T=`Pairing code expired`(20); D=`Waiting for a new pairing code…`(33)`.

### 8.2 USB problem texts
| code | driver_issue | Title (len) | Detail (len) |
|---|---|---|---|
| `driver_missing` | true | `DJI USB driver needed` (21) | `Install DJI Assistant 2 (Consumer Drones Series) with its drivers. Close Assistant, then reconnect your goggles.` (112) |
| `driver_problem` | true | `DJI USB driver needs attention` (30) | `Windows reports a driver problem. Repair the drivers using DJI Assistant 2, then close Assistant and reconnect.` (111) |
| `interface_missing` | false | `Goggles USB interface unavailable` (33) | `Reconnect your goggles with a data cable. Try another USB port if the control connection remains unavailable.` (109) |
| `multiple` | false | `Connect one pair of goggles` (27) | `Disconnect the other goggles. The connection is checked automatically.` (70) |
| `not_responding`, `unknown` | false | `Cannot reach goggles` (20) | `Close other goggles software, then reconnect your goggles. Check your data cable and USB port. Retrying automatically.` (118) |

### 8.3 Render (end of `ui_refresh`)
```
SetWindowTextW(h_title, T); SetWindowTextW(h_detail, D)
ShowWindow(h_dji,  driver_issue ? SW_SHOW : SW_HIDE)
ShowWindow(h_code, driver_issue ? SW_HIDE : SW_SHOW); ShowWindow(h_copy, same as h_code)
SetWindowTextW(h_code, code.is_empty() ? "—" : code)
secs = code_deadline.map(|d| d.saturating_duration_since(now).as_secs()).unwrap_or(0)
hint = if pill_kind == "usb_problem" { "Checking again automatically." (29) }
       else if !code.is_empty() { format!("Pairing code · expires in {}:{:02}", secs/60, secs%60) }   // piece len 27, then ":"
       else { "" }
SetWindowTextW(h_hint, hint)
EnableWindow(h_copy, !code.is_empty())
(pill_text, idx) =
    if !running                         -> ("Not connected"(13), 0)
    else if pill_kind == "usb_problem"  -> ("Check USB"(9), 2)
    else if blocked                     -> ("Not connected", 0)
    else if pill_kind == "g3"        -> ("g3 connected"(15), 3)
    else if pill_kind == "stock"        -> ("Goggles connected"(17), 2)
    else if pill_kind == "checking"     -> ("Checking goggles"(16), 2)
    else                                -> ("Companion ready"(15), 1)
SetWindowTextW(h_pill, pill_text); SetWindowLongPtrW(h_pill, GWLP_USERDATA, idx); InvalidateRect(h_pill, NULL, FALSE)
```
Pill dot colours by idx: 0 grey #687080 (ring #6B778B), 1 grey #687080 (ring #4FC38D), 2 amber #E9B85B
(ring #4FC38D), 3 green #4FC38D (ring #4FC38D) - see 4.4.

---------------------------------------------------------------------------------------------------

## 9. Threads, timing, lifecycle summary
- Threads: UI thread (all Win32 UI + state), worker thread (cache prep, spawn, 100 ms poll), reader thread
  (blocking stdout reads). Only the queue (mutex) and the stop flag (AtomicBool) are shared.
- Timers/constants: UI poll 250 ms (timer id 1); worker poll 100 ms; queue capacity 32 (drop oldest);
  line limits 257 raw / 256 trimmed; JSON depth 64; `expires_in` 1..=300 s; serial 8..=32; version <= 32.
- One worker per process lifetime (generation 1); child exit -> "Disconnected", no restart, no retry.
- Closing: WM_CLOSE / Quit -> confirmation only while `running`; on confirm: stop flag, join worker (job is
  terminated, child killed, reader joined), DestroyWindow -> WM_DESTROY -> quit loop -> exit 0.
- The job object guarantees the core dies if the launcher dies (KILL_ON_JOB_CLOSE).

---------------------------------------------------------------------------------------------------

## 10. Resources (`.rsrc`)
Only icons; **no manifest, no VERSIONINFO** (so DPI awareness is set at runtime, and the exe has no version
resource). recorded to `X:\g3\recovered\notes\launcher_rsrc\`:
- `RT_GROUP_ICON` id 1 (lang 1033): `GROUP_ICON_1_1033.bin` (104 bytes), 7 images, all 32-bpp **PNG** entries:
  16 (`ICON_1_1033.bin`, 780 B), 24 (1433 B), 32 (2243 B), 48 (4236 B), 64 (6706 B), 128 (21039 B),
  256 (`ICON_7_1033.bin`, 68308 B).
- `g3-companion.ico`: the group reassembled as a standard .ico (use as the exe icon resource, id 1).
- `window_icon_presbits_256.png`: the window icon blob used by `CreateIconFromResourceEx` (VA 0x1400402F0,
  0x10AD4 bytes) - byte-identical to `ICON_7_1033.bin` (256x256 PNG, SHA-256 6aca067a22fe17fc...).

---------------------------------------------------------------------------------------------------

## 11. Gaps / uncertainties
- UNCERTAIN: Rust toolchain version (fmt::rt placeholder layout suggests a recent 1.8x std). Irrelevant for behaviour.
- UNCERTAIN: two byte fields set in the `Command` struct (offsets 0x124=1, 0x125=2) are believed to be
  `Command::new` defaults (e.g. inherit-handles / quoting flags), not explicit builder calls.
- `pill_text` (goggles serial) is stored but never shown anywhere; kept for fidelity only.
- The `{:02}` second placeholder is inferred from the fmt spec (flags 0xE9, width Is(2)); the minutes field has no padding.
