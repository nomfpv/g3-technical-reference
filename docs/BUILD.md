# Build

## Prerequisites

- Windows x64 host, target `x86_64-pc-windows-msvc`.
- Rust stable with the MSVC toolchain (`rustup default stable-x86_64-pc-windows-msvc`). No `rust-toolchain` file pins a version.
- `goggles-backend` declares `edition = "2024"`, which needs rustc 1.85 or newer. `goggles-ui` declares `edition = "2021"`, and the `g3ctl` workspace sets `edition = "2021"` for all four members.
- MSVC C++ build tools (Visual Studio Build Tools) for the link step, as `goggles-backend/README.md` states.
- `Cargo.lock` is committed in `goggles-ui`, `goggles-backend` and `g3ctl`, so `--locked` resolves from the lock file.
- Windows-only dependencies are declared in the manifests, not added by hand: `windows-sys 0.59` under `[target.'cfg(windows)'.dependencies]` in `goggles-ui`, `windows-sys 0.61` in the same table in `goggles-backend`.
- Both `.cargo\config.toml` files set `rustflags = ["-C", "target-feature=+crt-static"]` for `cfg(all(windows, target_env = "msvc"))`, so the MSVC runtime is linked statically.
- `g3ctl` has no external crate dependencies. A real device run needs an existing libusb-win32 (`libusb0.dll`) binding for the DJI DUSS function; the build does not install or replace drivers.
- Release profiles set by the manifests: `goggles-ui` uses `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = true`, `panic = "abort"`; `goggles-backend` uses `strip = true`, `lto = "thin"`.

## Check

```powershell
cd reference\goggles-ui
cargo check --offline

cd ..\goggles-backend
cargo check --offline

cd ..\g3ctl
cargo check --offline
```

## Build

```powershell
cd reference\goggles-ui
cargo build --locked --release --bin goggles-ui

cd ..\goggles-backend
cargo build --locked --release --bin gogglesctl-backend

cd ..\g3ctl
cargo build --locked --release --bin g3ctl
```

- `goggles-ui`: no `[[bin]]` table, so the binary name is the package name — `target\release\goggles-ui.exe`.
- `goggles-backend`: `default-run = "gogglesctl-backend"`, package name `gogglesctl-backend` — `target\release\gogglesctl-backend.exe`.
- `g3ctl`: `crates\g3-cli\Cargo.toml` declares `[[bin]] name = "g3ctl"` — `target\release\g3ctl.exe`.

## Test

```powershell
cd reference\goggles-ui
cargo test --offline --all-targets

cd ..\goggles-backend
cargo test --offline --all-targets

cd ..\g3ctl
cargo test --offline
```

## Distribution

`goggles-backend\Build-Distribution.ps1` packages an already-built `dist\Goggles 3 Control` folder from the release references. It takes an optional `-UiRoot` (default `..\goggles-ui`), creates `dist\Goggles 3 Control\runtime`, copies `goggles-ui\target\release\goggles-ui.exe` in as `Goggles 3 Control.exe`, copies `target\release\gogglesctl-backend.exe`, `toolya.exe` and `toolya-NOTICE` into `runtime`, copies `references\natartos-offline\*` into `runtime\natartos-dist`, copies `CONTRACT.md` and `README.md` into `runtime`, copies `target\toolya-offline-src\{LICENSE,NOTICE,THIRD-PARTY-NOTICES}` when present as `toolya-<name>`, writes `START HERE.txt`, and prints the launcher path. It copies only; it builds nothing and touches no device.

## Offline rule

Every crate resolves with `--offline`: `g3ctl` has a dependency list that is empty of external crates, and `goggles-ui` and `goggles-backend` depend only on registry crates already pinned in their committed `Cargo.lock`, so no fetch is needed once the local cache and vendored sources are warm. `goggles-backend` performs no HTTP operation at runtime, and the packaged companion is offline by construction. No network dependency exists anywhere in this tree and none may be added: a change that requires a registry fetch, a downloaded toolchain component, or an HTTP call at build or run time breaks the offline invariant and is rejected rather than accommodated.
