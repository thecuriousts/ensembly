use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;
use vowit::{
    keygen, sign_commit, unwrap_bytes, unwrap_with_expected_receipt, verify_commit, wrap,
    AttachNote, Verdict, VerifyMode,
};

const META: &str = r#"{"agent_class":"build","biomarker_ext":null,"coarse_region":null,"exec_env":"cloud","harness":"cursor-agent","harness_bin_sha256":null,"harness_version":"0.0.0","host_alias":"cloud-runner","iana_tz":"Etc/UTC","input_ref_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","receipt_id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","schema_version":"vowit-meta-v1","session_id":"sess-test-only","timestamp_utc":"2026-12-24T00:00:00Z"}"#;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_vowit"))
}

fn setup_keys() -> (TempDir, PathBuf) {
    let dir = TempDir::new().expect("temp dir");
    let keys = dir.path().join("keys");
    keygen(&keys).expect("keygen");
    (dir, keys)
}

fn git(repo: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(repo)
        .args(args)
        .env("GIT_AUTHOR_NAME", "cloud-runner")
        .env("GIT_AUTHOR_EMAIL", "cloud-runner")
        .env("GIT_COMMITTER_NAME", "cloud-runner")
        .env("GIT_COMMITTER_EMAIL", "cloud-runner")
        .status()
        .expect("git");
    assert!(status.success(), "git {args:?}");
}

fn init_repo() -> TempDir {
    let repo = TempDir::new().expect("repo");
    git(repo.path(), &["init"]);
    git(repo.path(), &["config", "user.name", "cloud-runner"]);
    git(repo.path(), &["config", "user.email", "cloud-runner"]);
    repo
}

enum Rewrite {
    Tree,
    Message,
}

fn git_stdout(repo: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(repo)
        .args(args)
        .env("GIT_AUTHOR_NAME", "cloud-runner")
        .env("GIT_AUTHOR_EMAIL", "cloud-runner")
        .env("GIT_COMMITTER_NAME", "cloud-runner")
        .env("GIT_COMMITTER_EMAIL", "cloud-runner")
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?}");
    String::from_utf8(out.stdout)
        .expect("utf8")
        .trim()
        .to_string()
}

fn commit_bytes(repo: &Path, sha: &str) -> Vec<u8> {
    let out = Command::new("git")
        .current_dir(repo)
        .args(["cat-file", "commit", sha])
        .output()
        .expect("cat-file");
    assert!(out.status.success());
    out.stdout
}

fn commit_parts(raw: &[u8]) -> (String, Vec<String>, Vec<u8>) {
    let split = raw
        .windows(2)
        .position(|w| w == b"\n\n")
        .expect("commit split");
    let header = std::str::from_utf8(&raw[..split]).expect("header");
    let mut tree = String::new();
    let mut parents = Vec::new();
    for line in header.lines() {
        if let Some(rest) = line.strip_prefix("tree ") {
            tree = rest.to_string();
        } else if let Some(rest) = line.strip_prefix("parent ") {
            parents.push(rest.to_string());
        }
    }
    (tree, parents, raw[split + 2..].to_vec())
}

fn commit_tree(repo: &Path, tree: &str, parents: &[String], message: &[u8]) -> String {
    let msg_path = repo.join("rewrite-msg.txt");
    fs::write(&msg_path, message).expect("message");
    let mut args = vec!["commit-tree".to_string(), tree.to_string()];
    for parent in parents {
        args.push("-p".into());
        args.push(parent.clone());
    }
    args.push("-F".into());
    args.push(msg_path.to_str().expect("path").to_string());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    git_stdout(repo, &refs)
}

