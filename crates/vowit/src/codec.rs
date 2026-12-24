use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use sha2::{Digest, Sha256};

use crate::error::Error;

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().into()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(sha256(bytes))
}

pub fn hex16(bytes: &[u8]) -> String {
    sha256_hex(bytes)[..16].to_string()
}

pub fn is_lower_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn encode_b64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn decode_b64(s: &str) -> Result<Vec<u8>, Error> {
    if s.bytes()
        .any(|b| matches!(b, b'-' | b'_' | b'\n' | b'\r' | b' '))
    {
        return Err(Error::schema("base64 must be standard padded rfc 4648"));
    }
    let decoded = STANDARD
        .decode(s.as_bytes())
        .map_err(|_| Error::schema("base64 must be standard padded rfc 4648"))?;
    if encode_b64(&decoded) != s {
        return Err(Error::schema("base64 must be standard padded rfc 4648"));
    }
    Ok(decoded)
}
