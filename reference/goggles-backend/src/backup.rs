//! Device backups taken before the first write of an install transaction, and the restore that
//! puts them back (work order F, item 5, §4).
//!
//! Nothing here touches a device. This module owns the file set, the shell the device runs, the
//! read-back comparisons, the restore order and the retention rule, so the parts that decide
//! whether a headset stays bootable are testable without one. `integrations/toolya/device.rs`
//! executes the scripts through the root shell and feeds the observations back in: a backup
//! whose read-back does not match [`verify`] refuses the install before `safe on` runs.
//!
//! `/data/.natartos_backup/<txid>/` is the home because `/data` is a separate persistent mount,
//! it is not what the loader reads at boot, and it survives both `rm -rf /vendor/natartos` and
//! a reboot. `/vendor` cannot hold its own backup: a restore that has to run after the vendor
//! tree was damaged must not live in the tree that was damaged.
use crate::{
    package::{self, Manifest},
    probe,
    protocol::valid_hash,
};
use serde::{Deserialize, Serialize};

/// Where transactions are kept. One directory per transaction id.
pub const ROOT: &str = "/data/.natartos_backup";
/// Recovery without the app. Written at backup time, takes the txid as its argument.
pub const RESTORE_SCRIPT: &str = "/data/local/tmp/natartos-restore.sh";
/// Newest verified transactions kept; older ones go only after a confirmed-healthy install.
pub const KEEP: usize = 3;

/// Stop-the-launcher flag, zero of the same counter `device.rs::recover` clears.
pub const DISABLED: &str = "/data/.natartos_disabled";
pub const BOOTCOUNT: &str = "/data/.natartos_bootcount";

/// The three files a restore writes back, at the paths the loader and the boot integration read.
pub const LOADER: &str = "/vendor/natartos/natartos_loader.so";
pub const LAUNCHER: &str = "/vendor/natartos/inject.sh";
pub const MANIFEST: &str = "/vendor/natartos/manifest.json";

pub const KIND_PLATFORM: &str = "platform.install";
pub const KIND_PLUGIN: &str = "plugin.install";

/// The shipped restore script, embedded so the copy written to the device cannot drift from
/// the file in the repository. Same reason `package.rs` embeds the launcher.
pub const RESTORE_SH: &str = include_str!("../integrations/toolya/restore.sh");
/// Name of the digest list the restore script re-checks its own payload against.
pub const EXPECT: &str = "backup.sha";
/// Fixed order: the loader first, `manifest.json` last, matching `device.rs`'s install order.
pub const ITEMS: [(&str, &str, &str); 3] = [
    ("natartos_loader.so", LOADER, "0644"),
    ("inject.sh", LAUNCHER, "0755"),
    ("manifest.json", MANIFEST, "0644"),
];

/// Why a backup or a restore was refused. Every variant carries the fact that decided it, so
/// the wire message names the file rather than saying "backup failed".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    TxidInvalid(String),
    UnsafePath(String),
    Unparsable(String),
    Missing(String),
    HashMismatch {
        name: String,
        expected: String,
        actual: String,
    },
    ManifestMalformed(String),
    Unverified(String),
    Stale {
        txid: String,
        observed: String,
    },
    /// The watchdog's decision does not allow a restore: the text is that decision's own line.
    NotPermitted(String),
}

impl Refusal {
    /// One line for the wire and for `restore.sh`, naming the file and both values.
    pub fn reason(&self) -> String {
        match self {
            Self::TxidInvalid(txid) => format!("Transaction id {txid:?} is not a backup name"),
            Self::UnsafePath(path) => format!("Backup path {path:?} is outside the backup root"),
            Self::Unparsable(line) => {
                format!("Device backup returned an unreadable line: {line:?}")
            }
            Self::Missing(what) => format!("Backup item is missing: {what}"),
            Self::HashMismatch {
                name,
                expected,
                actual,
            } => format!(
                "Backup of {name} did not verify: recorded {expected}, read back {actual}"
            ),
            Self::ManifestMalformed(why) => {
                format!("Backed-up manifest.json is not a well-formed NATARTOS package: {why}")
            }
            Self::Unverified(txid) => {
                format!("Backup {txid} is not a verified transaction")
            }
            Self::Stale { txid, observed } => format!(
                "Backup {txid} does not describe this headset: manifest on device is {observed}"
            ),
            Self::NotPermitted(why) => format!("Restore refused by the boot-counter state: {why}"),
        }
    }
}

/// One backed-up file: where it came from, where the copy is, and the hash of both.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RecordItem {
    pub name: String,
    pub device_path: String,
    pub backup_path: String,
    /// `false` for a file that did not exist before the transaction, e.g. the first install.
    pub present: bool,
    /// Hash of the copy, computed on the device and re-checked on the host.
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub bytes: u64,
}

/// A directory entry captured by the transaction, with its hash.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Listed {
    pub path: String,
    pub sha256: String,
}

/// One file the transaction meant to write, so a half-finished install can be completed rather
/// than only undone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Intended {
    pub device_path: String,
    pub sha256: String,
}

/// `/data/.natartos_backup/<txid>/record.json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Record {
    pub schema: u32,
    pub txid: String,
    pub kind: String,
    pub created_unix: u64,
    pub items: Vec<RecordItem>,
    #[serde(default)]
    pub mods: Vec<Listed>,
    #[serde(default)]
    pub enabled: Vec<Listed>,
    /// `/data/.natartos_disabled` as it was before the transaction touched it.
    pub safe_flag: bool,
    /// The four counter bytes as hex, or empty when the file did not exist.
    #[serde(default)]
    pub bootcount: String,
    /// Hash of the installed `manifest.json` before the transaction, empty when absent.
    #[serde(default)]
    pub manifest_sha256: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub intended: Vec<Intended>,
    /// Set only when every read-back matched. A `false` record is never restored or pruned.
    pub verified: bool,
}

/// One shell step, with the reason it sits where it sits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub phase: Phase,
    pub script: String,
    pub why: &'static str,
}

/// The restore order. The sequence is the safety property, so it is a type, not a comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// `touch /data/.natartos_disabled` before anything the launcher reads is touched.
    StopLauncher,
    /// `natartos_loader.so`: the one genuinely unbootable write (B-1).
    RestoreLoader,
    /// `inject.sh`: what the boot integration execs (B-2).
    RestoreLauncher,
    /// `manifest.json` last: the registry the loader reads.
    RestoreManifest,
    /// Read all three back and compare before claiming anything.
    Verify,
    /// Zero the counter so a failed transaction leaves no phantom pending boot.
    ClearBootcount,
    /// Remove the flag only once the tree on disk is provably the recorded one.
    LeaveSafeMode,
}

/// Whether a backup still describes the headset it is about to overwrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Staleness {
    /// The manifest on the device is the one this transaction backed up: restore is idempotent.
    Matches,
    /// The manifest on the device is one this transaction wrote: restore is the undo.
    InProgress,
    /// Neither. Restoring would silently downgrade a later, good install.
    Foreign(String),
}

/// A transaction id: fixed prefix, unix seconds, in-process sequence. Path- and shell-safe.
pub fn txid(now_unix: u64, seq: u64) -> String {
    format!("tx-{now_unix}-{seq}")
}

/// `[a-z0-9-]`, prefix-pinned, bounded. Used to refuse a txid before it reaches a shell.
pub fn valid_txid(txid: &str) -> bool {
    !txid.is_empty()
        && txid.len() <= 40
        && txid.starts_with("tx-")
        && txid.as_bytes().last().is_some_and(u8::is_ascii_digit)
        && txid
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `/data/.natartos_backup/<txid>` for a valid txid.
pub fn dir(txid: &str) -> String {
    format!("{ROOT}/{txid}")
}

/// `<dir>/<txid>/<name>` for one of [`ITEMS`].
pub fn item_path(txid: &str, name: &str) -> String {
    format!("{}/{name}", dir(txid))
}

/// Where a pushed file may land: inside one transaction directory, or the restore script.
/// Checked structurally rather than by prefix alone, so `..` and a redirected component cannot
/// pass. `device.rs` runs this before any write to `/data`.
pub fn allowed_path(path: &str) -> bool {
    // The root itself is created, not written through: `mkdir -p ROOT` is the first step of
    // every backup, and a directory has no contents to smuggle.
    if path == ROOT || path == RESTORE_SCRIPT {
        return true;
    }
    let Some(rest) = path.strip_prefix(ROOT) else {
        return false;
    };
    let Some(rest) = rest.strip_prefix('/') else {
        return false;
    };
    let mut parts = rest.split('/');
    let Some(txid) = parts.next() else {
        return false;
    };
    if !valid_txid(txid) {
        return false;
    }
    let mut seen = 0;
    for part in parts {
        if part.is_empty()
            || part == "."
            || part == ".."
            || !part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        {
            return false;
        }
        seen += 1;
    }
    // A bare transaction directory is legal: `mkdir -p` needs it.
    seen <= 1
}

/// The steps that build `<dir>`: create, copy with a hash on each side, then the listings and
/// the two state files. The copy step prints one `ITEM` line per file so the host reads back
/// what the device computed instead of trusting that `cp` worked.
pub fn backup_steps(txid: &str) -> Result<Vec<Step>, Refusal> {
    if !valid_txid(txid) {
        return Err(Refusal::TxidInvalid(txid.to_owned()));
    }
    let directory = dir(txid);
    let mut copy = String::new();
    for (name, device_path, _) in ITEMS {
        let copy_path = item_path(txid, name);
        // The hash on each side of the copy is the whole point: `cp` succeeding says nothing
        // about the bytes, and the source is about to be overwritten.
        copy.push_str(&format!(
            "if [ -e {device_path} ]; then b=$(sha256sum {device_path} | cut -d' ' -f1); \
cp -f {device_path} {copy_path} && sync && a=$(sha256sum {copy_path} | cut -d' ' -f1) && \
printf 'ITEM {name} 1 %s %s\\n' \"$b\" \"$a\"; \
else printf 'ITEM {name} 0 - -\\n'; fi; "
        ));
    }
    Ok(vec![
        Step {
            phase: Phase::StopLauncher,
            script: format!("mkdir -p {directory} && [ ! -L {directory} ] && [ -d {directory} ]"),
            why: "The directory must exist and must not be a symlink before anything is copied \
into it; a redirected backup root would put the payload somewhere the restore cannot find.",
        },
        Step {
            phase: Phase::RestoreLoader,
            script: copy,
            why: "Hash the source, copy, hash the copy. A copy that does not match its source \
refuses the install, and the source hash is what a later read-back is compared against.",
        },
        Step {
            phase: Phase::Verify,
            script: format!(
                "for f in /vendor/natartos/mods/*.so; do [ -f \"$f\" ] || continue; \
printf 'MOD %s %s\\n' \"$(sha256sum \"$f\" | cut -d' ' -f1)\" \"$f\"; done; \
for f in /vendor/natartos/enabled/*; do [ -e \"$f\" ] || continue; \
printf 'ENABLED %s %s\\n' \"$(sha256sum \"$f\" | cut -d' ' -f1)\" \"$f\"; done; \
if [ -e {DISABLED} ]; then printf 'FLAG 1\\n'; else printf 'FLAG 0\\n'; fi; \
if [ -e {BOOTCOUNT} ]; then printf 'BOOT %s\\n' \"$(od -An -tx1 {BOOTCOUNT} | tr -d ' \\n')\"; \
else printf 'BOOT absent\\n'; fi; \
if [ -e {MANIFEST} ]; then printf 'MANIFEST %s\\n' \"$(sha256sum {MANIFEST} | cut -d' ' -f1)\"; \
else printf 'MANIFEST absent\\n'; fi"
            ),
            why: "The listings are what detect what a failed transaction added, and the flag \
plus counter are the state a restore has to put back rather than guess at.",
        },
    ])
}

/// Copy step names in the order [`backup_steps`] writes them, for the host to interpret.
pub fn item_names() -> Vec<&'static str> {
    ITEMS.iter().map(|(name, _, _)| *name).collect()
}

