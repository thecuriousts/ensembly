use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use ensembly_kernel::{unwrap_xwing_seed, wrap_xwing_seed, WrappedSeed};
use hkdf::Hkdf;
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use x_wing::{
    DecapsulationKey, DecapsulationKeyRejectNonContrib, Decapsulator, Encapsulate, TryDecapsulate,
};
use zeroize::{Zeroize, Zeroizing};

use crate::Error;

pub const FORMAT: &str = "ensembly-pqsnap-v1";
pub const DEFAULT_CHUNK_SIZE: u32 = 4 * 1024 * 1024;
pub const HEADER_LEN: usize = 1227;

const MAGIC: &[u8; 7] = b"EPQSNAP";
const VERSION: u8 = 1;
const MIN_CHUNK: u32 = 64 * 1024;
const MAX_CHUNK: u32 = 8 * 1024 * 1024;
const MAX_CHUNKS: u64 = 65_536;
const SALT_LEN: usize = 16;
const WRAP_NONCE_LEN: usize = 12;
const WRAP_CT_LEN: usize = 48;
const WRAP_LEN: usize = 91;
const ENC_LEN: usize = 1120;
const HEADER_PREFIX_LEN: usize = 16;
const TRAILER_MAGIC: &[u8; 7] = b"EPQEND1";
const TRAILER_LEN: usize = 47;
const AAD_LEN: usize = 41;
const HKDF_INFO: &[u8] = b"ensembly-pqsnap-v1";

