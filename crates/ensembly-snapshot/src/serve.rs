use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rand::rngs::OsRng;
use rand::RngCore;
use zeroize::{Zeroize, Zeroizing};

use crate::archive::Archive;
use crate::format::{browser_refused, Sensitivity};
use crate::index::SearchHit;
use crate::pack::Snapshot;
use crate::Error;

const INDEX_HTML: &str = include_str!("reader/index.html");
const READER_CSS: &str = include_str!("reader/reader.css");
const READER_JS: &str = include_str!("reader/reader.js");
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'none'; font-src 'none'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

pub struct ServeOpts {
    pub idle: Duration,
}

pub struct RunningServer {
    pub addr: SocketAddr,
    pub url: String,
    token: String,
    shutdown: Arc<AtomicBool>,
    state: Arc<Mutex<Inner>>,
    thread: Option<JoinHandle<()>>,
}

trait Source: Send {
    fn catalog_json(&mut self) -> String;
    fn file_bytes(&mut self, path: &str) -> Result<Zeroizing<Vec<u8>>, Error>;
    fn search(&mut self, query: &str) -> Vec<SearchHit>;
}

struct Inner {
    source: Option<Box<dyn Source>>,
    token: Zeroizing<String>,
    last_used: Instant,
}

enum Access {
    Missing,
    Wrong,
    Ready,
    Locked,
}

impl RunningServer {
    pub fn shutdown_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.shutdown)
    }

    pub fn ram_resident(&self) -> bool {
        lock_inner(&self.state).source.is_some()
    }

    pub fn wait(mut self) -> Result<(), Error> {
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .map_err(|_| Error::Failed("server stopped unexpectedly".into()))?;
        }
        Ok(())
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        lock_inner(&self.state).source.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.token.zeroize();
        self.url.zeroize();
    }
}

impl std::fmt::Debug for RunningServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunningServer")
            .field("addr", &self.addr)
            .finish_non_exhaustive()
    }
}

pub fn serve(snapshot: Snapshot, opts: ServeOpts) -> Result<RunningServer, Error> {
    serve_source(Box::new(snapshot), opts)
}

pub fn serve_archive(path: &Path, unlock: &[u8], opts: ServeOpts) -> Result<RunningServer, Error> {
    let archive = Archive::open(path, unlock)?;
    if archive.sensitivity() != Sensitivity::Standard {
        return Err(browser_refused(path));
    }
    serve_source(Box::new(archive), opts)
}

fn serve_source(source: Box<dyn Source>, opts: ServeOpts) -> Result<RunningServer, Error> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?;
    if !peer_allowed(addr.ip()) {
        return Err(Error::Failed("listener left loopback".into()));
    }
    let mut raw = [0u8; 32];
    OsRng.fill_bytes(&mut raw);
    let token = hex::encode(raw);
    raw.zeroize();
    let url = format!("http://127.0.0.1:{}/?token={token}", addr.port());
    let state = Arc::new(Mutex::new(Inner {
        source: Some(source),
        token: Zeroizing::new(token.clone()),
        last_used: Instant::now(),
    }));
    let shutdown = Arc::new(AtomicBool::new(false));
    let thread_state = Arc::clone(&state);
    let thread_shutdown = Arc::clone(&shutdown);
    let thread = thread::spawn(move || {
        accept_loop(listener, thread_state, thread_shutdown, opts.idle);
    });
    Ok(RunningServer {
        addr,
        url,
        token,
        shutdown,
        state,
        thread: Some(thread),
    })
}