/// Device `ITEM` lines, as printed by the copy step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    pub name: String,
    pub present: bool,
    pub source_sha256: String,
    pub copy_sha256: String,
}

/// Parse the copy step's output. Strict: a line that is not an `ITEM` record refuses the
/// backup, because an unreadable read-back is not evidence that the copy is good.
pub fn parse_copied(output: &str) -> Result<Vec<Copied>, Refusal> {
    let mut copied = Vec::new();
    for line in output.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(rest) = line.strip_prefix("ITEM ") {
            let mut parts = rest.split(' ');
            let (Some(name), Some(present), Some(source), Some(copy)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                return Err(Refusal::Unparsable(line.to_owned()));
            };
            if parts.next().is_some() {
                return Err(Refusal::Unparsable(line.to_owned()));
            }
            let give = || Refusal::Unparsable(line.to_owned());
            let present = match present {
                "1" => true,
                "0" => false,
                _ => return Err(give()),
            };
            if present && (!valid_hash(source) || !valid_hash(copy)) {
                return Err(give());
            }
            if !present && (source != "-" || copy != "-") {
                return Err(give());
            }
            copied.push(Copied {
                name: name.to_owned(),
                present,
                source_sha256: if present { source.into() } else { String::new() },
                copy_sha256: if present { copy.into() } else { String::new() },
            });
        } else if line.starts_with("MOD ") || line.starts_with("ENABLED ") || line.starts_with("FLAG ")
            || line.starts_with("BOOT ") || line.starts_with("MANIFEST ")
        {
            // The listing step prints on the same shell; it is parsed separately.
            continue;
        } else {
            return Err(Refusal::Unparsable(line.to_owned()));
        }
    }
    for (name, _, _) in ITEMS {
        if !copied.iter().any(|item| item.name == name) {
            return Err(Refusal::Missing(name.to_owned()));
        }
    }
    Ok(copied)
}

/// The pair gate: every copy must equal the source it was taken from. A `cp` that returned 0
/// over a full or half-written filesystem produces a copy that is the wrong length, and the
/// source is overwritten by the install that follows — so a mismatched pair means there is no
/// backup to fall back to and the install must not start. Checked here, on the parsed pair,
/// before the record is built: the record carries only the copy's digest, which on its own
/// would look like a perfectly good backup.
pub fn copies_match_sources(copied: &[Copied]) -> Result<(), Refusal> {
    for item in copied.iter().filter(|item| item.present) {
        if item.source_sha256 != item.copy_sha256 {
            return Err(Refusal::HashMismatch {
                name: item.name.clone(),
                expected: item.source_sha256.clone(),
                actual: item.copy_sha256.clone(),
            });
        }
    }
    Ok(())
}

/// The listings and state the second step prints.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Observed {
    pub mods: Vec<Listed>,
    pub enabled: Vec<Listed>,
    pub safe_flag: Option<bool>,
    pub bootcount: Option<String>,
    pub manifest_sha256: Option<String>,
}

/// Parse `MOD`/`ENABLED`/`FLAG`/`BOOT`/`MANIFEST`. Any leftover line is a refusal: a garbled
/// read-back must not be read as "nothing there", because that is how a tree gets restored over.
pub fn parse_observed(output: &str) -> Result<Observed, Refusal> {
    let mut observed = Observed::default();
    for line in output.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (tag, rest) = line.split_once(' ').unwrap_or((line, ""));
        match tag {
            "MOD" | "ENABLED" => {
                let (hash, path) = rest.split_once(' ').ok_or_else(|| Refusal::Unparsable(line.to_owned()))?;
                if !valid_hash(hash) || !path.starts_with("/vendor/natartos/") {
                    return Err(Refusal::UnsafePath(path.to_owned()));
                }
                let entry = Listed {
                    path: path.to_owned(),
                    sha256: hash.to_owned(),
                };
                if tag == "MOD" {
                    observed.mods.push(entry);
                } else {
                    observed.enabled.push(entry);
                }
            }
            "FLAG" => {
                observed.safe_flag = Some(match rest {
                    "1" => true,
                    "0" => false,
                    _ => return Err(Refusal::Unparsable(line.to_owned())),
                });
            }
            "BOOT" => {
                observed.bootcount = Some(match rest {
                    "absent" => String::new(),
                    hex if hex.len() == 8 && hex.bytes().all(|b| b.is_ascii_hexdigit()) => {
                        hex.to_owned()
                    }
                    _ => return Err(Refusal::Unparsable(line.to_owned())),
                });
            }
            "MANIFEST" => {
                observed.manifest_sha256 = Some(match rest {
                    "absent" => String::new(),
                    hash if valid_hash(hash) => hash.to_owned(),
                    _ => return Err(Refusal::Unparsable(line.to_owned())),
                });
            }
            _ => return Err(Refusal::Unparsable(line.to_owned())),
        }
    }
    if observed.safe_flag.is_none() {
        return Err(Refusal::Unparsable("no FLAG line".into()));
    }
    if observed.bootcount.is_none() {
        return Err(Refusal::Unparsable("no BOOT line".into()));
    }
    Ok(observed)
}

/// Parse a manifest and prove it is a NATARTOS package rather than a truncated copy.
pub fn parse_manifest(bytes: &[u8]) -> Result<Manifest, Refusal> {
    let manifest: Manifest = serde_json::from_slice(bytes)
        .map_err(|cause| Refusal::ManifestMalformed(cause.to_string()))?;
    if !package::conforming(&manifest) {
        return Err(Refusal::ManifestMalformed(
            "schema, version, loader path or launcher entry does not conform".into(),
        ));
    }
    Ok(manifest)
}

/// The gate the whole transaction hangs on: every recorded hash must equal what the device read
/// back, and a present manifest must parse. Called by `device.rs` before it reports success and
/// therefore before the install is allowed to touch `/vendor`.
pub fn verify(record: &Record, manifest_bytes: Option<&[u8]>) -> Result<(), Refusal> {
    if !valid_txid(&record.txid) {
        return Err(Refusal::TxidInvalid(record.txid.clone()));
    }
    if record.items.len() != ITEMS.len() {
        return Err(Refusal::Missing(format!(
            "{} of {} items",
            record.items.len(),
            ITEMS.len()
        )));
    }
    for (name, device_path, _) in ITEMS {
        let item = record
            .items
            .iter()
            .find(|item| item.name == name)
            .ok_or_else(|| Refusal::Missing(name.to_owned()))?;
        if item.device_path != device_path {
            return Err(Refusal::UnsafePath(item.device_path.clone()));
        }
        if item.backup_path != item_path(&record.txid, name) {
            return Err(Refusal::UnsafePath(item.backup_path.clone()));
        }
        if item.present && !valid_hash(&item.sha256) {
            return Err(Refusal::HashMismatch {
                name: name.to_owned(),
                expected: item.sha256.clone(),
                actual: "not a sha256".into(),
            });
        }
        if !item.present && !item.sha256.is_empty() {
            return Err(Refusal::HashMismatch {
                name: name.to_owned(),
                expected: "absent".into(),
                actual: item.sha256.clone(),
            });
        }
    }
    let manifest_item = record
        .items
        .iter()
        .find(|item| item.name == "manifest.json")
        .ok_or_else(|| Refusal::Missing("manifest.json".into()))?;
    match (manifest_item.present, manifest_bytes) {
        (true, Some(bytes)) => {
            parse_manifest(bytes)?;
            let actual = probe::sha256(bytes);
            if actual != manifest_item.sha256 {
                return Err(Refusal::HashMismatch {
                    name: "manifest.json".into(),
                    expected: manifest_item.sha256.clone(),
                    actual,
                });
            }
        }
        (true, None) => return Err(Refusal::Missing("manifest.json bytes".into())),
        (false, _) => {}
    }
    Ok(())
}

/// What the transaction means to write, taken from the staged manifest it is about to install.
/// The manifest itself is included: it is written last and its hash is how a later restore
/// recognises a half-finished install.
pub fn intent_from_staged_manifest(bytes: &[u8]) -> Result<Vec<Intended>, Refusal> {
    let manifest = parse_manifest(bytes)?;
    let mut intended: Vec<Intended> = std::iter::once(&manifest.loader)
        .chain(&manifest.files)
        .chain(&manifest.mods)
        .map(|reference| Intended {
            device_path: reference.device_path.clone(),
            sha256: reference.sha256.clone(),
        })
        .collect();
    intended.push(Intended {
        device_path: MANIFEST.to_owned(),
        sha256: probe::sha256(bytes),
    });
    Ok(intended)
}

/// What a plugin push means to write: every staged file lands under `mods/`.
pub fn intent_from_staged_files(files: &[(String, String)]) -> Vec<Intended> {
    files
        .iter()
        .map(|(name, sha256)| Intended {
            device_path: format!("/vendor/natartos/mods/{name}"),
            sha256: sha256.clone(),
        })
        .collect()
}

