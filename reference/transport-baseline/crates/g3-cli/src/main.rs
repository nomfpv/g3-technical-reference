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
//! * `plb1` - encode one PLB1 bulk frame from CLI fields and readout its bytes.
//!
//! `--dry-run` on `push`/`pull` does everything that does not need the device:
//! size bound, fragment plan, MD5, staging-name and path policy. On `plb1` it
//! reports the plan and hex without claiming anything was sent.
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

use g3_dcs::{FragmentPlan, StagingName, MAX_ARCHIVE_SIZE, MAX_FRAGMENT_LEN, MAX_PATH_LEN};
use g3_duml::capture::{Plb1Build, Plb1Error};
use g3_duml::spec::pb1;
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
  devices                              enumerate DUSS candidates
  doctor                               print protocol constants and open gaps
  push <local> [remote-name]           stage a local archive on the device
  pull <remote-path> <local> --length <bytes>
                                       read a file back from the device
  exec <command...>                    run a command on the device
  plb1 --role <n> --a <n> --b <n> --c <n> --d <n> --e <n> --payload-hex <hex>
                                       encode one PLB1 frame and print its bytes

options:
  --dry-run                            push/pull: stop before touching USB
                                       plb1: report the plan, send nothing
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
    Plb1 {
        build: Plb1Build,
        payload: Vec<u8>,
        dry_run: bool,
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
        Command::Plb1 {
            build,
            payload,
            dry_run,
        } => plb1(build, &payload, dry_run),
    }
}

fn parse(args: &[String]) -> Result<Command, CliError> {
    let (name, rest) = args
        .split_first()
        .ok_or_else(|| CliError::Usage("missing subcommand".to_owned()))?;

    match name.as_str() {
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
        "plb1" => parse_plb1(rest),
        other => Err(CliError::Usage(format!("unknown subcommand {other:?}"))),
    }
}

/// Parse the `plb1` field flags. Every field is required; the payload may be empty.
fn parse_plb1(rest: &[String]) -> Result<Command, CliError> {
    let mut role: Option<u8> = None;
    let mut field_a: Option<u16> = None;
    let mut field_b: Option<u32> = None;
    let mut field_c: Option<u32> = None;
    let mut field_d: Option<u32> = None;
    let mut field_e: Option<u16> = None;
    let mut payload: Option<Vec<u8>> = None;
    let mut dry_run = false;
    let mut index = 0;

    while index < rest.len() {
        let arg = &rest[index];
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "--role" => role = Some(flag_number(rest, &mut index, "--role")?),
            "--a" => field_a = Some(flag_number(rest, &mut index, "--a")?),
            "--b" => field_b = Some(flag_number(rest, &mut index, "--b")?),
            "--c" => field_c = Some(flag_number(rest, &mut index, "--c")?),
            "--d" => field_d = Some(flag_number(rest, &mut index, "--d")?),
            "--e" => field_e = Some(flag_number(rest, &mut index, "--e")?),
            "--payload-hex" => {
                index += 1;
                let value = rest.get(index).ok_or_else(|| {
                    CliError::Usage("--payload-hex needs a value".to_owned())
                })?;
                payload = Some(decode_payload_hex(value)?);
            }
            other if other.starts_with("--") => {
                return Err(CliError::Usage(format!("unknown flag {other:?}")))
            }
            other => {
                return Err(CliError::Usage(format!(
                    "plb1 takes no positional argument {other:?}"
                )))
            }
        }
        index += 1;
    }

    let missing = |flag: &str| CliError::Usage(format!("plb1 requires {flag} <n>"));
    Ok(Command::Plb1 {
        build: Plb1Build {
            role: role.ok_or_else(|| missing("--role"))?,
            field_a: field_a.ok_or_else(|| missing("--a"))?,
            field_b: field_b.ok_or_else(|| missing("--b"))?,
            field_c: field_c.ok_or_else(|| missing("--c"))?,
            field_d: field_d.ok_or_else(|| missing("--d"))?,
            field_e: field_e.ok_or_else(|| missing("--e"))?,
        },
        payload: payload.ok_or_else(|| {
            CliError::Usage("plb1 requires --payload-hex <hex> (empty string is legal)".to_owned())
        })?,
        dry_run,
    })
}

