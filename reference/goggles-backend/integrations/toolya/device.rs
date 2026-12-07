// SPDX-License-Identifier: AGPL-3.0-or-later
// Bounded offline commands using upstream ADB APIs; no device protocol implementation.
use adb_client::{
    ADBDeviceExt,
    server::{DeviceLong, DeviceState},
    server_device::ADBServerDevice,
};
use gogglesctl_backend::{
    exec_probe::{self, Outcome},
    package::{self, reference, Manifest},
    probe,
    protocol::{Log, Mod, Platform, Session, Status, firmware_pin, valid_id},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::Cursor,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};
const ROOT: &str = "/vendor/natartos";
const BOOT: &str = "/data/.natartos_bootcount";
const DISABLED: &str = "/data/.natartos_disabled";

fn connected() -> Result<Vec<Option<String>>, String> {
    let devices = nusb::list_devices().map_err(|e| format!("USB enumeration failed: {e}"))?;
    Ok(devices
        .filter(|d| d.vendor_id() == crate::usb::VID && d.product_id() == crate::usb::PID)
        .map(|d| d.serial_number().map(str::to_owned))
        .collect())
}

fn unique_serial(devices: &[Option<String>]) -> Result<Option<&str>, String> {
    match devices {
        [] => Ok(None),
        [Some(serial)]
            if !serial.is_empty() && serial.bytes().all(|b| b.is_ascii_graphic() && b != b'?') =>
        {
            Ok(Some(serial))
        }
        [_] => Err("The connected Goggles 3 has no usable USB serial".into()),
        _ => Err("Multiple Goggles 3 are connected".into()),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum AdbIssue {
    Unreachable(String),
    Unobserved(String),
}

impl AdbIssue {
    fn message(self) -> String {
        match self {
            Self::Unreachable(message) | Self::Unobserved(message) => message,
        }
    }
}

fn parse_adb_devices(stdout: &str) -> Result<Vec<DeviceLong>, String> {
    let mut lines = stdout.lines();
    if lines.next() != Some("List of devices attached") {
        return Err("ADB device list header is missing".into());
    }
    lines
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            DeviceLong::try_from(line.trim_end().as_bytes())
                .map_err(|e| format!("Cannot parse ADB device list: {e}"))
        })
        .collect()
}

