//! L1 tests: the registry and manifest refuse anything that is not local, pinned
//! and in a permitted format. Every model here is a fixture; no network, no weights.

use std::fs;

use ensembly_localmodel::{Refusal, Registry, Tier};
use sha2::{Digest, Sha256};

const BOX_FIXTURE: &str = include_str!("fixtures/box-manifest.toml");
const GOOD_SHA: &str = "ec2d5801640099e97d8d7e8003ad4d81f336e757811f03a26173dddf386602fd";
const FLAG: &str = "format_exception = true";
const GOOD_REV: &str = "8ad02b786ab81e33d465e1c80562640c55ab2877";

/// One model row with the given pieces, and one service pointing at it.
fn doc(revision: &str, format: &str, sha: &str, endpoint: &str, extra: &str) -> String {
    let endpoint = endpoint.replace('\\', "\\\\");
    format!(
        r#"
[[model]]
model_ref = "m1"
repo = "org/model"
revision = "{revision}"
format = "{format}"
{extra}
[[model.file]]
path = "w.gguf"
size_bytes = 4
sha256 = "{sha}"

[[service]]
name = "svc"
host = "mac-mini"
model_ref = "m1"
endpoint = "{endpoint}"
capabilities = ["chat_json"]
tier = "local_light"
"#
    )
}

fn good(endpoint: &str) -> String {
    doc(GOOD_REV, "gguf", GOOD_SHA, endpoint, "")
}

#[test]
fn accepts_only_local_urls() {
    for url in [
        "http://127.0.0.1:18081/v1",
        "http://localhost:18081/v1",
        "http://LocalHost:18081/v1",
        "http://[::1]:18081/v1",
        "https://127.0.0.1:18081",
    ] {
        assert!(Registry::parse(&good(url)).is_ok(), "should accept {url}");
    }
}

#[test]
fn refuses_non_localhost_url() {
    // A tailnet-class address, assembled so the fixture holds no literal.
    let tailnet = format!("http://{}.{}.1.1:18081/v1", 100, 100);
    let cases = [
        "http://localhost.evil.com:18081/v1",
        "http://evil.com:18081/v1",
        "http://127.0.0.1@evil.com:18081/v1",
        "http://localhost:80@evil.com:18081/v1",
        "http://user:pw@127.0.0.1:18081/v1",
        "http://evil.com:18081/v1#@127.0.0.1:18081",
        "http://evil.com:18081/?h=localhost:1",
        "http://127.0.0.1.evil.com:18081/v1",
        "http://127.0.0.2:18081/v1",
        "http://127.1:18081/v1",
        "http://2130706433:18081/v1",
        "http://0.0.0.0:18081/v1",
        "http://10.0.0.5:18081/v1",
        "http://192.168.1.5:18081/v1",
        "http://[::]:18081/v1",
        "http://[::2]:18081/v1",
        "http://[::ffff:127.0.0.1]:18081/v1",
        "http://[::1].evil.com:18081/v1",
        "http://mac-mini:18081/v1",
        "http://localhost.:18081/v1",
        "http://127.0.0.1:18081\\@evil.com/v1",
        "http://127.0.0.1:18081/v1?x=1",
        "http:///v1",
        "127.0.0.1:18081",
        "",
        &tailnet,
    ];
    for url in cases {
        let result = Registry::parse(&good(url));
        assert!(
            matches!(result, Err(Refusal::NotLocal { .. })),
            "should refuse as not local: {url:?}, got {result:?}"
        );
    }
}

#[test]
fn endpoint_needs_http_scheme_and_a_real_port() {
    for url in [
        "ftp://127.0.0.1:18081/v1",
        "file://localhost:18081/v1",
        "http://127.0.0.1/v1",
        "http://127.0.0.1:0/v1",
        "http://127.0.0.1:99999/v1",
        "http://127.0.0.1:abc/v1",
    ] {
        assert!(Registry::parse(&good(url)).is_err(), "should refuse {url}");
    }
}

#[test]
fn tailnet_forward_end_must_be_local() {
    // The service lives on another host, but the registry stores only the local end of the forward.
    let registry = Registry::parse(&good("http://127.0.0.1:18081/v1")).unwrap();
    let service = &registry.services()[0];
    assert_eq!(service.host(), "mac-mini");
    assert_eq!(service.endpoint().host(), "127.0.0.1");
    assert!(matches!(
        Registry::parse(&good("http://mac-mini:18081/v1")),
        Err(Refusal::NotLocal { .. })
    ));
}