/// Read the value of a numeric flag at `index + 1` and advance past it.
fn flag_number<T: std::str::FromStr>(
    rest: &[String],
    index: &mut usize,
    flag: &str,
) -> Result<T, CliError> {
    *index += 1;
    let value = rest
        .get(*index)
        .ok_or_else(|| CliError::Usage(format!("{flag} needs a value")))?;
    value
        .parse()
        .map_err(|_| CliError::Usage(format!("{flag} is not a number: {value:?}")))
}

/// Decode `--payload-hex`: even-length hex digits, at most [`pb1::MAX_PAYLOAD`] bytes.
fn decode_payload_hex(text: &str) -> Result<Vec<u8>, CliError> {
    let digits = text.as_bytes();
    if digits.len() % 2 != 0 {
        return Err(CliError::Usage(format!(
            "--payload-hex needs an even number of hex digits, got {} (limit {} bytes)",
            digits.len(),
            pb1::MAX_PAYLOAD
        )));
    }
    let mut payload = Vec::with_capacity(digits.len() / 2);
    for pair in digits.chunks_exact(2) {
        let high = hex_digit(pair[0])?;
        let low = hex_digit(pair[1])?;
        payload.push((high << 4) | low);
        if payload.len() > pb1::MAX_PAYLOAD {
            return Err(payload_too_long(payload.len()));
        }
    }
    Ok(payload)
}

fn hex_digit(byte: u8) -> Result<u8, CliError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        other => Err(CliError::Usage(format!(
            "--payload-hex is not hex: {:?} is not a hex digit",
            other as char
        ))),
    }
}

fn payload_too_long(len: usize) -> CliError {
    CliError::Usage(format!(
        "payload is {len} bytes; the PLB1 limit is {} bytes",
        pb1::MAX_PAYLOAD
    ))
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
        "  dcs           archive <= {MAX_ARCHIVE_SIZE} bytes, fragment <= {MAX_FRAGMENT_LEN} bytes, fragments <= {}",
        g3_dcs::MAX_FRAGMENT_COUNT
    );
    println!(
        "  staging       directory {:?}",
        g3_dcs::REMOTE_STAGING_DIR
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
    let spec = g3_duml::FrameSpec::PUBLIC_V1;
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
    // The vendor allows exactly one command on its return channel
    // (`Core evidence route packet is not the approved command.`, 0x00256883).
    // Until that allowlist is captured, nothing is sent.
    Err(CliError::Dcs(g3_dcs::Error::Unsupported {
        what: "on-device command allowlist: capture the approved command and its framing",
    }))
}

/// Encode one PLB1 frame and print its length and bytes.
///
/// Nothing is sent: there is no live bulk writer for PLB1 yet, so the point of
/// the subcommand is that the encode path the sender will use is exercised.
fn plb1(build: Plb1Build, payload: &[u8], dry_run: bool) -> Result<(), CliError> {
    let bytes = build.encode(payload).map_err(|error| match error {
        Plb1Error::PayloadTooLong => payload_too_long(payload.len()),
        other => CliError::Usage(format!("plb1 encode: {other}")),
    })?;

    if dry_run {
        println!(
            "total={} payload={} role={}",
            bytes.len(),
            payload.len(),
            build.role
        );
        println!("{}", hex_bytes(&bytes));
        println!("dry run    encode only; no USB access");
        return Ok(());
    }

    println!("total={} {}", bytes.len(), hex_bytes(&bytes));
    Ok(())
}

