use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::endpoint::Endpoint;

const MAX_REPLY_BYTES: usize = 8 * 1024 * 1024;

/// Why a call to a local service failed. The codes are fixed words, never text from the reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum HttpError {
    /// The connection was refused or dropped.
    #[error("connect")]
    Connect,
    /// The overall time limit passed.
    #[error("timeout")]
    Timeout,
    /// The service answered with a 3xx redirect. The client never follows one: a local
    /// service that sends the call elsewhere is a failure, not a detour.
    #[error("redirect {0}")]
    Redirect(u16),
    /// The service answered with this other non-2xx status.
    #[error("status {0}")]
    Status(u16),
    /// The reply was not valid HTTP or not valid JSON.
    #[error("malformed")]
    Malformed,
    /// The reply was larger than the limit.
    #[error("too_large")]
    TooLarge,
    /// The request path holds a space, a control character or a non-ASCII byte, so it
    /// could split or forge the request line. Nothing is sent.
    #[error("bad_path")]
    BadPath,
    /// An https endpoint: the client speaks plain http on loopback only.
    #[error("tls")]
    Tls,
}

impl HttpError {
    /// A short fixed code for the log and for `TierResult::Failed`.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Connect => "connect",
            Self::Timeout => "timeout",
            Self::Redirect(_) => "redirect",
            Self::Status(_) => "bad_status",
            Self::Malformed => "malformed",
            Self::TooLarge => "too_large",
            Self::BadPath => "bad_path",
            Self::Tls => "tls",
        }
    }
}

/// POST a JSON body to `endpoint` plus `path`, and parse the JSON reply.
///
/// # Errors
///
/// Returns an [`HttpError`] on a refused connection, a timeout, a non-2xx status or a bad reply.
pub fn post_json(
    endpoint: &Endpoint,
    path: &str,
    body: &Value,
    timeout: Duration,
) -> Result<Value, HttpError> {
    let target = format!("{}{path}", endpoint.path());
    let payload = serde_json::to_vec(body).map_err(|_| HttpError::Malformed)?;
    let reply = exchange(endpoint, "POST", &target, Some(&payload), timeout)?;
    serde_json::from_slice(&reply).map_err(|_| HttpError::Malformed)
}

/// `GET /health` on the service's local port. The health path is at the root, not under the base path.
pub(crate) fn health(endpoint: &Endpoint, timeout: Duration) -> Result<(), HttpError> {
    exchange(endpoint, "GET", "/health", None, timeout).map(|_| ())
}

fn exchange(
    endpoint: &Endpoint,
    method: &str,
    target: &str,
    body: Option<&[u8]>,
    timeout: Duration,
) -> Result<Vec<u8>, HttpError> {
    if endpoint.is_https() {
        return Err(HttpError::Tls);
    }
    if !target.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return Err(HttpError::BadPath);
    }
    let ip = if endpoint.host() == "::1" {
        IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let addr = SocketAddr::new(ip, endpoint.port());
    let deadline = Instant::now() + timeout;
    let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(|e| io_error(&e))?;
    let body = body.unwrap_or_default();
    let head = format!(
        "{method} {target} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| io_error(&e))?;
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body))
        .map_err(|e| io_error(&e))?;

    let mut raw = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or(HttpError::Timeout)?;
        stream
            .set_read_timeout(Some(left))
            .map_err(|e| io_error(&e))?;
        match stream.read(&mut chunk).map_err(|e| io_error(&e))? {
            0 => break,
            n => raw.extend_from_slice(&chunk[..n]),
        }
        if raw.len() > MAX_REPLY_BYTES {
            return Err(HttpError::TooLarge);
        }
    }
    parse_reply(&raw)
}

fn io_error(e: &std::io::Error) -> HttpError {
    match e.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => HttpError::Timeout,
        _ => HttpError::Connect,
    }
}

/// Status line, headers, then the body, decoding `chunked` framing if present.
fn parse_reply(raw: &[u8]) -> Result<Vec<u8>, HttpError> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or(HttpError::Malformed)?;
    let head = std::str::from_utf8(&raw[..split])
        .map_err(|_| HttpError::Malformed)?
        .to_ascii_lowercase();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or(HttpError::Malformed)?;
    if (300..400).contains(&status) {
        return Err(HttpError::Redirect(status));
    }
    if !(200..300).contains(&status) {
        return Err(HttpError::Status(status));
    }
    let body = &raw[split + 4..];
    if head.contains("transfer-encoding: chunked") {
        dechunk(body)
    } else {
        Ok(body.to_vec())
    }
}

fn dechunk(mut rest: &[u8]) -> Result<Vec<u8>, HttpError> {
    let mut out = Vec::new();
    loop {
        let eol = rest
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or(HttpError::Malformed)?;
        let size_text = std::str::from_utf8(&rest[..eol]).map_err(|_| HttpError::Malformed)?;
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| HttpError::Malformed)?;
        rest = &rest[eol + 2..];
        if size == 0 {
            return Ok(out);
        }
        out.extend_from_slice(rest.get(..size).ok_or(HttpError::Malformed)?);
        rest = rest.get(size + 2..).ok_or(HttpError::Malformed)?;
    }
}