#[test]
fn refuses_empty_revision_or_sha() {
    let upper = "A".repeat(40);
    let non_hex = format!("{}g", "a".repeat(39));
    let padded = format!(" {GOOD_REV}");
    let short = &GOOD_REV[..7];
    let one_short = &GOOD_REV[..39];
    let one_long = format!("{GOOD_REV}0");
    for revision in [
        "",
        "   ",
        "main",
        "master",
        "latest",
        "HEAD",
        "two words",
        "develop",
        "dev",
        "v1.0",
        "refs/heads/main",
        "origin/main",
        "stable",
        "release",
        "HEAD~1",
        "abc",
        "1",
        short,
        one_short,
        &one_long,
        upper.as_str(),
        non_hex.as_str(),
        padded.as_str(),
    ] {
        let result = Registry::parse(&doc(
            revision,
            "gguf",
            GOOD_SHA,
            "http://127.0.0.1:1/v1",
            "",
        ));
        assert!(
            matches!(result, Err(Refusal::Revision { .. })),
            "revision {revision:?}: {result:?}"
        );
    }
    let ok = Registry::parse(&doc(
        GOOD_REV,
        "gguf",
        GOOD_SHA,
        "http://127.0.0.1:1/v1",
        "",
    ));
    assert!(
        ok.is_ok(),
        "a full 40-hex commit id is the one valid pin: {ok:?}"
    );
    for sha in ["", "abc", &"g".repeat(64), &"a".repeat(63), &"a".repeat(65)] {
        let result = Registry::parse(&doc(GOOD_REV, "gguf", sha, "http://127.0.0.1:1/v1", ""));
        assert!(
            matches!(result, Err(Refusal::Sha256 { .. })),
            "sha {sha:?}: {result:?}"
        );
    }
}

#[test]
fn refuses_a_model_with_no_pin_fields_at_all() {
    let bare = r#"
[[model]]
model_ref = "m1"
repo = "org/model"
format = "gguf"
"#;
    assert!(Registry::parse(bare).is_err());
    let no_files = format!(
        "[[model]]\nmodel_ref = \"m1\"\nrepo = \"o/m\"\nrevision = \"{GOOD_REV}\"\nformat = \"gguf\"\n"
    );
    assert!(matches!(
        Registry::parse(&no_files),
        Err(Refusal::NoFiles { .. })
    ));
}

#[test]
fn refuses_format_outside_safetensors_gguf_onnx() {
    for format in [
        "pickle",
        "pt",
        "bin",
        "ckpt",
        "nemo",
        "h5",
        "",
        "safetensors-ish",
    ] {
        let result = Registry::parse(&doc(
            GOOD_REV,
            format,
            GOOD_SHA,
            "http://127.0.0.1:1/v1",
            "",
        ));
        assert!(
            matches!(result, Err(Refusal::Format { .. })),
            "format {format:?}: {result:?}"
        );
    }
    for format in ["safetensors", "gguf", "onnx", "GGUF", "Onnx"] {
        assert!(
            Registry::parse(&doc(
                GOOD_REV,
                format,
                GOOD_SHA,
                "http://127.0.0.1:1/v1",
                ""
            ))
            .is_ok(),
            "format {format}"
        );
    }
}

fn audit(missing: Option<&str>) -> String {
    let fields = [
        ("observed_format", "observed_format = \"onnx-data\""),
        ("loader", "loader = \"paddlex\""),
        ("audited_by", "audited_by = \"chief-of-staff\""),
        ("date", "date = \"2026-12-11\""),
        (
            "reason",
            "reason = \"layout model ships in a format outside the rule\"",
        ),
        ("can_run_code", "can_run_code = false"),
    ];
    let mut text = String::from("[model.audit]\n");
    for (name, line) in fields {
        if Some(name) != missing {
            text.push_str(line);
            text.push('\n');
        }
    }
    if missing != Some("scanners") {
        text.push_str("[[model.audit.scanner]]\nname = \"picklescan\"\nversion = \"1.0.5\"\nresult = \"no issues\"\nskipped = \"safetensors, gguf, onnx\"\n");
    }
    text
}

/// An exception row: the flag sits with the model keys, the audit table comes after the file table.
fn exception_doc(flag: &str, sha: &str, audit: &str) -> String {
    format!(
        r#"
[[model]]
model_ref = "layout"
repo = "org/layout"
revision = "{GOOD_REV}"
format = "paddle"
{flag}
[[model.file]]
path = "inference.pdiparams"
size_bytes = 8
sha256 = "{sha}"
{audit}
"#
    )
}

