# Third-party and derived components

The root MIT license applies only to original contributions. It does not replace
an existing license or grant rights to any absent binary, firmware or service.

| Component / paths | Origin | License / handling |
|---|---|---|
| `third-party/toolya/`; `reference/transport-session/vendor/toolya-core/` | [Toolya](https://github.com/grom-labs/toolya), pinned development revision `62ad6ab50431ee711fc8c3356bfe6cfcd58458cf` | AGPL-3.0-or-later with the upstream attribution term. LICENSE, NOTICE and THIRD-PARTY-NOTICES retained. Local manifest adaptations remain identified. |
| `reference/goggles-backend/integrations/toolya/`; `reference/goggles-backend/integrations/configured-adb/`; `reference/transport-session/crates/g3-root-toolya/` | Toolya integration / derived adapter | AGPL-3.0-or-later; preserve the Toolya notice and attribution. These are not offered as MIT code. |
| `reference/goggles-backend/references/natartos-source/`; `c-modules/include/natartos_common.h` | [Natartos](https://github.com/grom-labs/natartos) | Existing upstream AGPL license retained. The copied header does not become MIT by being included beside original helpers. |
| `reference/goggles-backend/references/natartos-offline/` metadata | [Natartos v0.1.0 release](https://github.com/grom-labs/natartos/releases/tag/v0.1.0) | Upstream license and provenance retained. Executable assets are excluded from Git. The local `inject.sh` modification is explicitly identified in PROVENANCE.txt. |
| `reference/goggles-ui/assets/fonts/Inter-*.ttf` | Inter 3.019, The Inter Project Authors | SIL OFL 1.1; `Inter-OFL.txt` included. Font names/copyright metadata inspected. |
| `reference/goggles-ui/assets/fonts/CascadiaMono.ttf` | Cascadia Mono 2102.025, Microsoft / Saja Typeworks | Upstream font license included as `Cascadia-OFL.txt`. Font names/copyright metadata inspected. |
| Cargo dependencies | Public Rust crates, versions pinned in Cargo.lock | Their individual upstream licenses apply; dependency source/build output is not vendored here. |

The backend's configured-device executable compiles the AGPL integration directly.
Treat the resulting combined executable accordingly; copying an original MIT file
does not convert the complete combined application to MIT.

Some research notes discuss third-party programs and quote short technical strings.
They are observations, not redistributions of those programs or their implementation.
Full announcement/terms captures, external binaries, certificate stores, device
logs, inspectr output and firmware images have been excluded.

Research files are not guaranteed to be independent of upstream code. If a snippet
or helper incorporates a third-party header, use its existing license rather than
assuming the repository-level MIT grant covers that portion.
