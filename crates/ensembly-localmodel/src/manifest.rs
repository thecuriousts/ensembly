use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::contract::ModelRef;
use crate::refusal::Refusal;

/// A model file format the layer accepts without an exception.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Format {
    /// Safetensors.
    Safetensors,
    /// GGUF.
    Gguf,
    /// ONNX.
    Onnx,
    /// Any other format, allowed only with a recorded [`Audit`].
    AuditedException,
}

/// One scanner run recorded in an audit.
#[derive(Debug, Clone, Deserialize)]
pub struct Scanner {
    /// Scanner name.
    pub name: String,
    /// Scanner version.
    pub version: String,
    /// What it reported.
    pub result: String,
    /// What it skipped.
    pub skipped: String,
}

/// The audit a format exception must carry. Every field is required.
#[derive(Debug, Clone, Deserialize)]
pub struct Audit {
    /// The format actually seen.
    pub observed_format: String,
    /// Whether the file can hold or run code (pickle, custom ops, scripts).
    pub can_run_code: bool,
    /// Which loader runs it.
    pub loader: String,
    /// Who audited.
    pub audited_by: String,
    /// Audit date.
    pub date: String,
    /// Why the exception is allowed.
    pub reason: String,
    /// At least one scanner run.
    pub scanner: Vec<Scanner>,
}

impl Audit {
    fn is_complete(&self) -> bool {
        let text = [
            &self.observed_format,
            &self.loader,
            &self.audited_by,
            &self.date,
            &self.reason,
        ];
        text.iter().all(|t| !t.trim().is_empty())
            && !self.scanner.is_empty()
            && self.scanner.iter().all(|s| {
                [&s.name, &s.version, &s.result]
                    .iter()
                    .all(|t| !t.trim().is_empty())
            })
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawFile {
    path: String,
    size_bytes: u64,
    sha256: String,
    #[serde(default)]
    kind: FileKind,
}

/// What a manifest file holds. The default is `weights`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FileKind {
    /// Model weights: the header must fit the declared format.
    #[default]
    Weights,
    /// A support file such as a tokenizer or a config: UTF-8 JSON or plain text, never a
    /// pickle or a zip. The name is not checked; the content is.
    Text,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawModel {
    model_ref: String,
    repo: String,
    revision: String,
    format: String,
    #[serde(default)]
    format_exception: bool,
    #[serde(default)]
    file: Vec<RawFile>,
    audit: Option<Audit>,
    query_prefix: Option<String>,
}

/// One pinned file of a model.
#[derive(Debug, Clone)]
pub struct File {
    path: String,
    size_bytes: u64,
    sha256: String,
    kind: FileKind,
}

impl File {
    /// Path relative to the model directory.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Expected size in bytes.
    #[must_use]
    pub fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    /// Expected sha256, lowercase hex.
    #[must_use]
    pub fn sha256(&self) -> &str {
        &self.sha256
    }
}

/// A model row that passed every check: pinned revision, a sha256 for every file,
/// and a permitted format or an audited exception.
#[derive(Debug, Clone)]
pub struct Model {
    id: String,
    repo: String,
    revision: String,
    format: Format,
    files: Vec<File>,
    audit: Option<Audit>,
    query_prefix: Option<String>,
}

/// A full commit id: exactly 40 lowercase hex characters. Nothing else is a pin.
fn is_commit_id(revision: &str) -> bool {
    revision.len() == 40
        && revision
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Model {
    pub(crate) fn check(raw: RawModel) -> Result<Self, Refusal> {
        let model = raw.model_ref;
        let revision = raw.revision;
        if !is_commit_id(&revision) {
            return Err(Refusal::Revision { model });
        }
        if raw.file.is_empty() {
            return Err(Refusal::NoFiles { model });
        }
        let mut files = Vec::new();
        for f in raw.file {
            let relative = Path::new(&f.path)
                .components()
                .all(|c| matches!(c, Component::Normal(_)));
            if f.path.is_empty() || !relative {
                return Err(Refusal::FilePath {
                    model,
                    path: f.path,
                });
            }
            if f.sha256.len() != 64 || !f.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Refusal::Sha256 {
                    model,
                    path: f.path,
                });
            }
            files.push(File {
                path: f.path,
                size_bytes: f.size_bytes,
                sha256: f.sha256.to_ascii_lowercase(),
                kind: f.kind,
            });
        }
        let format = match raw.format.to_ascii_lowercase().as_str() {
            "safetensors" => Format::Safetensors,
            "gguf" => Format::Gguf,
            "onnx" => Format::Onnx,
            _ if raw.format_exception => Format::AuditedException,
            _ => {
                return Err(Refusal::Format {
                    model,
                    format: raw.format,
                })
            }
        };
        let audit = raw.audit.filter(Audit::is_complete);
        if format == Format::AuditedException && audit.is_none() {
            return Err(Refusal::ExceptionNeedsAudit { model });
        }
        Ok(Self {
            id: model,
            repo: raw.repo,
            revision,
            format,
            files,
            audit,
            query_prefix: raw.query_prefix,
        })
    }

    /// The manifest id, such as `box-minicpm5-2b`.
    #[must_use]
    pub fn model_ref(&self) -> &str {
        &self.id
    }

    /// The official repo.
    #[must_use]
    pub fn repo(&self) -> &str {
        &self.repo
    }

    /// The pinned revision.
    #[must_use]
    pub fn revision(&self) -> &str {
        &self.revision
    }

    /// The format.
    #[must_use]
    pub fn format(&self) -> Format {
        self.format
    }

    /// Every pinned file.
    #[must_use]
    pub fn files(&self) -> &[File] {
        &self.files
    }

    /// The instruction text an embedding model wants in front of a search query, never in
    /// front of a document. It lives in the manifest row, not in code.
    #[must_use]
    pub fn query_prefix(&self) -> Option<&str> {
        self.query_prefix.as_deref()
    }

    /// The recorded audit, present only for a format exception.
    #[must_use]
    pub fn audit(&self) -> Option<&Audit> {
        self.audit.as_ref()
    }

    /// The model exactly as pinned, as an answer names it.
    #[must_use]
    pub fn pinned(&self) -> ModelRef {
        ModelRef {
            id: self.id.clone(),
            revision: self.revision.clone(),
        }
    }

    /// Recompute each file's size and sha256 under `dir` and compare with the manifest,
    /// then check that every file starts like the declared format, whatever it is called: the GGUF magic,
    /// a safetensors length and JSON header, or an ONNX protobuf start. A pickle renamed
    /// `.gguf` fails here. An audited exception is not header-checked.
    ///
    /// # Errors
    ///
    /// Returns [`Refusal::Unreadable`] if a file cannot be read,
    /// [`Refusal::Changed`] if its size or sha256 differs, and
    /// [`Refusal::FormatMismatch`] if a file has the wrong header.
    pub fn verify(&self, dir: &Path) -> Result<(), Refusal> {
        for file in &self.files {
            let unreadable = |_: io::Error| Refusal::Unreadable {
                path: file.path.clone(),
            };
            let mut open = fs::File::open(dir.join(&file.path)).map_err(unreadable)?;
            let mut hasher = Sha256::new();
            let size = io::copy(&mut open, &mut hasher).map_err(unreadable)?;
            if size != file.size_bytes || format!("{:x}", hasher.finalize()) != file.sha256 {
                return Err(Refusal::Changed {
                    path: file.path.clone(),
                });
            }
            let fits = match file.kind {
                FileKind::Weights => header_matches(self.format, &dir.join(&file.path), size),
                FileKind::Text => is_plain_text(&dir.join(&file.path)),
            };
            if !fits {
                return Err(Refusal::FormatMismatch {
                    path: file.path.clone(),
                });
            }
        }
        Ok(())
    }
}

/// Is the file at `path` UTF-8 JSON or plain text, and not a pickle or a zip?
/// Pickle protocol 2 and later starts with 0x80 0x02..0x05; a zip starts with `PK`.
fn is_plain_text(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let pickle = bytes.first() == Some(&0x80) && matches!(bytes.get(1), Some(2..=5));
    let zip = bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"PK\x07\x08");
    !pickle && !zip && std::str::from_utf8(&bytes).is_ok() && !bytes.contains(&0)
}

