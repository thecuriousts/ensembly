//! Local-model layer: the call contract, the tier ladder, an append-only
//! provenance log (L0), and the registry and manifest that refuse anything not
//! local, not pinned or in the wrong format (L1).
//!
//! A call tries plain code first, then a local model, and only then reaches the
//! cloud rung. The layer never makes a cloud call and never holds a key. At the
//! cloud rung the task's [`CloudPolicy`] decides: `AskEach` answers
//! [`Outcome::AwaitingApproval`] and logs a pending line; a human's yes for that
//! one `call_id` is appended with [`ProvenanceLog::record_approval`], and only then
//! does [`ProvenanceLog::cloud_after_approval`] return [`Outcome::CloudRequested`], once.
//! Until thresholds are calibrated, local tiers still run and are logged but decide
//! nothing. Every call appends one line of ids and hashes, never text, before any
//! answer is returned.
//!
//! The registry accepts an endpoint only on `localhost`, `127.0.0.1` or `[::1]`;
//! a service on another host is reached through a port forward that lands on a
//! local port, and the registry stores that local end. A model needs a pinned
//! revision and a sha256 for every file, and a format of safetensors, GGUF or
//! ONNX unless it carries a recorded, hash-pinned audit.
//!
//! This crate is optional. `ensembly-kernel` pulls it in only with its
//! `localmodel` feature, which is off by default.

mod breaker;
mod client;
mod contract;
mod endpoint;
mod error;
mod http;
mod ladder;
mod log;
mod manifest;
mod pool;
mod refusal;
mod registry;

pub use client::{chat_json, embed, rerank, EmbedKind};
pub use contract::{
    Answer, CloudPolicy, Effect, Escalation, Input, InputRef, ModelRef, Outcome, Request, Task,
    Tier, TierResult, TierRunner,
};
pub use endpoint::Endpoint;
pub use error::Error;
pub use http::{post_json, HttpError};
pub use ladder::{Calibration, Ladder, Thresholds};
pub use log::{Approval, ExistingResult, ProvenanceLog};
pub use manifest::{Audit, File, FileKind, Format, Model, Scanner};
pub use pool::{Pool, Served};
pub use refusal::Refusal;
pub use registry::{Registry, Service};
