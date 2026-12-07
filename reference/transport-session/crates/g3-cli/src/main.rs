//! `g3ctl` - a self-contained client for a rooted DJI Goggles 3.
//!
//! Subcommands:
//!
//! * `devices` - enumerate DUSS candidates and report what the target gate sees.
//! * `doctor` - print the protocol constants, their provenance, and every value
//!   this build still has to capture from hardware.
//! * `push <local> [remote-name]` - stage an archive on the device.
//! * `pull <remote-path> <local> --length <bytes>` - read a file back.
//! * `exec <command...>` - ask the device to run a command.
//!
//! `--dry-run` on `push`/`pull` does everything that does not need the device:
//! size bound, fragment plan, MD5, staging-name and path policy.
//!
//! Everything that needs a wire format this repository has not captured yet
//! returns a typed error naming the gap. Nothing here writes a partial file or
//! sends a speculative frame.

#![forbid(unsafe_code)]

use std::env;
use std::fmt;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Once;

use g3_dcs::{
    FragmentPlan, StagingName, DEVICE_MAX_CHUNK_SIZE, MAX_ARCHIVE_SIZE, MAX_FRAGMENT_LEN,
    MAX_PATH_LEN, STAGING_MAX_SIZE, STAGING_MIN_SIZE,
};
use g3_usb::{
    validate_timeout, UsbBus, DEFAULT_BULK_TIMEOUT_MS, DJI_VENDOR_ID, DUSS_IDENTITY_PREFIX,
    DUSS_INTERFACE_CLASS, DUSS_INTERFACE_PROTOCOL, DUSS_INTERFACE_SUBCLASS, GOGGLES_3_PRODUCT_ID,
    MAX_BULK_FRAME, MAX_BULK_TIMEOUT_MS, MIN_BULK_TIMEOUT_MS,
};

/// Exit code for a usage error.
const EXIT_USAGE: u8 = 2;

/// Exit code for an operational failure.
const EXIT_FAILURE: u8 = 1;

const USAGE: &str = "\
g3ctl <command> [options]

commands:
  --version                            version and third-party attribution
  toolya-plan [--include-fallback-scan] print pinned enable plan; no USB access
  devices                              enumerate DUSS candidates
  doctor                               print protocol constants and open gaps
  push <local> [remote-name]           stage a local archive on the device
  pull <remote-path> <local> --length <bytes>
                                       read a file back from the device
  exec <command...>                    run a command on the device

options:
  --dry-run                            push/pull: stop before touching USB
  --timeout-ms <ms>                    bulk timeout, 50..=5000
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("g3ctl: {error}");
            if let CliError::Usage(_) = error {
                eprintln!("\n{USAGE}");
            }
            ExitCode::from(error.exit_code())
        }
    }
}

/// Parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    Version,
    ToolyaPlan {
        include_fallback_scan: bool,
    },
    Devices,
    Doctor,
    Push {
        local: String,
        remote_name: Option<String>,
        dry_run: bool,
        timeout_ms: u32,
    },
    Pull {
        remote_path: String,
        local: String,
        length: usize,
        dry_run: bool,
        timeout_ms: u32,
    },
    Exec {
        command: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Options {
    dry_run: bool,
    timeout_ms: u32,
    length: Option<usize>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            dry_run: false,
            timeout_ms: DEFAULT_BULK_TIMEOUT_MS,
            length: None,
        }
    }
}

/// A CLI failure.
#[derive(Debug, PartialEq, Eq)]
enum CliError {
    Usage(String),
    Usb(g3_usb::Error),
    Dcs(g3_dcs::Error),
    Duml(g3_duml::Error),
    Io(String),
}

impl CliError {
    const fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) => EXIT_USAGE,
            _ => EXIT_FAILURE,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(text) => write!(f, "{text}"),
            Self::Usb(error) => write!(f, "{error}"),
            Self::Dcs(error) => write!(f, "{error}"),
            Self::Duml(error) => write!(f, "{error}"),
            Self::Io(text) => write!(f, "{text}"),
        }
    }
}

impl std::error::Error for CliError {}

impl From<g3_usb::Error> for CliError {
    fn from(error: g3_usb::Error) -> Self {
        Self::Usb(error)
    }
}

