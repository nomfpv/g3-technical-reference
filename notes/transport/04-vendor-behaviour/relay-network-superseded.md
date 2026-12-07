# Core: Rust application layer (CLI, website relay, local discovery)

Author: agent `corenet`. Functions were renamed in the IDB (names in brackets below).

Toolchain and libraries, taken from the panic-path strings. Do not re-spec these:
- rustc commit `ded5c06cf21d2b93bffd5d884aa6e96934ee4234`, MSVC target, console subsystem.
- `reqwest 0.13.5` in **blocking** mode (internal tokio 1.54.1 runtime thread `reqwest-internal-sync-runtime`), hyper 1.12.0, hyper-util 0.1.21.
  HTTP/1.1 only: no h2 crate is linked.
- `rustls 0.23.46` with the `ring 0.17.14` provider, `hyper-rustls 0.27.10`, `tokio-rustls 0.26.6`, `rustls-webpki 0.103.16`.
- `url 2.5.8` (with idna 1.1.0), `httpdate 1.0.3`, `base64 0.23.1`.
- `std::sync::mpsc`, `std::thread`, `std::net::TcpListener` (Winsock).
- JSON is a **hand-written** parser and serializer (spec in section 3). It is not serde_json.

Conventions: "Value" means the app's own JSON enum (section 3). Strings are Rust `String`s.
"str_field(v, k)" means: if `v` is an object, `v[k]` is a string, else `""` (empty string) [`json_get_str_or_empty` 0x14000578C].
`stdout_line(s)` means `println!("{}", s)` and `stderr_line(s)` means `eprintln!("{}", s)` (format `unk_1401BA528` = `"{}\n"`).

---------------------------------------------------------------------------------------------------

## 1. Process entry, CLI, exit codes [`companion_main` 0x1400063F2]

Arguments come from `std::env::args()` (Windows command-line rules; a non-UTF-8 argument panics).

```
args = env::args().collect()
desktop = false
if args.iter().any(|a| a == "--desktop"):            // any position, including args[0]
    // handshake with the launcher: read EXACTLY 6 bytes from the std stdin BufReader
    buf = stdin.read_exact(6)
    if read failed or buf != b"start\n": process::exit(1)          // silently, no output
    desktop = true                                    // global byte_14025AAB0
if args.len() < 2: print_help(); return 0
cmd = args[1]
match cmd:
  "connect":
      server = first w in args.windows(2) with w[0] == "--server" -> w[1]   // scan starts at args[0]
      if none: fatal("--server <WEBSITE_ORIGIN> is required")
      normalize_website_origin(server)? else fatal(err)   // validation only; the result is dropped
      delay = 1
      loop forever:
          t0 = Instant::now()
          err = relay_session(server)                    // the raw argument string is passed
          if err is Some(msg): stderr_line(msg)
          emit_event(reconnecting)
          status_line("Connection interrupted. Reconnecting automatically; installations are not repeated.")
          if t0.elapsed().as_secs() >= 30: delay = 1
          thread::sleep(Duration::new(delay, 0))
          delay = min(delay * 2, 10)                     // 1,2,4,8,10,10,...
  "usb-presence":    r = local_transport_op("usb.presence")
  "usb-diagnostics": r = local_transport_op("usb.diagnostics")
  "doctor":          r = local_transport_op("host.observe")
        -> on Ok(value): stdout_line(json_to_string(value)); return 0
        -> on Err(msg): fatal(msg)
  "--help" | "help": print_help(); return 0
  otherwise: fatal("unsupported local command; use the website for device operations")

fatal(msg): emit_event(stopped); stderr_line(msg); process::exit(1)
print_help(): print!(HELP) to stdout
```

`HELP` (stru_1401BA4F0, printed exactly as is; it already ends with `\n`):
```
g3 companion: thin USB relay

  connect --server <WEBSITE_ORIGIN>
  usb-presence
  usb-diagnostics
  doctor

The website/server performs device analysis, installation, recovery and plugin policy.
```

Exit codes:
- 0: help, or a successful local command.
- 1: `process::exit(1)` [sub_1400DC080 -> ExitProcess(1)] for a failed desktop handshake, a missing `--server`, an invalid origin, an unknown command, or a failed local op.
- `connect` never returns normally.

Notes:
- The command is always `args[1]`. If `--desktop` comes first (`exe --desktop connect ...`), the command is `--desktop`, which gives "unsupported local command...". The launcher must put `--desktop` after the command.
- The local-op output (`usb-presence` and so on) is printed even in desktop mode. It is the C++ `result` re-serialized by the Rust serializer (keys sorted, numbers formatted per section 3).

### 1.1 Status lines [`print_status_line` 0x14000C279]
`status_line(s)`: if **not** desktop, then `stdout_line(s)`; in desktop mode nothing is printed.

### 1.2 Local transport op [`local_transport_op` 0x14000B849]
```
req = {"op": op}
resp = transport_execute_json(req)?             // section 7
if resp.get("ok") != Some(Bool(true)): return Err(str_field(resp,"error"))   // may be ""
match resp.get("result"): Some(v) -> Ok(v.clone()), None -> Err("transport result omitted")
```

---------------------------------------------------------------------------------------------------

## 2. g3_EVENT protocol (stdout, desktop mode only) [`emit_event` 0x14000BCDC]

