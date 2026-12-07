# Lane 05 — USB / libusb / DUSS layer

**Analysed file:** `findings/bin/embedded-runtime.exe` (the real app, carved from the
launcher at `0x50553`; sha256 `484c3935…a89774`)
**Status:** SPECIFIED from PE import table. Recovered by the parent after the worker failed
with a provider streaming error.

---

## 1. Transport stack — three layers, all SPECIFIED

```
libusb-win32 0.1.x   usb_*        userspace USB API (bundled libusb0.dll)
   ↳ SetupAPI        SetupDi*      device enumeration + driver health
   ↳ ntdll native    Nt*File       IOCP-based async file I/O
ws2_32               WSA*          relay HTTPS + loopback discovery listener
crypt32              Cert*         bundled-root chain verification
```

### 1.1 It is libusb-win32 0.1.x, NOT libusb-1.0

Imports from `libusb0.dll` (all 13, verbatim):

```
usb_init  usb_find_busses  usb_find_devices  usb_get_busses
usb_open  usb_close  usb_strerror
usb_claim_interface  usb_release_interface
usb_bulk_write  usb_bulk_read  usb_control_msg
usb_get_string_simple
```

This is the **old** libusb-0.1 API shape: global bus/device lists
(`usb_find_busses()` then `usb_get_busses()` → linked list walk), not the libusb-1.0
`libusb_get_device_list(ctx, &list)` handle model.

**Consequence for a replacement:** `rusb` (libusb-1.0) has a different device model but
speaks the same USB protocol underneath, so it can be used *provided* the device is bound
to WinUSB/libusbK rather than the libusb-win32 filter driver. See §4.

### 1.2 Device enumeration and driver health — `SETUPAPI.dll`

```
SetupDiGetClassDevsW            enumerate device interfaces for a class GUID
SetupDiEnumDeviceInfo           walk the device info set
SetupDiGetDeviceInstanceIdW     stable instance id (the "physical target" identity)
SetupDiGetDeviceRegistryPropertyW   read properties (driver, location, serial)
SetupDiDestroyDeviceInfoList    teardown
CM_Get_DevNode_Status           is the driver installed and healthy?
```

`CM_Get_DevNode_Status` is the important one — it is how the app distinguishes
`driver_missing` / `driver_problem` (both strings present in `.rdata`) from
`interface_missing` / `not_responding` / `multiple`. It checks that the libusb-win32
filter driver is actually bound before attempting any I/O.

### 1.3 Service enumeration — `ADVAPI32.dll`

```
OpenSCManagerW  EnumServicesStatusExW  CloseServiceHandle  RegGetValueW  SystemFunction036
```

`EnumServicesStatusExW` over `SC_MANAGER_ENUMERATE_SERVICE` is almost certainly the
DJI Assistant / DJI driver service probe — the Quick-start text tells the user to install
DJI Assistant 2 and then **close it**, because two things claim the same USB device.
`SystemFunction036` is `RtlGenRandom` (secure randomness for the discovery nonce).

### 1.4 Async I/O — `ntdll.dll` + IOCP

```
NtCreateFile  NtReadFile  NtWriteFile  NtCancelIoFileEx  NtDeviceIoControlFile
CreateIoCompletionPort  GetQueuedCompletionStatusEx  SetFileCompletionNotificationModes
CancelIoEx  GetFinalPathNameByHandleW  SetFileCompletionNotificationModes
```

The app does **not** use `ReadFile`/`WriteFile` for device traffic — it uses the native
NT calls with an I/O completion port. `SetFileCompletionNotificationModes` (with
`FILE_SKIP_COMPLETION_PORT_ON_SUCCESS`) + `GetQueuedCompletionStatusEx` (batched
dequeue) is the standard high-throughput Rust `mio`/`tokio`-on-Windows shape.

**Consequence:** bulk transfers are pipelined, not sequential. A replacement must not
assume one-in-flight.

### 1.5 Network — `ws2_32.dll`

```
WSAStartup  WSASocketW  connect  send  recv  WSASend  shutdown  closesocket
bind  listen  accept  getpeername  getsockname  setsockopt  getsockopt  WSAIoctl
getaddrinfo  freeaddrinfo
```

`bind`/`listen`/`accept` = the loopback discovery listener (`127.0.0.1:17843`).
`getaddrinfo` + `connect` = the relay.

### 1.6 TLS roots — `crypt32.dll`

