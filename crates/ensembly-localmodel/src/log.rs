use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::SecondsFormat;
use serde::Serialize;
use serde_json::Value;

use crate::contract::{InputRef, ModelRef, Outcome, Task, Tier};
use crate::error::Error;

/// A human's answer to a pending cloud request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Approval {
    /// Yes, for this one `call_id`.
    Yes,
    /// No.
    No,
}

/// How the existing cloud path ended for a `KeepExisting` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ExistingResult {
    /// The existing path produced an answer.
    Served,
    /// The existing path failed.
    Failed,
}

/// Who or what allowed a cloud call.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Approver {
    Human,
    ExistingPath,
}

/// How a tier's turn ended.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Verdict {
    Decided,
    /// Answered at or above the threshold, but thresholds are not calibrated, so it decides nothing.
    Shadow,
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
    /// `"pending"` while a human yes is awaited; the yes or no is a later line.
    pub(crate) approval: Option<&'static str>,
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
    pub(crate) thresholds_calibrated: bool,
    pub(crate) error: Option<&'static str>,
}

#[derive(Debug, Serialize)]
struct ApprovalLine<'a> {
    approval_ref: &'a str,
    ts: String,
    approval: Approval,
    approved_by: Approver,
}

#[derive(Debug, Serialize)]
struct CloudRequestedLine<'a> {
    call_id: &'a str,
    ts: String,
}

#[derive(Debug, Serialize)]
struct ExistingPathLine<'a> {
    call_id: &'a str,
    ts: String,
    tier: &'static str,
    outcome: ExistingResult,
}

#[derive(Debug, Serialize)]
struct CloudResultLine<'a> {
    call_id: &'a str,
    ts: String,
    model_id: &'a str,
    revision: &'a str,
    cost_micro_usd: u64,
}

