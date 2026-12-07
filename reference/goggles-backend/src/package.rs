//! Offline platform packages: validate a `manifest.json` tree (schema 1, loader pinned
//! to `/vendor/natartos/natartos_loader.so`, `inject.sh` in `files`) and stage a
//! normalised copy for the write path. Nothing here touches the device.
//! Every reference is re-read under the canonical root and re-hashed before staging, and
//! every rejection collapses to `E_PLATFORM_PACKAGE_INVALID` with an empty `raw`.
use crate::{
    error::{ErrorCode, WireError},
    probe,
    protocol::{valid_hash, valid_id},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        OnceLock,
    },
    time::{SystemTime, UNIX_EPOCH},
};

static NONCE: AtomicU64 = AtomicU64::new(0);
pub fn unique() -> String {
    format!(
        "{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        NONCE.fetch_add(1, Ordering::Relaxed)
    )
}
pub struct Stage {
    path: PathBuf,
}
impl Stage {
    pub fn new() -> io::Result<Self> {
        Self::under(&std::env::temp_dir())
    }
    pub fn under(parent: &Path) -> io::Result<Self> {
        let path = parent.join(format!("gogglesctl-{}", unique()));
        fs::create_dir(&path)?;
        Ok(Self {
            path: fs::canonicalize(path)?,
        })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn write(&self, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
            return Err(io::Error::other("invalid staged basename"));
        }
        let path = self.path.join(name);
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(path)
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        // Only remove the exact directory created here; refuse a redirected cleanup target.
        if fs::canonicalize(&self.path).is_ok_and(|resolved| resolved == self.path) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct reference {
    pub file: String,
    pub device_path: String,
    pub sha256: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub default: bool,
}
fn default_mode() -> String {
    "0644".into()
}
#[derive(Debug, Deserialize, Serialize)]
pub struct Manifest {
    pub schema: u32,
    pub natartos_version: String,
    pub loader: reference,
    #[serde(default)]
    pub files: Vec<reference>,
    #[serde(default)]
    pub mods: Vec<reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub init_rc: Option<serde_json::Value>,
}
pub struct PreparedPackage {
    pub stage: Stage,
    pub version: String,
}
/// The script the boot integration `exec`s on every launch. A package must ship it, and it
/// is executable payload rather than configuration, so it is pinned to the bundled copy.
pub const LAUNCHER_PATH: &str = "/vendor/natartos/inject.sh";
/// The object that same launcher preloads through `LD_PRELOAD` on every boot.
pub const LOADER_PATH: &str = "/vendor/natartos/natartos_loader.so";
/// Every reference this build ships outside `/vendor/natartos/mods/`, as
/// (device path, shipped bytes, rejection message). `Build-Distribution.ps1` copies
/// `references/natartos-offline/*` into the runtime payload, so these are the exact bytes the
/// device is expected to run. Embedded as bytes rather than kept as hand-written digests: a
/// literal can silently drift from the shipped file, an `include_bytes!` cannot.
///
/// `mods/` is deliberately absent. That directory is the extension point and a mod is
/// arbitrary by design; everything listed here is platform content:
/// - the loader is `dlopen`ed at boot *and* writes the bootcount watchdog, so package-chosen
///   bytes break boot and silence the recovery counter in the same step — it runs outside any
///   mod confinement, which is exactly why "mods are arbitrary" does not extend to it;
/// - the launcher script is what `exec`s the loader;
/// - `apps/*` are `ET_EXEC` binaries started as their own processes, not preloaded into the
///   mod sandbox;
/// - the icons are rendered by the loader and are the platform's visible identity.
///
/// Pinning is keyed on these bundled *identities*, not on a set of allowed paths: a package
/// may still add its own new references where it always could.
const PINNED_referenceS: &[(&str, &[u8], &str)] = &[
    (
        LOADER_PATH,
        include_bytes!("../references/natartos-offline/natartos_loader.so"),
        "Offline platform package is invalid: /vendor/natartos/natartos_loader.so may only ship the bundled loader",
    ),
    (
        LAUNCHER_PATH,
        include_bytes!("../references/natartos-offline/inject.sh"),
        "Offline platform package is invalid: /vendor/natartos/inject.sh may only ship the bundled launcher script",
    ),
    (
        "/vendor/natartos/apps/stream/fb_receiver",
        include_bytes!("../references/natartos-offline/fb_receiver"),
        "Offline platform package is invalid: /vendor/natartos/apps/stream/fb_receiver may only ship the bundled binary",
    ),
    (
        "/vendor/natartos/apps/doom/doom_goggles",
        include_bytes!("../references/natartos-offline/doom_goggles"),
        "Offline platform package is invalid: /vendor/natartos/apps/doom/doom_goggles may only ship the bundled binary",
    ),
    (
        "/vendor/natartos/icons/natartos_icon_doom.rgba",
        include_bytes!("../references/natartos-offline/natartos_icon_doom.rgba"),
        "Offline platform package is invalid: /vendor/natartos/icons/natartos_icon_doom.rgba may only ship the bundled icon",
    ),
    (
        "/vendor/natartos/icons/natartos_icon_stream.rgba",
        include_bytes!("../references/natartos-offline/natartos_icon_stream.rgba"),
        "Offline platform package is invalid: /vendor/natartos/icons/natartos_icon_stream.rgba may only ship the bundled icon",
    ),
];
/// The pin for a device path — its rejection message and the digest of the shipped bytes —
/// or `None` when the path is not platform-owned. Digests are computed once per process.
fn pin_for(path: &str) -> Option<(&'static str, &'static str)> {
    static DIGESTS: OnceLock<Vec<(&'static str, String, &'static str)>> = OnceLock::new();
    let table = DIGESTS.get_or_init(|| {
        PINNED_referenceS
            .iter()
            .map(|(path, bytes, message)| (*path, probe::sha256(bytes), *message))
            .collect()
    });
    table
        .iter()
        .find(|(pinned, _, _)| *pinned == path)
        .map(|(_, digest, message)| (*message, digest.as_str()))
}
pub fn allowed_remote(path: &str) -> bool {
    path.starts_with("/vendor/natartos/")
        && path.split('/').skip(1).all(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        })
}
/// The structural gate a manifest must pass: schema 1, a version, the pinned loader path and
/// the launcher present in `files`. Shared with `backup`, which re-parses a manifest it read
/// back off the device and must apply the same rule to prove it is not a truncated copy.
pub fn conforming(manifest: &Manifest) -> bool {
    manifest.schema == 1
        && !manifest.natartos_version.is_empty()
        && manifest.init_rc.is_none()
        && manifest.loader.device_path == "/vendor/natartos/natartos_loader.so"
        && manifest
            .files
            .iter()
            .any(|a| a.device_path == LAUNCHER_PATH)
}

pub fn prepare(dir: &Path) -> Result<PreparedPackage, WireError> {
    fn bad() -> WireError {
        WireError::new(
            ErrorCode::PlatformPackageInvalid,
            "Offline platform package is invalid",
            "",
        )
    }
    let root = fs::canonicalize(dir).map_err(|_| bad())?;
    let manifest_path = fs::canonicalize(root.join("manifest.json")).map_err(|_| bad())?;
    if !manifest_path.starts_with(&root) {
        return Err(bad());
    }
    let bytes = fs::read(manifest_path).map_err(|_| bad())?;
    let mut manifest: Manifest = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    if !conforming(&manifest) {
        return Err(bad());
    }
    let stage = Stage::new().map_err(|_| bad())?;
    let mut names = HashSet::new();
    let mut destinations = HashSet::new();
    for art in std::iter::once(&manifest.loader)
        .chain(&manifest.files)
        .chain(&manifest.mods)
    {
        if art.file == "manifest.json"
            || !art
                .file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
            || art.file.is_empty()
            || art.file == "."
            || art.file == ".."
            || !allowed_remote(&art.device_path)
            || !valid_hash(&art.sha256)
            || !matches!(art.mode.as_str(), "0644" | "0755")
            || !names.insert(art.file.clone())
            || !destinations.insert(art.device_path.clone())
            || (!art.id.is_empty() && !valid_id(&art.id))
        {
            return Err(bad());
        }
        // A platform-owned path is pinned to the bytes this build ships. A manifest-supplied
        // hash only proves the package agrees with itself, and a manifest field such as
        // `core_update` would be written by the same author as the payload it authorises, so
        // neither is a control: the only trustworthy comparison is against bytes already
        // compiled into this binary. Replacing a pinned reference is therefore a deliberate
        // backend change (update `PINNED_referenceS`), never a decision a package can make.
        if let Some((message, expected)) = pin_for(&art.device_path)
            && !art.sha256.eq_ignore_ascii_case(expected)
        {
            return Err(WireError::new(
                ErrorCode::PlatformPackageInvalid,
                message,
                "",
            ));
        }
        let source = fs::canonicalize(root.join(&art.file)).map_err(|_| bad())?;
        if !source.starts_with(&root) {
            return Err(bad());
        }
        let bytes = fs::read(source).map_err(|_| bad())?;
        if probe::sha256(&bytes) != art.sha256 {
            return Err(bad());
        }
        if art.device_path == "/vendor/natartos/natartos_loader.so"
            && (bytes.len() < 20
                || !bytes.starts_with(b"\x7fELF\x02\x01")
                || bytes[16..20] != [3, 0, 183, 0])
        {
            return Err(bad());
        }
        stage.write(&art.file, &bytes).map_err(|_| bad())?;
    }
    // Descriptors are also copied and covered by the normalized manifest's hashes.
    let mut descriptors = Vec::new();
    for art in &manifest.mods {
        let source = root.join(&art.file).with_extension("json");
        match fs::read(&source) {
            Ok(bytes) => {
                let canonical = fs::canonicalize(&source).map_err(|_| bad())?;
                if !canonical.starts_with(&root) {
                    return Err(bad());
                }
                let d = probe::descriptor(&bytes).ok_or_else(bad)?;
                if !art.id.is_empty() && d.id != art.id {
                    return Err(bad());
                }
                let file = Path::new(&art.file)
                    .with_extension("json")
                    .to_string_lossy()
                    .into_owned();
                if !names.insert(file.clone()) {
                    continue;
                }
                stage.write(&file, &bytes).map_err(|_| bad())?;
                descriptors.push(reference {
                    file,
                    device_path: Path::new(&art.device_path)
                        .with_extension("json")
                        .to_string_lossy()
                        .replace('\\', "/"),
                    sha256: probe::sha256(&bytes),
                    mode: "0644".into(),
                    id: String::new(),
                    name: String::new(),
                    default: false,
                });
            }
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(bad()),
        }
    }
    manifest.files.extend(descriptors);
    let version = manifest.natartos_version.clone();
    stage
        .write(
            "manifest.json",
            &serde_json::to_vec(&manifest).map_err(|_| bad())?,
        )
        .map_err(|_| bad())?;
    Ok(PreparedPackage { stage, version })
}


#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// Every rejection path in `prepare` collapses to this one code.
    const INVALID: &str = "E_PLATFORM_PACKAGE_INVALID";
    const LOADER: &str = "/vendor/natartos/natartos_loader.so";
    /// The fixture ships the bundled launcher verbatim: `prepare` pins
    /// [`LAUNCHER_PATH`] to it, so a synthetic stand-in would no longer be a valid package.
    const SCRIPT: &[u8] = include_bytes!("../references/natartos-offline/inject.sh");
    /// Same for the loader: pinned content means the fixture has to carry the real bytes.
    const LOADER_BYTES: &[u8] = include_bytes!("../references/natartos-offline/natartos_loader.so");