/// Does the start of the file at `path` fit `format`? `size` is its length in bytes.
fn header_matches(format: Format, path: &Path, size: u64) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    match format {
        Format::AuditedException => true,
        Format::Gguf => {
            let mut head = [0u8; 8];
            file.read_exact(&mut head).is_ok()
                && head.starts_with(b"GGUF")
                && (1..=3).contains(&u32::from_le_bytes([head[4], head[5], head[6], head[7]]))
        }
        Format::Onnx => {
            // A protobuf message that opens with field 1 (ir_version) as a small varint.
            let mut head = [0u8; 2];
            file.read_exact(&mut head).is_ok() && head[0] == 0x08 && head[1] < 0x80
        }
        Format::Safetensors => {
            let mut len = [0u8; 8];
            if file.read_exact(&mut len).is_err() {
                return false;
            }
            let len = u64::from_le_bytes(len);
            if !(2..=MAX_SAFETENSORS_HEADER).contains(&len) || len > size.saturating_sub(8) {
                return false;
            }
            let Ok(len) = usize::try_from(len) else {
                return false;
            };
            let mut header = vec![0u8; len];
            file.read_exact(&mut header).is_ok()
                && serde_json::from_slice::<serde_json::Value>(&header).is_ok_and(|v| v.is_object())
        }
    }
}

/// The reference safetensors reader refuses headers over 100 MB.
const MAX_SAFETENSORS_HEADER: u64 = 100_000_000;
