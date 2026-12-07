//! Read-only inspection of a plugin file: ELF shape (aarch64 ET_DYN, no `PT_INTERP`,
//! no `DF_1_PIE`), exported `natartos_*` symbols and the optional sidecar descriptor.
//! Bytes only — the file is never linked, loaded or executed.
//! A report is `Valid` only with a defined `natartos_mod_init` function; a missing
//! `natartos_health_signal` is a warning, so "valid" never means "healthy".
use crate::{error::ErrorCode, protocol::valid_id};
use object::{
    Object, ObjectSymbol, SymbolFlags, elf,
    read::elf::{Dyn, ProgramHeader, SectionHeader},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub trait ByteReader {
    fn regular(&self, path: &Path) -> io::Result<Vec<u8>>;
}
pub struct FsReader;
impl ByteReader for FsReader {
    fn regular(&self, path: &Path) -> io::Result<Vec<u8>> {
        let link = fs::symlink_metadata(path)?;
        let metadata = if link.file_type().is_symlink() {
            fs::metadata(path).map_err(|cause| io::Error::other(cause.to_string()))?
        } else {
            link
        };
        if !metadata.is_file() {
            return Err(io::Error::other("not a regular file"));
        }
        fs::read(path)
    }
}
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Report {
    Valid(Valid),
    Invalid(Invalid),
}
#[derive(Debug, Clone, Serialize)]
pub struct Valid {
    pub valid: bool,
    pub id: String,
    pub abi: &'static str,
    pub exports: Vec<String>,
    pub machine: &'static str,
    pub has_descriptor: bool,
    pub warnings: Vec<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Invalid {
    pub valid: bool,
    pub id: String,
    pub reason_code: ErrorCode,
    pub reason: String,
    pub warnings: Vec<String>,
}
impl Report {
    pub fn id(&self) -> &str {
        match self {
            Self::Valid(v) => &v.id,
            Self::Invalid(v) => &v.id,
        }
    }
}
#[derive(Debug)]
pub struct Validated {
    pub report: Valid,
    pub bytes: Vec<u8>,
    pub descriptor: Option<Vec<u8>>,
}
#[derive(Debug, Deserialize)]
pub struct Descriptor {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub menu: Option<Menu>,
}
#[derive(Debug, Deserialize)]
pub struct Menu {
    pub action: String,
}
pub fn descriptor(bytes: &[u8]) -> Option<Descriptor> {
    let d: Descriptor = serde_json::from_slice(bytes).ok()?;
    (valid_id(&d.id)
        && !d.name.trim().is_empty()
        && matches!(d.kind.as_str(), "app" | "tweak" | "theme" | "hook")
        && d.menu
            .as_ref()
            .is_none_or(|m| matches!(m.action.as_str(), "launch" | "toggle" | "submenu" | "info")))
    .then_some(d)
}
pub fn fallback_id(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let id: String = stem
        .chars()
        .map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if id.is_empty() { "plugin".into() } else { id }
}
pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn validate(
    path: &Path,
    expected: Option<&str>,
    reader: &impl ByteReader,
) -> Result<Validated, Invalid> {
    let mut id = fallback_id(path);
    let mut warnings = Vec::new();
    macro_rules! fail {
        ($code:ident,$reason:expr) => {
            return Err(Invalid {
                valid: false,
                id,
                reason_code: ErrorCode::$code,
                reason: $reason.into(),
                warnings,
            })
        };
    }
    let bytes = match reader.regular(path) {
        Ok(bytes) => bytes,
        Err(_) => fail!(PluginNotFound, "Plugin is missing or unreadable"),
    };
    if !bytes.starts_with(b"\x7fELF") {
        fail!(PluginNotElf, "File is not an ELF object");
    }
    if bytes.len() < 20 {
        fail!(PluginNotElf, "ELF header is incomplete");
    }
    if bytes[4] != 2
        || bytes[5] != 1
        || u16::from_le_bytes([bytes[18], bytes[19]]) != 183
        || u16::from_le_bytes([bytes[16], bytes[17]]) != 3
    {
        fail!(
            PluginWrongArch,
            "ELF must be 64-bit little-endian AArch64 ET_DYN"
        );
    }
    let elf = match object::File::parse(bytes.as_slice()) {
        Ok(object::File::Elf64(elf)) => elf,
        _ => fail!(PluginNotElf, "ELF tables are malformed"),
    };
    let endian = elf.endian();
    let segments = elf.elf_program_headers();
    if segments
        .iter()
        .any(|segment| segment.p_type(endian) == elf::PT_INTERP)
    {
        fail!(PluginWrongArch, "ELF has a PT_INTERP program header");
    }
    let dynamic_segments = segments
        .iter()
        .map(|segment| segment.dynamic(endian, elf.data()));
    let dynamic_sections = elf.elf_section_table().iter().map(|section| {
        section
            .dynamic(endian, elf.data())
            .map(|table| table.map(|(entries, _)| entries))
    });
    for table in dynamic_segments.chain(dynamic_sections) {
        let entries = match table {
            Ok(Some(entries)) => entries,
            Ok(None) => continue,
            Err(_) => fail!(PluginNotElf, "ELF dynamic table is malformed"),
        };
        if entries
            .iter()
            .take_while(|entry| entry.tag32(endian) != Some(elf::DT_NULL))
            .any(|entry| {
                entry.tag32(endian) == Some(elf::DT_FLAGS_1)
                    && entry.d_val(endian) & u64::from(elf::DF_1_PIE) != 0
            })
        {
            fail!(PluginWrongArch, "ELF has the DF_1_PIE dynamic flag");
        }
    }
    let mut exports = Vec::new();
    let mut entry = false;
    let mut health = false;
    for symbol in elf.dynamic_symbols() {
        let Ok(name) = symbol.name() else {
            continue;
        };
        let SymbolFlags::Elf { st_info, st_other } = symbol.flags() else {
            continue;
        };
        if !symbol.is_definition()
            || !matches!(st_info >> 4, 1 | 2)
            || !matches!(st_other & 3, 0 | 3)
        {
            continue;
        }
        if name.starts_with("natartos_") {
            exports.push(name.to_owned());
        }
        if name == "natartos_mod_init" && st_info & 15 == 2 {
            entry = true;
        }
        if name == "natartos_health_signal" && st_info & 15 == 1 {
            health = true;
        }
    }
    if !entry {
        fail!(
            PluginNoEntry,
            "Dynamic symbols lack a defined natartos_mod_init function"
        );
    }
    exports.sort();
    exports.dedup();
    if !health {
        warnings.push("no exported health signal".into());
    }
    let descriptor_path: PathBuf = path.with_extension("json");
    let descriptor_bytes = match reader.regular(&descriptor_path) {
        Ok(bytes) => {
            let Some(d) = descriptor(&bytes) else {
                fail!(PluginDescriptorInvalid, "Plugin descriptor is invalid");
            };
            if d.id != path.file_stem().and_then(|s| s.to_str()).unwrap_or("") {
                warnings.push(format!(
                    "descriptor id '{}' differs from filename stem '{}'",
                    d.id,
                    path.file_stem().unwrap_or_default().to_string_lossy()
                ));
            }
            id = d.id;
            Some(bytes)
        }
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => {
            warnings.push("no descriptor".into());
            None
        }
        Err(_) => fail!(PluginDescriptorInvalid, "Plugin descriptor is unreadable"),
    };
    if expected.is_some_and(|hash| hash != sha256(&bytes)) {
        fail!(PluginHashMismatch, "Plugin SHA-256 does not match");
    }
    Ok(Validated {
        report: Valid {
            valid: true,
            id,
            abi: "natartos",
            exports,
            machine: "aarch64",
            has_descriptor: descriptor_bytes.is_some(),
            warnings,
        },
        bytes,
        descriptor: descriptor_bytes,
    })
}
pub fn report(path: &Path, expected: Option<&str>, reader: &impl ByteReader) -> Report {
    match validate(path, expected, reader) {
        Ok(v) => Report::Valid(v.report),
        Err(v) => Report::Invalid(v),
    }
}
