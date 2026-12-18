use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use aes_gcm::Aes256Gcm;
use ensembly_bundle::validate_manifest_relpath;
use zeroize::{Zeroize, Zeroizing};

use crate::format::{
    decapsulate, decrypt_chunk, map_read, parse_header, stream_cipher, ChunkRole, Sensitivity,
    HEADER_LEN, MAX_CHUNKS,
};
use crate::index::{
    decode_index, find_ascii_ignore_case, is_git_bundle, likely_text, DraftEntry, SearchHit,
    TEXT_LIMIT,
};
use crate::Error;

struct FrameLoc {
    seq: u64,
    flag: u8,
    ct_pos: u64,
    ct_len: u32,
    pt_len: u64,
    body_at: u64,
}

pub struct Archive {
    file: File,
    sensitivity: Sensitivity,
    chunk_size: usize,
    cipher: Option<Aes256Gcm>,
    prefix: [u8; 4],
    header_hash: [u8; 32],
    frames: Vec<FrameLoc>,
    entries: Vec<DraftEntry>,
    body_decrypts: u64,
    cached: Option<(usize, Zeroizing<Vec<u8>>)>,
}

impl Archive {
    pub fn open(path: &Path, unlock: &[u8]) -> Result<Self, Error> {
        let mut file = File::open(path)?;
        let mut header = [0u8; HEADER_LEN];
        file.read_exact(&mut header).map_err(map_read)?;
        let parsed = parse_header(&header)?;
        let seed = ensembly_kernel::unwrap_xwing_seed(&parsed.wrapped, unlock)?;
        let ss = decapsulate(&seed, &parsed.enc)?;
        let cipher = stream_cipher(&ss, &parsed.enc)?;
        let frames = scan_frames(&mut file, parsed.chunk_size)?;
        let mut archive = Self {
            file,
            sensitivity: parsed.sensitivity,
            chunk_size: usize::try_from(parsed.chunk_size).unwrap_or(usize::MAX),
            cipher: Some(cipher),
            prefix: parsed.prefix,
            header_hash: parsed.hash,
            frames,
            entries: Vec::new(),
            body_decrypts: 0,
            cached: None,
        };
        archive.entries = archive.load_index()?;
        archive.reject_unsafe_paths()?;
        Ok(archive)
    }

    pub fn sensitivity(&self) -> Sensitivity {
        self.sensitivity
    }

    pub fn body_chunks(&self) -> u64 {
        u64::try_from(self.frames.iter().filter(|frame| frame.flag == 0).count())
            .unwrap_or(u64::MAX)
    }

