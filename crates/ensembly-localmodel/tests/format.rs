//! L2e tests: `Model::verify` checks that a weights file starts like the declared
//! format. Every file here is a few bytes written by the test; no real weights.

use std::fs;
use std::path::Path;

use ensembly_localmodel::{Refusal, Registry};
use sha2::{Digest, Sha256};

const REV: &str = "8ad02b786ab81e33d465e1c80562640c55ab2877";

fn gguf() -> Vec<u8> {
    [b"GGUF".as_slice(), &3u32.to_le_bytes(), b"tensors"].concat()
}

fn safetensors(header: &[u8]) -> Vec<u8> {
    let len = u64::try_from(header.len()).expect("small");
    [len.to_le_bytes().as_slice(), header, b"data"].concat()
}

fn onnx() -> Vec<u8> {
    vec![0x08, 0x08, 0x12, 0x00]
}

/// Verify `bytes` written as `name` against a row that declares `format`.
fn verify(format: &str, name: &str, bytes: &[u8]) -> Result<(), Refusal> {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join(name), bytes).expect("write");
    let sha = format!("{:x}", Sha256::digest(bytes));
    let text = format!(
        "[[model]]\nmodel_ref = \"m1\"\nrepo = \"org/m\"\nrevision = \"{REV}\"\nformat = \"{format}\"\n\
         [[model.file]]\npath = \"{name}\"\nsize_bytes = {}\nsha256 = \"{sha}\"\n",
        bytes.len()
    );
    let registry = Registry::parse(&text).expect("fixture registry");
    registry.models()[0].verify(Path::new(dir.path()))
}

fn mismatch(result: &Result<(), Refusal>) -> bool {
    matches!(result, Err(Refusal::FormatMismatch { .. }))
}

#[test]
fn each_format_accepts_its_own_header() {
    assert!(verify("gguf", "w.gguf", &gguf()).is_ok());
    assert!(verify("safetensors", "w.safetensors", &safetensors(b"{\"a\":1}")).is_ok());
    assert!(verify("onnx", "w.onnx", &onnx()).is_ok());
}

#[test]
fn a_declared_format_must_match_the_header() {
    let cases: [(&str, &str, Vec<u8>); 6] = [
        ("gguf", "w.gguf", safetensors(b"{}")),
        ("gguf", "w.gguf", onnx()),
        ("safetensors", "w.safetensors", gguf()),
        ("safetensors", "w.safetensors", onnx()),
        ("onnx", "w.onnx", gguf()),
        ("onnx", "w.onnx", safetensors(b"{}")),
    ];
    for (format, name, bytes) in cases {
        let result = verify(format, name, &bytes);
        assert!(
            mismatch(&result),
            "{format} declared, wrong header: {result:?}"
        );
    }
}

#[test]
fn a_renamed_pickle_or_text_file_is_refused() {
    for (format, name) in [
        ("gguf", "w.gguf"),
        ("gguf", "w.bin"),
        ("safetensors", "w.safetensors"),
        ("onnx", "w.onnx"),
    ] {
        for bytes in [b"\x80\x04\x95pickle".as_slice(), b"plain text", b""] {
            let result = verify(format, name, bytes);
            assert!(mismatch(&result), "{format} {name} {bytes:?}: {result:?}");
        }
    }
}

#[test]
fn gguf_needs_a_known_version() {
    for version in [0u32, 4, 99] {
        let bytes = [b"GGUF".as_slice(), &version.to_le_bytes()].concat();
        assert!(
            mismatch(&verify("gguf", "w.gguf", &bytes)),
            "version {version}"
        );
    }
    assert!(
        mismatch(&verify("gguf", "w.gguf", b"GGU")),
        "truncated magic"
    );
    let wrong_magic = [b"GGML".as_slice(), &3u32.to_le_bytes()].concat();
    assert!(
        mismatch(&verify("gguf", "w.gguf", &wrong_magic)),
        "wrong magic"
    );
}

#[test]
fn safetensors_needs_a_sane_json_object_header() {
    let too_long = [u64::MAX.to_le_bytes().as_slice(), b"{}"].concat();
    let past_end = [100u64.to_le_bytes().as_slice(), b"{}"].concat();
    let not_object = safetensors(b"[1,2]");
    let not_json = safetensors(b"not json");
    let tiny = safetensors(b"{");
    for (what, bytes) in [
        ("length beyond the cap", too_long),
        ("length beyond the file", past_end),
        ("array header", not_object),
        ("text header", not_json),
        ("cut-off header", tiny),
        ("shorter than eight bytes", b"\x02\0\0".to_vec()),
    ] {
        let result = verify("safetensors", "w.safetensors", &bytes);
        assert!(mismatch(&result), "{what}: {result:?}");
    }
}

#[test]
fn onnx_needs_a_protobuf_start() {
    for bytes in [vec![0x0a, 0x08], vec![0x08, 0x80], vec![0x08], vec![]] {
        assert!(mismatch(&verify("onnx", "w.onnx", &bytes)), "{bytes:?}");
    }
}

