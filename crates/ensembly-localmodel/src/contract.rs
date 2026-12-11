use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The closed, versioned list of tasks a caller may ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum Task {
    /// Pull fields out of a job post.
    #[serde(rename = "job.extract_fields")]
    JobExtractFields,
    /// Rank roles against a profile.
    #[serde(rename = "role.match")]
    RoleMatch,
    /// Read the text of a scanned letter.
    #[serde(rename = "letter.ocr")]
    LetterOcr,
}

/// How reversible the effect of the answer is. Same four values as Kanithanj's lane policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Effect {
    /// Can be undone.
    Reversible,
    /// Reaches an employer.
    ToEmployer,
    /// Advice only.
    Advisory,
    /// Cannot be undone: always goes to a human.
    Irreversible,
}

/// What happens when the tiers below the cloud rung cannot decide, set per task from config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CloudPolicy {
    /// Ask a human for a yes on each call. Without a yes the call ends with a human.
    AskEach,
    /// The task's existing cloud path stays as it is: the caller may use it, and the
    /// log records `existing_path`. No new yes is needed.
    KeepExisting,
    /// Never.
    Never,
}

/// Which rung of the ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Tier {
    /// A fixed rule, in process.
    Code,
    /// A small local model.
    LocalLight,
    /// A larger local model, only for tasks that opt in.
    LocalHeavy,
    /// The caller's own cloud adapter.
    Cloud,
}

/// The input itself. It has no `Serialize`, so it cannot reach the log by accident.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Input {
    /// Text, such as a post body.
    Text(String),
    /// A local file path.
    Path(PathBuf),
    /// Candidate ids.
    Ids(Vec<String>),
}

/// What is logged about the input: a link or id plus the hash of the input.
#[derive(Debug, Clone, Serialize)]
pub struct InputRef {
    /// What kind of reference, such as `link`.
    pub kind: String,
    /// The id or link. Never the text.
    pub id: String,
    /// Hex sha256 of the input.
    pub sha256: String,
}

/// A model exactly as pinned in the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelRef {
    /// Manifest id.
    pub id: String,
    /// Pinned revision.
    pub revision: String,
}

/// One call to the layer.
#[derive(Debug, Clone)]
pub struct Request {
    /// Which task.
    pub task: Task,
    /// Task contract version.
    pub task_ver: u32,
    /// Caller alias, never a hostname.
    pub caller: String,
    /// The input. Never logged.
    pub input: Input,
    /// What is logged instead of the input.
    pub input_ref: InputRef,
    /// Effect of the answer.
    pub effect: Effect,
    /// Cloud policy for this call.
    pub cloud: CloudPolicy,
}

/// What a tier returned.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum TierResult {
    /// An answer with a confidence between 0 and 1.
    Answered {
        /// The value.
        value: Value,
        /// Confidence between 0 and 1.
        confidence: f64,
    },
    /// The tier has no answer. This is valid; it is never turned into a guess.
    Abstain,
    /// The tier failed. `code` is a fixed code, never text.
    Failed {
        /// Short fixed error code.
        code: &'static str,
    },
}

/// One rung that can run in process: the code rule or a local model.
pub trait TierRunner {
    /// Which rung this is.
    fn tier(&self) -> Tier;
    /// The pinned model, if any. The code tier has none.
    fn model(&self) -> Option<&ModelRef>;
    /// Host alias the model runs on, if any.
    fn host(&self) -> Option<&str>;
    /// The model that served the last `run`. Defaults to [`TierRunner::model`]; a runner
    /// that can fall back to another host overrides it, so the answer names that host's model.
    fn served_model(&self) -> Option<ModelRef> {
        self.model().cloned()
    }
    /// The host alias that served the last `run`. Defaults to [`TierRunner::host`].
    fn served_host(&self) -> Option<String> {
        self.host().map(str::to_owned)
    }
    /// Run the tier on a request.
    fn run(&self, request: &Request) -> TierResult;
}

/// How a call ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Outcome {
    /// A tier decided.
    Decided,
    /// A human must decide.
    NeedsHuman,
    /// The cloud rung was reached under `AskEach`; a human yes for this `call_id` must
    /// be logged before any cloud call.
    AwaitingApproval,
    /// The caller may make one cloud call and must record it.
    CloudRequested,
}

/// A move up the ladder and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Escalation {
    /// The last tier tried.
    pub from_tier: Tier,
    /// The tier asked next.
    pub to_tier: Tier,
}

/// The layer's answer.
#[derive(Debug, Clone)]
pub struct Answer {
    /// Id of the log line for this call. Pass it to `record_cloud`.
    pub call_id: String,
    /// How the call ended.
    pub outcome: Outcome,
    /// The value. Absent means unknown, never a guess.
    pub value: Option<Value>,
    /// Confidence of the deciding tier, otherwise the best one seen.
    pub confidence: f64,
    /// The deciding tier; `Cloud` when a cloud call is requested; none when a human decides.
    pub tier: Option<Tier>,
    /// The model that answered, exactly as pinned.
    pub model: Option<ModelRef>,
    /// Set when the call moved up to the cloud rung.
    pub escalation: Option<Escalation>,
}
