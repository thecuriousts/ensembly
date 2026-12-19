//! L2b tests: health, breaker and host fallback against a fake
//! loopback server. A port forward from another host lands on a local port, so
//! every "host" here is a fake server on 127.0.0.1 with a host alias.

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{FakeServer, Reply, Seen};
use ensembly_localmodel::{
    Calibration, CloudPolicy, Effect, Error, Input, InputRef, Ladder, ModelRef, Outcome, Pool,
    ProvenanceLog, Registry, Request, Task, Thresholds, Tier, TierResult, TierRunner,
};
use serde_json::{json, Value};

const REV_A: &str = "8ad02b786ab81e33d465e1c80562640c55ab2877";
const REV_B: &str = "63730c6021234f26b9bbae9a07a04fec39e7a52e";
const SHA: &str = "ec2d5801640099e97d8d7e8003ad4d81f336e757811f03a26173dddf386602fd";

/// Two models serving one capability on two hosts: `mac-mini` first, then `box`.
fn registry(mini: &str, boxed: &str) -> Registry {
    let model = |id: &str, rev: &str| {
        format!(
            "[[model]]\nmodel_ref = \"{id}\"\nrepo = \"org/{id}\"\nrevision = \"{rev}\"\nformat = \"gguf\"\n[[model.file]]\npath = \"w.gguf\"\nsize_bytes = 4\nsha256 = \"{SHA}\"\n"
        )
    };
    let service = |name: &str, host: &str, id: &str, endpoint: &str| {
        format!(
            "[[service]]\nname = \"{name}\"\nhost = \"{host}\"\nmodel_ref = \"{id}\"\nendpoint = \"{endpoint}\"\ncapabilities = [\"chat_json\"]\ntier = \"local_light\"\n"
        )
    };
    let text = [
        model("mini-model", REV_A),
        model("box-model", REV_B),
        service("route-mini", "mac-mini", "mini-model", mini),
        service("route-box", "box", "box-model", boxed),
    ]
    .join("\n");
    Registry::parse(&text).expect("fixture registry")
}

fn healthy(body: &'static str) -> impl Fn(&Seen) -> Reply + Send + Sync {
    move |seen| {
        if seen.path == "/health" {
            Reply::ok("{\"status\":\"ok\"}")
        } else {
            Reply::ok(body)
        }
    }
}

fn failing() -> impl Fn(&Seen) -> Reply + Send + Sync {
    |seen| {
        if seen.path == "/health" {
            Reply::ok("{}")
        } else {
            Reply {
                status: 500,
                ..Reply::ok("boom")
            }
        }
    }
}

/// A clock the test moves by hand.
#[derive(Clone)]
struct Clock(Arc<Mutex<Instant>>);

impl Clock {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Instant::now())))
    }
    fn advance(&self, secs: u64) {
        *self.0.lock().expect("test lock") += Duration::from_secs(secs);
    }
    fn reader(&self) -> impl Fn() -> Instant + Send + Sync + 'static {
        let inner = Arc::clone(&self.0);
        move || *inner.lock().expect("test lock")
    }
}

const TIMEOUT: Duration = Duration::from_secs(2);

fn pool(registry: &Registry, verified: &[&str], clock: &Clock) -> Pool {
    Pool::with_clock(
        registry,
        "chat_json",
        &["mac-mini", "box"],
        verified,
        clock.reader(),
    )
}

fn ask(pool: &Pool) -> Result<ensembly_localmodel::Served<Value>, Error> {
    pool.call(|svc| {
        ensembly_localmodel::post_json(
            svc.endpoint(),
            "/chat/completions",
            &json!({"q": 1}),
            TIMEOUT,
        )
    })
}

fn count(server: &FakeServer, path: &str) -> usize {
    server.seen().iter().filter(|s| s.path == path).count()
}

#[test]
fn health_is_checked_before_the_first_call_and_cached_for_thirty_seconds() {
    let server = FakeServer::start(healthy("{\"ok\":true}"));
    let other = FakeServer::start(healthy("{}"));
    let registry = registry(&server.endpoint(), &other.endpoint());
    let clock = Clock::new();
    let pool = pool(&registry, &["box-model"], &clock);

    ask(&pool).expect("fixture");
    assert_eq!(server.seen()[0].path, "/health", "health comes first");
    assert_eq!(server.seen()[0].method, "GET");
    ask(&pool).expect("fixture");
    assert_eq!(count(&server, "/health"), 1, "cached");

    clock.advance(31);
    ask(&pool).expect("fixture");
    assert_eq!(count(&server, "/health"), 2, "checked again after 30 s");
}

#[test]
fn host_down_uses_next_host() {
    let down = FakeServer::start(|_| Reply {
        status: 500,
        ..Reply::ok("{}")
    });
    let box_up = FakeServer::start(healthy("{\"from\":\"box\"}"));
    let registry = registry(&down.endpoint(), &box_up.endpoint());
    let pool = pool(&registry, &["box-model"], &Clock::new());

    let served = ask(&pool).expect("fixture");

    assert_eq!(served.value, json!({"from": "box"}));
    assert_eq!(
        (served.host.as_str(), served.model.id.as_str()),
        ("box", "box-model")
    );
    assert_eq!(served.model.revision, REV_B);
}

