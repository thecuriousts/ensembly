use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::codec::{is_lower_hex, sha256_hex};
use crate::error::Error;

#[derive(Debug, Clone)]
pub struct CommitView {
    pub sha: String,
    pub tree: String,
    pub parents: Vec<String>,
    pub message: Vec<u8>,
}

pub fn read_commit(repo: &Path, sha: &str) -> Result<CommitView, Error> {
    let full = rev_parse(repo, sha)?;
    let raw = git_stdout(repo, &["cat-file", "commit", &full])?;
    parse_commit(&full, &raw)
}

pub fn parse_commit(sha: &str, raw: &[u8]) -> Result<CommitView, Error> {
    let split = raw
        .windows(2)
        .position(|w| w == b"\n\n")
        .ok_or(Error::Git("malformed commit"))?;
    let header = std::str::from_utf8(&raw[..split]).map_err(|_| Error::Git("malformed commit"))?;
    let message = raw[split + 2..].to_vec();
    let mut tree = None;
    let mut parents = Vec::new();
    for line in header.lines() {
        if let Some(rest) = line.strip_prefix("tree ") {
            if !is_lower_hex(rest, 40) {
                return Err(Error::Git("malformed tree"));
            }
            tree = Some(rest.to_string());
        } else if let Some(rest) = line.strip_prefix("parent ") {
            if !is_lower_hex(rest, 40) {
                return Err(Error::Git("malformed parent"));
            }
            parents.push(rest.to_string());
        }
    }
    let tree = tree.ok_or(Error::Git("missing tree"))?;
    Ok(CommitView {
        sha: sha.to_string(),
        tree,
        parents,
        message,
    })
}

pub fn receipt_from_message(message: &[u8]) -> Result<String, Error> {
    let text = std::str::from_utf8(message).map_err(|_| Error::Git("malformed receipt trailer"))?;
    let mut found = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Provenance-Receipt: ") {
            if found.is_some() {
                return Err(Error::Git("malformed receipt trailer"));
            }
            let id = rest
                .strip_prefix("vowit:v1:")
                .ok_or(Error::Git("malformed receipt trailer"))?;
            if !is_lower_hex(id, 32) {
                return Err(Error::Git("malformed receipt trailer"));
            }
            found = Some(id.to_string());
        }
    }
    found.ok_or(Error::Git("missing receipt trailer"))
}

pub fn message_sha256(message: &[u8]) -> String {
    sha256_hex(message)
}

pub fn read_note(repo: &Path, sha: &str) -> Result<Option<Vec<u8>>, Error> {
    let output = Command::new("git")
        .current_dir(repo)
        .args(["notes", "--ref=vowit", "show", sha])
        .output()
        .map_err(|_| Error::Git("notes show failed"))?;
    if output.status.success() {
        Ok(Some(output.stdout))
    } else {
        Ok(None)
    }
}

pub fn attach_note(repo: &Path, sha: &str, note: &[u8]) -> Result<(), Error> {
    let mut child = Command::new("git")
        .current_dir(repo)
        .args(["notes", "--ref=vowit", "add", "-f", "-F", "-", sha])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|_| Error::Git("notes add failed"))?;
    {
        let mut stdin = child.stdin.take().ok_or(Error::Git("notes add failed"))?;
        stdin
            .write_all(note)
            .map_err(|_| Error::Io("write failed"))?;
    }
    let status = child.wait().map_err(|_| Error::Git("notes add failed"))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::Git("notes add failed"))
    }
}

fn rev_parse(repo: &Path, sha: &str) -> Result<String, Error> {
    let out = git_stdout(repo, &["rev-parse", sha])?;
    let text = String::from_utf8(out).map_err(|_| Error::Git("rev-parse"))?;
    let full = text.trim().to_string();
    if is_lower_hex(&full, 40) {
        Ok(full)
    } else {
        Err(Error::Git("rev-parse"))
    }
}

fn git_stdout(repo: &Path, args: &[&str]) -> Result<Vec<u8>, Error> {
    let output = Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .map_err(|_| Error::Git("git command failed"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(Error::Git("git command failed"))
    }
}
