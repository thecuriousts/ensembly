//! L0 contract tests. Every tier here is a fake: no model, no network.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use ensembly_localmodel::{
    Approval, Calibration, CloudPolicy, Effect, Error, ExistingResult, Input, InputRef, Ladder,
    ModelRef, Outcome, ProvenanceLog, Request, Task, Thresholds, Tier, TierResult, TierRunner,
};
use proptest::prelude::*;
use serde_json::{json, Value};

struct Fake {
    tier: Tier,
    model: Option<ModelRef>,
    host: Option<String>,
    result: TierResult,
    calls: Arc<AtomicUsize>,
}

impl Fake {
    fn boxed(tier: Tier, result: TierResult) -> (Box<dyn TierRunner>, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let model = (tier != Tier::Code).then(|| ModelRef {
            id: "box-minicpm5-2b".into(),
            revision: "8ad02b786ab81e33d465e1c80562640c55ab2877".into(),
        });
        let host = (tier != Tier::Code).then(|| "box".to_string());
        let fake = Fake {
            tier,
            model,
            host,
            result,
            calls: Arc::clone(&calls),
        };
        (Box::new(fake), calls)
    }
}

impl TierRunner for Fake {
    fn tier(&self) -> Tier {
        self.tier
    }
    fn model(&self) -> Option<&ModelRef> {
        self.model.as_ref()
    }
    fn host(&self) -> Option<&str> {
        self.host.as_deref()
    }
    fn run(&self, _request: &Request) -> TierResult {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.result.clone()
    }
}

fn answered(confidence: f64) -> TierResult {
    TierResult::Answered {
        value: json!({"company": "Acme"}),
        confidence,
    }
}

fn request(effect: Effect, cloud: CloudPolicy) -> Request {
    Request {
        task: Task::JobExtractFields,
        task_ver: 1,
        caller: "kanithanj".into(),
        input: Input::Text("plain post body".into()),
        input_ref: InputRef {
            kind: "link".into(),
            id: "post-42".into(),
            sha256: "ab".repeat(32),
        },
        effect,
        cloud,
    }
}

fn thresholds(calibration: Calibration) -> Thresholds {
    Thresholds::new(1, 0.85, 0.85, calibration).expect("valid thresholds")
}

fn log_path(dir: &Path) -> PathBuf {
    dir.join("localmodel").join("calls.jsonl")
}

fn ladder(dir: &Path, tiers: Vec<Box<dyn TierRunner>>) -> Ladder {
    ladder_with(dir, tiers, Calibration::Calibrated)
}

fn ladder_with(dir: &Path, tiers: Vec<Box<dyn TierRunner>>, calibration: Calibration) -> Ladder {
    let log = ProvenanceLog::open(&log_path(dir)).expect("open log");
    let mut ladder = Ladder::new(thresholds(calibration), log);
    for tier in tiers {
        ladder = ladder.with_tier(tier).expect("register tier");
    }
    ladder
}

fn lines(dir: &Path) -> Vec<Value> {
    fs::read_to_string(log_path(dir))
        .expect("read log")
        .lines()
        .map(|l| serde_json::from_str(l).expect("log line is json"))
        .collect()
}

#[test]
fn code_decides_and_no_model_is_called() {
    let dir = tempfile::tempdir().unwrap();
    let (code, code_calls) = Fake::boxed(Tier::Code, answered(1.0));
    let (light, light_calls) = Fake::boxed(Tier::LocalLight, answered(0.99));
    let ladder = ladder(dir.path(), vec![code, light]);

    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::KeepExisting))
        .unwrap();

    assert_eq!(answer.outcome, Outcome::Decided);
    assert_eq!(answer.tier, Some(Tier::Code));
    assert!(answer.model.is_none(), "code tier names no model");
    assert_eq!(code_calls.load(Ordering::SeqCst), 1);
    assert_eq!(light_calls.load(Ordering::SeqCst), 0, "no model was called");
    let log = lines(dir.path());
    assert_eq!(log.len(), 1);
    assert_eq!(log[0]["tiers_tried"].as_array().unwrap().len(), 1);
    assert_eq!(log[0]["tiers_tried"][0]["model_id"], Value::Null);
}