Events are written only when `desktop == true`. Otherwise the call is a no-op.
Format: `writeln!(stdout, "{}", format!("g3_EVENT {}", json))`. The stdout reentrant lock is held, and the line ends with a single `\n`.
`json` is a compact JSON object with keys in sorted (bytewise) order, built with the app serializer.
Every event has `"kind"`. Extra fields per kind:

| enum idx | kind | extra fields | emitted when |
|---|---|---|---|
| 0 | `waiting_for_goggles` | - | at each session start (after the discovery bind attempt); also when the poll's `connection_state` changes to `"waiting"` |
| 1 | `connecting` | - | `connection_state` changes to `"checking"` |
| 2 | `connected` | - | right after `/v1/relay/start` succeeds and the alive thread is spawned |
| 3 | `pairing` | `user_code` (string), `expires_in` (number, whole seconds) | a new valid pairing offer arrives (4.5) |
| 4 | `paired` | - | `pairing_offer` becomes JSON `null` after a `pairing` event |
| 5 | `installation` | `active` (bool) | `installing_g3` flips, or after an alive-request failure (forced re-emit) |
| 6 | `usb_problem` | `code` (string) | `connection_state == "usb_problem"` with a known code (4.6) |
| 7 | `device_status` | `goggles_sn`, `g3_version` (strings), `g3_installed` (bool) | `connection_state == "ready"` with valid fields (4.6) |
| 8 | `discovery_unavailable` | - | the discovery port bind failed (session start); also when a new pairing offer arrives while discovery is not running |
| 9 | `device_unavailable` | - | `connection_state` changes to `"unavailable"` |
| 10 | `website_unavailable` | - | `/v1/relay/start` failed, `/v1/relay/poll` failed, a pairing-offer deadline was invalid, or an alive request failed |
| 11 | `runtime_unavailable` | - | **never emitted by core** (it exists only in the enum; the launcher may synthesize it) |
| 12 | `reconnecting` | - | in the main loop after every session end |
| 13 | `stopped` | - | a fatal CLI error, just before `exit(1)` |

Examples: `g3_EVENT {"expires_in":287,"kind":"pairing","user_code":"ABCDE-FGH23"}`,
`g3_EVENT {"goggles_sn":"0123ABCD","kind":"device_status","g3_installed":true,"g3_version":"1.2.3"}`,
`g3_EVENT {"active":true,"kind":"installation"}`, `g3_EVENT {"code":"driver_missing","kind":"usb_problem"}`.

---------------------------------------------------------------------------------------------------

## 3. JSON implementation (hand-written)

### 3.1 Value model
`enum Value { Null=0, Bool(bool)=1, Number(f64)=2, String(String)=3, Array(Vec<Value>)=4, Object(BTreeMap<String,Value>)=5 }`.
Tag 6 is the internal `Err(String)` of the parser. Objects are a `BTreeMap`: keys are sorted bytewise, and a duplicate key keeps the **last** value.
`obj_insert` on a non-object is a no-op that drops the value [0x14000543A].