const _: () = {
    assert!(HEADER_LEN == HEADER_PREFIX_LEN + WRAP_LEN + ENC_LEN);
    assert!(WRAP_LEN == 6 + 1 + 4 + 4 + SALT_LEN + WRAP_NONCE_LEN + WRAP_CT_LEN);
    assert!(TRAILER_LEN == 7 + 32 + 8);
    assert!(AAD_LEN == 32 + 8 + 1);
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealReport {
    pub body_chunks: u64,
    pub plaintext_len: u64,
    pub sha256_hex: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyReport {
    pub body_chunks: u64,
    pub plaintext_len: u64,
    pub sha256_hex: String,
}

enum ChunkRole {
    Body,
    Final,
}

struct ParsedHeader {
    chunk_size: u32,
    prefix: [u8; 4],
    wrapped: WrappedSeed,
    enc: [u8; ENC_LEN],
    hash: [u8; 32],
}

pub fn seal_stream<R: Read, W: Write>(
    mut plain: R,
    out: &mut W,
    unlock: &[u8],
    chunk_size: u32,
) -> Result<SealReport, Error> {
    let mut enc = Encryptor::create(out, unlock, chunk_size)?;
    io::copy(&mut plain, &mut enc)?;
    enc.finish()
}

pub fn verify(path: &Path, unlock: &[u8]) -> Result<VerifyReport, Error> {
    verify_reader(File::open(path)?, unlock)
}

pub fn verify_reader<R: Read>(input: R, unlock: &[u8]) -> Result<VerifyReport, Error> {
    let mut plain = PlainReader::open(input, unlock)?;
    let mut buf = [0u8; 64 * 1024];
    loop {
        match plain.read(&mut buf) {
            Ok(0) => break,
            Ok(_) => {}
            Err(err) => return Err(map_read(err)),
        }
    }
    if !plain.verified {
        return Err(Error::Failed("truncated snapshot".into()));
    }
    Ok(plain.report())
}

pub fn wrapped_seed(path: &Path) -> Result<WrappedSeed, Error> {
    let mut file = File::open(path)?;
    let mut header = [0u8; HEADER_LEN];
    file.read_exact(&mut header).map_err(map_read)?;
    Ok(parse_header(&header)?.wrapped)
}

pub(crate) struct Encryptor<'a, W: Write> {
    out: &'a mut W,
    cipher: Aes256Gcm,
    prefix: [u8; 4],
    header_hash: [u8; 32],
    chunk_size: usize,
    buf: Zeroizing<Vec<u8>>,
    index: u64,
    hasher: Sha256,
    plain_len: u64,
    body_chunks: u64,
}

impl<'a, W: Write> Encryptor<'a, W> {
    pub(crate) fn create(out: &'a mut W, unlock: &[u8], chunk_size: u32) -> Result<Self, Error> {
        if !(MIN_CHUNK..=MAX_CHUNK).contains(&chunk_size) {
            return Err(Error::Failed(
                "chunk size is outside the allowed range".into(),
            ));
        }
        let mut seed = Zeroizing::new([0u8; 32]);
        OsRng.fill_bytes(seed.as_mut());
        let mut prefix = [0u8; 4];
        OsRng.fill_bytes(&mut prefix);
        let wrapped = wrap_xwing_seed(&seed, unlock)?;
        let (enc, ss) = encapsulate(&seed)?;
        let header_hash = write_header(out, chunk_size, &prefix, &wrapped, &enc)?;
        let cipher = stream_cipher(&ss, &enc)?;
        let chunk_usize =
            usize::try_from(chunk_size).map_err(|_| Error::Failed("chunk size".into()))?;
        let mut buf = Zeroizing::new(Vec::new());
        buf.reserve_exact(chunk_usize);
        Ok(Self {
            out,
            cipher,
            prefix,
            header_hash,
            chunk_size: chunk_usize,
            buf,
            index: 0,
            hasher: Sha256::new(),
            plain_len: 0,
            body_chunks: 0,
        })
    }

    pub(crate) fn finish(mut self) -> Result<SealReport, Error> {
        self.seal_body()?;
        let digest = self.hasher.clone().finalize();
        let mut trailer = [0u8; TRAILER_LEN];
        trailer[..7].copy_from_slice(TRAILER_MAGIC);
        trailer[7..39].copy_from_slice(&digest);
        trailer[39..47].copy_from_slice(&self.plain_len.to_be_bytes());
        self.seal_chunk(&trailer, ChunkRole::Final)?;
        trailer.zeroize();
        Ok(SealReport {
            body_chunks: self.body_chunks,
            plaintext_len: self.plain_len,
            sha256_hex: hex::encode(digest),
        })
    }

    fn seal_body(&mut self) -> Result<(), Error> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let plain: Zeroizing<Vec<u8>> = Zeroizing::new(std::mem::take(&mut self.buf));
        self.hasher.update(plain.as_slice());
        let len = u64::try_from(plain.len()).map_err(|_| Error::Failed("chunk length".into()))?;
        self.plain_len = self
            .plain_len
            .checked_add(len)
            .ok_or_else(|| Error::Failed("snapshot is too large".into()))?;
        self.seal_chunk(&plain, ChunkRole::Body)?;
        self.body_chunks += 1;
        Ok(())
    }

    fn seal_chunk(&mut self, plain: &[u8], role: ChunkRole) -> Result<(), Error> {
        if self.index >= MAX_CHUNKS {
            return Err(Error::Failed("too many chunks".into()));
        }
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes[..4].copy_from_slice(&self.prefix);
        nonce_bytes[4..].copy_from_slice(&self.index.to_be_bytes());
        let aad = aad_bytes(&self.header_hash, self.index, &role);
        let ct = self
            .cipher
            .encrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: plain,
                    aad: &aad,
                },
            )
            .map_err(|_| Error::Failed("encrypt".into()))?;
        let flag = match role {
            ChunkRole::Body => 0u8,
            ChunkRole::Final => 1,
        };
        self.out.write_all(&[flag])?;
        let len = u32::try_from(ct.len()).map_err(|_| Error::Failed("chunk length".into()))?;
        self.out.write_all(&len.to_be_bytes())?;
        self.out.write_all(&ct)?;
        self.index += 1;
        nonce_bytes.zeroize();
        Ok(())
    }
}

impl<W: Write> Write for Encryptor<'_, W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let mut rest = data;
        while !rest.is_empty() {
            let room = self.chunk_size - self.buf.len();
            let n = room.min(rest.len());
            self.buf.extend_from_slice(&rest[..n]);
            rest = &rest[n..];
            if self.buf.len() == self.chunk_size {
                self.seal_body().map_err(io::Error::other)?;
            }
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) struct PlainReader<R: Read> {
    input: R,
    cipher: Aes256Gcm,
    prefix: [u8; 4],
    header_hash: [u8; 32],
    chunk_size: usize,
    index: u64,
    window: Zeroizing<Vec<u8>>,
    pos: usize,
    hasher: Sha256,
    plain_len: u64,
    body_chunks: u64,
    verified: bool,
    eof: bool,
}