    pub fn body_chunks_decrypted(&self) -> u64 {
        self.body_decrypts
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = &DraftEntry> {
        self.entries.iter()
    }

    pub fn reject_unsafe_paths(&self) -> Result<(), Error> {
        for entry in &self.entries {
            validate_manifest_relpath(&entry.path).map_err(Error::Failed)?;
        }
        Ok(())
    }

    pub fn lock(&mut self) {
        self.entries.clear();
        self.frames.clear();
        if let Some((_, mut cached)) = self.cached.take() {
            cached.zeroize();
        }
        self.prefix.zeroize();
        self.header_hash.zeroize();
        self.cipher.take();
        self.sensitivity = Sensitivity::Sensitive;
    }

    pub fn read_entry(&mut self, path: &str) -> Result<Zeroizing<Vec<u8>>, Error> {
        validate_manifest_relpath(path).map_err(Error::Failed)?;
        let entry = self
            .entries
            .iter()
            .find(|item| item.path == path)
            .cloned()
            .ok_or_else(|| Error::Failed("not found".into()))?;
        if entry.git_bundle || is_git_bundle(path) {
            return Err(Error::Failed("git bundle is listed only".into()));
        }
        if entry.directory || !likely_text(path, entry.size) {
            return Err(Error::Failed("not a text file".into()));
        }
        let bytes = self.read_plain(entry.offset, entry.size)?;
        if bytes.contains(&0) || std::str::from_utf8(&bytes).is_err() {
            return Err(Error::Failed("not a text file".into()));
        }
        let actual = sha256(&bytes);
        if actual != entry.sha256 {
            return Err(Error::Failed("entry hash mismatch".into()));
        }
        Ok(bytes)
    }

    pub fn checksum_line(&mut self) -> String {
        let value = self.checksum_block();
        format!(
            "SHA256SUMS ok={} mismatch={} missing={} malformed={}",
            value["ok"], value["mismatch"], value["missing"], value["malformed"]
        )
    }

    pub fn catalog_json(&mut self) -> String {
        let sums = self.checksum_block();
        let files: Vec<serde_json::Value> = self
            .entries
            .iter()
            .map(|entry| {
                serde_json::json!({
                    "path": entry.path,
                    "size": entry.size,
                    "sha256": hex::encode(entry.sha256),
                    "directory": entry.directory,
                    "git_bundle": entry.git_bundle,
                    "text": likely_text(&entry.path, entry.size),
                })
            })
            .collect();
        serde_json::json!({
            "files": files,
            "checksums": sums,
        })
        .to_string()
    }

    pub(crate) fn search(&mut self, query: &str) -> Vec<SearchHit> {
        if query.is_empty() || query.chars().count() > 200 {
            return Vec::new();
        }
        let paths: Vec<String> = self
            .entries
            .iter()
            .filter(|entry| !entry.directory && likely_text(&entry.path, entry.size))
            .map(|entry| entry.path.clone())
            .collect();
        let mut hits = Vec::new();
        for path in paths {
            let Ok(mut bytes) = self.read_entry(&path) else {
                continue;
            };
            if let Ok(text) = std::str::from_utf8(&bytes) {
                for (idx, line) in text.lines().enumerate() {
                    let Some(at) = find_ascii_ignore_case(line, query) else {
                        continue;
                    };
                    hits.push(SearchHit {
                        path: path.clone(),
                        line: u64::try_from(idx).unwrap_or(u64::MAX).saturating_add(1),
                        snippet: snippet(line, at, query.len()),
                    });
                    if hits.len() == 50 {
                        bytes.zeroize();
                        return hits;
                    }
                }
            }
            bytes.zeroize();
        }
        hits
    }

    fn checksum_block(&mut self) -> serde_json::Value {
        let Some(entry) = self
            .entries
            .iter()
            .find(|item| item.path == "SHA256SUMS")
            .cloned()
        else {
            return serde_json::json!({
                "present": false, "ok": 0, "mismatch": 0, "missing": 0, "malformed": 0, "rows": []
            });
        };
        let Ok(bytes) = self.read_plain(entry.offset, entry.size) else {
            return serde_json::json!({
                "present": true, "ok": 0, "mismatch": 0, "missing": 0, "malformed": 1, "rows": []
            });
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut ok = 0u64;
        let mut mismatch = 0u64;
        let mut missing = 0u64;
        let mut malformed = 0u64;
        let mut rows = Vec::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((hex_text, path)) = split_sum_line(line) else {
                malformed += 1;
                continue;
            };
            if validate_manifest_relpath(path).is_err() {
                malformed += 1;
                continue;
            }
            let Some(found) = self
                .entries
                .iter()
                .find(|item| item.path == path && !item.directory)
            else {
                missing += 1;
                rows.push(serde_json::json!({"path": path, "status": "missing"}));
                continue;
            };
            if hex::encode(found.sha256) == hex_text {
                ok += 1;
                rows.push(serde_json::json!({"path": path, "status": "ok"}));
            } else {
                mismatch += 1;
                rows.push(serde_json::json!({"path": path, "status": "mismatch"}));
            }
        }
        serde_json::json!({
            "present": true,
            "ok": ok,
            "mismatch": mismatch,
            "missing": missing,
            "malformed": malformed,
            "rows": rows,
        })
    }

    fn load_index(&mut self) -> Result<Vec<DraftEntry>, Error> {
        let positions: Vec<usize> = self
            .frames
            .iter()
            .enumerate()
            .filter(|(_, frame)| frame.flag == 2)
            .map(|(idx, _)| idx)
            .collect();
        if positions.is_empty() {
            return Err(Error::Failed("truncated snapshot".into()));
        }
        let mut plain = Zeroizing::new(Vec::new());
        for idx in positions {
            let mut part = self.decrypt_frame(idx)?;
            plain.extend_from_slice(&part);
            part.zeroize();
        }
        let entries = decode_index(&plain)?;
        Ok(entries)
    }

    fn read_plain(&mut self, offset: u64, size: u64) -> Result<Zeroizing<Vec<u8>>, Error> {
        if size > TEXT_LIMIT {
            return Err(Error::Failed("file is too large to preview".into()));
        }
        let end = offset.saturating_add(size);
        let wide = usize::try_from(size).map_err(|_| Error::Failed("entry length".into()))?;
        let mut out = Zeroizing::new(vec![0u8; wide]);
        if size == 0 {
            return Ok(out);
        }
        let mut filled = 0usize;
        let indexes: Vec<usize> = self
            .frames
            .iter()
            .enumerate()
            .filter(|(_, frame)| frame.flag == 0)
            .map(|(idx, frame)| {
                let frame_end = frame.body_at.saturating_add(frame.pt_len);
                (idx, frame.body_at, frame_end)
            })
            .filter(|(_, start, frame_end)| *frame_end > offset && *start < end)
            .map(|(idx, _, _)| idx)
            .collect();
        for idx in indexes {
            let start = self.frames[idx].body_at;
            let frame_end = start.saturating_add(self.frames[idx].pt_len);
            self.ensure_frame(idx)?;
            let Some((_, plain)) = self.cached.as_ref() else {
                return Err(Error::Failed("entry bytes missing".into()));
            };
            let from = usize_u64(offset.saturating_sub(start).min(self.frames[idx].pt_len));
            let to = usize_u64(end.min(frame_end).saturating_sub(start));
            if from > to || to > plain.len() {
                return Err(Error::Failed("entry bytes missing".into()));
            }
            let slice_len = to - from;
            if filled.saturating_add(slice_len) > out.len() {
                return Err(Error::Failed("entry bytes missing".into()));
            }
            out[filled..filled + slice_len].copy_from_slice(&plain[from..to]);
            filled += slice_len;
        }
        if u64::try_from(filled).unwrap_or(u64::MAX) != size {
            return Err(Error::Failed("entry bytes missing".into()));
        }
        Ok(out)
    }

    fn ensure_frame(&mut self, idx: usize) -> Result<(), Error> {
        if self.cached.as_ref().is_some_and(|(have, _)| *have == idx) {
            return Ok(());
        }
        if let Some((_, mut cached)) = self.cached.take() {
            cached.zeroize();
        }
        let plain = self.decrypt_frame(idx)?;
        self.cached = Some((idx, plain));
        Ok(())
    }

    fn decrypt_frame(&mut self, idx: usize) -> Result<Zeroizing<Vec<u8>>, Error> {
        let frame = &self.frames[idx];
        let flag = frame.flag;
        let seq = frame.seq;
        let ct_pos = frame.ct_pos;
        let ct_len = usize::try_from(frame.ct_len).unwrap_or(usize::MAX);
        let cipher = self
            .cipher
            .as_ref()
            .ok_or_else(|| Error::Failed("reader is locked".into()))?;
        if ct_len > self.chunk_size.saturating_add(16) {
            return Err(Error::Failed("chunk length".into()));
        }
        self.file.seek(SeekFrom::Start(ct_pos))?;
        let mut ct = Zeroizing::new(vec![0u8; ct_len]);
        self.file.read_exact(&mut ct)?;
        let plain = decrypt_chunk(
            cipher,
            &self.prefix,
            &self.header_hash,
            self.sensitivity.as_byte(),
            seq,
            flag,
            &ct,
        )?;
        ct.zeroize();
        if flag == 0 {
            self.body_decrypts = self.body_decrypts.saturating_add(1);
        }
        Ok(plain)
    }
}

impl Drop for Archive {
    fn drop(&mut self) {
        self.lock();
    }
}

fn scan_frames(file: &mut File, chunk_size: u32) -> Result<Vec<FrameLoc>, Error> {
    let file_len = file.metadata()?.len();
    file.seek(SeekFrom::Start(u64::try_from(HEADER_LEN).unwrap_or(0)))?;
    let mut frames = Vec::new();
    let mut seq = 0u64;
    let mut body_at = 0u64;
    let max_ct = u64::from(chunk_size).saturating_add(16);
    loop {
        if seq >= MAX_CHUNKS {
            return Err(Error::Failed("too many chunks".into()));
        }
        let mut hdr = [0u8; 5];
        match file.read(&mut hdr)? {
            0 if frames.is_empty() => return Err(Error::Failed("truncated snapshot".into())),
            0 => return Err(Error::Failed("truncated snapshot".into())),
            5 => {}
            n => {
                file.read_exact(&mut hdr[n..])?;
            }
        }
        let role = ChunkRole::parse(hdr[0])?;
        let flag = role.flag();
        let ct_len = u32::from_be_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]);
        if u64::from(ct_len) < 16 || u64::from(ct_len) > max_ct {
            return Err(Error::Failed("chunk length".into()));
        }
        let ct_pos = file.stream_position()?;
        let end = ct_pos
            .checked_add(u64::from(ct_len))
            .ok_or_else(|| Error::Failed("chunk length".into()))?;
        if end > file_len {
            return Err(Error::Failed("truncated snapshot".into()));
        }
        let pt_len = u64::from(ct_len) - 16;
        let body_mark = if role == ChunkRole::Body { body_at } else { 0 };
        if role == ChunkRole::Body {
            body_at = body_at.saturating_add(pt_len);
        }
        frames.push(FrameLoc {
            seq,
            flag,
            ct_pos,
            ct_len,
            pt_len,
            body_at: body_mark,
        });
        file.seek(SeekFrom::Start(end))?;
        seq = seq.saturating_add(1);
        if role == ChunkRole::Final {
            let mut extra = [0u8; 1];
            if file.read(&mut extra)? != 0 {
                return Err(Error::Failed("trailing bytes after final chunk".into()));
            }
            break;
        }
    }
    if frames.iter().all(|frame| frame.flag != 2) {
        return Err(Error::Failed("truncated snapshot".into()));
    }
    Ok(frames)
}