#[test]
fn code_below_full_confidence_is_no_decision() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _) = Fake::boxed(Tier::Code, answered(0.99));
    let (light, light_calls) = Fake::boxed(Tier::LocalLight, answered(0.9));
    let ladder = ladder(dir.path(), vec![code, light]);

    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::Never))
        .unwrap();

    assert_eq!(answer.tier, Some(Tier::LocalLight));
    assert_eq!(light_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn unsure_local_asks_and_waits() {
    let dir = tempfile::tempdir().unwrap();
    let (light, _) = Fake::boxed(Tier::LocalLight, answered(0.5));
    let ladder = ladder(dir.path(), vec![light]);

    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::AskEach))
        .unwrap();

    assert_eq!(answer.outcome, Outcome::AwaitingApproval);
    assert_ne!(answer.outcome, Outcome::CloudRequested);
    assert!(
        answer.value.is_none(),
        "an unsure answer is never passed on as a guess"
    );
    let esc = answer.escalation.expect("escalation recorded");
    assert_eq!(
        (esc.from_tier, esc.to_tier),
        (Tier::LocalLight, Tier::Cloud)
    );
    let log = lines(dir.path());
    assert_eq!(log[0]["outcome"], "awaiting_approval");
    assert_eq!(log[0]["cloud"]["approval"], "pending");
    assert_eq!(log[0]["cloud"]["requested"], false);
    assert_eq!(log[0]["call_id"], Value::String(answer.call_id));
}

#[test]
fn keep_existing_requests_cloud_as_the_existing_path() {
    let dir = tempfile::tempdir().unwrap();
    let (light, _) = Fake::boxed(Tier::LocalLight, answered(0.5));
    let ladder = ladder(dir.path(), vec![light]);

    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::KeepExisting))
        .unwrap();

    assert_eq!(answer.outcome, Outcome::CloudRequested);
    assert_eq!(answer.tier, Some(Tier::Cloud));
    let log = lines(dir.path());
    assert_eq!(log[0]["cloud"]["requested"], true);
    assert_eq!(log[0]["cloud"]["approved_by"], "existing_path");
    assert_eq!(log[0]["cloud"]["approval"], Value::Null);
}

#[test]
fn cloud_never_ends_in_needs_human() {
    let dir = tempfile::tempdir().unwrap();
    let (light, _) = Fake::boxed(Tier::LocalLight, answered(0.5));
    let ladder = ladder(dir.path(), vec![light]);

    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::Never))
        .unwrap();

    assert_eq!(answer.outcome, Outcome::NeedsHuman);
    assert_eq!(answer.tier, None);
    assert_eq!(lines(dir.path())[0]["cloud"]["requested"], false);
}

/// A call that ends awaiting approval, with its ladder.
fn awaiting(dir: &Path) -> (Ladder, String) {
    let (light, _) = Fake::boxed(Tier::LocalLight, TierResult::Abstain);
    let ladder = ladder(dir, vec![light]);
    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::AskEach))
        .expect("decide");
    assert_eq!(
        answer.outcome,
        Outcome::AwaitingApproval,
        "fixture must end awaiting approval"
    );
    (ladder, answer.call_id)
}

#[test]
fn yes_for_this_call_allows_cloud() {
    let dir = tempfile::tempdir().unwrap();
    let (ladder, call_id) = awaiting(dir.path());
    let before = fs::read(log_path(dir.path())).unwrap();

    ladder
        .log()
        .record_approval(&call_id, Approval::Yes)
        .unwrap();
    let outcome = ladder.log().cloud_after_approval(&call_id).unwrap();

    assert_eq!(outcome, Outcome::CloudRequested);
    assert!(fs::read(log_path(dir.path())).unwrap().starts_with(&before));
    let log = lines(dir.path());
    assert_eq!(log[1]["event"], "approval");
    assert_eq!(log[1]["approval_ref"], Value::String(call_id.clone()));
    assert_eq!(log[1]["approval"], "yes");
    assert_eq!(log[1]["approved_by"], "human");
    assert_eq!(log[2]["event"], "cloud_requested");
    assert_eq!(log[2]["call_id"], Value::String(call_id));
}

