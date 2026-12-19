//! A fake model server on 127.0.0.1 for tests: no model, no outside network.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// What the server saw.
#[derive(Debug, Clone)]
pub(crate) struct Seen {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) body: String,
}

/// What the server answers.
#[derive(Debug, Clone)]
pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) body: String,
    pub(crate) delay: Duration,
    pub(crate) chunked: bool,
    pub(crate) location: Option<String>,
}

impl Reply {
    /// A 302 that points at `to`.
    pub(crate) fn redirect(to: &str) -> Self {
        Self {
            status: 302,
            location: Some(to.to_owned()),
            ..Self::ok("{}")
        }
    }

    pub(crate) fn ok(body: &str) -> Self {
        Self {
            status: 200,
            body: body.to_owned(),
            delay: Duration::ZERO,
            chunked: false,
            location: None,
        }
    }
}

type Handler = dyn Fn(&Seen) -> Reply + Send + Sync;

/// Holds a loopback TCP port that is bound and not listening.
/// Connects are refused, and no other test can reuse the port while this lives.
pub(crate) struct ClosedPort {
    _socket: OwnedFd,
    port: u16,
}

impl ClosedPort {
    pub(crate) fn port(&self) -> u16 {
        self.port
    }
}

pub(crate) struct FakeServer {
    addr: SocketAddr,
    seen: Arc<Mutex<Vec<Seen>>>,
    stop: Arc<AtomicBool>,
}

impl FakeServer {
    pub(crate) fn start(handler: impl Fn(&Seen) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let handler: Arc<Handler> = Arc::new(handler);
        let (seen_t, stop_t) = (Arc::clone(&seen), Arc::clone(&stop));
        thread::spawn(move || {
            for stream in listener.incoming() {
                if stop_t.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(stream) = stream {
                    let (handler, seen) = (Arc::clone(&handler), Arc::clone(&seen_t));
                    thread::spawn(move || serve(stream, &*handler, &seen));
                }
            }
        });
        Self { addr, seen, stop }
    }

    /// The server's endpoint text, with the `/v1` base path.
    pub(crate) fn endpoint(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.addr.port())
    }

    pub(crate) fn seen(&self) -> Vec<Seen> {
        self.seen.lock().expect("seen lock").clone()
    }

    /// Bind an ephemeral loopback port and keep it reserved without listening.
    pub(crate) fn closed_port() -> ClosedPort {
        // SAFETY: `socket` returns a fresh fd owned by this function until `OwnedFd` takes it.
        let raw = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0) };
        assert!(raw >= 0, "socket loopback");
        // SAFETY: `raw` is a valid owned socket fd from the call above.
        let socket = unsafe { OwnedFd::from_raw_fd(raw) };
        let mut addr = libc::sockaddr_in {
            sin_family: libc::sa_family_t::try_from(libc::AF_INET)
                .expect("AF_INET fits sa_family_t"),
            sin_port: 0,
            sin_addr: libc::in_addr {
                s_addr: u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets()),
            },
            sin_zero: [0; 8],
        };
        let addr_len =
            libc::socklen_t::try_from(std::mem::size_of_val(&addr)).expect("sockaddr_in size");
        // SAFETY: `addr` is a live sockaddr_in for the duration of bind.
        let bind_rc = unsafe {
            libc::bind(
                socket.as_raw_fd(),
                std::ptr::from_mut(&mut addr).cast::<libc::sockaddr>(),
                addr_len,
            )
        };
        assert_eq!(bind_rc, 0, "bind ephemeral loopback");
        let mut got = libc::sockaddr_in {
            sin_family: 0,
            sin_port: 0,
            sin_addr: libc::in_addr { s_addr: 0 },
            sin_zero: [0; 8],
        };
        let mut got_len = addr_len;
        // SAFETY: `got` is a live sockaddr_in and `got_len` matches its size.
        let name_rc = unsafe {
            libc::getsockname(
                socket.as_raw_fd(),
                std::ptr::from_mut(&mut got).cast::<libc::sockaddr>(),
                std::ptr::from_mut(&mut got_len),
            )
        };
        assert_eq!(name_rc, 0, "getsockname");
        ClosedPort {
            _socket: socket,
            port: u16::from_be(got.sin_port),
        }
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
    }
}

fn serve(mut stream: TcpStream, handler: &Handler, seen: &Mutex<Vec<Seen>>) {
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    let (head_end, length) = loop {
        let n = stream.read(&mut chunk).unwrap_or(0);
        if n == 0 {
            return;
        }
        raw.extend_from_slice(&chunk[..n]);
        if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&raw[..i]).to_lowercase();
            let length = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse::<usize>().ok())
                .unwrap_or(0);
            break (i + 4, length);
        }
    };
    while raw.len() < head_end + length {
        let n = stream.read(&mut chunk).unwrap_or(0);
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&chunk[..n]);
    }
    let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let request = Seen {
        method: first.next().unwrap_or("").to_owned(),
        path: first.next().unwrap_or("").to_owned(),
        body: String::from_utf8_lossy(&raw[head_end..]).into_owned(),
    };
    seen.lock().expect("seen lock").push(request.clone());
    let reply = handler(&request);
    thread::sleep(reply.delay);
    let body = if reply.chunked {
        let (a, b) = reply.body.split_at(reply.body.len() / 2);
        format!("{:x}\r\n{a}\r\n{:x}\r\n{b}\r\n0\r\n\r\n", a.len(), b.len())
    } else {
        reply.body.clone()
    };
    let framing = if reply.chunked {
        "Transfer-Encoding: chunked".to_owned()
    } else {
        format!("Content-Length: {}", body.len())
    };
    let location = reply
        .location
        .as_ref()
        .map_or_else(String::new, |to| format!("Location: {to}\r\n"));
    let text = format!(
        "HTTP/1.1 {} X\r\nContent-Type: application/json\r\n{location}{framing}\r\nConnection: close\r\n\r\n{body}",
        reply.status
    );
    let _ = stream.write_all(text.as_bytes());
}
