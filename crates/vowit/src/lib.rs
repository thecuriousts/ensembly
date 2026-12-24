//! vowit Phase 1: wrap multifactor metadata, hybrid-sign commits, and verify notes.

mod codec;
mod error;
mod frame;
mod fs;
mod git;
mod json;
mod keys;
mod redact;
mod schema;
mod seal;

use std::path::Path;

use crate::codec::is_lower_hex;
use crate::git::{attach_note, message_sha256, read_commit, read_note, receipt_from_message};
use crate::json::{canonicalize, parse_stored, Json};
use crate::keys::{hybrid_sign, hybrid_verify, keygen_ephemeral, load_sign_priv};
use crate::redact::scan_public;
use crate::schema::{encode_note, encode_sign_input, parse_env, parse_keyring, parse_note};

pub use error::Error;
pub use keys::KeyIds;
pub use seal::{unwrap_bytes, unwrap_with_expected_receipt, wrap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyMode {
    Hold,
    Enforce,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Hold,
    Fail,
}

impl Verdict {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Hold => "HOLD",
            Self::Fail => "FAIL",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyReport {
    pub commit_sha: String,
    pub reason_codes: Vec<String>,
    pub receipt_id: String,
    pub sign_key_id: String,
    pub verdict: Verdict,
}

impl VerifyReport {
    #[must_use]
    pub fn canonical_json(&self) -> Vec<u8> {
        let encoded = serde_json::to_vec(&ReportOut {
            commit_sha: self.commit_sha.clone(),
            reason_codes: self.reason_codes.clone(),
            receipt_id: self.receipt_id.clone(),
            sign_key_id: self.sign_key_id.clone(),
            verdict: self.verdict.as_str().to_string(),
        })
        .unwrap_or_default();
        stored_json(&encoded).unwrap_or(encoded)
    }

    #[must_use]
    pub fn exit_code(&self, mode: VerifyMode) -> i32 {
        match (mode, &self.verdict) {
            (VerifyMode::Hold, _) | (VerifyMode::Enforce, Verdict::Pass) => 0,
            (VerifyMode::Enforce, Verdict::Hold | Verdict::Fail) => 1,
        }
    }
}

#[derive(serde::Serialize)]
struct ReportOut {
    commit_sha: String,
    reason_codes: Vec<String>,
    receipt_id: String,
    sign_key_id: String,
    verdict: String,
}

pub fn keygen(out: &Path) -> Result<KeyIds, Error> {
    keygen_ephemeral(out)
}

pub fn wrap_files(meta: &Path, kem_pub: &Path, out: &Path) -> Result<String, Error> {
    let meta_bytes = fs::read(meta)?;
    let kem_bytes = keys::decode_kem_pub_file(&fs::read(kem_pub)?)?;
    let env = wrap(&meta_bytes, &kem_bytes)?;
    fs::write_public(out, &env)?;
    let parsed = parse_env(&env)?;
    Ok(parsed.ciphertext_sha256)
}

pub fn unwrap_files(
    env: &Path,
    kem_priv: &Path,
    receipt_id: Option<&str>,
) -> Result<Vec<u8>, Error> {
    let env_bytes = fs::read(env)?;
    let priv_bytes = zeroize::Zeroizing::new(fs::read(kem_priv)?);
    let plain = unwrap_with_expected_receipt(&env_bytes, &priv_bytes, receipt_id)?;
    Ok(plain.to_vec())
}

pub fn sign_commit(
    repo: &Path,
    commit: &str,
    env_path: &Path,
    sign_priv: &Path,
    attach: AttachNote,
) -> Result<Vec<u8>, Error> {
    let view = read_commit(repo, commit)?;
    let env = parse_env(&fs::read(env_path)?)?;
    let receipt_id = receipt_from_message(&view.message)?;
    let priv_bytes = zeroize::Zeroizing::new(fs::read(sign_priv)?);
    let (ed, dsa, sign_key_id) = load_sign_priv(&priv_bytes)?;
    let input = encode_sign_input(
        &env.ciphertext_sha256,
        &view.tree,
        &message_sha256(&view.message),
        &view.parents,
        &receipt_id,
        &sign_key_id,
    );
    let mut signed = Vec::from(&b"vowit-pow-v1\0"[..]);
    signed.extend_from_slice(&input);
    let (ed_sig, dsa_sig) = hybrid_sign(&ed, &dsa, &signed)?;
    let note = schema::Note {
        receipt_id,
        sign_key_id,
        ciphertext_sha256: env.ciphertext_sha256,
        ed25519_sig: ed_sig,
        mldsa65_sig: dsa_sig,
        canonical: Vec::new(),
    };
    let bytes = encode_note(&note);
    scan_note_fields(&bytes)?;
    let msg = String::from_utf8_lossy(&view.message);
    scan_public(&msg, "trailer")?;
    if matches!(attach, AttachNote::Yes) {
        attach_note(repo, &view.sha, &bytes)?;
    }
    Ok(bytes)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachNote {
    Yes,
    No,
}

pub fn verify_commit(
    repo: &Path,
    commit: &str,
    keyring_path: &Path,
    note_path: Option<&Path>,
) -> Result<VerifyReport, Error> {
    let view = match read_commit(repo, commit) {
        Ok(v) => v,
        Err(_) => {
            return Ok(fail_report(commit, "schema", "", ""));
        }
    };
    let message_text = String::from_utf8_lossy(&view.message);
    if scan_public(&message_text, "trailer").is_err() {
        return Ok(fail_report(&view.sha, "redaction", "", ""));
    }
    let note_bytes = if let Some(path) = note_path {
        Some(fs::read(path)?)
    } else {
        read_note(repo, &view.sha)?
    };
    let Some(note_bytes) = note_bytes else {
        return Ok(hold_report(&view.sha, "missing_note"));
    };
    if scan_note_fields(&note_bytes).is_err() {
        return Ok(fail_report(&view.sha, "redaction", "", ""));
    }
    let note = match parse_note(&note_bytes) {
        Ok(n) => n,
        Err(_) => return Ok(fail_report(&view.sha, "schema", "", "")),
    };
    let trailer_receipt = match receipt_from_message(&view.message) {
        Ok(r) => r,
        Err(_) => {
            return Ok(fail_report(
                &view.sha,
                "trailer_mismatch",
                &note.receipt_id,
                &note.sign_key_id,
            ))
        }
    };
    if trailer_receipt != note.receipt_id {
        return Ok(fail_report(
            &view.sha,
            "trailer_mismatch",
            &note.receipt_id,
            &note.sign_key_id,
        ));
    }
    let keyring = parse_keyring(&fs::read(keyring_path)?)?;
    let Some(pk) = keyring.iter().find(|k| k.sign_key_id == note.sign_key_id) else {
        return Ok(VerifyReport {
            commit_sha: view.sha,
            reason_codes: vec!["unknown_key".into()],
            receipt_id: note.receipt_id,
            sign_key_id: note.sign_key_id,
            verdict: Verdict::Hold,
        });
    };
    let input = encode_sign_input(
        &note.ciphertext_sha256,
        &view.tree,
        &message_sha256(&view.message),
        &view.parents,
        &note.receipt_id,
        &note.sign_key_id,
    );
    let mut signed = Vec::from(&b"vowit-pow-v1\0"[..]);
    signed.extend_from_slice(&input);
    if hybrid_verify(pk, &signed, &note.ed25519_sig, &note.mldsa65_sig).is_err() {
        return Ok(fail_report(
            &view.sha,
            "bad_signature",
            &note.receipt_id,
            &note.sign_key_id,
        ));
    }
    Ok(VerifyReport {
        commit_sha: view.sha,
        reason_codes: Vec::new(),
        receipt_id: note.receipt_id,
        sign_key_id: note.sign_key_id,
        verdict: Verdict::Pass,
    })
}

fn scan_note_fields(bytes: &[u8]) -> Result<(), Error> {
    match parse_stored(bytes) {
        Ok(parsed) => scan_json_public(&parsed, "note"),
        Err(_) => scan_public(&String::from_utf8_lossy(bytes), "note"),
    }
}

fn scan_json_public(v: &Json, field: &'static str) -> Result<(), Error> {
    match v {
        Json::Str(s) => {
            if s.starts_with("vowit-") || s.len() <= 64 || !looks_like_b64(s) {
                scan_public(s, field)?;
            }
            Ok(())
        }
        Json::Arr(items) => {
            for item in items {
                scan_json_public(item, field)?;
            }
            Ok(())
        }
        Json::Obj(fields) => {
            for (k, val) in fields {
                scan_public(k, field)?;
                if k.ends_with("_b64") {
                    continue;
                }
                scan_json_public(val, field)?;
            }
            Ok(())
        }
        Json::Null | Json::Bool(_) | Json::Int(_) => Ok(()),
    }
}

fn looks_like_b64(s: &str) -> bool {
    s.len() > 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

fn hold_report(sha: &str, reason: &str) -> VerifyReport {
    VerifyReport {
        commit_sha: sha.to_string(),
        reason_codes: vec![reason.to_string()],
        receipt_id: String::new(),
        sign_key_id: String::new(),
        verdict: Verdict::Hold,
    }
}

fn fail_report(sha: &str, reason: &str, receipt: &str, key: &str) -> VerifyReport {
    let commit_sha = if is_lower_hex(sha, 40) {
        sha.to_string()
    } else {
        String::new()
    };
    VerifyReport {
        commit_sha,
        reason_codes: vec![reason.to_string()],
        receipt_id: receipt.to_string(),
        sign_key_id: key.to_string(),
        verdict: Verdict::Fail,
    }
}

pub fn stored_json(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    Ok(canonicalize(&parse_stored(bytes)?))
}
