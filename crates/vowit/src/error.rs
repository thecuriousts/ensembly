use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    #[error("schema: {0}")]
    Schema(&'static str),
    #[error("redaction: {0}")]
    Redaction(&'static str),
    #[error("io: {0}")]
    Io(&'static str),
    #[error("crypto: {0}")]
    Crypto(&'static str),
    #[error("git: {0}")]
    Git(&'static str),
    #[error("cli: {0}")]
    Cli(&'static str),
}

impl Error {
    #[must_use]
    pub fn schema(rule: &'static str) -> Self {
        Self::Schema(rule)
    }
}