#[test]
fn no_or_no_answer_goes_to_human() {
    let dir = tempfile::tempdir().unwrap();
    let (ladder, no_call) = awaiting(dir.path());
    let silent_call = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::AskEach))
        .unwrap()
        .call_id;

    ladder
        .log()
        .record_approval(&no_call, Approval::No)
        .unwrap();

    assert_eq!(
        ladder.log().cloud_after_approval(&no_call).unwrap(),
        Outcome::NeedsHuman
    );
    assert_eq!(
        ladder.log().cloud_after_approval(&silent_call).unwrap(),
        Outcome::NeedsHuman,
        "no answer is not a yes"
    );
    assert!(lines(dir.path())
        .iter()
        .all(|l| l["event"] != "cloud_requested"));
}

#[test]
fn a_no_is_final_even_if_a_yes_follows() {
    let dir = tempfile::tempdir().unwrap();
    let (ladder, call_id) = awaiting(dir.path());

    ladder
        .log()
        .record_approval(&call_id, Approval::No)
        .unwrap();
    ladder
        .log()
        .record_approval(&call_id, Approval::Yes)
        .unwrap();

    assert_eq!(
        ladder.log().cloud_after_approval(&call_id).unwrap(),
        Outcome::NeedsHuman
    );
}

#[test]
fn yes_for_another_call_does_not_count() {
    let dir = tempfile::tempdir().unwrap();
    let (ladder, first) = awaiting(dir.path());
    let second = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::AskEach))
        .unwrap()
        .call_id;

    ladder.log().record_approval(&first, Approval::Yes).unwrap();

    assert_eq!(
        ladder.log().cloud_after_approval(&second).unwrap(),
        Outcome::NeedsHuman
    );
    assert_eq!(
        ladder.log().cloud_after_approval(&first).unwrap(),
        Outcome::CloudRequested
    );
}

#[test]
fn a_single_yes_does_not_carry_over_to_a_second_call_or_a_second_use() {
    let dir = tempfile::tempdir().unwrap();
    let (ladder, first) = awaiting(dir.path());
    ladder.log().record_approval(&first, Approval::Yes).unwrap();
    assert_eq!(
        ladder.log().cloud_after_approval(&first).unwrap(),
        Outcome::CloudRequested
    );

    let second = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::AskEach))
        .unwrap();

    assert_eq!(
        second.outcome,
        Outcome::AwaitingApproval,
        "the next call asks again"
    );
    assert_eq!(
        ladder.log().cloud_after_approval(&second.call_id).unwrap(),
        Outcome::NeedsHuman
    );
    assert_eq!(
        ladder.log().cloud_after_approval(&first).unwrap(),
        Outcome::NeedsHuman,
        "the same yes is not used twice"
    );
}

#[test]
fn approval_for_a_call_that_is_not_awaiting_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _) = Fake::boxed(Tier::Code, answered(1.0));
    let ladder = ladder(dir.path(), vec![code]);
    let decided = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::AskEach))
        .unwrap();

    assert!(matches!(
        ladder
            .log()
            .record_approval(&decided.call_id, Approval::Yes),
        Err(Error::NotAwaitingApproval)
    ));
    assert!(matches!(
        ladder.log().record_approval("no-such-call", Approval::Yes),
        Err(Error::NotAwaitingApproval)
    ));
    assert_eq!(lines(dir.path()).len(), 1, "nothing was appended");
}

