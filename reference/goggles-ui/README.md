# g3workbench

The native Rust/egui frontend is connected to the backend contract in
`..\goggles-backend\CONTRACT.md`. That file supersedes the older frozen contract
in this directory's BRIEF.md and CLAUDE.md.

Open **g3workbench.exe** from `..\goggles-backend\dist\g3workbench` after assembling
the distribution. The window title shows the UI package version.

At startup `GOGGLES_BACKEND` takes precedence over the saved backend path. If
either selects an executable, it must exist for the connection to start.
Automatic discovery looks beside the UI executable for
`runtime\g3workbench-backend.exe` first, then for `gogglesctl-backend.exe` beside
the UI executable, in its `runtime` folder, and on `PATH`, in that order.

First launch creates `%APPDATA%\g3workbench\config.json`. If
`%APPDATA%\goggles-ui\config.json` contains valid settings, its preferences
and explicit paths are imported and the old file stays in place. If the
current profile is unreadable, startup uses defaults and leaves the file in
place. Settings reports startup read or write failures.

Manual log exports default to `%LOCALAPPDATA%\g3workbench\logs\g3workbench.log`.
Edit the path on the Logs page to export elsewhere. Export creates the
destination's parent folders as needed. Settings and logs use the Windows
temporary directory as their base when the respective environment variable
is unset or empty.

Platform, Plugins, Logs, Tools and Settings are connected, including typed
confirmations, validation/drop review, mod toggles, transaction evidence, snapshot
preview, log export/follow, backend override, and persisted appearance settings.
The boot banner acknowledgement does not bypass the backend safety gate.

```powershell
cargo build --offline --locked --release --bin goggles-ui
```

Application and hardware test execution was deferred to the user's separate
testing window. See the backend README for build, test and hardware-check commands.
