use sha2::{Digest, Sha256};

use crate::Error;

pub(crate) const TEXT_LIMIT: u64 = 8 * 1024 * 1024;
const INDEX_MAGIC: &[u8; 7] = b"EPQIDX1";

#[derive(Clone, Debug)]
pub(crate) struct DraftEntry {
    pub path: String,
    pub offset: u64,
    pub size: u64,
    pub sha256: [u8; 32],
    pub directory: bool,
    pub git_bundle: bool,
}

#[derive(Clone, Copy)]
enum Payload {
    None,
    LongName,
    File,
    Skip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SearchHit {
    pub path: String,
    pub line: u64,
    pub snippet: String,
}

pub(crate) struct TarIndexer {
    header: [u8; 512],
    filled: usize,
    offset: u64,
    zeros: u8,
    done: bool,
    payload_left: u64,
    pad_left: u64,
    payload: Payload,
    long_buf: Vec<u8>,
    long_name: Option<String>,
    file_index: usize,
    file_hasher: Sha256,
    entries: Vec<DraftEntry>,
    error: Option<String>,
}

impl TarIndexer {
    pub(crate) fn new() -> Self {
        Self {
            header: [0u8; 512],
            filled: 0,
            offset: 0,
            zeros: 0,
            done: false,
            payload_left: 0,
            pad_left: 0,
            payload: Payload::None,
            long_buf: Vec::new(),
            long_name: None,
            file_index: 0,
            file_hasher: Sha256::new(),
            entries: Vec::new(),
            error: None,
        }
    }

    pub(crate) fn push(&mut self, mut data: &[u8]) -> Result<(), Error> {
        self.fail_if_stuck()?;
        while !data.is_empty() {
            if self.done {
                if data.iter().any(|byte| *byte != 0) {
                    return self.fail("bytes after tar end");
                }
                self.offset = self.offset.saturating_add(u64_len(data.len()));
                return Ok(());
            }
            if self.payload_left > 0 || self.pad_left > 0 {
                data = self.take_payload(data)?;
                continue;
            }
            let need = 512 - self.filled;
            let n = need.min(data.len());
            self.header[self.filled..self.filled + n].copy_from_slice(&data[..n]);
            self.filled += n;
            data = &data[n..];
            self.offset = self.offset.saturating_add(u64_len(n));
            if self.filled == 512 {
                self.on_header()?;
                self.filled = 0;
                self.header = [0u8; 512];
            }
        }
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<Vec<DraftEntry>, Error> {
        self.fail_if_stuck()?;
        if self.done || self.zeros >= 2 {
            return Ok(self.entries);
        }
        if self.entries.is_empty() && self.payload_left == 0 && self.offset < 512 {
            return Ok(Vec::new());
        }
        Err(Error::Failed("truncated tar while sealing".into()))
    }

    fn on_header(&mut self) -> Result<(), Error> {
        if self.header.iter().all(|byte| *byte == 0) {
            self.zeros = self.zeros.saturating_add(1);
            if self.zeros >= 2 {
                self.done = true;
            }
            return Ok(());
        }
        if self.zeros > 0 {
            return self.fail("bytes after tar end");
        }
        let typeflag = self.header[156];
        let size = octal(&self.header[124..136]);
        let pad = (512 - (size % 512)) % 512;
        if matches!(typeflag, b'L' | b'K' | b'x' | b'g') {
            self.payload = if typeflag == b'L' {
                Payload::LongName
            } else {
                Payload::Skip
            };
            self.long_buf.clear();
            self.payload_left = size;
            self.pad_left = pad;
            if size == 0 {
                self.finish_payload()?;
            }
            return Ok(());
        }
        let path = match self.long_name.take() {
            Some(name) => name,
            None => header_path(&self.header),
        };
        let directory = typeflag == b'5';
        if path.is_empty() {
            self.payload = Payload::Skip;
            self.payload_left = size;
            self.pad_left = pad;
            if size == 0 {
                self.finish_payload()?;
            }
            return Ok(());
        }
        let entry = DraftEntry {
            git_bundle: is_git_bundle(&path),
            directory,
            path,
            offset: self.offset,
            size,
            sha256: Sha256::digest([]).into(),
        };
        self.entries.push(entry);
        if size == 0 {
            self.payload = Payload::None;
            self.payload_left = 0;
            self.pad_left = 0;
            return Ok(());
        }
        self.file_index = self.entries.len() - 1;
        self.file_hasher = Sha256::new();
        self.payload = Payload::File;
        self.payload_left = size;
        self.pad_left = pad;
        Ok(())
    }

    fn take_payload<'a>(&mut self, data: &'a [u8]) -> Result<&'a [u8], Error> {
        if self.payload_left > 0 {
            let n = usize_u64(self.payload_left).min(data.len());
            self.absorb(&data[..n])?;
            self.payload_left -= u64_len(n);
            self.offset = self.offset.saturating_add(u64_len(n));
            if self.payload_left == 0 {
                self.finish_payload()?;
            }
            return Ok(&data[n..]);
        }
        let n = usize_u64(self.pad_left).min(data.len());
        self.pad_left -= u64_len(n);
        self.offset = self.offset.saturating_add(u64_len(n));
        Ok(&data[n..])
    }

