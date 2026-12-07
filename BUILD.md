# Build and dependency preparation

Windows x64, Rust/MSVC build tools, Python 3 and LLVM are the primary host environment.
Cargo build/test commands use `--offline`: populate the normal local Cargo cache separately.
No new network dependency was added to the application or its runtime protocol.

## Public release assets and synthetic fixtures

The backend has compile-time pins against public Natartos release bytes. Those binaries
are intentionally not committed here. Before building the backend, explicitly run:

```powershell
python tools/prepare-dependencies.py
```

This host-only preparation script downloads only the named public v0.1.0 release assets,
verifies their SHA-256 against the retained manifest, and regenerates small synthetic ELF
fixtures from their checked hex descriptions. It never opens ADB, USB or a headset.
It also verifies the upstream release plugin fixture against its pinned SHA-256.
The modified `inject.sh` and JSON descriptors are already present as source.

Downloaded executable assets and generated fixture files remain Git-ignored.
No runtime component downloads anything automatically.

## Offline host checks

```powershell
Push-Location reference/goggles-ui
cargo check --offline
cargo test --offline
Pop-Location

Push-Location reference/goggles-backend
cargo check --offline
cargo test --offline
Pop-Location

Push-Location reference/goggles-backend/integrations/configured-adb
cargo check --offline
cargo test --offline
Pop-Location

Push-Location reference/transport-baseline
cargo check --offline
cargo test --offline
Pop-Location

Push-Location reference/transport-session
cargo check --offline
cargo test --offline
Pop-Location

powershell -NoProfile -File c-modules/run-tests.ps1 -GenerateAtlas
```

The UI's experimental `tools/sim-display` crate is a separate source component;
check/test it independently. It is not proof of an integrated end-to-end video feature.

The legacy integrated gate is `powershell -NoProfile -File scripts/check.ps1 -Test`.
It includes read-only device preflight; DEVICE-ABSENT is distinct from a host test pass.
The external C-helper path has been made relative to this repository.

## Packaging

The packaging and smoke scripts remain available as integration examples. They package
the existing configured-ADB/Natartos-oriented application, not an OpenDJI implementation.
Keep the matching upstream attribution files and source notices with any combined build.
Read the current validation report before treating any package as device-ready.