#[test]
fn uncalibrated_thresholds_are_not_used() {
    let dir = tempfile::tempdir().unwrap();
    let (light, light_calls) = Fake::boxed(Tier::LocalLight, answered(0.99));
    let ladder = ladder_with(dir.path(), vec![light], Calibration::Uncalibrated);

    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::AskEach))
        .unwrap();

    assert_eq!(light_calls.load(Ordering::SeqCst), 1, "tier 1 still runs");
    assert_eq!(
        answer.outcome,
        Outcome::AwaitingApproval,
        "but it decides nothing"
    );
    assert!(answer.value.is_none());
    let log = lines(dir.path());
    assert_eq!(log[0]["tiers_tried"][0]["verdict"], "shadow");
    assert_eq!(log[0]["tiers_tried"][0]["confidence"], 0.99);
    assert_eq!(log[0]["thresholds_calibrated"], false);
    assert_eq!(log[0]["decided_by"], Value::Null);
}

#[test]
fn uncalibrated_thresholds_still_let_code_decide() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _) = Fake::boxed(Tier::Code, answered(1.0));
    let ladder = ladder_with(dir.path(), vec![code], Calibration::Uncalibrated);

    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::Never))
        .unwrap();

    assert_eq!(answer.outcome, Outcome::Decided);
    assert_eq!(answer.tier, Some(Tier::Code));
}

#[test]
fn irreversible_is_always_human() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _) = Fake::boxed(Tier::Code, answered(1.0));
    let ladder = ladder(dir.path(), vec![code]);

    let answer = ladder
        .decide(&request(Effect::Irreversible, CloudPolicy::KeepExisting))
        .unwrap();

    assert_eq!(answer.outcome, Outcome::NeedsHuman);
    assert!(answer.value.is_none());
    assert_eq!(lines(dir.path())[0]["outcome"], "needs_human");
}

#[test]
fn irreversible_never_asks_cloud_or_approval() {
    let dir = tempfile::tempdir().unwrap();
    let (light, _) = Fake::boxed(Tier::LocalLight, answered(0.1));
    let ladder = ladder(dir.path(), vec![light]);

    let answer = ladder
        .decide(&request(Effect::Irreversible, CloudPolicy::KeepExisting))
        .unwrap();

    assert_eq!(answer.outcome, Outcome::NeedsHuman);
    assert_eq!(lines(dir.path())[0]["cloud"]["requested"], false);
}

#[test]
fn failed_and_invalid_tiers_fall_through_with_an_error_code() {
    let dir = tempfile::tempdir().unwrap();
    let (light, _) = Fake::boxed(Tier::LocalLight, TierResult::Failed { code: "timeout" });
    let (heavy, _) = Fake::boxed(Tier::LocalHeavy, answered(f64::NAN));
    let ladder = ladder(dir.path(), vec![light, heavy]);

    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::Never))
        .unwrap();

    assert_eq!(answer.outcome, Outcome::NeedsHuman);
    let log = lines(dir.path());
    let tried = log[0]["tiers_tried"].as_array().unwrap();
    assert_eq!(tried.len(), 2);
    assert_eq!(tried[0]["verdict"], "failed");
    assert_eq!(
        tried[1]["verdict"], "failed",
        "a NaN confidence is a failure, not a pass"
    );
    assert_eq!(log[0]["error"], "bad_confidence");
}

#[test]
fn tiers_run_in_ladder_order_whatever_the_registration_order() {
    let dir = tempfile::tempdir().unwrap();
    let (heavy, _) = Fake::boxed(Tier::LocalHeavy, answered(0.95));
    let (code, _) = Fake::boxed(Tier::Code, TierResult::Abstain);
    let (light, _) = Fake::boxed(Tier::LocalLight, answered(0.2));
    let ladder = ladder(dir.path(), vec![heavy, code, light]);

    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::Never))
        .unwrap();

    assert_eq!(answer.tier, Some(Tier::LocalHeavy));
    let log = lines(dir.path());
    let order: Vec<&str> = log[0]["tiers_tried"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["tier"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["code", "local_light", "local_heavy"]);
}