#[test]
fn the_header_is_checked_whatever_the_file_is_called() {
    let pickle = b"\x80\x04\x95pickle payload".to_vec();
    for (format, name) in [
        ("safetensors", "model"),
        ("gguf", "model.dat"),
        ("onnx", "model"),
        ("gguf", "model.bin"),
        ("safetensors", "weights"),
        ("onnx", "m.pb"),
    ] {
        let result = verify(format, name, &pickle);
        assert!(mismatch(&result), "{format} {name}: {result:?}");
    }
    // A file that is not weights cannot pass as the declared format unless the row says
    // it is a text support file.
    assert!(mismatch(&verify(
        "gguf",
        "tokenizer.json",
        b"{\"not\":\"gguf\"}"
    )));
    // The real header passes under any name.
    assert!(verify("gguf", "model", &gguf()).is_ok());
    assert!(verify("safetensors", "model.dat", &safetensors(b"{}")).is_ok());
    assert!(verify("onnx", "model", &onnx()).is_ok());
}

#[test]
fn a_changed_hash_is_still_reported_before_the_header() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("w.gguf"), gguf()).expect("write");
    let wrong = "0".repeat(64);
    let text = format!(
        "[[model]]\nmodel_ref = \"m1\"\nrepo = \"org/m\"\nrevision = \"{REV}\"\nformat = \"gguf\"\n\
         [[model.file]]\npath = \"w.gguf\"\nsize_bytes = {}\nsha256 = \"{wrong}\"\n",
        gguf().len()
    );
    let registry = Registry::parse(&text).expect("fixture registry");
    assert!(matches!(
        registry.models()[0].verify(dir.path()),
        Err(Refusal::Changed { .. })
    ));
}

fn hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Verify a gguf weights file next to `side`, which the row declares as `kind`.
fn verify_with_side(kind: Option<&str>, side: &[u8]) -> Result<(), Refusal> {
    let dir = tempfile::tempdir().expect("tempdir");
    let weights = gguf();
    fs::write(dir.path().join("w.gguf"), &weights).expect("write");
    fs::write(dir.path().join("tokenizer.json"), side).expect("write");
    let kind = kind.map_or_else(String::new, |k| format!("kind = \"{k}\"\n"));
    let text = format!(
        "[[model]]\nmodel_ref = \"m1\"\nrepo = \"org/m\"\nrevision = \"{REV}\"\nformat = \"gguf\"\n\
         [[model.file]]\npath = \"w.gguf\"\nsize_bytes = {}\nsha256 = \"{}\"\n\
         [[model.file]]\npath = \"tokenizer.json\"\nsize_bytes = {}\nsha256 = \"{}\"\n{kind}",
        weights.len(),
        hex(&weights),
        side.len(),
        hex(side),
    );
    let registry = Registry::parse(&text).expect("fixture registry");
    registry.models()[0].verify(dir.path())
}

#[test]
fn a_text_support_file_next_to_the_weights_is_accepted() {
    assert!(verify_with_side(Some("text"), b"{\"vocab\": [\"a\", \"b\"]}").is_ok());
    for side in [b"plain text vocab\nline two\n".as_slice(), b"".as_slice()] {
        let result = verify_with_side(Some("text"), side);
        assert!(
            mismatch(&result),
            "text means valid JSON, so {side:?} is refused: {result:?}"
        );
    }
    assert!(
        verify_with_side(None, b"{\"vocab\": []}").is_err(),
        "without kind = text the file is weights and must look like gguf"
    );
}

#[test]
fn a_pickle_or_zip_named_tokenizer_json_is_still_refused() {
    for side in [
        b"\x80\x04\x95pickle payload".as_slice(),
        b"\x80\x02]q\x00.".as_slice(),
        b"PK\x03\x04zip archive".as_slice(),
        b"PK\x05\x06".as_slice(),
        b"\xff\xfe not utf-8".as_slice(),
        b"text\x00with a nul".as_slice(),
        b"{\"a\":\"x\x00y\"}".as_slice(),
        b"cos\nsystem\n(S'echo hi'\ntR.".as_slice(),
    ] {
        let result = verify_with_side(Some("text"), side);
        assert!(mismatch(&result), "{side:?}: {result:?}");
    }
}

#[test]
fn an_unknown_file_kind_is_refused_at_parse() {
    let text = format!(
        "[[model]]\nmodel_ref = \"m1\"\nrepo = \"org/m\"\nrevision = \"{REV}\"\nformat = \"gguf\"\n\
         [[model.file]]\npath = \"w.gguf\"\nsize_bytes = 4\nsha256 = \"{}\"\nkind = \"binary\"\n",
        "a".repeat(64)
    );
    assert!(Registry::parse(&text).is_err());
}

#[test]
fn the_box_fixture_lists_tokenizer_and_config_as_text() {
    let registry =
        Registry::parse(include_str!("fixtures/box-manifest.toml")).expect("fixture registry");
    let text = include_str!("fixtures/box-manifest.toml");
    assert!(registry
        .models()
        .iter()
        .any(|m| m.model_ref() == "box-minicpm5-2b"));
    assert!(text.contains("path = \"tokenizer.json\""));
    assert!(text.contains("path = \"config.json\""));
    assert_eq!(text.matches("kind = \"text\"").count(), 2);
}
