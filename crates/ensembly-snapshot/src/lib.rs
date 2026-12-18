//! Recovery snapshots sealed with X-Wing (ML-KEM-768 + X25519), HKDF-SHA256, and AES-256-GCM.
//!
//! The container is `ensembly-pqsnap-v1`. Sealing, verification, and listing stream a GNU tar
//! with bounded memory. The loopback reader keeps plaintext in RAM until lock, idle, or shutdown.

mod error;
mod format;
mod pack;
mod passphrase;
mod serve;

pub use error::Error;
pub use format::{
    seal_stream, verify, wrapped_seed, SealReport, VerifyReport, DEFAULT_CHUNK_SIZE, FORMAT,
    HEADER_LEN,
};
pub use pack::{list, read_snapshot, seal_dir, ListedEntry, Snapshot};
pub use passphrase::read_unlock;
pub use serve::{serve, RunningServer, ServeOpts};
