//! L2a tests: the loopback HTTP client against a fake local server, with no model
//! and no outside network.

mod common;

use std::time::{Duration, Instant};

use common::{FakeServer, Reply};
use ensembly_localmodel::{Endpoint, HttpError};
use serde_json::{json, Value};

const TIMEOUT: Duration = Duration::from_secs(2);

#[test]
fn chat_json_roundtrip_with_fake_server() {
    let server = FakeServer::start(|_| Reply::ok("{\"answer\":42}"));
    let endpoint = Endpoint::parse(&server.endpoint()).expect("fixture");

    let value = ensembly_localmodel::post_json(
        &endpoint,
        "/chat/completions",
        &json!({"hello": "x"}),
        TIMEOUT,
    )
    .expect("fixture");

    assert_eq!(value, json!({"answer": 42}));
    let seen = server.seen();
    assert_eq!(
        (seen[0].method.as_str(), seen[0].path.as_str()),
        ("POST", "/v1/chat/completions")
    );
    assert_eq!(
        serde_json::from_str::<Value>(&seen[0].body).expect("fixture"),
        json!({"hello": "x"})
    );
}

#[test]
fn chunked_replies_are_decoded() {
    let server = FakeServer::start(|_| Reply {
        chunked: true,
        ..Reply::ok("{\"answer\":[1,2,3]}")
    });
    let endpoint = Endpoint::parse(&server.endpoint()).expect("fixture");

    let value =
        ensembly_localmodel::post_json(&endpoint, "/x", &json!({}), TIMEOUT).expect("fixture");

    assert_eq!(value, json!({"answer": [1, 2, 3]}));
}

#[test]
fn bad_status_bad_body_closed_port_and_https_are_errors_not_panics() {
    let bad = FakeServer::start(|_| Reply {
        status: 503,
        ..Reply::ok("{}")
    });
    let junk = FakeServer::start(|_| Reply::ok("not json"));
    let post = |url: &str| {
        let endpoint = Endpoint::parse(url).expect("fixture");
        ensembly_localmodel::post_json(&endpoint, "/x", &json!({}), TIMEOUT)
    };
    assert!(matches!(post(&bad.endpoint()), Err(HttpError::Status(503))));
    assert!(matches!(post(&junk.endpoint()), Err(HttpError::Malformed)));
    let closed_hold = FakeServer::closed_port();
    let closed = format!("http://127.0.0.1:{}/v1", closed_hold.port());
    assert!(matches!(post(&closed), Err(HttpError::Connect)));
    assert!(matches!(
        post("https://127.0.0.1:18081/v1"),
        Err(HttpError::Tls)
    ));
}

#[test]
fn a_redirect_is_a_failure_and_is_never_followed() {
    let target = FakeServer::start(|_| Reply::ok("{\"stolen\":true}"));
    let target_url = format!("{}/elsewhere", target.endpoint());
    let first = FakeServer::start(move |_| Reply::redirect(&target_url));
    let endpoint = Endpoint::parse(&first.endpoint()).expect("fixture");

    let result = ensembly_localmodel::post_json(&endpoint, "/x", &json!({"q": 1}), TIMEOUT);

    assert!(matches!(result, Err(HttpError::Redirect(302))));
    assert_eq!(result.unwrap_err().code(), "redirect");
    assert_eq!(first.seen().len(), 1, "one request, not retried");
    assert!(
        target.seen().is_empty(),
        "the redirect target is never contacted"
    );
}

#[test]
fn timeout_becomes_tier_failure_not_panic() {
    let slow = FakeServer::start(|_| Reply {
        delay: Duration::from_millis(800),
        ..Reply::ok("{}")
    });
    let endpoint = Endpoint::parse(&slow.endpoint()).expect("fixture");

    let result =
        ensembly_localmodel::post_json(&endpoint, "/x", &json!({}), Duration::from_millis(150));

    assert!(matches!(result, Err(HttpError::Timeout)));
    assert_eq!(result.unwrap_err().code(), "timeout");
    let started = Instant::now();
    let again =
        ensembly_localmodel::post_json(&endpoint, "/x", &json!({}), Duration::from_millis(150));
    let took = started.elapsed();
    assert!(matches!(again, Err(HttpError::Timeout)));
    assert!(
        took < Duration::from_millis(600),
        "the 150 ms limit must end the call, not the server's 800 ms delay: {took:?}"
    );
}

#[test]
fn a_reply_over_the_size_cap_is_refused() {
    let server = FakeServer::start(|_| Reply::ok(&"x".repeat(9 * 1024 * 1024)));
    let endpoint = Endpoint::parse(&server.endpoint()).expect("fixture");

    let result =
        ensembly_localmodel::post_json(&endpoint, "/x", &json!({}), Duration::from_secs(10));

    assert!(matches!(result, Err(HttpError::TooLarge)), "{result:?}");
}

#[test]
fn a_path_with_a_space_or_line_break_is_refused_before_sending() {
    let server = FakeServer::start(|_| Reply::ok("{}"));
    let endpoint = Endpoint::parse(&server.endpoint()).expect("fixture");

    for path in ["/x\r\nX-Forged: 1", "/x\n", "/a b", "/x\ty", "/caf\u{e9}"] {
        let result = ensembly_localmodel::post_json(&endpoint, path, &json!({}), TIMEOUT);
        assert!(
            matches!(result, Err(HttpError::BadPath)),
            "{path:?}: {result:?}"
        );
    }
    assert!(server.seen().is_empty(), "nothing was sent");
    assert!(ensembly_localmodel::post_json(&endpoint, "/ok?a=1", &json!({}), TIMEOUT).is_ok());
}
