//! One yes covers one call once, even when many handles or processes race for it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use ensembly_localmodel::{
    Approval, Calibration, CloudPolicy, Effect, Input, InputRef, Ladder, Outcome, ProvenanceLog,
    Request, Task, Thresholds,
};
use serde_json::Value;

const ENV_LOG: &str = "LOCALMODEL_TEST_LOG";
const ENV_CALLS: &str = "LOCALMODEL_TEST_CALLS";
const ENV_DIR: &str = "LOCALMODEL_TEST_DIR";
const ENV_ME: &str = "LOCALMODEL_TEST_ME";
const ROUNDS: usize = 30;
const CHILDREN: usize = 8;

fn log_path(dir: &Path) -> PathBuf {
    dir.join("localmodel").join("calls.jsonl")
}

fn request() -> Request {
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
        effect: Effect::Reversible,
        cloud: CloudPolicy::AskEach,
    }
}

/// A call that is awaiting approval and already has a yes.
fn approved_call(dir: &Path) -> String {
    let log = ProvenanceLog::open(&log_path(dir)).expect("open log");
    let thresholds = Thresholds::new(1, 0.85, 0.85, Calibration::Calibrated).expect("thresholds");
    let ladder = Ladder::new(thresholds, log);
    let answer = ladder.decide(&request()).expect("decide");
    assert_eq!(
        answer.outcome,
        Outcome::AwaitingApproval,
        "fixture must end awaiting approval"
    );
    ladder
        .log()
        .record_approval(&answer.call_id, Approval::Yes)
        .expect("yes");
    answer.call_id
}

fn lines_of(dir: &Path, event: &str) -> usize {
    fs::read_to_string(log_path(dir))
        .expect("read log")
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).expect("json"))
        .filter(|v| v["event"] == event)
        .count()
}

#[test]
fn many_handles_racing_for_one_yes_get_it_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let call_id = approved_call(dir.path());
    let racers = 16;
    let start = Arc::new(Barrier::new(racers));

    let handles: Vec<_> = (0..racers)
        .map(|_| {
            let (path, call, start) = (log_path(dir.path()), call_id.clone(), Arc::clone(&start));
            thread::spawn(move || {
                let log = ProvenanceLog::open(&path).expect("own handle");
                start.wait();
                log.cloud_after_approval(&call).expect("call")
            })
        })
        .collect();
    let granted = handles
        .into_iter()
        .map(|h| h.join().expect("thread"))
        .filter(|o| *o == Outcome::CloudRequested)
        .count();

    assert_eq!(granted, 1, "exactly one racer gets the yes");
    assert_eq!(lines_of(dir.path(), "cloud_requested"), 1);
}

/// Runs only as a child of the test below; with no environment it does nothing.
///
/// Each round, the child says it is ready, spins until the parent signals, then races
/// for that round's yes and records what it got.
#[test]
fn child_races_for_the_yes() {
    let (Ok(log), Ok(calls), Ok(dir), Ok(me)) = (
        std::env::var(ENV_LOG),
        std::env::var(ENV_CALLS),
        std::env::var(ENV_DIR),
        std::env::var(ENV_ME),
    ) else {
        return;
    };
    let dir = PathBuf::from(dir);
    let log = ProvenanceLog::open(Path::new(&log)).expect("open");
    let mut results = Vec::new();
    for (round, call) in calls.split(',').enumerate() {
        fs::write(dir.join(format!("ready-{round}-{me}")), "").expect("ready");
        let go = dir.join(format!("go-{round}"));
        while !go.exists() {
            std::hint::spin_loop();
        }
        let outcome = log.cloud_after_approval(call).expect("call");
        results.push(format!("{outcome:?}"));
    }
    fs::write(dir.join(format!("child-{me}.out")), results.join("\n")).expect("write result");
}

#[test]
fn separate_processes_racing_for_one_yes_get_it_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let calls: Vec<String> = (0..ROUNDS).map(|_| approved_call(dir.path())).collect();
    let exe = std::env::current_exe().expect("test binary");

    let children: Vec<_> = (0..CHILDREN)
        .map(|n| {
            Command::new(&exe)
                .args(["--exact", "child_races_for_the_yes", "--test-threads=1"])
                .env(ENV_LOG, log_path(dir.path()))
                .env(ENV_CALLS, calls.join(","))
                .env(ENV_DIR, dir.path())
                .env(ENV_ME, n.to_string())
                .spawn()
                .expect("spawn child")
        })
        .collect();
    for round in 0..ROUNDS {
        // Start the round only when every child is waiting, so they all race at once.
        while (0..CHILDREN).any(|n| !dir.path().join(format!("ready-{round}-{n}")).exists()) {
            thread::sleep(Duration::from_millis(1));
        }
        fs::write(dir.path().join(format!("go-{round}")), "").expect("start signal");
    }
    for mut child in children {
        assert!(child.wait().expect("wait").success(), "a child failed");
    }

    let mut granted = vec![0; ROUNDS];
    for n in 0..CHILDREN {
        let text = fs::read_to_string(dir.path().join(format!("child-{n}.out"))).expect("result");
        for (round, outcome) in text.lines().enumerate() {
            if outcome == "CloudRequested" {
                granted[round] += 1;
            }
        }
    }
    assert!(
        granted.iter().all(|g| *g == 1),
        "exactly one process gets each yes: {granted:?}"
    );
    assert_eq!(lines_of(dir.path(), "cloud_requested"), ROUNDS);
}
