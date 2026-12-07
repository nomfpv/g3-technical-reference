# Lane 07 — local discovery service (`127.0.0.1:17843`)

Target: `findings/bin/embedded-runtime.exe` — the `g3-companion.exe` runtime that the outer
launcher carries at file offset `0x50553` (sha256 `484c3935c482b5a0b3b33806a3994e7c30bf3906b22feeb056c913057ac89774`,
image base `0x140000000`, `ws2_32` imports, Rust + `httparse`/`hyper`/`reqwest`). Nothing in this lane
was executed; every claim below is static.

Companion client-side ground truth used for cross-checks: `vs/companion-discovery.js`
(the shipped, unminified website module), `findings/bin/win.strings.txt` (outer launcher),
`findings/bin/mac-helpers.strings.txt` (arm64 sibling build).

---

## 0. Headline answer (task 2)

**SPECIFIED — the `Access-Control-Allow-Origin` value is not a runtime echo of the request `Origin`,
and there is no allowlist of website origins. It is one pre-configured origin string that the
request must match exactly, and that same value is reflected back.**

Three independent proofs, all from the handler around `0x14000e3af`..`0x14000f8c7`:

1. The compared value is **loaded before any request byte is parsed**. Handler entry
   (`0x14000d45e`) does:

   ```
   mov r12, [rcx]        ; ctx.socket
   mov rax, [rcx+8]      ; ctx.listener_shared
   mov rdi, [rax+0x18]   ; configured_origin.ptr
   mov r14, [rax+0x20]   ; configured_origin.len
   ```

   `ctx[8]` is the shared listener state, not the connection. The request's `Origin` header value is
   fetched later (`0x14000e3af`, `get("origin")`) only to be compared, and is then discarded —
   it is never stored anywhere that the response writer can read.

2. The request's `Origin` must be **byte-equal** to the configured value or the connection gets
   `403` and is closed (`0x14000e3d8`..`0x14000e3ea`, `call 0x14001348a` = `!str_eq`,
   `jne 0x14000e63b` = 403 responder). `0x140017bdf` handles the `None` case: a request with
   **no** `Origin` header is *not* treated as "empty == empty"; when the configured origin is
   non-empty, a missing `Origin` is a mismatch, i.e. also 403.

3. The ACAO field of the response is filled from **the same two registers** (`[rsp+0x90]`/`[rsp+0xb0]`,
   i.e. `ctx[8]+0x18` / `ctx[8]+0x20`) that the comparison used: `0x14000f8ad`..`0x14000f8c7`
   (`200 OK`), `0x14000e7d7`..`0x14000e7f4` (`204 No Content`), `0x14000e9c6`..`0x14000e9e0`
   (`408`), `0x14000ea9d`..`0x14000eab7` (`410`), `0x14000e783`..`0x14000e7e4` (body-level `400`).
   The `403` path passes `r9 = 0` (`0x14000e672`), which selects the *no-CORS* header branch of the
   response serializer (`0x14000c313`: `test r9,r9; je`), so a rejected origin never receives an
   `Access-Control-Allow-Origin` header at all.

**Where the configured value comes from: `--server <WEBSITE_ORIGIN>`.**
`g3.technology` occurs **0 times** in `embedded-runtime.exe` (byte count over the whole image),
and the image contains no other origin-shaped literal (§4). The only origin-valued input the
program accepts is the required CLI argument — `connect --server <WEBSITE_ORIGIN>`, validated by
`0x140001153` ("website must be an origin without credentials, path, query or fragment") and passed
to the relay/discovery function `0x1400079f1(out, origin_ptr, origin_len)`. The launcher always
passes exactly one origin:

```
visa: findings/bin/win.strings.txt:8908  "%~dp0g3-companion.exe" connect --server "https://example.invalid
      findings/bin/win.strings.txt:8889  Run: g3-companion.exe connect --server https://example.invalid
```

so in production the effective allowlist is a single entry — `https://example.invalid` — and in a
dev launch (`--server http://127.0.0.1:<port>`, documented in `findings/05-binaries.md`) it moves with
the flag.

