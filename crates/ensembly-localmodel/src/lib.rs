//! Local-model layer, slice L0: the call contract, the tier ladder and an
//! append-only provenance log.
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
//! This crate is optional. `ensembly-kernel` pulls it in only with its
//! `localmodel` feature, which is off by default.

mod contract;
mod error;
mod ladder;
mod log;

pub use contract::{
    Answer, CloudPolicy, Effect, Escalation, Input, InputRef, ModelRef, Outcome, Request, Task,
    Tier, TierResult, TierRunner,
};
pub use error::Error;
pub use ladder::{Calibration, Ladder, Thresholds};
pub use log::{Approval, ProvenanceLog};
