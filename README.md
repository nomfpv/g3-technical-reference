# G3 technical reference and host utilities

Standalone technical information and reusable host-side code for DJI Goggles 3.
Contributor: [@nomfpv](https://github.com/nomfpv).

| Topic | Contents |
|---|---|
| [Display and pixel formats](docs/FEATURE-VIDEO-PATH.md) | Buffer geometry, byte order, presentation constraints and open integration questions |
| [Compositing](docs/PIP-DECISION.md) | Scaling/blending choices and checks needed before live integration |
| [Streaming framing](docs/VMS2A-PROTOCOL.md) | Handshake, length fields, frame payload structure and receiver-conformance questions |
| [Transfer specifications](notes/transport/02-protocols/) | DUML, bulk framing, fragmentation and transfer-state constraints |
| [Plugin interface](docs/PLUGIN-ABI-QUICKREF.md) | ELF shape, entry points, alignment and interface limitations |
| [Install/recovery constraints](docs/INSTALL-ORDERING.md) | Refusal conditions, ordering, backups and failure handling |
| [C utilities](c-modules/) | Font atlas, compositing, pixel conversion, checksums, frame parsing and timing |
| [Windows UI](reference/goggles-ui/) | Settings, activity, process transport and native controls |
| [Backend](reference/goggles-backend/) | Offline file validation, JSON-lines control and guarded operations |
| [Transport examples](reference/transport-baseline/) | Bounded codecs and transfer state machines |
| [Session examples](reference/transport-session/) | Capability and session modeling |
| [Installer contribution](contributions/offline-elf-validation/opendji.patch) | The independent, tested ELF-validation change submitted to OpenDJI |

## Reading the notes

The notes present technical behavior, constraints and unresolved questions directly.
Component names are neutral labels. `SPECIFIED` identifies a described behavior;
`INFERRED` remains an interpretation; `UNKNOWN` remains unresolved. None of these
labels claims that a feature was tested on a headset during preparation of this collection.

The transport examples use generic package names and staging prefixes. Integration
must supply the identifiers expected by the target endpoint. They are templates,
not a drop-in claim of compatibility with an external application or service.
Native USB execution in those examples remains unavailable.

Read [THIRD-PARTY.md](THIRD-PARTY.md) before copying code. Original contributions are
MIT; existing third-party licenses and notices remain in force. No executable payloads,
firmware images, account data, personal machine paths, or original Git history are included.

This is a private review candidate. Publication requires review of this exact file set.
