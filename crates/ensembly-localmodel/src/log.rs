use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::SecondsFormat;
use serde::Serialize;

use crate::contract::{InputRef, ModelRef, Outcome, Task, Tier};
use crate::error::Error;

/// Who said yes to a cloud call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Approver {
    /// The per-task policy allowed it.
    Policy,
    /// A human approved this call.
    Human,
}

/// How a tier's turn ended.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Verdict {
    Decided,
    BelowThreshold,
    Abstained,
    Failed,
}

#[derive(Debug, Serialize)]
pub(crate) struct TierTried {
    pub(crate) tier: Tier,
    pub(crate) model_id: Option<String>,
    pub(crate) revision: Option<String>,
    pub(crate) host: Option<String>,
    pub(crate) confidence: Option<f64>,
    pub(crate) latency_ms: u64,
    pub(crate) verdict: Verdict,
}

#[derive(Debug, Serialize)]
pub(crate) struct CloudState {
    pub(crate) requested: bool,
    pub(crate) approved_by: Option<Approver>,
}

#[derive(Debug, Serialize)]
pub(crate) struct CallLine<'a> {
    pub(crate) call_id: &'a str,
    pub(crate) ts: String,
    pub(crate) task: Task,
    pub(crate) task_ver: u32,
    pub(crate) caller: &'a str,
    pub(crate) input_ref: &'a InputRef,
    pub(crate) tiers_tried: Vec<TierTried>,
    pub(crate) decided_by: Option<Tier>,
    pub(crate) outcome: Outcome,
    pub(crate) cloud: CloudState,
    pub(crate) thresholds_ver: u32,
    pub(crate) error: Option<&'static str>,
}

#[derive(Debug, Serialize)]
struct CloudResultLine<'a> {
    call_id: &'a str,
    ts: String,
    model_id: &'a str,
    revision: &'a str,
    cost_micro_usd: u64,
    approved_by: Approver,
}

#[derive(Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum Line<'a> {
    Call(CallLine<'a>),
    CloudResult(CloudResultLine<'a>),
}

pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Append-only call log, one JSON object per line.
///
/// The type has no way to read back, rewrite or delete a line: the file is only
/// ever opened in append mode.
#[derive(Debug)]
pub struct ProvenanceLog {
    path: PathBuf,
}

impl ProvenanceLog {
    /// Open the log at `path`, creating the file and its directory if absent.
    /// Existing lines are never touched.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Log`] if the directory or file cannot be created.
    pub fn open(path: &Path) -> Result<Self, Error> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Self {
            path: path.to_path_buf(),
        })
    }

    fn append(&self, line: &Line<'_>) -> Result<(), Error> {
        let mut text = serde_json::to_string(line)?;
        text.push('\n');
        let mut file = OpenOptions::new().append(true).open(&self.path)?;
        file.write_all(text.as_bytes())?;
        file.sync_data()?;
        Ok(())
    }

    pub(crate) fn append_call(&self, line: CallLine<'_>) -> Result<(), Error> {
        self.append(&Line::Call(line))
    }

    /// Append the result of a cloud call the caller made after a
    /// [`Outcome::CloudRequested`] answer. The original call line is not changed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Log`] if the line cannot be appended.
    pub fn record_cloud(
        &self,
        call_id: &str,
        model: &ModelRef,
        cost_micro_usd: u64,
        approved_by: Approver,
    ) -> Result<(), Error> {
        self.append(&Line::CloudResult(CloudResultLine {
            call_id,
            ts: now(),
            model_id: &model.id,
            revision: &model.revision,
            cost_micro_usd,
            approved_by,
        }))
    }
}
