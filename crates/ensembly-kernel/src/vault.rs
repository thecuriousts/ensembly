//! T2 vault bridge — hybrid post-quantum sealed blobs.
//!
//! Law (peram-vault): high-sens SoT is ciphertext; ML-KEM-768 for KEM wrapping
//! of content keys. Writes use the pqseal v1 envelope: X-Wing (ML-KEM-768 +
//! X25519), HKDF-SHA256, AES-256-GCM. The X-Wing seed is wrapped under
//! scrypt(unlock) + AES-256-GCM inside the blob, so a pack stays self-contained.
//! Reads also accept legacy SHA-256 KDF + AES-256-GCM blobs; `reseal` upgrades them.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use zeroize::{Zeroize, Zeroizing};

use crate::pqseal;

/// Algorithm suite written by `seal`.
pub const VAULT_SUITE: &str =
    "ML-KEM-768+X25519 (X-Wing) + HKDF-SHA256 + AES-256-GCM; seed wrap scrypt+AES-256-GCM (pqseal v1)";
#[cfg(test)]
const VAULT_SUITE_LEGACY: &str = "AES-256-GCM+SHA256-KDF; KEM-law=ML-KEM-768 (peram-vault)";

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("unlock denied: missing or wrong key")]
    UnlockDenied,
    #[error("crypto: {0}")]
    Crypto(String),
    #[error("malformed sealed blob")]
    Malformed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SealedBlob {
    pub suite: String,
    /// Legacy blobs only; empty for pqseal envelopes (nonce is derived).
    pub nonce_hex: String,
    /// Legacy AES-GCM ciphertext, or the pqseal envelope.
    pub ciphertext_hex: String,
    /// Legacy: SHA-256 of unlock material. Hybrid: SHA-256 of the X-Wing public key.
    pub key_fingerprint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapped_seed: Option<WrappedSeed>,
}

/// X-Wing seed sealed under scrypt(unlock) + AES-256-GCM.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WrappedSeed {
    pub kdf: String,
    pub log_n: u8,
    pub r: u32,
    pub p: u32,
    pub salt_hex: String,
    pub nonce_hex: String,
    pub ct_hex: String,
}

const ENVELOPE_AAD: &[u8] = b"ensembly-vault-v2";
const SEED_WRAP_AAD: &[u8] = b"ensembly-vault-seed-v2";
/// scrypt cost written for new seed wraps: N = 2^17, r = 8, p = 1 (128 MiB).
const SCRYPT_LOG_N: u8 = 17;
const SCRYPT_R: u32 = 8;
const SCRYPT_P: u32 = 1;
/// Largest cost accepted when reading a wrap, so a tampered blob cannot force a
/// huge allocation. Raising what `seal` writes means raising these in step.
const SCRYPT_MAX_LOG_N: u8 = 17;
const SCRYPT_MAX_R: u32 = 8;
const SCRYPT_MAX_P: u32 = 4;

const VAULT_KDF_READ: &[&[u8]] = &[b"peram-kernel-t2-v1:", b"ensembly-kernel-t2-v1:"];

fn derive_key_with(prefix: &[u8], unlock: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(prefix);
    hasher.update(unlock);
    let out = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&out);
    key
}

fn public_key_bytes(seed: &[u8; 32]) -> [u8; 1216] {
    use x_wing::{Decapsulator, KeyExport};
    let dk = x_wing::DecapsulationKey::from(*seed);
    let mut pk = [0u8; 1216];
    pk.copy_from_slice(&dk.encapsulation_key().to_bytes());
    pk
}

fn public_key_fingerprint(seed: &[u8; 32]) -> String {
    hex::encode(Sha256::digest(public_key_bytes(seed)))[..16].to_string()
}

fn crypto<E: std::fmt::Display>(e: E) -> VaultError {
    VaultError::Crypto(e.to_string())
}

