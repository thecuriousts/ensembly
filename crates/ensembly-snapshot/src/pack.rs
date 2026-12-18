use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use ensembly_bundle::validate_manifest_relpath;
#[cfg(test)]
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::archive::Archive;
use crate::format::{Encryptor, SealReport, Sensitivity, DEFAULT_CHUNK_SIZE};
use crate::index::SearchHit;
use crate::Error;

#[cfg(test)]
const TEXT_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedEntry {
    pub path: String,
    pub size: u64,
    pub directory: bool,
}

pub struct Snapshot {
    files: Vec<MemFile>,
    checksums: Checksums,
}

struct MemFile {
    path: String,
    size: u64,
    sha256: [u8; 32],
    bytes: Option<Zeroizing<Vec<u8>>>,
    directory: bool,
    git_bundle: bool,
    text: bool,
}

struct Checksums {
    present: bool,
    ok: u64,
    mismatch: u64,
    missing: u64,
    malformed: u64,
    rows: Vec<SumRow>,
}

struct SumRow {
    path: String,
    status: &'static str,
}

pub fn seal_dir(
    input: &Path,
    output: &Path,
    unlock: &[u8],
    sensitivity: Sensitivity,
) -> Result<SealReport, Error> {
    let input = input.canonicalize()?;
    if !input.is_dir() {
        return Err(Error::Failed("input is not a directory".into()));
    }
    if output_is_inside(&input, output) {
        return Err(Error::Failed("output is inside the input directory".into()));
    }
    let paths = collect_paths(&input)?;
    let mut file = File::create(output)?;
    match seal_paths(&input, &paths, &mut file, unlock, sensitivity) {
        Ok(report) => {
            file.sync_all()?;
            Ok(report)
        }
        Err(err) => {
            drop(file);
            let _ = fs::remove_file(output);
            Err(err)
        }
    }
}

pub fn list(path: &Path, unlock: &[u8]) -> Result<Vec<ListedEntry>, Error> {
    let archive = Archive::open(path, unlock)?;
    Ok(archive
        .entries()
        .map(|entry| ListedEntry {
            path: entry.path.clone(),
            size: entry.size,
            directory: entry.directory,
        })
        .collect())
}

impl Snapshot {
    pub(crate) fn catalog_json(&self) -> String {
        let files: Vec<serde_json::Value> = self
            .files
            .iter()
            .map(|file| {
                serde_json::json!({
                    "path": file.path,
                    "size": file.size,
                    "sha256": hex::encode(file.sha256),
                    "directory": file.directory,
                    "git_bundle": file.git_bundle,
                    "text": file.text,
                })
            })
            .collect();
        let rows: Vec<serde_json::Value> = self
            .checksums
            .rows
            .iter()
            .map(|row| serde_json::json!({ "path": row.path, "status": row.status }))
            .collect();
        serde_json::json!({
            "files": files,
            "checksums": {
                "present": self.checksums.present,
                "ok": self.checksums.ok,
                "mismatch": self.checksums.mismatch,
                "missing": self.checksums.missing,
                "malformed": self.checksums.malformed,
                "rows": rows,
            }
        })
        .to_string()
    }

    pub(crate) fn file_bytes(&self, path: &str) -> Result<&[u8], Error> {
        validate_manifest_relpath(path).map_err(Error::Failed)?;
        let file = self
            .files
            .iter()
            .find(|item| item.path == path)
            .ok_or_else(|| Error::Failed("not found".into()))?;
        if file.git_bundle {
            return Err(Error::Failed("git bundle is listed only".into()));
        }
        if file.directory || !file.text {
            return Err(Error::Failed("not a text file".into()));
        }
        file.bytes
            .as_deref()
            .map(Vec::as_slice)
            .ok_or_else(|| Error::Failed("not a text file".into()))
    }

    pub(crate) fn search(&self, query: &str) -> Vec<SearchHit> {
        if query.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for file in &self.files {
            if !file.text {
                continue;
            }
            let Some(bytes) = file.bytes.as_deref() else {
                continue;
            };
            let Some(text) = std::str::from_utf8(bytes).ok() else {
                continue;
            };
            for (idx, line) in text.lines().enumerate() {
                let Some(at) = find_ascii_ignore_case(line, query) else {
                    continue;
                };
                let line_no = u64::try_from(idx).unwrap_or(u64::MAX).saturating_add(1);
                hits.push(SearchHit {
                    path: file.path.clone(),
                    line: line_no,
                    snippet: snippet(line, at, query.len()),
                });
                if hits.len() == 50 {
                    return hits;
                }
            }
        }
        hits
    }
}

impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Snapshot")
            .field("files", &self.files.len())
            .finish_non_exhaustive()
    }
}

fn seal_paths<W: Write>(
    root: &Path,
    paths: &[String],
    out: &mut W,
    unlock: &[u8],
    sensitivity: Sensitivity,
) -> Result<SealReport, Error> {
    let mut enc = Encryptor::create(out, unlock, DEFAULT_CHUNK_SIZE, sensitivity)?;
    {
        let mut builder = tar::Builder::new(&mut enc);
        for rel in paths {
            append_entry(&mut builder, root, rel)?;
        }
        builder.finish()?;
    }
    enc.finish()
}

fn append_entry<W: Write>(
    builder: &mut tar::Builder<W>,
    root: &Path,
    rel: &str,
) -> Result<(), Error> {
    let full = root.join(rel);
    let meta = fs::symlink_metadata(&full)?;
    if meta.file_type().is_symlink() {
        return Err(Error::Failed(format!("symlink refused: {rel}")));
    }
    let mut header = tar::Header::new_gnu();
    header.set_mtime(mtime_of(&meta));
    header.set_uid(0);
    header.set_gid(0);
    if meta.is_dir() {
        header.set_mode(0o755);
        header.set_entry_type(tar::EntryType::Directory);
        header.set_size(0);
        builder.append_data(&mut header, rel, io::empty())?;
    } else if meta.is_file() {
        header.set_mode(0o644);
        header.set_entry_type(tar::EntryType::Regular);
        header.set_size(meta.len());
        let mut file = File::open(&full)?;
        builder.append_data(&mut header, rel, &mut file)?;
    } else {
        return Err(Error::Failed(format!("unsupported file: {rel}")));
    }
    Ok(())
}

fn collect_paths(root: &Path) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries = fs::read_dir(&dir)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let file_type = entry.file_type()?;
            let rel = rel_unix(root, &entry.path())?;
            if file_type.is_symlink() {
                return Err(Error::Failed(format!("symlink refused: {rel}")));
            }
            if file_type.is_dir() {
                out.push(rel);
                stack.push(entry.path());
            } else if file_type.is_file() {
                out.push(rel);
            } else {
                return Err(Error::Failed(format!("unsupported file: {rel}")));
            }
        }
    }
    out.sort();
    Ok(out)
}

fn rel_unix(root: &Path, full: &Path) -> Result<String, Error> {
    let rel = full
        .strip_prefix(root)
        .map_err(|_| Error::Failed("path escapes the input directory".into()))?;
    let mut text = String::new();
    for component in rel.components() {
        match component {
            Component::Normal(part) => {
                if !text.is_empty() {
                    text.push('/');
                }
                let part = part
                    .to_str()
                    .ok_or_else(|| Error::Failed("path is not utf-8".into()))?;
                text.push_str(part);
            }
            _ => return Err(Error::Failed("unsupported path".into())),
        }
    }
    if text.is_empty() {
        return Err(Error::Failed("empty path".into()));
    }
    validate_manifest_relpath(&text).map_err(Error::Failed)?;
    Ok(text)
}

fn output_is_inside(input: &Path, output: &Path) -> bool {
    if let Ok(existing) = output.canonicalize() {
        return existing.starts_with(input);
    }
    let parent = match output.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    parent
        .canonicalize()
        .is_ok_and(|path| path.starts_with(input))
}