impl<R: Read> PlainReader<R> {
    pub(crate) fn open(mut input: R, unlock: &[u8]) -> Result<Self, Error> {
        let mut header = [0u8; HEADER_LEN];
        input.read_exact(&mut header).map_err(map_read)?;
        let parsed = parse_header(&header)?;
        let seed = unwrap_xwing_seed(&parsed.wrapped, unlock)?;
        let ss = decapsulate(&seed, &parsed.enc)?;
        let cipher = stream_cipher(&ss, &parsed.enc)?;
        let chunk_size =
            usize::try_from(parsed.chunk_size).map_err(|_| Error::Failed("chunk size".into()))?;
        Ok(Self {
            input,
            cipher,
            prefix: parsed.prefix,
            header_hash: parsed.hash,
            chunk_size,
            index: 0,
            window: Zeroizing::new(Vec::new()),
            pos: 0,
            hasher: Sha256::new(),
            plain_len: 0,
            body_chunks: 0,
            verified: false,
            eof: false,
        })
    }

    pub(crate) fn drain_tail(&mut self) -> Result<(), Error> {
        let mut buf = [0u8; 8192];
        loop {
            let n = self.read(&mut buf).map_err(map_read)?;
            if n == 0 {
                break;
            }
            if buf[..n].iter().any(|byte| *byte != 0) {
                return Err(Error::Failed("bytes after tar end".into()));
            }
        }
        if !self.verified {
            return Err(Error::Failed("truncated snapshot".into()));
        }
        Ok(())
    }

    fn report(&self) -> VerifyReport {
        let digest = self.hasher.clone().finalize();
        VerifyReport {
            body_chunks: self.body_chunks,
            plaintext_len: self.plain_len,
            sha256_hex: hex::encode(digest),
        }
    }

    fn pull(&mut self) -> io::Result<()> {
        if self.eof {
            return Ok(());
        }
        let (flag, len) = match read_frame_header(&mut self.input)? {
            Some(frame) => frame,
            None => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated snapshot",
                ))
            }
        };
        let role = match flag {
            0 => ChunkRole::Body,
            1 => ChunkRole::Final,
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "bad chunk flag")),
        };
        let len_usize = usize::try_from(len).unwrap_or(usize::MAX);
        if len < 16 || len_usize > self.chunk_size.saturating_add(16) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "chunk length"));
        }
        if self.index >= MAX_CHUNKS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "too many chunks",
            ));
        }
        let mut ct = Zeroizing::new(vec![0u8; len_usize]);
        self.input.read_exact(&mut ct)?;
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes[..4].copy_from_slice(&self.prefix);
        nonce_bytes[4..].copy_from_slice(&self.index.to_be_bytes());
        let aad = aad_bytes(&self.header_hash, self.index, &role);
        let plain = self
            .cipher
            .decrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: ct.as_slice(),
                    aad: &aad,
                },
            )
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("authentication failed at chunk {}", self.index),
                )
            })?;
        nonce_bytes.zeroize();
        ct.zeroize();
        self.index += 1;
        match role {
            ChunkRole::Body => self.take_body(plain),
            ChunkRole::Final => self.take_final(&plain),
        }
    }

    fn take_body(&mut self, plain: Vec<u8>) -> io::Result<()> {
        if plain.is_empty() || plain.len() > self.chunk_size {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "chunk length"));
        }
        self.hasher.update(&plain);
        let len = u64::try_from(plain.len()).map_err(|_| io::Error::other("chunk length"))?;
        self.plain_len = self
            .plain_len
            .checked_add(len)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "snapshot is too large"))?;
        self.body_chunks += 1;
        self.window = Zeroizing::new(plain);
        self.pos = 0;
        Ok(())
    }

    fn take_final(&mut self, plain: &[u8]) -> io::Result<()> {
        if plain.len() != TRAILER_LEN || &plain[..7] != TRAILER_MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "authentication failed: trailer",
            ));
        }
        let mut expect = [0u8; 32];
        expect.copy_from_slice(&plain[7..39]);
        let got = self.hasher.clone().finalize();
        let mut got_bytes = [0u8; 32];
        got_bytes.copy_from_slice(&got);
        if !ct_eq(&expect, &got_bytes) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "authentication failed: archive hash",
            ));
        }
        let mut len_bytes = [0u8; 8];
        len_bytes.copy_from_slice(&plain[39..47]);
        if u64::from_be_bytes(len_bytes) != self.plain_len {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "authentication failed: archive length",
            ));
        }
        expect.zeroize();
        got_bytes.zeroize();
        let mut extra = [0u8; 1];
        if self.input.read(&mut extra)? != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "trailing bytes after final chunk",
            ));
        }
        self.window.zeroize();
        self.window.clear();
        self.pos = 0;
        self.verified = true;
        self.eof = true;
        Ok(())
    }
}