#[test]
fn a_host_that_redirects_is_treated_as_down() {
    let elsewhere = FakeServer::start(healthy("{\"stolen\":true}"));
    let target = format!("{}/leak", elsewhere.endpoint());
    let redirecting = FakeServer::start(move |seen| {
        if seen.path == "/health" {
            Reply::ok("{}")
        } else {
            Reply::redirect(&target)
        }
    });
    let box_up = FakeServer::start(healthy("{\"from\":\"box\"}"));
    let registry = registry(&redirecting.endpoint(), &box_up.endpoint());
    let pool = pool(&registry, &["box-model"], &Clock::new());

    let served = ask(&pool).expect("fixture");

    assert_eq!(served.host, "box");
    assert!(elsewhere.seen().is_empty(), "the redirect was not followed");
    let posted = redirecting
        .seen()
        .into_iter()
        .find(|s| s.method == "POST")
        .expect("the call reached the first host");
    assert_eq!(posted.body, "{\"q\":1}");
}

#[test]
fn a_host_failing_its_health_check_is_skipped_without_a_call() {
    let sick = FakeServer::start(|seen| {
        if seen.path == "/health" {
            Reply {
                status: 503,
                ..Reply::ok("{}")
            }
        } else {
            Reply::ok("{\"from\":\"sick\"}")
        }
    });
    let box_up = FakeServer::start(healthy("{\"from\":\"box\"}"));
    let registry = registry(&sick.endpoint(), &box_up.endpoint());
    let pool = pool(&registry, &["box-model"], &Clock::new());

    let served = ask(&pool).expect("fixture");

    assert_eq!(served.host, "box");
    assert_eq!(count(&sick, "/health"), 1);
    assert_eq!(
        count(&sick, "/v1/chat/completions"),
        0,
        "no call to a sick host"
    );
}

#[test]
fn all_hosts_down_skips_tier() {
    let closed_hold = FakeServer::closed_port();
    let closed = format!("http://127.0.0.1:{}/v1", closed_hold.port());
    let registry = registry(&closed, &closed);
    let pool = pool(&registry, &["box-model"], &Clock::new());

    assert!(matches!(ask(&pool), Err(Error::NoHealthyService)));
}

#[test]
fn a_fallback_host_is_used_only_when_its_row_is_verified() {
    let down = FakeServer::start(|_| Reply {
        status: 500,
        ..Reply::ok("{}")
    });
    let box_up = FakeServer::start(healthy("{}"));
    let registry = registry(&down.endpoint(), &box_up.endpoint());
    let pool = pool(&registry, &[], &Clock::new());

    assert!(matches!(ask(&pool), Err(Error::NoHealthyService)));
    assert!(
        box_up.seen().is_empty(),
        "the unverified host was never contacted"
    );
}

#[test]
fn breaker_opens_after_three_failures_then_probes_once() {
    let server = FakeServer::start(failing());
    let other = FakeServer::start(healthy("{}"));
    let registry = registry(&server.endpoint(), &other.endpoint());
    let clock = Clock::new();
    let pool = pool(&registry, &[], &clock); // only the first host is eligible

    for _ in 0..3 {
        assert!(ask(&pool).is_err());
    }
    let after_three = count(&server, "/v1/chat/completions");
    assert_eq!(after_three, 3);

    assert!(matches!(ask(&pool), Err(Error::NoHealthyService)));
    assert_eq!(
        count(&server, "/v1/chat/completions"),
        after_three,
        "open: no call reaches the server"
    );

    clock.advance(31);
    assert!(ask(&pool).is_err(), "the probe fails");
    assert_eq!(
        count(&server, "/v1/chat/completions"),
        after_three + 1,
        "exactly one probe"
    );
    assert!(
        matches!(ask(&pool), Err(Error::NoHealthyService)),
        "a failed probe reopens it for 30 s"
    );
    assert_eq!(count(&server, "/v1/chat/completions"), after_three + 1);
}

#[test]
fn a_successful_probe_closes_the_breaker() {
    let healthy_now = Arc::new(Mutex::new(false));
    let flag = Arc::clone(&healthy_now);
    let server = FakeServer::start(move |seen| {
        if seen.path != "/health" && !*flag.lock().expect("test lock") {
            Reply {
                status: 500,
                ..Reply::ok("{}")
            }
        } else {
            Reply::ok("{\"ok\":true}")
        }
    });
    let other = FakeServer::start(healthy("{}"));
    let registry = registry(&server.endpoint(), &other.endpoint());
    let clock = Clock::new();
    let pool = pool(&registry, &[], &clock);
    for _ in 0..3 {
        assert!(ask(&pool).is_err());
    }
    *healthy_now.lock().expect("test lock") = true;
    clock.advance(31);

    assert!(ask(&pool).is_ok(), "the probe succeeds");
    assert!(ask(&pool).is_ok(), "and the breaker is closed again");
}