impl From<g3_dcs::Error> for CliError {
    fn from(error: g3_dcs::Error) -> Self {
        Self::Dcs(error)
    }
}

impl From<g3_duml::Error> for CliError {
    fn from(error: g3_duml::Error) -> Self {
        Self::Duml(error)
    }
}

fn run(args: &[String]) -> Result<(), CliError> {
    match parse(args)? {
        Command::Version => {
            println!("g3ctl {}", env!("CARGO_PKG_VERSION"));
            println!("{}", g3_root_toolya::ATTRIBUTION);
            println!(
                "Copyright (c) 2026 grom-labs; AGPL-3.0-or-later with NOTICE attribution term."
            );
            println!(
                "Toolya source revision: {}",
                g3_root_toolya::UPSTREAM_COMMIT
            );
            println!(
                "No warranty; license and attribution: vendor/toolya-core/LICENSE and NOTICE."
            );
            Ok(())
        }
        Command::ToolyaPlan {
            include_fallback_scan,
        } => {
            let plan = g3_root_toolya::enable_plan(include_fallback_scan);
            println!("{}", g3_root_toolya::ATTRIBUTION);
            println!("source     {}", g3_root_toolya::UPSTREAM_COMMIT);
            println!(
                "plan only  no USB access; enable results require independent session verification"
            );
            for (i, packet) in plan.handshake.iter().enumerate() {
                println!("handshake {i:02} {}", to_hex(packet));
            }
            println!("primary    {}", to_hex(&plan.enable));
            for packet in &plan.candidates {
                println!("fallback   {}", to_hex(packet));
            }
            Ok(())
        }
        Command::Devices => devices(),
        Command::Doctor => doctor(),
        Command::Push {
            local,
            remote_name,
            dry_run,
            timeout_ms,
        } => push(&local, remote_name.as_deref(), dry_run, timeout_ms),
        Command::Pull {
            remote_path,
            local,
            length,
            dry_run,
            timeout_ms,
        } => pull(&remote_path, &local, length, dry_run, timeout_ms),
        Command::Exec { command } => exec(&command),
    }
}

fn parse(args: &[String]) -> Result<Command, CliError> {
    let (name, rest) = args
        .split_first()
        .ok_or_else(|| CliError::Usage("missing subcommand".to_owned()))?;

    match name.as_str() {
        "--version" => {
            reject_positionals(rest, "--version")?;
            Ok(Command::Version)
        }
        "toolya-plan" => match rest {
            [] => Ok(Command::ToolyaPlan {
                include_fallback_scan: false,
            }),
            [flag] if flag == "--include-fallback-scan" => Ok(Command::ToolyaPlan {
                include_fallback_scan: true,
            }),
            _ => Err(CliError::Usage(
                "toolya-plan takes only --include-fallback-scan".into(),
            )),
        },
        "devices" => {
            reject_positionals(rest, "devices")?;
            Ok(Command::Devices)
        }
        "doctor" => {
            reject_positionals(rest, "doctor")?;
            Ok(Command::Doctor)
        }
        "push" => {
            let (options, positional) = parse_options(rest, false)?;
            let (local, remote_name) = match positional.as_slice() {
                [local] => (local.clone(), None),
                [local, remote] => (local.clone(), Some(remote.clone())),
                _ => {
                    return Err(CliError::Usage(
                        "push takes <local> and an optional remote name".to_owned(),
                    ))
                }
            };
            validate_timeout(options.timeout_ms)?;
            Ok(Command::Push {
                local,
                remote_name,
                dry_run: options.dry_run,
                timeout_ms: options.timeout_ms,
            })
        }
        "pull" => {
            let (options, positional) = parse_options(rest, true)?;
            let (remote_path, local) = match positional.as_slice() {
                [remote, local] => (remote.clone(), local.clone()),
                _ => {
                    return Err(CliError::Usage(
                        "pull takes <remote-path> <local>".to_owned(),
                    ))
                }
            };
            validate_timeout(options.timeout_ms)?;
            let length = options
                .length
                .ok_or_else(|| CliError::Usage("pull requires --length <bytes>".to_owned()))?;
            Ok(Command::Pull {
                remote_path,
                local,
                length,
                dry_run: options.dry_run,
                timeout_ms: options.timeout_ms,
            })
        }
        "exec" => {
            if rest.is_empty() {
                return Err(CliError::Usage("exec requires a command".to_owned()));
            }
            if rest.iter().any(|arg| arg == "--dry-run") {
                return Err(CliError::Usage(
                    "exec has no dry run: the command allowlist is not recovered".to_owned(),
                ));
            }
            Ok(Command::Exec {
                command: rest.to_vec(),
            })
        }
        other => Err(CliError::Usage(format!("unknown subcommand {other:?}"))),
    }
}

