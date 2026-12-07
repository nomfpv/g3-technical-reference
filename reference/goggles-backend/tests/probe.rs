mod common;
use common::*;
use gogglesctl_backend::{
    error::ErrorCode,
    package::Stage,
    probe::{self, FsReader},
};
use object::{
    LittleEndian, U16, U32, U64, elf,
    pod::{bytes_of, bytes_of_slice, from_bytes_mut},
};
use serde_json::json;

#[tokio::test]
async fn fixture_elf_checks_and_real_release_are_offline() {
    for (name, code) in [
        ("missing.so", ErrorCode::PluginNotFound),
        ("not_elf.so", ErrorCode::PluginNotElf),
        ("truncated.so", ErrorCode::PluginNotElf),
        ("x86_64.so", ErrorCode::PluginWrongArch),
        ("big_endian.so", ErrorCode::PluginWrongArch),
        ("elf32.so", ErrorCode::PluginWrongArch),
        ("executable.so", ErrorCode::PluginWrongArch),
        ("no_entry.so", ErrorCode::PluginNoEntry),
        ("undefined_entry.so", ErrorCode::PluginNoEntry),
        ("object_entry.so", ErrorCode::PluginNoEntry),
        ("hidden_entry.so", ErrorCode::PluginNoEntry),
        ("local_entry.so", ErrorCode::PluginNoEntry),
    ] {
        let be = backend();
        let reply = request(&be, json!({"cmd":"plugin.validate","path":fixture(name)})).await;
        assert_eq!(reply["ok"], true, "{name}");
        assert_eq!(reply["data"]["valid"], false, "{name}");
        assert_eq!(reply["data"]["reason_code"], json!(code), "{name}");
        no_calls(&be);
    }
    for name in ["valid.so", "release_mod_doom.so"] {
        let be = backend();
        let reply = request(&be, json!({"cmd":"plugin.validate","path":fixture(name)})).await;
        assert_eq!(reply["data"]["valid"], true, "{name}: {reply}");
        assert!(
            reply["data"]["exports"]
                .as_array()
                .unwrap()
                .contains(&json!("natartos_mod_init"))
        );
        no_calls(&be);
    }
}

fn elf_with_executable_markers(interpreter: bool, flags: u32) -> Vec<u8> {
    // Keep the existing ELF64 header, sections, and defined dynamic init symbol.
    let mut bytes = std::fs::read(fixture("valid.so")).unwrap();
    let dynamic = [
        elf::Dyn64 {
            d_tag: U64::new(LittleEndian, elf::DT_FLAGS_1.into()),
            d_val: U64::new(LittleEndian, flags.into()),
        },
        elf::Dyn64 {
            d_tag: U64::new(LittleEndian, elf::DT_NULL.into()),
            d_val: U64::new(LittleEndian, 0),
        },
    ];
    let dynamic = bytes_of_slice(&dynamic);
    let interp = b"/lib/ld-linux-aarch64.so.1\0";
    let phoff = bytes.len() as u64;
    let phentsize = size_of::<elf::ProgramHeader64<LittleEndian>>() as u16;
    let phnum = 1 + u16::from(interpreter);
    let (header, _) = from_bytes_mut::<elf::FileHeader64<LittleEndian>>(&mut bytes).unwrap();
    header.e_phoff = U64::new(LittleEndian, phoff);
    header.e_phentsize = U16::new(LittleEndian, phentsize);
    header.e_phnum = U16::new(LittleEndian, phnum);

    let dynamic_offset = phoff + u64::from(phentsize) * u64::from(phnum);
    let segment = |kind, offset, size, align| elf::ProgramHeader64 {
        p_type: U32::new(LittleEndian, kind),
        p_flags: U32::new(LittleEndian, elf::PF_R),
        p_offset: U64::new(LittleEndian, offset),
        p_vaddr: U64::new(LittleEndian, offset),
        p_paddr: U64::new(LittleEndian, offset),
        p_filesz: U64::new(LittleEndian, size),
        p_memsz: U64::new(LittleEndian, size),
        p_align: U64::new(LittleEndian, align),
    };
    if interpreter {
        bytes.extend_from_slice(bytes_of(&segment(
            elf::PT_INTERP,
            dynamic_offset + dynamic.len() as u64,
            interp.len() as u64,
            1,
        )));
    }
    bytes.extend_from_slice(bytes_of(&segment(
        elf::PT_DYNAMIC,
        dynamic_offset,
        dynamic.len() as u64,
        8,
    )));
    bytes.extend_from_slice(dynamic);
    if interpreter {
        bytes.extend_from_slice(interp);
    }
    bytes
}