```
CertOpenStore  CertAddEncodedCertificateToStore  CertGetCertificateChain
CertCreateCertificateChainEngine  CertVerifyCertificateChainPolicy
CertFreeCertificateChain  CertFreeCertificateChainEngine  CertCloseStore
```

The bundled Mozilla root set is inserted into an **in-memory cert store** and the chain is
verified against *that*, not the OS store. This confirms the earlier finding: OS-level
MITM (mitmproxy/Fiddler/`certutil -addstore`) cannot work, and a publicly-trusted cert on
a domain you control can.

---

## 2. DUSS interface model — from strings

```
unsupported managed USB interface
managed USB bulk interface is busy            (0x00256703 / 0x002567CB)
managed USB bulk interface was not found      (0x0025672B / 0x002567F3)
Discovered DUSS function does not match the requested USB interface.
USB target serial is invalid.
USB target pin is invalid or conflicts with the opened target.
```

"DUSS function" = a DJI multi-function USB composite where several functions (bulk
command channel, file channel, etc.) live on one device. The app:

1. enumerates candidates,
2. reads the production serial via `usb_get_string_simple` on a string descriptor,
3. picks the interface whose function matches the requested one,
4. claims it (`usb_claim_interface`), and
5. refuses if the "target pin" conflicts — i.e. it will not open a second interface on a
   device already opened with a different intended target.

## 3. Anti-swap protections — mirror these

```
Stock USB is busy or unavailable.          0x0025691B
Stock USB identity did not settle.         0x00256943
Stock identity read deadline reached.      0x0025696B
Physical USB target changed.               0x00257973  (marker: 0x0025796C = 2 bytes before)
Production serial inquiry failed.          0x00257993
Production serial changed.                 0x002579BB
Physical USB target changed after stock identity read.  0x00257E33
Active flight changed before preparation.  0x00257D0B
Active flight changed before dispatch.     0x00257D3B
```

The pattern is **re-read the identity before every destructive step**. Identity = physical
instance id + production serial; liveness = the "flight" index from
`/blackbox/system/sys_perf/emmc_index`. A replacement should do the same: re-assert
device identity immediately before `stage.commit`, and abort on any change rather than
retrying.

---

## 4. What a replacement should use — decision

| Component | Vendor uses | Replacement should use | Why |
|---|---|---|---|
| USB API | libusb-win32 0.1.x (`usb_*`) | `rusb` 0.9 (libusb-1.0) | maintained; same USB underneath |
| Driver binding | libusb-win32 filter driver | WinUSB via `zadig`, or keep libusb-win32 | `%FILL%` — must match what the goggles already presents to |
| Async model | IOCP + `Nt*File` | `tokio` + `rusb` blocking calls on a worker thread | simpler; bulk throughput is not the bottleneck for file push |
| TLS | `crypt32` + bundled roots | not needed | the replacement has no relay |
| Discovery listener | `ws2_32` listen on 17843 | not needed | the replacement has no website |
| Hash | `BCryptOpenAlgorithmProvider` (SHA-256) | `sha2` crate | — |
| Random | `BCryptGenRandom` / `SystemFunction036` | `getrandom` crate | — |

**Verdict:** a replacement needs **libusb only**. No crypt32, no ws2_32, no SetupAPI
scripting beyond driver installation — and `CM_Get_DevNode_Status` is still worth
reproducing as a preflight check so it fails with "driver not bound" instead of a
cryptic bulk-write timeout.

---

## 5. `// FILL:` items — need a real device

- `%FILL%` VID/PID and interface number/alternate setting for Goggles 3. Not recoverable
  from `.rdata` by any route tried (no `USB\VID_` string, no GUID adjacent to the device
  matcher). Capture with `usbipd list` or Zadig, or `Get-PnpDevice`.
- `%FILL%` endpoint addresses for bulk in/out and max packet size.
- `%FILL%` which interface carries DCS file transfer vs DUML command traffic.
- `%FILL%` whether the goggles require the libusb-win32 **filter** driver (vendor path)
  or accept plain WinUSB (cleaner, and what `rusb` prefers).

## 6. Reproduction

```bash
python -c "
import pefile
pe = pefile.PE('findings/bin/embedded-runtime.exe', fast_load=True)
pe.parse_data_directories()
for e in pe.DIRECTORY_ENTRY_IMPORT:
    print(e.dll.decode(), [i.name.decode() for i in e.imports if i.name])
"
```