fn split_sum_line(line: &str) -> Option<(String, &str)> {
    if line.len() < 66 || !line.as_bytes()[..64].iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let hex_text = line[..64].to_ascii_lowercase();
    let rest = &line[64..];
    let path = rest
        .strip_prefix(" *")
        .or_else(|| rest.strip_prefix("  "))
        .or_else(|| rest.strip_prefix(' '))
        .unwrap_or("")
        .trim();
    if path.is_empty() {
        None
    } else {
        Some((hex_text, path))
    }
}

fn floor_boundary(line: &str, mut at: usize) -> usize {
    at = at.min(line.len());
    while at > 0 && !line.is_char_boundary(at) {
        at -= 1;
    }
    at
}

fn ceil_boundary(line: &str, mut at: usize) -> usize {
    at = at.min(line.len());
    while at < line.len() && !line.is_char_boundary(at) {
        at += 1;
    }
    at
}

fn snippet(line: &str, at: usize, needle_len: usize) -> String {
    let end = at.saturating_add(needle_len).min(line.len());
    let start = floor_boundary(line, at.saturating_sub(24));
    let stop = ceil_boundary(line, end.saturating_add(24));
    let mut out = String::new();
    if start > 0 {
        out.push_str("...");
    }
    out.push_str(&line[start..stop]);
    if stop < line.len() {
        out.push_str("...");
    }
    out
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn usize_u64(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn snippet_keeps_utf8_boundaries_at_the_window_edges() {
        let start_line = format!("å{}hit—tail", "a".repeat(23));
        let at = start_line.find("hit").expect("hit");
        assert!(!start_line.is_char_boundary(at.saturating_sub(24)));
        let start_snip = snippet(&start_line, at, 3);
        assert!(start_snip.contains("hit"), "{start_snip}");

        let stop_line = format!("hit{}—tail", "b".repeat(22));
        let stop_snip = snippet(&stop_line, 0, 3);
        assert!(stop_snip.contains("hit"), "{stop_snip}");
        assert!(
            stop_snip.contains('—') || stop_snip.ends_with("..."),
            "{stop_snip}"
        );

        let swedish = format!("{}åäö hit — “quote”", "x".repeat(20));
        let at = swedish.find("hit").expect("hit");
        let text = snippet(&swedish, at, 3);
        assert!(text.contains("hit"), "{text}");
        assert!(text.is_char_boundary(0));
    }

    fn scan_file(frames: &[(u8, u32, usize)]) -> (tempfile::NamedTempFile, File) {
        let mut temp = tempfile::NamedTempFile::new().expect("temp");
        temp.write_all(&[0u8; HEADER_LEN]).expect("header");
        for (flag, ct_len, payload) in frames {
            temp.write_all(&[*flag]).expect("flag");
            temp.write_all(&ct_len.to_be_bytes()).expect("len");
            temp.write_all(&vec![0u8; *payload]).expect("payload");
        }
        temp.flush().expect("flush");
        let file = File::open(temp.path()).expect("open");
        (temp, file)
    }

    #[test]
    fn scan_rejects_more_than_max_chunks() {
        let mut frames = Vec::new();
        for _ in 0..crate::format::MAX_CHUNKS {
            frames.push((2u8, 16u32, 16usize));
        }
        frames.push((1u8, 16u32, 16usize));
        let (_temp, mut file) = scan_file(&frames);
        let err = match scan_frames(&mut file, 64 * 1024) {
            Ok(_) => panic!("scan accepted more than MAX_CHUNKS frames"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("too many"), "{err}");
    }

    #[test]
    fn scan_rejects_an_unknown_flag() {
        let frames = [(3u8, 16u32, 16usize), (2, 16, 16), (1, 16, 16)];
        let (_temp, mut file) = scan_file(&frames);
        let err = match scan_frames(&mut file, 64 * 1024) {
            Ok(_) => panic!("scan accepted flag 3"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("flag"), "{err}");

        let frames = [(255u8, 16u32, 16usize), (2, 16, 16), (1, 16, 16)];
        let (_temp, mut file) = scan_file(&frames);
        let err = match scan_frames(&mut file, 64 * 1024) {
            Ok(_) => panic!("scan accepted flag 255"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("flag"), "{err}");
    }

    #[test]
    fn scan_rejects_a_frame_that_runs_past_eof() {
        let frames = [(2u8, 16u32, 16usize), (0, 40, 8)];
        let (_temp, mut file) = scan_file(&frames);
        let err = match scan_frames(&mut file, 64 * 1024) {
            Ok(_) => panic!("scan accepted a frame past eof"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("truncated"), "{err}");
    }
}
