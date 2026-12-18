use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use zeroize::{Zeroize, Zeroizing};

use crate::archive::Archive;
use crate::index::likely_text;
use crate::Error;

const SECTIONS: [&str; 9] = [
    "Overview",
    "Pages",
    "Routines",
    "Memory",
    "Agents & Skills",
    "Docs & Data",
    "Git Bundles",
    "All Files",
    "Search",
];

pub struct TerminalReader {
    archive: Archive,
    view: Zeroizing<Vec<u8>>,
    cursor: usize,
    section: usize,
    query: String,
}

impl TerminalReader {
    pub fn open(path: &Path, unlock: &[u8]) -> Result<Self, Error> {
        Ok(Self {
            archive: Archive::open(path, unlock)?,
            view: Zeroizing::new(Vec::new()),
            cursor: 0,
            section: 0,
            query: String::new(),
        })
    }

    pub fn body_chunks(&self) -> u64 {
        self.archive.body_chunks()
    }

    pub fn body_chunks_decrypted(&self) -> u64 {
        self.archive.body_chunks_decrypted()
    }

    pub fn view_empty(&self) -> bool {
        self.view.is_empty()
    }

    pub fn preview(&mut self, path: &str) -> Result<(), Error> {
        self.clear_view();
        self.view = self.archive.read_entry(path)?;
        Ok(())
    }

    pub fn lock(&mut self) {
        self.clear_view();
        self.query.clear();
        self.archive.lock();
    }

    pub fn run(&mut self, shutdown: &AtomicBool) -> Result<(), Error> {
        let _raw = RawMode::enter();
        self.paint()?;
        let stdin = io::stdin();
        let mut stdin = stdin.lock();
        loop {
            if shutdown.load(Ordering::SeqCst) {
                self.lock();
                return Ok(());
            }
            let mut byte = [0u8; 1];
            match stdin.read(&mut byte) {
                Ok(0) => {
                    self.lock();
                    return Ok(());
                }
                Ok(_) => {
                    if byte[0] == b'/' {
                        self.query = read_line(&mut stdin)?;
                        self.section = 8;
                        self.cursor = 0;
                        self.clear_view();
                    } else if self.on_key(byte[0]) {
                        self.lock();
                        writeln!(io::stdout(), "locked").ok();
                        return Ok(());
                    }
                    self.paint()?;
                }
                Err(_) => {
                    self.lock();
                    return Ok(());
                }
            }
        }
    }

    fn on_key(&mut self, key: u8) -> bool {
        match key {
            b'q' | b'l' | 3 => true,
            b'j' => {
                self.cursor = self.cursor.saturating_add(1);
                false
            }
            b'k' => {
                self.cursor = self.cursor.saturating_sub(1);
                false
            }
            b'\n' | b'\r' => {
                if let Some(path) = self.selected() {
                    let _ = self.preview(&path);
                }
                false
            }
            27 => {
                self.clear_view();
                false
            }
            b'1'..=b'9' => {
                self.section = usize::from(key - b'1');
                self.cursor = 0;
                self.clear_view();
                false
            }
            _ => false,
        }
    }

    fn selected(&self) -> Option<String> {
        self.visible().into_iter().nth(self.cursor)
    }

    fn visible(&self) -> Vec<String> {
        self.archive
            .entries()
            .filter(|entry| section_match(self.section, &entry.path, entry.git_bundle, &self.query))
            .map(|entry| entry.path.clone())
            .collect()
    }

    fn clear_view(&mut self) {
        self.view.zeroize();
        self.view.clear();
    }

    fn paint(&mut self) -> Result<(), Error> {
        let mut out = io::stdout();
        let sensitivity = if self.archive.sensitivity().allows_browser() {
            "standard"
        } else {
            "sensitive"
        };
        let title = SECTIONS[self.section];
        writeln!(out, "ensembly-snapshot tui  {sensitivity}  {title}").map_err(Error::Io)?;
        if self.section == 0 {
            writeln!(out, "{}", self.archive.checksum_line()).map_err(Error::Io)?;
        }
        let rows = self.visible();
        if self.cursor >= rows.len() && !rows.is_empty() {
            self.cursor = rows.len() - 1;
        }
        for (idx, path) in rows.iter().enumerate().take(40) {
            let mark = if idx == self.cursor { '>' } else { ' ' };
            writeln!(out, "{mark} {path}").map_err(Error::Io)?;
        }
        if !self.view.is_empty() {
            let text = sanitize_preview(&String::from_utf8_lossy(&self.view));
            writeln!(out, "-----").map_err(Error::Io)?;
            writeln!(out, "{text}").map_err(Error::Io)?;
        }
        writeln!(
            out,
            "j/k move  enter preview  esc close  1-9 sections  / search  l lock  q quit"
        )
        .map_err(Error::Io)?;
        out.flush().map_err(Error::Io)?;
        Ok(())
    }
}