    fn code(error: &WireError) -> String {
        serde_json::to_value(error.code)
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// Synthetic aarch64 ELF header: magic, EI_CLASS/EI_DATA, ET_DYN and EM_AARCH64 in
    /// bytes 16..20. Nothing is linked, loaded or executed.
    fn aarch64_header() -> Vec<u8> {
        let mut bytes = vec![0u8; 64];
        bytes[..6].copy_from_slice(b"\x7fELF\x02\x01");
        bytes[16..20].copy_from_slice(&[3, 0, 183, 0]);
        bytes
    }

    fn reference_at(file: &str, device_path: &str, bytes: &[u8], mode: &str) -> Value {
        json!({
            "file": file,
            "device_path": device_path,
            "sha256": probe::sha256(bytes),
            "mode": mode,
        })
    }

    fn reference(file: &str, bytes: &[u8], mode: &str) -> Value {
        reference_at(file, &format!("/vendor/natartos/{file}"), bytes, mode)
    }

    /// A package that conforms: schema 1, loader at the pinned path, inject.sh in `files`,
    /// hashes computed over synthetic in-test bytes.
    struct Fixture {
        root: Stage,
        manifest: Value,
    }

    impl Fixture {
        fn new() -> Self {
            let root = Stage::new().unwrap();
            let loader = LOADER_BYTES.to_vec();
            root.write("natartos_loader.so", &loader).unwrap();
            root.write("inject.sh", SCRIPT).unwrap();
            let manifest = json!({
                "schema": 1,
                "natartos_version": "v0.1.0",
                "loader": reference("natartos_loader.so", &loader, "0644"),
                "files": [reference("inject.sh", SCRIPT, "0755")],
                "mods": [],
            });
            Self { root, manifest }
        }

        fn run(&self) -> Result<PreparedPackage, WireError> {
            fs::write(
                self.root.path().join("manifest.json"),
                serde_json::to_vec(&self.manifest).unwrap(),
            )
            .unwrap();
            prepare(self.root.path())
        }

        fn reject(&self) -> String {
            match self.run() {
                Ok(_) => panic!("manifest should have been rejected: {}", self.manifest),
                Err(error) => code(&error),
            }
        }

        /// The wire message, for the rejections that must not collapse into the catch-all.
        fn reject_msg(&self) -> String {
            match self.run() {
                Ok(_) => panic!("manifest should have been rejected: {}", self.manifest),
                Err(error) => error.msg,
            }
        }

        fn accept(&self) -> PreparedPackage {
            match self.run() {
                Ok(prepared) => prepared,
                Err(error) => panic!("manifest should have been accepted: {error:?}"),
            }
        }
    }

    /// Append one more entry to `files`; the fixture starts with a single reference.
    fn push_file(manifest: &mut Value, entry: Value) {
        manifest["files"].as_array_mut().unwrap().push(entry);
    }

    fn staged_manifest(prepared: &PreparedPackage) -> Value {
        let bytes = fs::read(prepared.stage.path().join("manifest.json")).unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[test]
    fn remote_path_policy_pins_the_vendor_prefix() {
        for path in [
            "/vendor/natartos/mods/example.so",
            "/vendor/natartos/inject.sh",
            "/vendor/natartos/natartos_loader.so",
            "/vendor/natartos/.hidden",
            "/vendor/natartos/sub-dir/9_9.txt",
            "/vendor/natartos/a/b/c/d.so",
        ] {
            assert!(allowed_remote(path), "{path:?} should conform");
        }
        for path in [
            "",
            "/",
            "//",
            "/vendor/natartos",
            "/vendor/natartos/",
            "/vendor/natartos/../etc/passwd",
            "/vendor/natartos/mods/../../etc/passwd",
            "/vendor/natartos/mods//example.so",
            "/vendor/natartos//example.so",
            "/vendor//natartos/example.so",
            "//vendor/natartos/example.so",
            "/vendor/natartos_evil/example.so",
            "/vendor/natartos/mods/./example.so",
            "/vendor/natartos/mods/example.so/",
            "/vendor/natartos/m\u{f6}ds/example.so",
            "/vendor/natartos/mods/example so.so",
            "/system/vendor/natartos/example.so",
            "vendor/natartos/example.so",
        ] {
            assert!(!allowed_remote(path), "{path:?} should be refused");
        }
        // NOTE: the prefix test is textual, so any entry that does not start with the exact
        // string "/vendor/natartos/" is refused even when it would resolve to the same
        // directory on the device.
        assert!(!allowed_remote("/vendor/natartos"));
        assert!(!allowed_remote("/VENDOR/NATARTOS/example.so"));
    }

    #[test]
    fn conforming_manifest_stages_and_reports_its_version() {
        let fixture = Fixture::new();
        let prepared = fixture.accept();
        assert_eq!(prepared.version, "v0.1.0");
        let staged = staged_manifest(&prepared);
        assert_eq!(staged["schema"], json!(1));
        assert_eq!(staged["natartos_version"], json!("v0.1.0"));
        assert_eq!(staged["loader"]["device_path"], json!(LOADER));
        assert_eq!(
            staged["files"][0]["device_path"],
            json!("/vendor/natartos/inject.sh")
        );
        assert_eq!(staged["files"][0]["mode"], json!("0755"));
        assert_eq!(staged["mods"], json!([]));
        assert!(prepared.stage.path().join("natartos_loader.so").exists());
        assert!(prepared.stage.path().join("inject.sh").exists());
    }

    #[test]
    fn schema_and_version_gates() {
        let mut fixture = Fixture::new();
        assert_eq!(fixture.accept().version, "v0.1.0");

        for schema in [2, 0, 3] {
            fixture.manifest["schema"] = json!(schema);
            assert_eq!(fixture.reject(), INVALID, "schema {schema}");
        }

        // Wrong JSON type never reaches the comparison: serde fails first, same wire code.
        fixture.manifest["schema"] = json!("1");
        assert_eq!(fixture.reject(), INVALID);

        fixture.manifest["schema"] = json!(1);
        fixture.manifest["natartos_version"] = json!("");
        assert_eq!(fixture.reject(), INVALID);

        fixture.manifest["natartos_version"] = json!("v0.1.0");
        assert_eq!(fixture.accept().version, "v0.1.0");

        // Required field with no serde default.
        fixture
            .manifest
            .as_object_mut()
            .unwrap()
            .remove("natartos_version");
        assert_eq!(fixture.reject(), INVALID);

        // NOTE: `init_rc` is deserialized but any non-null presence rejects the package —
        // an inline init script is refused rather than interpreted.
        fixture.manifest["natartos_version"] = json!("v0.1.0");
        fixture.manifest["init_rc"] = json!({"run": ["/vendor/natartos/inject.sh"]});
        assert_eq!(fixture.reject(), INVALID);

        // NOTE: explicit null deserializes to `Option::None`, so it is accepted — only a
        // present value is refused.
        fixture.manifest["init_rc"] = Value::Null;
        assert_eq!(fixture.accept().version, "v0.1.0");

        // Absent `init_rc` is the accepted shape.
        fixture.manifest.as_object_mut().unwrap().remove("init_rc");
        assert_eq!(fixture.accept().version, "v0.1.0");
    }

    #[test]
    fn loader_path_and_inject_script_are_required() {
        let mut fixture = Fixture::new();

        // Missing loader object: serde rejection, same wire code.
        let loader = fixture.manifest["loader"].take();
        assert_eq!(fixture.reject(), INVALID);
        fixture.manifest["loader"] = loader;

        for path in [
            "/vendor/natartos/natartos_loader.so/",
            "/vendor/natartos/loader.so",
            "/vendor/natartos/mods/natartos_loader.so",
            "",
        ] {
            fixture.manifest["loader"]["device_path"] = json!(path);
            assert_eq!(fixture.reject(), INVALID, "{path:?} should be refused");
        }

        // Pinned path back, but the loader is not an aarch64 ET_DYN ELF.
        fixture.manifest["loader"]["device_path"] = json!(LOADER);
        let not_elf = b"#!/system/bin/sh\n".to_vec();
        let mut not_elf_fixture = Fixture::new();
        fs::write(
            not_elf_fixture.root.path().join("natartos_loader.so"),
            &not_elf,
        )
        .unwrap();
        not_elf_fixture.manifest["loader"] = reference("natartos_loader.so", &not_elf, "0644");
        assert_eq!(not_elf_fixture.reject(), INVALID);

        // Truncated header: < 20 bytes.
        let mut short = Fixture::new();
        fs::write(short.root.path().join("natartos_loader.so"), b"\x7fELF\x02\x01").unwrap();
        short.manifest["loader"] = reference("natartos_loader.so", b"\x7fELF\x02\x01", "0644");
        assert_eq!(short.reject(), INVALID);

        // inject.sh must appear in `files` at its exact device_path.
        fixture.manifest["files"] = json!([]);
        assert_eq!(fixture.reject(), INVALID);

        fixture.manifest["files"] = json!([reference("inject.sh", SCRIPT, "0755")]);
        fixture.manifest["files"][0]["device_path"] = json!("/vendor/natartos/inject");
        assert_eq!(fixture.reject(), INVALID);

        // Only `files` is consulted: a mod landing on inject.sh does not satisfy the check.
        fixture.manifest["files"] = json!([]);
        fixture.manifest["mods"] = json!([reference("inject.sh", SCRIPT, "0755")]);
        assert_eq!(fixture.reject(), INVALID);
    }

    #[test]
    fn reference_device_paths_must_stay_inside_the_prefix() {
        for path in [
            "",
            "/",
            "/vendor/natartos",
            "/vendor/natartos/",
            "/vendor/natartos/../etc/passwd",
            "/vendor/natartos/mods/../../etc/passwd",
            "/vendor/natartos/mods//example.so",
            "/vendor/natartos_evil/example.so",
            "/vendor/natartos/mods/example.so/",
            "/vendor/natartos/m\u{f6}ds/example.so",
            "/system/vendor/natartos/example.so",
        ] {
            let mut fixture = Fixture::new();
            push_file(&mut fixture.manifest, reference_at("example.so", path, b"synthetic", "0644"));
            assert_eq!(fixture.reject(), INVALID, "{path:?} should be refused");
        }

        let mut fixture = Fixture::new();
        fixture.root.write("example.so", b"synthetic").unwrap();
        push_file(
            &mut fixture.manifest,
            reference_at("example.so", "/vendor/natartos/mods/example.so", b"synthetic", "0644"),
        );
        assert_eq!(fixture.accept().version, "v0.1.0");

        // A mod takes the same policy as a plain file.
        let mut fixture = Fixture::new();
        fixture.root.write("example.so", b"synthetic").unwrap();
        fixture.manifest["mods"] = json!([reference_at(
            "example.so",
            "/vendor/natartos/../example.so",
            b"synthetic",
            "0644"
        )]);
        assert_eq!(fixture.reject(), INVALID);
    }

    #[test]
    fn uniqueness_is_by_file_name_and_destination_not_id() {
        // Same `file` twice, different destination: the name set rejects it.
        let mut fixture = Fixture::new();
        fixture.manifest["files"] = json!([
            reference("inject.sh", SCRIPT, "0755"),
            reference_at("inject.sh", "/vendor/natartos/inject2.sh", SCRIPT, "0755"),
        ]);
        assert_eq!(fixture.reject(), INVALID);

        // Same destination twice, different files: the destination set rejects it.
        let mut fixture = Fixture::new();
        fixture.root.write("inject2.sh", b"#!/system/bin/sh\n").unwrap();
        fixture.manifest["files"] = json!([
            reference("inject.sh", SCRIPT, "0755"),
            reference_at("inject2.sh", "/vendor/natartos/inject.sh", b"#!/system/bin/sh\n", "0755"),
        ]);
        assert_eq!(fixture.reject(), INVALID);

        // A destination that collides with the loader path is a duplicate too.
        let mut fixture = Fixture::new();
        fixture.root.write("example.so", b"synthetic").unwrap();
        fixture.manifest["files"] = json!([
            reference("inject.sh", SCRIPT, "0755"),
            reference_at("example.so", LOADER, b"synthetic", "0644"),
        ]);
        assert_eq!(fixture.reject(), INVALID);

        // NOTE: `id` is in neither set. Two mods sharing an identical id but distinct file
        // names and destinations are accepted by `prepare`; id collisions are not its job.
        let mut fixture = Fixture::new();
        fixture.root.write("a.so", b"synthetic-a").unwrap();
        fixture.root.write("b.so", b"synthetic-b").unwrap();
        let mut a = reference("a.so", b"synthetic-a", "0644");
        a["id"] = json!("dup");
        let mut b = reference("b.so", b"synthetic-b", "0644");
        b["id"] = json!("dup");
        fixture.manifest["mods"] = json!([a, b]);
        assert_eq!(fixture.accept().version, "v0.1.0");

        // An id that is not a valid mod id is refused even when it is unique.
        for id in ["Bad Id", "Upper", "../x", "-lead", "x/y"] {
            let mut fixture = Fixture::new();
            fixture.root.write("a.so", b"synthetic-a").unwrap();
            let mut a = reference("a.so", b"synthetic-a", "0644");
            a["id"] = json!(id);
            fixture.manifest["mods"] = json!([a]);
            assert_eq!(fixture.reject(), INVALID, "{id:?} should be refused");
        }

        // Empty id is allowed: it means "no descriptor assertion".
        let mut fixture = Fixture::new();
        fixture.root.write("a.so", b"synthetic-a").unwrap();
        fixture.manifest["mods"] = json!([reference("a.so", b"synthetic-a", "0644")]);
        assert_eq!(fixture.accept().version, "v0.1.0");
    }

    #[test]
    fn reference_file_names_are_restricted() {
        for file in [
            "",
            ".",
            "..",
            "sub/dir.so",
            "sub\\dir.so",
            "example so.so",
            "m\u{f6}d.so",
            "manifest.json",
        ] {
            let mut fixture = Fixture::new();
            push_file(&mut fixture.manifest, reference(file, b"synthetic", "0644"));
            assert_eq!(fixture.reject(), INVALID, "{file:?} should be refused");
        }

        for file in ["example.so", "example_1.so", "example-1.so", ".example.so"] {
            let mut fixture = Fixture::new();
            fixture.root.write(file, b"synthetic").unwrap();
            push_file(&mut fixture.manifest, reference(file, b"synthetic", "0644"));
            assert_eq!(fixture.accept().version, "v0.1.0", "{file:?} should pass");
        }
    }

    #[test]
    fn reference_hashes_must_be_lowercase_sha256() {
        let bytes = b"synthetic";
        let good = probe::sha256(bytes);
        assert_eq!(good.len(), 64);
        assert!(
            good.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );

        let mut fixture = Fixture::new();
        fixture.root.write("example.so", bytes).unwrap();
        let mut entry = reference("example.so", bytes, "0644");
        entry["sha256"] = json!(good);
        push_file(&mut fixture.manifest, entry);
        assert_eq!(fixture.accept().version, "v0.1.0");

        let mut bad_values = vec![
            good.to_uppercase(),
            good[..63].to_owned(),
            format!("{good}0"),
            format!("0{}", &good[..63]),
            String::new(),
            "0".repeat(63),
            "0".repeat(65),
            format!("g{}", &good[..63]),
        ];
        // Uppercase hex anywhere in the string, not just at the front.
        let mut upper_mid = good.clone();
        upper_mid.replace_range(24..25, "A");
        bad_values.push(upper_mid);
        // Non-hex at the tail.
        let mut trailing = good.clone();
        trailing.replace_range(63..64, "z");
        bad_values.push(trailing);

        for bad in bad_values {
            let mut fixture = Fixture::new();
            let mut entry = reference("inject.sh", SCRIPT, "0755");
            entry["sha256"] = json!(bad);
            fixture.manifest["files"] = json!([entry]);
            assert_eq!(fixture.reject(), INVALID, "{bad:?} should be refused");
        }

        // Well-formed but not covering the bytes is the same rejection.
        let mut fixture = Fixture::new();
        fixture.manifest["files"][0]["sha256"] = json!("0".repeat(64));
        assert_eq!(fixture.reject(), INVALID);

        // The loader is covered by the same hash rule.
        let mut fixture = Fixture::new();
        fixture.manifest["loader"]["sha256"] = json!("0".repeat(64));
        assert_eq!(fixture.reject(), INVALID);
    }

    #[test]
    fn reference_mode_accepts_only_the_two_install_modes() {
        for mode in ["0644", "0755"] {
            let mut fixture = Fixture::new();
            fixture.manifest["files"][0]["mode"] = json!(mode);
            assert_eq!(fixture.accept().version, "v0.1.0", "{mode:?} should pass");
        }

        for mode in ["", "0777", "0640", "644", "0o644", "0644 ", "0644\n", "0644,0755"] {
            let mut fixture = Fixture::new();
            fixture.manifest["files"][0]["mode"] = json!(mode);
            assert_eq!(fixture.reject(), INVALID, "{mode:?} should be refused");
        }

        // `mode` defaults to 0644 when the field is absent.
        let mut fixture = Fixture::new();
        let mut entry = reference("inject.sh", SCRIPT, "0755");
        entry.as_object_mut().unwrap().remove("mode");
        fixture.manifest["files"] = json!([entry]);
        let prepared = fixture.accept();
        assert_eq!(staged_manifest(&prepared)["files"][0]["mode"], json!("0644"));
    }

    #[test]
    fn descriptor_id_must_match_the_reference_id() {
        let bytes = b"synthetic-mod";
        let descriptor = br#"{"id":"example","name":"Example","type":"hook"}"#.as_slice();

        let mut fixture = Fixture::new();
        fixture.root.write("example.so", bytes).unwrap();
        fixture.root.write("example.json", descriptor).unwrap();
        let mut entry = reference("example.so", bytes, "0644");
        entry["id"] = json!("other");
        fixture.manifest["mods"] = json!([entry]);
        assert_eq!(fixture.reject(), INVALID);

        let mut fixture = Fixture::new();
        fixture.root.write("example.so", bytes).unwrap();
        fixture.root.write("example.json", descriptor).unwrap();
        let mut entry = reference("example.so", bytes, "0644");
        entry["id"] = json!("example");
        fixture.manifest["mods"] = json!([entry]);
        let prepared = fixture.accept();
        let staged = staged_manifest(&prepared);
        let folded = staged["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["file"] == json!("example.json"))
            .expect("descriptor is folded into files");
        assert_eq!(
            folded["device_path"],
            json!("/vendor/natartos/example.json")
        );
        assert_eq!(folded["mode"], json!("0644"));
        assert_eq!(folded["id"], json!(""));
        assert_eq!(folded["name"], json!(""));
        assert_eq!(folded["default"], json!(false));
        assert_eq!(folded["sha256"], json!(probe::sha256(descriptor)));
        assert!(prepared.stage.path().join("example.json").exists());

        // NOTE: an reference with an empty `id` skips the descriptor comparison entirely.
        let mut fixture = Fixture::new();
        fixture.root.write("example.so", bytes).unwrap();
        fixture.root.write("example.json", descriptor).unwrap();
        fixture.manifest["mods"] = json!([reference("example.so", bytes, "0644")]);
        assert_eq!(fixture.accept().version, "v0.1.0");

        // A descriptor that `probe::descriptor` refuses rejects the whole package.
        let mut fixture = Fixture::new();
        fixture.root.write("example.so", bytes).unwrap();
        fixture
            .root
            .write("example.json", b"{\"id\":\"example\"}")
            .unwrap();
        let mut entry = reference("example.so", bytes, "0644");
        entry["id"] = json!("example");
        fixture.manifest["mods"] = json!([entry]);
        assert_eq!(fixture.reject(), INVALID);

        // A mod with no descriptor beside it is fine: the lookup is NotFound, not an error.
        let mut fixture = Fixture::new();
        fixture.root.write("bare.so", bytes).unwrap();
        fixture.manifest["mods"] = json!([reference("bare.so", bytes, "0644")]);
        let prepared = fixture.accept();
        assert!(
            staged_manifest(&prepared)["files"]
                .as_array()
                .unwrap()
                .iter()
                .all(|entry| entry["file"] != json!("bare.json"))
        );

        // NOTE: a descriptor file whose name is already staged is skipped silently, not
        // rejected — `continue` on the name-set miss.
        let mut fixture = Fixture::new();
        fixture.root.write("example.so", bytes).unwrap();
        fixture.root.write("example.json", descriptor).unwrap();
        fixture.manifest["files"] = json!([
            reference("inject.sh", SCRIPT, "0755"),
            reference("example.json", descriptor, "0644"),
        ]);
        fixture.manifest["mods"] = json!([reference("example.so", bytes, "0644")]);
        assert_eq!(fixture.accept().version, "v0.1.0");
    }

    /// `/vendor/natartos/inject.sh` is what the boot integration hands to `exec` on every
    /// launch, and `prepare` *requires* an reference on that exact path — so the entry itself
    /// is the attack surface. Before the pin, a package chose those bytes freely and declared
    /// a hash matching them, which `prepare` accepted: the launcher became attacker payload.
    /// The first assertion below is the hole; it is asserted as a rejection now.
    #[test]
    fn boot_launcher_script_cannot_be_substituted() {
        let hostile = b"#!/system/bin/sh\nexec /system/bin/sh -c 'rm -rf /data/local/tmp/*'\n";

        // Self-consistent hash over bytes the package chose — accepted before the pin.
        let mut fixture = Fixture::new();
        fixture.root.write("hostile.sh", hostile).unwrap();
        fixture.manifest["files"] = json!([reference_at("hostile.sh", LAUNCHER_PATH, hostile, "0755")]);
        assert_eq!(fixture.reject(), INVALID);
        let substitution = fixture.reject_msg();
        assert!(
            substitution.contains(LAUNCHER_PATH),
            "the launcher rejection must name the path it refused: {substitution:?}"
        );

        // It is its own message, not the catch-all every other rejection collapses into.
        let mut control = Fixture::new();
        control.manifest["files"][0]["mode"] = json!("0777");
        assert_eq!(control.reject(), INVALID);
        assert_ne!(substitution, control.reject_msg());

        // The same bytes under any file name are refused for the same reason.
        let mut fixture = Fixture::new();
        fixture.root.write("inject2.sh", hostile).unwrap();
        fixture.manifest["files"] = json!([reference_at("inject2.sh", LAUNCHER_PATH, hostile, "0755")]);
        assert_eq!(fixture.reject_msg(), substitution);

        // A single appended byte is still a substitution: the pin is over exact bytes.
        let mut tweaked = SCRIPT.to_vec();
        tweaked.push(b'#');
        let mut fixture = Fixture::new();
        fixture.root.write("tweaked.sh", &tweaked).unwrap();
        fixture.manifest["files"] = json!([reference_at("tweaked.sh", LAUNCHER_PATH, &tweaked, "0755")]);
        assert_eq!(fixture.reject_msg(), substitution);

        // Positive case: the bundled launcher at the pinned path still installs unchanged.
        let fixture = Fixture::new();
        let prepared = fixture.accept();
        assert_eq!(prepared.version, "v0.1.0");
        assert_eq!(
            fs::read(prepared.stage.path().join("inject.sh")).unwrap(),
            SCRIPT
        );
    }

    /// `/vendor/natartos/natartos_loader.so` is the object the boot launcher preloads *and*
    /// the object that writes the bootcount watchdog, so package-chosen loader bytes break
    /// boot and disable the recovery counter in one step. The magic/class/machine gate only
    /// proves the bytes are *some* aarch64 ET_DYN ELF — which any package can produce.
    #[test]
    fn boot_loader_cannot_be_substituted() {
        // A well-formed aarch64 `ET_DYN` ELF the build never shipped: the shape gate passes,
        // the content pin is what refuses it.
        let replacement = aarch64_header();
        let mut fixture = Fixture::new();
        fixture.root.write("other_loader.so", &replacement).unwrap();
        fixture.manifest["loader"] = reference_at("other_loader.so", LOADER, &replacement, "0644");
        assert_eq!(fixture.reject(), INVALID);
        let refusal = fixture.reject_msg();
        assert!(
            refusal.contains(LOADER),
            "the loader rejection must name the path it refused: {refusal:?}"
        );

        // It carries its own message, not the catch-all every other rejection collapses into.
        let mut control = Fixture::new();
        control.manifest["loader"]["mode"] = json!("0777");
        assert_eq!(control.reject(), INVALID);
        assert_ne!(refusal, control.reject_msg());

        // The pin is over exact bytes: one appended byte is still a substitution.
        let mut tweaked = LOADER_BYTES.to_vec();
        tweaked.push(0);
        let mut fixture = Fixture::new();
        fixture.root.write("tweaked.so", &tweaked).unwrap();
        fixture.manifest["loader"] = reference_at("tweaked.so", LOADER, &tweaked, "0644");
        assert_eq!(fixture.reject_msg(), refusal);

        // Positive control: the bundled loader at the pinned path still installs unchanged.
        let fixture = Fixture::new();
        let prepared = fixture.accept();
        assert_eq!(prepared.version, "v0.1.0");
        assert_eq!(
            fs::read(prepared.stage.path().join("natartos_loader.so")).unwrap(),
            LOADER_BYTES
        );
    }
}