#[test]
fn answer_names_the_deciding_tier_and_model() {
    let dir = tempfile::tempdir().unwrap();
    let (light, _) = Fake::boxed(Tier::LocalLight, answered(0.9));
    let ladder = ladder(dir.path(), vec![light]);

    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::Never))
        .unwrap();

    assert_eq!(answer.tier, Some(Tier::LocalLight));
    let model = answer.model.expect("model named");
    assert_eq!(
        (model.id.as_str(), model.revision.as_str()),
        (
            "box-minicpm5-2b",
            "8ad02b786ab81e33d465e1c80562640c55ab2877"
        )
    );
    let log = lines(dir.path());
    assert_eq!(log[0]["decided_by"], "local_light");
    assert_eq!(log[0]["tiers_tried"][0]["model_id"], "box-minicpm5-2b");
    assert_eq!(
        log[0]["tiers_tried"][0]["revision"],
        "8ad02b786ab81e33d465e1c80562640c55ab2877"
    );
    assert_eq!(log[0]["tiers_tried"][0]["host"], "box");
    assert_eq!(log[0]["thresholds_ver"], 1);
    assert_eq!(log[0]["thresholds_calibrated"], true);
}

#[test]
fn log_has_ids_not_text() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _) = Fake::boxed(Tier::Code, answered(1.0));
    let ladder = ladder(dir.path(), vec![code]);
    // Fixture contact details are assembled from parts so the fixture itself carries no literal.
    let phone = ["+46", "70", "123", "45", "67"].join(" ");
    let email = ["someone", "example.com"].join("@");
    let mut req = request(Effect::Reversible, CloudPolicy::Never);
    req.input = Input::Text(format!("Call {phone} or mail {email} about the role"));

    ladder.decide(&req).unwrap();

    let raw = fs::read_to_string(log_path(dir.path())).unwrap();
    for needle in [phone.as_str(), email.as_str(), "about the role", "Acme"] {
        assert!(
            !raw.contains(needle),
            "log must not contain input or answer text: {needle}"
        );
    }
    assert!(raw.contains("post-42"), "the input_ref id is logged");
}

#[test]
fn log_is_append_only() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _) = Fake::boxed(Tier::Code, answered(1.0));
    let ladder = ladder(dir.path(), vec![code]);
    let req = request(Effect::Reversible, CloudPolicy::Never);

    ladder.decide(&req).unwrap();
    let first = fs::read(log_path(dir.path())).unwrap();
    ladder.decide(&req).unwrap();
    let second = fs::read(log_path(dir.path())).unwrap();

    assert!(second.starts_with(&first), "earlier bytes are untouched");
    assert_eq!(lines(dir.path()).len(), 2);
}

#[test]
fn reopening_the_log_keeps_earlier_lines() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _) = Fake::boxed(Tier::Code, answered(1.0));
    ladder(dir.path(), vec![code])
        .decide(&request(Effect::Reversible, CloudPolicy::Never))
        .unwrap();
    let before = fs::read(log_path(dir.path())).unwrap();

    let _reopened = ProvenanceLog::open(&log_path(dir.path())).unwrap();

    assert_eq!(fs::read(log_path(dir.path())).unwrap(), before);
}

fn cloud_model() -> ModelRef {
    ModelRef {
        id: "cloud-fixture".into(),
        revision: "r1".into(),
    }
}

#[test]
fn record_cloud_appends_a_line_and_leaves_the_call_line_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (ladder, call_id) = awaiting(dir.path());
    ladder
        .log()
        .record_approval(&call_id, Approval::Yes)
        .unwrap();
    assert_eq!(
        ladder.log().cloud_after_approval(&call_id).unwrap(),
        Outcome::CloudRequested
    );
    let before = fs::read(log_path(dir.path())).unwrap();

    ladder
        .log()
        .record_cloud(&call_id, &cloud_model(), 1200)
        .unwrap();

    let after = fs::read(log_path(dir.path())).unwrap();
    assert!(after.starts_with(&before));
    let log = lines(dir.path());
    assert_eq!(log.len(), 4);
    assert_eq!(log[3]["event"], "cloud_result");
    assert_eq!(log[3]["call_id"], Value::String(call_id));
    assert_eq!(log[3]["cost_micro_usd"], 1200);
}

