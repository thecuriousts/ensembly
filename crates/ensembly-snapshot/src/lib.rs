//! Recovery snapshots sealed with X-Wing (ML-KEM-768 + X25519), HKDF-SHA256, and AES-256-GCM.
//!
//! The container is `ensembly-pqsnap-v1`. Sealing, verification, and listing stream a GNU tar
//! with bounded memory. The loopback reader keeps plaintext in RAM until lock, idle, or shutdown.

mod archive;
mod error;
mod format;
mod index;
mod pack;
mod passphrase;
mod serve;
mod tui;

pub use archive::Archive;
pub use error::Error;
pub use format::{
    browser_refused, seal_stream, verify, wrapped_seed, SealReport, Sensitivity, VerifyReport,
    DEFAULT_CHUNK_SIZE, FORMAT, HEADER_LEN, SENSITIVITY_OFFSET,
};
pub use pack::{list, seal_dir, ListedEntry, Snapshot};
pub use passphrase::read_unlock;
pub use serve::{serve, serve_archive, RunningServer, ServeOpts};
pub use tui::TerminalReader;
