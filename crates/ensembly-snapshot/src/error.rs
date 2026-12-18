use std::io;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("unlock denied")]
    UnlockDenied,
    #[error("{0}")]
    Failed(String),
    #[error("io: {0}")]
    Io(#[from] io::Error),
}