#[test]
fn record_cloud_refuses_a_call_without_a_usable_yes() {
    let dir = tempfile::tempdir().unwrap();
    let (ladder, asked) = awaiting(dir.path());
    let never = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::Never))
        .unwrap()
        .call_id;
    let denied = {
        let call = ladder
            .decide(&request(Effect::Reversible, CloudPolicy::AskEach))
            .unwrap()
            .call_id;
        ladder.log().record_approval(&call, Approval::No).unwrap();
        call
    };
    let yes_unused = {
        let call = ladder
            .decide(&request(Effect::Reversible, CloudPolicy::AskEach))
            .unwrap()
            .call_id;
        ladder.log().record_approval(&call, Approval::Yes).unwrap();
        call
    };
    let before = fs::read(log_path(dir.path())).unwrap();

    for call_id in [
        asked.as_str(),
        never.as_str(),
        denied.as_str(),
        yes_unused.as_str(),
        "no-such-call",
    ] {
        assert!(
            matches!(
                ladder.log().record_cloud(call_id, &cloud_model(), 1),
                Err(Error::NoApproval)
            ),
            "{call_id} has no yes that was handed out"
        );
    }
    assert_eq!(fs::read(log_path(dir.path())).unwrap(), before);
}

#[test]
fn a_cloud_result_is_recorded_once_per_yes() {
    let dir = tempfile::tempdir().unwrap();
    let (ladder, call_id) = awaiting(dir.path());
    ladder
        .log()
        .record_approval(&call_id, Approval::Yes)
        .unwrap();
    ladder.log().cloud_after_approval(&call_id).unwrap();
    ladder
        .log()
        .record_cloud(&call_id, &cloud_model(), 1)
        .unwrap();

    assert!(matches!(
        ladder.log().record_cloud(&call_id, &cloud_model(), 1),
        Err(Error::AlreadyRecorded)
    ));
    assert_eq!(lines(dir.path()).len(), 4);
}

#[test]
fn keep_existing_result_is_recorded_once_against_the_call() {
    let dir = tempfile::tempdir().unwrap();
    let (light, _) = Fake::boxed(Tier::LocalLight, answered(0.5));
    let ladder = ladder(dir.path(), vec![light]);
    let answer = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::KeepExisting))
        .unwrap();
    let before = fs::read(log_path(dir.path())).unwrap();

    ladder
        .log()
        .record_existing_path(&answer.call_id, ExistingResult::Served)
        .unwrap();

    assert!(fs::read(log_path(dir.path())).unwrap().starts_with(&before));
    let log = lines(dir.path());
    assert_eq!(log.len(), 2);
    assert_eq!(log[1]["event"], "existing_path_result");
    assert_eq!(log[1]["call_id"], Value::String(answer.call_id.clone()));
    assert_eq!(log[1]["tier"], "existing_path");
    assert_eq!(log[1]["outcome"], "served");
    assert!(
        matches!(
            ladder
                .log()
                .record_existing_path(&answer.call_id, ExistingResult::Failed),
            Err(Error::AlreadyRecorded)
        ),
        "one result per call"
    );
    assert_eq!(
        lines(dir.path()).len(),
        2,
        "the refused result appended nothing"
    );
}

#[test]
fn existing_path_result_needs_a_keep_existing_call() {
    let dir = tempfile::tempdir().unwrap();
    let (ladder, asked) = awaiting(dir.path());
    let never = ladder
        .decide(&request(Effect::Reversible, CloudPolicy::Never))
        .unwrap()
        .call_id;
    for call_id in [asked.as_str(), never.as_str(), "no-such-call"] {
        assert!(
            matches!(
                ladder
                    .log()
                    .record_existing_path(call_id, ExistingResult::Failed),
                Err(Error::NotExistingPath)
            ),
            "{call_id} is not an existing-path call"
        );
    }
    assert_eq!(lines(dir.path()).len(), 2, "nothing was appended");
}

