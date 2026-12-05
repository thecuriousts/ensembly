//! Hybrid seal (pqseal envelope v1): X-Wing (ML-KEM-768 + X25519), HKDF-SHA256, AES-256-GCM.
//! Self-contained so it can move into a shared crate without an API change.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use rand::RngCore;
use sha2::Sha256;
use x_wing::{Decapsulate, Decapsulator, Encapsulate, KeyExport};
use zeroize::{Zeroize, ZeroizeOnDrop};

pub const MAGIC: &[u8; 3] = b"PQS";
pub const VERSION: u8 = 0x01;
pub const SECRET_KEY_LEN: usize = x_wing::DECAPSULATION_KEY_SIZE;
pub const PUBLIC_KEY_LEN: usize = x_wing::ENCAPSULATION_KEY_SIZE;
const ENC_LEN: usize = x_wing::CIPHERTEXT_SIZE;
const HEADER_LEN: usize = MAGIC.len() + 1 + ENC_LEN;
const TAG_LEN: usize = 16;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("pqseal: open failed")]
    Open,
}

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SecretKey([u8; SECRET_KEY_LEN]);

impl SecretKey {
    pub fn from_bytes(bytes: [u8; SECRET_KEY_LEN]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; SECRET_KEY_LEN] {
        &self.0
    }

    pub fn public_key(&self) -> PublicKey {
        let dk = x_wing::DecapsulationKey::from(self.0);
        let mut out = [0u8; PUBLIC_KEY_LEN];
        out.copy_from_slice(&dk.encapsulation_key().to_bytes());
        PublicKey(out)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PublicKey([u8; PUBLIC_KEY_LEN]);

impl PublicKey {
    pub fn as_bytes(&self) -> &[u8; PUBLIC_KEY_LEN] {
        &self.0
    }
}

pub fn keygen() -> (SecretKey, PublicKey) {
    let mut seed = [0u8; SECRET_KEY_LEN];
    rand::rngs::OsRng.fill_bytes(&mut seed);
    let sk = SecretKey(seed);
    seed.zeroize();
    let pk = sk.public_key();
    (sk, pk)
}

pub fn seal(to: &PublicKey, plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>, Error> {
    let ek = x_wing::EncapsulationKey::try_from(&to.0[..]).map_err(|_| Error::Open)?;
    let (enc, ss) = ek.encapsulate();
    let mut out = Vec::with_capacity(HEADER_LEN + plaintext.len() + TAG_LEN);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.extend_from_slice(enc.as_slice());
    let ct = aead(
        ss.as_slice(),
        &out,
        aad,
        |c, n, p| c.encrypt(n, p),
        plaintext,
    )?;
    out.extend_from_slice(&ct);
    Ok(out)
}

pub fn open(sk: &SecretKey, envelope: &[u8], aad: &[u8]) -> Result<Vec<u8>, Error> {
    if detect(envelope) != Some(VERSION) || envelope.len() < HEADER_LEN + TAG_LEN {
        return Err(Error::Open);
    }
    let (header, body) = envelope.split_at(HEADER_LEN);
    let enc = x_wing::Ciphertext::try_from(&header[MAGIC.len() + 1..]).map_err(|_| Error::Open)?;
    let dk = x_wing::DecapsulationKey::from(sk.0);
    let ss = dk.decapsulate(&enc);
    aead(ss.as_slice(), header, aad, |c, n, p| c.decrypt(n, p), body)
}

pub fn detect(bytes: &[u8]) -> Option<u8> {
    match bytes {
        [b'P', b'Q', b'S', version, ..] => Some(*version),
        _ => None,
    }
}

type AeadOp =
    fn(&Aes256Gcm, &Nonce<aes_gcm::aead::consts::U12>, Payload) -> aes_gcm::aead::Result<Vec<u8>>;

fn aead(ss: &[u8], header: &[u8], aad: &[u8], op: AeadOp, msg: &[u8]) -> Result<Vec<u8>, Error> {
    let mut okm = [0u8; 44];
    Hkdf::<Sha256>::new(None, ss)
        .expand(header, &mut okm)
        .map_err(|_| Error::Open)?;
    let cipher = Aes256Gcm::new_from_slice(&okm[..32]).map_err(|_| Error::Open)?;
    let nonce = *Nonce::from_slice(&okm[32..]);
    okm.zeroize();
    let mut full_aad = Vec::with_capacity(header.len() + aad.len());
    full_aad.extend_from_slice(header);
    full_aad.extend_from_slice(aad);
    op(
        &cipher,
        &nonce,
        Payload {
            msg,
            aad: &full_aad,
        },
    )
    .map_err(|_| Error::Open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_lengths() {
        let (sk, pk) = keygen();
        for len in [0usize, 1, 4095, 1 << 20] {
            let pt = vec![0xa5u8; len];
            let env = seal(&pk, &pt, b"ctx").unwrap();
            assert_eq!(env.len(), HEADER_LEN + len + TAG_LEN);
            assert_eq!(open(&sk, &env, b"ctx").unwrap(), pt);
        }
    }

    #[test]
    fn negatives_all_return_open_error() {
        let (sk, pk) = keygen();
        let env = seal(&pk, b"secret", b"ctx").unwrap();
        for idx in [4, MAGIC.len() + 1 + ENC_LEN / 2, env.len() - 1] {
            let mut bad = env.clone();
            bad[idx] ^= 1;
            assert_eq!(open(&sk, &bad, b"ctx"), Err(Error::Open));
        }
        let mut bad_version = env.clone();
        bad_version[3] = 0x02;
        assert_eq!(open(&sk, &bad_version, b"ctx"), Err(Error::Open));
        assert_eq!(open(&sk, &env, b"other"), Err(Error::Open));
        assert_eq!(open(&sk, &env[..env.len() - 1], b"ctx"), Err(Error::Open));
        assert_eq!(open(&sk, &env[..HEADER_LEN], b"ctx"), Err(Error::Open));
        let (other, _) = keygen();
        assert_eq!(open(&other, &env, b"ctx"), Err(Error::Open));
    }

    #[test]
    fn detect_magic_and_legacy() {
        let (_, pk) = keygen();
        assert_eq!(detect(&seal(&pk, b"x", b"").unwrap()), Some(VERSION));
        assert_eq!(detect(b"{\"suite\":1}"), None);
        assert_eq!(detect(b"PQ"), None);
    }

    #[test]
    fn xwing_draft_vector() {
        let v: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/vault/xwing-kat-0.json")).unwrap();
        let h = |k: &str| hex::decode(v[k].as_str().unwrap()).unwrap();
        let sk = SecretKey::from_bytes(h("sk").try_into().unwrap());
        assert_eq!(sk.public_key().as_bytes().to_vec(), h("pk"));
        let ek = x_wing::EncapsulationKey::try_from(&h("pk")[..]).unwrap();
        let eseed: [u8; 64] = h("eseed").try_into().unwrap();
        let (ct, ss) = ek.encapsulate_deterministic(&eseed.into());
        assert_eq!(ct.as_slice(), &h("ct")[..]);
        assert_eq!(ss.as_slice(), &h("ss")[..]);
        let dk = x_wing::DecapsulationKey::from(*sk.as_bytes());
        assert_eq!(dk.decapsulate(&ct).as_slice(), &h("ss")[..]);
    }
}
