// SPDX-License-Identifier: AGPL-3.0-or-later
// toolya — https://toolya.dev, Copyright (c) 2026 grom-labs
// Offline entry point overlay. USB/protocol implementation is unmodified upstream source.
mod usb;
mod device;
use serde_json::json;
const VERSION_BANNER:&str="toolya backend-v1 offline integration\ntoolya — https://toolya.dev\nCopyright (c) 2026 grom-labs\nAGPL-3.0-or-later + attribution term; see toolya-NOTICE";
fn version_flag(arg:&str)->bool{arg=="--version"||arg=="-V"}
// --version is honoured in the two places a caller types it: before the subcommand
// (`toolya --version`) and immediately after it (`toolya backend-v1 --version`). Scanning
// every argument would be wrong: device.rs parses `backup --kind <kind> --version <version>`
// and that value has to reach it untouched, so only the token right after the subcommand -
// or the whole argv when there is no subcommand - counts as a request for the banner.
fn version_requested(args:&[String])->bool{
    match args.iter().position(|arg|!arg.starts_with('-')){
        Some(subcommand)=>args.get(subcommand+1).map(|arg|version_flag(arg)).unwrap_or(false),
        None=>args.iter().any(|arg|version_flag(arg)),
    }
}
fn main()->std::process::ExitCode {
    let args:Vec<String>=std::env::args().skip(1).collect();
    // Before the telemetry gate: asking what this binary is must not require a flag that
    // exists to make the *commands* provably offline.
    if version_requested(&args){println!("{VERSION_BANNER}");return std::process::ExitCode::SUCCESS;}
    if !args.iter().any(|a|a=="--no-telemetry") {eprintln!("--no-telemetry is required");return std::process::ExitCode::FAILURE;}
    let result=if args.first().map(String::as_str)==Some("adb"){
        if !args.iter().any(|a|a=="--yes"){Err("Confirmation was not supplied".into())}else{
            let plan=toolya_core::enable_plan();
            usb::Goggles::open(&plan.ports).and_then(|goggles|{
                if goggles.adb_mode(){Ok(json!({}))}else{goggles.run_enable(&plan,|message|eprintln!("{message}")).map(|_|json!({}))}
            })
        }
    }else if args.first().map(String::as_str)==Some("backend-v1"){
        let args:Vec<&str>=args.iter().skip(1).filter(|a|a.as_str()!="--no-telemetry").map(String::as_str).collect();
        device::run(&args)
    }else{Err("Only the offline backend-v1 and confirmed adb commands are available".into())};
    match result{
        Ok(data)=>{println!("{}",json!({"schema":1,"data":data}));std::process::ExitCode::SUCCESS},
        Err(message)=>{eprintln!("{message}");std::process::ExitCode::FAILURE}
    }
}
