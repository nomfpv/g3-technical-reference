# Phase 2 build scope (user decision)

The rebuild is **local / offline only** for now (testing build):

- **No website client.** Do not implement `/v1/relay/*`, origin validation, the HTTPS/reqwest/rustls
  client, or the `g3Companion/x` server calls.
- **No relay / pairing / pairing codes.** No `/v1/relay/start|poll|alive`, no relay token, no
  command budgets/dedup driven by a server.
- **No local discovery server** (skip the 127.0.0.1:17843 HTTP listener, nonce/CORS, connection_id).
- **No auto-connection to any server at all.** The tool must never open an outbound network socket.

**What to build instead:** a direct, user-driven uploader.
- User supplies a plugin file themselves (CLI arg / file picker / drop a file in a folder).
- The tool enumerates the DJI goggles over USB and runs the **same device-layer sequence** the
  original used for an install: stock identity/role discovery -> staging (`stock.stage.begin` /
  `stock.stage.chunk` / `stock.stage.commit`, or `stock.stage.small`) -> `stock.bootstrap.launch`
  (with `launcher_sha256`) -> read back status / `g3_evidence.json` via `stock.read`.
- Keep the device/DUML/USB behaviour **byte-compatible** with the original (that's what the goggles
  expect). Only the outer orchestration changes from "driven by relay commands" to "driven by local
  CLI/GUI input".
- Keep `usb-presence`, `usb-diagnostics`, `doctor` style local commands — those were already local.

So: still spec everything in phase 1 (we need the device layer precisely), but the phase-2 binary is
a standalone local uploader. The transport-primitive dispatcher (`sub_14012CF90`) and its request/
response JSON are the reusable core; we just feed it from local input instead of from the relay loop.

Parity target: **byte-exact for the USB/DUML/upload protocol** (required for the goggles to accept it),
**functional only** for the CLI/UX wrapper.