#[test]
fn failures_more_than_sixty_seconds_apart_do_not_open_it() {
    let server = FakeServer::start(failing());
    let other = FakeServer::start(healthy("{}"));
    let registry = registry(&server.endpoint(), &other.endpoint());
    let clock = Clock::new();
    let pool = pool(&registry, &[], &clock);

    for _ in 0..4 {
        assert!(ask(&pool).is_err());
        clock.advance(61);
    }

    assert_eq!(
        count(&server, "/v1/chat/completions"),
        4,
        "every call still reached the server"
    );
}

// A runner that serves through a pool and reports the model that actually answered.
struct PoolRunner {
    pool: Pool,
    served: Mutex<Option<(ModelRef, String)>>,
}

impl TierRunner for PoolRunner {
    fn tier(&self) -> Tier {
        Tier::LocalLight
    }
    fn model(&self) -> Option<&ModelRef> {
        None
    }
    fn host(&self) -> Option<&str> {
        None
    }
    fn served_model(&self) -> Option<ModelRef> {
        self.served
            .lock()
            .expect("test lock")
            .as_ref()
            .map(|(m, _)| m.clone())
    }
    fn served_host(&self) -> Option<String> {
        self.served
            .lock()
            .expect("test lock")
            .as_ref()
            .map(|(_, h)| h.clone())
    }
    fn run(&self, _request: &Request) -> TierResult {
        *self.served.lock().expect("test lock") = None;
        match ask(&self.pool) {
            Ok(served) => {
                *self.served.lock().expect("test lock") = Some((served.model, served.host));
                TierResult::Answered {
                    value: served.value,
                    confidence: 0.9,
                }
            }
            Err(_) => TierResult::Failed {
                code: "no_healthy_service",
            },
        }
    }
}

fn ladder_over(pool: Pool, dir: &std::path::Path) -> Ladder {
    let log = ProvenanceLog::open(&dir.join("calls.jsonl")).expect("fixture");
    let thresholds = Thresholds::new(1, 0.85, 0.85, Calibration::Calibrated).expect("fixture");
    let runner = PoolRunner {
        pool,
        served: Mutex::new(None),
    };
    Ladder::new(thresholds, log)
        .with_tier(Box::new(runner))
        .expect("fixture")
}

fn request(cloud: CloudPolicy) -> Request {
    Request {
        task: Task::JobExtractFields,
        task_ver: 1,
        caller: "kanithanj".into(),
        input: Input::Text("body".into()),
        input_ref: InputRef {
            kind: "link".into(),
            id: "post-1".into(),
            sha256: "ab".repeat(32),
        },
        effect: Effect::Reversible,
        cloud,
    }
}

fn log_lines(dir: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(dir.join("calls.jsonl"))
        .expect("fixture")
        .lines()
        .map(|l| serde_json::from_str(l).expect("fixture"))
        .collect()
}

#[test]
fn fallback_to_other_host_logs_that_models_ref() {
    let down = FakeServer::start(|_| Reply {
        status: 500,
        ..Reply::ok("{}")
    });
    let box_up = FakeServer::start(healthy("{\"x\":1}"));
    let registry = registry(&down.endpoint(), &box_up.endpoint());
    let dir = tempfile::tempdir().expect("fixture");
    let ladder = ladder_over(pool(&registry, &["box-model"], &Clock::new()), dir.path());

    let answer = ladder
        .decide(&request(CloudPolicy::Never))
        .expect("fixture");

    assert_eq!(answer.outcome, Outcome::Decided);
    let model = answer.model.expect("fixture");
    assert_eq!(
        (model.id.as_str(), model.revision.as_str()),
        ("box-model", REV_B)
    );
    let tried = &log_lines(dir.path())[0]["tiers_tried"][0];
    assert_eq!(
        tried["model_id"], "box-model",
        "never credited to the model that was down"
    );
    assert_eq!(tried["revision"], REV_B);
    assert_eq!(tried["host"], "box");
}

#[test]
fn no_healthy_service_follows_the_tasks_cloud_policy() {
    let closed_hold = FakeServer::closed_port();
    let closed = format!("http://127.0.0.1:{}/v1", closed_hold.port());
    let registry = registry(&closed, &closed);
    let dir = tempfile::tempdir().expect("fixture");
    let ladder = ladder_over(pool(&registry, &["box-model"], &Clock::new()), dir.path());

    let never = ladder
        .decide(&request(CloudPolicy::Never))
        .expect("fixture");
    let ask_each = ladder
        .decide(&request(CloudPolicy::AskEach))
        .expect("fixture");
    let keep = ladder
        .decide(&request(CloudPolicy::KeepExisting))
        .expect("fixture");

    assert_eq!(never.outcome, Outcome::NeedsHuman);
    assert_eq!(ask_each.outcome, Outcome::AwaitingApproval);
    assert_eq!(keep.outcome, Outcome::CloudRequested);
    let log = log_lines(dir.path());
    assert_eq!(log[0]["error"], "no_healthy_service");
    assert_eq!(log[0]["tiers_tried"][0]["verdict"], "failed");
}