/// Lowercase hex for an arbitrary byte slice.
fn hex_bytes(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(DIGITS[usize::from(byte >> 4)] as char);
        text.push(DIGITS[usize::from(byte & 0x0f)] as char);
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

    fn plb1_args(payload_hex: &str) -> Vec<String> {
        args(&[
            "plb1",
            "--role",
            "5",
            "--a",
            "4660",
            "--b",
            "16909060",
            "--c",
            "84281096",
            "--d",
            "151653132",
            "--e",
            "22136",
            "--payload-hex",
            payload_hex,
        ])
    }

    fn encoded(payload_hex: &str) -> Vec<u8> {
        match parse(&plb1_args(payload_hex)) {
            Ok(Command::Plb1 {
                build,
                payload,
                dry_run,
            }) => {
                assert!(!dry_run);
                build.encode(&payload).expect("payload fits")
            }
            other => panic!("unexpected parse result {other:?}"),
        }
    }

    #[test]
    fn plb1_parses_every_field_and_the_payload() {
        assert_eq!(
            parse(&plb1_args("616263")),
            Ok(Command::Plb1 {
                build: Plb1Build {
                    role: 5,
                    field_a: 0x1234,
                    field_b: 0x0102_0304,
                    field_c: 0x0506_0708,
                    field_d: 0x090a_0b0c,
                    field_e: 0x5678,
                },
                payload: b"abc".to_vec(),
                dry_run: false,
            })
        );
        assert!(matches!(
            parse(&args(&["plb1", "--role", "1"])),
            Err(CliError::Usage(_))
        ));
        assert!(matches!(
            parse(&args(&[
                "plb1",
                "--role",
                "1",
                "--a",
                "1",
                "--b",
                "1",
                "--c",
                "1",
                "--d",
                "1",
                "--e",
                "1",
                "--payload-hex",
                "00",
                "extra"
            ])),
            Err(CliError::Usage(_))
        ));
    }

    #[test]
    fn plb1_frame_length_is_the_payload_plus_the_header() {
        let payload = vec![0xa5u8; 64];
        let hex: String = payload.iter().map(|byte| format!("{byte:02x}")).collect();
        let bytes = encoded(&hex);
        assert_eq!(payload.len(), bytes.len() - pb1::HEADER_LEN);
        assert_eq!(bytes.len(), payload.len() + 24);
        assert_eq!(&bytes[..4], b"PLB1");

        let empty = encoded("");
        assert_eq!(empty.len(), 24);
        assert_eq!(&empty[..4], b"PLB1");
    }

    #[test]
    fn plb1_rejects_bad_hex_and_an_oversized_payload() {
        let odd = parse(&plb1_args("616"));
        assert!(matches!(odd, Err(CliError::Usage(_))));

        let not_hex = parse(&plb1_args("61zz"));
        assert!(matches!(not_hex, Err(CliError::Usage(_))));

        let oversized = "a5".repeat(pb1::MAX_PAYLOAD + 1);
        match parse(&plb1_args(&oversized)) {
            Err(CliError::Usage(text)) => {
                assert!(
                    text.contains(&pb1::MAX_PAYLOAD.to_string()),
                    "message names the limit: {text}"
                );
            }
            other => panic!("oversized payload was accepted: {other:?}"),
        }
    }

    #[test]
    fn plb1_dry_run_and_real_run_stay_off_the_bus() {
        assert!(run(&plb1_args("616263")).is_ok());
        let mut dry = plb1_args("616263");
        dry.push("--dry-run".to_owned());
        assert_eq!(
            parse(&dry),
            Ok(Command::Plb1 {
                build: Plb1Build {
                    role: 5,
                    field_a: 0x1234,
                    field_b: 0x0102_0304,
                    field_c: 0x0506_0708,
                    field_d: 0x090a_0b0c,
                    field_e: 0x5678,
                },
                payload: b"abc".to_vec(),
                dry_run: true,
            })
        );
        assert!(run(&dry).is_ok());
    }

    #[test]
    fn hex_bytes_is_lowercase_and_pairs_cleanly() {
        assert_eq!(hex_bytes(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
        assert_eq!(hex_bytes(&[]), "");
    }
}