#[test]
fn format_exception_needs_hash_and_audit() {
    // Without the flag the format is refused.
    let plain = exception_doc("", GOOD_SHA, &audit(None));
    assert!(matches!(
        Registry::parse(&plain),
        Err(Refusal::Format { .. })
    ));
    // The flag without an audit table is refused.
    let flag_only = exception_doc(FLAG, GOOD_SHA, "");
    assert!(matches!(
        Registry::parse(&flag_only),
        Err(Refusal::ExceptionNeedsAudit { .. })
    ));
    // Missing or bad hash is refused even with a full audit.
    assert!(matches!(
        Registry::parse(&exception_doc(FLAG, "", &audit(None))),
        Err(Refusal::Sha256 { .. })
    ));
    // Every audit field is required.
    for missing in [
        "observed_format",
        "loader",
        "audited_by",
        "date",
        "reason",
        "can_run_code",
        "scanners",
    ] {
        let result = Registry::parse(&exception_doc(FLAG, GOOD_SHA, &audit(Some(missing))));
        assert!(result.is_err(), "audit without {missing} must be refused");
    }
    // A complete, hash-pinned, audited exception is accepted and keeps the audit.
    let registry = Registry::parse(&exception_doc(FLAG, GOOD_SHA, &audit(None))).unwrap();
    assert!(registry.models()[0].audit().is_some());
}

#[test]
fn box_rows_match_manifest() {
    let registry = Registry::parse(BOX_FIXTURE).unwrap();
    let rows: Vec<(&str, &str, &str)> = registry
        .models()
        .iter()
        .map(|m| (m.model_ref(), m.revision(), m.files()[0].sha256()))
        .collect();
    assert_eq!(
        rows,
        [
            ("box-minicpm5-2b", GOOD_REV, GOOD_SHA),
            (
                "box-harrier-0.6b",
                "f9b9dc8d367d443f2479d27aa5d8d2850c0774ee",
                "6bb124227f33c3dbf7fbbd38119b2afa8be959e93666d3c9be7142b66708b66c"
            ),
            (
                "box-reranker-small",
                "71cee4be46041e0d204350b57189e5903fe735e1",
                "f913154682468bfe92d6a7e02ed4e994e548c112fddc74452b573b17c949046e"
            ),
            (
                "box-pianissimo-sv",
                "63730c6021234f26b9bbae9a07a04fec39e7a52e",
                "13288a5f4f009bf6bf8a3260044d098f6922e8caf1c564521d4962fa5749f66c"
            ),
        ]
    );
    assert_eq!(
        registry.models()[3].files().len(),
        3,
        "pianissimo has three pinned files"
    );
    let service = &registry.services()[0];
    assert_eq!(
        (service.name(), service.host(), service.tier()),
        ("route-json", "box", Tier::LocalLight)
    );
    assert_eq!(
        (service.endpoint().host(), service.endpoint().port()),
        ("127.0.0.1", 18081)
    );
    assert_eq!(service.model_ref(), "box-minicpm5-2b");
}

#[test]
fn pinned_model_ref_is_what_an_answer_names() {
    let registry = Registry::parse(BOX_FIXTURE).unwrap();
    let pinned = registry.pinned_model("box-minicpm5-2b").unwrap();
    assert_eq!(
        (pinned.id.as_str(), pinned.revision.as_str()),
        ("box-minicpm5-2b", GOOD_REV)
    );
    assert!(registry.pinned_model("not-in-the-manifest").is_none());
}

#[test]
fn service_must_name_a_known_model_and_ids_are_unique() {
    let unknown = good("http://127.0.0.1:1/v1").replace(
        "model_ref = \"m1\"\nendpoint",
        "model_ref = \"nope\"\nendpoint",
    );
    assert!(matches!(
        Registry::parse(&unknown),
        Err(Refusal::UnknownModel { .. })
    ));
    let twice = format!(
        "{BOX_FIXTURE}\n{}",
        BOX_FIXTURE.split("[[service]]").next().unwrap()
    );
    assert!(matches!(
        Registry::parse(&twice),
        Err(Refusal::Duplicate { .. })
    ));
}

#[test]
fn verify_detects_a_changed_file() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = b"GGUF\x03\0\0\0fixture weights".to_vec();
    fs::write(dir.path().join("w.gguf"), &bytes).unwrap();
    let sha = format!("{:x}", Sha256::digest(&bytes));
    let text = doc(GOOD_REV, "gguf", &sha, "http://127.0.0.1:1/v1", "")
        .replace("size_bytes = 4", &format!("size_bytes = {}", bytes.len()));
    let registry = Registry::parse(&text).unwrap();
    let model = &registry.models()[0];

    assert!(model.verify(dir.path()).is_ok());

    let mut flipped = bytes;
    flipped[0] ^= 1;
    fs::write(dir.path().join("w.gguf"), &flipped).unwrap();
    assert!(matches!(
        model.verify(dir.path()),
        Err(Refusal::Changed { .. })
    ));

    fs::write(dir.path().join("w.gguf"), b"short").unwrap();
    assert!(
        matches!(model.verify(dir.path()), Err(Refusal::Changed { .. })),
        "size differs"
    );

    fs::remove_file(dir.path().join("w.gguf")).unwrap();
    assert!(matches!(
        model.verify(dir.path()),
        Err(Refusal::Unreadable { .. })
    ));
}
