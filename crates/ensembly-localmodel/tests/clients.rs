//! L2d tests: the chat, embedding and rerank clients against fake servers on 127.0.0.1.

mod common;

use std::time::Duration;

use common::{FakeServer, Reply};
use ensembly_localmodel::{chat_json, embed, rerank, EmbedKind, HttpError, Registry};
use serde_json::{json, Value};

const REV: &str = "8ad02b786ab81e33d465e1c80562640c55ab2877";
const SHA: &str = "ec2d5801640099e97d8d7e8003ad4d81f336e757811f03a26173dddf386602fd";
const TIMEOUT: Duration = Duration::from_secs(2);
const PREFIX: &str = "Instruct: find postings\nQuery: ";

fn registry_text(endpoint: &str, extra: &str) -> String {
    format!(
        "{extra}\n[[model]]\nmodel_ref = \"m1\"\nrepo = \"org/m\"\nrevision = \"{REV}\"\nformat = \"gguf\"\n\
         query_prefix = \"Instruct: find postings\\nQuery: \"\n\
         [[model.file]]\npath = \"w.gguf\"\nsize_bytes = 4\nsha256 = \"{SHA}\"\n\
         [[service]]\nname = \"svc\"\nhost = \"box\"\nmodel_ref = \"m1\"\nendpoint = \"{endpoint}\"\n\
         capabilities = [\"chat_json\"]\ntier = \"local_light\"\n"
    )
}

fn registry(endpoint: &str) -> Registry {
    Registry::parse(&registry_text(endpoint, "")).expect("fixture registry")
}

fn body(seen: &common::Seen) -> Value {
    serde_json::from_str(&seen.body).expect("json request")
}

fn chat_reply(content: &str) -> String {
    json!({"choices": [{"message": {"content": content}}]}).to_string()
}

#[test]
fn chat_json_sends_json_mode_and_parses_the_content() {
    let server = FakeServer::start(|_| Reply::ok(&chat_reply("{\"company\":\"Acme\"}")));
    let registry = registry(&server.endpoint());

    let value = chat_json(&registry.services()[0], "extract", "post text", TIMEOUT).expect("reply");

    assert_eq!(value, json!({"company": "Acme"}));
    let seen = server.seen();
    assert_eq!(
        (seen[0].method.as_str(), seen[0].path.as_str()),
        ("POST", "/v1/chat/completions")
    );
    let sent = body(&seen[0]);
    assert_eq!(sent["model"], "m1");
    assert_eq!(sent["response_format"], json!({"type": "json_object"}));
    assert_eq!(sent["temperature"], 0);
    assert_eq!(sent["messages"][0]["content"], "extract");
    assert_eq!(sent["messages"][1]["content"], "post text");
}

#[test]
fn chat_content_that_is_not_json_is_malformed() {
    for reply in [
        chat_reply("sorry, here is prose"),
        "{\"choices\":[]}".to_owned(),
        "{}".to_owned(),
    ] {
        let server = FakeServer::start(move |_| Reply::ok(&reply));
        let registry = registry(&server.endpoint());
        let result = chat_json(&registry.services()[0], "s", "u", TIMEOUT);
        assert!(matches!(result, Err(HttpError::Malformed)), "{result:?}");
    }
}

#[test]
fn embedding_query_prefix_added_for_queries_only() {
    let reply = json!({"data": [{"embedding": [0.5, -1.0]}, {"embedding": [2.0, 3.0]}]});
    let server = FakeServer::start(move |_| Reply::ok(&reply.to_string()));
    let registry = registry(&server.endpoint());
    let service = &registry.services()[0];

    let vectors = embed(service, &["a", "b"], EmbedKind::Query, PREFIX, TIMEOUT).expect("reply");
    embed(service, &["a", "b"], EmbedKind::Document, PREFIX, TIMEOUT).expect("reply");

    assert_eq!(vectors, vec![vec![0.5, -1.0], vec![2.0, 3.0]]);
    let seen = server.seen();
    assert_eq!(seen[0].path, "/v1/embeddings");
    assert_eq!(
        body(&seen[0])["input"],
        json!([format!("{PREFIX}a"), format!("{PREFIX}b")])
    );
    assert_eq!(
        body(&seen[1])["input"],
        json!(["a", "b"]),
        "documents get no prefix"
    );
}

#[test]
fn the_query_prefix_comes_from_the_manifest_row() {
    let registry = registry("http://127.0.0.1:1/v1");
    assert_eq!(registry.models()[0].query_prefix(), Some(PREFIX));
    let fixture = Registry::parse(include_str!("fixtures/box-manifest.toml")).expect("fixture");
    let harrier = fixture
        .models()
        .iter()
        .find(|m| m.model_ref() == "box-harrier-0.6b")
        .expect("harrier row");
    assert!(harrier
        .query_prefix()
        .is_some_and(|p| p.ends_with("Query: ")));
    assert_eq!(
        fixture.models()[0].query_prefix(),
        None,
        "only rows that need one carry one"
    );
}

#[test]
fn embeddings_that_do_not_match_the_input_are_malformed() {
    for reply in [
        json!({"data": [{"embedding": [1.0]}]}),
        json!({"data": [{"embedding": ["x"]}, {"embedding": [1.0]}]}),
        json!({"data": [{}, {}]}),
        json!({}),
    ] {
        let server = FakeServer::start(move |_| Reply::ok(&reply.to_string()));
        let registry = registry(&server.endpoint());
        let result = embed(
            &registry.services()[0],
            &["a", "b"],
            EmbedKind::Document,
            "",
            TIMEOUT,
        );
        assert!(matches!(result, Err(HttpError::Malformed)), "{result:?}");
    }
}

