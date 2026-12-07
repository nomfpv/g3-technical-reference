//! Settings live in `%APPDATA%/g3workbench/config.json`. First launch imports the
//! legacy profile or creates defaults. Unreadable settings are left in place.
//! `mono_size` is sanitised on load — non-finite becomes 12.0, then clamped to
//! 11.0..=15.0 — while a wrong-typed field rejects the whole file to defaults.
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

const CONFIG_PATH: &str = "g3workbench/config.json";
const LEGACY_CONFIG_PATH: &str = "goggles-ui/config.json";
const READ_NOTICE: &str = "Settings could not be read. Defaults loaded.";
const LEGACY_READ_NOTICE: &str = "Legacy settings could not be read. Defaults loaded.";

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub backend_path: String,
    pub platform_dir: String,
    pub accent: [u8; 3],
    pub mono_size: f32,
    pub compact: bool,
    pub drawer_open: bool,
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            backend_path: String::new(),
            platform_dir: String::new(),
            accent: [76, 141, 255],
            mono_size: 12.0,
            compact: false,
            drawer_open: true,
        }
    }
}
fn settings_root() -> PathBuf {
    std::env::var_os("APPDATA")
        .filter(|root| !root.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

fn path() -> PathBuf {
    settings_root().join(CONFIG_PATH)
}

pub fn load() -> (Saved, Option<String>) {
    let root = settings_root();
    let path = root.join(CONFIG_PATH);
    match read_saved(&path) {
        Ok(saved) => (saved, None),
        Err(cause) if cause.kind() == ErrorKind::NotFound => {
            initialize(&path, &root.join(LEGACY_CONFIG_PATH))
        }
        Err(_) => (Saved::default(), Some(READ_NOTICE.into())),
    }
}

fn read_saved(path: &Path) -> io::Result<Saved> {
    let mut saved: Saved = serde_json::from_slice(&fs::read(path)?)?;
    if !saved.mono_size.is_finite() {
        saved.mono_size = 12.0;
    }
    saved.mono_size = saved.mono_size.clamp(11.0, 15.0);
    Ok(saved)
}

fn initialize(path: &Path, legacy_path: &Path) -> (Saved, Option<String>) {
    let (saved, notice) = match read_saved(legacy_path) {
        Ok(saved) => (saved, None),
        Err(cause) if cause.kind() == ErrorKind::NotFound => (Saved::default(), None),
        Err(_) => (Saved::default(), Some(LEGACY_READ_NOTICE)),
    };
    match create_settings(path, &saved) {
        Ok(()) => (saved, notice.map(str::to_owned)),
        Err(cause) if cause.kind() == ErrorKind::AlreadyExists && path.is_file() => {
            // Another launch initialized the profile after our first read.
            match read_saved(path) {
                Ok(current) => (current, None),
                Err(_) => (Saved::default(), Some(READ_NOTICE.into())),
            }
        }
        Err(cause) => {
            let failure = format!("Could not create settings at {}: {cause}", path.display());
            let notice = match notice {
                Some(notice) => format!("{notice} {failure}"),
                None => failure,
            };
            (saved, Some(notice))
        }
    }
}

fn create_settings(path: &Path, saved: &Saved) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(saved)?;
    create_parent(path)?;
    // create_new avoids overwriting a profile created by another launch.
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let result = file.write_all(&bytes);
    if result.is_err() {
        drop(file);
        // A failed first write should be retryable on the next launch.
        let _ = fs::remove_file(path);
    }
    result
}

fn create_parent(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

pub fn save(saved: &Saved) -> Result<(), String> {
    let path = path();
    let bytes = serde_json::to_vec_pretty(saved).map_err(|e| e.to_string())?;
    create_parent(&path).map_err(|e| e.to_string())?;
    fs::write(path, bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Saved derives Serialize/Deserialize but not PartialEq/Debug, so comparisons are
    // field-by-field. Adding derives would be a change to non-test code.
    fn assert_same_fields(actual: &Saved, expected: &Saved) {
        assert_eq!(actual.backend_path, expected.backend_path, "backend_path");
        assert_eq!(actual.platform_dir, expected.platform_dir, "platform_dir");
        assert_eq!(actual.accent, expected.accent, "accent");
        assert_eq!(actual.mono_size, expected.mono_size, "mono_size");
        assert_eq!(actual.compact, expected.compact, "compact");
        assert_eq!(actual.drawer_open, expected.drawer_open, "drawer_open");
    }

    fn non_default() -> Saved {
        Saved {
            backend_path: "C:\\tools\\gogglesctl-backend.exe".to_string(),
            platform_dir: "D:\\work\\g3\\platform".to_string(),
            accent: [12, 200, 7],
            mono_size: 13.5,
            compact: true,
            drawer_open: false,
        }
    }

    #[test]
    fn non_default_fixture_is_actually_non_default() {
        // Guards the round-trip test: if a fixture value drifted into the default,
        // that test would silently stop proving anything.
        let defaults = Saved::default();
        let sample = non_default();
        assert_ne!(sample.backend_path, defaults.backend_path);
        assert_ne!(sample.platform_dir, defaults.platform_dir);
        assert_ne!(sample.accent, defaults.accent);
        assert_ne!(sample.mono_size, defaults.mono_size);
        assert_ne!(sample.compact, defaults.compact);
        assert_ne!(sample.drawer_open, defaults.drawer_open);
    }

    #[test]
    fn json_round_trip_preserves_every_field() {
        let original = non_default();
        let text = serde_json::to_string(&original).expect("serialize Saved");
        let restored: Saved = serde_json::from_str(&text).expect("deserialize Saved");
        assert_same_fields(&restored, &original);

        // Pretty output (what save() writes) must round-trip identically too.
        let pretty = serde_json::to_string_pretty(&original).expect("serialize Saved pretty");
        let restored_pretty: Saved = serde_json::from_str(&pretty).expect("deserialize Saved pretty");
        assert_same_fields(&restored_pretty, &original);
    }

    #[test]
    fn round_trip_of_defaults_preserves_every_field() {
        let original = Saved::default();
        let text = serde_json::to_string(&original).expect("serialize Saved");
        let restored: Saved = serde_json::from_str(&text).expect("deserialize Saved");
        assert_same_fields(&restored, &original);
    }

    #[test]
    fn empty_object_yields_exactly_saved_default() {
        // Saved carries #[serde(default)] at the container level, so every field is
        // optional and a missing field falls back to Saved::default(). No field is
        // required, so this is a success case rather than an error case.
        let from_empty: Saved = serde_json::from_str("{}").expect("{}" );
        assert_same_fields(&from_empty, &Saved::default());
        // The literal defaults from the impl, spelled out so a change to them is caught.
        assert_eq!(from_empty.backend_path, "");
        assert_eq!(from_empty.platform_dir, "");
        assert_eq!(from_empty.accent, [76, 141, 255]);
        assert_eq!(from_empty.mono_size, 12.0);
        assert!(!from_empty.compact);
        assert!(from_empty.drawer_open);
    }

    #[test]
    fn partial_object_fills_only_missing_fields_from_default() {
        let parsed: Saved = serde_json::from_str(r#"{"compact":true}"#).expect("partial object");
        let defaults = Saved::default();
        assert!(parsed.compact);
        assert_eq!(parsed.backend_path, defaults.backend_path);
        assert_eq!(parsed.platform_dir, defaults.platform_dir);
        assert_eq!(parsed.accent, defaults.accent);
        assert_eq!(parsed.mono_size, defaults.mono_size);
        assert_eq!(parsed.drawer_open, defaults.drawer_open);
    }

    #[test]
    fn unknown_fields_are_accepted_and_ignored() {
        // No #[serde(deny_unknown_fields)] anywhere on Saved, so serde's default
        // behaviour applies: unknown keys are skipped, not rejected.
        let json = r#"{
            "backend_path": "C:\\bin\\backend.exe",
            "totally_unknown_field": 1234,
            "another_unknown": [1, 2, 3],
            "nested_unknown": {"a": null}
        }"#;
        let parsed: Saved = serde_json::from_str(json).expect("unknown fields must not fail");
        assert_eq!(parsed.backend_path, r"C:\bin\backend.exe");
        let defaults = Saved::default();
        assert_eq!(parsed.platform_dir, defaults.platform_dir);
        assert_eq!(parsed.accent, defaults.accent);
        assert_eq!(parsed.mono_size, defaults.mono_size);
        assert_eq!(parsed.compact, defaults.compact);
        assert_eq!(parsed.drawer_open, defaults.drawer_open);
    }

    #[test]
    fn wrong_type_for_known_field_is_an_error() {
        // #[serde(default)] only covers *missing* fields, not present-but-invalid ones.
        // load() turns this into (Saved::default(), Some("Settings could not be read...")).
        assert!(serde_json::from_str::<Saved>(r#"{"mono_size":null}"#).is_err());
        assert!(serde_json::from_str::<Saved>(r#"{"mono_size":"big"}"#).is_err());
        assert!(serde_json::from_str::<Saved>(r#"{"compact":1}"#).is_err());
        assert!(serde_json::from_str::<Saved>(r#"{"accent":[1,2]}"#).is_err());
    }

    #[test]
    fn path_ends_with_g3workbench_config_json() {
        // path() only reads APPDATA and falls back to temp_dir(); calling it writes
        // nothing and does not touch the user profile. It shares ENV_LOCK because the
        // load()/save() tests below redirect APPDATA for their duration.
        let _env = env_lock();
        let p = path();
        assert_eq!(p.file_name().and_then(|n| n.to_str()), Some("config.json"));
        assert_eq!(
            p.parent()
                .and_then(|d| d.file_name())
                .and_then(|n| n.to_str()),
            Some("g3workbench")
        );
        // Deterministic within one test run (no per-call randomness).
        assert_eq!(p, path());

        // Mirrors path()'s own base selection: APPDATA when set, else temp_dir().
        let expected_base = std::env::var_os("APPDATA")
            .filter(|root| !root.is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        assert_eq!(p, expected_base.join("g3workbench").join("config.json"));
    }

    // ---------- load()/save(): the branches that need a file ----------
    //
    // Both go through path(), which reads APPDATA. APPDATA is process-global, so every
    // test that touches it holds ENV_LOCK; the guard also points APPDATA at a private
    // directory under temp_dir(), so nothing here reads or writes the real profile.

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn env_lock() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    /// Redirects APPDATA to a fresh directory for its lifetime and restores the
    /// previous value on drop.
    struct TempAppData {
        previous: Option<std::ffi::OsString>,
        root: std::path::PathBuf,
    }

    impl TempAppData {
        fn new(tag: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("g3workbench-test-{tag}-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&root).expect("create temp root");
            let previous = std::env::var_os("APPDATA");
            std::env::set_var("APPDATA", &root);
            Self { previous, root }
        }

        /// The directory load()/save() resolve to, i.e. `<root>/g3workbench`.
        fn dir(&self) -> std::path::PathBuf {
            self.root.join("g3workbench")
        }

        fn file(&self) -> std::path::PathBuf {
            self.dir().join("config.json")
        }

        fn write_json(&self, text: &str) {
            std::fs::create_dir_all(self.dir()).expect("create config dir");
            std::fs::write(self.file(), text.as_bytes()).expect("write config.json");
        }

        fn write_legacy(&self, text: &str) -> PathBuf {
            let path = self.root.join(LEGACY_CONFIG_PATH);
            fs::create_dir_all(path.parent().unwrap()).expect("create legacy config dir");
            fs::write(&path, text).expect("write legacy config");
            path
        }
    }

    impl Drop for TempAppData {
        fn drop(&mut self) {
            match &self.previous {
                Some(value) => std::env::set_var("APPDATA", value),
                None => std::env::remove_var("APPDATA"),
            }
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    const NOTICE: &str = READ_NOTICE;

    #[test]
    fn load_without_a_file_creates_defaults_and_returns_no_notice() {
        let _env = env_lock();
        let appdata = TempAppData::new("load-missing");
        assert!(!appdata.file().exists());

        let (loaded, notice) = load();
        // NotFound is the ordinary first-run path, not an error worth a banner.
        assert_eq!(notice, None);
        let defaults = Saved::default();
        assert_same_fields(&loaded, &defaults);
        assert_same_fields(&read_saved(&appdata.file()).unwrap(), &defaults);
    }

    #[test]
    fn load_imports_legacy_preferences_once_and_keeps_both_files() {
        let _env = env_lock();
        let appdata = TempAppData::new("load-legacy");
        let original = non_default();
        let legacy_json = serde_json::to_string(&original).unwrap();
        let legacy_path = appdata.write_legacy(&legacy_json);
        let (loaded, notice) = load();
        assert_eq!(notice, None);
        assert_same_fields(&loaded, &original);
        assert_same_fields(&read_saved(&appdata.file()).unwrap(), &original);
        assert_eq!(fs::read_to_string(&legacy_path).unwrap(), legacy_json);

        save(&Saved::default()).unwrap();
        let (loaded, notice) = load();
        assert_eq!(notice, None);
        assert_same_fields(&loaded, &Saved::default());
        assert_eq!(fs::read_to_string(legacy_path).unwrap(), legacy_json);
    }

    #[test]
    fn malformed_legacy_creates_defaults_and_keeps_the_original_bytes() {
        let _env = env_lock();
        let appdata = TempAppData::new("load-malformed-legacy");
        let legacy_path = appdata.write_legacy("invalid JSON");
        let (loaded, notice) = load();
        assert_eq!(notice.as_deref(), Some(LEGACY_READ_NOTICE));
        assert_same_fields(&loaded, &Saved::default());
        assert_same_fields(&read_saved(&appdata.file()).unwrap(), &Saved::default());
        assert_eq!(fs::read_to_string(legacy_path).unwrap(), "invalid JSON");
    }

    #[test]
    fn initialization_failure_keeps_imported_settings_usable() {
        let _env = env_lock();
        let appdata = TempAppData::new("initialize-blocked");
        let original = non_default();
        appdata.write_legacy(&serde_json::to_string(&original).unwrap());
        fs::write(appdata.dir(), "occupied").unwrap();

        let (loaded, notice) = load();
        assert_same_fields(&loaded, &original);
        assert!(notice.unwrap().starts_with("Could not create settings at "));
    }

    #[test]
    fn load_of_an_unreadable_document_falls_back_and_reports_once() {
        let _env = env_lock();
        let appdata = TempAppData::new("load-garbage");
        appdata.write_legacy(&serde_json::to_string(&non_default()).unwrap());
        // Truncated, empty and wrong-root-type all land on the same from_slice error
        // arm. A bare `[]` is *not* in this list: see the positional-array test below.
        for text in ["", "{ this is not json", "{\"accent\": [1, 2, 3", "null"] {
            appdata.write_json(text);
            let (loaded, notice) = load();
            assert_eq!(notice.as_deref(), Some(NOTICE), "input {text:?}");
            let defaults = Saved::default();
            assert_same_fields(&loaded, &defaults);
            assert_eq!(fs::read_to_string(appdata.file()).unwrap(), text);
        }
    }

    #[test]
    fn save_then_load_round_trips_through_the_config_file() {
        let _env = env_lock();
        let appdata = TempAppData::new("save-round-trip");
        assert!(!appdata.dir().exists(), "save is what creates the directory");

        save(&non_default()).expect("save");
        assert!(appdata.dir().is_dir(), "save creates APPDATA/g3workbench");
        assert!(appdata.file().is_file());

        let (loaded, notice) = load();
        assert_eq!(notice, None, "a file save() wrote must load clean");
        let original = non_default();
        assert_same_fields(&loaded, &original);
    }

    #[test]
    fn save_overwrites_the_previous_file_rather_than_appending() {
        let _env = env_lock();
        let appdata = TempAppData::new("save-overwrite");
        save(&Saved::default()).expect("first save");
        save(&non_default()).expect("second save");

        let text = std::fs::read_to_string(appdata.file()).expect("read back");
        // One JSON document, not two concatenated ones (which would not re-parse).
        assert_eq!(text.matches("\"mono_size\"").count(), 1);
        let (loaded, _) = load();
        let original = non_default();
        assert_same_fields(&loaded, &original);
    }

    #[test]
    fn save_reports_an_error_when_the_directory_path_is_a_file() {
        // save()'s create_dir_all arm. A file sitting where the directory belongs is
        // the portable way to fail it without touching permissions.
        let _env = env_lock();
        let appdata = TempAppData::new("save-blocked");
        std::fs::write(appdata.dir(), b"not a directory").expect("occupy the directory path");

        let error = save(&Saved::default()).expect_err("create_dir_all must fail");
        assert!(!error.is_empty(), "the io text reaches the notice line");
    }

    #[test]
    fn load_clamps_mono_size_into_the_supported_range() {
        // load()'s clamp branch; 11.0 and 15.0 are the inclusive ends of the font-size
        // control, so both are kept and everything outside snaps to the nearest end.
        let _env = env_lock();
        let appdata = TempAppData::new("load-clamp");
        let cases: [(f32, f32); 8] = [
            (-42.0, 11.0),
            (0.0, 11.0),
            (10.999, 11.0),
            (11.0, 11.0),
            (12.0, 12.0),
            (15.0, 15.0),
            (15.001, 15.0),
            (10_000.0, 15.0),
        ];
        for (written, expected) in cases {
            appdata.write_json(&format!("{{\"mono_size\": {written}}}"));
            let (loaded, notice) = load();
            assert_eq!(notice, None, "an in-range float is not an error");
            assert_eq!(loaded.mono_size, expected, "written {written}");
        }
    }

    #[test]
    fn load_keeps_the_other_fields_verbatim_while_clamping() {
        let _env = env_lock();
        let appdata = TempAppData::new("load-clamp-rest");
        appdata.write_json(
            r#"{"backend_path":"C:\\tools\\backend.exe","platform_dir":"D:\\g3","accent":[0,0,0],"mono_size":99,"compact":true,"drawer_open":false}"#,
        );

        let (loaded, notice) = load();
        assert_eq!(notice, None);
        assert_eq!(loaded.mono_size, 15.0);
        assert_eq!(loaded.backend_path, r"C:\tools\backend.exe");
        assert_eq!(loaded.platform_dir, r"D:\g3");
        assert_eq!(loaded.accent, [0, 0, 0], "black is a colour, not a sentinel");
        assert!(loaded.compact);
        assert!(!loaded.drawer_open);
    }

    #[test]
    fn load_rejects_number_literals_outside_a_field_range() {
        // Only mono_size is sanitised after parsing. A present-but-invalid accent
        // component, bool or string is a parse error, so the whole file is discarded.
        let _env = env_lock();
        let appdata = TempAppData::new("load-range");
        for json in [
            r#"{"accent":[256,0,0]}"#,
            r#"{"accent":[-1,0,0]}"#,
            r#"{"accent":[0,0,0,0]}"#,
            r#"{"compact":2}"#,
            r#"{"mono_size":"12"}"#,
            // A float literal too large for f32 is a parse error ("number out of
            // range"), which is why load()'s is_finite guard cannot see it either.
            r#"{"mono_size":1e400}"#,
            r#"{"drawer_open":null}"#,
        ] {
            appdata.write_json(json);
            let (loaded, notice) = load();
            assert_eq!(notice.as_deref(), Some(NOTICE), "input {json}");
            let defaults = Saved::default();
            assert_same_fields(&loaded, &defaults);
        }
    }

    #[test]
    fn load_passes_empty_and_spaced_strings_through_unchanged() {
        let _env = env_lock();
        let appdata = TempAppData::new("load-strings");
        appdata.write_json(r#"{"backend_path":"","platform_dir":"  C:\\a b\\  "}"#);

        let (loaded, notice) = load();
        assert_eq!(notice, None);
        // Empty backend_path means "use the bundled backend" (app.rs Source::Process),
        // so it must survive as empty rather than be treated as malformed.
        assert_eq!(loaded.backend_path, "");
        assert_eq!(loaded.platform_dir, "  C:\\a b\\  ", "a path is never trimmed");
    }

    #[test]
    fn load_accepts_a_json_array_as_a_positional_document() {
        // Current behaviour: serde's derive lets a struct be read from a JSON *array*
        // as well as an object, filling fields in declaration order and taking the
        // container-level default for any field the array omits. No call site writes
        // that shape, so it is only reachable from a hand-edited file. Asserted as-is.
        let _env = env_lock();
        let appdata = TempAppData::new("load-array");

        appdata.write_json("[]");
        let (loaded, notice) = load();
        assert_eq!(notice, None, "an empty array is a complete, all-default document");
        let defaults = Saved::default();
        assert_same_fields(&loaded, &defaults);

        // Declaration order: backend_path, platform_dir, accent, mono_size, compact,
        // drawer_open.
        appdata.write_json(r#"["C:\\b.exe","D:\\p",[12,200,7],13.5,true,false]"#);
        let (positional, notice) = load();
        assert_eq!(notice, None);
        assert_eq!(positional.backend_path, r"C:\b.exe");
        assert_eq!(positional.platform_dir, r"D:\p");
        assert_eq!(positional.accent, [12, 200, 7]);
        assert_eq!(positional.mono_size, 13.5);
        assert!(positional.compact);
        assert!(!positional.drawer_open);
    }

    #[test]
    fn path_falls_back_to_the_temp_directory_without_appdata() {
        // path()'s `unwrap_or_else(temp_dir)` arm. APPDATA is restored afterwards so
        // the other tests still see a real value.
        let _env = env_lock();
        let previous = std::env::var_os("APPDATA");
        std::env::remove_var("APPDATA");

        let resolved = path();

        match previous {
            Some(value) => std::env::set_var("APPDATA", value),
            None => {}
        }
        assert_eq!(
            resolved,
            std::env::temp_dir().join("g3workbench").join("config.json")
        );
    }

    #[test]
    fn load_of_a_directory_at_the_config_path_reports_a_notice() {
        // The last `Err(_)` arm: something exists at the path but cannot be read as a
        // file. A directory there gives a non-NotFound io error on every platform,
        // which is the difference between "first run" (no notice) and "broken
        // settings" (notice).
        let _env = env_lock();
        let appdata = TempAppData::new("load-dir");
        std::fs::create_dir_all(appdata.file()).expect("occupy the file path");

        let (loaded, notice) = load();
        assert_eq!(notice.as_deref(), Some(NOTICE));
        let defaults = Saved::default();
        assert_same_fields(&loaded, &defaults);
    }

    #[test]
    fn save_fails_when_the_config_file_is_a_directory() {
        // save()'s `write` arm: create_dir_all succeeds (the parent exists) and the
        // write itself is refused.
        let _env = env_lock();
        let appdata = TempAppData::new("save-write-blocked");
        std::fs::create_dir_all(appdata.file()).expect("occupy the file path");

        let error = save(&Saved::default()).expect_err("write must fail");
        assert!(!error.is_empty(), "the io text reaches the notice line");
    }

    // `!value.mono_size.is_finite()` is defence in depth and is not reachable from a
    // file: serde_json rejects the `NaN`/`Infinity` literals before the check runs.
    // The clamp cases above are the boundary coverage for that statement.
}