### 3.2 Parser [`json_parse_limited` 0x140005818, `json_parse_value` 0x1400059B1, `json_parse_string` 0x140006012]
Input is `&str`.
1. **Pre-scan** over the bytes. It tracks in-string state (`"` toggles it; a `\` inside a string escapes the next byte).
   Outside strings, `[` and `{` increment depth. If depth reaches **65** the error is `"JSON nesting limit exceeded"` (max depth 64).
   `]` and `}` decrement depth; when depth is already 0 the error is `"unbalanced JSON delimiters"`. An unterminated depth at EOF is not an error here.
2. Skip whitespace (only `' '`, `\t`, `\n`, `\r`). Parse one value. Skip whitespace. If input remains: `"trailing JSON data"`.

Value grammar. Whitespace is skipped before each value and around `:` and `,`.
- At EOF: `"unexpected end"`.
- `"`: string.
- `t`/`f`: the rest must start with `true` or `false`, else `"bad literal"`. `n`: must start with `null`, else `"bad literal"`.
- `{`: if the next char is `}`, the object is empty. Otherwise repeat: string key (if absent, `"expected string"`); `:` (else `"expected ':'"`);
  value; then `,` or `}` (else `"expected ',' or '}'"`). There are no trailing commas: `{"a":1,}` gives `"expected string"`.
- `[`: same with `]` and `"expected ',' or ']'"`.
- Anything else is a number: take the maximal run of bytes in `[0-9+\-.eE]` and parse it with Rust `str::parse::<f64>()`.
  A failure (including an empty run) is `"bad number"`. Rust's f64 grammar is accepted, for example `+1`, `.5`, `1.`, `1e5`, `-0`.
- Strings: the next byte must be `"` (else `"expected string"`). Raw bytes are collected; reaching EOF before the closing quote gives `"unterminated string"`.
  Escapes: `\n \r \t \" \/ \\ \b \f`. Any other escape, or a `\` as the last byte, gives `"bad escape"`.
  `\u` takes the next 4 bytes. They must exist and be UTF-8, then parse as `u32::from_str_radix(s,16)` (a leading `+` is accepted).
  Failure gives `"bad \u"` (the 6-character text `bad \u`). Any code point that is not a valid `char` (surrogates `D800-DFFF`) becomes U+FFFD; surrogate **pairs are not combined**.
  At the closing quote the byte buffer is converted with `String::from_utf8_lossy`.

### 3.3 Serializer [`json_write_value` 0x140005499, `json_to_string` 0x1400057D9]
Compact output, no spaces, object keys in BTreeMap order.
- `null`, `true`, `false`.
- Number `x`: if `|x| <= f64::MAX` and `x == trunc(x)`, write it as an i64: `x as i64` saturating (values above 9223372036854774784.0 become `9223372036854775807`; `-0.0` becomes `0`).
  Otherwise use Rust `Display` for f64 (shortest round-trip, never exponent notation; `inf`, `NaN`).
- String: `"` + escaped + `"`. Escapes: `\t`, `\n`, `\r`, `\"`, `\\`. Any other char < 0x20 becomes `\u%04x` (lowercase hex). All other chars are raw UTF-8; `/` is not escaped.

---------------------------------------------------------------------------------------------------

## 4. Relay session [`relay_session` 0x1400079F1]

Input: the raw `--server` string `server`. Output: `Option<String>`, the error message (in practice always `Some`).

### 4.1 Origin validation [`build_api_url_validate_origin` 0x140004BEF, `normalize_website_origin` 0x140001153]
`build_api_url(server, path)`:
1. `Url::parse(server)` fails: `"invalid website origin"`.
2. A non-empty username, any password, a query (even an empty `?`), any fragment, or `url.path() != "/"` gives
   `"website must be an origin without credentials, path, query or fragment"`.
   (`https://example.invalid` and `https://example.invalid` are both accepted.)
3. `loopback = host_str() == "127.0.0.1" || host_str() == "[::1]"` (`localhost` does **not** count).
   If the scheme is not `https` and not (`http` with loopback): `"remote plain HTTP is refused; use HTTPS (numeric loopback HTTP is for development)"`.
4. `path` must start with `/`, must not start with `//`, and must not contain `?`, `#` or `\`. Otherwise `"invalid API path"` (internal; never hit).
5. Return the URL with its path set to `path` (`url.set_path`).

`normalize_website_origin(server)` = `build_api_url(server, "/")?` then `url.origin().ascii_serialization()`, for example `https://example.invalid` (the default port is omitted, the host is lowercased/IDNA).
An opaque origin gives `"null"`. This normalized string is the **only** origin accepted by the discovery server's `Origin` check.

### 4.2 Session start (exact order)
```
origin_norm = normalize_website_origin(server)?            // the error string is returned as the session error
discovery = start_discovery(origin_norm)                    // section 6.1
if discovery failed with msg:
    emit_event(discovery_unavailable)
    eprint!("Local discovery unavailable: {msg}; use the manual pairing fallback.\n")   // stderr, also in desktop mode
emit_event(waiting_for_goggles)
host = local_transport_op("host.observe")?                  // the error is returned (no event)
start_body = {"companion_version":"0.1.20","host":host,"protocol":2,"serial":""}
(resp, _timing) = api_post_json("/v1/relay/start", start_body, token=None)
      on Err(e): emit_event(website_unavailable); return e
token = str_field(resp,"relay_token"); if token == "": return "website omitted relay credential"
spawn alive thread (section 5) with (server, token, progress_slot, alive_failed_flag)
status_line(format!("Connected to {server}. Waiting for server-driven pairing instructions."))
emit_event(connected)
enter the poll loop (4.3)
```
The serialized start body is `{"companion_version":"0.1.20","host":{...},"protocol":2,"serial":""}`.

### 4.3 Poll loop
State: `poll_body = {}`; `host_timer = Instant::now()` (taken just before the loop); `last_code = ""`; `pairing_shown = false`;
`last_status_key = ""`; `installing = false`; `last_cmd_id = ""`; `seen_ids: BTreeSet<String>`; `cmd_count = 0`.
```
loop {
  if host_timer.elapsed().as_secs() >= 3:
      poll_body["host"] = local_transport_op("host.observe")?      // an error ends the session
      host_timer = now
  (resp, timing) = api_post_json("/v1/relay/poll", poll_body, Some(token))
       on Err(e): emit_event(website_unavailable); return e
  poll_body = {}
  if resp.get("closed") == Some(true):
       return "website closed relay; inspect before retrying any interrupted operation"
  handle_pairing_offer(resp, timing)?          // 4.5
  -- installation --
  inst = resp.get("installing_g3") == Some(true)
  forced = alive_failed_flag.swap(false)
  if inst != installing || forced: emit_event(installation{active: inst}); installing = inst
  -- device status -- (4.6)
  -- message --
  if resp["message"] is a string: status_line(that string)          // printed on every poll that carries it
  -- command --
  if resp has no "command" key:
       sleep(installing ? 200 ms : 1 s); continue
  handle_command(resp["command"], timing)?     // 4.4; no sleep afterwards
}
```
`timing` = `Option<(server_date_unix_secs: u64, request_start: Instant)>` from the response `Date` header (section 5.3).

### 4.4 Command handling
```
cmd = resp["command"]                                   // any JSON type
id = str_field(cmd,"id")
if id == "" || id == last_cmd_id || id.len() > 64 || id has a char not in [A-Za-z0-9-]:
     return "invalid or repeated relay command"          // note: '_' is NOT allowed here
req = cmd.get("request");          if none: return "relay request omitted"
op = str_field(req,"op")
if op not in ALLOWED_OPS:           return "unsupported transport primitive"
bound = (op == "stock.stage.commit") ? 630 : 310        // seconds
deadline = relay_deadline(cmd /* expires_at is on the COMMAND object */, timing, bound)?   // 4.7; an error ends the session
last_cmd_id = id
if cmd_count > 199_999 || seen_ids.contains(id): return "repeated command or connection budget exceeded"
seen_ids.insert(id); cmd_count += 1                     // at most 200000 commands per session
request = req.clone()
-- progress registration (optional) --
if request.get("progress_version") == Some(Number(1.0)):
    total = match op {
      "stock.stage.commit": request["size"] must be a Number, finite, > 0, integral, <= 134217728 -> size as u64, else none
      "stock.stage.small":  str_field(request,"hex").len() / 2       (byte length of the string, integer division)
      _ : none }
    if total and (snap = transfer_progress_snapshot()) succeeded:      // section 7.3
        progress_slot = Some({command_id: id, baseline_seq: snap[0], total})   // under a mutex; a poisoned mutex means skip
if Instant::now() < deadline:
    response = transport_execute_json(request)?          // section 7.1; a Rust-side failure ends the session
    poll_body = {"id": id, "response": response}         // response = the FULL C++ wrapper {"ok":..,"result"/"error":..}
else:
    return "relay command expired before dispatch"
progress guard drop: if progress_slot.command_id == id then progress_slot = None
```
`ALLOWED_OPS` (stru_1401BAB58, exact, 17 entries): `usb.presence`, `usb.bind`, `usb.diagnostics`, `usb.release`, `bulk.open`, `bulk.exchange`,
`bulk.close`, `duml.send`, `stock.stage.begin`, `stock.stage.chunk`, `stock.stage.commit`, `stock.stage.abort`, `stock.read`, `stock.discard`,
`stock.stage.small`, `stock.bootstrap.launch`, `stock.identity`.
(`host.observe` and `close` are local-only; `usb.presence` and `usb.diagnostics` are allowed both locally and via relay.)

Commands are executed synchronously on the session thread. The next poll carries the result. A command is never retried; dedup is per session only (`seen_ids` resets on reconnect).

### 4.5 Pairing offer (the code is validated, not generated)
The companion does **not** generate the pairing code or any random value. The code comes from the website and is only checked.
Code format `XXXXX-XXXXX`: length 11, byte 5 is `-`, and the other 10 bytes come from `ABCDEFGHJKLMNPQRSTUVWXYZ23456789` (32 chars, no I/O/0/1).
```
offer = resp.get("pairing_offer")
if offer is None: (nothing)
elif offer is Null:
     if pairing_shown:
         if discovery running: state = Paired (keeping any WithConnection(connection_id) wrapper)
         emit_event(paired)
     pairing_shown = false; last_code = ""
else:
     code = str_field(offer,"user_code")
     if code == last_code: (nothing)                               // the same offer is not re-processed
     else:
       last_code = code
       deadline = relay_deadline(offer, timing, 300)
            on Err(e): emit_event(website_unavailable); return e   // ends the session
       if valid_code(code) and (rem = deadline.checked_duration_since(now)) is Some
          and 1 <= rem.as_secs() <= 300:
            emit_event(pairing{user_code: code, expires_in: rem.as_secs()}); pairing_shown = true
       if discovery running:
            x = offer["expires_at"]; if not (Number && finite && x > 0 && x == trunc(x)): return "invalid discovery expiry"
            rem = deadline.checked_duration_since(now); if None: return "discovery offer expired"
            if !valid_code(code) || rem == 0 || rem > 300 s: return "discovery offer expired or malformed"
            pid = str_field(offer,"pairing_id")
            if pid != "" && (pid.len() > 64 || pid has a char not in [A-Za-z0-9_-]): return "invalid connection identifier"
            lock discovery state (poisoned: return "local discovery state unavailable")
            state = Pairing{user_code: code, expires: deadline}, wrapped as WithConnection{connection_id: pid, inner} if pid != ""
            status_line("Use Detect & Connect on the website to connect this PC.")
       else:
            emit_event(discovery_unavailable)
```
These discovery errors are session errors: the session ends and the main loop reconnects.

### 4.6 Device status
`key = format!("{}:{}:{}:{}", cs, sn, vv, up)` with `cs = str_field(resp,"connection_state")`, `sn = str_field(..,"goggles_sn")`,
`vv = str_field(..,"g3_version")`, `up = str_field(..,"usb_problem")`. If `key == last_status_key`, nothing happens. Otherwise `last_status_key = key` and:
- `cs == "waiting"`: `waiting_for_goggles`. `"checking"`: `connecting`. `"unavailable"`: `device_unavailable`.
- `cs == "ready"`: emit `device_status{goggles_sn: sn, g3_version: vv, g3_installed: b}` only if
  `resp["g3_installed"]` is a JSON bool `b`, `8 <= sn.len() <= 32` with `sn` all in `[0-9A-Z]` (uppercase only), and
  `vv.len() <= 32` with `vv` all in `[0-9A-Za-z.+-]` (`vv` may be empty). Otherwise nothing.
- `cs == "usb_problem"`: if `up` is one of `driver_missing`, `driver_problem`, `interface_missing`, `not_responding`, `multiple`, `unknown`,
  emit `usb_problem{code: up}`. Otherwise nothing.
- Anything else: nothing.

### 4.7 Deadline computation [`relay_deadline_from_expires_at` 0x14000BB0A]
`relay_deadline(obj, timing, bound_secs) -> Result<Instant, String>`:
```
x = obj["expires_at"]; must be a Number, finite, >= 0 (or -0), x == trunc(x)   else "invalid relay deadline"
timing None                                 -> "website response timing unavailable"
e = x as u64 (saturating); (date, start) = timing
if e < date || (e - date - 1) >= bound      -> "response deadline expired or exceeds bound"   (so 1 <= e-date <= bound)
deadline = start.checked_add(Duration::from_secs(e - date - 1)) else "invalid response deadline"
if Instant::now() >= deadline              -> "response deadline expired"
Ok(deadline)
```
`start` is the `Instant` taken **just before the HTTP request was sent**, not when the response arrived. One second of margin is subtracted.

### 4.8 Session teardown
This runs on every return path once 4.2 has started its pieces. The one exception is the very first `normalize_website_origin` failure, which returns immediately without calling `close`.
1. Stop the alive thread: send `()` on its `mpsc` channel, then join it.
2. Drop the session state.
3. Call `local_transport_op("close")` and ignore the result. This happens on every return path, including the early `host.observe` failure.
4. If discovery is running: set its stop flag (`AtomicBool` at Arc+16) and join the accept thread. Handlers are joined by the accept thread. The listener closes.

---------------------------------------------------------------------------------------------------

## 5. HTTP client and website API

### 5.1 Client [`build_https_client` 0x1400111DD]
A lazily created global (`OnceLock` at 0x140258000). Init errors are cached and returned verbatim by **every** request:
`"invalid bundled TLS roots"` (a root did not parse) and `"could not initialize HTTPS transport"` (the runtime thread failed).
Config:
- `reqwest::blocking::ClientBuilder`.
- user agent `g3Companion/0.1.20`; default header `accept: */*` (reqwest default).
- `timeout(20 s)` client default.
- `connect_timeout(5 s)`.
- `redirect(Policy::none())`.
- pool idle 90 s; TCP keepalive 15 s / interval 15 s / 3 retries (reqwest defaults).
- rustls, TLS 1.2/1.3 with the ring provider.
- Trust store: **only** 118 bundled DER root certificates. This is the Mozilla set as in the `webpki-root-certs` crate, starting with "DigiCert TLS ECC P384 Root G5" and including 2023/2024 roots.
  The table is at 0x1401B93C8 (118 entries x `{Cow-niche, ptr, len}`). They are recorded to `X:\g3\recovered\tools\corenet\certs\c000..c117.der`
  (the sha256 of the concatenation in order is `eba33aadbbfce0ccc026b8eb059e5546d4f6ca4f140e33f0711474e2f3a359e5`). The OS store is not used.
- UNCERTAIN: two small builder flags could not be named, possibly proxy or referer. Assume reqwest defaults (system proxy env vars honoured).

### 5.2 Request [`api_http_request` 0x14000137B]
Signature `(server, path, body: &str, token: Option<&str>) -> Result<RawResponse, String>`:
```
url = build_api_url(server, path)?                                   // 4.1 messages
limit = path.starts_with("/v1/relay/") ? 0x2800000 (41943040) : 0x10000
if body.len() > limit: Err("request exceeds the API size limit")
client = global client?                                              // cached init error string
POST url
  Accept: path == "/v1/relay/poll" ? "application/vnd.g3.relay-chunk-v1" : "application/json"
  Content-Type: application/json
  Authorization: "Companion " + token           (only if token given)
  body = the JSON text
  timeout: "/v1/relay/alive" 5 s; "/v1/relay/poll" 120 s; otherwise the client default 20 s
request_start = Instant::now()                  // taken right before send
send: any error (DNS/TCP/TLS/timeout/invalid header) -> Err("HTTPS/network request failed; verify the website certificate and connection")
status in 300..=399 -> Err("website redirects are refused; use its exact HTTPS origin")
binary = Content-Type header value (to_str ok) == "application/vnd.g3.relay-chunk-v1" (exact, case-sensitive)
if binary && (status != 200 || path != "/v1/relay/poll") -> Err("unexpected binary relay response")
dates = all "date" headers
  >1 -> Err("multiple website response dates")
  1  -> value.to_str() then trim(), parsed by httpdate::parse_http_date (IMF-fixdate / RFC850 / asctime, year 1970..9999,
        weekday must match); failure -> Err("invalid website response date"); timing = Some((unix_secs, request_start))
  0  -> timing = None
body = read at most 0xC00001 bytes (Take) to the end; io error -> Err("response read failed")
if body.len() > 0xC00000 (12 MiB) -> Err("response exceeds the API size limit")
if binary: text = decode_chunk(body)?                                // 5.4
else: text = String::from_utf8(body) else Err("response was not UTF-8 JSON")
Ok(RawResponse{text, timing, status})
```
The body is **not** parsed here.

### 5.3 JSON POST wrapper [`api_post_json` 0x14000B4C2]
`api_post_json(path, body: Value, token) -> Result<(Value, timing), String>`:
```
raw = api_http_request(server, path, json_to_string(body), token)?
if raw.status == 200: Ok((json_parse(raw.text)?, raw.timing))       // a parser error message is returned verbatim
if raw.status == 409:
    v = json_parse(raw.text)
    if v ok and v["error"] is an object (or any value) and str_field(v["error"],"code") == "relay_lost":
        Err("Companion connection expired. Restart it and inspect the goggles before another action.")
Err(format!("website refused relay ({status})"))                    // e.g. "website refused relay (500)"
```

Endpoints (all `POST`, JSON body):

| path | token | body | expected 200 response | timeout |
|---|---|---|---|---|
| `/v1/relay/start` | no | `{"companion_version":"0.1.20","host":<host.observe result>,"protocol":2,"serial":""}` | object with `relay_token` (non-empty string) | 20 s |
| `/v1/relay/poll` | yes | `{}`; or `{"host":<obs>}` (when >= 3 s since the last observation); or `{"id":<cmd id>,"response":<transport wrapper>}` (plus `host` if due) | see below, or the binary chunk (5.4) | 120 s |
| `/v1/relay/alive` | yes | `{}` or `{"transfer_progress":{"command_id":s,"completed":n,"total":n}}` | any valid JSON (ignored) | 5 s |

Poll response fields read (all optional):
- `closed` (true ends the session).
- `pairing_offer` (null, or an object `{user_code, expires_at, pairing_id?}`).
- `installing_g3` (bool).
- `connection_state`, `goggles_sn`, `g3_version`, `usb_problem` (strings); `g3_installed` (bool).
- `message` (string, shown to the user).
- `command` = `{id, expires_at, request:{op, ...op params, progress_version?, size?, hex?}}`.

`expires_at` values are absolute Unix seconds in server time and must match the response `Date` header.

### 5.4 Binary chunk format `application/vnd.g3.relay-chunk-v1` (poll response only)
```
offset 0 : u32 BIG-endian header_len   (1 <= header_len <= 65536)
offset 4 : header_len bytes UTF-8 JSON header
offset 4+header_len : payload bytes, 1 <= payload_len <= 0x400000 (4 MiB)   (payload_len = total - 4 - header_len)
```
Decode: if `total <= 3`, `"truncated chunk header"`. If `header_len` is out of range, `total <= header_len + 4`, or `payload_len > 4 MiB`: `"invalid chunk size"`.
A non-UTF-8 header gives `"invalid chunk header"`; a header JSON parse error returns the parser message.
The header must be an object whose `command` is an object containing `request`, else `"missing chunk command"`.
`request` must be an object with `op == "stock.stage.chunk"` and **no** `hex` key, else `"invalid binary chunk command"`.
Then `request["hex"] = lowercase_hex(payload)`, and the whole header object is re-serialized. That string is the poll response text,
so the rest of the pipeline sees an ordinary JSON poll response with `command.request.hex`. Status and timing are preserved.

---------------------------------------------------------------------------------------------------

## 6. Local discovery server (127.0.0.1:17843)

### 6.1 Startup (inside `relay_session`)
`TcpListener::bind("127.0.0.1:17843")`, IPv4 only, backlog 128, no special socket options.
- Bind failure: `"another companion/local listener already owns the discovery port"`.
- `set_nonblocking(true)` failure: `"could not bound local discovery listener"` (sic).

Shared objects: `stop: Arc<AtomicBool>`; `state: Arc<Mutex<DiscoveryState>>` initialised to `Waiting`; the normalized origin.
The accept thread is spawned (unnamed, default stack).

`DiscoveryState` = `Waiting` | `Detecting` | `Pairing{user_code, expires: Instant}` | `Paired` | `WithConnection{connection_id: String, inner: Box<DiscoveryState>}`.
`Detecting` is never written by this code (UNCERTAIN whether it is dead). A cloned state with discriminant 5 makes the handler close silently; no writer of it was found.

### 6.2 Accept loop [`discovery_accept_loop` 0x14000CD2A]
```
while !stop:
   join finished handler threads
   if live handlers < 8:
       match listener.accept():
         WouldBlock: sleep 25 ms
         other error: break (the thread ends; discovery stops for the rest of the session)
         Ok(sock, peer): if peer is IPv4 127.x.x.x (any 127/8) or IPv6 ::1:
                             spawn thread "g3-discovery" (stack 0x40000) running handle(sock)
                         else close(sock)
   else sleep 25 ms
join all handlers; close the listener
```
A shared nonce cache `Mutex<BTreeMap<String nonce, Instant expiry>>` (+count) is created once per accept thread.

### 6.3 Connection handler [`discovery_handle_connection` 0x14000D45E]
One request per connection, then close. No keep-alive.
```
sock.set_nonblocking(false) (fails: close); SO_SNDTIMEO = 500 ms
deadline = now + 750 ms                 // for the WHOLE request (headers + body)
buf = []
loop:
   if buf.len() > 0xFFF: respond(400, no CORS); close
   rem = deadline - now (None: close silently); set_read_timeout(rem); n = read(1024)
   Interrupted: retry; other error / timeout / EOF: close silently (no response)
   append; search buf for "\r\n\r\n" from offset 0; if found at i: head_len = i+4; break
if head_len > 0x1000: respond(400, no CORS)
head = utf8(buf[..head_len]) else 403
lines = head.split("\r\n"); first = lines.next() (none: 403)
is_options = first == "OPTIONS /v1/pairing/discover HTTP/1.1"
if !is_options && first != "POST /v1/pairing/discover HTTP/1.1": 403
headers = BTreeMap
for line in lines (skip empty):
   colon = first ':' (none, or at position 0: 403)
   name = line[..colon]; each byte in [A-Za-z0-9-] else 403
   lname = ascii_lowercase(name); lname == "forwarded" or starts_with("x-forwarded-"): 403
   value = line[colon+1..].trim()  (Unicode whitespace)
   duplicate lname: 403
require headers["host"] == "127.0.0.1:17843"   (exact)                  else 403
require headers["origin"] == origin_norm      (exact)                  else 403
reject if headers contain "transfer-encoding", "authorization" or "cookie"   -> 403
if is_options:
   require access-control-request-method == "POST"                     else 403
   require access-control-request-headers present && lowercase == "content-type" (exact)  else 403
   if content-length present it must be exactly "0"                   else 403
   body_len = 0
else:
   require content-type == "application/json" (exact; no charset)      else 403
   content-length must be present, parse as usize, and be 1..=128      else 403
   body_len = that
if bytes already received after the head > body_len: respond(400, CORS)
if is_options: respond(204, CORS, body "")
read until body_len bytes (same 750 ms deadline); timeout / error / EOF -> respond(408, CORS)
lock state (poisoned: close silently); st = clone; unlock
inner = st with WithConnection unwrapped
if inner is Pairing and now >= expires: respond(410, CORS)
lock nonce cache (poisoned: close silently); now = Instant::now()
v = json_parse(utf8(body)) (failure -> 400 CORS)
require v is an object with exactly 1 key, str_field(v,"nonce") of length 64 with all chars in [0-9a-f]   else 400 CORS
remove all cache entries with expiry <= now
if cache.len() >= 4096 or cache contains the nonce: 400 CORS
cache.insert(nonce, now + 300 s)
body = discovery_state_json(st, nonce, now) (None: 400 CORS); respond(200, CORS, body)
```
All error responses carry the body `{}`.

Response bytes [`discovery_send_response` 0x14000C2D9]. Writes use `send` in chunks of at most 0x7FFFFFFF, retry on Interrupted, and ignore errors:
```
"HTTP/1.1 " STATUS "\r\n"
[CORS:] "Access-Control-Allow-Origin: " origin_norm "\r\nVary: Origin\r\nAccess-Control-Allow-Methods: POST\r\nAccess-Control-Allow-Headers: Content-Type\r\nAccess-Control-Allow-Private-Network: true\r\n"
"Content-Type: application/json\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: " LEN "\r\n\r\n" BODY
```
STATUS strings: `200 OK`, `204 No Content`, `400 Bad Request`, `403 Forbidden`, `408 Request Timeout`, `410 Gone`.
CORS headers are present on 200/204/408/410 and on the 400s after the header checks. They are absent on 403 and on the early 400s (head too large).
204 has `Content-Length: 0` and an empty body (Content-Type is still sent).

### 6.4 200 body [`discovery_state_json` 0x14000C560]
Base object `{"nonce": <request nonce>, "version": "0.1.20", "state": S}`, plus `user_code` for pairing. The serialized key order is sorted.
- Waiting: `S = "waiting"`.
- Detecting: `"detecting"`.
- Pairing: if `now < expires`, `S = "pairing"` and add `"user_code"`; otherwise None (gives 400).
- Paired: `"paired"`.
- WithConnection: compute the inner object as above, then add `"connection_id": <pairing_id>`.

Example: `{"connection_id":"p_123","nonce":"<64 hex>","state":"pairing","user_code":"ABCDE-FGH23","version":"0.1.20"}`.

---------------------------------------------------------------------------------------------------

## 5.5 Alive / progress thread [`relay_alive_thread` 0x14000F900]
One thread per session, spawned after `relay_token` is received. Captures the server, token, progress slot and `alive_failed_flag`.
```
loop:
   match stop_rx.recv_deadline(now + 3 s):  Ok(())|Disconnected -> exit;  Timeout -> continue below
   body = {}
   if let Some(p) = progress_slot (lock; poisoned -> skip):
       snap = transfer_progress_snapshot()          // [seq, completed, total, active]
       if snap ok && snap.seq > p.baseline_seq && snap.active == 1 && snap.total == p.total
          && 1 <= p.total <= 0x8000000 && snap.completed < snap.total:
            body["transfer_progress"] = {"command_id": p.command_id, "completed": snap.completed, "total": p.total}
   match api_post_json("/v1/relay/alive", body, Some(token)):
       Err(_) -> alive_failed_flag = true; emit_event(website_unavailable)       // the session continues
       Ok(_)  -> ignore
```
Interval: 3 s after the previous request finished (deadline = now + 3 s each iteration).

---------------------------------------------------------------------------------------------------

## 7. Rust to C++ FFI contract (the boundary to the device layer)

All three functions use the plain Win64 C ABI (rcx, rdx; return in eax). They are not `extern "C"`-named; they are linked statically.
Global C++ state: the response buffer is a `std::string` at 0x140258200 (length at 0x140258210) guarded by the `std::mutex` at 0x140258120.
The progress struct is behind the `std::mutex` at 0x140258170.

### 7.1 `uint32_t transport_execute(const uint8_t *json, uint32_t len)` = sub_1401337A8
- Rust passes a pointer to its own serialized request (borrowed for the call; C++ does not keep it) and the byte length.
- C++: lock the mutex (held for the entire dispatch). If `json == NULL || len > 0xC00000`, throw `"transport request exceeds bound"`.
  `nlohmann::json::parse(json, json+len)`; result = dispatcher `sub_14012CF90(request)`.
  Response is `{"ok":true,"result":<result>}`, recorded with `readout(-1, ' ', ensure_ascii=false, strict)` into the global string.
  On `std::exception e` the response is `{"ok":false,"error":e.what()}`. On any other exception it is the literal `{"ok":false,"error":"transport failed"}`.
- Returns the response length if `<= 0x2400000` (36 MiB), else `0xFFFFFFFF` (the string is still stored).

### 7.2 `uint32_t transport_take(uint8_t *dst, uint32_t cap)` = sub_140133B48
- Lock. If `dst != NULL && cap >= stored_len`: memcpy, set `stored_len = 0`, clear the string, return the copied length. Else return `0xFFFFFFFF`.
- The buffer is owned by Rust (no NUL terminator is written or needed).

### 7.3 `uint32_t transfer_progress(uint64_t *out, uint32_t count)` = sub_140133C20
- If `out == NULL || count < 4`, return `0xFFFFFFFF`. Otherwise lock the progress mutex and copy 4 u64s: `[0]=seq`, `[1]=completed`, `[2]=total`, `[3]=active`.
  If `active != 0 && total != 0 && completed >= total`, `completed` is clamped to `total - 1`. Return 4.
- Rust wrapper [`transfer_progress_snapshot` 0x14000B478]: `Some([u64;4])` iff the return value `== 4`.

### 7.4 Rust wrapper [`transport_execute_json` 0x14000B9E5]
```
s = json_to_string(request)
if s.len() > 0xC00000 -> Err("transport request exceeds bound")
n = transport_execute(s.as_ptr(), s.len() as u32)
if n > 0x2400000      -> Err("transport response exceeds bound")         (includes 0xFFFFFFFF)
buf = vec![0u8; n]; if transport_take(buf.as_mut_ptr(), n) != n -> Err("transport result read failed; operation is not retried")
text = String::from_utf8(buf) else Err("transport encoding failed")
json_parse(text)      // parser errors are returned verbatim
```
The request passed for relay commands is exactly `command.request` (including `op`, `progress_version`, `hex`, and so on), re-serialized by Rust
(keys sorted, numbers normalized as in 3.3). The result is the whole wrapper, and it goes back to the website unchanged as `response`.

---------------------------------------------------------------------------------------------------

## 8. Strings (verbatim) and constants quick reference
Session and CLI errors:
- `--server <WEBSITE_ORIGIN> is required`
- `unsupported local command; use the website for device operations`
- `website omitted relay credential`
- `website closed relay; inspect before retrying any interrupted operation`
- `invalid or repeated relay command`
- `relay request omitted`
- `unsupported transport primitive`
- `repeated command or connection budget exceeded`
- `transport request omitted` (unreachable)
- `relay command expired before dispatch`
- `invalid discovery expiry`
- `discovery offer expired`
- `discovery offer expired or malformed`
- `invalid connection identifier`
- `local discovery state unavailable`
- `transport result omitted`

Deadline errors: `invalid relay deadline`, `website response timing unavailable`, `response deadline expired or exceeds bound`, `invalid response deadline`, `response deadline expired`.

HTTP errors: see 5.2 and 5.3, plus the chunk errors in 5.4.

Constants:
- Discovery: port 17843 (`127.0.0.1:17843`), path `/v1/pairing/discover`, request head limit 4096 (0x1000), read chunk 1024, 750 ms request deadline, 500 ms send timeout,
  8 concurrent handlers, accept poll 25 ms, nonce TTL 300 s, nonce cache cap 4096, POST body 1..=128 bytes.
- Relay: poll timeout 120 s, alive timeout 5 s and interval 3 s, default timeout 20 s, connect timeout 5 s, host re-observe after >= 3 s,
  idle poll sleep 1 s (200 ms while installing), command deadline bound 310 s (630 s for commit), pairing bound 300 s, max 200000 commands per session,
  command id <= 64 chars, request <= 40 MiB (`/v1/relay/*`), response <= 12 MiB, chunk header <= 64 KiB, chunk payload <= 4 MiB,
  progress total <= 128 MiB, transport request <= 12 MiB, transport response <= 36 MiB.
- Reconnect backoff: 1,2,4,8,10 s (cap 10), reset to 1 when a session lasted >= 30 s.
- Versions: `companion_version`/`version` `"0.1.20"`, `protocol` 2, UA `g3Companion/0.1.20`.

## 9. Summary and gaps
Covered:
- CLI dispatch, help text, exit codes, desktop handshake.
- The g3_EVENT schema and when each event fires.
- The custom JSON parser and serializer.
- Origin and URL rules; every website request (method, headers, bodies, timeouts, size limits, status handling, Date parsing, redirect refusal, 409 relay_lost).
- The binary chunk format.
- The relay poll state machine (pairing, device status, installation, commands, dedup and budgets, deadlines, progress), alive thread and teardown.
- The full discovery HTTP server; the exact C ABI of the three FFI functions.

Gaps / UNCERTAIN:
1. Two minor reqwest builder flags could not be named (proxy/referer). TLS min version uses the rustls default.
2. The `Detecting` discovery state and the clone discriminant 5 are never produced by this code.
3. Pairing codes and nonces are not generated by the companion (it only validates them), so there is no RNG in this layer.
4. The order of side effects within one poll iteration is as written in 4.3: pairing, then installation, then device status, then message, then command.
