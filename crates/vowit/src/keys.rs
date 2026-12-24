use std::path::Path;

use ed25519_dalek::{SigningKey as EdSigningKey, VerifyingKey as EdVerifyingKey};
use ml_dsa::{
    Generate, KeyExport as DsaKeyExport, KeyInit, Keypair, MlDsa65, SignatureEncoding, Signer,
    SigningKey as DsaSigningKey, Verifier, VerifyingKey as DsaVerifyingKey,
};
use ml_kem::kem::{Decapsulate, Encapsulate, Kem};
use ml_kem::{
    DecapsulationKey768, EncapsulationKey768, MlKem768, Seed, TryKeyInit as KemTryKeyInit,
};
use rand::rngs::OsRng;
use rand::RngCore;
use zeroize::{Zeroize, Zeroizing};

use crate::codec::{decode_b64, encode_b64, hex16};
use crate::error::Error;
use crate::fs::{mkdir, write_private, write_public};
use crate::schema::{
    encode_sign_priv, encode_sign_pub, parse_sign_priv, parse_sign_pub, SignPriv, SignPub,
};

pub struct KeyIds {
    pub sign_key_id: String,
    pub kem_key_id: String,
}

pub fn kem_key_id_from_ek(ek_bytes: &[u8]) -> String {
    hex16(encode_b64(ek_bytes).as_bytes())
}

pub fn keygen_ephemeral(out: &Path) -> Result<KeyIds, Error> {
    mkdir(out)?;
    let mut rng = OsRng;
    let ed = EdSigningKey::generate(&mut rng);
    let dsa = DsaSigningKey::<MlDsa65>::generate();
    let ed_pk = ed.verifying_key().to_bytes();
    let dsa_pk = DsaKeyExport::to_bytes(&dsa.verifying_key());
    let pub_json = encode_sign_pub(&ed_pk, dsa_pk.as_ref());
    let parsed_pub = parse_sign_pub(&pub_json)?;
    let mut ed_sk = ed.to_bytes();
    let mut dsa_sk = dsa.to_seed();
    let priv_json = Zeroizing::new(encode_sign_priv(&ed_sk, dsa_sk.as_ref()));
    ed_sk.zeroize();
    dsa_sk.zeroize();

    let (dk, ek) = MlKem768::generate_keypair();
    let ek_bytes = ek.to_bytes();
    let kem_id = kem_key_id_from_ek(ek_bytes.as_ref());
    let seed = Zeroizing::new(dk.to_seed().ok_or(Error::Crypto("kem seed unavailable"))?);

    write_private(&out.join("sign.priv.json"), &priv_json)?;
    write_public(&out.join("sign.pub.json"), &pub_json)?;
    write_private(&out.join("kem.priv"), seed.as_ref())?;
    write_public(&out.join("kem.pub"), ek_bytes.as_ref())?;

    Ok(KeyIds {
        sign_key_id: parsed_pub.sign_key_id,
        kem_key_id: kem_id,
    })
}

pub fn load_kem_pub(bytes: &[u8]) -> Result<EncapsulationKey768, Error> {
    KemTryKeyInit::new_from_slice(bytes).map_err(|_| Error::Crypto("kem public key"))
}

pub fn load_kem_priv(bytes: &[u8]) -> Result<DecapsulationKey768, Error> {
    if bytes.len() != 64 {
        return Err(Error::Crypto("kem private key"));
    }
    let seed = Zeroizing::new(Seed::try_from(bytes).map_err(|_| Error::Crypto("kem private key"))?);
    Ok(DecapsulationKey768::from_seed(*seed))
}

pub fn encapsulate(ek: &EncapsulationKey768) -> (Vec<u8>, Zeroizing<[u8; 32]>) {
    let (ct, ss) = ek.encapsulate();
    let mut shared = Zeroizing::new([0u8; 32]);
    shared.copy_from_slice(ss.as_ref());
    let ct_bytes: &[u8] = ct.as_ref();
    (ct_bytes.to_vec(), shared)
}

pub fn decapsulate(dk: &DecapsulationKey768, ct: &[u8]) -> Result<Zeroizing<[u8; 32]>, Error> {
    let cipher = ml_kem::ml_kem_768::Ciphertext::try_from(ct)
        .map_err(|_| Error::Crypto("encapsulated key"))?;
    let ss = dk.decapsulate(&cipher);
    let mut shared = Zeroizing::new([0u8; 32]);
    shared.copy_from_slice(ss.as_ref());
    Ok(shared)
}

pub fn random_nonce() -> [u8; 12] {
    let mut nonce = [0u8; 12];
    OsRng.fill_bytes(&mut nonce);
    nonce
}

pub fn load_sign_priv(
    bytes: &[u8],
) -> Result<(EdSigningKey, DsaSigningKey<MlDsa65>, String), Error> {
    let parsed: SignPriv = parse_sign_priv(bytes)?;
    let mut ed_arr = [0u8; 32];
    ed_arr.copy_from_slice(&parsed.ed25519_sk);
    let ed = EdSigningKey::from_bytes(&ed_arr);
    ed_arr.zeroize();
    let dsa = DsaSigningKey::<MlDsa65>::new_from_slice(&parsed.mldsa65_sk)
        .map_err(|_| Error::Crypto("sign private key"))?;
    let pub_json = encode_sign_pub(
        ed.verifying_key().as_bytes(),
        DsaKeyExport::to_bytes(&dsa.verifying_key()).as_ref(),
    );
    let sign_key_id = parse_sign_pub(&pub_json)?.sign_key_id;
    Ok((ed, dsa, sign_key_id))
}

pub fn hybrid_sign(
    ed: &EdSigningKey,
    dsa: &DsaSigningKey<MlDsa65>,
    msg: &[u8],
) -> Result<(Vec<u8>, Vec<u8>), Error> {
    use ed25519_dalek::Signer as _;
    let ed_sig = ed.sign(msg).to_bytes().to_vec();
    let dsa_sig = SignatureEncoding::to_vec(&dsa.sign(msg));
    Ok((ed_sig, dsa_sig))
}

pub fn hybrid_verify(pk: &SignPub, msg: &[u8], ed_sig: &[u8], dsa_sig: &[u8]) -> Result<(), Error> {
    use ed25519_dalek::Verifier as _;
    let ed_vk = EdVerifyingKey::from_bytes(
        pk.ed25519_pk
            .as_slice()
            .try_into()
            .map_err(|_| Error::Crypto("ed25519 public key"))?,
    )
    .map_err(|_| Error::Crypto("ed25519 public key"))?;
    let ed_sig = ed25519_dalek::Signature::try_from(ed_sig)
        .map_err(|_| Error::Crypto("ed25519 signature"))?;
    let dsa_vk = DsaVerifyingKey::<MlDsa65>::new_from_slice(&pk.mldsa65_pk)
        .map_err(|_| Error::Crypto("ml-dsa public key"))?;
    let dsa_sig = ml_dsa::Signature::<MlDsa65>::try_from(dsa_sig)
        .map_err(|_| Error::Crypto("ml-dsa signature"))?;
    let ed_ok = ed_vk.verify(msg, &ed_sig).is_ok();
    let dsa_ok = dsa_vk.verify(msg, &dsa_sig).is_ok();
    if ed_ok && dsa_ok {
        Ok(())
    } else {
        Err(Error::Crypto("hybrid signature"))
    }
}

pub fn decode_kem_pub_file(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    if bytes.len() == 1184 {
        Ok(bytes.to_vec())
    } else {
        decode_b64(std::str::from_utf8(bytes).map_err(|_| Error::Crypto("kem public key"))?)
    }
}
