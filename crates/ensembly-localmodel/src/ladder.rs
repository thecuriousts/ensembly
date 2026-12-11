use std::collections::BTreeMap;
use std::time::Instant;

use serde_json::Value;

use crate::contract::{
    Answer, CloudPolicy, Effect, Escalation, ModelRef, Outcome, Request, Tier, TierResult,
    TierRunner,
};
use crate::error::Error;
use crate::log::{now, Approver, CallLine, CloudState, ProvenanceLog, TierTried, Verdict};

/// Whether the thresholds have been calibrated on labelled data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Calibration {
    /// Calibrated: a local tier at or above its threshold decides.
    Calibrated,
    /// Starting values only: local tiers still run and are logged, but decide nothing.
    Uncalibrated,
}

/// Confidence a local tier must reach to decide. The code tier always needs 1.0.
#[derive(Debug, Clone, Copy)]
pub struct Thresholds {
    version: u32,
    local_light: f64,
    local_heavy: f64,
    calibration: Calibration,
}

impl Thresholds {
    /// Build thresholds. `version` is written into every log line.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Thresholds`] unless both values are numbers from 0 to 1.
    pub fn new(
        version: u32,
        local_light: f64,
        local_heavy: f64,
        calibration: Calibration,
    ) -> Result<Self, Error> {
        let ok = |v: f64| (0.0..=1.0).contains(&v);
        if ok(local_light) && ok(local_heavy) {
            Ok(Self {
                version,
                local_light,
                local_heavy,
                calibration,
            })
        } else {
            Err(Error::Thresholds)
        }
    }

    fn minimum(&self, tier: Tier) -> f64 {
        match tier {
            Tier::LocalLight => self.local_light,
            Tier::LocalHeavy => self.local_heavy,
            Tier::Code | Tier::Cloud => 1.0,
        }
    }

    /// Does an answer at `confidence` from `tier` decide the call, shadow, or fall short?
    fn judge(&self, tier: Tier, confidence: f64) -> Verdict {
        if confidence < self.minimum(tier) {
            Verdict::BelowThreshold
        } else if tier != Tier::Code && self.calibration == Calibration::Uncalibrated {
            Verdict::Shadow
        } else {
            Verdict::Decided
        }
    }
}

/// The tier ladder: code, then a local model, then a cloud request.
#[derive(Debug)]
pub struct Ladder {
    thresholds: Thresholds,
    log: ProvenanceLog,
    runners: BTreeMap<Tier, Box<dyn TierRunner>>,
}

impl std::fmt::Debug for dyn TierRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TierRunner({:?})", self.tier())
    }
}

impl Ladder {
    /// A ladder with no runners yet. With none, every call goes straight to the cloud rung or a human.
    #[must_use]
    pub fn new(thresholds: Thresholds, log: ProvenanceLog) -> Self {
        Self {
            thresholds,
            log,
            runners: BTreeMap::new(),
        }
    }

    /// Register the runner for one rung. Registration order does not matter;
    /// tiers always run in ladder order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CloudNotRunnable`] for the cloud tier and
    /// [`Error::DuplicateTier`] if the rung already has a runner.
    pub fn with_tier(mut self, runner: Box<dyn TierRunner>) -> Result<Self, Error> {
        let tier = runner.tier();
        if tier == Tier::Cloud {
            return Err(Error::CloudNotRunnable);
        }
        if self.runners.contains_key(&tier) {
            return Err(Error::DuplicateTier(tier));
        }
        self.runners.insert(tier, runner);
        Ok(self)
    }

    /// The provenance log, for `record_cloud`.
    #[must_use]
    pub fn log(&self) -> &ProvenanceLog {
        &self.log
    }

