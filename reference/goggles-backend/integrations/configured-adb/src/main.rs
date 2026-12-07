// SPDX-License-Identifier: AGPL-3.0-or-later
// toolya — https://toolya.dev, Copyright (c) 2026 grom-labs
// Configured-device companion. Reuses the toolya overlay's backend-v1 implementation
// (integrations/toolya/device.rs) unmodified, over the headset's supported ADB interface.
// There is no standalone `adb` enable, no unlock path and no raw external USB here: the
// headset must already expose ADB. The machine contract is the one src/tool.rs supervises.
#[path = "../../toolya/device.rs"]
mod device;

// DJI Goggles 3 USB identity, the only device this binary will open. Same values as the
// device-constants block in scripts/preflight.ps1 ($VID_HEX / $PID_HEX, FIRMWARE-PIN.md:22),
// produced by `Get-PnpDevice -PresentOnly | Where-Object InstanceId -match 'VID_2CA3&PID_0020'`.
// device.rs reads them as `crate::usb::VID` / `crate::usb::PID`.
mod usb {
    pub const VID: u16 = 0x2CA3;
    pub const PID: u16 = 0x0020;
}

use serde_json::json;
use std::process::ExitCode;

const VERSION_BANNER: &str = "g3workbench-device backend-v1 configured-ADB companion\ntoolya — https://toolya.dev\nCopyright (c) 2026 grom-labs\nAGPL-3.0-or-later + attribution term; see toolya-NOTICE";
const TELEMETRY_FLAG: &str = "--no-telemetry";
const TELEMETRY_REQUIRED: &str = "--no-telemetry is required";
const UNSUPPORTED: &str = "Only the offline backend-v1 command is available; standalone adb and unlock are unsupported";

#[derive(Debug, PartialEq)]
enum Request<'a> {
    Version,
    Backend(Vec<&'a str>),
    Refused(&'static str),
}

fn version_flag(arg: &str) -> bool {
    arg == "--version" || arg == "-V"
}
// Same rule as the toolya entry point: only the token right after the subcommand (or the
// whole argv when there is no subcommand) asks for the banner, because device.rs parses
// `backup --kind <kind> --version <version>` and that value must reach it untouched.
fn version_requested(args: &[String]) -> bool {
    match args.iter().position(|arg| !arg.starts_with('-')) {
        Some(subcommand) => args.get(subcommand + 1).is_some_and(|arg| version_flag(arg)),
        None => args.iter().any(|arg| version_flag(arg)),
    }
}
fn classify(args: &[String]) -> Request<'_> {
    // Before the telemetry gate: asking what this binary is needs no command flag.
    if version_requested(args) {
        return Request::Version;
    }
    if !args.iter().any(|arg| arg == TELEMETRY_FLAG) {
        return Request::Refused(TELEMETRY_REQUIRED);
    }
    if args.first().map(String::as_str) != Some("backend-v1") {
        return Request::Refused(UNSUPPORTED);
    }
    Request::Backend(
        args.iter()
            .skip(1)
            .map(String::as_str)
            .filter(|arg| *arg != TELEMETRY_FLAG)
            .collect(),
    )
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match classify(&args) {
        Request::Version => {
            println!("{VERSION_BANNER}");
            return ExitCode::SUCCESS;
        }
        Request::Refused(message) => Err(message.to_owned()),
        Request::Backend(command) => device::run(&command),
    };
    // Success: exactly `{"schema":1,"data":<payload>}` plus newline on stdout, exit 0.
    // Failure: diagnostics on stderr, nonzero exit, nothing on stdout.
    match result {
        Ok(data) => {
            println!("{}", json!({"schema": 1, "data": data}));
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn version_before_or_right_after_subcommand() {
        assert_eq!(classify(&argv(&["--version"])), Request::Version);
        assert_eq!(classify(&argv(&["-V"])), Request::Version);
        assert_eq!(classify(&argv(&["backend-v1", "--version"])), Request::Version);
    }

    #[test]
    fn backup_version_value_reaches_device_untouched() {
        let args = argv(&["backend-v1", "backup", "--kind", "platform", "--version", "1.2", "--no-telemetry"]);
        assert_eq!(
            classify(&args),
            Request::Backend(vec!["backup", "--kind", "platform", "--version", "1.2"])
        );
    }

    #[test]
    fn telemetry_flag_is_required_and_stripped() {
        assert_eq!(classify(&argv(&["backend-v1", "status"])), Request::Refused(TELEMETRY_REQUIRED));
        assert_eq!(classify(&argv(&[])), Request::Refused(TELEMETRY_REQUIRED));
        assert_eq!(
            classify(&argv(&["backend-v1", "status", "--no-telemetry"])),
            Request::Backend(vec!["status"])
        );
    }

    #[test]
    fn standalone_adb_and_unlock_are_refused() {
        for args in [
            &["adb", "--yes", "--no-telemetry"][..],
            &["unlock", "--yes", "--no-telemetry"],
            &["--no-telemetry"],
            &["status", "--no-telemetry"],
        ] {
            assert_eq!(classify(&argv(args)), Request::Refused(UNSUPPORTED), "{args:?}");
        }
    }

    #[test]
    fn identity_matches_preflight_constants() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../scripts/preflight.ps1");
        let text = std::fs::read_to_string(&path).expect("scripts/preflight.ps1");
        let constant = |name: &str| {
            let line = text.lines().find(|l| l.trim_start().starts_with(name)).expect(name);
            let value = line.split('\'').nth(1).expect("quoted value");
            u16::from_str_radix(value, 16).expect("hex value")
        };
        assert_eq!(constant("$VID_HEX"), usb::VID);
        assert_eq!(constant("$PID_HEX"), usb::PID);
    }
}
