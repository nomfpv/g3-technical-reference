# g3ctl protocol constants and provenance

Every constant this workspace defines, with where it came from. Offsets are file
offsets in `g3-downloads/g3Companion-Windows-x64.exe`
(sha256 `cf0131318059b00595ccf8ce1697e7c3324364e2013e0cf8a3a66efc6b7ea764`),
which equals `VA - 0x140000000`. `findings/bin/win.strings.txt` and
`work/stock-region.txt` are the readouts used.

## Legend

| Tag | Meaning |
|---|---|
| **SPECIFIED** | Literal bytes in the companion, offset cited. |
| **DERIVED** | Follows arithmetically from a SPECIFIED field width or layout. |
| **PUBLIC** | From the publicly documented DJI DUML/DCS format. **Not** confirmed against this binary or a device. |
| **PROVISIONAL** | A bound this client chooses because the vendor enforces *a* bound whose value is not recoverable from the binary. Safe to tighten after a capture. |
| **UNTESTED** | Modelled but never observed on a device. |

## 1. Device identity (`g3-usb::target`)

| Constant | Value | Tag | Evidence |
|---|---|---|---|
| `DJI_VENDOR_ID` | `0x2ca3` | SPECIFIED | UTF-16 literal `USB\VID_2CA3&PID_0020\` at `0x0025210b` |
| `GOGGLES_3_PRODUCT_ID` | `0x0020` | SPECIFIED | same literal; composite alias `USB\VID_2CA3&PID_0020&MI_` at `0x00252163` |
| `DUSS_INTERFACE_CLASS` | `0xff` | SPECIFIED | `USB\CLASS_FF&SUBCLASS_43&PROT_01` at `0x002521a3` |
| `DUSS_INTERFACE_SUBCLASS` | `0x43` | SPECIFIED | same literal |
| `DUSS_INTERFACE_PROTOCOL` | `0x01` | SPECIFIED | same literal |
| `DUSS_IDENTITY_PREFIX` | `zv902 gl Ver.` | SPECIFIED | literal at `0x0025550b`; matched identity required by `No DUSS function returned a valid matched ZV902 stock identity.` at `0x00255b63` |
| `MAX_SERIAL_LEN` | `64` | PROVISIONAL | vendor rejects unusable serials (`Windows USB parent serial is missing or invalid.` `0x00255893`) |
| `MAX_IDENTITY_LEN` | `64` | PROVISIONAL | `DUSS function identity string could not be read.` `0x00255753` |
| `MAX_FUNCTION_CANDIDATES` | `16` | PROVISIONAL | `DUSS function count exceeds supported bounds.` `0x0025578b` |
| `MAX_ENDPOINTS_PER_FUNCTION` | `4` | PROVISIONAL | `USB interface descriptors exceed supported bounds.` `0x002556c3` |
| `MAX_BULK_FRAME` | `16384` | PROVISIONAL | `bulk payload exceeds maximum` `0x0025526b` |
| `MIN_BULK_TIMEOUT_MS` | `50` | PROVISIONAL | `invalid bulk exchange timeout` `0x00252003` |
| `MAX_BULK_TIMEOUT_MS` | `5000` | PROVISIONAL | `DJI file transfer exceeded its safety deadline.` `0x00255cc3` |
| `DEFAULT_BULK_TIMEOUT_MS` | `1000` | PROVISIONAL | `Timed out waiting for the DJI file-transfer response.` `0x0025627b` |
| `ENDPOINT_ATTRIBUTE_BULK` | `0x02` | PUBLIC | USB 2.0 table 9-13; not from the companion |

## 2. Command-role selection rules (`g3-usb::descriptor`)

The rules are the vendor's, each with a literal error string:

| Rule | Vendor error | Offset |
|---|---|---|
| exactly one contract-matching function | `DUSS USB descriptor does not match the approved function contract` | `0x002553c3` |
| zero matches is fatal | `approved DUSS USB function was not found` | `0x002554db` |
| more than one match is fatal | `multiple DUSS USB functions are ambiguous` | `0x002554ab` |
| identity must start with `zv902 gl Ver.` | `No DUSS function returned a valid matched ZV902 stock identity.` | `0x00255b63` |
| exactly one bulk IN and one bulk OUT | `DUSS USB requires one bulk input and one bulk output` | `0x00255473` |
| same-direction pair is fatal | `DUSS USB endpoint direction is ambiguous` | `0x00255443` |
| not a bulk pair | `DUSS USB endpoints are not a supported bulk pair` | `0x0025540b` |
| re-verify the pinned interface | `Discovered DUSS function does not match the requested USB interface.` | `0x00256763` |

The vendor also refuses to continue when physical identity moves mid-flight:
`Physical USB identity, configuration or alternate changed during role discovery.`
(`0x00255a13`), `Physical USB target changed after command-role identity inquiry.`
(`0x00255a73`), `Selected command-role handle identity changed before admission.`
(`0x00255ba3`). `DeviceTarget` is therefore captured once and compared, never
re-derived per call.

## 3. Bulk channel (`g3-usb::bulk`, `g3-usb::transport`)

| Constant / rule | Value | Tag | Evidence |
|---|---|---|---|
| `BULK_STATUS_OK` | `0x00` | UNTESTED | concept SPECIFIED by `device returned bulk status ` (`0x0025665b`); the byte offset and accepted value are not |
| request must be non-empty and `<= MAX_BULK_FRAME` | - | DERIVED | `bulk payload exceeds maximum` `0x0025526b`, `short bulk frame` `0x0025528b`, `bulk frame length mismatch` `0x002552bb` |
| response read must be `>= 1` and `<= buffer` | - | DERIVED | same strings |
| request ids increment per exchange | - | UNTESTED | `g3 bulk response ID did not match` `0x00256633` proves id correlation exists; the echo layout is not recovered |
| `bulk.open` failure releases the claim | - | DERIVED | `managed USB bulk interface is busy` `0x00256703`, `Managed USB bulk interface was not found.` `0x002567f3` |

## 4. DUML framing (`g3-duml`)

Frame layout used:

```text
0x55 | (body_len << 2) | version | cmd_type | enc | seq:u16le | cmd_set | cmd_id | payload | crc8 | crc16:u16le
```

| Constant | Value | Tag | Evidence |
|---|---|---|---|
| `DUML_MAGIC` | `0x55` | PUBLIC | public DUML spec; the companion only proves the format is called "V1" |
| `DUML_VERSION_V1` | `0x00` | PUBLIC | public spec |
| `DUML_VERSION_MASK` | `0x03` | PUBLIC | public spec |
| `DUML_LENGTH_SHIFT` | `2` | PUBLIC | public spec |
| `DUML_V1_MAX_BODY` | `0x3f` | DERIVED | six-bit field; consistent with `DUML frame exceeds V1 length` (`0x00257f63`) |
| `DUML_V1_MIN_BODY` | `7` | DERIVED | header (8) + crc8 (1) - magic/len (2) |
| `DUML_V1_MAX_PAYLOAD` | `56` | DERIVED | `0x3f - 7` |
| `HEADER_LEN` / `TRAILER_LEN` | `8` / `3` | DERIVED | 8 header bytes, crc8 + crc16 |
| `DJI_CRC8_SEED` | `0x77` | PUBLIC | public spec |
| `DJI_CRC16_SEED` | `0x3692` | PUBLIC | public spec |
| `CMD_TYPE_RESPONSE_BIT` | `0x80` | PUBLIC | bit position not SPECIFIED from the binary |
| `ENC_ENCRYPTED_BIT` | `0x80` | PUBLIC | bit position not SPECIFIED from the binary |

What *is* SPECIFIED about the CRC: the CRC-8 is a reflected CRC with polynomial
`0x31` (reflected `0x8c`). Regenerating that table gives exactly
`00 5e bc e2 61 3f dd 83 ...`, which is the table DUML specifies. This is checked
in `g3-duml::crc::tests::crc8_table_matches_the_duml_table`. The *seed* is not
SPECIFIED and is a `FrameSpec` parameter, not a baked-in constant.

Dispatcher policy that is **not** implemented here (vendor strings only):
`DUML request is out of bounds.` (`0x00255c03`), `DUML dispatcher queue is full.`
(`0x00255c23`), `DUML operation timed out.` (`0x00255c43`), `DUML dispatcher is busy.`
(`0x002567ab`), `DUML request expired before it was written.` (`0x00255df3`).

## 5. DCS file transfer (`g3-dcs`)

### 5.1 Opcode tokens - SPECIFIED literals

| Token | Offset | Wire role |
|---|---|---|
| `vbx` | `0x002570c7` | UNTESTED |
| `vbb` | `0x00257a53` | UNTESTED |
| `vbc` | `0x00257a57` | UNTESTED |
| `vbi` | `0x00257a5b` | UNTESTED |
| `vbl` | `0x00257a5f` | UNTESTED |
| `vbm` | `0x00257a63` | UNTESTED |
| `vbs` | `0x00257a7b` | UNTESTED |
| `vbk` | `0x00257a7f` | UNTESTED |
| `vbr` | `0x00257cc3` | UNTESTED |

`DcsOpcode::role()` returns `Error::Unsupported` for every token rather than
guessing an assignment. Adjacent literals that suggest the surrounding protocol:
`.tar` (`0x002570bf`), `.once` (`0x00257177`), `all` (`0x0025795b`), `bci`
(`0x00257963`), `.json` (`0x00257967`), `.sh` (`0x00257a67`), `.txt` (`0x00257a6f`).

### 5.2 Bounds

| Constant | Value | Tag | Evidence |
|---|---|---|---|
| `MAX_ARCHIVE_SIZE` | 64 MiB | PROVISIONAL | `Bundle size is outside the DJI transfer limit.` `0x00256323` |
| `MIN_FRAGMENT_LEN` | 64 | PROVISIONAL | `DJI receiver negotiated unsafe file-transfer parameters.` `0x002563c3` |
| `MAX_FRAGMENT_LEN` | 1024 | PROVISIONAL | same |
| `MAX_FRAGMENT_COUNT` | 2048 | PROVISIONAL | `Stock sender exceeded the file fragment count.` `0x00258163` |
| `MAX_LOST_RANGES` | 64 | PROVISIONAL | `Invalid DJI lost-list ACK length.` `0x00257fbb` |
| `MAX_RETRANSMIT_PER_FRAGMENT` | 4 | PROVISIONAL | `DJI file-transfer fragment exceeded the retransmission limit.` `0x0025644b` |

### 5.3 State-machine rules

| Rule | Vendor error | Offset |
|---|---|---|
| fragment length is fixed for the whole transfer | `Stock sender changed the fragment length.` | `0x00258193` |
| a fragment may not arrive twice | `Stock sender changed an already received fragment.` | `0x0025609b` |
| ACK index must exist | `DJI receiver ACK exceeded the final fragment.` | `0x0025800b` |
| receiver may reject a fragment | `DJI receiver rejected a data fragment.` | `0x00257fe3` |
| no progress with nothing in flight is terminal | `DJI receiver made no progress and no fragments remain in flight.` | `0x00256493` |
| missing range must be inside the plan | `DJI receiver returned an invalid missing range.` | `0x0025803b` |
| finish requires every ACK | `DCS operation was not acknowledged; no replay attempted.` | `0x00257003` |
| unexpected status byte | `Unexpected DCS operation status.` | `0x00257043` |
| final digest must match | `DJI receiver rejected the final MD5.` | `0x002564db` |
| digest must exist before finish | `Bootstrap archive checksum unavailable.` | `0x0025712b` |

### 5.4 MD5

Plain MD5 of the whole archive, hex in lowercase. The alphabet is SPECIFIED
(`0123456789abcdef` at `0x002521eb`); the input convention is a FILL (see §8).
Implementation is validated against RFC 1321 vectors and the 10^6-byte vector in
`g3-dcs::md5::tests`.

### 5.5 Staging names and paths

| Constant | Value | Tag | Evidence |
|---|---|---|---|
| `STAGING_PREFIX` | `g3-upload-` | SPECIFIED | `0x002555d3`, also `0x00252073` |
| `PARTIAL_SUFFIX` | `.g3part` | SPECIFIED | `0x002555e3`, also `0x00252083` |
| `REMOTE_STAGING_DIR` | `/blackbox/upgrade/` | SPECIFIED | `0x0025719b` |
| basename alphabet | `a-z 0-9 _ . -` | SPECIFIED literal / INFERRED reuse | literal `abcdefghijklmnopqrstuvwxyz0123456789_.-` at `0x00256fab`; the vendor's basename policy error is `DJI upload basename violates the g3 staging policy.` `0x00255c63` |
| `MAX_BASENAME_LEN` | 64 | PROVISIONAL | same error |
| `MAX_PATH_LEN` | 255 | PROVISIONAL | `DCS path exceeds wire bound.` `0x00256ef3`, `DCS path exceeds bound.` `0x00256f13` |
| no `..`, no separator, no NUL, no trailing `.g3part` | - | DERIVED | a partial file is never a name to send; traversal is refused before any device call |

## 6. Vendor primitive names (`g3-dcs::primitives`) - SPECIFIED

One NUL-terminated run, `0x00209dee`..`0x00209eaa` (188 bytes):

```text
usb.bind usb.release bulk.open bulk.exchange bulk.close duml.send
stock.stage.begin stock.stage.commit stock.stage.abort stock.read
stock.discard stock.stage.small stock.bootstrap.launch stock.identity
```

The 188-byte total is asserted in
`g3-dcs::primitives::tests::concatenated_run_length_matches_the_binary`.

## 7. Not modelled at all

* Relay, pairing, discovery (`127.0.0.1:17843`), HTTPS: out of scope by design.
* Bootstrap injection, USTAR staging payload, `sys_perf` filename injection: out of
  scope; root is assumed.
* DUML command-set / command-id allowlists: not recovered, so `exec` refuses.
* Plugin signature or entitlement checks: not reproduced and not claimed.

## 8. Capture list - what a rooted Goggles 3 must provide

In the order that unblocks the most code:

1. **Enumeration** - device descriptor, DUSS function descriptor set, alternate
   settings, the identity string bytes, and the physical-parent serial. Closes
   `MAX_FUNCTION_CANDIDATES`, `MAX_ENDPOINTS_PER_FUNCTION`, `MAX_IDENTITY_LEN`.
2. **One `bulk.open` + one `bulk.exchange`** - the request/response envelope, the
   status byte offset, the request-id echo, and the largest accepted frame. Closes
   `BULK_STATUS_OK`, `MAX_BULK_FRAME`.
3. **One `duml.send` request and its response** - proves the CRC-8/CRC-16 seeds and
   spans, the response/encryption bit positions, and the approved command set.
4. **One stock upload** - names the role of each `vb?` token, the begin request
   fields (name, mode, total length, fragment length, fragment count, MD5), the
   fragment request, the finish exchange, and the lost-list byte layout. Closes
   `MAX_ARCHIVE_SIZE`, `MIN_FRAGMENT_LEN`, `MAX_FRAGMENT_LEN`,
   `MAX_FRAGMENT_COUNT`, `MAX_LOST_RANGES`, `MAX_RETRANSMIT_PER_FRAGMENT`, all
   `UNTESTED` opcode roles, and the MD5 input convention.
5. **One stock pull** - the status path allowlist
   (`Stock status path is outside the fixed recovery allowlist.`, `0x00255cf3`) and
   the status-file header, which carries the length this client must be told as
   `--length` today.
6. **One `exec`** - the single approved command and its framing
   (`Core evidence route packet is not the approved command.`, `0x00256883`;
   `... is not hex.`, `0x0025685b`; `... has an invalid length.`, `0x00256823`).