fn scrypt_key(
    unlock: &[u8],
    salt: &[u8],
    log_n: u8,
    r: u32,
    p: u32,
) -> Result<[u8; 32], VaultError> {
    if log_n > SCRYPT_MAX_LOG_N || r > SCRYPT_MAX_R || p > SCRYPT_MAX_P {
        return Err(VaultError::Malformed);
    }
    let params = scrypt::Params::new(log_n, r, p, 32).map_err(crypto)?;
    let mut key = [0u8; 32];
    scrypt::scrypt(unlock, salt, &params, &mut key).map_err(crypto)?;
    Ok(key)
}

fn wrap_seed(seed: &[u8; 32], unlock: &[u8]) -> Result<WrappedSeed, VaultError> {
    let mut salt = [0u8; 16];
    let mut nonce = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut salt);
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let mut key = scrypt_key(unlock, &salt, SCRYPT_LOG_N, SCRYPT_R, SCRYPT_P)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(crypto)?;
    key.zeroize();
    let payload = Payload {
        msg: seed,
        aad: SEED_WRAP_AAD,
    };
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce), payload)
        .map_err(crypto)?;
    Ok(WrappedSeed {
        kdf: "scrypt".into(),
        log_n: SCRYPT_LOG_N,
        r: SCRYPT_R,
        p: SCRYPT_P,
        salt_hex: hex::encode(salt),
        nonce_hex: hex::encode(nonce),
        ct_hex: hex::encode(ct),
    })
}

fn unwrap_seed(
    w: &WrappedSeed,
    unlock: &[u8],
) -> Result<(pqseal::SecretKey, Zeroizing<[u8; 32]>), VaultError> {
    if w.kdf != "scrypt" {
        return Err(VaultError::Malformed);
    }
    let salt = hex::decode(&w.salt_hex).map_err(|_| VaultError::Malformed)?;
    let nonce = hex::decode(&w.nonce_hex).map_err(|_| VaultError::Malformed)?;
    let ct = hex::decode(&w.ct_hex).map_err(|_| VaultError::Malformed)?;
    if nonce.len() != 12 {
        return Err(VaultError::Malformed);
    }
    let mut key = scrypt_key(unlock, &salt, w.log_n, w.r, w.p)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(crypto)?;
    key.zeroize();
    let payload = Payload {
        msg: &ct,
        aad: SEED_WRAP_AAD,
    };
    let plain = Zeroizing::new(
        cipher
            .decrypt(Nonce::from_slice(&nonce), payload)
            .map_err(|_| VaultError::UnlockDenied)?,
    );
    let mut seed = Zeroizing::new([0u8; 32]);
    if plain.len() != seed.len() {
        return Err(VaultError::Malformed);
    }
    seed.copy_from_slice(&plain);
    let sk = pqseal::SecretKey::from_bytes(&seed[..]).map_err(|_| VaultError::Malformed)?;
    Ok((sk, seed))
}

/// Seal plaintext with unlock material (hybrid pqseal envelope). Without correct unlock later, unseal fails.
pub fn seal(plaintext: &[u8], unlock: &[u8]) -> Result<SealedBlob, VaultError> {
    if unlock.is_empty() {
        return Err(VaultError::UnlockDenied);
    }
    let mut seed = Zeroizing::new([0u8; 32]);
    rand::rngs::OsRng.fill_bytes(&mut seed[..]);
    let sk = pqseal::SecretKey::from_bytes(&seed[..]).map_err(crypto)?;
    let envelope = pqseal::seal(&sk.public_key(), plaintext, ENVELOPE_AAD).map_err(crypto)?;
    Ok(SealedBlob {
        suite: VAULT_SUITE.into(),
        nonce_hex: String::new(),
        ciphertext_hex: hex::encode(envelope),
        key_fingerprint: public_key_fingerprint(&seed),
        wrapped_seed: Some(wrap_seed(&seed, unlock)?),
    })
}

/// True when the blob predates the hybrid seal and should be resealed.
pub fn is_legacy(blob: &SealedBlob) -> bool {
    blob.suite != VAULT_SUITE && blob.wrapped_seed.is_none()
}