fn rewrite_commit(repo: &Path, sha: &str, kind: Rewrite) -> String {
    let raw = commit_bytes(repo, sha);
    let (tree, parents, message) = commit_parts(&raw);
    match kind {
        Rewrite::Tree => {
            fs::write(repo.join("tree-swap.txt"), "tree-swap").expect("write");
            git(repo, &["add", "tree-swap.txt"]);
            let new_tree = git_stdout(repo, &["write-tree"]);
            commit_tree(repo, &new_tree, &parents, &message)
        }
        Rewrite::Message => {
            let mut rewritten = message;
            rewritten.extend_from_slice(b"Provenance-Class: review\n");
            commit_tree(repo, &tree, &parents, &rewritten)
        }
    }
}

fn signed_merge_and_parent_swap(repo: &Path, receipt: &str) -> (String, String) {
    fs::write(repo.join("base.txt"), "base").expect("write");
    git(repo, &["add", "base.txt"]);
    git(repo, &["commit", "-m", "base"]);
    let base = git_stdout(repo, &["rev-parse", "HEAD"]);
    git(repo, &["checkout", "-b", "side"]);
    fs::write(repo.join("side.txt"), "side").expect("write");
    git(repo, &["add", "side.txt"]);
    git(repo, &["commit", "-m", "side"]);
    let side = git_stdout(repo, &["rev-parse", "HEAD"]);
    git(repo, &["checkout", "-"]);
    let tree = git_stdout(repo, &["rev-parse", &format!("{base}^{{tree}}")]);
    let message = format!(
        "synthetic fixture\n\nProvenance-Receipt: vowit:v1:{receipt}\nProvenance-Class: build\nProvenance-Version: vowit-pow-v1\n"
    );
    let merge = commit_tree(
        repo,
        &tree,
        &[base.clone(), side.clone()],
        message.as_bytes(),
    );
    let swapped = commit_tree(repo, &tree, &[side, base], message.as_bytes());
    (merge, swapped)
}

fn commit_with_receipt(repo: &Path, receipt: &str, extra: &str) -> String {
    fs::write(repo.join("note.txt"), extra).expect("write");
    git(repo, &["add", "note.txt"]);
    let msg = format!(
        "synthetic fixture\n\nProvenance-Receipt: vowit:v1:{receipt}\nProvenance-Class: build\nProvenance-Version: vowit-pow-v1\n"
    );
    git(repo, &["commit", "-m", &msg]);
    let out = Command::new("git")
        .current_dir(repo)
        .args(["rev-parse", "HEAD"])
        .output()
        .expect("rev-parse");
    String::from_utf8(out.stdout)
        .expect("utf8")
        .trim()
        .to_string()
}

#[test]
fn wrap_unwrap_round_trip_and_standard_bytes() {
    let (_dir, keys) = setup_keys();
    let kem_pub = fs::read(keys.join("kem.pub")).expect("kem.pub");
    let kem_priv = fs::read(keys.join("kem.priv")).expect("kem.priv");
    let env = wrap(META.as_bytes(), &kem_pub).expect("wrap");
    let parsed: serde_json::Value = serde_json::from_slice(&env).expect("env json");
    assert_eq!(parsed["bytes"], 1040);
    let plain = unwrap_bytes(&env, &kem_priv).expect("unwrap");
    assert_eq!(&plain[..], META.as_bytes());

    let long = META.replace("cursor-agent", &"h".repeat(1200));
    let env = wrap(long.as_bytes(), &kem_pub).expect("wrap long");
    let parsed: serde_json::Value = serde_json::from_slice(&env).expect("env json");
    let bytes = parsed["bytes"].as_u64().expect("bytes");
    assert_eq!(bytes, 2048 + 16);
    let plain = unwrap_bytes(&env, &kem_priv).expect("unwrap long");
    assert_eq!(&plain[..], long.as_bytes());
}