fn accept_loop(
    listener: TcpListener,
    state: Arc<Mutex<Inner>>,
    shutdown: Arc<AtomicBool>,
    idle: Duration,
) {
    loop {
        if shutdown.load(Ordering::SeqCst) || idle_elapsed(&state, idle) {
            break;
        }
        match listener.accept() {
            Ok((mut stream, peer)) => {
                if !peer_allowed(peer.ip()) {
                    continue;
                }
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                let _ = handle_client(&mut stream, &state, &shutdown, listener.local_addr().ok());
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::Interrupted =>
            {
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => break,
        }
    }
    lock_inner(&state).source.take();
}

fn idle_elapsed(state: &Mutex<Inner>, idle: Duration) -> bool {
    lock_inner(state).last_used.elapsed() >= idle
}

fn handle_client(
    stream: &mut TcpStream,
    state: &Mutex<Inner>,
    shutdown: &AtomicBool,
    bound: Option<SocketAddr>,
) -> std::io::Result<()> {
    let Some(bound) = bound else {
        return write_response(stream, 500, "application/json", br#"{"error":"offline"}"#);
    };
    let raw = read_headers(stream)?;
    let text = String::from_utf8_lossy(&raw);
    let Some((head, _)) = text.split_once("\r\n\r\n") else {
        return write_response(stream, 400, "application/json", br#"{"error":"malformed"}"#);
    };
    let mut lines = head.split("\r\n");
    let Some(request) = lines.next() else {
        return write_response(stream, 400, "application/json", br#"{"error":"malformed"}"#);
    };
    let mut parts = request.split(' ');
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let version = parts.next().unwrap_or("").trim();
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return write_response(stream, 400, "application/json", br#"{"error":"malformed"}"#);
    }
    let mut host = None;
    let mut content_length = 0usize;
    let mut hosts = 0u32;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            return write_response(stream, 400, "application/json", br#"{"error":"malformed"}"#);
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        if name == "host" {
            hosts += 1;
            host = Some(value.to_string());
        } else if name == "content-length" {
            content_length = value.parse().unwrap_or(usize::MAX);
        }
    }
    if hosts != 1 || !host_allowed(host.as_deref().unwrap_or(""), bound.port()) {
        return write_response(stream, 403, "application/json", br#"{"error":"forbidden"}"#);
    }
    if content_length > 4096 {
        return write_response(stream, 413, "application/json", br#"{"error":"too large"}"#);
    }
    if content_length > 0 {
        let mut body = vec![0u8; content_length];
        stream.read_exact(&mut body)?;
    }
    let Some((path, query)) = split_target(target) else {
        return write_response(stream, 400, "application/json", br#"{"error":"malformed"}"#);
    };
    let pairs = match parse_query(query) {
        Ok(pairs) => pairs,
        Err(()) => {
            return write_response(stream, 400, "application/json", br#"{"error":"malformed"}"#);
        }
    };
    let presented = pairs
        .iter()
        .find(|(key, _)| key == "token")
        .map(|(_, value)| value.as_str());
    match access(state, presented) {
        Access::Missing => write_response(
            stream,
            401,
            "application/json",
            br#"{"error":"unauthorized"}"#,
        ),
        Access::Wrong => {
            write_response(stream, 403, "application/json", br#"{"error":"forbidden"}"#)
        }
        Access::Locked => write_response(stream, 403, "application/json", br#"{"error":"locked"}"#),
        Access::Ready => dispatch(stream, state, shutdown, method, path, &pairs),
    }
}

fn dispatch(
    stream: &mut TcpStream,
    state: &Mutex<Inner>,
    shutdown: &AtomicBool,
    method: &str,
    path: &str,
    pairs: &[(String, String)],
) -> std::io::Result<()> {
    if method == "POST" && path == "/api/lock" {
        lock_inner(state).source.take();
        shutdown.store(true, Ordering::SeqCst);
        return write_response(stream, 200, "application/json", br#"{"locked":true}"#);
    }
    if method != "GET" {
        return write_response(
            stream,
            405,
            "application/json",
            br#"{"error":"method not allowed"}"#,
        );
    }
    match path {
        "/" | "/index.html" => {
            let guard = lock_inner(state);
            let mut page = INDEX_HTML.replace("__TOKEN__", &guard.token);
            drop(guard);
            let result = write_response(stream, 200, "text/html; charset=utf-8", page.as_bytes());
            page.zeroize();
            result
        }
        "/reader.css" => write_response(
            stream,
            200,
            "text/css; charset=utf-8",
            READER_CSS.as_bytes(),
        ),
        "/reader.js" => write_response(
            stream,
            200,
            "text/javascript; charset=utf-8",
            READER_JS.as_bytes(),
        ),
        "/api/catalog" => {
            let mut guard = lock_inner(state);
            let body = guard
                .source
                .as_mut()
                .map(|source| source.catalog_json())
                .unwrap_or_else(|| r#"{"error":"locked"}"#.to_string());
            drop(guard);
            write_response(
                stream,
                200,
                "application/json; charset=utf-8",
                body.as_bytes(),
            )
        }
        "/api/file" => serve_file(stream, state, query_first(pairs, "path")),
        "/api/search" => serve_search(stream, state, query_first(pairs, "q").unwrap_or("")),
        _ => write_response(stream, 404, "application/json", br#"{"error":"not found"}"#),
    }
}

fn serve_file(
    stream: &mut TcpStream,
    state: &Mutex<Inner>,
    path: Option<&str>,
) -> std::io::Result<()> {
    let Some(path) = path else {
        return write_response(
            stream,
            400,
            "application/json",
            br#"{"error":"path required"}"#,
        );
    };
    let mut guard = lock_inner(state);
    let Some(source) = guard.source.as_mut() else {
        return write_response(stream, 403, "application/json", br#"{"error":"locked"}"#);
    };
    match source.file_bytes(path) {
        Ok(mut bytes) => {
            drop(guard);
            let result = write_response(stream, 200, "text/plain; charset=utf-8", &bytes);
            bytes.zeroize();
            result
        }
        Err(Error::Failed(message)) if message == "git bundle is listed only" => write_response(
            stream,
            403,
            "application/json",
            br#"{"error":"git bundle is listed only"}"#,
        ),
        Err(Error::Failed(message)) if message == "not found" => {
            write_response(stream, 404, "application/json", br#"{"error":"not found"}"#)
        }
        Err(Error::Failed(_)) => write_response(
            stream,
            400,
            "application/json",
            br#"{"error":"path refused"}"#,
        ),
        Err(_) => write_response(stream, 500, "application/json", br#"{"error":"failed"}"#),
    }
}

fn serve_search(stream: &mut TcpStream, state: &Mutex<Inner>, query: &str) -> std::io::Result<()> {
    if query.chars().count() > 200 {
        return write_response(
            stream,
            400,
            "application/json",
            br#"{"error":"query too long"}"#,
        );
    }
    let mut guard = lock_inner(state);
    let Some(source) = guard.source.as_mut() else {
        return write_response(stream, 403, "application/json", br#"{"error":"locked"}"#);
    };
    let matches: Vec<serde_json::Value> = source
        .search(query)
        .into_iter()
        .map(|hit| {
            serde_json::json!({
                "path": hit.path,
                "line": hit.line,
                "snippet": hit.snippet,
            })
        })
        .collect();
    let body = serde_json::json!({ "matches": matches }).to_string();
    drop(guard);
    write_response(
        stream,
        200,
        "application/json; charset=utf-8",
        body.as_bytes(),
    )
}

fn access(state: &Mutex<Inner>, presented: Option<&str>) -> Access {
    let mut guard = lock_inner(state);
    let Some(presented) = presented else {
        return Access::Missing;
    };
    if presented.is_empty() {
        return Access::Missing;
    }
    if !token_eq(presented.as_bytes(), guard.token.as_bytes()) {
        return Access::Wrong;
    }
    guard.last_used = Instant::now();
    if guard.source.is_some() {
        Access::Ready
    } else {
        Access::Locked
    }
}

fn host_allowed(value: &str, port: u16) -> bool {
    value == format!("127.0.0.1:{port}")
}

fn peer_allowed(ip: IpAddr) -> bool {
    ip == IpAddr::V4(Ipv4Addr::LOCALHOST)
}

fn split_target(target: &str) -> Option<(&str, &str)> {
    if !target.starts_with('/') || target.contains('\\') || target.contains("..") {
        return None;
    }
    match target.split_once('?') {
        Some((path, query)) => Some((path, query)),
        None => Some((target, "")),
    }
}

fn parse_query(query: &str) -> Result<Vec<(String, String)>, ()> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let mut pairs = Vec::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        pairs.push((percent_decode(key)?, percent_decode(value)?));
    }
    Ok(pairs)
}

fn query_first<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

fn percent_decode(text: &str) -> Result<String, ()> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut idx = 0;
    while idx < bytes.len() {
        match bytes[idx] {
            b'+' => {
                out.push(b' ');
                idx += 1;
            }
            b'%' if idx + 2 < bytes.len() => {
                let high = hex_val(bytes[idx + 1])?;
                let low = hex_val(bytes[idx + 2])?;
                let decoded = (high << 4) | low;
                if decoded == 0 {
                    return Err(());
                }
                out.push(decoded);
                idx += 3;
            }
            b'%' => return Err(()),
            byte => {
                out.push(byte);
                idx += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| ())
}

fn hex_val(byte: u8) -> Result<u8, ()> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(()),
    }
}

fn token_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

fn read_headers(stream: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        if buf.len() > 16 * 1024 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "headers too large",
            ));
        }
        stream.read_exact(&mut byte)?;
        buf.push(byte[0]);
        if buf.ends_with(b"\r\n\r\n") {
            return Ok(buf);
        }
    }
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nContent-Security-Policy: {CSP}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        reason(status),
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Error",
    }
}

fn lock_inner(state: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Source for Snapshot {
    fn catalog_json(&mut self) -> String {
        Snapshot::catalog_json(self)
    }

    fn file_bytes(&mut self, path: &str) -> Result<Zeroizing<Vec<u8>>, Error> {
        Ok(Zeroizing::new(Snapshot::file_bytes(self, path)?.to_vec()))
    }

    fn search(&mut self, query: &str) -> Vec<SearchHit> {
        Snapshot::search(self, query)
    }
}

impl Source for Archive {
    fn catalog_json(&mut self) -> String {
        Archive::catalog_json(self)
    }

    fn file_bytes(&mut self, path: &str) -> Result<Zeroizing<Vec<u8>>, Error> {
        Archive::read_entry(self, path)
    }

    fn search(&mut self, query: &str) -> Vec<SearchHit> {
        Archive::search(self, query)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::Snapshot;

    #[test]
    fn host_and_peer_stay_on_loopback() {
        assert!(host_allowed("127.0.0.1:9", 9));
        assert!(!host_allowed("localhost:9", 9));
        assert!(!host_allowed("evil.example:9", 9));
        assert!(!host_allowed("127.0.0.1", 9));
        assert!(!host_allowed("127.0.0.2:9", 9));
        assert!(peer_allowed(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        assert!(!peer_allowed(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2))));
        assert!(!peer_allowed(IpAddr::V4(Ipv4Addr::UNSPECIFIED)));
        assert!(!peer_allowed(IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)));
    }

    #[test]
    fn reader_assets_do_not_call_the_network() {
        for asset in [INDEX_HTML, READER_CSS, READER_JS] {
            let lower = asset.to_ascii_lowercase();
            assert!(!lower.contains("http://"), "{asset}");
            assert!(!lower.contains("https://"));
            assert!(!lower.contains("cdn."));
        }
        assert!(INDEX_HTML.contains("reader.js?token=__TOKEN__"));
        assert!(READER_JS.contains("Overview"));
        assert!(READER_JS.contains("Git Bundles"));
        assert!(READER_JS.contains("Full-Text") || READER_JS.contains("Search"));
    }

    #[test]
    fn idle_timeout_clears_ram() {
        let snapshot = Snapshot::fixture(&[("secret.txt", b"super-secret-phrase")]);
        let server = serve(
            snapshot,
            ServeOpts {
                idle: Duration::from_millis(150),
            },
        )
        .expect("serve");
        let start = Instant::now();
        while server.ram_resident() && start.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_millis(40));
        }
        assert!(!server.ram_resident());
    }

    #[test]
    fn lock_clears_ram_and_followup_has_no_secret() {
        let snapshot = Snapshot::fixture(&[("secret.txt", b"super-secret-phrase")]);
        let server = serve(
            snapshot,
            ServeOpts {
                idle: Duration::from_secs(30),
            },
        )
        .expect("serve");
        assert_eq!(server.addr.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_ne!(server.addr.port(), 0);
        let host = format!("127.0.0.1:{}", server.addr.port());
        let token = token_from_url(&server.url);
        let (status, headers, body) = exchange(
            server.addr,
            "GET",
            &format!("/api/file?path=secret.txt&token={token}"),
            &host,
            None,
        );
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
        assert!(headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("cache-control") && value == "no-store"
        }));
        assert!(headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("content-security-policy")
                && value.contains("script-src 'self'")
                && !value.contains("unsafe-inline")
        }));
        assert!(body
            .windows(b"super-secret-phrase".len())
            .any(|w| w == b"super-secret-phrase"));

        let (missing, _, _) =
            exchange(server.addr, "GET", "/api/file?path=secret.txt", &host, None);
        assert_eq!(missing, 401);
        let (wrong, wrong_headers, _) = exchange(
            server.addr,
            "GET",
            "/api/file?path=secret.txt&token=00",
            &host,
            None,
        );
        assert_eq!(wrong, 403);
        assert!(wrong_headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("cache-control") && value == "no-store"
        }));
        let (bad_host, _, _) = exchange(
            server.addr,
            "GET",
            &format!("/api/file?path=secret.txt&token={token}"),
            "localhost",
            None,
        );
        assert_eq!(bad_host, 403);

        let (locked, _, locked_body) = exchange(
            server.addr,
            "POST",
            &format!("/api/lock?token={token}"),
            &host,
            Some(&[]),
        );
        assert_eq!(locked, 200, "{}", String::from_utf8_lossy(&locked_body));
        assert!(!server.ram_resident());
        match TcpStream::connect_timeout(&server.addr, Duration::from_millis(400)) {
            Err(_) => {}
            Ok(mut stream) => {
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .expect("timeout");
                let target = format!("/api/file?path=secret.txt&token={token}");
                let request =
                    format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
                stream.write_all(request.as_bytes()).expect("write");
                let mut buf = Vec::new();
                let _ = stream.read_to_end(&mut buf);
                let text = String::from_utf8_lossy(&buf);
                assert!(!text.contains("super-secret-phrase"), "{text}");
                if let Some(code) = text.split(' ').nth(1) {
                    assert_ne!(code, "200");
                }
            }
        }
    }

    fn token_from_url(url: &str) -> String {
        url.split("token=")
            .nth(1)
            .expect("token")
            .trim()
            .to_string()
    }

    fn exchange(
        addr: SocketAddr,
        method: &str,
        target: &str,
        host: &str,
        body: Option<&[u8]>,
    ) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let mut stream = TcpStream::connect(addr).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("timeout");
        let mut request =
            format!("{method} {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
        if let Some(body) = body {
            request.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        request.push_str("\r\n");
        stream.write_all(request.as_bytes()).expect("write");
        if let Some(body) = body {
            stream.write_all(body).expect("body");
        }
        let mut buf = Vec::new();
        let _ = stream.read_to_end(&mut buf);
        parse_response(&buf)
    }

    fn parse_response(buf: &[u8]) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let text = String::from_utf8_lossy(buf);
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_ref(), ""));
        let mut lines = head.split("\r\n");
        let status = lines
            .next()
            .and_then(|line| line.split(' ').nth(1))
            .and_then(|code| code.parse().ok())
            .unwrap_or(0);
        let headers = lines
            .filter_map(|line| {
                let (name, value) = line.split_once(':')?;
                Some((name.trim().to_string(), value.trim().to_string()))
            })
            .collect();
        (status, headers, body.as_bytes().to_vec())
    }
}