    fn absorb(&mut self, bytes: &[u8]) -> Result<(), Error> {
        match self.payload {
            Payload::LongName => self.long_buf.extend_from_slice(bytes),
            Payload::File => self.file_hasher.update(bytes),
            Payload::None | Payload::Skip => {}
        }
        Ok(())
    }

    fn finish_payload(&mut self) -> Result<(), Error> {
        if matches!(self.payload, Payload::LongName) {
            self.long_name = Some(clean_name(&self.long_buf));
            self.long_buf.clear();
        }
        if matches!(self.payload, Payload::File) {
            let digest = self.file_hasher.clone().finalize();
            let entry = self
                .entries
                .get_mut(self.file_index)
                .ok_or_else(|| Error::Failed("tar index".into()))?;
            entry.sha256 = digest.into();
            self.file_hasher = Sha256::new();
        }
        self.payload = Payload::None;
        Ok(())
    }

    fn fail(&mut self, message: &str) -> Result<(), Error> {
        self.error = Some(message.to_string());
        Err(Error::Failed(message.to_string()))
    }

    fn fail_if_stuck(&self) -> Result<(), Error> {
        match &self.error {
            Some(message) => Err(Error::Failed(message.clone())),
            None => Ok(()),
        }
    }
}

pub(crate) fn encode_index(entries: &[DraftEntry]) -> Result<Vec<u8>, Error> {
    let count =
        u32::try_from(entries.len()).map_err(|_| Error::Failed("index is too large".into()))?;
    let mut out = Vec::new();
    out.extend_from_slice(INDEX_MAGIC);
    out.extend_from_slice(&count.to_be_bytes());
    for entry in entries {
        let path = entry.path.as_bytes();
        let len =
            u16::try_from(path.len()).map_err(|_| Error::Failed("path is too long".into()))?;
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(path);
        let mut flags = 0u8;
        if entry.directory {
            flags |= 1;
        }
        if entry.git_bundle {
            flags |= 2;
        }
        out.push(flags);
        out.extend_from_slice(&entry.offset.to_be_bytes());
        out.extend_from_slice(&entry.size.to_be_bytes());
        out.extend_from_slice(&entry.sha256);
    }
    Ok(out)
}

pub(crate) fn decode_index(bytes: &[u8]) -> Result<Vec<DraftEntry>, Error> {
    if bytes.len() < 11 || bytes.get(..7) != Some(INDEX_MAGIC.as_slice()) {
        return Err(Error::Failed("malformed snapshot".into()));
    }
    let count = u32::from_be_bytes(copy4(&bytes[7..11])?);
    let mut rest = &bytes[11..];
    let mut entries = Vec::new();
    for _ in 0..count {
        if rest.len() < 2 {
            return Err(Error::Failed("malformed snapshot".into()));
        }
        let path_len = usize::from(u16::from_be_bytes([rest[0], rest[1]]));
        rest = &rest[2..];
        if rest.len() < path_len + 1 + 8 + 8 + 32 {
            return Err(Error::Failed("malformed snapshot".into()));
        }
        let path = std::str::from_utf8(&rest[..path_len])
            .map_err(|_| Error::Failed("path is not utf-8".into()))?
            .to_string();
        rest = &rest[path_len..];
        let flags = rest[0];
        let offset = u64::from_be_bytes(copy8(&rest[1..9])?);
        let size = u64::from_be_bytes(copy8(&rest[9..17])?);
        let mut sha256 = [0u8; 32];
        sha256.copy_from_slice(&rest[17..49]);
        rest = &rest[49..];
        entries.push(DraftEntry {
            path,
            offset,
            size,
            sha256,
            directory: flags & 1 == 1,
            git_bundle: flags & 2 == 2,
        });
    }
    if !rest.is_empty() {
        return Err(Error::Failed("malformed snapshot".into()));
    }
    Ok(entries)
}