#[tokio::test]
async fn executable_markers_are_rejected_independently() {
    let be = backend();
    let stage = Stage::new().unwrap();
    for (name, interpreter, flags, expected_error) in [
        ("interp.so", true, 0, Some(ErrorCode::PluginWrongArch)),
        (
            "pie.so",
            false,
            elf::DF_1_PIE,
            Some(ErrorCode::PluginWrongArch),
        ),
        ("shared.so", false, elf::DF_1_NOW, None),
    ] {
        stage
            .write(name, &elf_with_executable_markers(interpreter, flags))
            .unwrap();
        let reply = request(
            &be,
            json!({"cmd":"plugin.validate","path":stage.path().join(name)}),
        )
        .await;
        assert_eq!(reply["ok"], true, "{name}: {reply}");
        assert_eq!(
            reply["data"]["valid"],
            expected_error.is_none(),
            "{name}: {reply}"
        );
        if let Some(code) = expected_error {
            assert_eq!(reply["data"]["reason_code"], json!(code), "{name}: {reply}");
        } else {
            assert_eq!(reply["data"]["warnings"], json!(["no descriptor"]));
        }
    }
    no_calls(&be);
}

#[tokio::test]
async fn descriptors_hashes_warnings_and_first_failure() {
    let descriptors: [&[u8]; 7] = [
        b"broken",
        br#"{"id":"x","type":"app"}"#,
        br#"{"id":"","name":"X","type":"app"}"#,
        br#"{"id":"../x","name":"X","type":"hook"}"#,
        br#"{"id":"x","name":"X","type":"other"}"#,
        br#"{"id":"x","name":"X","type":"app","menu":{}}"#,
        br#"{"id":"x","name":"X","type":"app","menu":{"action":"unknown"}}"#,
    ];
    for descriptor in descriptors {
        let file = plugin(Some(descriptor));
        let invalid = probe::validate(&file.path().join("x.so"), Some(&"0".repeat(64)), &FsReader)
            .unwrap_err();
        assert_eq!(invalid.reason_code, ErrorCode::PluginDescriptorInvalid);
    }
    let descriptor = br#"{"id":"other-id","name":"Other","type":"hook","menu":null}"#;
    let file = plugin(Some(descriptor));
    let valid = probe::validate(&file.path().join("x.so"), None, &FsReader).unwrap();
    assert_eq!(valid.report.id, "other-id");
    assert!(valid.report.has_descriptor);
    assert!(
        valid
            .report
            .warnings
            .iter()
            .any(|w| w.contains("other-id") && w.contains("'x'"))
    );
    let hash = probe::sha256(&valid.bytes);
    assert!(probe::validate(&file.path().join("x.so"), Some(&hash), &FsReader).is_ok());
    assert_eq!(
        probe::validate(&file.path().join("x.so"), Some(&"0".repeat(64)), &FsReader)
            .unwrap_err()
            .reason_code,
        ErrorCode::PluginHashMismatch
    );
    for name in ["no_health.so", "function_health.so"] {
        let valid = probe::validate(&fixture(name), None, &FsReader).unwrap();
        assert!(
            valid
                .report
                .warnings
                .iter()
                .any(|w| w == "no exported health signal")
        );
    }
    let info = plugin(Some(
        br#"{"id":"x","name":"X","type":"app","menu":{"action":"info"}}"#,
    ));
    assert!(probe::validate(&info.path().join("x.so"), None, &FsReader).is_ok());
    let be = backend();
    let invalid = request(
        &be,
        json!({"cmd":"plugin.validate","path":fixture("missing.so")}),
    )
    .await;
    assert!(
        invalid["data"]["id"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );
    no_calls(&be);
}
#[test]
fn malformed_elf_tables_never_panic() {
    struct Reader(Vec<u8>);
    impl probe::ByteReader for Reader {
        fn regular(&self, _: &std::path::Path) -> std::io::Result<Vec<u8>> {
            Ok(self.0.clone())
        }
    }
    let path = std::path::Path::new("x.so");
    let bytes = std::fs::read(fixture("valid.so")).unwrap();
    for length in 0..bytes.len() {
        let _ = probe::validate(path, None, &Reader(bytes[..length].to_vec()));
    }
    let mut bytes = elf_with_executable_markers(false, 0);
    bytes.pop();
    assert_eq!(
        probe::validate(path, None, &Reader(bytes))
            .unwrap_err()
            .reason_code,
        ErrorCode::PluginNotElf
    );
}