/// The restore order, as scripts. `device.rs` runs them in this order and so does
/// [`RESTORE_SH`]; the sequence is asserted in the tests because it is the safety property.
pub fn restore_steps(record: &Record) -> Result<Vec<Step>, Refusal> {
    if !valid_txid(&record.txid) {
        return Err(Refusal::TxidInvalid(record.txid.clone()));
    }
    let item = |name: &str| -> Result<&RecordItem, Refusal> {
        record
            .items
            .iter()
            .find(|item| item.name == name)
            .ok_or_else(|| Refusal::Missing(name.to_owned()))
    };
    // Put one file back, or remove it when the transaction recorded that it was not there.
    let restore = |name: &str, mode: &str| -> Result<String, Refusal> {
        let item = item(name)?;
        if !allowed_path(&item.backup_path) {
            return Err(Refusal::UnsafePath(item.backup_path.clone()));
        }
        Ok(if item.present {
            format!(
                "cp -f {} {} && chmod {mode} {} && sync",
                item.backup_path, item.device_path, item.device_path
            )
        } else {
            format!("rm -f {} && sync", item.device_path)
        })
    };
    // Compare each path against the hash the backup recorded, and print both sides.
    let mut verify = String::new();
    for (name, device_path, _) in ITEMS {
        let item = item(name)?;
        verify.push_str(&if item.present {
            format!(
                "a=$(sha256sum {device_path} | cut -d' ' -f1); \
printf 'VERIFY {name} %s %s\\n' {} \"$a\"; [ \"$a\" = {} ] || exit 3; ",
                item.sha256, item.sha256
            )
        } else {
            format!("[ ! -e {device_path} ] || exit 3; printf 'VERIFY {name} absent\\n'; ")
        });
    }
    Ok(vec![
        Step {
            phase: Phase::StopLauncher,
            script: "[ ! -L /data/.natartos_disabled ] && touch /data/.natartos_disabled && sync".into(),
            why: "First, before anything the launcher reads: the display process must not be \
started with a half-restored tree, and if the restore dies here the headset still boots into \
safe mode rather than into a broken loader.",
        },
        Step {
            phase: Phase::RestoreLoader,
            script: restore("natartos_loader.so", "0644")?,
            why: "The loader is the one genuinely unbootable write (B-1), so it goes back first \
and is synced before the next file is touched.",
        },
        Step {
            phase: Phase::RestoreLauncher,
            script: restore("inject.sh", "0755")?,
            why: "inject.sh is what the boot integration execs (B-2); it is restored second and \
synced, so a cut between the two files still leaves a loader with its launcher.",
        },
        Step {
            phase: Phase::RestoreManifest,
            script: restore("manifest.json", "0644")?,
            why: "manifest.json last, matching the install order in device.rs:154: the registry \
must never name a file that has not landed yet.",
        },
        Step {
            phase: Phase::Verify,
            script: verify.trim_end().to_owned(),
            why: "Read all three back and compare with the recorded hashes. Nothing below this \
line runs against a tree that does not match the backup.",
        },
        Step {
            phase: Phase::ClearBootcount,
            script: format!("[ ! -L {BOOTCOUNT} ] && printf '\\000\\000\\000\\000' > {BOOTCOUNT} && sync"),
            why: "The counter is zeroed only after the tree verified, so a restore that failed \
verification leaves the pending boot visible instead of hiding it.",
        },
        Step {
            phase: Phase::LeaveSafeMode,
            script: format!("[ ! -L {DISABLED} ] && rm -f {DISABLED} && sync"),
            why: "The flag is removed last and only after verification and the zeroed counter: \
every earlier failure has to leave the headset in safe mode.",
        },
    ])
}

/// Select the transaction a restore is allowed to run, refusing an unknown or unverified id.
pub fn select<'a>(records: &'a [Record], txid: &str) -> Result<&'a Record, Refusal> {
    if !valid_txid(txid) {
        return Err(Refusal::TxidInvalid(txid.to_owned()));
    }
    let record = records
        .iter()
        .find(|record| record.txid == txid)
        .ok_or_else(|| Refusal::Missing(format!("backup {txid}")))?;
    if !record.verified {
        return Err(Refusal::Unverified(txid.to_owned()));
    }
    Ok(record)
}

/// Whether the backup still describes what is on the headset. `Foreign` is the stale case: the
/// manifest present is neither the one that was backed up nor one this transaction wrote, so
/// restoring would silently overwrite a later install.
pub fn staleness(record: &Record, current_manifest_sha: Option<&str>) -> Staleness {
    let current = current_manifest_sha.unwrap_or("");
    if current == record.manifest_sha256 {
        return Staleness::Matches;
    }
    if !current.is_empty()
        && record
            .intended
            .iter()
            .any(|intent| intent.device_path == MANIFEST && intent.sha256 == current)
    {
        return Staleness::InProgress;
    }
    Staleness::Foreign(current.to_owned())
}

/// Transaction ids whose directories may be deleted: verified, newest first beyond `keep`.
/// An unverified record is never returned — a failed transaction is the one whose evidence
/// matters most, and deleting it would also delete what a restore would need.
pub fn retention(records: &[Record], keep: usize) -> Vec<String> {
    let mut verified: Vec<&Record> = records
        .iter()
        .filter(|record| record.verified && valid_txid(&record.txid))
        .collect();
    verified.sort_by(|a, b| {
        b.created_unix
            .cmp(&a.created_unix)
            .then_with(|| b.txid.cmp(&a.txid))
    });
    verified
        .iter()
        .skip(keep)
        .map(|record| record.txid.clone())
        .collect()
}

/// The boot counter as the device reports it. Three cases, and only one of them is zero.
///
/// `Absent` and `Unreadable` are deliberately separate values. The loader creates the file on its
/// first launch and opens it `O_CREAT` every time (`natartos_loader.c:198`, written at `:427`), so
/// a path that is not there has never counted, while a path that exists and did not read back as
/// four bytes is a torn write — evidence of exactly the failure the counter records. Reading the
/// second as the first is how a pending boot gets hidden, which is the one thing the gate in
/// `dispatch.rs` exists to prevent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counter {
    /// `/data/.natartos_bootcount` does not exist.
    Absent,
    /// Four little-endian bytes, the only width the status path accepts.
    Value(u32),
    /// The path exists and did not read back as four bytes.
    Unreadable,
}

impl Counter {
    /// From the bytes a `pull` returned, or `None` when the path is absent.
    pub fn observed(bytes: Option<&[u8]>) -> Self {
        let Some(bytes) = bytes else {
            return Self::Absent;
        };
        match <[u8; 4]>::try_from(bytes) {
            Ok(four) => Self::Value(u32::from_le_bytes(four)),
            Err(_) => Self::Unreadable,
        }
    }

    /// The three-valued answer the gate consumes: `false` clear, `true` pending, `None` unknown.
    /// An absent path is `false` — `clear_boot` in `device.rs` reads it that way — and only
    /// `Unreadable` is `None`, because only `Unreadable` is a device that answered something we
    /// could not read rather than a device that was never asked.
    pub fn pending(&self) -> Option<bool> {
        match self {
            Self::Absent => Some(false),
            Self::Value(count) => Some(*count != 0),
            Self::Unreadable => None,
        }
    }
}

/// What the loader's own status word says about the last launch. The word is written from its
/// constructor and its health thread (`natartos_loader.c:207`, `:431`, `:440`, `:457`,
/// `:252-255`) and read back by `protocol::loader_state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boot {
    /// `healthy` or `healthy-alive`: the process passed thirty seconds and cleared the counter.
    Completed,
    /// `active`: the mods loaded and the health thread has not slept yet, so a pending count is
    /// this launch's own and there is nothing to repair.
    InFlight,
    /// `safe` or `error`, and `failed` as `protocol::loader_state` renames the second. The loader
    /// runs and stops, on purpose or on a failure.
    Stopped,
    /// No status file, an unreadable one, or a word this build does not know.
    Unknown,
}

impl Boot {
    /// Map a `loader_state` word to a verdict. Anything unrecognised is [`Boot::Unknown`], never
    /// [`Boot::Stopped`]: a word we cannot read is not the loader saying it stopped.
    pub fn from_status(word: Option<&str>) -> Self {
        match word {
            Some("healthy" | "healthy-alive") => Self::Completed,
            Some("active") => Self::InFlight,
            // `loader_state` maps the file's own `error` to `failed`; both words are accepted so a
            // caller that read the file directly is not silently graded `Unknown`.
            Some("safe" | "error" | "failed") => Self::Stopped,
            _ => Self::Unknown,
        }
    }
}

/// The newest transaction a restore is allowed to run, as [`select`] and [`staleness`] resolve it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Previous {
    /// `/data/.natartos_backup` holds no transaction at all: a first install, or a wiped `/data`.
    None,
    /// Transactions exist and none reached `"verified": true`, so [`select`] refuses all of them.
    Unverified,
    /// A verified transaction whose record still describes the headset: [`select`] accepted it and
    /// [`staleness`] did not answer `Foreign`. The id is what [`RESTORE_SCRIPT`] takes.
    Restorable(String),
}

/// The one observation that stopped the wider action, so the wire can name it instead of saying
/// "recovery failed".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The counter file exists and is not four bytes.
    CounterUnreadable,
    /// No transaction directory at all.
    NoBackup,
    /// Transaction directories exist and none of them verified.
    BackupUnverified,
}

impl Why {
    /// One line, naming the fact rather than the outcome.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::CounterUnreadable => {
                "Boot count is present but is not four bytes: nothing here can be written on this reading"
            }
            Self::NoBackup => "No backup transaction exists, so there is no tree to put back",
            Self::BackupUnverified => {
                "Backups exist and none verified, so none of them is a restore source"
            }
        }
    }
}

/// The one thing the watchdog may do next. Every variant is a complete instruction: the caller
/// runs it or reports it, and none of them leaves a second choice open.
///
/// The three that touch the tree are prefixes of one ordered script set, [`restore_steps`]:
/// `Heal` runs all of it and then starts; `Repair` stops before [`Phase::LeaveSafeMode`];
/// `Escalated` stops before [`Phase::ClearBootcount`]. That is why the order lives in a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Counter clear, no flag, a boot that finished. Nothing to write.
    Idle,
    /// Safe mode on with a clear counter: someone's switch, or a [`Action::SafeOnly`] that ran.
    Held,
    /// A launch is inside its thirty seconds, so the pending count is its own. Read again later.
    Wait,
    /// Nothing is written: this reading cannot decide anything on its own.
    Refused(Why),
    /// Restore, verify, zero the counter, clear the flag, start, wait for health.
    Heal { txid: String },
    /// Restore and verify, zero the counter, leave safe mode on, do not start.
    Repair { txid: String },
    /// No usable backup: flag on, counter zeroed, mods stopped. A working headset, not a brick.
    SafeOnly(Why),
    /// Two incomplete boots, so the automatic clear is spent: restore when a verified backup
    /// exists, leave the flag and the counter as they stand, never start.
    Escalated { backup: Option<String> },
}