#[derive(Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum Line<'a> {
    Call(CallLine<'a>),
    Approval(ApprovalLine<'a>),
    CloudRequested(CloudRequestedLine<'a>),
    CloudResult(CloudResultLine<'a>),
    ExistingPathResult(ExistingPathLine<'a>),
}

pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Append-only call log, one JSON object per line.
///
/// The file is only ever opened in append mode, and no method rewrites or deletes a
/// line. A human's yes or no is a new line that names the call it answers.
#[derive(Debug)]
pub struct ProvenanceLog {
    path: PathBuf,
    lock_path: PathBuf,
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
        let mut lock_path = OsString::from(path);
        lock_path.push(".lock");
        Ok(Self {
            path: path.to_path_buf(),
            lock_path: PathBuf::from(lock_path),
        })
    }

    /// Run a check-then-append under an exclusive file lock, so two handles or two
    /// processes on the same log can never both act on one yes. The lock is released
    /// when the sidecar file is dropped, including on an error.
    fn exclusive<T>(&self, work: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
        let lock = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.lock_path)?;
        lock.lock()?;
        work()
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

    /// Every line, parsed, in file order.
    fn read(&self) -> Result<Vec<Value>, Error> {
        fs::read_to_string(&self.path)?
            .lines()
            .map(|l| serde_json::from_str(l).map_err(Error::from))
            .collect()
    }

    /// Append a human's yes or no for a call that is awaiting approval.
    /// The call line is not changed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotAwaitingApproval`] if `call_id` has no call line that
    /// ended in `awaiting_approval`, and [`Error::Log`] if the line cannot be appended.
    pub fn record_approval(&self, call_id: &str, approval: Approval) -> Result<(), Error> {
        self.exclusive(|| {
            let awaiting = self.read()?.iter().any(|v| {
                v["event"] == "call"
                    && v["call_id"] == call_id
                    && v["outcome"] == "awaiting_approval"
            });
            if !awaiting {
                return Err(Error::NotAwaitingApproval);
            }
            self.append(&Line::Approval(ApprovalLine {
                approval_ref: call_id,
                ts: now(),
                approval,
                approved_by: Approver::Human,
            }))
        })
    }

    /// May the caller make its cloud call for `call_id` now?
    ///
    /// Returns [`Outcome::CloudRequested`], and appends a `cloud_requested` line, only
    /// when a yes names this exact `call_id`, no `no` does, and the yes has not been
    /// used before. Anything else, including no answer yet, is [`Outcome::NeedsHuman`]
    /// and nothing is appended. A yes covers one call, once.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Log`] if the log cannot be read or appended.
    pub fn cloud_after_approval(&self, call_id: &str) -> Result<Outcome, Error> {
        self.exclusive(|| {
            let lines = self.read()?;
            let covered = usable_yes(&lines, call_id)
                && !lines
                    .iter()
                    .any(|v| v["event"] == "cloud_requested" && v["call_id"] == call_id);
            if !covered {
                return Ok(Outcome::NeedsHuman);
            }
            self.append(&Line::CloudRequested(CloudRequestedLine {
                call_id,
                ts: now(),
            }))?;
            Ok(Outcome::CloudRequested)
        })
    }

    /// Append how the existing cloud path ended for a `KeepExisting` call: a line keyed
    /// by `call_id` with `tier = "existing_path"`. One result per call.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotExistingPath`] unless `call_id` was handed to the existing
    /// path, [`Error::AlreadyRecorded`] if it already has a result, and [`Error::Log`]
    /// if the line cannot be appended.
    pub fn record_existing_path(
        &self,
        call_id: &str,
        outcome: ExistingResult,
    ) -> Result<(), Error> {
        self.exclusive(|| {
            let lines = self.read()?;
            let handed_over = lines.iter().any(|v| {
                v["event"] == "call"
                    && v["call_id"] == call_id
                    && v["cloud"]["approved_by"] == "existing_path"
            });
            if !handed_over {
                return Err(Error::NotExistingPath);
            }
            if has_line(&lines, "existing_path_result", call_id) {
                return Err(Error::AlreadyRecorded);
            }
            self.append(&Line::ExistingPathResult(ExistingPathLine {
                call_id,
                ts: now(),
                tier: "existing_path",
                outcome,
            }))
        })
    }

    /// Append the result of a cloud call the caller made after a
    /// [`Outcome::CloudRequested`] answer. The earlier lines are not changed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoApproval`] unless a yes covers `call_id` and
    /// [`Outcome::CloudRequested`] was given for it, [`Error::AlreadyRecorded`] if the
    /// call already has a cloud result, and [`Error::Log`] if the line cannot be appended.
    pub fn record_cloud(
        &self,
        call_id: &str,
        model: &ModelRef,
        cost_micro_usd: u64,
    ) -> Result<(), Error> {
        self.exclusive(|| {
            let lines = self.read()?;
            if !usable_yes(&lines, call_id) || !has_line(&lines, "cloud_requested", call_id) {
                return Err(Error::NoApproval);
            }
            if has_line(&lines, "cloud_result", call_id) {
                return Err(Error::AlreadyRecorded);
            }
            self.append(&Line::CloudResult(CloudResultLine {
                call_id,
                ts: now(),
                model_id: &model.id,
                revision: &model.revision,
                cost_micro_usd,
            }))
        })
    }
}

/// Is there a line of `event` for this call?
fn has_line(lines: &[Value], event: &str, call_id: &str) -> bool {
    let key = if event == "approval" {
        "approval_ref"
    } else {
        "call_id"
    };
    lines
        .iter()
        .any(|v| v["event"] == event && v[key] == call_id)
}

/// A yes names this call, and no `no` does.
fn usable_yes(lines: &[Value], call_id: &str) -> bool {
    let said = |word: &str| {
        lines.iter().any(|v| {
            v["event"] == "approval" && v["approval_ref"] == call_id && v["approval"] == word
        })
    };
    said("yes") && !said("no")
}
