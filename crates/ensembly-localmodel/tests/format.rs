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
    // A file that is not weights cannot pass as the declared format either.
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
