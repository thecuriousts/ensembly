use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

use ml_kem::KeyExport;

use crate::codec::{encode_b64, sha256_hex};
use crate::error::Error;
use crate::frame::{frame, unframe};
use crate::keys::{
    decapsulate, encapsulate, kem_key_id_from_ek, load_kem_priv, load_kem_pub, random_nonce,
};
use crate::schema::{encode_env, parse_env, parse_meta, Envelope};

pub fn wrap(meta_bytes: &[u8], kem_pub: &[u8]) -> Result<Vec<u8>, Error> {
    let meta = parse_meta(meta_bytes)?;
    let ek = load_kem_pub(kem_pub)?;
    let ek_bytes = ek.to_bytes();
    let kem_key_id = kem_key_id_from_ek(ek_bytes.as_ref());
    let framed = frame(&meta.canonical)?;
    let (ct_kem, shared) = encapsulate(&ek);
    let encapsulated_key_b64 = encode_b64(&ct_kem);
    let key = derive_key(&shared, &kem_key_id)?;
    let nonce = random_nonce();
    let aad = aad_bytes(&kem_key_id, &encapsulated_key_b64);
    let cipher = Aes256Gcm::new_from_slice(key.as_ref()).map_err(|_| Error::Crypto("aes key"))?;
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &framed,
                aad: &aad,
            },
        )
        .map_err(|_| Error::Crypto("seal"))?;
    let env = Envelope {
        kem_key_id,
        encapsulated_key_b64,
        nonce: nonce.to_vec(),
        ciphertext_sha256: sha256_hex(&ciphertext),
        bytes: ciphertext.len(),
        ciphertext,
        canonical: Vec::new(),
    };
    Ok(encode_env(&env))
}

pub fn unwrap_bytes(env_bytes: &[u8], kem_priv: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
    unwrap_with_expected_receipt(env_bytes, kem_priv, None)
}

pub fn unwrap_with_expected_receipt(
    env_bytes: &[u8],
    kem_priv: &[u8],
    expected_receipt: Option<&str>,
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let env = parse_env(env_bytes)?;
    if env.bytes != env.ciphertext.len() {
        return Err(Error::Crypto("unwrap failed"));
    }
    if sha256_hex(&env.ciphertext) != env.ciphertext_sha256 {
        return Err(Error::Crypto("unwrap failed"));
    }
    let dk = load_kem_priv(kem_priv)?;
    let ek = dk.encapsulation_key();
    let kem_key_id = kem_key_id_from_ek(ek.to_bytes().as_ref());
    if kem_key_id != env.kem_key_id {
        return Err(Error::Crypto("unwrap failed"));
    }
    let ct_kem = crate::codec::decode_b64(&env.encapsulated_key_b64)
        .map_err(|_| Error::Crypto("unwrap failed"))?;
    let shared = decapsulate(&dk, &ct_kem)?;
    let key = derive_key(&shared, &env.kem_key_id)?;
    let aad = aad_bytes(&env.kem_key_id, &env.encapsulated_key_b64);
    let cipher =
        Aes256Gcm::new_from_slice(key.as_ref()).map_err(|_| Error::Crypto("unwrap failed"))?;
    let framed = cipher
        .decrypt(
            Nonce::from_slice(&env.nonce),
            Payload {
                msg: &env.ciphertext,
                aad: &aad,
            },
        )
        .map_err(|_| Error::Crypto("unwrap failed"))?;
    let framed = Zeroizing::new(framed);
    let plain = unframe(&framed).map_err(|_| Error::Crypto("unwrap failed"))?;
    let plain = Zeroizing::new(plain);
    let meta = parse_meta(&plain)?;
    if meta.canonical != *plain {
        return Err(Error::Crypto("unwrap failed"));
    }
    if let Some(expected) = expected_receipt {
        if meta.receipt_id != expected {
            return Err(Error::Crypto("unwrap failed"));
        }
    }
    Ok(Zeroizing::new(meta.canonical))
}

#[cfg(test)]
pub fn seal_raw_for_tests(plain: &[u8], kem_pub: &[u8]) -> Result<Vec<u8>, Error> {
    let framed = frame(plain)?;
    seal_framed_for_tests(&framed, kem_pub)
}