impl Action {
    /// One line for the wire: what will be done, or why nothing will be.
    pub fn reason(&self) -> String {
        match self {
            Self::Idle => "Boot count is clear and no flag is set: nothing is pending".into(),
            Self::Held => "Safe mode is on with a clear boot count: the mods stay stopped".into(),
            Self::Wait => {
                "The pending count belongs to a launch inside its 30 s health window: read again"
                    .into()
            }
            Self::Refused(why) => why.reason().into(),
            Self::Heal { txid } => format!("Restoring {txid}, then starting and waiting for health"),
            Self::Repair { txid } => {
                format!("Restoring {txid} and zeroing the count; safe mode stays on")
            }
            Self::SafeOnly(why) => {
                format!("{}: safe mode on, count zeroed, mods not running", why.reason())
            }
            Self::Escalated {
                backup: Some(txid),
            } => format!("Two incomplete boots: restoring {txid} only, never starting"),
            Self::Escalated { backup: None } => {
                "Two incomplete boots and no verified backup: safe mode on, count left pending, \
a confirmed recover is required"
                    .into()
            }
        }
    }
}

/// What the watchdog may do, decided from what it observed and nothing else.
///
/// The order of the arms is the safety property, not a preference: an unreadable counter refuses
/// before any other reading can act, a launch still inside its window is waited out before the
/// counter is called pending, and a second incomplete boot never reaches the arm that starts the
/// mods again. Every refusal is a value — there is no path here that panics on a device's answer.
///
/// [`Boot::Completed`], [`Boot::Stopped`] and [`Boot::Unknown`] take the same arm on purpose: they
/// are kept apart as evidence — "the loader finished", "the loader stopped", "we could not ask" —
/// and only [`Boot::InFlight`] changes the decision. `Completed` beside a pending count is a stale
/// word: the loader writes `active` only after `load_mods` returns, so a launch that died inside it
/// leaves the previous word in place, and the counter is the record that wins.
pub fn next_action(flag: bool, counter: Counter, previous: &Previous, boot: Boot) -> Action {
    match counter {
        Counter::Unreadable => Action::Refused(Why::CounterUnreadable),
        Counter::Absent | Counter::Value(0) => {
            if flag {
                Action::Held
            } else {
                Action::Idle
            }
        }
        Counter::Value(count) => {
            if boot == Boot::InFlight {
                return Action::Wait;
            }
            let backup = match previous {
                Previous::Restorable(txid) => Some(txid.clone()),
                Previous::None | Previous::Unverified => None,
            };
            if count >= 2 {
                return Action::Escalated { backup };
            }
            match previous {
                // The mods are already stopped by the flag, so a restore here is a repair and not
                // an invitation: starting them would turn someone's safe mode off for them.
                Previous::Restorable(txid) if flag => Action::Repair { txid: txid.clone() },
                Previous::Restorable(txid) => Action::Heal { txid: txid.clone() },
                Previous::None => Action::SafeOnly(Why::NoBackup),
                Previous::Unverified => Action::SafeOnly(Why::BackupUnverified),
            }
        }
    }
}

/// The restore steps an [`Action`] permits, and nothing else. This is the one place a restore is
/// cut to the state the watchdog observed: a caller that holds an `Action` asks here instead of
/// slicing [`restore_steps`] itself.
///
/// `Heal` runs the whole order; `Repair` stops before [`Phase::LeaveSafeMode`] (the flag was not
/// ours to clear); `Escalated` with a verified backup stops before [`Phase::ClearBootcount`] (the
/// automatic clear is spent). Every other action is a refusal, because none of them describes a
/// tree that should be written: `Idle`/`Held` have nothing pending, `Wait` would race the launch
/// that is about to clear its own counter, `Refused` could not read the counter, and `SafeOnly` /
/// `Escalated { backup: None }` have no verified source to restore from. A refusal is a value;
/// no step is produced, so no caller can run a partial list by accident.
pub fn restore_for(action: &Action, record: &Record) -> Result<Vec<Step>, Refusal> {
    let stop_before = match action {
        Action::Heal { txid } | Action::Repair { txid } | Action::Escalated { backup: Some(txid) }
            if *txid != record.txid =>
        {
            return Err(Refusal::NotPermitted(format!(
                "the decision names {txid}, not {}",
                record.txid
            )));
        }
        Action::Heal { .. } => None,
        Action::Repair { .. } => Some(Phase::LeaveSafeMode),
        Action::Escalated { backup: Some(_) } => Some(Phase::ClearBootcount),
        other => return Err(Refusal::NotPermitted(other.reason())),
    };
    if !record.verified {
        return Err(Refusal::Unverified(record.txid.clone()));
    }
    let mut steps = restore_steps(record)?;
    if let Some(stop) = stop_before {
        let cut = steps
            .iter()
            .position(|step| step.phase == stop)
            .unwrap_or(steps.len());
        steps.truncate(cut);
    }
    Ok(steps)
}

/// Transaction ids that may be deleted right now. Empty unless the headset is provably at rest:
/// counter readable and zero, and no safe flag.
///
/// The work order's retention rule is "delete older ones only after a successful health
/// confirmation, never during a failure" (`F-safe-install.md` §4). A pending counter, an
/// unreadable one, or a flag that is on all mean the last boot is not confirmed good, and the
/// newest verified transaction is the restore source for exactly that state — so nothing is
/// pruned, whatever [`retention`] would say about its age. Within the allowed state, `protect`
/// names transactions that are never returned (the one a pending decision named).
pub fn prune(
    records: &[Record],
    keep: usize,
    flag: bool,
    counter: Counter,
    protect: Option<&str>,
) -> Vec<String> {
    if flag || counter.pending() != Some(false) {
        return Vec::new();
    }
    retention(records, keep)
        .into_iter()
        .filter(|txid| Some(txid.as_str()) != protect)
        .collect()
}

/// Whether a boot may be called healthy. Stricter than [`Counter::pending`] on purpose: it needs a
/// counter the loader actually wrote as zero (`Value(0)`, W-2) **and** a status word saying the
/// process survived. A non-zero counter is never healthy, an unreadable one is not healthy, and an
/// *absent* one is not healthy either — the file is created by the first launch (W-1), so an
/// absent file means no launch counted at all, which is not the same as one that completed.
pub fn healthy(counter: Counter, boot: Boot) -> bool {
    counter == Counter::Value(0) && boot == Boot::Completed
}

/// Whatever is running device shell scripts. Same shape as [`crate::exec_probe::Shell`] — a
/// script in, its stdout out, an error when the command did not come back cleanly — because the
/// two are the same job on the same channel and a second vocabulary would only invite a caller to
/// hand the backup a channel the probe would reject.
pub trait Shell {
    fn run(&mut self, script: &str) -> Result<String, String>;
}

/// A completed backup: the id the restore needs, the record to publish, and the pairs it was
/// built from, so a caller can report what it saw instead of only that it worked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    pub txid: String,
    pub record: Record,
    pub copied: Vec<Copied>,
    pub steps: Vec<Step>,
}

/// Take the backup through `shell`, refusing rather than returning a half-verified record.
///
/// Three gates, and each one exists because the obvious cheaper check does not work:
///
/// - the copy step prints a hash of the source and of the copy, and [`copies_match_sources`]
///   refuses when they differ. `cp` returning 0 says nothing about the bytes;
/// - the listing step is what detects files the transaction did not expect, and the flag and
///   counter are the state a restore has to put back rather than guess at;
/// - [`verify`] re-reads the record against what the device reported, so a record that reaches
///   the device is one that already matched.
///
/// Writing the record and [`RESTORE_SH`] to the device is the caller's job: those are file
/// transfers, not shell, and a script that has to quote an arbitrary path is a script that can be
/// made to run a second command.
pub fn run_backup(
    shell: &mut dyn Shell,
    now_unix: u64,
    seq: u64,
    kind: &str,
    version: &str,
    manifest_bytes: Option<&[u8]>,
) -> Result<Backup, Refusal> {
    let txid = txid(now_unix, seq);
    if !valid_txid(&txid) {
        return Err(Refusal::TxidInvalid(txid));
    }
    let steps = backup_steps(&txid)?;
    let mut output = Vec::with_capacity(steps.len());
    for step in &steps {
        // A step that fails is not retried: the device is in a state nobody has described, and
        // carrying on would copy the wrong tree into a directory a restore trusts.
        let text = shell
            .run(&step.script)
            .map_err(|why| Refusal::Unparsable(why.trim().to_owned()))?;
        output.push(text);
    }
    // `backup_steps` fixes the order, so these indices are the phases, not a guess: [0] is the
    // directory, [1] the copy that prints `ITEM`, [2] the listings and the state files.
    let copied = parse_copied(&output[1])?;
    copies_match_sources(&copied)?;
    let observed = parse_observed(&output[2])?;

    let record = Record {
        schema: 1,
        txid: txid.clone(),
        kind: kind.to_owned(),
        created_unix: now_unix,
        items: copied
            .iter()
            .map(|item| {
                let (name, device_path, _) = ITEMS
                    .iter()
                    .find(|(name, _, _)| *name == item.name)
                    .copied()
                    .ok_or_else(|| Refusal::Missing(item.name.clone()))?;
                Ok(RecordItem {
                    name: name.to_owned(),
                    device_path: device_path.to_owned(),
                    backup_path: item_path(&txid, name),
                    present: item.present,
                    // The copy's digest, not the source's: the copy is what a restore reads, and
                    // the pair check above already proved the two are the same bytes.
                    sha256: item.copy_sha256.clone(),
                    bytes: 0,
                })
            })
            .collect::<Result<Vec<RecordItem>, Refusal>>()?,
        mods: observed.mods.clone(),
        enabled: observed.enabled.clone(),
        safe_flag: observed
            .safe_flag
            .ok_or_else(|| Refusal::Unparsable("no FLAG line".into()))?,
        bootcount: observed.bootcount.clone().unwrap_or_default(),
        manifest_sha256: observed.manifest_sha256.clone().unwrap_or_default(),
        version: version.to_owned(),
        intended: manifest_bytes
            .map(intent_from_staged_manifest)
            .transpose()?
            .unwrap_or_default(),
        verified: false,
    };
    verify(&record, manifest_bytes)?;
    Ok(Backup {
        txid,
        record: Record {
            verified: true,
            ..record
        },
        copied,
        steps,
    })
}