    /// Run the ladder and append one log line before returning.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Log`] if the line cannot be appended; there is then no answer.
    pub fn decide(&self, request: &Request) -> Result<Answer, Error> {
        let trial = self.run_tiers(request);
        let (answer, cloud) = settle(request, &trial);
        let decided_by = (answer.outcome == Outcome::Decided)
            .then_some(answer.tier)
            .flatten();
        self.log.append_call(CallLine {
            call_id: &answer.call_id,
            ts: now(),
            task: request.task,
            task_ver: request.task_ver,
            caller: &request.caller,
            input_ref: &request.input_ref,
            tiers_tried: trial.tried,
            decided_by,
            outcome: answer.outcome,
            cloud,
            thresholds_ver: self.thresholds.version,
            thresholds_calibrated: self.thresholds.calibration == Calibration::Calibrated,
            error: if decided_by.is_some() {
                None
            } else {
                trial.last_error
            },
        })?;
        Ok(answer)
    }

    fn run_tiers(&self, request: &Request) -> Trial {
        let mut trial = Trial::default();
        for (tier, runner) in &self.runners {
            let started = Instant::now();
            let result = match runner.run(request) {
                TierResult::Answered { confidence, .. } if !(0.0..=1.0).contains(&confidence) => {
                    TierResult::Failed {
                        code: "bad_confidence",
                    }
                }
                other => other,
            };
            let model = runner.served_model();
            let mut entry = TierTried {
                tier: *tier,
                model_id: model.as_ref().map(|m| m.id.clone()),
                revision: model.as_ref().map(|m| m.revision.clone()),
                host: runner.served_host(),
                confidence: None,
                latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                verdict: Verdict::Abstained,
            };
            match result {
                TierResult::Answered { value, confidence } => {
                    entry.confidence = Some(confidence);
                    trial.best = trial.best.max(confidence);
                    entry.verdict = self.thresholds.judge(*tier, confidence);
                    if matches!(entry.verdict, Verdict::Decided) {
                        trial.decision = Some(Decision {
                            tier: *tier,
                            value,
                            confidence,
                            model,
                        });
                    }
                }
                TierResult::Abstain => {}
                TierResult::Failed { code } => {
                    entry.verdict = Verdict::Failed;
                    trial.last_error = Some(code);
                }
            }
            trial.tried.push(entry);
            if trial.decision.is_some() {
                break;
            }
        }
        trial
    }
}

struct Decision {
    tier: Tier,
    value: Value,
    confidence: f64,
    model: Option<ModelRef>,
}

#[derive(Default)]
struct Trial {
    tried: Vec<TierTried>,
    decision: Option<Decision>,
    best: f64,
    last_error: Option<&'static str>,
}

/// Turn what the tiers did into the answer and the cloud part of the log line.
/// An irreversible effect always ends with a human, whatever the confidence,
/// and never reaches the cloud rung.
fn settle(request: &Request, trial: &Trial) -> (Answer, CloudState) {
    let mut answer = Answer {
        call_id: ulid::Ulid::new().to_string(),
        outcome: Outcome::NeedsHuman,
        value: None,
        confidence: trial.best,
        tier: None,
        model: None,
        escalation: None,
    };
    let mut cloud = CloudState {
        requested: false,
        approval: None,
        approved_by: None,
    };
    if request.effect == Effect::Irreversible {
        return (answer, cloud);
    }
    if let Some(d) = &trial.decision {
        answer.outcome = Outcome::Decided;
        answer.value = Some(d.value.clone());
        answer.confidence = d.confidence;
        answer.tier = Some(d.tier);
        answer.model.clone_from(&d.model);
        return (answer, cloud);
    }
    match request.cloud {
        CloudPolicy::Never => {}
        CloudPolicy::AskEach => {
            answer.outcome = Outcome::AwaitingApproval;
            cloud.approval = Some("pending");
        }
        CloudPolicy::KeepExisting => {
            answer.outcome = Outcome::CloudRequested;
            cloud.requested = true;
            cloud.approved_by = Some(Approver::ExistingPath);
        }
    }
    if answer.outcome != Outcome::NeedsHuman {
        answer.tier = Some(Tier::Cloud);
        answer.escalation = Some(Escalation {
            from_tier: trial.tried.last().map_or(Tier::Code, |t| t.tier),
            to_tier: Tier::Cloud,
        });
    }
    (answer, cloud)
}