fn mtime_of(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|stamp| stamp.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
fn is_git_bundle(path: &str) -> bool {
    path == "git-bundles" || path.starts_with("git-bundles/")
}

#[cfg(test)]
fn is_text(path: &str, bytes: &[u8]) -> bool {
    if is_git_bundle(path) || binary_extension(path) {
        return false;
    }
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    len <= TEXT_LIMIT && !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok()
}

#[cfg(test)]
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

#[cfg(test)]
fn checksums_for(files: &[MemFile]) -> Checksums {
    let Some(sums) = files.iter().find(|file| file.path == "SHA256SUMS") else {
        return Checksums {
            present: false,
            ok: 0,
            mismatch: 0,
            missing: 0,
            malformed: 0,
            rows: Vec::new(),
        };
    };
    let Some(bytes) = sums.bytes.as_deref() else {
        return Checksums {
            present: true,
            ok: 0,
            mismatch: 0,
            missing: 0,
            malformed: 1,
            rows: Vec::new(),
        };
    };
    let text = String::from_utf8_lossy(bytes);
    let mut report = Checksums {
        present: true,
        ok: 0,
        mismatch: 0,
        missing: 0,
        malformed: 0,
        rows: Vec::new(),
    };
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((hex_text, path)) = split_sum_line(line) else {
            report.malformed += 1;
            report.rows.push(SumRow {
                path: trim_display(line),
                status: "malformed",
            });
            continue;
        };
        if validate_manifest_relpath(path).is_err() {
            report.malformed += 1;
            report.rows.push(SumRow {
                path: trim_display(path),
                status: "malformed",
            });
            continue;
        }
        let Some(file) = files
            .iter()
            .find(|item| item.path == path && !item.directory)
        else {
            report.missing += 1;
            report.rows.push(SumRow {
                path: path.to_string(),
                status: "missing",
            });
            continue;
        };
        let actual = hex::encode(file.sha256);
        if actual == hex_text {
            report.ok += 1;
            report.rows.push(SumRow {
                path: path.to_string(),
                status: "ok",
            });
        } else {
            report.mismatch += 1;
            report.rows.push(SumRow {
                path: path.to_string(),
                status: "mismatch",
            });
        }
    }
    report
}

#[cfg(test)]
fn split_sum_line(line: &str) -> Option<(String, &str)> {
    if line.len() < 66 || !line.as_bytes()[..64].iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let hex_text = line[..64].to_ascii_lowercase();
    let rest = &line[64..];
    let path = rest
        .strip_prefix(" *")
        .or_else(|| rest.strip_prefix("  "))
        .or_else(|| rest.strip_prefix(' '))?
        .trim();
    if path.is_empty() {
        None
    } else {
        Some((hex_text, path))
    }
}

#[cfg(test)]
fn trim_display(text: &str) -> String {
    let mut owned = text.chars().take(120).collect::<String>();
    if text.chars().count() > 120 {
        owned.push_str("...");
    }
    owned
}

fn find_ascii_ignore_case(hay: &str, needle: &str) -> Option<usize> {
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
    let start = floor_boundary(line, at.saturating_sub(60));
    let stop = ceil_boundary(line, end.saturating_add(60));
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

#[cfg(test)]
impl Snapshot {
    pub(crate) fn fixture(entries: &[(&str, &[u8])]) -> Self {
        let files = entries
            .iter()
            .map(|(path, bytes)| {
                validate_manifest_relpath(path).expect("fixture path");
                let digest = Sha256::digest(*bytes);
                MemFile {
                    path: (*path).to_string(),
                    size: u64::try_from(bytes.len()).unwrap_or(0),
                    sha256: digest.into(),
                    bytes: Some(Zeroizing::new(bytes.to_vec())),
                    directory: false,
                    git_bundle: is_git_bundle(path),
                    text: is_text(path, bytes),
                }
            })
            .collect::<Vec<_>>();
        let checksums = checksums_for(&files);
        Self { files, checksums }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_summary_counts_ok_and_mismatch() {
        let hello = b"hello\n";
        let hash = hex::encode(Sha256::digest(hello));
        let wrong = "ab".repeat(32);
        let sums = format!("{hash}  hello.txt\n{wrong}  other.txt\n");
        let snap = Snapshot::fixture(&[
            ("hello.txt", hello),
            ("other.txt", b"nope"),
            ("SHA256SUMS", sums.as_bytes()),
        ]);
        let json = snap.catalog_json();
        assert!(json.contains("\"ok\":1"), "{json}");
        assert!(json.contains("\"mismatch\":1"), "{json}");
    }

    #[test]
    fn search_finds_a_line() {
        let snap = Snapshot::fixture(&[("memory/facts.md", b"mac-mini holds the reader\n")]);
        let hits = snap.search("MAC-MINI");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "memory/facts.md");
        assert_eq!(hits[0].line, 1);
    }

    #[test]
    fn search_snippet_keeps_utf8_boundaries() {
        let start_line = format!("å{}hit—tail\n", "a".repeat(59));
        let stop_line = format!("hit{}—tail\n", "b".repeat(58));
        let swedish = "åäö hit — “quote”\n";
        let body = format!("{start_line}{stop_line}{swedish}");
        let snap = Snapshot::fixture(&[("pages/utf8.md", body.as_bytes())]);
        let hits = snap.search("hit");
        assert_eq!(hits.len(), 3, "{hits:?}");
        for hit in &hits {
            assert!(hit.snippet.contains("hit"), "{}", hit.snippet);
        }
    }
}