fn reject_positionals(rest: &[String], name: &str) -> Result<(), CliError> {
    if rest.is_empty() {
        Ok(())
    } else {
        Err(CliError::Usage(format!("{name} takes no arguments")))
    }
}

fn parse_options(rest: &[String], allow_length: bool) -> Result<(Options, Vec<String>), CliError> {
    let mut options = Options::default();
    let mut positional = Vec::new();
    let mut index = 0;

    while index < rest.len() {
        let arg = &rest[index];
        match arg.as_str() {
            "--dry-run" => options.dry_run = true,
            "--timeout-ms" => {
                index += 1;
                let value = rest
                    .get(index)
                    .ok_or_else(|| CliError::Usage("--timeout-ms needs a value".to_owned()))?;
                options.timeout_ms = value.parse().map_err(|_| {
                    CliError::Usage(format!("--timeout-ms is not a number: {value:?}"))
                })?;
            }
            "--length" if allow_length => {
                index += 1;
                let value = rest
                    .get(index)
                    .ok_or_else(|| CliError::Usage("--length needs a value".to_owned()))?;
                options.length = Some(value.parse().map_err(|_| {
                    CliError::Usage(format!("--length is not a number: {value:?}"))
                })?);
            }
            other if other.starts_with("--") => {
                return Err(CliError::Usage(format!("unknown flag {other:?}")))
            }
            other => positional.push(other.to_owned()),
        }
        index += 1;
    }

    Ok((options, positional))
}

/// Enumerate DUSS candidates through the transport seam.
fn devices() -> Result<(), CliError> {
    let mut bus = g3_usb::Unavailable;
    let found = bus.enumerate()?;
    if found.is_empty() {
        return Err(CliError::Usb(g3_usb::Error::TargetNotFound));
    }
    for info in found {
        let function = info.function();
        println!(
            "interface {} alt {} class 0x{:02x} subclass 0x{:02x} protocol 0x{:02x} identity {:?} serial {:?}",
            function.interface_number(),
            function.alternate_setting(),
            function.class(),
            function.subclass(),
            function.protocol(),
            function.identity(),
            info.serial(),
        );
    }
    Ok(())
}