/// Unseal either format. Wrong or empty key → UnlockDenied (stolen disk without key stays sealed).
pub fn unseal(blob: &SealedBlob, unlock: &[u8]) -> Result<Vec<u8>, VaultError> {
    if unlock.is_empty() {
        return Err(VaultError::UnlockDenied);
    }
    let ct = hex::decode(&blob.ciphertext_hex).map_err(|_| VaultError::Malformed)?;
    if blob.suite != VAULT_SUITE && blob.wrapped_seed.is_none() {
        return unseal_legacy(blob, &ct, unlock);
    }
    let wrapped = blob.wrapped_seed.as_ref().ok_or(VaultError::Malformed)?;
    if pqseal::detect(&ct) != Some(pqseal::VERSION) {
        return Err(VaultError::Malformed);
    }
    let (sk, seed) = unwrap_seed(wrapped, unlock)?;
    if public_key_fingerprint(&seed) != blob.key_fingerprint {
        return Err(VaultError::Malformed);
    }
    pqseal::open(&sk, &ct, ENVELOPE_AAD).map_err(|_| VaultError::UnlockDenied)
}

/// Dual-read legacy: try write-side prefix first, then the ensembly-named prefix.
fn unseal_legacy(blob: &SealedBlob, ct: &[u8], unlock: &[u8]) -> Result<Vec<u8>, VaultError> {
    let nonce_bytes = hex::decode(&blob.nonce_hex).map_err(|_| VaultError::Malformed)?;
    if nonce_bytes.len() != 12 {
        return Err(VaultError::Malformed);
    }
    let nonce = Nonce::from_slice(&nonce_bytes);
    for prefix in VAULT_KDF_READ {
        let key = derive_key_with(prefix, unlock);
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(crypto)?;
        if let Ok(pt) = cipher.decrypt(nonce, ct) {
            return Ok(pt);
        }
    }
    Err(VaultError::UnlockDenied)
}

/// Open any blob and write it again as a hybrid blob. The result is verified before return.
pub fn reseal(blob: &SealedBlob, unlock: &[u8]) -> Result<SealedBlob, VaultError> {
    let plain = unseal(blob, unlock)?;
    let fresh = seal(&plain, unlock)?;
    if unseal(&fresh, unlock)? != plain {
        return Err(VaultError::Crypto("reseal verification failed".into()));
    }
    Ok(fresh)
}

/// Wrap a 32-byte X-Wing seed under scrypt(unlock) + AES-256-GCM.
///
/// # Errors
///
/// Returns [`VaultError::UnlockDenied`] when `unlock` is empty, and
/// [`VaultError::Crypto`] when the cipher cannot be built.
pub fn wrap_xwing_seed(seed: &[u8; 32], unlock: &[u8]) -> Result<WrappedSeed, VaultError> {
    if unlock.is_empty() {
        return Err(VaultError::UnlockDenied);
    }
    wrap_seed(seed, unlock)
}

/// Recover a 32-byte X-Wing seed wrapped by [`wrap_xwing_seed`].
///
/// # Errors
///
/// Returns [`VaultError::UnlockDenied`] when `unlock` is empty or wrong, and
/// [`VaultError::Malformed`] when the wrap is not a scrypt envelope of 32 bytes.
pub fn unwrap_xwing_seed(
    wrapped: &WrappedSeed,
    unlock: &[u8],
) -> Result<Zeroizing<[u8; 32]>, VaultError> {
    if unlock.is_empty() {
        return Err(VaultError::UnlockDenied);
    }
    let (_sk, seed) = unwrap_seed(wrapped, unlock)?;
    Ok(seed)
}