impl<R: Read> Read for PlainReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.eof {
            return Ok(0);
        }
        if self.pos >= self.window.len() {
            self.pull()?;
            if self.eof {
                return Ok(0);
            }
        }
        let n = (self.window.len() - self.pos).min(buf.len());
        buf[..n].copy_from_slice(&self.window[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

fn read_frame_header<R: Read>(input: &mut R) -> io::Result<Option<(u8, u32)>> {
    let mut flag = [0u8; 1];
    match input.read(&mut flag)? {
        0 => Ok(None),
        1 => {
            let mut len_bytes = [0u8; 4];
            input.read_exact(&mut len_bytes)?;
            Ok(Some((flag[0], u32::from_be_bytes(len_bytes))))
        }
        _ => Err(io::Error::other("short read")),
    }
}

fn write_header<W: Write>(
    out: &mut W,
    chunk_size: u32,
    prefix: &[u8; 4],
    wrapped: &WrappedSeed,
    enc: &[u8; ENC_LEN],
) -> Result<[u8; 32], Error> {
    let mut header = Vec::with_capacity(HEADER_LEN);
    header.extend_from_slice(MAGIC);
    header.push(VERSION);
    header.extend_from_slice(&chunk_size.to_be_bytes());
    header.extend_from_slice(prefix);
    encode_wrapped(&mut header, wrapped)?;
    header.extend_from_slice(enc);
    if header.len() != HEADER_LEN {
        return Err(Error::Failed("internal header length".into()));
    }
    out.write_all(&header)?;
    let digest = Sha256::digest(&header);
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&digest);
    Ok(hash)
}

fn encode_wrapped(out: &mut Vec<u8>, wrapped: &WrappedSeed) -> Result<(), Error> {
    if wrapped.kdf.as_bytes() != b"scrypt" {
        return Err(Error::Failed("malformed snapshot".into()));
    }
    let salt = decode_fixed::<SALT_LEN>(&wrapped.salt_hex)?;
    let nonce = decode_fixed::<WRAP_NONCE_LEN>(&wrapped.nonce_hex)?;
    let ct = decode_fixed::<WRAP_CT_LEN>(&wrapped.ct_hex)?;
    out.extend_from_slice(b"scrypt");
    out.push(wrapped.log_n);
    out.extend_from_slice(&wrapped.r.to_be_bytes());
    out.extend_from_slice(&wrapped.p.to_be_bytes());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(())
}

fn decode_fixed<const N: usize>(hex_text: &str) -> Result<[u8; N], Error> {
    let bytes = hex::decode(hex_text).map_err(|_| Error::Failed("malformed snapshot".into()))?;
    bytes
        .try_into()
        .map_err(|_| Error::Failed("malformed snapshot".into()))
}

fn parse_header(bytes: &[u8]) -> Result<ParsedHeader, Error> {
    if bytes.len() != HEADER_LEN || bytes.get(..7) != Some(MAGIC.as_slice()) || bytes[7] != VERSION
    {
        return Err(Error::Failed("malformed snapshot".into()));
    }
    let chunk_size = u32::from_be_bytes(copy4(&bytes[8..12])?);
    if !(MIN_CHUNK..=MAX_CHUNK).contains(&chunk_size) {
        return Err(Error::Failed("malformed snapshot".into()));
    }
    let mut prefix = [0u8; 4];
    prefix.copy_from_slice(&bytes[12..16]);
    let wrapped = decode_wrapped(&bytes[16..16 + WRAP_LEN])?;
    let mut enc = [0u8; ENC_LEN];
    enc.copy_from_slice(&bytes[16 + WRAP_LEN..]);
    let digest = Sha256::digest(bytes);
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&digest);
    Ok(ParsedHeader {
        chunk_size,
        prefix,
        wrapped,
        enc,
        hash,
    })
}