#[test]
fn wrap_rejects_invalid_biomarker_shapes_without_echo() {
    let (_dir, keys) = setup_keys();
    let kem_pub = fs::read(keys.join("kem.pub")).expect("kem.pub");
    let cases = [
        META.replace("\"biomarker_ext\":null,", ""),
        META.replace("\"biomarker_ext\":null", "\"biomarker_ext\":\"\""),
        META.replace("\"biomarker_ext\":null", "\"biomarker_ext\":\"null\""),
        META.replace("\"biomarker_ext\":null", "\"biomarker_ext\":{}"),
        META.replace(
            "\"biomarker_ext\":null",
            "\"biomarker_ext\":\"SENTINEL_BIO_VALUE\"",
        ),
        META.replace("\"biomarker_ext\":null", "\"biomarker_ext\":1.0"),
        META.replace("\"biomarker_ext\":null", "\"biomarker_ext\":1e0"),
        META.replace("\"biomarker_ext\":null", "\"biomarker_ext\":[]"),
        META.replace("\"biomarker_ext\":null", "\"biomarker_ext\":false"),
        META.replace("\"biomarker_ext\":null", "\"biomarker_ext\":0"),
        META.replace(
            "\"biomarker_ext\":null",
            "\"biomarker_ext\":null,\"biomarkers\":null",
        ),
        META.replace(
            "\"biomarker_ext\":null",
            "\"biomarker_ext\":null,\"health\":null",
        ),
        META.replace(
            "\"biomarker_ext\":null",
            "\"biomarker_ext\":null,\"bio_ext\":null",
        ),
        META.replace(
            "\"biomarker_ext\":null",
            "\"biomarker_ext\":null,\"biomarker_ext\":null",
        ),
    ];
    for case in cases {
        let err = wrap(case.as_bytes(), &kem_pub).expect_err("must fail");
        let text = err.to_string();
        assert!(
            !text.contains("SENTINEL_BIO_VALUE"),
            "error echoed rejected value"
        );
        assert!(!text.contains("1.0"));
        assert!(!text.contains("1e0"));
    }
}

#[test]
fn tampered_envelope_unwrap_emits_no_plaintext() {
    let (_dir, keys) = setup_keys();
    let kem_pub = fs::read(keys.join("kem.pub")).expect("kem.pub");
    let kem_priv = fs::read(keys.join("kem.priv")).expect("kem.priv");
    let env = wrap(META.as_bytes(), &kem_pub).expect("wrap");
    let mut value: serde_json::Value = serde_json::from_slice(&env).expect("json");
    value["kem_key_id"] = serde_json::Value::String("ffffffffffffffff".into());
    let tampered = serde_json::to_vec(&value).expect("encode");
    assert!(unwrap_bytes(&tampered, &kem_priv).is_err());

    let mut value: serde_json::Value = serde_json::from_slice(&env).expect("json");
    let mut enc = value["encapsulated_key_b64"]
        .as_str()
        .expect("b64")
        .as_bytes()
        .to_vec();
    enc[0] = if enc[0] == b'A' { b'B' } else { b'A' };
    value["encapsulated_key_b64"] =
        serde_json::Value::String(String::from_utf8(enc).expect("utf8"));
    let tampered = serde_json::to_vec(&value).expect("encode");
    assert!(unwrap_bytes(&tampered, &kem_priv).is_err());

    let mut value: serde_json::Value = serde_json::from_slice(&env).expect("json");
    value["ciphertext_sha256"] = serde_json::Value::String("ab".repeat(32));
    let tampered = serde_json::to_vec(&value).expect("encode");
    assert!(unwrap_bytes(&tampered, &kem_priv).is_err());

    let mut value: serde_json::Value = serde_json::from_slice(&env).expect("json");
    let mut ct = value["ciphertext_b64"]
        .as_str()
        .expect("b64")
        .as_bytes()
        .to_vec();
    ct[0] = if ct[0] == b'A' { b'B' } else { b'A' };
    let ct_b64 = String::from_utf8(ct).expect("utf8");
    value["ciphertext_b64"] = serde_json::Value::String(ct_b64);
    let tampered = serde_json::to_vec(&value).expect("encode");
    assert!(unwrap_bytes(&tampered, &kem_priv).is_err());

    let env_path = _dir.path().join("env.json");
    let priv_path = keys.join("kem.priv");
    fs::write(&env_path, &tampered).expect("env");
    let cli = Command::new(bin())
        .args([
            "unwrap",
            "--env",
            env_path.to_str().expect("env"),
            "--kem-priv",
            priv_path.to_str().expect("priv"),
        ])
        .output()
        .expect("unwrap");
    assert!(!cli.status.success());
    assert!(cli.stdout.is_empty());
}

