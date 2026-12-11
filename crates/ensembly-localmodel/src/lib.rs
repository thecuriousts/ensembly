//! Local-model layer, slice L0: the call contract, the tier ladder and an
//! append-only provenance log.
//!
//! A call tries plain code first, then a local model, and only then asks for a
//! cloud call. The layer never makes the cloud call and never holds a key: at the
//! cloud rung it answers [`Outcome::CloudRequested`] and the caller records its own
//! result with [`ProvenanceLog::record_cloud`]. Every call appends one line of
//! ids and hashes, never text, to the log before any answer is returned.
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
pub use ladder::{Ladder, Thresholds};
pub use log::{Approver, ProvenanceLog};