fn decode_wrapped(bytes: &[u8]) -> Result<WrappedSeed, Error> {
    if bytes.len() != WRAP_LEN || bytes.get(..6) != Some(b"scrypt".as_slice()) {
        return Err(Error::Failed("malformed snapshot".into()));
    }
    Ok(WrappedSeed {
        kdf: "scrypt".into(),
        log_n: bytes[6],
        r: u32::from_be_bytes(copy4(&bytes[7..11])?),
        p: u32::from_be_bytes(copy4(&bytes[11..15])?),
        salt_hex: hex::encode(&bytes[15..31]),
        nonce_hex: hex::encode(&bytes[31..43]),
        ct_hex: hex::encode(&bytes[43..91]),
    })
}

fn copy4(bytes: &[u8]) -> Result<[u8; 4], Error> {
    bytes
        .try_into()
        .map_err(|_| Error::Failed("malformed snapshot".into()))
}

fn encapsulate(seed: &[u8; 32]) -> Result<([u8; ENC_LEN], Zeroizing<[u8; 32]>), Error> {
    let dk = DecapsulationKey::from(*seed);
    let (ct, mut ss) = dk.encapsulation_key().encapsulate();
    let mut enc = [0u8; ENC_LEN];
    enc.copy_from_slice(&ct);
    let secret = Zeroizing::new(ss.0);
    ss.zeroize();
    Ok((enc, secret))
}

fn decapsulate(seed: &[u8; 32], enc: &[u8; ENC_LEN]) -> Result<Zeroizing<[u8; 32]>, Error> {
    let dk = DecapsulationKeyRejectNonContrib::from(*seed);
    let ct = x_wing::Ciphertext::try_from(enc.as_slice())
        .map_err(|_| Error::Failed("encapsulated key".into()))?;
    let mut ss = dk
        .try_decapsulate(&ct)
        .map_err(|_| Error::Failed("decapsulation failed".into()))?;
    let secret = Zeroizing::new(ss.0);
    ss.zeroize();
    Ok(secret)
}

fn stream_cipher(ss: &[u8; 32], enc: &[u8]) -> Result<Aes256Gcm, Error> {
    let mut info = Vec::with_capacity(HKDF_INFO.len() + enc.len());
    info.extend_from_slice(HKDF_INFO);
    info.extend_from_slice(enc);
    let mut key = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(None, ss)
        .expand(&info, key.as_mut())
        .map_err(|_| Error::Failed("hkdf".into()))?;
    Aes256Gcm::new_from_slice(key.as_slice()).map_err(|_| Error::Failed("cipher".into()))
}

fn aad_bytes(header_hash: &[u8; 32], index: u64, role: &ChunkRole) -> [u8; AAD_LEN] {
    let mut out = [0u8; AAD_LEN];
    out[..32].copy_from_slice(header_hash);
    out[32..40].copy_from_slice(&index.to_be_bytes());
    out[40] = match role {
        ChunkRole::Body => 0,
        ChunkRole::Final => 1,
    };
    out
}

fn ct_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

fn map_read(err: io::Error) -> Error {
    if err.kind() == io::ErrorKind::UnexpectedEof {
        Error::Failed("truncated snapshot".into())
    } else if err.kind() == io::ErrorKind::InvalidData {
        Error::Failed(err.to_string())
    } else {
        Error::Io(err)
    }
}

impl From<ensembly_kernel::VaultError> for Error {
    fn from(err: ensembly_kernel::VaultError) -> Self {
        match err {
            ensembly_kernel::VaultError::UnlockDenied => Error::UnlockDenied,
            ensembly_kernel::VaultError::Malformed => Error::Failed("malformed snapshot".into()),
            ensembly_kernel::VaultError::Crypto(message) => Error::Failed(message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_seed_opens_with_the_kernel_wrap() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("tiny.pqsnap");
        let mut file = File::create(&path).expect("create");
        seal_stream(b"laptop-1".as_slice(), &mut file, b"phrase", MIN_CHUNK).expect("seal");
        drop(file);
        let wrapped = wrapped_seed(&path).expect("header");
        let seed = unwrap_xwing_seed(&wrapped, b"phrase").expect("unwrap");
        assert_eq!(seed.len(), 32);
        assert!(matches!(
            unwrap_xwing_seed(&wrapped, b"nope"),
            Err(ensembly_kernel::VaultError::UnlockDenied)
        ));
    }
}