fn adb_devices() -> Result<Vec<DeviceLong>, String> {
    // The device API uses 127.0.0.1:5037. Refuse overrides that could send the CLI
    // discovery (also used by preflight) and the device API to different servers.
    for name in [
        "ADB_SERVER_SOCKET",
        "ANDROID_ADB_SERVER_ADDRESS",
        "ANDROID_ADB_SERVER_PORT",
    ] {
        if std::env::var_os(name).is_some_and(|value| !value.is_empty()) {
            return Err(format!(
                "ADB discovery requires the default local server ({name} is set)"
            ));
        }
    }

    // ADBServer::devices_long runs `adb start-server` with inherited stdout.
    // Capture the official CLI's discovery so stdout stays reserved for backend-v1 JSON.
    let mut command = Command::new("adb");
    command.args(["devices", "-l"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .map_err(|e| format!("Cannot run adb devices -l: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "ADB device list failed ({}): {}",
            output.status,
            stderr.trim()
        ));
    }
    let stdout =
        std::str::from_utf8(&output.stdout).map_err(|e| format!("Invalid ADB device list: {e}"))?;
    parse_adb_devices(stdout)
}

fn select_transport(serial: &str, devices: &[DeviceLong]) -> Result<u32, AdbIssue> {
    let mut matching = devices
        .iter()
        .filter(|d| d.identifier.eq_ignore_ascii_case(serial));
    let device = matching.next().ok_or_else(|| {
        AdbIssue::Unreachable("ADB does not list the connected Goggles 3 serial".into())
    })?;
    if matching.next().is_some() {
        return Err(AdbIssue::Unobserved(
            "The Goggles 3 serial is ambiguous in the ADB device list".into(),
        ));
    }
    if device.state != DeviceState::Device {
        return Err(AdbIssue::Unreachable(format!(
            "The Goggles 3 ADB transport is {}",
            device.state
        )));
    }
    if device.transport_id == 0
        || devices
            .iter()
            .filter(|d| d.transport_id == device.transport_id)
            .count()
            != 1
    {
        return Err(AdbIssue::Unobserved(
            "The Goggles 3 ADB transport ID is missing or ambiguous".into(),
        ));
    }
    Ok(device.transport_id)
}

fn lookup_transport(serial: &str) -> Result<u32, AdbIssue> {
    let devices = adb_devices().map_err(AdbIssue::Unobserved)?;
    select_transport(serial, &devices)
}

struct ConnectedDevice {
    serial: String,
    transport: Option<ADBServerDevice>,
}

impl ConnectedDevice {
    fn new(serial: &str, id: u32) -> Self {
        Self {
            serial: serial.into(),
            transport: Some(ADBServerDevice::new_with_transport_id(id, None)),
        }
    }

    fn transport(&mut self) -> Result<&mut ADBServerDevice, String> {
        // Device services open fresh server connections. Recheck the original pairing
        // because transport IDs are server-local and can be reused after a restart.
        let transport = self
            .transport
            .take()
            .ok_or("The selected ADB transport was lost")?;
        let current_id = lookup_transport(&self.serial).map_err(AdbIssue::message)?;
        if transport.transport_id != Some(current_id) {
            return Err("The selected ADB transport changed; rerun the backend command".into());
        }
        Ok(self.transport.insert(transport))
    }
}

fn connect() -> Result<ConnectedDevice, String> {
    let devices = connected()?;
    let serial = unique_serial(&devices)?.ok_or("No Goggles 3 is connected")?;
    let id = lookup_transport(serial).map_err(AdbIssue::message)?;
    Ok(ConnectedDevice::new(serial, id))
}
fn raw(dev: &mut ConnectedDevice, script: &str) -> Result<String, String> {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    dev.transport()?
        .shell_command(&script, Some(&mut stdout), Some(&mut stderr))
        .map_err(|e| e.to_string())?;
    if !stderr.is_empty() {
        eprint!("{}", String::from_utf8_lossy(&stderr));
    }
    Ok(String::from_utf8_lossy(&stdout).into_owned())
}
fn checked(dev:&mut ConnectedDevice,script:&str)->Result<String,String>{
    // This marker is emitted by our fixed one-shot device script, not inferred from prose.
    let wrapper=format!("( {script}\n ); r=$?; printf '\\n__GOGGLESCTL_EXIT=%s\\n' \"$r\"");
    let output=raw(dev,&wrapper)?;
    let Some((body,exit))=output.rsplit_once("\n__GOGGLESCTL_EXIT=")else{return Err("Device command did not return its structured exit marker".into());};
    if exit.trim()!="0"{return Err(format!("Device command returned status {}: {body}",exit.trim()));}
    Ok(body.into())
}
fn flag(dev:&mut ConnectedDevice,path:&str)->Result<bool,String>{
    match checked(dev,&format!("if [ -e {path} ]; then printf 1; else printf 0; fi"))?.as_str(){"1"=>Ok(true),"0"=>Ok(false),_=>Err("Unrecognised file-presence marker".into())}
}
fn boot_pending(dev:&mut ConnectedDevice)->Result<bool,String>{
    if !flag(dev,BOOT)?{return Ok(false);}
    gogglesctl_backend::protocol::bootcount_pending(&read_file(dev,BOOT)?).ok_or_else(||"Bootcount format is unknown".into())
}
fn clear_boot(dev:&mut ConnectedDevice)->Result<(),String>{if boot_pending(dev)?{Err("Bootcount is pending".into())}else{Ok(())}}
fn root(dev:&mut ConnectedDevice)->Result<(),String>{if checked(dev,"id -u")?.trim()=="0"{Ok(())}else{Err("Effective uid is not zero".into())}}
fn confined(dev:&mut ConnectedDevice,path:&str)->Result<(),String>{
    if !package::allowed_remote(path){return Err("Destination is outside the installation directory".into());}
    let mut prefix=String::new();let mut checks=Vec::new();
    for part in path.split('/').filter(|p|!p.is_empty()){
        prefix.push('/');prefix.push_str(part);checks.push(format!("[ ! -L {prefix} ]"));
    }
    checked(dev,&checks.join(" && "))?;Ok(())
}
fn read_file(dev:&mut ConnectedDevice,path:&str)->Result<Vec<u8>,String>{let mut bytes=Vec::new();dev.transport()?.pull(&path,&mut bytes).map_err(|e|e.to_string())?;Ok(bytes)}
fn write_file(dev:&mut ConnectedDevice,path:&str,bytes:&[u8],mode:&str)->Result<(),String>{
    confined(dev,path)?;
    let parent=path.rsplit_once('/').ok_or("Invalid destination")?.0;
    checked(dev,&format!("mkdir -p {parent}"))?;
    let temporary=format!("{parent}/.gogglesctl-{}",package::unique());
    let result=(||{
        dev.transport()?.push(&mut Cursor::new(bytes),&temporary).map_err(|e|e.to_string())?;
        let actual=read_file(dev,&temporary)?;
        if probe::sha256(&actual)!=probe::sha256(bytes){return Err("Transferred file checksum differs".into());}
        checked(dev,&format!("chmod {mode} {temporary} && mv -f {temporary} {path}"))?;Ok(())
    })();
    if result.is_err(){let _=checked(dev,&format!("rm -f {temporary}"));}result
}
// One command on the device through the structured-exit-marker wrapper; the probe module
// owns the script, its removal and the reply contract, so no path here can leak a file.
struct Shell<'a>(&'a mut ConnectedDevice);
impl exec_probe::Shell for Shell<'_>{
    fn run(&mut self,script:&str)->Result<String,String>{checked(self.0,script)}
}
fn exec_probe(dev:&mut ConnectedDevice)->Outcome{
    let mut shell=Shell(dev);
    exec_probe::probe(&mut shell,&exec_probe::path())
}
fn listed_mods(dev:&mut ConnectedDevice)->Result<Vec<Mod>,String>{
    let listing=checked(dev,"for f in /vendor/natartos/mods/*.so; do [ ! -f \"$f\" ] || printf '%s\\n' \"$f\"; done; true")?;
    let enabled_directory=checked(dev,"if [ -d /vendor/natartos/enabled ]; then printf 1; else printf 0; fi")?=="1";
    let mut mods=Vec::new();
    for path in listing.lines(){
        if !package::allowed_remote(path)||!path.starts_with("/vendor/natartos/mods/"){return Err("Unexpected mod path".into());}
        let stem=Path::new(path).file_stem().and_then(|s|s.to_str()).ok_or("Invalid mod basename")?;
        let descriptor_path=format!("/vendor/natartos/mods/{stem}.json");
        let d=if flag(dev,&descriptor_path)?{probe::descriptor(&read_file(dev,&descriptor_path)?)}else{None};
        let(id,name)=match d{Some(d)=>(d.id,d.name),None=>{let id=probe::fallback_id(Path::new(path));(id.clone(),id)}};
        let enabled=if enabled_directory{Some(flag(dev,&format!("/vendor/natartos/enabled/{stem}.so"))?)}else{None};
        mods.push(Mod{id,name,enabled,path:path.into()});
    }
    mods.sort_by(|a,b|a.id.cmp(&b.id));
    if mods.windows(2).any(|pair|pair[0].id==pair[1].id){return Err("Installed mod ids are ambiguous".into());}Ok(mods)
}
fn observe()->Result<Value,String>{
    let devices=connected()?;let mut status=Status::unknown();
    status.device.present = Some(!devices.is_empty());
    let serial = match unique_serial(&devices) {
        Ok(Some(serial)) => serial,
        Ok(None) => {
            status.session.adb = Some(false);
            return Ok(json!({"status":status,"generation":null,"loaded":[]}));
        }
        Err(message) => {
            eprintln!("{message}");
            return Ok(json!({"status":status,"generation":null,"loaded":[]}));
        }
    };
    status.device.serial = Some(serial.into());
    let id = match lookup_transport(serial) {
        Ok(id) => id,
        Err(issue) => {
            if matches!(issue, AdbIssue::Unreachable(_)) {
                status.session.adb = Some(false);
            }
            eprintln!("{}", issue.message());
            return Ok(json!({"status":status,"generation":null,"loaded":[]}));
        }
    };
    let mut dev = ConnectedDevice::new(serial, id);
    // A failed shell probe leaves reachability unobserved.
    let uid=match checked(&mut dev,"id -u"){Ok(uid)=>uid,Err(message)=>{eprintln!("{message}");status.session.adb=None;return Ok(json!({"status":status,"generation":null,"loaded":[]}));}};
    status.session=Session{adb:Some(true),uid:uid.trim().parse().ok(),selinux:match checked(&mut dev,"getenforce").ok().as_deref().map(str::trim){Some("Enforcing")=>"enforcing",Some("Permissive")=>"permissive",_=>"unknown"}.into(),exec_probe:exec_probe(&mut dev).wire()};
    // Both candidate properties, then one verdict: the announcements name no property, so a
    // readable-and-wrong pair is the refusal and one match is the pass (docs/FIRMWARE-PIN.md §2.3).
    let build=checked(&mut dev,"getprop ro.build.display.id").ok().map(|s|s.trim().to_owned()).filter(|s|!s.is_empty());
    let incremental=checked(&mut dev,"getprop ro.build.version.incremental").ok().map(|s|s.trim().to_owned()).filter(|s|!s.is_empty());
    status.device.firmware=Some(firmware_pin(build.as_deref(),incremental.as_deref()));
    status.device.build=build;status.device.build_incremental=incremental;
    let installed=flag(&mut dev,"/vendor/natartos/natartos_loader.so").ok();
    let version=if flag(&mut dev,"/vendor/natartos/manifest.json").unwrap_or(false){read_file(&mut dev,"/vendor/natartos/manifest.json").ok().and_then(|bytes|serde_json::from_slice::<Value>(&bytes).ok()).and_then(|v|v.get("natartos_version").and_then(Value::as_str).map(str::to_owned))}else{None};
    let disabled=flag(&mut dev,DISABLED).ok();
    let native=if flag(&mut dev,"/data/.natartos_status").unwrap_or(false){read_file(&mut dev,"/data/.natartos_status").ok().and_then(|bytes|gogglesctl_backend::protocol::loader_state(&bytes))}else{None};
    let safe_mode=if disabled==Some(true)||native==Some("safe"){Some(true)}else if disabled==Some(false)&&matches!(native,Some("active"|"healthy"|"healthy-alive")){Some(false)}else{None};
    status.platform=Platform{installed,version,bootcount_pending:boot_pending(&mut dev).ok(),safe_mode};
    let generation=checked(&mut dev,"cat /data/local/tmp/gogglesctl-generation 2>/dev/null").ok().map(|s|s.trim().to_owned()).filter(|s|!s.is_empty());
    let mut loaded=Vec::new();
    if let Ok(mods)=listed_mods(&mut dev){
        if let Ok(pid)=checked(&mut dev,"pidof dji_glasses"){
            let pid=pid.trim();
            if !pid.is_empty()&&pid.bytes().all(|b|b.is_ascii_digit()){
                if let Ok(maps)=checked(&mut dev,&format!("cat /proc/{pid}/maps")){
                    // /proc maps is a kernel-defined structured surface; compare exact path columns.
                    for item in mods{if maps.lines().any(|line|line.split_whitespace().nth(5)==Some(item.path.as_str())){loaded.push(item.id);}}
                }
            }
        }
    }
    Ok(json!({"status":status,"generation":generation,"loaded":loaded}))
}
fn logs(dev:&mut ConnectedDevice)->Result<Value,String>{
    let text=checked(dev,"if [ -f /data/local/tmp/natartos.log ]; then cat /data/local/tmp/natartos.log; fi")?;
    let lines:Vec<Log>=text.lines().map(|line|serde_json::from_str::<Log>(line).ok().filter(|l|matches!(l.level.as_str(),"info"|"warn"|"debug"|"error"|"unknown")).unwrap_or(Log{t:None,level:"unknown".into(),msg:line.into()})).collect();Ok(json!(lines))
}
fn safe(dev:&mut ConnectedDevice,on:bool)->Result<(),String>{
    root(dev)?;checked(dev,"[ ! -L /data/.natartos_disabled ]")?;
    if on{checked(dev,"touch /data/.natartos_disabled")?;}else{clear_boot(dev)?;checked(dev,"rm -f /data/.natartos_disabled")?;}
    if flag(dev,DISABLED)?!=on{return Err("Safe mode state did not match the requested value".into());}Ok(())
}
fn force_safe(dev:&mut ConnectedDevice)->Result<(),String>{
    // Device-side guard. Every reference writer calls this before its first byte reaches the
    // headset, so the guard is in place even if the host backend process dies mid-transaction:
    // the flag lives on the device, not in host memory. Idempotent — `touch` is a no-op when
    // the flag is already there — and read back exactly as `safe()` confirms a state change.
    checked(dev,"[ ! -L /data/.natartos_disabled ]")?;
    checked(dev,"touch /data/.natartos_disabled && sync")?;
    if !flag(dev,DISABLED)?{return Err("Safe mode flag did not persist after forcing it on".into());}Ok(())
}
fn start(dev:&mut ConnectedDevice)->Result<Value,String>{
    root(dev)?;clear_boot(dev)?;if flag(dev,DISABLED)?{return Err("Safe mode is still on".into());}
    confined(dev,"/vendor/natartos/inject.sh")?;
    let generation=package::unique();let marker="/data/local/tmp/gogglesctl-generation";
    checked(dev,&format!("[ -f /vendor/natartos/inject.sh ] && [ ! -L {marker} ] && [ ! -L /data/local/tmp/natartos_inject.log ]"))?;
    // Capture old PIDs before starting; the backend only accepts health from the new generation.
    let old=checked(dev,"pidof dji_glasses 2>/dev/null || true")?;
    checked(dev,&format!("printf '%s' '{generation}' > {marker} && setsid sh /vendor/natartos/inject.sh </dev/null >/data/local/tmp/natartos_inject.log 2>&1 &"))?;
    let deadline=Instant::now()+Duration::from_secs(30);
    while Instant::now()<deadline{
        let current=checked(dev,"pidof dji_glasses 2>/dev/null || true")?;
        if !current.trim().is_empty()&&current.trim()!=old.trim(){return Ok(json!({"generation":generation}));}
        // Observation polling is bounded; launching inject.sh is never repeated.
        std::thread::sleep(Duration::from_millis(250));
    }
    Err("A new loader process was not observed".into())
}
fn install(dev:&mut ConnectedDevice,directory:&str)->Result<(),String>{
    root(dev)?;clear_boot(dev)?;
    // Force the guard on the device before the reference loop below. Previously this only
    // *required* the flag and refused if it was off, which left nothing guarded if the host
    // died after its own `safe on` never landed. Forcing is idempotent and always safe.
    force_safe(dev)?;
    let prepared=package::prepare(Path::new(directory)).map_err(|e|e.msg.to_owned())?;
    let text=fs::read(prepared.stage.path().join("manifest.json")).map_err(|e|e.to_string())?;
    let manifest:Manifest=serde_json::from_slice(&text).map_err(|e|e.to_string())?;
    for reference in std::iter::once(&manifest.loader).chain(&manifest.files).chain(&manifest.mods){push_reference(dev,prepared.stage.path(),reference)?;}
    write_file(dev,"/vendor/natartos/manifest.json",&text,"0644")?;
    confined(dev,"/vendor/natartos/enabled/.guard")?;checked(dev,"mkdir -p /vendor/natartos/enabled")?;
    for item in &manifest.mods{
        let path=format!("/vendor/natartos/enabled/{}",item.file);confined(dev,&path)?;
        if item.default{checked(dev,&format!("touch {path}"))?;}else{checked(dev,&format!("rm -f {path}"))?;}
    }
    checked(dev,"sync")?;Ok(())
}
fn push_reference(dev:&mut ConnectedDevice,dir:&Path,reference:&reference)->Result<(),String>{
    let bytes=fs::read(dir.join(&reference.file)).map_err(|e|e.to_string())?;
    if probe::sha256(&bytes)!=reference.sha256{return Err("Staged reference hash differs".into());}
    write_file(dev,&reference.device_path,&bytes,&reference.mode)
}
fn push(dev:&mut ConnectedDevice,files:&[&str])->Result<(),String>{
    root(dev)?;clear_boot(dev)?;force_safe(dev)?;
    if files.is_empty()||files.len()>2{return Err("Push requires one SO and its optional descriptor".into());}
    let so=Path::new(files[0]);
    let validated=probe::validate(so,None,&probe::FsReader).map_err(|e|e.reason)?;
    if so.extension().and_then(|s|s.to_str())!=Some("so"){return Err("Push requires an SO file".into());}
    let expected=so.with_extension("json");
    if validated.descriptor.is_some()&&(files.len()!=2||Path::new(files[1])!=expected){return Err("Descriptor must be pushed alongside SO".into());}
    let basename=so.file_name().and_then(|s|s.to_str()).ok_or("Invalid SO basename")?;
    let path=format!("{ROOT}/mods/{basename}");write_file(dev,&path,&validated.bytes,"0644")?;
    if let Some(bytes)=validated.descriptor{let path=format!("{ROOT}/mods/{}.json",so.file_stem().unwrap().to_string_lossy());write_file(dev,&path,&bytes,"0644")?;}
    let flag_path=format!("{ROOT}/enabled/{basename}");confined(dev,&flag_path)?;checked(dev,&format!("mkdir -p {ROOT}/enabled && touch {flag_path} && sync"))?;Ok(())
}
// Backup files do not live under /vendor/natartos, so they cannot go through `write_file`; this is
// the same read-back-checked transfer with the backup root's own path policy instead. A path that
// is not one of the transaction files is refused before a byte moves.
fn write_backup_file(dev:&mut ConnectedDevice,path:&str,bytes:&[u8],mode:&str)->Result<(),String>{
    if !gogglesctl_backend::backup::allowed_path(path){return Err("Backup destination is outside the backup root".into());}
    let parent=path.rsplit_once('/').ok_or("Invalid backup destination")?.0;
    checked(dev,&format!("mkdir -p {parent} && [ ! -L {parent} ]"))?;
    let temporary=format!("{parent}/.gogglesctl-{}",package::unique());
    let result=(||{
        dev.transport()?.push(&mut Cursor::new(bytes),&temporary).map_err(|e|e.to_string())?;
        let actual=read_file(dev,&temporary)?;
        if probe::sha256(&actual)!=probe::sha256(bytes){return Err("Transferred backup file checksum differs".into());}
        checked(dev,&format!("chmod {mode} {temporary} && mv -f {temporary} {path} && sync"))?;Ok(())
    })();
    if result.is_err(){let _=checked(dev,&format!("rm -f {temporary}"));}result
}
// Take the backup before the install, and publish both halves of the recovery: the record the
// restore reads and the script it runs. If any of the three gates in `backup::run_backup` refuses,
// the caller gets an error and no transaction id, and the install never starts.
// Transaction ids are `tx-<epoch>-<n>`; the counter only has to be unique within one process, and
// the epoch makes it unique across runs. `package::unique()` is a string for temp names, not a
// sequence, so the backup keeps its own.
fn sequence()->u64{
    use std::sync::atomic::{AtomicU64,Ordering};
    static NEXT:AtomicU64=AtomicU64::new(0);
    NEXT.fetch_add(1,Ordering::Relaxed)
}
fn backup(dev:&mut ConnectedDevice,kind:&str,version:&str,manifest:Option<&str>)->Result<Value,String>{
    struct Channel<'a>(&'a mut ConnectedDevice);
    impl gogglesctl_backend::backup::Shell for Channel<'_>{
        fn run(&mut self,script:&str)->Result<String,String>{checked(self.0,script)}
    }
    root(dev)?;
    let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|e|e.as_secs()).unwrap_or(0);
    let staged=match manifest{
        Some(path)=>Some(fs::read(path).map_err(|e|e.to_string())?),
        None=>None,
    };
    let taken=gogglesctl_backend::backup::run_backup(&mut Channel(dev),now,sequence(),kind,version,staged.as_deref()).map_err(|refusal|refusal.reason())?;
    let directory=gogglesctl_backend::backup::dir(&taken.txid);
    let record=serde_json::to_vec(&taken.record).map_err(|e|e.to_string())?;
    write_backup_file(dev,&format!("{directory}/record.json"),&record,"0644")?;
    write_backup_file(dev,gogglesctl_backend::backup::RESTORE_SCRIPT,gogglesctl_backend::backup::RESTORE_SH.as_bytes(),"0755")?;
    Ok(json!({"txid":taken.txid,"verified":taken.record.verified,"items":taken.record.items.len(),"restore":gogglesctl_backend::backup::RESTORE_SCRIPT}))
}
fn recover(dev:&mut ConnectedDevice)->Result<(),String>{
    // Explicit, confirmed recovery: clear the native little-endian u32 counter so a
    // crash-forced safe mode can be left again. Writes only /data, never /vendor or /system.
    root(dev)?;
    checked(dev,&format!("[ ! -L {BOOT} ]"))?;
    checked(dev,&format!("printf '\\000\\000\\000\\000' > {BOOT} && sync"))?;
    if boot_pending(dev)?{return Err("Bootcount did not clear".into());}
    Ok(())
}
fn snapshot(dev:&mut ConnectedDevice,out:&str)->Result<(),String>{
    let pid=checked(dev,"pidof dji_glasses")?;let pid=pid.trim();
    if pid.is_empty()||!pid.bytes().all(|b|b.is_ascii_digit()){return Err("A single display process is required".into());}
    checked(dev,"[ ! -L /data/local/tmp/screencap.bin ] && rm -f /data/local/tmp/screencap.bin")?;
    checked(dev,&format!("kill -WINCH {pid}"))?;
    let deadline=Instant::now()+Duration::from_secs(10);let expected=1920*1080*4;
    loop{
        if flag(dev,"/data/local/tmp/screencap.bin")?{
            let mut raw=read_file(dev,"/data/local/tmp/screencap.bin")?;
            if raw.len()==expected{
                for pixel in raw.chunks_exact_mut(4){pixel.swap(0,2);}
                let image=image::ImageBuffer::<image::Rgba<u8>,_>::from_raw(1920,1080,raw).ok_or("Invalid framebuffer dimensions")?;
                return image.save_with_format(out,image::ImageFormat::Png).map_err(|e|e.to_string());
            }
        }
        if Instant::now()>=deadline{return Err("Snapshot did not complete".into());}std::thread::sleep(Duration::from_millis(100));
    }
}
pub fn run(args:&[&str])->Result<Value,String>{
    if args==["status"]{return observe();}
    let mut dev=connect()?;
    match args{
        ["mods"]=>Ok(json!(listed_mods(&mut dev)?)),
        ["logs"]=>logs(&mut dev),
        ["safe",mode] if matches!(*mode,"on"|"off")=>{safe(&mut dev,*mode=="on")?;Ok(json!({}))},
        ["mods",action,id] if matches!(*action,"load"|"unload")&&valid_id(id)=>{
            root(&mut dev)?;if *action=="load"{clear_boot(&mut dev)?;}
            let mods=listed_mods(&mut dev)?;let item=mods.iter().find(|m|m.id==*id).ok_or("Requested mod is not installed")?;
            let basename=Path::new(&item.path).file_name().and_then(|s|s.to_str()).ok_or("Invalid mod basename")?;
            let flag_path=format!("{ROOT}/enabled/{basename}");confined(&mut dev,&flag_path)?;
            checked(&mut dev,&format!("mkdir -p {ROOT}/enabled && {} {flag_path} && sync",if *action=="load"{"touch"}else{"rm -f"}))?;Ok(json!({}))
        }
        ["push",files @ ..]=>{push(&mut dev,files)?;Ok(json!({}))},
        ["start"]=>start(&mut dev),
        ["install","--local",directory,"--yes"]=>{install(&mut dev,directory)?;Ok(json!({}))},
        ["uninstall","--yes"]=>{
            root(&mut dev)?;clear_boot(&mut dev)?;safe(&mut dev,true)?;
            confined(&mut dev,"/vendor/natartos/.guard")?;
            checked(&mut dev,"rm -rf /vendor/natartos && sync")?;Ok(json!({}))
        }
        ["backup","--kind",kind,"--version",version]=>backup(&mut dev,kind,version,None),
        ["backup","--kind",kind,"--version",version,"--manifest",path]=>backup(&mut dev,kind,version,Some(path)),
        ["recover"]=>{recover(&mut dev)?;Ok(json!({}))},
        ["snap","-o",out]=>{snapshot(&mut dev,out)?;Ok(json!({}))},
        ["reboot","--yes"]=>{root(&mut dev)?;clear_boot(&mut dev)?;checked(&mut dev,"sync")?;dev.transport()?.reboot(adb_client::RebootType::System).map_err(|e|e.to_string())?;Ok(json!({}))},
        _=>Err("Unsupported offline integration argv".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn select(rows: &str) -> Result<u32, AdbIssue> {
        let stdout = format!("List of devices attached\r\n{rows}\r\n");
        let devices = parse_adb_devices(&stdout).map_err(AdbIssue::Unobserved)?;
        select_transport("Goggles123", &devices)
    }

    #[test]
    fn usb_identity_requires_one_known_serial() {
        assert_eq!(unique_serial(&[]), Ok(None));
        assert_eq!(
            unique_serial(&[Some("Goggles123".into())]),
            Ok(Some("Goggles123"))
        );
        for missing in [
            None,
            Some(String::new()),
            Some(" ".into()),
            Some("????????".into()),
        ] {
            assert!(unique_serial(&[missing]).is_err());
        }
        assert!(unique_serial(&[Some("Goggles123".into()), None]).is_err());
    }

    #[test]
    fn windows_list_does_not_require_usb_metadata() {
        assert_eq!(select("GOGGLES123 device transport_id:17"), Ok(17));
        assert_eq!(
            select(
                "goggles123 device product:goggles model:Goggles device:g3 transport_id:17\r\nphone device transport_id:22"
            ),
            Ok(17)
        );
        let device = ConnectedDevice::new("Goggles123", 17).transport.unwrap();
        assert_eq!(device.transport_id, Some(17));
        assert_eq!(device.identifier, None);
    }

    #[test]
    fn missing_mismatched_and_unauthorized_devices_are_unreachable() {
        for rows in [
            "",
            "phone device transport_id:22",
            "Goggles123 unauthorized transport_id:17",
            "Goggles123 offline transport_id:17",
            "Goggles123 recovery transport_id:17",
        ] {
            assert!(
                matches!(select(rows), Err(AdbIssue::Unreachable(_))),
                "{rows:?}"
            );
        }
    }

    #[test]
    fn ambiguous_and_invalid_observations_are_unobserved() {
        for rows in [
            "Goggles123 device transport_id:17\nGOGGLES123 device transport_id:18",
            "Goggles123 device transport_id:17\nGOGGLES123 offline transport_id:18",
            "Goggles123 device transport_id:17\nphone offline transport_id:17",
            "Goggles123 device transport_id:0",
            "Goggles123 device",
            "Goggles123 device transport_id:17\nmalformed device row",
        ] {
            assert!(
                matches!(select(rows), Err(AdbIssue::Unobserved(_))),
                "{rows:?}"
            );
        }
        assert!(parse_adb_devices("").is_err());
    }
}