/// Export-deny classifier for finance/medical/identity class (share IR).
pub fn export_denied_for_class(class: &str) -> bool {
    matches!(
        class.to_ascii_lowercase().as_str(),
        "finance" | "medical" | "identity" | "family_health" | "vault"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_fingerprint(unlock: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(b"peram-kernel-fp-v1:");
        hasher.update(unlock);
        hex::encode(hasher.finalize())[..16].to_string()
    }

    #[test]
    fn seal_unseal_roundtrip() {
        let blob = seal(b"high-sens persona", b"correct-horse").unwrap();
        let pt = unseal(&blob, b"correct-horse").unwrap();
        assert_eq!(pt, b"high-sens persona");
    }

    #[test]
    fn wrong_key_denied() {
        let blob = seal(b"secret", b"right").unwrap();
        let err = unseal(&blob, b"wrong").unwrap_err();
        assert!(matches!(err, VaultError::UnlockDenied));
    }

    #[test]
    fn empty_key_denied() {
        assert!(matches!(
            seal(b"x", b"").unwrap_err(),
            VaultError::UnlockDenied
        ));
        let blob = seal(b"x", b"k").unwrap();
        assert!(matches!(
            unseal(&blob, b"").unwrap_err(),
            VaultError::UnlockDenied
        ));
    }

    #[test]
    fn finance_export_denied() {
        assert!(export_denied_for_class("Finance"));
        assert!(!export_denied_for_class("Systems"));
    }

    fn seal_with_prefix(prefix: &[u8], plaintext: &[u8], unlock: &[u8]) -> SealedBlob {
        let key = derive_key_with(prefix, unlock);
        let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
        let mut nonce_bytes = [0u8; 12];
        rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ct = cipher.encrypt(nonce, plaintext).unwrap();
        SealedBlob {
            suite: VAULT_SUITE_LEGACY.into(),
            nonce_hex: hex::encode(nonce_bytes),
            ciphertext_hex: hex::encode(ct),
            key_fingerprint: key_fingerprint(unlock),
            wrapped_seed: None,
        }
    }

    #[test]
    fn unseal_accepts_ensembly_named_kdf_prefix() {
        let blob = seal_with_prefix(b"ensembly-kernel-t2-v1:", b"alt-seal", b"k");
        assert_eq!(unseal(&blob, b"k").unwrap(), b"alt-seal");
    }

    fn legacy_fixture() -> SealedBlob {
        serde_json::from_str(include_str!("../tests/fixtures/vault/legacy-blob-v1.json")).unwrap()
    }

    #[test]
    fn seal_writes_hybrid_envelope() {
        let blob = seal(b"x", b"k").unwrap();
        assert_eq!(blob.suite, VAULT_SUITE);
        assert!(!is_legacy(&blob));
        let ct = hex::decode(&blob.ciphertext_hex).unwrap();
        assert_eq!(pqseal::detect(&ct), Some(pqseal::VERSION));
    }

    #[test]
    fn tampered_hybrid_blob_fails() {
        let blob = seal(b"secret", b"k").unwrap();
        let mut ct = hex::decode(&blob.ciphertext_hex).unwrap();
        let last = ct.len() - 1;
        ct[last] ^= 1;
        let mut bad = blob.clone();
        bad.ciphertext_hex = hex::encode(&ct);
        assert!(unseal(&bad, b"k").is_err());
        let mut bad_seed = blob;
        let w = bad_seed.wrapped_seed.as_mut().unwrap();
        let mut seed_ct = hex::decode(&w.ct_hex).unwrap();
        seed_ct[0] ^= 1;
        w.ct_hex = hex::encode(seed_ct);
        assert!(unseal(&bad_seed, b"k").is_err());
    }

    #[test]
    fn seed_round_trip_matches_secret_key_bytes() {
        let mut seed = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut seed);
        let sk = pqseal::SecretKey::from_bytes(&seed).unwrap();
        assert_eq!(sk.as_bytes(), &seed);
        let blob = seal(b"secret", b"k").unwrap();
        let wrapped = blob.wrapped_seed.as_ref().unwrap();
        let (opened, opened_seed) = unwrap_seed(wrapped, b"k").unwrap();
        assert_eq!(opened.as_bytes(), &*opened_seed);
    }

    #[test]
    fn new_wraps_use_pinned_scrypt_cost() {
        let blob = seal(b"x", b"k").unwrap();
        let w = blob.wrapped_seed.unwrap();
        assert_eq!((w.kdf.as_str(), w.log_n, w.r, w.p), ("scrypt", 17, 8, 1));
    }

    #[test]
    fn oversized_scrypt_params_refused_before_deriving() {
        let blob = seal(b"x", b"k").unwrap();
        for (log_n, r, p) in [(22u8, 8u32, 1u32), (40, 8, 1), (17, 9, 1), (17, 8, 5)] {
            let mut bad = blob.clone();
            let w = bad.wrapped_seed.as_mut().unwrap();
            (w.log_n, w.r, w.p) = (log_n, r, p);
            let started = std::time::Instant::now();
            assert!(matches!(
                unseal(&bad, b"k").unwrap_err(),
                VaultError::Malformed
            ));
            assert!(started.elapsed() < std::time::Duration::from_millis(100));
        }
    }

    #[test]
    fn fingerprint_mismatch_refused() {
        let mut blob = seal(b"secret", b"k").unwrap();
        blob.key_fingerprint = "0000000000000000".into();
        assert!(matches!(
            unseal(&blob, b"k").unwrap_err(),
            VaultError::Malformed
        ));
    }

    #[test]
    fn hybrid_blob_never_opens_on_legacy_path() {
        let mut blob = seal(b"secret", b"k").unwrap();
        blob.wrapped_seed = None;
        assert!(matches!(
            unseal(&blob, b"k").unwrap_err(),
            VaultError::Malformed
        ));
    }

    #[test]
    fn hybrid_suite_refuses_legacy_ciphertext() {
        let legacy = legacy_fixture();
        let mut forged = seal(b"x", b"legacy-fixture-unlock").unwrap();
        forged.nonce_hex = legacy.nonce_hex.clone();
        forged.ciphertext_hex = legacy.ciphertext_hex.clone();
        assert!(matches!(
            unseal(&forged, b"legacy-fixture-unlock").unwrap_err(),
            VaultError::Malformed
        ));
        let mut relabeled = legacy;
        relabeled.suite = VAULT_SUITE.into();
        assert!(matches!(
            unseal(&relabeled, b"legacy-fixture-unlock").unwrap_err(),
            VaultError::Malformed
        ));
    }

    #[test]
    fn legacy_fixture_opens() {
        let blob = legacy_fixture();
        assert!(is_legacy(&blob));
        assert_eq!(
            unseal(&blob, b"legacy-fixture-unlock").unwrap(),
            b"legacy vault fixture v1"
        );
        assert!(matches!(
            unseal(&blob, b"wrong").unwrap_err(),
            VaultError::UnlockDenied
        ));
    }

    #[test]
    fn exported_seed_wrap_roundtrip() {
        let mut seed = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut seed);
        let wrapped = wrap_xwing_seed(&seed, b"passphrase").unwrap();
        let opened = unwrap_xwing_seed(&wrapped, b"passphrase").unwrap();
        assert_eq!(&*opened, &seed);
        assert!(matches!(
            unwrap_xwing_seed(&wrapped, b"nope").unwrap_err(),
            VaultError::UnlockDenied
        ));
        assert!(matches!(
            wrap_xwing_seed(&seed, b"").unwrap_err(),
            VaultError::UnlockDenied
        ));
    }

    #[test]
    fn reseal_legacy_to_hybrid_then_opens() {
        let fresh = reseal(&legacy_fixture(), b"legacy-fixture-unlock").unwrap();
        assert!(!is_legacy(&fresh));
        assert_eq!(fresh.suite, VAULT_SUITE);
        assert_eq!(
            unseal(&fresh, b"legacy-fixture-unlock").unwrap(),
            b"legacy vault fixture v1"
        );
        assert!(reseal(&legacy_fixture(), b"wrong").is_err());
    }
}