impl Drop for TerminalReader {
    fn drop(&mut self) {
        self.lock();
    }
}

fn section_match(section: usize, path: &str, git_bundle: bool, query: &str) -> bool {
    match section {
        0 => false,
        1 => path.starts_with("pages/"),
        2 => path.starts_with("routines/"),
        3 => path.starts_with("memory/"),
        4 => path.starts_with("agents/") || path.starts_with("skills/"),
        5 => {
            !git_bundle
                && !path.starts_with("pages/")
                && !path.starts_with("routines/")
                && !path.starts_with("memory/")
                && !path.starts_with("agents/")
                && !path.starts_with("skills/")
                && likely_text(path, 1)
        }
        6 => git_bundle,
        7 => true,
        _ => {
            !query.is_empty()
                && path
                    .to_ascii_lowercase()
                    .contains(&query.to_ascii_lowercase())
        }
    }
}

fn sanitize_preview(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(next) = chars.next() {
                        if next == '\u{7}' {
                            break;
                        }
                        if next == '\u{1b}' {
                            if chars.peek() == Some(&'\\') {
                                chars.next();
                            }
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
            continue;
        }
        if ch == '\n' || ch == '\t' || !ch.is_control() {
            out.push(ch);
        }
    }
    out
}

fn read_line(stdin: &mut impl Read) -> Result<String, Error> {
    let mut line = String::new();
    let mut byte = [0u8; 1];
    while line.len() < 200 {
        if stdin.read(&mut byte).map_err(Error::Io)? == 0 {
            break;
        }
        if byte[0] == b'\n' || byte[0] == b'\r' {
            break;
        }
        line.push(char::from(byte[0]));
    }
    Ok(line)
}

struct RawMode {
    active: bool,
    original: libc::termios,
}

impl RawMode {
    fn enter() -> Self {
        // SAFETY: isatty only inspects STDIN_FILENO and does not write memory.
        let tty = unsafe { libc::isatty(libc::STDIN_FILENO) };
        if tty == 0 {
            return Self {
                active: false,
                // SAFETY: termios is a C integer struct; a zeroed value is only stored, never read, on this path.
                original: unsafe { std::mem::zeroed() },
            };
        }
        // SAFETY: termios is a C integer struct; tcgetattr fills every field before any read.
        let mut original = unsafe { std::mem::zeroed() };
        // SAFETY: `original` is a writable termios and STDIN_FILENO is this process stdin.
        let got = unsafe { libc::tcgetattr(libc::STDIN_FILENO, &raw mut original) };
        if got != 0 {
            return Self {
                active: false,
                original,
            };
        }
        let mut raw = original;
        // SAFETY: `raw` was copied from a termios filled by tcgetattr.
        unsafe { libc::cfmakeraw(&raw mut raw) };
        // SAFETY: `raw` is initialized and STDIN_FILENO is this process stdin.
        let set = unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw const raw) };
        if set != 0 {
            return Self {
                active: false,
                original,
            };
        }
        Self {
            active: true,
            original,
        }
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        if self.active {
            // SAFETY: `self.original` was filled by tcgetattr before raw mode, and stdin is still open.
            unsafe {
                libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw const self.original);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sanitize_preview;

    #[test]
    fn preview_strips_ansi_and_control_bytes() {
        let raw = "ok\u{1b}[31mred\u{1b}[0m\u{7}\nåäö\t—";
        let clean = sanitize_preview(raw);
        assert_eq!(clean, "okred\nåäö\t—");
        assert!(!clean.contains('\u{1b}'));
        assert!(!clean.contains('\u{7}'));
    }
}
