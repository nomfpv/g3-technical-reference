//! Process entry for the headless service: parse `--toolya`, `--plan`, `--version`,
//! build the `ToolyaProcess` + `Config` pair, then hand stdin/stdout to `wire::serve`.
//! Nothing is parsed from the wire here, and nothing is ever printed to stdout —
//! stdout is the protocol channel, so every diagnostic goes to stderr.
//! The g3workbench package uses its bundled configured-device companion. Development
//! builds also recognize the original sibling `toolya.exe` name.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use gogglesctl_backend::{
    dispatch::{self, Config},
    tool::ToolyaProcess,
};
use std::process::ExitCode;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    dispatch::install_panic_hook();
    let mut config = Config::default();
    let current_exe = std::env::current_exe().unwrap_or_default();
    let name = current_exe
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("gogglesctl-backend");
    let bundled = current_exe.with_file_name("g3workbench-device.exe");
    let mut executable = if name.eq_ignore_ascii_case("g3workbench-backend") || bundled.is_file() {
        bundled
    } else {
        current_exe.with_file_name("toolya.exe")
    };
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--toolya") => match args.next() {
                Some(path) => executable = path.into(),
                None => {
                    eprintln!("--toolya requires an executable path");
                    return ExitCode::FAILURE;
                }
            },
            Some("--plan") => config.plan = true,
            Some("--version") => {
                println!(
                    "{name} {}\ntoolya — https://toolya.dev",
                    env!("CARGO_PKG_VERSION")
                );
                return ExitCode::SUCCESS;
            }
            _ => {
                eprintln!("Usage: {name} [--toolya <exe>] [--plan] [--version]");
                return ExitCode::FAILURE;
            }
        }
    }
    let backend = dispatch::shared(ToolyaProcess::new(executable), config);
    let input = tokio::io::BufReader::new(tokio::io::stdin());
    match gogglesctl_backend::wire::serve(input, tokio::io::stdout(), backend).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(cause) => {
            let diagnostic = gogglesctl_backend::wire::report_io_failure(&cause);
            eprintln!("{}: {}", diagnostic.msg, diagnostic.raw);
            ExitCode::FAILURE
        }
    }
}
