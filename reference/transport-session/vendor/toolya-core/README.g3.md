# Pinned native Toolya core

Source: https://github.com/grom-labs/toolya
Commit: `62ad6ab50431ee711fc8c3356bfe6cfcd58458cf`
Copyright (c) 2026 grom-labs.
Attribution: toolya — https://toolya.dev
License: AGPL-3.0-or-later, with the attribution term in NOTICE.

`src/lib.rs`, `src/contract.rs` and `src/input.rs` are unchanged upstream files.
LICENSE, NOTICE and THIRD-PARTY-NOTICES are preserved. Source hashes are recorded
in `07-references/upstream/toolya/SOURCE.json` relative to the project root.

Modified 2026-12-02 for the private g3 application: Cargo.toml supplies local
metadata, builds a native Rust library, removes the optional wasm-bindgen
dependency and allows the preserved upstream wasm cfg declarations. The original
manifest is retained as Cargo.toml.upstream. WASM is not a supported feature of
this vendored package. No runtime network, native USB or CLI code is included.

This contains upstream's pure contract constants, including features outside the
g3 scope. The g3 adapter uses only the enable plan. These constants do not
authorize execution of unrelated commands or any SELinux change.