#[test]
fn rerank_round_trip_returns_scores_in_document_order() {
    let reply = json!({"results": [{"index": 1, "score": 0.02}, {"index": 0, "score": 0.93}]});
    let server = FakeServer::start(move |_| Reply {
        chunked: true,
        ..Reply::ok(&reply.to_string())
    });
    let registry = registry(&server.endpoint());

    let scores = rerank(
        &registry.services()[0],
        "rust",
        &["Rust dev", "Chef"],
        TIMEOUT,
    )
    .expect("reply");

    assert_eq!(scores, vec![0.93, 0.02]);
    let seen = server.seen();
    assert_eq!(seen[0].path, "/v1/rerank");
    assert_eq!(
        body(&seen[0]),
        json!({"query": "rust", "documents": ["Rust dev", "Chef"]})
    );
}

#[test]
fn rerank_replies_that_break_the_contract_are_malformed() {
    for reply in [
        json!({"results": [{"index": 0, "score": 1.0}]}),
        json!({"results": [{"index": 0, "score": 1.0}, {"index": 0, "score": 2.0}]}),
        json!({"results": [{"index": 0, "score": 1.0}, {"index": 2, "score": 2.0}]}),
        json!({"results": [{"index": 0, "score": "high"}, {"index": 1, "score": 2.0}]}),
        json!({"results": [{"index": -1, "score": 1.0}, {"index": 1, "score": 2.0}]}),
        json!({}),
    ] {
        let server = FakeServer::start(move |_| Reply::ok(&reply.to_string()));
        let registry = registry(&server.endpoint());
        let result = rerank(&registry.services()[0], "q", &["a", "b"], TIMEOUT);
        assert!(matches!(result, Err(HttpError::Malformed)), "{result:?}");
    }
}

#[test]
fn transport_failures_are_errors_for_every_client() {
    let closed_hold = FakeServer::closed_port();
    let closed = format!("http://127.0.0.1:{}/v1", closed_hold.port());
    let sick = FakeServer::start(|_| Reply {
        status: 503,
        ..Reply::ok("{}")
    });
    let moved = FakeServer::start(|_| Reply::redirect("http://127.0.0.1:1/elsewhere"));
    let slow = FakeServer::start(|_| Reply {
        delay: Duration::from_millis(800),
        ..Reply::ok("{}")
    });
    let short = Duration::from_millis(150);

    let call = |endpoint: &str, wait: Duration| {
        let registry = registry(endpoint);
        let service = &registry.services()[0];
        [
            chat_json(service, "s", "u", wait).map(|_| ()),
            embed(service, &["a"], EmbedKind::Query, PREFIX, wait).map(|_| ()),
            rerank(service, "q", &["a"], wait).map(|_| ()),
        ]
    };

    for result in call(&closed, TIMEOUT) {
        assert!(matches!(result, Err(HttpError::Connect)), "{result:?}");
    }
    for result in call(&sick.endpoint(), TIMEOUT) {
        assert!(matches!(result, Err(HttpError::Status(503))), "{result:?}");
    }
    for result in call(&moved.endpoint(), TIMEOUT) {
        assert!(
            matches!(result, Err(HttpError::Redirect(302))),
            "{result:?}"
        );
    }
    for result in call(&slow.endpoint(), short) {
        assert!(matches!(result, Err(HttpError::Timeout)), "{result:?}");
    }
}

#[test]
fn the_default_timeout_is_one_global_value_from_config() {
    let endpoint = "http://127.0.0.1:1/v1";
    assert_eq!(
        registry(endpoint).default_timeout(),
        Duration::from_secs(20)
    );
    let set = Registry::parse(&registry_text(endpoint, "default_timeout_secs = 7"))
        .expect("fixture registry");
    assert_eq!(set.default_timeout(), Duration::from_secs(7));
    for bad in ["0", "601", "-1"] {
        let text = registry_text(endpoint, &format!("default_timeout_secs = {bad}"));
        assert!(Registry::parse(&text).is_err(), "should refuse {bad}");
    }
}

#[test]
fn more_embeddings_than_inputs_are_malformed() {
    let reply = json!({"data": [{"embedding": [1.0]}, {"embedding": [2.0]}, {"embedding": [3.0]}]});
    let server = FakeServer::start(move |_| Reply::ok(&reply.to_string()));
    let registry = registry(&server.endpoint());

    let result = embed(
        &registry.services()[0],
        &["a", "b"],
        EmbedKind::Document,
        "",
        TIMEOUT,
    );

    assert!(matches!(result, Err(HttpError::Malformed)), "{result:?}");
}

#[test]
fn extra_rerank_rows_that_repeat_an_index_are_refused() {
    // Three rows for two documents: the length check refuses this before the rows are read.
    let reply = json!({"results": [
        {"index": 0, "score": 0.9},
        {"index": 1, "score": 0.1},
        {"index": 0, "score": 0.5},
    ]});
    let server = FakeServer::start(move |_| Reply::ok(&reply.to_string()));
    let registry = registry(&server.endpoint());

    let result = rerank(&registry.services()[0], "q", &["a", "b"], TIMEOUT);

    assert!(matches!(result, Err(HttpError::Malformed)), "{result:?}");
}