/// Print the constants, their provenance and the gaps. Always succeeds.
fn doctor() -> Result<(), CliError> {
    println!("g3ctl doctor");
    println!(
        "  target        VID 0x{DJI_VENDOR_ID:04x} PID 0x{GOGGLES_3_PRODUCT_ID:04x} (Goggles 3)"
    );
    println!(
        "  duss function class 0x{DUSS_INTERFACE_CLASS:02x} subclass 0x{DUSS_INTERFACE_SUBCLASS:02x} protocol 0x{DUSS_INTERFACE_PROTOCOL:02x}"
    );
    println!("  identity      requires prefix {DUSS_IDENTITY_PREFIX:?}");
    println!(
        "  bulk          frame <= {MAX_BULK_FRAME} bytes, timeout {MIN_BULK_TIMEOUT_MS}..={MAX_BULK_TIMEOUT_MS} ms"
    );
    println!(
        "  duml          magic 0x{:02x}, V1 payload <= {} bytes",
        g3_duml::DUML_MAGIC,
        g3_duml::DUML_V1_MAX_PAYLOAD
    );
    println!(
        "  crc           CONFIRMED={} (poly 0x{:02x}/0x{:04x}, seeds 0x{:02x}/0x{:04x}) PROVEN",
        g3_duml::CRC_CONFIRMED,
        g3_duml::CRC8_POLY,
        g3_duml::CRC16_POLY,
        g3_duml::CRC8_SEED,
        g3_duml::CRC16_SEED
    );
    if !g3_duml::HEADER_FIELDS_CONFIRMED {
        println!(
            "                NOTE: DUML header bytes 7/8 and the payload pair-swap are UNCONFIRMED; one capture settles both"
        );
    }
    println!(
        "  dcs           archive <= {MAX_ARCHIVE_SIZE} bytes, fragment <= {MAX_FRAGMENT_LEN} bytes, fragments <= {}",
        g3_dcs::MAX_FRAGMENT_COUNT
    );
    println!(
        "  staging       directory {:?}",
        g3_dcs::REMOTE_STAGING_DIR
    );
    println!(
        "  staging bound size {STAGING_MIN_SIZE}..={STAGING_MAX_SIZE} bytes, chunk <= {DEVICE_MAX_CHUNK_SIZE} bytes (PROVEN)"
    );
    println!("  path bound    {MAX_PATH_LEN} bytes");
    duml_self_test()?;

    println!("\nbackend:");
    let mut bus = g3_usb::Unavailable;
    match bus.enumerate() {
        Ok(found) => println!("  enumerate ok, {} candidate(s)", found.len()),
        Err(error) => println!("  enumerate unavailable: {error}"),
    }

    println!("\nvendor primitives (0x00209dee):");
    let primitives: Vec<&str> = g3_dcs::Primitive::ALL
        .iter()
        .map(|primitive| primitive.as_str())
        .collect();
    println!("  {}", primitives.join(" "));

    println!("\nopen gaps (see PROTOCOL.md for the full FILL list):");
    println!("  - libusb0 binding: usb.bind / usb.release / bulk.open / bulk.exchange");
    println!("  - DUSS identity string readout and the physical-parent serial");
    println!("  - DUML CRC seeds, response/encryption bit positions, command allowlist");
    println!("  - DCS vb? token roles, fragment and status encodings, lost-list bytes");
    println!("  - on-device exec allowlist (the vendor names one approved command)");
    Ok(())
}

/// Encode and decode one frame, so `doctor` proves the framing layer runs.
fn duml_self_test() -> Result<(), CliError> {
    let spec = g3_duml::FrameSpec::VERIFIED_V1;
    let frame = g3_duml::Frame::request(
        0,
        g3_duml::CommandSet::new(0x00),
        g3_duml::CommandId::new(0x00),
        vec![0x01],
    );
    let bytes = frame.encode(&spec)?;
    let decoded = g3_duml::Frame::decode(&bytes, &spec)?;
    if decoded != frame {
        return Err(CliError::Duml(g3_duml::Error::Unsupported {
            what: "DUML frame round-trip mismatch",
        }));
    }
    println!(
        "  self-test     a {} byte DUML frame round-trips",
        bytes.len()
    );
    Ok(())
}

/// Stage a local archive.
fn push(
    local: &str,
    remote_name: Option<&str>,
    dry_run: bool,
    timeout_ms: u32,
) -> Result<(), CliError> {
    let data = read_bounded(Path::new(local), MAX_ARCHIVE_SIZE)?;
    let digest = g3_dcs::md5(&data);
    let plan = FragmentPlan::new(data.len(), MAX_FRAGMENT_LEN)?;

    let name = match remote_name {
        Some(name) => StagingName::new(name)?,
        None => {
            let stem = Path::new(local)
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| CliError::Usage(format!("no usable basename in {local:?}")))?;
            StagingName::from_identifier(stem)?
        }
    };

    println!("local      {local} ({} bytes)", data.len());
    println!("digest     {}", g3_dcs::hex(&digest));
    println!(
        "plan       {} fragment(s) of {} bytes",
        plan.fragment_count(),
        plan.fragment_len()
    );
    println!("remote     {}", name.remote_path()?);
    println!("partial    {}", name.partial_name());

    if dry_run {
        println!("dry run    plan only; no USB access");
        println!("\nrequest sequence (PROVEN stock.stage.* schema, 02-protocols/transport-primitives.md):");
        for line in stage_request_sequence(&name, &data) {
            println!("{line}");
        }
        return Ok(());
    }

    validate_timeout(timeout_ms)?;
    // FILL: the `vbx` begin request, the fragment request and the closing
    // MD5 exchange are not encoded yet. Refusing here keeps the device
    // untouched; there is no partial write to roll back.
    Err(CliError::Dcs(g3_dcs::Error::Unsupported {
        what: "DCS begin/fragment/finish wire encoding: capture one upload from a rooted Goggles 3",
    }))
}

