mod common;
use gogglesctl_backend::{
    dispatch::{Backend, Config},
    error::{ErrorCode, WireError},
    protocol::{Envelope, Observation, Request, structured},
    tool::{ReplayTool, argv},
    wire::{encode_response, serve},
};
use serde::{Serialize, Serializer};
use serde_json::{Value, json};
use std::sync::Arc;
async fn exchange(input: &[u8], statuses: usize) -> (Vec<Value>, ReplayTool) {
    let tool = ReplayTool::default();
    for _ in 0..statuses {
        tool.push(argv("status", &[]), common::healthy());
    }
    let backend = Arc::new(Backend::new(tool.clone(), Config::default()));
    let mut output = Vec::new();
    serve(std::io::Cursor::new(input.to_vec()), &mut output, backend)
        .await
        .unwrap();
    assert!(output.is_empty() || output.ends_with(b"\n"));
    let values = output
        .split(|b| *b == b'\n')
        .filter(|l| !l.is_empty())
        .map(|l| serde_json::from_slice(l).unwrap())
        .collect();
    (values, tool)
}
#[tokio::test]
async fn malformed_unknown_and_utf8_recover_in_order() {
    let (replies,tool)=exchange(b"{broken\n{\"cmd\":\"does-not-exist\"}\n\xff\xfe\n{\"cmd\":\"status\"}\r\n{\"cmd\":\"status\"}",2).await;
    assert_eq!(replies.len(), 5);
    assert_eq!(replies[0]["error"]["code"], "E_BAD_REQUEST");
    assert_eq!(replies[1]["error"]["code"], "E_UNKNOWN_CMD");
    assert_eq!(replies[2]["error"]["code"], "E_BAD_REQUEST");
    assert_eq!(replies[3]["ok"], true);
    assert_eq!(replies[4]["ok"], true);
    tool.assert_finished();
    assert!(exchange(b"", 0).await.0.is_empty());
}
#[test]
fn request_types_ranges_hashes_and_duplicate_fields_are_checked() {
    let invalid = [
        "",
        "null",
        "[]",
        "true",
        "42",
        "{}",
        "{\"cmd\":null}",
        "{\"cmd\":42}",
        r#"{"cmd":"mods.set","id":"doom"}"#,
        r#"{"cmd":"mods.set","id":"../doom","enabled":true}"#,
        r#"{"cmd":"mods.set","id":"doom","enabled":"false"}"#,
        r#"{"cmd":"plugin.validate"}"#,
        r#"{"cmd":"plugin.validate","path":"x.so","sha256":"ABC"}"#,
        r#"{"cmd":"safe.set"}"#,
        r#"{"cmd":"logs.tail","n":-1}"#,
        r#"{"cmd":"logs.tail","n":10001}"#,
        r#"{"cmd":"logs.tail","n":1.5}"#,
        r#"{"cmd":"snapshot","out":""}"#,
        r#"{"cmd":"status"}{}"#,
        r#"{"cmd":"status","cmd":"status"}"#,
        r#"{"cmd":"status","extra":1}"#,
        r#"{"cmd":"reboot","confirm":null}"#,
        r#"{"cmd":"mods.set","id":"a","id":"b","enabled":true}"#,
    ];
    for line in invalid {
        assert_eq!(
            Request::parse(line.as_bytes()).unwrap_err().code,
            ErrorCode::BadRequest,
            "{line}"
        );
    }
    for command in [
        json!({"cmd":"status"}),
        json!({"cmd":"mods.list"}),
        json!({"cmd":"mods.set","id":"doom","enabled":false}),
        json!({"cmd":"plugin.validate","path":"x.so"}),
        json!({"cmd":"plugin.install","path":"x.so","confirm":"x"}),
        json!({"cmd":"platform.install","confirm":"install"}),
        json!({"cmd":"platform.uninstall","confirm":"uninstall"}),
        json!({"cmd":"safe.set","on":false,"confirm":"safe-off"}),
        json!({"cmd":"reboot","confirm":"reboot"}),
        json!({"cmd":"logs.tail","n":0}),
        json!({"cmd":"snapshot","out":"snap.png"}),
        json!({"cmd":"adb.enable","confirm":"enable-adb"}),
    ] {
        assert!(Request::parse(&serde_json::to_vec(&command).unwrap()).is_ok());
    }
}
#[test]
fn unknown_structured_shapes_are_never_inferred_from_prose() {
    for output in [
        "Device present, ADB enabled, uid 0",
        r#"{"schema":2,"data":{}}"#,
        r#"{"schema":1,"data":{}}"#,
        "natartos status:\n  bootcount: 0\n",
    ] {
        assert!(structured::<Observation>(output).is_none());
    }
    let body = json!({"schema":1,"data":common::healthy()});
    assert!(structured::<Observation>(&body.to_string()).is_some());
}
#[test]
fn raw_output_is_verbatim_untruncated_and_one_line() {
    let raw = format!(
        "stdout\r\nstderr\n\"quotes\"\\path\0{}",
        "λ".repeat(1_000_000)
    );
    let reply: Envelope<()> = Envelope::failure(WireError::new(
        ErrorCode::ToolyaFailed,
        "Toolya exited unsuccessfully",
        raw.clone(),
    ));
    let bytes = encode_response(&reply);
    assert_eq!(bytes.iter().filter(|b| **b == b'\n').count(), 1);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["error"]["raw"], raw);
    assert!(parsed.get("data").is_none());
    assert_eq!(parsed["error"]["output"], json!([]));
}
pub fn broken_envelope() -> Value {
    struct Broken;
    impl Serialize for Broken {
        fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("injected serialization failure"))
        }
    }
    serde_json::from_slice(&encode_response(&Envelope::success(Broken))).unwrap()
}
#[test]
fn serialization_failure_is_a_complete_envelope() {
    assert_eq!(
        broken_envelope(),
        json!({"ok":false,"error":{"code":"E_BAD_ENVELOPE","msg":"Could not serialize response","raw":"","output":[]}})
    );
}
#[test]
fn runtime_dependencies_have_no_network_capability() {
    let allowed = [
        "gogglesctl-backend",
        "serde",
        "serde_core",
        "serde_derive",
        "serde_json",
        "tokio",
        "tokio-macros",
        "bytes",
        "pin-project-lite",
        "itoa",
        "memchr",
        "zmij",
        "proc-macro2",
        "quote",
        "syn",
        "unicode-ident",
        "object",
        "sha2",
        "digest",
        "block-buffer",
        "crypto-common",
        "generic-array",
        "typenum",
        "version_check",
        "cfg-if",
        "cpufeatures",
        "libc",
        "windows-sys",
        "windows-link",
    ];
    for package in include_str!("../Cargo.lock").lines().filter_map(|line| {
        line.strip_prefix("name = \"")
            .and_then(|s| s.strip_suffix('"'))
    }) {
        assert!(
            allowed.contains(&package),
            "review network capability for {package}"
        );
    }
    let manifest = include_str!("../Cargo.toml");
    assert!(!manifest.contains("\"net\""));
}