#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TXID: &str = "tx-1790000000-1";

    fn manifest_bytes() -> Vec<u8> {
        let loader = {
            let mut bytes = vec![0u8; 64];
            bytes[..6].copy_from_slice(b"\x7fELF\x02\x01");
            bytes[16..20].copy_from_slice(&[3, 0, 183, 0]);
            bytes
        };
        let document = json!({
            "schema": 1,
            "natartos_version": "v0.1.0",
            "loader": {"file":"natartos_loader.so","device_path":LOADER,"sha256":probe::sha256(&loader),"mode":"0644"},
            "files": [{"file":"inject.sh","device_path":LAUNCHER,"sha256":probe::sha256(b"#!/system/bin/sh\n"),"mode":"0755"}],
            "mods": [],
        });
        serde_json::to_vec(&document).unwrap()
    }

    fn item(name: &str, device_path: &str, present: bool, sha256: &str) -> RecordItem {
        RecordItem {
            name: name.into(),
            device_path: device_path.into(),
            backup_path: item_path(TXID, name),
            present,
            sha256: sha256.into(),
            bytes: 0,
        }
    }

    /// A record describing an installed platform: all three files present and hashed.
    fn installed_record() -> Record {
        let manifest = manifest_bytes();
        Record {
            schema: 1,
            txid: TXID.into(),
            kind: KIND_PLATFORM.into(),
            created_unix: 1_790_000_000,
            items: vec![
                item("natartos_loader.so", LOADER, true, &probe::sha256(b"loader")),
                item("inject.sh", LAUNCHER, true, &probe::sha256(b"launcher")),
                item("manifest.json", MANIFEST, true, &probe::sha256(&manifest)),
            ],
            mods: vec![],
            enabled: vec![],
            safe_flag: false,
            bootcount: "00000000".into(),
            manifest_sha256: probe::sha256(&manifest),
            version: "v0.1.0".into(),
            intended: vec![Intended {
                device_path: MANIFEST.into(),
                sha256: probe::sha256(b"intended"),
            }],
            verified: true,
        }
    }

    fn phases(steps: &[Step]) -> Vec<Phase> {
        steps.iter().map(|step| step.phase).collect()
    }

    #[test]
    fn txids_are_path_and_shell_safe() {
        let id = txid(1_790_000_000, 7);
        assert_eq!(id, "tx-1790000000-7");
        assert!(valid_txid(&id));
        for bad in [
            "",
            "tx",
            "1790000000-7",
            "tx-1790000000-7 ",
            "tx-1790000000-7/../x",
            "tx-1790000000-7;rm -rf /",
            "TX-1790000000-7",
            "tx-1790000000-7\n",
            "../tx-1790000000-7",
            "tx-",
        ] {
            assert!(!valid_txid(bad), "{bad:?} should be refused");
        }
        assert!(!valid_txid(&format!("tx-{}", "9".repeat(60))));
    }

    #[test]
    fn backup_writes_only_inside_a_transaction_directory() {
        assert!(allowed_path(ROOT));
        assert!(allowed_path(&dir(TXID)));
        assert!(allowed_path(&item_path(TXID, "manifest.json")));
        assert!(allowed_path(RESTORE_SCRIPT));
        for bad in [
            "",
            "/",
            "/data",
            "/data/",
            "/data/.natartos_backup/",
            "/data/.natartos_backup/tx-1790000000-1/../../.natartos_disabled",
            "/data/.natartos_backup/tx-1790000000-1/../tx-a/record.json",
            "/data/.natartos_backup/notatx/record.json",
            "/data/.natartos_backup/tx-1790000000-1/a/b",
            "/data/.natartos_backup/tx-1790000000-1//record.json",
            "/data/.natartos_backup/tx-1790000000-1/record.json/",
            "/data/local/tmp/other.sh",
            "/vendor/natartos/manifest.json",
            "/data/.natartos_backup/tx-1790000000-1/rec ord.json",
        ] {
            assert!(!allowed_path(bad), "{bad:?} should be refused");
        }
    }

    #[test]
    fn backup_hashes_the_source_before_and_the_copy_after() {
        let steps = backup_steps(TXID).unwrap();
        assert_eq!(steps.len(), 3);
        let copy = &steps[1].script;
        for (name, device_path, _) in ITEMS {
            let expected = format!("sha256sum {device_path} | cut -d' ' -f1");
            assert!(copy.contains(&expected), "{name} source must be hashed");
            let copy_path = item_path(TXID, name);
            assert!(
                copy.contains(&format!("cp -f {device_path} {copy_path}")),
                "{name} must be copied"
            );
            assert!(
                copy.find(&expected) < copy.find(&format!("cp -f {device_path}")),
                "{name}: the source hash is taken before the copy"
            );
            assert!(
                copy.contains(&format!("sha256sum {copy_path}")),
                "{name}: the copy is hashed after the copy"
            );
        }
        assert!(steps[0].script.contains("mkdir -p"));
        assert!(steps[0].script.contains("[ ! -L"));
    }

    #[test]
    fn a_copy_that_differs_from_its_source_refuses_the_backup() {
        let source = probe::sha256(b"a");
        let copy = probe::sha256(b"b");
        let output = format!(
            "ITEM natartos_loader.so 1 {source} {copy}\nITEM inject.sh 1 {0} {0}\nITEM manifest.json 1 {1} {1}\n",
            probe::sha256(b"c"),
            probe::sha256(b"d"),
        );
        let copied = parse_copied(&output).unwrap();
        assert_ne!(copied[0].source_sha256, copied[0].copy_sha256);
        // The pair gate names the file whose copy does not match, and both digests.
        let refusal = copies_match_sources(&copied).unwrap_err();
        assert_eq!(
            refusal,
            Refusal::HashMismatch {
                name: "natartos_loader.so".into(),
                expected: source.clone(),
                actual: copy,
            }
        );
        assert!(refusal.reason().contains("natartos_loader.so"));

        // An intact pair passes, including a file that was absent before the transaction.
        let intact = format!(
            "ITEM natartos_loader.so 1 {0} {0}\nITEM inject.sh 1 {1} {1}\nITEM manifest.json 0 - -\n",
            probe::sha256(b"a"),
            probe::sha256(b"c"),
        );
        assert_eq!(copies_match_sources(&parse_copied(&intact).unwrap()), Ok(()));

        // And a mismatched pair never becomes a record: the source digest alone is a valid
        // sha256, so `verify` on it would pass — the pair is the only gate that catches it.
        let mut record = installed_record();
        record.items[0].sha256 = source;
        assert!(verify(&record, Some(&manifest_bytes())).is_ok());
    }

    #[test]
    fn an_unreadable_read_back_refuses_rather_than_reading_as_empty() {
        for output in [
            "",
            "ITEM natartos_loader.so 1\n",
            "ITEM natartos_loader.so yes aa bb\n",
            "ITEM natartos_loader.so 1 nothex aa\n",
            "garbage line\n",
            &format!(
                "ITEM natartos_loader.so 1 {} {}\nITEM inject.sh 1 {} {}\n",
                probe::sha256(b"a"),
                probe::sha256(b"a"),
                probe::sha256(b"b"),
                probe::sha256(b"b")
            ),
        ] {
            let refusal = parse_copied(output).unwrap_err();
            assert!(
                matches!(refusal, Refusal::Unparsable(_) | Refusal::Missing(_)),
                "{output:?} -> {refusal:?}"
            );
        }
    }

    #[test]
    fn the_observed_state_must_be_complete_and_typed() {
        let good = format!(
            "MOD {} /vendor/natartos/mods/x.so\nFLAG 1\nBOOT 00000000\nMANIFEST absent\n",
            probe::sha256(b"x")
        );
        let observed = parse_observed(&good).unwrap();
        assert_eq!(observed.mods.len(), 1);
        assert_eq!(observed.safe_flag, Some(true));
        assert_eq!(observed.bootcount.as_deref(), Some("00000000"));
        assert_eq!(observed.manifest_sha256.as_deref(), Some(""));

        // A missing FLAG line means "we could not read the state", never "flag is off".
        assert!(matches!(
            parse_observed("BOOT 00000000\n").unwrap_err(),
            Refusal::Unparsable(_)
        ));
        assert!(matches!(
            parse_observed("FLAG 1\n").unwrap_err(),
            Refusal::Unparsable(_)
        ));
        for bad in [
            "FLAG 1\nBOOT 00zz\n",
            "FLAG maybe\nBOOT 00000000\n",
            "FLAG 1\nBOOT 00000000\nMOD abc /vendor/natartos/mods/x.so\n",
            "FLAG 1\nBOOT 00000000\nMOD abc /etc/passwd\n",
            "FLAG 1\nBOOT 00000000\nWHAT 1\n",
        ] {
            assert!(parse_observed(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn a_truncated_manifest_is_refused() {
        let bytes = manifest_bytes();
        let truncated = &bytes[..bytes.len() / 2];
        let refusal = parse_manifest(truncated).unwrap_err();
        assert!(
            matches!(refusal, Refusal::ManifestMalformed(_)),
            "{refusal:?}"
        );
        assert!(parse_manifest(b"").is_err());
        // Not even a prefix of JSON.
        assert!(parse_manifest(b"manifest").is_err());
    }

    #[test]
    fn a_manifest_that_is_not_a_natartos_package_is_refused() {
        let mut document: serde_json::Value = serde_json::from_slice(&manifest_bytes()).unwrap();
        for (field, value) in [
            ("schema", json!(2)),
            ("natartos_version", json!("")),
            ("loader", json!({"file":"natartos_loader.so","device_path":"/vendor/natartos/other.so","sha256":"0".repeat(64)})),
            ("files", json!([])),
        ] {
            let mut broken = document.clone();
            broken[field] = value;
            let bytes = serde_json::to_vec(&broken).unwrap();
            assert!(
                matches!(
                    parse_manifest(&bytes),
                    Err(Refusal::ManifestMalformed(_))
                ),
                "{field} should be refused"
            );
        }
        document["schema"] = json!(1);
        assert!(parse_manifest(&serde_json::to_vec(&document).unwrap()).is_ok());
    }

    #[test]
    fn a_backup_that_does_not_verify_is_refused() {
        let manifest = manifest_bytes();
        assert!(verify(&installed_record(), Some(&manifest)).is_ok());

        // Manifest bytes that do not match the recorded hash.
        let mut swapped = installed_record();
        swapped.items[2].sha256 = probe::sha256(b"different manifest");
        let refusal = verify(&swapped, Some(&manifest)).unwrap_err();
        assert_eq!(
            refusal,
            Refusal::HashMismatch {
                name: "manifest.json".into(),
                expected: probe::sha256(b"different manifest"),
                actual: probe::sha256(&manifest),
            }
        );
        assert!(refusal.reason().contains("manifest.json"));

        // Manifest recorded as present but never read back.
        let refusal = verify(&installed_record(), None).unwrap_err();
        assert_eq!(refusal, Refusal::Missing("manifest.json bytes".into()));

        // A missing item, a wrong destination and an unhashed present item all refuse.
        let mut dropped = installed_record();
        dropped.items.pop();
        assert!(matches!(verify(&dropped, Some(&manifest)), Err(Refusal::Missing(_))));

        let mut moved = installed_record();
        moved.items[0].device_path = "/vendor/natartos/mods/natartos_loader.so".into();
        assert!(matches!(
            verify(&moved, Some(&manifest)),
            Err(Refusal::UnsafePath(_))
        ));

        let mut unhashed = installed_record();
        unhashed.items[0].sha256.clear();
        assert!(matches!(
            verify(&unhashed, Some(&manifest)),
            Err(Refusal::HashMismatch { .. })
        ));

        // A backup of a device with nothing installed is legal: absence is recorded, not faked.
        let mut clean = installed_record();
        for entry in &mut clean.items {
            entry.present = false;
            entry.sha256.clear();
        }
        clean.manifest_sha256.clear();
        assert!(verify(&clean, None).is_ok());
    }

    #[test]
    fn restore_stops_the_launcher_first_and_removes_the_flag_last() {
        let record = installed_record();
        let steps = restore_steps(&record).unwrap();
        assert_eq!(
            phases(&steps),
            vec![
                Phase::StopLauncher,
                Phase::RestoreLoader,
                Phase::RestoreLauncher,
                Phase::RestoreManifest,
                Phase::Verify,
                Phase::ClearBootcount,
                Phase::LeaveSafeMode,
            ]
        );
        // (a) the flag is touched before any file the launcher reads is written.
        assert!(steps[0].script.contains("touch /data/.natartos_disabled"));
        for step in &steps[1..] {
            assert_ne!(
                step.phase,
                Phase::StopLauncher,
                "nothing may re-enter the stop step"
            );
        }
        // (b) loader and launcher, each synced in the same step as its copy.
        assert!(steps[1].script.contains(LOADER) && steps[1].script.contains("sync"));
        assert!(steps[2].script.contains(LAUNCHER) && steps[2].script.contains("sync"));
        // (c) manifest last of the three copies.
        assert!(steps[3].script.contains(MANIFEST));
        assert!(
            steps[3].script.find(MANIFEST).unwrap() < steps[3].script.find("sync").unwrap(),
            "the manifest write is synced with its own step"
        );
        // (d) all three hashes are read back and compared.
        for (name, device_path, _) in ITEMS {
            assert!(steps[4].script.contains(device_path), "{name} is read back");
            assert!(steps[4].script.contains("exit 3"), "a mismatch must stop the script");
        }
        // (e) four zero bytes, the same shape `device.rs::recover` writes.
        assert!(
            steps[5]
                .script
                .contains("printf '\\000\\000\\000\\000' > /data/.natartos_bootcount")
        );
        // (f) the flag comes off only after verify and the zeroed counter.
        assert!(steps[6].script.contains("rm -f /data/.natartos_disabled"));
        let manifest_at = steps
            .iter()
            .position(|step| step.phase == Phase::RestoreManifest)
            .unwrap();
        let verify_at = steps
            .iter()
            .position(|step| step.phase == Phase::Verify)
            .unwrap();
        let boot_at = steps
            .iter()
            .position(|step| step.phase == Phase::ClearBootcount)
            .unwrap();
        let flag_at = steps
            .iter()
            .position(|step| step.phase == Phase::LeaveSafeMode)
            .unwrap();
        assert!(manifest_at < verify_at && verify_at < boot_at && boot_at < flag_at);
        for step in &steps {
            assert!(!step.why.is_empty(), "every step states why it is there");
        }
    }

    #[test]
    fn restore_removes_a_file_that_did_not_exist_before_the_transaction() {
        let mut record = installed_record();
        record.items[0].present = false;
        record.items[0].sha256.clear();
        let steps = restore_steps(&record).unwrap();
        assert!(steps[1].script.starts_with("rm -f"));
        assert!(steps[4].script.contains("[ ! -e "));
        assert!(verify(&record, Some(&manifest_bytes())).is_ok());
    }

    #[test]
    fn restore_refuses_a_stale_or_unverified_txid() {
        let good = installed_record();
        let mut unverified = installed_record();
        unverified.txid = "tx-1790000000-2".into();
        unverified.verified = false;
        let records = vec![good.clone(), unverified.clone()];

        // Unknown id.
        let refusal = select(&records, "tx-1799999999-9").unwrap_err();
        assert!(matches!(refusal, Refusal::Missing(_)), "{refusal:?}");
        // A transaction id that is not a backup name at all.
        assert!(matches!(
            select(&records, "../../.natartos_disabled"),
            Err(Refusal::TxidInvalid(_))
        ));
        // Present but not verified: never restored.
        assert_eq!(
            select(&records, &unverified.txid),
            Err(Refusal::Unverified(unverified.txid.clone()))
        );
        let selected = select(&records, TXID).unwrap();
        assert_eq!(selected.txid, TXID);

        // Staleness: matches the backed-up manifest, the one this transaction wrote, or neither.
        let current = probe::sha256(&manifest_bytes());
        assert_eq!(staleness(&good, Some(&current)), Staleness::Matches);
        assert_eq!(
            staleness(&good, Some(&good.intended[0].sha256)),
            Staleness::InProgress
        );
        let foreign = probe::sha256(b"a later, good install");
        assert_eq!(
            staleness(&good, Some(&foreign)),
            Staleness::Foreign(foreign.clone())
        );
        assert!(Refusal::Stale {
            txid: TXID.into(),
            observed: foreign
        }
        .reason()
        .contains(TXID));
    }

    #[test]
    fn retention_keeps_the_newest_three_verified_and_never_an_unverified_one() {
        let make = |txid: &str, created_unix: u64, verified: bool| {
            let mut record = installed_record();
            record.txid = txid.into();
            record.created_unix = created_unix;
            record.verified = verified;
            for item in &mut record.items {
                item.backup_path = item_path(txid, &item.name);
            }
            record
        };
        let mut records = vec![
            make("tx-1790000000-1", 100, true),
            make("tx-1790000000-2", 200, true),
            make("tx-1790000000-3", 300, true),
            make("tx-1790000000-4", 400, true),
            make("tx-1790000000-5", 500, true),
            // Older than everything and unverified: a failed transaction's evidence.
            make("tx-1790000000-0", 50, false),
            // Not a backup name: never deleted, because it cannot be named safely.
            make("not-a-txid", 10, true),
        ];
        let doomed = retention(&records, KEEP);
        assert_eq!(doomed, vec!["tx-1790000000-2", "tx-1790000000-1"]);
        // Newest three survive.
        for kept in ["tx-1790000000-3", "tx-1790000000-4", "tx-1790000000-5"] {
            assert!(!doomed.iter().any(|txid| txid == kept), "{kept} must survive");
        }
        // Nowhere near enough to prune.
        assert!(retention(&records[..3], KEEP).is_empty());
        assert!(retention(&[], KEEP).is_empty());

        // Ordering is by creation time, not by name: a transaction that started earlier but
        // finished later is still the newest.
        records.push(make("tx-1790000000-9", 900, true));
        let doomed = retention(&records, KEEP);
        assert!(!doomed.iter().any(|txid| txid == "tx-1790000000-9"));
        assert_eq!(
            doomed,
            vec![
                "tx-1790000000-3",
                "tx-1790000000-2",
                "tx-1790000000-1"
            ],
            "a sixth verified transaction pushes the oldest survivor out too"
        );
    }

    #[test]
    fn intent_names_every_file_the_transaction_will_write() {
        let manifest = manifest_bytes();
        let intended = intent_from_staged_manifest(&manifest).unwrap();
        let paths: Vec<&str> = intended.iter().map(|i| i.device_path.as_str()).collect();
        assert!(paths.contains(&LOADER));
        assert!(paths.contains(&LAUNCHER));
        assert!(
            paths.contains(&MANIFEST),
            "the manifest is written last and is how a half-finished install is recognised"
        );
        let manifest_intent = intended
            .iter()
            .find(|i| i.device_path == MANIFEST)
            .unwrap();
        assert_eq!(manifest_intent.sha256, probe::sha256(&manifest));

        let files = vec![("x.so".to_owned(), probe::sha256(b"x"))];
        let intended = intent_from_staged_files(&files);
        assert_eq!(
            intended,
            vec![Intended {
                device_path: "/vendor/natartos/mods/x.so".into(),
                sha256: probe::sha256(b"x"),
            }]
        );
    }

    /// The shipped script must encode the same order the Rust steps do. This is the only test
    /// that can look at `restore.sh` without a headset: it reads the file, so a future edit that
    /// moves the manifest ahead of the flag is caught here rather than on the owner's desk.
    #[test]
    fn the_shipped_restore_script_keeps_the_same_order() {
        let script = RESTORE_SH;
        let flag_on = script.find("touch \"$DISABLED\"").expect("stops the launcher");
        let loader = script
            .find("restore_one natartos_loader.so")
            .expect("loader copy");
        let launcher = script
            .find("restore_one inject.sh")
            .expect("launcher copy");
        let manifest = script
            .find("restore_one manifest.json")
            .expect("manifest copy");
        let verify = script
            .find("verify_one natartos_loader.so")
            .expect("reads a hash back");
        let boot = script
            .find("\"$BOOTCOUNT\"")
            .expect("zeroes the counter");
        let flag_off = script
            .find("rm -f \"$DISABLED\"")
            .expect("leaves safe mode");
        assert!(
            flag_on < loader && loader < launcher && launcher < manifest,
            "order: flag, loader, launcher, manifest"
        );
        assert!(
            manifest < verify && verify < boot && boot < flag_off,
            "order: manifest, verify, counter, flag off"
        );
        // It takes the transaction id as its argument and refuses without one.
        assert!(script.contains("txid=${1:-}"));
        assert!(script.contains("exit 2"));
        // It refuses a backup that is not verified.
        assert!(script.contains("verified"));
        // Every path it touches is quoted, so a txid cannot become a second command.
        assert!(!script.contains("rm -rf $dir"));
    }

    /// A device that answers the three backup steps with whatever the test hands it. `run` is
    /// where a real channel would go, so a backup that only works against a live headset cannot
    /// pass this.
    struct FakeShell {
        replies: Vec<String>,
        ran: Vec<String>,
        fail_at: Option<usize>,
    }

    impl FakeShell {
        fn ok(copied: &str, listing: &str) -> Self {
            Self {
                replies: vec![String::new(), copied.to_owned(), listing.to_owned()],
                ran: Vec::new(),
                fail_at: None,
            }
        }
    }

    impl Shell for FakeShell {
        fn run(&mut self, script: &str) -> Result<String, String> {
            let index = self.ran.len();
            self.ran.push(script.to_owned());
            if self.fail_at == Some(index) {
                return Err("Device command returned status 1".into());
            }
            Ok(self.replies.get(index).cloned().unwrap_or_default())
        }
    }

    /// The lines `backup_steps` prints, in the shape `parse_copied`/`parse_observed` accept.
    fn listing(flag: &str, boot: &str, manifest: &str) -> String {
        format!(
            "MOD {} /vendor/natartos/mods/x.so\nENABLED {} /vendor/natartos/enabled/x\nFLAG {flag}\nBOOT {boot}\nMANIFEST {manifest}\n",
            probe::sha256(b"x"),
            probe::sha256(b"y"),
        )
    }

    fn copied_lines(loader: (&str, &str), launcher: &str, manifest: &str) -> String {
        format!(
            "ITEM natartos_loader.so 1 {} {}\nITEM inject.sh 1 {launcher} {launcher}\nITEM manifest.json 1 {manifest} {manifest}\n",
            loader.0, loader.1,
        )
    }

    #[test]
    fn a_backup_runs_the_three_steps_in_order_and_verifies() {
        let bytes = manifest_bytes();
        let digest = probe::sha256(&bytes);
        let mut shell = FakeShell::ok(
            &copied_lines((&probe::sha256(b"loader"), &probe::sha256(b"loader")), &probe::sha256(b"launcher"), &digest),
            &listing("0", "00000000", &digest),
        );
        let backup = run_backup(&mut shell, 1_790_000_000, 1, KIND_PLATFORM, "v0.1.0", Some(&bytes)).unwrap();

        assert_eq!(backup.txid, "tx-1790000000-1");
        assert!(backup.record.verified);
        assert_eq!(shell.ran.len(), 3);
        // Directory, then the copy, then the listings: the order the restore undoes.
        assert!(shell.ran[0].contains("mkdir -p"));
        assert!(shell.ran[1].contains("sha256sum"));
        assert!(shell.ran[2].contains("MOD"));
        assert_eq!(
            backup.record.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            vec!["natartos_loader.so", "inject.sh", "manifest.json"]
        );
        assert_eq!(backup.record.items[2].backup_path, "/data/.natartos_backup/tx-1790000000-1/manifest.json");
        assert_eq!(backup.record.mods.len(), 1);
        assert!(!backup.record.safe_flag);
        assert_eq!(backup.record.bootcount, "00000000");
        // The manifest the transaction is about to write, so a half-finished install can be
        // completed rather than only undone.
        assert!(backup
            .record
            .intended
            .iter()
            .any(|i| i.device_path == MANIFEST && i.sha256 == digest));
        assert_eq!(backup.record.version, "v0.1.0");
    }

    #[test]
    fn a_backup_refuses_a_mismatched_pair_and_a_failed_step() {
        let bytes = manifest_bytes();
        let digest = probe::sha256(&bytes);
        // The loader copy differs from its source: no backup to fall back to, so no install.
        let mut shell = FakeShell::ok(
            &copied_lines((&probe::sha256(b"loader"), &probe::sha256(b"other")), &probe::sha256(b"launcher"), &digest),
            &listing("0", "00000000", &digest),
        );
        let refusal = run_backup(&mut shell, 1_790_000_000, 2, KIND_PLATFORM, "v0.1.0", Some(&bytes)).unwrap_err();
        assert!(matches!(refusal, Refusal::HashMismatch { .. }), "{refusal:?}");
        assert!(refusal.reason().contains("natartos_loader.so"));

        // A step that does not come back cleanly ends the transaction where it died.
        let mut shell = FakeShell::ok(
            &copied_lines((&probe::sha256(b"loader"), &probe::sha256(b"loader")), &probe::sha256(b"launcher"), &digest),
            &listing("0", "00000000", &digest),
        );
        shell.fail_at = Some(1);
        assert_eq!(shell.ran.len(), 0);
        assert!(run_backup(&mut shell, 1_790_000_000, 3, KIND_PLATFORM, "v0.1.0", Some(&bytes)).is_err());
        assert_eq!(shell.ran.len(), 2, "the listing step must not run after a failed copy");

        // An empty read-back is not evidence that there was nothing to copy.
        let mut shell = FakeShell::ok("", &listing("0", "00000000", &digest));
        assert!(run_backup(&mut shell, 1_790_000_000, 4, KIND_PLATFORM, "v0.1.0", Some(&bytes)).is_err());
    }

    #[test]
    fn a_backup_on_a_first_install_records_absence_rather_than_failing() {
        let absent = "ITEM natartos_loader.so 0 - -\nITEM inject.sh 0 - -\nITEM manifest.json 0 - -\n";
        let mut shell = FakeShell::ok(absent, &listing("0", "absent", "absent"));
        let backup = run_backup(&mut shell, 1_790_000_000, 5, KIND_PLATFORM, "v0.1.0", None).unwrap();
        assert!(backup.copied.iter().all(|item| !item.present));
        assert!(backup
            .record
            .items
            .iter()
            .all(|item| !item.present && item.sha256.is_empty()));
        assert_eq!(backup.record.manifest_sha256, "");
        assert!(backup.record.verified);
        // Nothing staged means nothing to complete later.
        assert!(backup.record.intended.is_empty());
    }

    /// Short form of [`next_action`] for the tables below: a count, or `None` for an absent file.
    fn decide(flag: bool, count: Option<u32>, previous: &Previous, boot: Boot) -> Action {
        let counter = match count {
            Some(count) => Counter::Value(count),
            None => Counter::Absent,
        };
        next_action(flag, counter, previous, boot)
    }

    fn restorable() -> Previous {
        Previous::Restorable(TXID.into())
    }

    #[test]
    fn the_counter_bytes_read_the_same_way_the_status_path_reads_them() {
        use crate::protocol::bootcount_pending;
        // Two parsers for one file is how a decision and a gate come to disagree, so this test
        // fails if `Counter` and `protocol::bootcount_pending` ever read a width differently.
        let widths: [&[u8]; 7] = [
            &[0, 0, 0, 0],
            &[1, 0, 0, 0],
            &[0, 0, 0, 1],
            &[255, 255, 255, 255],
            &[0, 0, 0],
            &[1, 0, 0, 0, 0],
            &[],
        ];
        for bytes in widths {
            assert_eq!(
                Counter::observed(Some(bytes)).pending(),
                bootcount_pending(bytes),
                "{bytes:?}"
            );
        }
        assert_eq!(Counter::observed(Some(&[2, 0, 0, 0])), Counter::Value(2));
        assert_eq!(Counter::observed(None), Counter::Absent);
    }

    #[test]
    fn an_absent_counter_is_clear_and_a_torn_one_refuses_every_write() {
        // The loader creates the file on its first launch, so absent is "never counted".
        assert_eq!(Counter::observed(None).pending(), Some(false));
        // Present and the wrong width is not zero. It refuses before any other reading can act,
        // including the readings that would have cleared it.
        assert_eq!(Counter::observed(Some(&[0, 0, 0])).pending(), None);
        assert_eq!(
            decide(false, Some(0), &restorable(), Boot::Completed),
            Action::Idle
        );
        assert_eq!(
            next_action(
                false,
                Counter::Unreadable,
                &restorable(),
                Boot::Completed
            ),
            Action::Refused(Why::CounterUnreadable)
        );
        // Same refusal with the flag on and a count that would otherwise escalate: the unreadable
        // reading decides first.
        assert_eq!(
            next_action(true, Counter::Unreadable, &Previous::None, Boot::Unknown),
            Action::Refused(Why::CounterUnreadable)
        );
    }

    #[test]
    fn the_loaders_own_words_map_to_the_four_boot_verdicts() {
        for word in ["healthy", "healthy-alive"] {
            assert_eq!(Boot::from_status(Some(word)), Boot::Completed, "{word}");
        }
        assert_eq!(Boot::from_status(Some("active")), Boot::InFlight);
        // `error` is the file's own word; `failed` is what `protocol::loader_state` renames it to,
        // and both are the loader stopping rather than a word we could not read.
        for word in ["safe", "error", "failed"] {
            assert_eq!(Boot::from_status(Some(word)), Boot::Stopped, "{word}");
        }
        for word in [None, Some(""), Some("running"), Some("HEALTHY")] {
            assert_eq!(Boot::from_status(word), Boot::Unknown, "{word:?}");
        }
        // Every word `protocol::loader_state` accepts is graded, so a status word cannot be added
        // on the loader's side only without failing here.
        for word in ["safe", "active", "healthy", "healthy-alive", "error"] {
            let wire = crate::protocol::loader_state(word.as_bytes()).expect(word);
            assert_ne!(Boot::from_status(Some(wire)), Boot::Unknown, "{word}");
        }
    }

    #[test]
    fn a_launch_inside_its_health_window_is_waited_out_not_repaired() {
        // `active` means the mods loaded and the health thread has not slept yet: the count is
        // this launch's own, and a restore here would race the thread that is about to clear it.
        for count in [1, 2, 5] {
            assert_eq!(
                decide(false, Some(count), &restorable(), Boot::InFlight),
                Action::Wait,
                "{count}"
            );
            assert_eq!(
                decide(true, Some(count), &Previous::None, Boot::InFlight),
                Action::Wait,
                "{count}"
            );
        }
    }

    #[test]
    fn one_incomplete_boot_restores_and_starts_when_a_backup_verified() {
        assert_eq!(
            decide(false, Some(1), &restorable(), Boot::Stopped),
            Action::Heal {
                txid: TXID.into()
            }
        );
        // A stale `healthy` word beside a pending count is still a pending count.
        assert_eq!(
            decide(false, Some(1), &restorable(), Boot::Completed),
            Action::Heal {
                txid: TXID.into()
            }
        );
    }

    #[test]
    fn one_incomplete_boot_without_a_usable_backup_leaves_safe_mode_on() {
        assert_eq!(
            decide(false, Some(1), &Previous::None, Boot::Unknown),
            Action::SafeOnly(Why::NoBackup)
        );
        assert_eq!(
            decide(false, Some(1), &Previous::Unverified, Boot::Unknown),
            Action::SafeOnly(Why::BackupUnverified)
        );
        // Neither of those arms may restore or start anything.
        for action in [
            decide(false, Some(1), &Previous::None, Boot::Stopped),
            decide(false, Some(1), &Previous::Unverified, Boot::Stopped),
        ] {
            assert!(matches!(action, Action::SafeOnly(_)));
        }
    }

    #[test]
    fn an_unverified_backup_is_never_a_restore_source() {
        // The only difference between the two requests is the record's own flag.
        assert!(select(&[installed_record()], TXID).is_ok());
        let mut record = installed_record();
        record.verified = false;
        assert_eq!(
            select(&[record], TXID).unwrap_err(),
            Refusal::Unverified(TXID.into())
        );
        assert_eq!(
            decide(false, Some(1), &Previous::Unverified, Boot::Stopped),
            Action::SafeOnly(Why::BackupUnverified)
        );
    }

    #[test]
    fn safe_mode_already_on_repairs_the_tree_without_starting_the_mods() {
        // The flag is someone's switch, or a transaction that died: the watchdog repairs the tree
        // and leaves the switch where it found it. Starting would turn it off for them.
        assert_eq!(
            decide(true, Some(1), &restorable(), Boot::Stopped),
            Action::Repair {
                txid: TXID.into()
            }
        );
        assert_eq!(decide(true, Some(0), &restorable(), Boot::Stopped), Action::Held);
        assert_eq!(decide(true, None, &Previous::None, Boot::Unknown), Action::Held);
    }

    #[test]
    fn a_second_incomplete_boot_restores_only_and_leaves_the_count_pending() {
        // The automatic clear is spent. Restoring is still allowed; zeroing the counter and
        // starting are not, because the record of two failures is what a human has to read.
        assert_eq!(
            decide(false, Some(2), &restorable(), Boot::Stopped),
            Action::Escalated {
                backup: Some(TXID.into())
            }
        );
        assert_eq!(
            decide(false, Some(9), &Previous::None, Boot::Unknown),
            Action::Escalated { backup: None }
        );
        for action in [
            decide(false, Some(2), &restorable(), Boot::Stopped),
            decide(false, Some(2), &Previous::Unverified, Boot::Stopped),
        ] {
            assert!(!matches!(action, Action::Heal { .. } | Action::Repair { .. }));
        }
    }

    #[test]
    fn a_clear_counter_with_no_flag_is_idle_whatever_the_loader_said() {
        // The counter is the record. A status word left over from an earlier launch does not get
        // to put a working headset into safe mode.
        for boot in [
            Boot::Completed,
            Boot::Stopped,
            Boot::Unknown,
            Boot::InFlight,
        ] {
            assert_eq!(decide(false, Some(0), &restorable(), boot), Action::Idle);
            assert_eq!(decide(false, None, &Previous::None, boot), Action::Idle);
        }
    }

    #[test]
    fn every_action_reports_one_line_naming_what_it_will_do() {
        let actions = [
            Action::Idle,
            Action::Held,
            Action::Wait,
            Action::Refused(Why::CounterUnreadable),
            Action::Heal {
                txid: TXID.into(),
            },
            Action::Repair {
                txid: TXID.into(),
            },
            Action::SafeOnly(Why::NoBackup),
            Action::SafeOnly(Why::BackupUnverified),
            Action::Escalated {
                backup: Some(TXID.into()),
            },
            Action::Escalated { backup: None },
        ];
        for action in &actions {
            let line = action.reason();
            assert!(!line.is_empty());
            assert_eq!(line.lines().count(), 1, "{line:?}");
        }
        // The two escalated lines have to read differently: one restores, one asks for a human.
        assert_ne!(actions[8].reason(), actions[9].reason());
        // A restore action always names the transaction it will run.
        assert!(actions[4].reason().contains(TXID));
        assert!(actions[5].reason().contains(TXID));
        assert!(actions[8].reason().contains(TXID));
    }

    #[test]
    fn every_input_combination_obeys_the_counter_invariants() {
        let previouses = [Previous::None, Previous::Unverified, restorable()];
        let boots = [Boot::Completed, Boot::InFlight, Boot::Stopped, Boot::Unknown];
        let counters = [
            Counter::Absent,
            Counter::Value(0),
            Counter::Value(1),
            Counter::Value(2),
            Counter::Value(4),
            Counter::Value(u32::MAX),
            Counter::Unreadable,
        ];
        for flag in [false, true] {
            for counter in counters {
                for previous in &previouses {
                    for boot in boots {
                        let action = next_action(flag, counter, previous, boot);
                        let ctx = format!("{flag} {counter:?} {previous:?} {boot:?}");
                        match counter {
                            Counter::Unreadable => {
                                assert_eq!(action, Action::Refused(Why::CounterUnreadable), "{ctx}")
                            }
                            Counter::Absent | Counter::Value(0) => assert_eq!(
                                action,
                                if flag { Action::Held } else { Action::Idle },
                                "{ctx}"
                            ),
                            Counter::Value(n) => {
                                // A non-zero counter is never idle, held or healthy.
                                assert!(!matches!(action, Action::Idle | Action::Held), "{ctx}");
                                assert!(!healthy(counter, boot), "{ctx}");
                                if boot == Boot::InFlight {
                                    assert_eq!(action, Action::Wait, "{ctx}");
                                } else if n >= 2 {
                                    assert!(matches!(action, Action::Escalated { .. }), "{ctx}");
                                } else {
                                    assert!(
                                        matches!(
                                            action,
                                            Action::Heal { .. }
                                                | Action::Repair { .. }
                                                | Action::SafeOnly(_)
                                        ),
                                        "{ctx}"
                                    );
                                    // Heal starts the mods, so it may only run with the flag off.
                                    if flag {
                                        assert!(!matches!(action, Action::Heal { .. }), "{ctx}");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_ambiguous_pending_count_is_treated_as_dead_not_as_alive_or_fine() {
        // Unresolved in WATCHDOG.md §8: a pending count carries no generation, so `Completed`
        // beside it may be the previous launch's stale word (the loader writes `active` only after
        // `load_mods` returns). Conservative answer: the count wins and a restore is chosen. The
        // wrong guess costs a needless restore; the opposite guess (calling it fine) hides a
        // failed launch, which is the one thing the counter exists to surface.
        for boot in [Boot::Completed, Boot::Unknown] {
            assert_eq!(
                decide(false, Some(1), &restorable(), boot),
                Action::Heal { txid: TXID.into() },
                "{boot:?}"
            );
            assert!(!healthy(Counter::Value(1), boot), "{boot:?}");
        }
        // The same ambiguity at the other edge: `active` with a pending count waits, and a wait
        // writes nothing, so it cannot damage a live launch even if the word is stale.
        let record = installed_record();
        assert!(restore_for(&Action::Wait, &record).is_err());
    }

    #[test]
    fn a_restore_refuses_every_action_that_is_not_a_restore() {
        let record = installed_record();
        let refused = [
            Action::Idle,
            Action::Held,
            Action::Wait,
            Action::Refused(Why::CounterUnreadable),
            Action::SafeOnly(Why::NoBackup),
            Action::SafeOnly(Why::BackupUnverified),
            Action::Escalated { backup: None },
        ];
        for action in refused {
            assert!(
                matches!(restore_for(&action, &record), Err(Refusal::NotPermitted(_))),
                "{action:?}"
            );
        }
        // A decision that names another transaction, or an unverified record, is refused too.
        let other = Action::Heal { txid: "tx-1-1".into() };
        assert!(matches!(
            restore_for(&other, &record),
            Err(Refusal::NotPermitted(_))
        ));
        let mut unverified = installed_record();
        unverified.verified = false;
        assert_eq!(
            restore_for(&Action::Heal { txid: TXID.into() }, &unverified).unwrap_err(),
            Refusal::Unverified(TXID.into())
        );
        // The refusal reads as one line.
        let line = restore_for(&Action::Wait, &record).unwrap_err().reason();
        assert_eq!(line.lines().count(), 1, "{line:?}");
    }

    #[test]
    fn each_restoring_action_runs_exactly_its_own_prefix_of_the_order() {
        let record = installed_record();
        let full = phases(&restore_steps(&record).unwrap());
        let heal = restore_for(&Action::Heal { txid: TXID.into() }, &record).unwrap();
        assert_eq!(phases(&heal), full);
        // Repair keeps safe mode on: everything but the last phase.
        let repair = restore_for(&Action::Repair { txid: TXID.into() }, &record).unwrap();
        assert_eq!(phases(&repair), full[..full.len() - 1]);
        assert!(!phases(&repair).contains(&Phase::LeaveSafeMode));
        // Escalated leaves the count pending: it stops before the clear, and so before the flag.
        let escalated = restore_for(
            &Action::Escalated { backup: Some(TXID.into()) },
            &record,
        )
        .unwrap();
        let ph = phases(&escalated);
        assert_eq!(ph.last(), Some(&Phase::Verify));
        assert!(!ph.contains(&Phase::ClearBootcount) && !ph.contains(&Phase::LeaveSafeMode));
        // Every cut still begins by stopping the launcher.
        for steps in [&heal, &repair, &escalated] {
            assert_eq!(steps[0].phase, Phase::StopLauncher);
        }
    }

    #[test]
    fn a_pending_unreadable_or_flagged_headset_prunes_nothing() {
        let mut records = Vec::new();
        for n in 0..5u64 {
            let mut r = installed_record();
            r.txid = format!("tx-{}-1", 1790000000 + n);
            r.created_unix = 1790000000 + n;
            records.push(r);
        }
        // At rest, the two oldest go: the ordinary retention answer.
        assert_eq!(prune(&records, KEEP, false, Counter::Value(0), None).len(), 2);
        assert_eq!(prune(&records, KEEP, false, Counter::Absent, None).len(), 2);
        // Anything else is not a confirmed-good boot, so nothing is deleted.
        for counter in [
            Counter::Value(1),
            Counter::Value(2),
            Counter::Value(u32::MAX),
            Counter::Unreadable,
        ] {
            assert!(prune(&records, KEEP, false, counter, None).is_empty(), "{counter:?}");
        }
        assert!(prune(&records, KEEP, true, Counter::Value(0), None).is_empty());
        // A protected transaction is never returned even when it is old enough to be pruned.
        let oldest = records[0].txid.clone();
        let pruned = prune(&records, KEEP, false, Counter::Value(0), Some(&oldest));
        assert_eq!(pruned.len(), 1);
        assert!(!pruned.contains(&oldest));
    }

    #[test]
    fn only_a_written_zero_with_a_finished_launch_is_healthy() {
        assert!(healthy(Counter::Value(0), Boot::Completed));
        for boot in [Boot::InFlight, Boot::Stopped, Boot::Unknown] {
            assert!(!healthy(Counter::Value(0), boot), "{boot:?}");
        }
        // Absent is clear for the gate but not healthy: no launch ever counted.
        assert_eq!(Counter::Absent.pending(), Some(false));
        assert!(!healthy(Counter::Absent, Boot::Completed));
        assert!(!healthy(Counter::Unreadable, Boot::Completed));
        for n in [1, 2, u32::MAX] {
            assert!(!healthy(Counter::Value(n), Boot::Completed), "{n}");
        }
    }
}