/// Read a file back from the device.
fn pull(
    remote_path: &str,
    local: &str,
    length: usize,
    dry_run: bool,
    timeout_ms: u32,
) -> Result<(), CliError> {
    check_remote_path(remote_path)?;
    let plan = FragmentPlan::new(length, MAX_FRAGMENT_LEN)?;
    println!("remote     {remote_path}");
    println!("local      {local}");
    println!(
        "plan       {} fragment(s) of {} bytes",
        plan.fragment_count(),
        plan.fragment_len()
    );

    if dry_run {
        println!("dry run    plan only; no USB access");
        return Ok(());
    }

    validate_timeout(timeout_ms)?;
    // FILL: the stock status read needs a fixed allowlist path plus the DCS
    // read request and its status file header. Neither is recovered yet.
    Err(CliError::Dcs(g3_dcs::Error::Unsupported {
        what: "DCS read request / stock status file encoding: capture one pull from a rooted Goggles 3",
    }))
}

/// Run a command on the device.
fn exec(command: &[String]) -> Result<(), CliError> {
    println!("command    {command:?}");
    // `exec` is the DUML (`duml.send`) transmit surface, so warn here about the
    // residual frame unknowns (header bytes 7/8, payload pair-swap).
    warn_frame_unconfirmed_once();
    // The vendor allows exactly one command on its return channel
    // (`Core evidence route packet is not the approved command.`, 0x00256883).
    // Until that allowlist is captured, nothing is sent.
    Err(CliError::Dcs(g3_dcs::Error::Unsupported {
        what: "on-device command allowlist: capture the approved command and its framing",
    }))
}

/// Warn once, loudly, about the residual DUML frame unknowns at the transmit
/// surface.
///
/// The CRC poly/seeds/spans are PROVEN from the binary. What is not yet
/// confirmed is the meaning of header bytes 7/8 and whether the payload
/// pair-swap is unconditional; a wrong value there can make the device drop
/// frames with no error and no timeout, the least debuggable failure mode
/// against hardware. Not in `crc.rs` — at the point of use, on first contact.
fn warn_frame_unconfirmed_once() {
    static WARNED: Once = Once::new();
    if !g3_duml::HEADER_FIELDS_CONFIRMED {
        WARNED.call_once(|| {
            eprintln!(
                "g3ctl: WARNING: DUML header bytes 7/8 and the payload pair-swap are unconfirmed; if wrong, the device may silently drop frames — run `g3ctl doctor`."
            );
        });
    }
}

/// The exact JSON request sequence a `push` would send, as a byte-level diff
/// target before any hardware exists.
///
/// Envelope `{ "command", "request" }` and every field name and bound are
/// PROVEN (`02-protocols/transport-primitives.md`, from `sub_14012CF90`). This
/// emits the `stock.stage.begin` → `stock.stage.chunk`* → `stock.stage.commit`
/// sequence chunked at the device-advertised `max_chunk_size`; it does not
/// touch the held DCS fragment engine. When the wet path lands, it serialises
/// these same requests instead of printing them — a flag flip, not a rewrite.
///
/// UNCERTAIN: the vendor also exposes `stock.stage.small` (one-shot) and may
/// prefer it for single-message payloads; the size threshold for that choice is
/// not recovered, so this always emits the general chunked sequence.
fn stage_request_sequence(name: &StagingName, data: &[u8]) -> Vec<String> {
    let path = name.as_str();
    let size = data.len();
    let chunk = DEVICE_MAX_CHUNK_SIZE as usize;
    let mut out = Vec::new();
    out.push(format!(
        "{{\"command\":\"stock.stage.begin\",\"request\":{{\"name\":\"{path}\",\"size\":{size}}}}}"
    ));
    let mut offset = 0usize;
    while offset < size {
        let end = (offset + chunk).min(size);
        out.push(format!(
            "{{\"command\":\"stock.stage.chunk\",\"request\":{{\"offset\":{offset},\"hex\":\"{}\"}}}}",
            to_hex(&data[offset..end])
        ));
        offset = end;
    }
    out.push(format!(
        "{{\"command\":\"stock.stage.commit\",\"request\":{{\"size\":{size}}}}}"
    ));
    out
}