#[test]
fn receipt_mismatch_fails_closed() {
    let (_dir, keys) = setup_keys();
    let kem_pub = fs::read(keys.join("kem.pub")).expect("kem.pub");
    let kem_priv = fs::read(keys.join("kem.priv")).expect("kem.priv");
    let env = wrap(META.as_bytes(), &kem_pub).expect("wrap");
    let err =
        unwrap_with_expected_receipt(&env, &kem_priv, Some("cccccccccccccccccccccccccccccccc"))
            .expect_err("mismatch");
    assert!(!err.to_string().contains("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"));
}

#[test]
fn keygen_file_modes() {
    let (_dir, keys) = setup_keys();
    let mode = |name: &str| {
        fs::metadata(keys.join(name))
            .expect("meta")
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode("sign.priv.json"), 0o600);
    assert_eq!(mode("kem.priv"), 0o600);
    assert_eq!(mode("sign.pub.json"), 0o644);
    assert_eq!(mode("kem.pub"), 0o644);
}

#[test]
fn crate_manifest_has_no_forbidden_deps() {
    let manifest = include_str!("../Cargo.toml");
    assert!(!manifest.contains("ensembly-localmodel"));
    assert!(!manifest.contains("ensembly-bundle"));
}

#[test]
fn sign_verify_pass_and_transplant_and_tamper() {
    let repo = init_repo();
    let keys = repo.path().join("keys");
    keygen(&keys).expect("keygen");
    let kem_pub = fs::read(keys.join("kem.pub")).expect("pub");
    let env = wrap(META.as_bytes(), &kem_pub).expect("wrap");
    let env_path = repo.path().join("env.json");
    fs::write(&env_path, &env).expect("env");
    let sha = commit_with_receipt(repo.path(), "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "one");
    fs::remove_file(keys.join("kem.priv")).expect("remove kem.priv");
    let note = sign_commit(
        repo.path(),
        &sha,
        &env_path,
        &keys.join("sign.priv.json"),
        AttachNote::No,
    )
    .expect("sign");
    let keyring = repo.path().join("keyring.json");
    let pub_json = fs::read(keys.join("sign.pub.json")).expect("pub");
    fs::write(
        &keyring,
        format!("[{}]", String::from_utf8(pub_json).expect("utf8")),
    )
    .expect("ring");
    let note_path = repo.path().join("note.json");
    fs::write(&note_path, &note).expect("note");
    let report = verify_commit(repo.path(), &sha, &keyring, Some(&note_path)).expect("verify");
    assert_eq!(report.verdict, Verdict::Pass);

    let sha2 = commit_with_receipt(repo.path(), "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "two");
    let transplanted =
        verify_commit(repo.path(), &sha2, &keyring, Some(&note_path)).expect("verify");
    assert_eq!(transplanted.verdict, Verdict::Fail);

    let tree_swap = rewrite_commit(repo.path(), &sha, Rewrite::Tree);
    let tree_fail =
        verify_commit(repo.path(), &tree_swap, &keyring, Some(&note_path)).expect("verify");
    assert_eq!(tree_fail.verdict, Verdict::Fail);

    let msg_swap = rewrite_commit(repo.path(), &sha, Rewrite::Message);
    let msg_fail =
        verify_commit(repo.path(), &msg_swap, &keyring, Some(&note_path)).expect("verify");
    assert_eq!(msg_fail.verdict, Verdict::Fail);

    let (merge, swapped) =
        signed_merge_and_parent_swap(repo.path(), "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    let merge_note = sign_commit(
        repo.path(),
        &merge,
        &env_path,
        &keys.join("sign.priv.json"),
        AttachNote::No,
    )
    .expect("sign merge");
    fs::write(&note_path, &merge_note).expect("note");
    let merge_ok = verify_commit(repo.path(), &merge, &keyring, Some(&note_path)).expect("verify");
    assert_eq!(merge_ok.verdict, Verdict::Pass);
    let parent_fail =
        verify_commit(repo.path(), &swapped, &keyring, Some(&note_path)).expect("verify");
    assert_eq!(parent_fail.verdict, Verdict::Fail);
    fs::write(&note_path, &note).expect("restore");

    let mut note_val: serde_json::Value = serde_json::from_slice(&note).expect("note");
    note_val["ciphertext_sha256"] = serde_json::Value::String("cd".repeat(32));
    fs::write(&note_path, serde_json::to_vec(&note_val).expect("enc")).expect("write");
    let bad = verify_commit(repo.path(), &sha, &keyring, Some(&note_path)).expect("verify");
    assert_eq!(bad.verdict, Verdict::Fail);

    fs::write(&note_path, &note).expect("restore");
    let mut note_val: serde_json::Value = serde_json::from_slice(&note).expect("note");
    let mut sig = note_val["ed25519_sig_b64"]
        .as_str()
        .expect("sig")
        .to_string();
    sig.replace_range(0..1, if sig.starts_with('A') { "B" } else { "A" });
    note_val["ed25519_sig_b64"] = serde_json::Value::String(sig);
    fs::write(&note_path, serde_json::to_vec(&note_val).expect("enc")).expect("write");
    let bad = verify_commit(repo.path(), &sha, &keyring, Some(&note_path)).expect("verify");
    assert_eq!(bad.verdict, Verdict::Fail);

    fs::write(&note_path, &note).expect("restore");
    let mut note_val: serde_json::Value = serde_json::from_slice(&note).expect("note");
    let mut sig = note_val["mldsa65_sig_b64"]
        .as_str()
        .expect("sig")
        .to_string();
    sig.replace_range(0..1, if sig.starts_with('A') { "B" } else { "A" });
    note_val["mldsa65_sig_b64"] = serde_json::Value::String(sig);
    fs::write(&note_path, serde_json::to_vec(&note_val).expect("enc")).expect("write");
    let bad = verify_commit(repo.path(), &sha, &keyring, Some(&note_path)).expect("verify");
    assert_eq!(bad.verdict, Verdict::Fail);
}

#[test]
fn verify_hold_enforce_exit_matrix_and_redaction() {
    let repo = init_repo();
    let keys = repo.path().join("keys");
    keygen(&keys).expect("keygen");
    let sha = commit_with_receipt(repo.path(), "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "hold");
    let keyring = repo.path().join("keyring.json");
    let pub_json = fs::read_to_string(keys.join("sign.pub.json")).expect("pub");
    fs::write(&keyring, format!("[{pub_json}]")).expect("ring");

    let hold = Command::new(bin())
        .current_dir(repo.path())
        .args([
            "verify",
            "--commit",
            &sha,
            "--keyring",
            keyring.to_str().expect("path"),
            "--mode",
            "hold",
        ])
        .output()
        .expect("verify");
    assert!(hold.status.success());
    let hold_json: serde_json::Value = serde_json::from_slice(&hold.stdout).expect("json");
    assert_eq!(hold_json["verdict"], "HOLD");
    assert_eq!(hold_json["reason_codes"][0], "missing_note");

    let enforce = Command::new(bin())
        .current_dir(repo.path())
        .args([
            "verify",
            "--commit",
            &sha,
            "--keyring",
            keyring.to_str().expect("path"),
            "--mode",
            "enforce",
        ])
        .output()
        .expect("verify");
    assert!(!enforce.status.success());

    let kem_pub = fs::read(keys.join("kem.pub")).expect("pub");
    let env = wrap(META.as_bytes(), &kem_pub).expect("wrap");
    fs::write(repo.path().join("env.json"), env).expect("env");
    let note = sign_commit(
        repo.path(),
        &sha,
        &repo.path().join("env.json"),
        &keys.join("sign.priv.json"),
        AttachNote::No,
    )
    .expect("sign");
    fs::write(repo.path().join("note.json"), &note).expect("note");

    let pass_hold = Command::new(bin())
        .current_dir(repo.path())
        .args([
            "verify",
            "--commit",
            &sha,
            "--keyring",
            keyring.to_str().expect("path"),
            "--note",
            "note.json",
            "--mode",
            "hold",
        ])
        .output()
        .expect("verify");
    assert!(pass_hold.status.success());
    let pass_json: serde_json::Value = serde_json::from_slice(&pass_hold.stdout).expect("json");
    assert_eq!(pass_json["verdict"], "PASS");

    let pass_enforce = Command::new(bin())
        .current_dir(repo.path())
        .args([
            "verify",
            "--commit",
            &sha,
            "--keyring",
            keyring.to_str().expect("path"),
            "--note",
            "note.json",
            "--mode",
            "enforce",
        ])
        .output()
        .expect("verify");
    assert!(pass_enforce.status.success());

    let redacted_note = String::from_utf8(note.clone()).expect("utf8").replace(
        "vowit-note-v1",
        "vowit-note-v1 /home/example 100.64.0.1 node.example.ts.net sess-raw-fixture hostname.example.invalid session_id hrv spo2 heart_rate sleep_stage bio_ext biomarkers health biomarker", // pre-push-allow
    );
    fs::write(repo.path().join("note.json"), redacted_note).expect("note");
    let fail = Command::new(bin())
        .current_dir(repo.path())
        .args([
            "verify",
            "--commit",
            &sha,
            "--keyring",
            keyring.to_str().expect("path"),
            "--note",
            "note.json",
            "--mode",
            "hold",
        ])
        .output()
        .expect("verify");
    assert!(fail.status.success());
    let fail_json: serde_json::Value = serde_json::from_slice(&fail.stdout).expect("json");
    assert_eq!(fail_json["verdict"], "FAIL");
    assert_eq!(fail_json["reason_codes"][0], "redaction");
    let fail_text = String::from_utf8_lossy(&fail.stdout);
    assert!(!fail_text.contains("/home/example")); // pre-push-allow
    assert!(!fail_text.contains("100.64.0.1")); // pre-push-allow

    let fail_enforce = Command::new(bin())
        .current_dir(repo.path())
        .args([
            "verify",
            "--commit",
            &sha,
            "--keyring",
            keyring.to_str().expect("path"),
            "--note",
            "note.json",
            "--mode",
            "enforce",
        ])
        .output()
        .expect("verify");
    assert!(!fail_enforce.status.success());
    let _ = VerifyMode::Hold;
}

#[test]
fn golden_vectors_exist_and_round_trip() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vowit/vectors");
    assert!(
        root.join("meta.json").exists(),
        "golden meta.json must be committed"
    );
    let meta = fs::read(root.join("meta.json")).expect("meta");
    let env = fs::read(root.join("env.json")).expect("env");
    let kem_priv = fs::read(root.join("keys/kem.priv")).expect("priv");
    let parsed: serde_json::Value = serde_json::from_slice(&env).expect("env");
    assert_eq!(parsed["bytes"], 1040);
    let plain = unwrap_bytes(&env, &kem_priv).expect("unwrap");
    let meta_trim = meta.strip_suffix(b"\n").unwrap_or(&meta);
    assert_eq!(&plain[..], meta_trim);
}