#[cfg(test)]
pub fn seal_framed_for_tests(framed: &[u8], kem_pub: &[u8]) -> Result<Vec<u8>, Error> {
    let ek = load_kem_pub(kem_pub)?;
    let ek_bytes = ek.to_bytes();
    let kem_key_id = kem_key_id_from_ek(ek_bytes.as_ref());
    let (ct_kem, shared) = encapsulate(&ek);
    let encapsulated_key_b64 = encode_b64(&ct_kem);
    let key = derive_key(&shared, &kem_key_id)?;
    let nonce = random_nonce();
    let aad = aad_bytes(&kem_key_id, &encapsulated_key_b64);
    let cipher = Aes256Gcm::new_from_slice(key.as_ref()).map_err(|_| Error::Crypto("aes key"))?;
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: framed,
                aad: &aad,
            },
        )
        .map_err(|_| Error::Crypto("seal"))?;
    let env = Envelope {
        kem_key_id,
        encapsulated_key_b64,
        nonce: nonce.to_vec(),
        ciphertext_sha256: sha256_hex(&ciphertext),
        bytes: ciphertext.len(),
        ciphertext,
        canonical: Vec::new(),
    };
    Ok(encode_env(&env))
}

fn derive_key(shared: &[u8; 32], kem_key_id: &str) -> Result<Zeroizing<[u8; 32]>, Error> {
    let salt = [0u8; 32];
    let mut info = Vec::from(&b"vowit-t2-env-v1\0"[..]);
    info.extend_from_slice(kem_key_id.as_bytes());
    let hk = Hkdf::<Sha256>::new(Some(&salt), shared);
    let mut okm = Zeroizing::new([0u8; 32]);
    hk.expand(&info, okm.as_mut())
        .map_err(|_| Error::Crypto("hkdf"))?;
    Ok(okm)
}

fn aad_bytes(kem_key_id: &str, encapsulated_key_b64: &str) -> Vec<u8> {
    let mut aad = Vec::from(&b"vowit-t2-env-v1\0"[..]);
    aad.extend_from_slice(kem_key_id.as_bytes());
    aad.push(0);
    aad.extend_from_slice(encapsulated_key_b64.as_bytes());
    aad
}

#[cfg(test)]
mod tests {
    use super::{seal_framed_for_tests, seal_raw_for_tests, unwrap_bytes, wrap};
    use crate::frame::frame;
    use crate::keys::keygen_ephemeral;
    use tempfile::TempDir;

    const META: &str = r#"{"agent_class":"build","biomarker_ext":null,"coarse_region":null,"exec_env":"cloud","harness":"cursor-agent","harness_bin_sha256":null,"harness_version":"0.0.0","host_alias":"cloud-runner","iana_tz":"Etc/UTC","input_ref_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","receipt_id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","schema_version":"vowit-meta-v1","session_id":"sess-test-only","timestamp_utc":"2026-12-24T00:00:00Z"}"#;

    #[test]
    fn unwrap_rejects_invalid_biomarker_payloads() {
        let dir = TempDir::new().expect("temp");
        let keys = dir.path().join("keys");
        keygen_ephemeral(&keys).expect("keygen");
        let kem_pub = std::fs::read(keys.join("kem.pub")).expect("pub");
        let kem_priv = std::fs::read(keys.join("kem.priv")).expect("priv");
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
            let env = seal_raw_for_tests(case.as_bytes(), &kem_pub).expect("seal raw");
            let err = unwrap_bytes(&env, &kem_priv).expect_err("unwrap");
            let text = err.to_string();
            assert!(!text.contains("SENTINEL_BIO_VALUE"));
            assert!(!text.contains("1.0"));
            assert!(!text.contains("1e0"));
        }
        let _ = wrap(META.as_bytes(), &kem_pub).expect("wrap");
    }

    #[test]
    fn unwrap_rejects_bad_framing() {
        let dir = TempDir::new().expect("temp");
        let keys = dir.path().join("keys");
        keygen_ephemeral(&keys).expect("keygen");
        let kem_pub = std::fs::read(keys.join("kem.pub")).expect("pub");
        let kem_priv = std::fs::read(keys.join("kem.priv")).expect("priv");

        let mut padded = frame(META.as_bytes()).expect("frame");
        padded[1023] = 1;
        let env = seal_framed_for_tests(&padded, &kem_pub).expect("seal");
        assert!(unwrap_bytes(&env, &kem_priv).is_err());

        let mut oob = frame(META.as_bytes()).expect("frame");
        oob[..4].copy_from_slice(&2000u32.to_be_bytes());
        let env = seal_framed_for_tests(&oob, &kem_pub).expect("seal");
        assert!(unwrap_bytes(&env, &kem_priv).is_err());

        let mut overflow = frame(META.as_bytes()).expect("frame");
        overflow[..4].copy_from_slice(&u32::MAX.to_be_bytes());
        let env = seal_framed_for_tests(&overflow, &kem_pub).expect("seal");
        assert!(unwrap_bytes(&env, &kem_priv).is_err());
    }
}
