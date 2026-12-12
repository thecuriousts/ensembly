use crate::contract::Tier;

/// Why the layer refused to build a ladder or could not finish a call.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A threshold was not a number between 0 and 1.
    #[error("thresholds must be numbers between 0 and 1")]
    Thresholds,
    /// Two runners were registered for the same tier.
    #[error("a runner is already registered for tier {0:?}")]
    DuplicateTier(Tier),
    /// The cloud rung is the caller's; the layer has no runner for it.
    #[error("the cloud tier is not runnable by the layer")]
    CloudNotRunnable,
    /// An approval named a call that is not awaiting one.
    #[error("no call with that id is awaiting approval")]
    NotAwaitingApproval,
    /// A cloud result was recorded for a call with no usable yes.
    #[error("no approval covers that call")]
    NoApproval,
    /// A result was recorded for a call that was not handed to the existing path.
    #[error("no call with that id was handed to the existing path")]
    NotExistingPath,
    /// The call already has a result.
    #[error("that call already has a recorded result")]
    AlreadyRecorded,
    /// No service for the capability is healthy and allowed to run.
    #[error("no_healthy_service")]
    NoHealthyService,
    /// The provenance log could not be opened or appended to. No answer is returned.
    #[error("provenance log: {0}")]
    Log(#[from] std::io::Error),
    /// A log line could not be serialised.
    #[error("provenance line: {0}")]
    Line(#[from] serde_json::Error),
}