#[test]
fn a_call_that_cannot_be_logged_returns_no_answer() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _) = Fake::boxed(Tier::Code, answered(1.0));
    let ladder = ladder(dir.path(), vec![code]);
    fs::remove_dir_all(dir.path().join("localmodel")).unwrap();

    let result = ladder.decide(&request(Effect::Reversible, CloudPolicy::Never));

    assert!(
        matches!(result, Err(Error::Log(_))),
        "no provenance, no answer"
    );
}

#[test]
fn bad_thresholds_are_refused() {
    for (light, heavy) in [(1.5, 0.5), (0.5, -0.1), (f64::NAN, 0.5)] {
        assert!(matches!(
            Thresholds::new(1, light, heavy, Calibration::Calibrated),
            Err(Error::Thresholds)
        ));
    }
}

#[test]
fn duplicate_and_cloud_tiers_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let log = ProvenanceLog::open(&log_path(dir.path())).unwrap();
    let (a, _) = Fake::boxed(Tier::LocalLight, TierResult::Abstain);
    let (b, _) = Fake::boxed(Tier::LocalLight, TierResult::Abstain);
    let (cloud, _) = Fake::boxed(Tier::Cloud, TierResult::Abstain);

    let ladder = Ladder::new(thresholds(Calibration::Calibrated), log)
        .with_tier(a)
        .unwrap();
    assert!(matches!(
        ladder.with_tier(b),
        Err(Error::DuplicateTier(Tier::LocalLight))
    ));
    let log = ProvenanceLog::open(&log_path(dir.path())).unwrap();
    assert!(matches!(
        Ladder::new(thresholds(Calibration::Calibrated), log).with_tier(cloud),
        Err(Error::CloudNotRunnable)
    ));
}

#[derive(Debug, Clone)]
enum Step {
    Call { cloud: u8 },
    Approve { yes: bool },
    UseApproval,
    Cloud,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (0u8..3).prop_map(|cloud| Step::Call { cloud }),
        any::<bool>().prop_map(|yes| Step::Approve { yes }),
        Just(Step::UseApproval),
        Just(Step::Cloud),
    ]
}

proptest! {
    /// Whatever mix of calls, approvals, grants and cloud records runs, the file
    /// only ever grows by appending, and every call adds exactly one line.
    #[test]
    fn log_only_grows_by_appending(steps in proptest::collection::vec(step(), 1..14)) {
        let dir = tempfile::tempdir().unwrap();
        let (light, _) = Fake::boxed(Tier::LocalLight, answered(0.5));
        let ladder = ladder(dir.path(), vec![light]);
        let model = ModelRef { id: "cloud-fixture".into(), revision: "r1".into() };
        let mut previous = Vec::new();
        let mut previous_lines = 0usize;
        let mut last_call = String::new();

        for step in steps {
            let is_call = matches!(step, Step::Call { .. });
            match step {
                Step::Call { cloud } => {
                    let policy = [CloudPolicy::AskEach, CloudPolicy::KeepExisting, CloudPolicy::Never][usize::from(cloud)];
                    last_call = ladder.decide(&request(Effect::Reversible, policy)).unwrap().call_id;
                }
                Step::Approve { yes } => {
                    let approval = if yes { Approval::Yes } else { Approval::No };
                    // Refused when the last call is not awaiting one: that appends nothing.
                    let _refused_or_appended = ladder.log().record_approval(&last_call, approval);
                }
                Step::UseApproval => {
                    ladder.log().cloud_after_approval(&last_call).unwrap();
                }
                Step::Cloud => {
                    let _refused_or_appended = ladder.log().record_cloud(&last_call, &model, 1);
                }
            }
            let now = fs::read(log_path(dir.path())).unwrap();
            prop_assert!(now.starts_with(&previous), "earlier bytes changed");
            let count = now.split(|b| *b == b'\n').count() - 1;
            if is_call {
                prop_assert_eq!(count, previous_lines + 1);
            }
            prop_assert!(count >= previous_lines, "a line disappeared");
            previous = now;
            previous_lines = count;
        }
    }
}
