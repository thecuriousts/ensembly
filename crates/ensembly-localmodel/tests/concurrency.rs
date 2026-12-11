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
const ENV_CALL: &str = "LOCALMODEL_TEST_CALL";
const ENV_OUT: &str = "LOCALMODEL_TEST_OUT";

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
#[test]
fn child_races_for_the_yes() {
    let (Ok(log), Ok(call), Ok(out)) = (
        std::env::var(ENV_LOG),
        std::env::var(ENV_CALL),
        std::env::var(ENV_OUT),
    ) else {
        return;
    };
    let log = ProvenanceLog::open(Path::new(&log)).expect("open");
    // Wait for the starting signal, so every child races at once.
    let go = Path::new(&out).with_file_name("go");
    while !go.exists() {
        thread::sleep(Duration::from_millis(1));
    }
    let outcome = log.cloud_after_approval(&call).expect("call");
    fs::write(out, format!("{outcome:?}")).expect("write result");
}

#[test]
fn separate_processes_racing_for_one_yes_get_it_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let call_id = approved_call(dir.path());
    let exe = std::env::current_exe().expect("test binary");

    let children: Vec<_> = (0..12)
        .map(|n| {
            let out = dir.path().join(format!("child-{n}.out"));
            let child = Command::new(&exe)
                .args(["--exact", "child_races_for_the_yes", "--test-threads=1"])
                .env(ENV_LOG, log_path(dir.path()))
                .env(ENV_CALL, &call_id)
                .env(ENV_OUT, &out)
                .spawn()
                .expect("spawn child");
            (child, out)
        })
        .collect();
    fs::write(dir.path().join("go"), "go").expect("start signal");
    let mut granted = 0;
    for (mut child, out) in children {
        assert!(child.wait().expect("wait").success());
        if fs::read_to_string(out).expect("child result") == "CloudRequested" {
            granted += 1;
        }
    }

    assert_eq!(granted, 1, "exactly one process gets the yes");
    assert_eq!(lines_of(dir.path(), "cloud_requested"), 1);
}