pub(crate) fn is_git_bundle(path: &str) -> bool {
    path == "git-bundles" || path.starts_with("git-bundles/")
}

pub(crate) fn likely_text(path: &str, size: u64) -> bool {
    !is_git_bundle(path) && !binary_extension(path) && size <= TEXT_LIMIT
}

pub(crate) fn find_ascii_ignore_case(hay: &str, needle: &str) -> Option<usize> {
    let hay = hay.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    let last = hay.len() - needle.len();
    for idx in 0..=last {
        let matched = hay[idx..idx + needle.len()]
            .iter()
            .zip(needle)
            .all(|(left, right)| left.eq_ignore_ascii_case(right));
        if matched {
            return Some(idx);
        }
    }
    None
}

fn binary_extension(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    matches!(
        lower.rsplit_once('.').map(|(_, ext)| ext),
        Some(
            "bin"
                | "bundle"
                | "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "webp"
                | "pdf"
                | "zip"
                | "gz"
                | "tgz"
                | "wasm"
                | "sqlite"
                | "db"
        )
    )
}

fn header_path(header: &[u8]) -> String {
    let name = clean_name(&header[0..100]);
    let prefix = clean_name(&header[345..500]);
    if prefix.is_empty() {
        name
    } else if name.is_empty() {
        prefix
    } else {
        format!("{prefix}/{name}")
    }
}

fn clean_name(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    let text = String::from_utf8_lossy(&bytes[..end]);
    text.trim_end_matches('\0')
        .trim_end_matches('/')
        .to_string()
}

fn octal(bytes: &[u8]) -> u64 {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0 || *byte == b' ')
        .unwrap_or(bytes.len());
    let text = std::str::from_utf8(&bytes[..end]).unwrap_or("");
    u64::from_str_radix(text.trim(), 8).unwrap_or(0)
}

fn copy4(bytes: &[u8]) -> Result<[u8; 4], Error> {
    bytes
        .try_into()
        .map_err(|_| Error::Failed("malformed snapshot".into()))
}

fn copy8(bytes: &[u8]) -> Result<[u8; 8], Error> {
    bytes
        .try_into()
        .map_err(|_| Error::Failed("malformed snapshot".into()))
}

fn u64_len(len: usize) -> u64 {
    u64::try_from(len).unwrap_or(u64::MAX)
}

fn usize_u64(len: u64) -> usize {
    usize::try_from(len).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexer_records_parent_path_and_offset() {
        let bytes = mini_ustar("../secret", b"nope");
        let mut indexer = TarIndexer::new();
        indexer.push(&bytes).expect("push");
        let entries = indexer.finish().expect("finish");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "../secret");
        assert_eq!(entries[0].size, 4);
        assert_eq!(entries[0].sha256, sha256(b"nope"));
        assert_eq!(entries[0].offset, 512);
    }

    fn sha256(bytes: &[u8]) -> [u8; 32] {
        Sha256::digest(bytes).into()
    }

    fn mini_ustar(name: &str, data: &[u8]) -> Vec<u8> {
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        octal_slot(&mut header[100..108], 0o644);
        octal_slot(&mut header[108..116], 0);
        octal_slot(&mut header[116..124], 0);
        octal_slot(
            &mut header[124..136],
            u64::try_from(data.len()).expect("size"),
        );
        octal_slot(&mut header[136..148], 0);
        header[148..156].fill(b' ');
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
        let checksum = format!("{sum:06o}\0 ");
        header[148..156].copy_from_slice(checksum.as_bytes());
        let mut out = header.to_vec();
        out.extend_from_slice(data);
        let padded = out.len().div_ceil(512) * 512;
        out.resize(padded, 0);
        out.extend_from_slice(&[0u8; 1024]);
        out
    }

    fn octal_slot(slot: &mut [u8], value: u64) {
        let text = format!("{:0width$o}\0", value, width = slot.len() - 1);
        slot.copy_from_slice(text.as_bytes());
    }
}