/// Lowercase hex, for chunk payloads in the dry-run request sequence.
fn to_hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        text.push(char::from_digit(u32::from(byte >> 4), 16).expect("nibble is < 16"));
        text.push(char::from_digit(u32::from(byte & 0x0f), 16).expect("nibble is < 16"));
    }
    text
}

/// Validate a remote path before it is used for anything.
fn check_remote_path(path: &str) -> Result<(), CliError> {
    if path.len() > MAX_PATH_LEN {
        return Err(CliError::Dcs(g3_dcs::Error::PathTooLong {
            len: path.len(),
            max: MAX_PATH_LEN,
        }));
    }
    let valid = path.starts_with('/')
        && !path.contains("..")
        && !path.contains('\0')
        && !path.contains('\\')
        && path.len() > 1;
    if !valid {
        return Err(CliError::Dcs(g3_dcs::Error::StagingNameRejected));
    }
    Ok(())
}

/// Read at most `limit` bytes, failing instead of truncating.
fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, CliError> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) => return Err(CliError::Io(format!("{}: {error}", path.display()))),
    };
    let mut data = Vec::new();
    let read = file
        .take(limit as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|error| CliError::Io(format!("{}: {error}", path.display())))?;
    if read > limit {
        return Err(CliError::Dcs(g3_dcs::Error::ArchiveTooLarge {
            len: read,
            max: limit,
        }));
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn parses_devices_and_doctor() {
        assert_eq!(parse(&args(&["devices"])), Ok(Command::Devices));
        assert_eq!(parse(&args(&["doctor"])), Ok(Command::Doctor));
        assert!(matches!(
            parse(&args(&["devices", "extra"])),
            Err(CliError::Usage(_))
        ));
    }

    #[test]
    fn parses_push_with_and_without_a_remote_name() {
        assert_eq!(
            parse(&args(&["push", "plugin.tar"])),
            Ok(Command::Push {
                local: "plugin.tar".to_owned(),
                remote_name: None,
                dry_run: false,
                timeout_ms: DEFAULT_BULK_TIMEOUT_MS,
            })
        );
        assert_eq!(
            parse(&args(&[
                "push",
                "plugin.tar",
                "g3-upload-core.tar",
                "--dry-run"
            ])),
            Ok(Command::Push {
                local: "plugin.tar".to_owned(),
                remote_name: Some("g3-upload-core.tar".to_owned()),
                dry_run: true,
                timeout_ms: DEFAULT_BULK_TIMEOUT_MS,
            })
        );
    }

    #[test]
    fn parses_pull_and_requires_a_length() {
        let missing = parse(&args(&["pull", "/blackbox/x", "x.bin"]));
        assert!(matches!(missing, Err(CliError::Usage(_))));

        assert_eq!(
            parse(&args(&["pull", "/blackbox/x", "x.bin", "--length", "2048"])),
            Ok(Command::Pull {
                remote_path: "/blackbox/x".to_owned(),
                local: "x.bin".to_owned(),
                length: 2048,
                dry_run: false,
                timeout_ms: DEFAULT_BULK_TIMEOUT_MS,
            })
        );
    }

    #[test]
    fn rejects_unknown_flags_and_bad_timeouts() {
        assert!(matches!(
            parse(&args(&["push", "a", "--force"])),
            Err(CliError::Usage(_))
        ));
        assert!(matches!(
            parse(&args(&["push", "a", "--timeout-ms", "0"])),
            Err(CliError::Usb(g3_usb::Error::InvalidTimeout { .. }))
        ));
        assert!(matches!(
            parse(&args(&["push", "a", "--timeout-ms", "6000"])),
            Err(CliError::Usb(g3_usb::Error::InvalidTimeout { .. }))
        ));
    }

    #[test]
    fn length_flag_is_only_accepted_where_it_is_meaningful() {
        assert!(matches!(
            parse(&args(&["push", "a", "--length", "10"])),
            Err(CliError::Usage(_))
        ));
    }

    #[test]
    fn exec_requires_a_command() {
        assert!(matches!(parse(&args(&["exec"])), Err(CliError::Usage(_))));
        assert_eq!(
            parse(&args(&["exec", "id"])),
            Ok(Command::Exec {
                command: args(&["id"])
            })
        );
    }

    #[test]
    fn remote_paths_are_bounded_and_relative_to_the_root() {
        assert!(check_remote_path("/blackbox/upgrade/x").is_ok());
        for bad in [
            "blackbox/x",
            "/blackbox/../etc/passwd",
            "/blackbox\\x",
            "/",
            "",
        ] {
            assert!(
                matches!(
                    check_remote_path(bad),
                    Err(CliError::Dcs(g3_dcs::Error::StagingNameRejected))
                ),
                "accepted {bad:?}"
            );
        }
        let long = format!("/{}", "a".repeat(MAX_PATH_LEN));
        assert!(matches!(
            check_remote_path(&long),
            Err(CliError::Dcs(g3_dcs::Error::PathTooLong { .. }))
        ));
    }

    #[test]
    fn remote_staging_names_must_follow_the_policy() {
        let bad = StagingName::new("core.tar");
        assert!(matches!(bad, Err(g3_dcs::Error::StagingNameRejected)));
    }

    #[test]
    fn dry_run_push_and_pull_succeed_without_a_device() {
        let dir = env::temp_dir();
        let local = dir.join("g3ctl-cli-test-archive.bin");
        fs::write(&local, vec![7u8; 4096]).expect("temp file is writable");
        let local = local.to_string_lossy().into_owned();

        assert!(run(&args(&["push", local.as_str(), "--dry-run"])).is_ok());
        assert!(run(&args(&[
            "pull",
            "/blackbox/system/sys_perf/emmc_index",
            "out.bin",
            "--length",
            "16",
            "--dry-run"
        ]))
        .is_ok());

        assert!(matches!(
            run(&args(&["push", local.as_str()])),
            Err(CliError::Dcs(g3_dcs::Error::Unsupported { .. }))
        ));
        assert!(matches!(
            run(&args(&["exec", "id"])),
            Err(CliError::Dcs(g3_dcs::Error::Unsupported { .. }))
        ));
        assert!(matches!(
            run(&args(&["devices"])),
            Err(CliError::Usb(g3_usb::Error::Unsupported { .. }))
        ));
    }

    #[test]
    fn doctor_reports_gaps_and_runs_the_frame_self_test() {
        assert!(run(&args(&["doctor"])).is_ok());
    }

    #[test]
    fn stage_request_sequence_matches_the_proven_schema() {
        let name = StagingName::new("g3-upload-core.tar").expect("name conforms");
        let seq = stage_request_sequence(&name, &[0xde, 0xad, 0xbe, 0xef]);
        assert_eq!(
            seq,
            vec![
                "{\"command\":\"stock.stage.begin\",\"request\":{\"name\":\"g3-upload-core.tar\",\"size\":4}}",
                "{\"command\":\"stock.stage.chunk\",\"request\":{\"offset\":0,\"hex\":\"deadbeef\"}}",
                "{\"command\":\"stock.stage.commit\",\"request\":{\"size\":4}}",
            ]
        );
    }

    #[test]
    fn stage_request_sequence_chunks_at_the_device_max() {
        let name = StagingName::new("g3-upload-core.bin").expect("name conforms");
        let big = vec![0u8; DEVICE_MAX_CHUNK_SIZE as usize + 1];
        let seq = stage_request_sequence(&name, &big);
        // begin + two chunks (max_chunk, then 1 byte) + commit
        assert_eq!(seq.len(), 4);
        assert!(seq[1].starts_with("{\"command\":\"stock.stage.chunk\",\"request\":{\"offset\":0,"));
        assert!(seq[2].contains(&format!("\"offset\":{},", DEVICE_MAX_CHUNK_SIZE)));
    }

    #[test]
    fn to_hex_is_lowercase_and_fixed_width() {
        assert_eq!(to_hex(&[0x00, 0x0f, 0xa0, 0xff]), "000fa0ff");
        assert_eq!(to_hex(&[]), "");
    }
}