**Security consequence:** the F15 hypothesis in `findings/00-lead-manual.md` ("echoed
unconditionally → any website can mint a pairing offer") is **refuted**. A page on
`https://evil.example` gets `403` and *no* `Access-Control-Allow-Origin`, so the browser hides
even the status; the companion's pairing state cannot be read cross-origin.
Residual risk that is *not* refuted is the deliberate design itself: `Access-Control-Allow-Private-Network: true`
plus one trusted public origin is what lets `https://example.invalid` reach loopback from a normal
page — see §7.

---

## 1. Where the code lives (provenance / addresses)

The discovery service is **not** in the outer launcher's `.text`. It is inside the embedded runtime:

* `findings/bin/embedded-runtime.exe`, `.text` `0x140001000`–`0x140198894`, `.rdata` `0x140199000`–`0x1402576fa`.
* Discovery module strings (`src\discovery.rs`, status lines, CORS block, `/v1/pairing/discover`,
  `g3-discovery`, `another companion/local listener already owns the discovery port`,
  `invalid connection identifier`, `discovery offer expired`) are in one merged `.rdata` block at
  `0x1401bae00`–`0x1401bb330`.
* Function map (all validated by instruction reference + RIP-relative xref sweep of the whole `.text`, 11 141 refs):

| VA range | Role |
|---|---|
| `0x1400079f1`–`0x14000b478` | relay + discovery superg3: parses/holds the `--server` origin, creates the loopback listener, spawns the accept thread and every per-connection thread |
| `0x140007c30`–`0x140007c99` | `bind()` (`0x140007c56`) / `listen()` (`0x140007c69`, backlog `0x80`) on `127.0.0.1:17843` |
| `0x14000cd2a`–`0x14000d41a` | accept loop (thread body, thread name `g3-discovery`) |
| `0x1400136cf`–`0x1400137da` | per-connection thread shim → calls the handler at `0x140013749` |
| `0x14000d45e`–`0x14000f8f3` | the request handler (read, guard, route, respond) |
| `0x14000c2d9`–`0x14000c55f` | response serializer (status line + optional CORS block + headers + body) |
| `0x14000c560`–`0x14000c805` | discovery-state JSON body builder |
| `0x140020480` | request-body JSON parse |
| `0x140019120` | nonce digest (called with a 0x40-byte nonce) / id encoding helper |

Literal block (VA → bytes):

```
0x1401baf90 "200 OK"                 0x1401baf96 "400 Bad Request"     0x1401bafa5 "{}"
0x1401bafa7 "410 Gone"               0x1401bafaf "408 Request Timeout" 0x1401bafc2 "204 No Content"
0x1401bafd0 "403 Forbidden"          0x1401bafe1 "HTTP/1.1 "
0x1401bafea "Content-Type: application/json\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: " (92)
0x1401bafdd "\r\n\r\n"               0x1401bb088 "Access-Control-Allow-Origin: " (32)
0x1401bb0a5 "\r\nVary: Origin\r\nAccess-Control-Allow-Methods: POST\r\nAccess-Control-Allow-Headers: Content-Type\r\nAccess-Control-Allow-Private-Network: true\r\n" (140)
0x1401bb158 "/v1/pairing/discover" (20)   0x1401bb180 "OPTIONS "   0x1401bb188 "HTTP/1.1 "   0x1401bb1b8 "POST "
0x1401bb1e0 "127.0.0.1:17843" (15)        0x1401bb1ef "x-forwarded-connection_id" (24)
0x1401bb208 "nonce"                       0x1401bb20d "detecting"
0x1401bb258 "g3-discovery" (15)        0x1401bb267 "another companion/local listener already owns the discovery port"
0x1401bb2a7 "pairing_id"                  0x1401bb2b1 "invalid connection identifier"
```

---

## 2. Listener lifecycle

* `socket(AF_INET, SOCK_STREAM)` → `bind(127.0.0.1:17843)` → `listen(_, 128)`.
  Bind failure is a normal, expected state, not a crash: the superg3 emits
  `another companion/local listener already owns the discovery port` and keeps running (the
  website then falls back to manual pairing).
* The listener is handed to a thread named `g3-discovery` (`std::thread` builder, `0x1400da3d0`).
* Accept loop: non-blocking `accept()` (`0x14000cee0`); on `WSAEWOULDBLOCK` (io kind 13) it sleeps
  **25 ms** (`0x17d7840` ns, `0x14000cfd6`) and retries; after 7 consecutive non-WouldBlock failures it
  also sleeps 25 ms (`0x14000ceb4`). No busy spin, no `select`/`WSAPoll` (neither is imported).
* Each accepted connection is handled on its **own** thread (`0x14000d216 call 0x1400da3d0`), so a
  slow client does not block the listener.
* Per connection: `ioctlsocket(FIONBIO, 1)` (non-blocking) and
  `setsockopt(SOL_SOCKET, SO_SNDTIMEO = 0x1005, 500 ms)` at `0x14000d497`/`0x14000d4fc`.
* Read deadline: a **750 ms** budget per connection (`0x14000d567 mov r9d,0x2cb41780` = 750 000 000 ns).
  Header phase deadline expiry → silent close (`0x14000d5d5 je 0x14000e67a`). Body phase deadline
  expiry → `408 Request Timeout` (`0x14000e8b8 je 0x14000e9a4`).
* Request head limit **4096 bytes** (`0x14000d6c8 add r12,4; cmp r12,0x1000`) → `400`.
* One request per connection: every response carries `Connection: close` and the handler
  `closesocket`s right after `send` (`0x14000e696`).
* Reads use `recv` through std's `TcpStream::read` (`0x1400dc940`), 1024-byte chunks
  (`0x14000d617 r8d=0x400`); the parser is `httparse`-based (`0x140017e30`, `httparse-1.10.1` is in the
  string table) plus an explicit `\r\n\r\n` scan at an arbitrary byte offset (`0x14000d6ac`
  compares a 4-byte word against `0x0a0d0a0d`).

---

## 3. Wire protocol

### 3.1 Request (as sent by `vs/companion-discovery.js`)

```
POST /v1/pairing/discover HTTP/1.1
Host: 127.0.0.1:17843
Origin: https://example.invalid        (added by the browser; required, exact match)
Content-Type: application/json
Content-Length: 75
                          {"nonce":"<64 lowercase hex chars>"}
```

Browser side (`companion-discovery.js`): `fetch(endpoint, {method:"POST", mode:"cors",
credentials:"omit", redirect:"error", cache:"no-store", targetAddressSpace:"loopback",
headers:{"Content-Type":"application/json"}, body: JSON.stringify({nonce})})`,
`nonce = 32 random bytes hex-encoded` → exactly 64 lowercase hex characters.

### 3.2 Request validation the responder actually enforces (in handler order)

| # | Check | Site | Failure |
|---|---|---|---|
| 1 | request parses as HTTP/1.1; method+target+version must match the canonical forms `POST /v1/pairing/discover HTTP/1.1` / `OPTIONS /v1/pairing/discover HTTP/1.1` (built from the literals at `0x1401bb170/0x1401bb198/0x1401bb1c0` and byte-compared) | `0x14000d77f`, `0x14000e28f` | `400` (no ACAO) |
| 2 | header name must not be `forwarded` and must not start with `x-forwarded-` (case-sensitive memcmp on already-lowercased names: `str_eq` at `0x1400146ca`, `starts_with` at `0x140088d5d`) | `0x14000d9bb`, `0x14000d9db` | `403` |
| 3 | `Host` must be present and exactly `127.0.0.1:17843` (15) — anti-DNS-rebinding | `0x14000e34d`–`0x14000e3a9` | `403` |
| 4 | `Origin` must be present and exactly the configured origin (`0x14001348a` = `!eq`) | `0x14000e3af`–`0x14000e3ea` | `403` |
| 5 | `transfer-encoding` must be absent | `0x14000e3f0` | `403` |
| 6 | `authorization` must be absent | `0x14000e410` | `403` |
| 7 | `cookie` must be absent | `0x14000e430` | `403` |
| 8 | if method is `OPTIONS`: `access-control-request-method` must equal `POST` (4) | `0x14000e455`–`0x14000e4e7` | `403` |
| 9 | if `OPTIONS`: `access-control-request-headers`, when present, may only list `content-type` | `0x14000e4ed`–`0x14000e5b7` | `403` |
| 10 | if method is `POST`: `content-type` must equal `application/json` (16) | `0x14000e4a5`–`0x14000e552` | `403` |
| 11 | if `POST`: `content-length` must be present, numeric, and in `1..=128` (`0x1400134d7` parse; range test `cl-0x81 < 2^64-128`) | `0x14000e558`–`0x14000e5b2` | `403` |
| 12 | body must arrive within the deadline | `0x14000e8a0` loop | `408` |
| 13 | body must parse as a JSON object whose **only required** member is `nonce`, a JSON string of exactly **64 characters, lowercase hex `[0-9a-f]`** (`cmp qword [rsp+0x278],0x40` + per-byte class test `0x14000ec21`–`0x14000ec45`) | `0x14000eb55`–`0x14000ec4c` | `400` (with ACAO) |
| 14 | nonce → digest (`0x140019120`, 0x40 bytes in) and the discovery-offer/state lookup must succeed | `0x14000ec4c`, `0x14000ea3e`–`0x14000ea79` | `410` |

Note the asymmetry, which matters for a replacement: `403` responses carry **no**
`Access-Control-Allow-Origin`, while `400`/`408`/`410`/`200`/`204` do. Also, the *first* `400`
variant (request head over 4096 bytes or a non-canonical request line) is emitted with the
no-CORS header set, exactly like `403`.

### 3.3 Response bytes (reconstructed from the format pieces)

```
HTTP/1.1 {status}\r\n
[Access-Control-Allow-Origin: {configured_origin}\r\n
Vary: Origin\r\n
Access-Control-Allow-Methods: POST\r\n
Access-Control-Allow-Headers: Content-Type\r\n
Access-Control-Allow-Private-Network: true\r\n]      <- this whole block is conditional
Content-Type: application/json\r\n
Cache-Control: no-store\r\n
Connection: close\r\n
Content-Length: {body.len()}\r\n
\r\n
{body}
```

`Content-Type: application/json` is sent even for the `{}` bodies of `400`/`403`/`408`/`410`.
There is **no** `Access-Control-Allow-Credentials` (and the client sends `credentials: omit`).
`204` sends `Content-Length: 0` and an empty body.

`200` body (built by `0x14000c560`, one key at a time, order as emitted):

```
{"nonce":"<echo of the request nonce>","version":"0.1.20","state":"<state>"[,"user_code":"XXXXX-XXXXX"][,"connection_id":"<id>"]}
```

* `version` is the hardcoded companion version `0.1.20` (literal `0x1401ba606`, len 6).
* `state` ∈ `waiting` | `detecting` | `pairing` | `paired` (literal suffixes shared in
  `0x1401ba790` / `0x1401bb20d` / `0x1401badfa` / `0x1401bae01`; the same four values the website
  validates against).
* `user_code` is only added in the `pairing` state (`0x14000c728` compare → `0x14000c771` inserts
  `user_code`, 9) and is the `ABCDEFGHJKLMNPQRSTUVWXYZ23456789` 5-5 group form (alphabet literal
  `0x1401ba…`, shared with the launcher UI).
* `connection_id` is added only when a relay connection id is currently known
  (`0x14000c6e5`–`0x14000c6f0`, key length 13).
* The website's own validator (`companion-discovery.js`) accepts exactly this key set and requires
  `value.nonce === nonce`, `state` in that four-value list, `version` a semver ≤ 32 chars,
  `connection_id` matching `^[A-Za-z0-9_-]{1,64}$`, and `user_code` present iff `state === "pairing"`.
  It also accepts a *legacy* shape `{"user_code": "XXXXX-XXXXX"}` (exactly two keys, no `state`) —
  the responder in this build never emits it; treat it as a back-compat path for older companions.

---

## 4. Why there is no allowlist literal (task 2, negative evidence)

Byte counts over the whole `embedded-runtime.exe`:

```
"g3.technology"  0
"https://"          4   -> crl/ocsp URLs from bundled TLS roots, the rustls doc link, the url-crate scheme table
"http://"          15   -> the same PKI URLs + the url-crate scheme table
"Origin"            2   -> the two emitted header literals ("Access-Control-Allow-Origin: ", "Vary: Origin")
"origin"            7   -> those two plus the url crate origin.rs path and header-name tables
"localhost"         1   -> unrelated
"127.0.0.1"         3   -> the bind SocketAddr literal, the Host comparison, and the CLI help text
```

There is no second origin literal to form an allowlist with, and the comparison is a single
`str_eq` against one loaded pair — not a loop and not a chain (§0). The remaining candidate for
"where does the value come from" is therefore the CLI origin, which is also the only origin the
program ever validates.

---

## 5. Status map (task 3)

| Status | Condition(s) | ACAO sent? | Body |
|---|---|---|---|
| `200 OK` | `POST`, all guards pass, body is `{"nonce":"<64 lowercase hex>"}`, nonce digest accepted by the state machine | yes | state JSON (§3.3) |
| `204 No Content` | `OPTIONS` preflight with `access-control-request-method: POST` and (if present) `access-control-request-headers` ⊆ `{content-type}` | yes | empty |
| `400 Bad Request` | (a) request head > 4096 bytes, or request line not byte-identical to the canonical `POST|OPTIONS /v1/pairing/discover HTTP/1.1` → `{}` **without** ACAO; (b) declared `Content-Length` larger than what arrived → `{}` with ACAO; (c) body not a JSON object, or `nonce` missing / not a string / not exactly 64 lowercase-hex chars → `{}` with ACAO | (a) no, (b)+(c) yes | `{}` |
| `403 Forbidden` | any guard in §3.2 rows 2–11: `forwarded` / `x-forwarded-*` header present; `Host` ≠ `127.0.0.1:17843`; `Origin` ≠ configured origin (including *missing* `Origin`); `transfer-encoding`, `authorization` or `cookie` present; `OPTIONS` with non-`POST` `access-control-request-method` or an unexpected `access-control-request-headers` entry; `POST` with `content-type` ≠ `application/json`; `content-length` missing, unparsable or outside `1..=128` | **no** | `{}` |
| `408 Request Timeout` | request head or declared body did not complete inside the ~750 ms per-connection read budget, or the socket closed before `Content-Length` bytes arrived (`0x14000e8b8`, `0x14000e906`) | yes | `{}` |
| `410 Gone` | body parsed but the discovery offer / connection the request refers to is absent or expired (`0x14000ea3e`–`0x14000ea9d`; sibling strings for this state in the module are `discovery offer expired`, `discovery offer expired or malformed`, `invalid discovery expiry`) | yes | `{}` |

Not implemented by this endpoint: `404` (any other target is rejected as `400` by the canonical
request-line comparison, not routed), `405`, `5xx`. Anything the parser cannot even frame is closed
without a response.

Confidence: `200`/`204`/`403`/`408` are SPECIFIED by direct control flow. The `400` split (which variant
keeps the ACAO) is SPECIFIED. The `410` *trigger* is UNRESOLVED in its precise business meaning — the
control flow is clear (a state-table probe fails or an expiry comparison fails), but which state
field is being tested was not fully resolved; see §8.

---

## 6. `x-forwarded-connection_id` (task 4)

**Nobody sets it, and the responder never reads its value. It is a *rejected* header name.**

* The literal `0x1401bb1ef "x-forwarded-connection_id"` (24 bytes) is never referenced as a whole.
  The two live references are substrings of it, which is normal Rust literal merging:
  * `0x1401bb1ef` + `len 12` = `"x-forwarded-"` — used at `0x14000d9db` with `call 0x140088d5d`,
    which is `str::starts_with` (`cmp rdx,r9; jb -> false`, otherwise `memcmp(ptr, needle, needle_len)`).
  * `0x1401bb1fb` + `len 13` = `"connection_id"` — used at `0x14000c6fb` as a **JSON** key of the
    `200` body.
* The scan runs over the parsed request's header *names* (`0x14000d98a`–`0x14000d9e9`): a name equal
  to `forwarded` (9) or starting with `x-forwarded-` (12) jumps to the `403` path.
* `connection_id` as a *value* is produced by the responder, not consumed from a header: it is
  encoded from the live connection state (`0x14000c6e5` `mov rdx,[rdi+0x10]; mov r8,[rdi+0x18];
  call 0x140019120`) and returned in the JSON body; the website then salts it into
  `postMessage`/relay calls.

So the header's real function in this build is as a **proxy-header smuggling guard**: the responder's
loopback trust argument rests on `Host` and `Origin`, both of which a reverse proxy would rewrite, so
requests that look like they came through a proxy are refused outright (as are `authorization` and
`cookie`, and `transfer-encoding`, which would desynchronise the fixed-length reader).

---

## 7. Field grouping (task 1)

### Discovery HTTP request (`POST /v1/pairing/discover`)

| Field | Type | Required | Evidence |
|---|---|---|---|
| `nonce` | string, exactly 64 chars, `[0-9a-f]` | yes | key lookup `0x14000ebc8` (len 5), length check `0x14000ebfa` (=0x40), per-byte class `0x14000ec21`; client generates 32 random bytes hex |

No other member is read by the responder (the parser extracts only `nonce`; extra members are
ignored, so long as the body stays ≤ 128 bytes and parses as an object).

### Discovery HTTP response (`200`)

| Field | Type | When | Evidence |
|---|---|---|---|
| `nonce` | string (echo, verbatim) | always | builder `0x14000c5f3` inserts key from the request's nonce slice |
| `version` | string, `"0.1.20"` | always | literal `0x1401ba606` len 6, key `0x1401f32d6` len 7 |
| `state` | `waiting` \| `detecting` \| `pairing` \| `paired` | always | jump table `0x14000c667`/`0x14000c763`/`0x14000c7a7`/`0x14000c755` |
| `user_code` | string `XXXXX-XXXXX` (Crockford-ish 32-symbol alphabet) | only when `state == "pairing"` | `0x14000c728` compare → `0x14000c771` |
| `connection_id` | string `[A-Za-z0-9_-]{1,64}` | only when a relay connection id exists | `0x14000c673`–`0x14000c710` |

### Not part of the discovery endpoint

`pairing_id`, `pairing_offer`, `expires_in`, `protocol`, `companion_version`, `serial`,
`goggles_sn`, `g3_version` do **not** appear in either discovery direction. They belong to the
relay / `g3_EVENT` state channel of the same binary (runtime string region around
`0x1401b94c0` and `0x1401b9bb8` in `work/lane02/rt.strings.txt`: `pairing_offer`, `user_code`,
`expires_in`, `goggles_sn`, `g3_version`, `serial`, `connection_state`, `g3_EVENT`), i.e. the
data the website gets over the *HTTPS relay* after pairing, and the state lines the launcher parses.
For the discovery endpoint the website only ever learns the four state words above. `protocol` was
not found anywhere near the discovery module and should be treated as not applicable.

Consequences for the wider effort (`findings/06-pairing.md`, `findings/00-lead-manual.md` F15): the
loopback endpoint discloses only the pairing **state word**, the companion **version** and, while a
pairing is live, the **user code** that the companion window is already displaying — and only to the
one configured web origin.

---

## 8. Residual uncertainty

1. **`410 Gone` trigger detail (UNRESOLVED, low impact).** The control flow is certain (state probe
   fails → `410`), but the probed field was not identified with confidence: the code path
   `0x14000e958` compares a tagged value against `0x8000000000000005`, then walks a probe chain
   (`0x14000ea3e`, tags `4`/`2`) and finally compares a `(ptr,len)` against `[rbp+0x18]`/`[rbp+0x20]`.
   The sibling literals (`discovery offer expired`, `invalid discovery expiry`) suggest an
   offer/expiry table. A replacement responder can treat `410` as "state no longer available" and
   never emit it in the happy path; the website maps every non-`200` to the same
   `"unavailable"` error (`companion-discovery.js`), so behaviour is indistinguishable from the
   client's side.
2. **Exact closure capture that carries the origin from `--server` into `ctx[8]+0x18/0x20` (UNRESOLVED
   at the single-instruction level).** The compiler inlined `std::thread::spawn`, so the closure
   environment is built inside a merged prologue (`0x1400083c5` / `0x14000b026`) and the captured
   `(ptr,len)` cannot be followed register-for-register with static reading alone. What *is* SPECIFIED:
   the value is listener-scope configuration captured before accept (§0.1), it is one exact origin,
   and the image contains no origin literal, so it can only be the validated `--server` value.
   The conclusion (`https://example.invalid` in production, the flag value otherwise) is therefore
   inferred from the SPECIFIED parts plus the launcher's argv strings, not from a direct
   `argv -> field` read. Confidence: high; classified **SPECIFIED-by-elimination** rather than
   **SPECIFIED-by-dataflow**.
3. `0x140019120`, called both on the 64-byte nonce and on the connection-id source, was not
   identified as a specific digest/encoding. It only matters if a replacement wants byte-identical
   `connection_id` values, which is not needed — the client treats `connection_id` as opaque.
4. The 750 ms read budget and 25 ms accept poll are observable behaviour, not protocol contract;
   a replacement may use normal blocking sockets with the same two timeouts and be
   indistinguishable to the website.

---

## 9. Rust skeleton

`findings/18-lane07-discovery-responder.rs` — std-only, no crates, ~260 lines. It is a *compatible
responder* for local testing/replacement: same bind, same guards, same status map, same header block,
same JSON. Written to be readable rather than clever; the length/format choices are deliberate
(`HEAD_LIMIT`, `BODY_LIMIT`, `READ_BUDGET`, `VERSION`).

Shape (abridged):

```rust
const BIND: &str = "127.0.0.1:17843";
const HOST_HEADER: &str = "127.0.0.1:17843";     // exact Host match, anti-rebinding
const PATH: &str = "/v1/pairing/discover";
const COMPANION_VERSION: &str = "0.1.20";

fn main() -> std::io::Result<()> {
    let origin = std::env::args().nth(1).unwrap_or_else(|| "https://example.invalid));
    let listener = TcpListener::bind(BIND)?;                    // backlog: std default is fine
    for stream in listener.incoming() {                         // per-connection thread, like the real one
        let origin = origin.clone();
        if let Ok(stream) = stream { std::thread::spawn(move || { let _ = handle(stream, &origin); }); }
    }
    Ok(())
}

fn handle(mut stream: TcpStream, allowed_origin: &str) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(READ_BUDGET))?;                // 750 ms, matches DEBUG 0x14000d567
    stream.set_write_timeout(Some(Duration::from_millis(500)))?;// SO_SNDTIMEO 500 ms
    let head = match read_head(&mut stream)? { Some(h) => h, None => return Ok(()) }; // timeout => silent close
    // guards, in the responder's order, then:
    respond(&mut stream, &reply, allowed_origin)
}
```

and the response writer, which is the part that must match byte-for-byte in shape:

```rust
fn respond(stream: &mut TcpStream, reply: &Reply, origin: &str) -> std::io::Result<()> {
    let (status, cors, body) = match reply {
        Reply::Ok(json)                    => ("200 OK",             true,  json.as_str()),
        Reply::NoContent                   => ("204 No Content",     true,  ""),
        Reply::BadRequest { cors }         => ("400 Bad Request",    *cors, "{}"),
        Reply::Forbidden                   => ("403 Forbidden",      false, "{}"),
        Reply::RequestTimeout              => ("408 Request Timeout",true,  "{}"),
        Reply::Gone                        => ("410 Gone",           true,  "{}"),
    };
    let mut out = String::with_capacity(512);
    out.push_str(&format!("HTTP/1.1 {status}\r\n"));
    if cors {
        out.push_str(&format!(
            "Access-Control-Allow-Origin: {origin}\r\n\
             Vary: Origin\r\n\
             Access-Control-Allow-Methods: POST\r\n\
             Access-Control-Allow-Headers: Content-Type\r\n\
             Access-Control-Allow-Private-Network: true\r\n"));
    }
    out.push_str("Content-Type: application/json\r\nCache-Control: no-store\r\nConnection: close\r\n");
    out.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
    stream.write_all(out.as_bytes())?;
    stream.flush()
}
```

The one line that answers this lane's question is the `Access-Control-Allow-Origin` format
argument: it is `origin` — the configured value that was just compared against the request — never
`request_origin`. Keep it that way.

---

## 10. Reproducibility

```
# carve / verify
python findings/bin/…                     ; sha256 of embedded-runtime.exe = 484c3935…c89774 (§ header)
# literal decode
python work/lane07/literals.py            ; Rust (ptr,len) descriptor readout for 0x1401bae00-0x1401bb330
# xref sweep over the whole runtime .text (11 141 refs)
python work/lane07/xref_runtime.py 0x140001000 0x140198894   -> work/lane07/xrefs_runtime.tsv
# annotated instruction reference (decodes RIP targets to literals)
python work/lane07/disasm_annot.py 0x14000d45e 0x14000f900  -> work/lane07/handler.asm
python work/lane07/disasm_annot.py 0x14000cd2a 0x14000d41a  -> work/lane07/accept.asm
python work/lane07/disasm_annot.py 0x1400079f1 0x14000b478  -> work/lane07/spawner.asm
python work/lane07/callers.py <va>        ; direct rel32 callers via .pdata boundaries
```
