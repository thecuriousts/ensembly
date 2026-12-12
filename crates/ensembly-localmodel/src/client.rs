//! Clients for the three sidecar calls: chat that returns JSON, embeddings, and rerank.
//!
//! Each is a thin shape over [`post_json`](crate::post_json): one request, one reply, no
//! retries (the pool owns fallback). The base path of the endpoint, such as `/v1`, is added
//! by the HTTP client. Replies that do not match the shapes below are `Malformed`.
//!
//! # Rerank contract
//!
//! The rerank sidecar is ours, not an `OpenAI` route. `POST {base}/rerank`:
//!
//! ```json
//! {"query": "rust engineer", "documents": ["Rust developer", "Chef"]}
//! ```
//!
//! answers one score per document, in any order, each naming its document by `index`:
//!
//! ```json
//! {"results": [{"index": 1, "score": 0.02}, {"index": 0, "score": 0.93}]}
//! ```
//!
//! Every index must appear exactly once. Higher is better. [`rerank`] returns the scores
//! in document order.

use std::time::Duration;

use serde_json::{json, Value};

use crate::http::{post_json, HttpError};
use crate::registry::Service;

/// Whether the text being embedded is a search query or a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EmbedKind {
    /// A search query: the model's instruction prefix goes in front.
    Query,
    /// A document: sent as it is.
    Document,
}

/// Ask a chat model for a JSON object. Sends `messages` with a JSON response format and
/// temperature 0, and parses the first choice's content as JSON.
///
/// # Errors
///
/// Returns an [`HttpError`] for a transport failure, or `Malformed` when the reply has no
/// content or the content is not JSON.
pub fn chat_json(
    service: &Service,
    system: &str,
    user: &str,
    timeout: Duration,
) -> Result<Value, HttpError> {
    let body = json!({
        "model": service.model_ref(),
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ],
        "response_format": {"type": "json_object"},
        "temperature": 0,
    });
    let reply = post_json(service.endpoint(), "/chat/completions", &body, timeout)?;
    let content = reply["choices"][0]["message"]["content"]
        .as_str()
        .ok_or(HttpError::Malformed)?;
    serde_json::from_str(content).map_err(|_| HttpError::Malformed)
}

/// Embed `texts`. For [`EmbedKind::Query`], `query_prefix` is put in front of each text;
/// for [`EmbedKind::Document`] it is ignored. Take the prefix from the model's manifest
/// row ([`Model::query_prefix`](crate::Model::query_prefix)), not from code.
///
/// # Errors
///
/// Returns an [`HttpError`] for a transport failure, or `Malformed` when the reply does not
/// hold one numeric vector per text.
pub fn embed(
    service: &Service,
    texts: &[&str],
    kind: EmbedKind,
    query_prefix: &str,
    timeout: Duration,
) -> Result<Vec<Vec<f64>>, HttpError> {
    let input: Vec<String> = texts
        .iter()
        .map(|t| match kind {
            EmbedKind::Query => format!("{query_prefix}{t}"),
            EmbedKind::Document => (*t).to_owned(),
        })
        .collect();
    let body = json!({"model": service.model_ref(), "input": input});
    let reply = post_json(service.endpoint(), "/embeddings", &body, timeout)?;
    let data = reply["data"].as_array().ok_or(HttpError::Malformed)?;
    if data.len() != texts.len() {
        return Err(HttpError::Malformed);
    }
    data.iter()
        .map(|row| {
            row["embedding"]
                .as_array()
                .ok_or(HttpError::Malformed)?
                .iter()
                .map(|n| n.as_f64().ok_or(HttpError::Malformed))
                .collect()
        })
        .collect()
}

/// Score `documents` against `query`, in document order. See the module's rerank contract.
///
/// # Errors
///
/// Returns an [`HttpError`] for a transport failure, or `Malformed` when an index is out of
/// range or missing, or a score is not a number. A repeated index is refused by the
/// count check together with the missing-index check.
pub fn rerank(
    service: &Service,
    query: &str,
    documents: &[&str],
    timeout: Duration,
) -> Result<Vec<f64>, HttpError> {
    let body = json!({"query": query, "documents": documents});
    let reply = post_json(service.endpoint(), "/rerank", &body, timeout)?;
    let results = reply["results"].as_array().ok_or(HttpError::Malformed)?;
    if results.len() != documents.len() {
        return Err(HttpError::Malformed);
    }
    let mut scores: Vec<Option<f64>> = vec![None; documents.len()];
    for row in results {
        let index = row["index"]
            .as_u64()
            .and_then(|i| usize::try_from(i).ok())
            .ok_or(HttpError::Malformed)?;
        let score = row["score"].as_f64().ok_or(HttpError::Malformed)?;
        match scores.get_mut(index) {
            Some(slot) => *slot = Some(score),
            None => return Err(HttpError::Malformed),
        }
    }
    scores
        .into_iter()
        .map(|s| s.ok_or(HttpError::Malformed))
        .collect()
}
