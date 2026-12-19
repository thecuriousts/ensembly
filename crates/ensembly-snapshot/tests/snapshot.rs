use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use ensembly_snapshot::{
    list, seal_dir, seal_stream, serve_archive, verify, Error, Sensitivity, ServeOpts,
    TerminalReader, DEFAULT_CHUNK_SIZE, FORMAT, HEADER_LEN, SENSITIVITY_OFFSET,
};

const UNLOCK: &[u8] = b"snapshot-passphrase";

struct Shared {
    _keep: tempfile::TempDir,
    snap: PathBuf,
    bytes: u64,
    chunks: u64,
    sha256: String,
}

fn shared() -> &'static Shared {
    static CELL: OnceLock<Shared> = OnceLock::new();
    CELL.get_or_init(build_shared)
}

fn scrypt_turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn build_shared() -> Shared {
    let _turn = scrypt_turn();
    let dir = tempfile::tempdir().expect("tempdir");
    let hello = b"loopback-phrase on laptop-1\n";
    let facts = b"mac-mini holds the reader\n";
    let long_name = format!("pages/{}.md", "n".repeat(120));
    write_rel(dir.path(), "MANIFEST.json", b"{\"host\":\"laptop-1\"}\n");
    write_rel(dir.path(), "RECOVERY-PLAN.md", b"# recover\n");
    write_rel(dir.path(), "RESTORE-PROMPT.md", b"restore on mac-mini\n");
    write_rel(dir.path(), "pages/hello.md", hello);
    write_rel(dir.path(), &long_name, b"long name\n");
    write_rel(
        dir.path(),
        "routines/all-routines-metadata.json",
        b"{\"bots\":[\"box\"]}\n",
    );
    write_rel(dir.path(), "routines/box.json", b"{\"host\":\"box\"}\n");
    write_rel(dir.path(), "memory/facts.md", facts);
    write_rel(dir.path(), "agents/laptop-1.md", b"agent\n");
    write_rel(dir.path(), "skills/read.md", b"skill\n");
    write_rel(dir.path(), "ops/note.md", b"ops\n");
    write_rel(dir.path(), "season/note.md", b"season\n");
    write_rel(dir.path(), "connectors.md", b"connectors\n");
    write_rel(dir.path(), "plugins.md", b"plugins\n");
    write_rel(dir.path(), "settings/local.json", b"{}\n");
    write_rel(
        dir.path(),
        "git-bundles/repo.bundle",
        b"BUNDLE-NOT-EXTRACTED",
    );
    let payload = vec![b'a'; 5 * 1024 * 1024];
    write_rel(dir.path(), "payload.bin", &payload);
    write_rel(dir.path(), "x-archive.js", b"const host = \"laptop-1\";\n");
    let sums = format!(
        "{}\n{}\n{}  missing.txt\n",
        sum_line(
            "pages/hello.md",
            "1d5983d4eb03372345003ab75e5a19c79d6c09bb9e70979ea1f183e5e90143c6",
        ),
        sum_line(
            "memory/facts.md",
            "8c717e1d173bf17bd4d381fbdfc026058bc31d61c7352b9af4cad13ec4225afe",
        ),
        "ab".repeat(32),
    );
    write_rel(dir.path(), "SHA256SUMS", sums.as_bytes());
    let snap = std::env::temp_dir().join(format!(
        "ensembly-snapshot-{}-shared.pqsnap",
        std::process::id()
    ));
    let report = seal_dir(dir.path(), &snap, UNLOCK, Sensitivity::Standard).expect("seal");
    Shared {
        _keep: dir,
        snap,
        bytes: report.plaintext_len,
        chunks: report.body_chunks,
        sha256: report.sha256_hex,
    }
}

fn write_rel(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("mkdir");
    }
    fs::write(path, bytes).expect("write");
}

fn sum_line(path: &str, digest: &str) -> String {
    format!("{digest}  {path}")
}

#[test]
fn seal_verify_and_ls_round_trip_multi_chunk() {
    let held = shared();
    assert_eq!(FORMAT, "ensembly-pqsnap-v1");
    assert_eq!(DEFAULT_CHUNK_SIZE, 4 * 1024 * 1024);
    assert_eq!(HEADER_LEN, 1228);
    assert_eq!(SENSITIVITY_OFFSET, 8);
    assert!(held.bytes > u64::from(DEFAULT_CHUNK_SIZE));
    assert!(held.chunks >= 2, "chunks {}", held.chunks);
    let _turn = scrypt_turn();
    let verified = verify(&held.snap, UNLOCK).expect("verify");
    assert_eq!(verified.sha256_hex, held.sha256);
    assert_eq!(verified.plaintext_len, held.bytes);
    assert_eq!(verified.body_chunks, held.chunks);
    let listed = list(&held.snap, UNLOCK).expect("ls");
    let payload = listed
        .iter()
        .find(|entry| entry.path == "payload.bin")
        .expect("payload");
    assert_eq!(payload.size, 5 * 1024 * 1024);
    assert!(!payload.directory);
    assert!(listed
        .iter()
        .any(|entry| entry.path.starts_with("pages/nnn")));
    assert!(matches!(
        verify(&held.snap, b"wrong-passphrase"),
        Err(Error::UnlockDenied)
    ));
}

#[test]
fn tamper_reorder_and_truncation_fail() {
    let held = shared();
    let original = fs::read(&held.snap).expect("read");
    let _turn = scrypt_turn();

    let mut flipped = original.clone();
    let last = flipped.len() - 1;
    flipped[last] ^= 0xff;
    let flipped_path = write_temp("flipped.pqsnap", &flipped);
    let flipped_err = verify(&flipped_path, UNLOCK).expect_err("tamper");
    assert!(
        flipped_err.to_string().contains("authentication"),
        "{flipped_err}"
    );

    let truncated = &original[..original.len() - 1];
    let truncated_path = write_temp("truncated.pqsnap", truncated);
    let truncated_err = verify(&truncated_path, UNLOCK).expect_err("truncate");
    assert!(
        truncated_err.to_string().contains("truncated"),
        "{truncated_err}"
    );

    let mut sensitivity = original.clone();
    sensitivity[SENSITIVITY_OFFSET] ^= 0x01;
    let sensitivity_path = write_temp("sensitivity.pqsnap", &sensitivity);
    let sensitivity_err = verify(&sensitivity_path, UNLOCK).expect_err("sensitivity");
    assert!(
        sensitivity_err.to_string().contains("authentication"),
        "{sensitivity_err}"
    );

    let mut version = original.clone();
    version[7] ^= 0x1;
    let version_path = write_temp("version.pqsnap", &version);
    let version_err = verify(&version_path, UNLOCK).expect_err("version");
    assert!(
        version_err.to_string().contains("malformed"),
        "{version_err}"
    );

    let mut frames = split_frames(&original);
    assert!(frames.len() >= 3, "frames {}", frames.len());
    frames.swap(0, 1);
    let mut reordered = original[..HEADER_LEN].to_vec();
    for frame in frames {
        reordered.extend_from_slice(&frame);
    }
    let reordered_path = write_temp("reordered.pqsnap", &reordered);
    let reordered_err = verify(&reordered_path, UNLOCK).expect_err("reorder");
    assert!(
        reordered_err.to_string().contains("authentication"),
        "{reordered_err}"
    );
}

#[test]
fn hostile_paths_symlinks_and_nested_output_are_refused() {
    let _turn = scrypt_turn();
    let dir = tempfile::tempdir().expect("tempdir");
    let snap = dir.path().join("escape.pqsnap");
    let mut file = fs::File::create(&snap).expect("create");
    seal_stream(
        ustar("../secret", b"nope").as_slice(),
        &mut file,
        UNLOCK,
        64 * 1024,
        Sensitivity::Sensitive,
    )
    .expect("seal escape");
    drop(file);
    verify(&snap, UNLOCK).expect("ciphertext still verifies");
    let listed = list(&snap, UNLOCK).expect_err("ls escape");
    assert!(listed.to_string().contains(".."), "{listed}");
    let opened = serve_archive(
        &snap,
        UNLOCK,
        ServeOpts {
            idle: Duration::from_secs(5),
        },
    )
    .expect_err("read escape");
    assert!(opened.to_string().contains(".."), "{opened}");

    let absolute = dir.path().join("absolute.pqsnap");
    let mut file = fs::File::create(&absolute).expect("create");
    seal_stream(
        ustar("/etc/passwd", b"nope").as_slice(),
        &mut file,
        UNLOCK,
        64 * 1024,
        Sensitivity::Sensitive,
    )
    .expect("seal absolute");
    drop(file);
    let absolute_err = list(&absolute, UNLOCK).expect_err("absolute");
    assert!(
        absolute_err.to_string().contains("relative"),
        "{absolute_err}"
    );

    let tree = dir.path().join("tree");
    fs::create_dir(&tree).expect("mkdir");
    fs::write(tree.join("a.txt"), b"a").expect("file");
    std::os::unix::fs::symlink("a.txt", tree.join("link")).expect("symlink");
    let link_err = seal_dir(
        &tree,
        &dir.path().join("link.pqsnap"),
        UNLOCK,
        Sensitivity::Sensitive,
    )
    .expect_err("symlink");
    assert!(link_err.to_string().contains("symlink"), "{link_err}");

    let inside = seal_dir(
        &tree,
        &tree.join("inside.pqsnap"),
        UNLOCK,
        Sensitivity::Sensitive,
    )
    .expect_err("inside");
    assert!(inside.to_string().contains("inside"), "{inside}");
}

#[test]
fn reader_binds_loopback_and_locks_ram() {
    let held = shared();
    let _turn = scrypt_turn();
    let server = serve_archive(
        &held.snap,
        UNLOCK,
        ServeOpts {
            idle: Duration::from_secs(60),
        },
    )
    .expect("serve");
    assert_eq!(server.addr.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_ne!(server.addr.port(), 0);
    let host = format!("127.0.0.1:{}", server.addr.port());
    assert!(server.url.starts_with(&format!("http://{host}/?token=")));
    let token = server.url.split("token=").nth(1).expect("token").trim(); // pre-push-allow
    assert_eq!(token.len(), 64);

    let (missing, missing_headers, _) = exchange(server.addr, "GET", "/api/catalog", &host, None);
    assert_eq!(missing, 401);
    assert!(header_eq(&missing_headers, "cache-control", "no-store"));

    let (wrong, _, _) = exchange(server.addr, "GET", "/api/catalog?token=00", &host, None);
    assert_eq!(wrong, 403);

    let (bad_host, _, _) = exchange(
        server.addr,
        "GET",
        &format!("/api/catalog?token={token}"),
        "evil.example",
        None,
    );
    assert_eq!(bad_host, 403);
    let (bad_port, _, _) = exchange(
        server.addr,
        "GET",
        &format!("/api/catalog?token={token}"),
        "127.0.0.1:9",
        None,
    );
    assert_eq!(bad_port, 403);

    let (status, headers, body) = exchange(
        server.addr,
        "GET",
        &format!("/api/catalog?token={token}"),
        &host,
        None,
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert!(header_eq(&headers, "cache-control", "no-store"));
    let csp = header_value(&headers, "content-security-policy");
    assert!(csp.contains("script-src 'self'"), "{csp}");
    assert!(!csp.contains("unsafe-inline"), "{csp}");
    let catalog = String::from_utf8_lossy(&body);
    assert!(catalog.contains("MANIFEST.json"));
    assert!(catalog.contains("\"ok\":"));
    assert!(catalog.contains("\"missing\":1"));

    let (file_status, _, file_body) = exchange(
        server.addr,
        "GET",
        &format!("/api/file?path=pages/hello.md&token={token}"),
        &host,
        None,
    );
    assert_eq!(file_status, 200);
    assert!(file_body
        .windows(b"loopback-phrase".len())
        .any(|w| w == b"loopback-phrase"));

    let (bundle_status, _, bundle_body) = exchange(
        server.addr,
        "GET",
        &format!("/api/file?path=git-bundles/repo.bundle&token={token}"),
        &host,
        None,
    );
    assert_eq!(bundle_status, 403);
    assert!(!bundle_body
        .windows(b"BUNDLE-NOT-EXTRACTED".len())
        .any(|w| w == b"BUNDLE-NOT-EXTRACTED"));

    let (search_status, _, search_body) = exchange(
        server.addr,
        "GET",
        &format!("/api/search?q=mac-mini&token={token}"),
        &host,
        None,
    );
    assert_eq!(
        search_status,
        200,
        "{}",
        String::from_utf8_lossy(&search_body)
    );
    assert!(String::from_utf8_lossy(&search_body).contains("memory/facts.md"));

    let (locked, _, _) = exchange(
        server.addr,
        "POST",
        &format!("/api/lock?token={token}"),
        &host,
        Some(&[]),
    );
    assert_eq!(locked, 200);
    assert!(!server.ram_resident());
    match TcpStream::connect_timeout(&server.addr, Duration::from_millis(400)) {
        Err(_) => {}
        Ok(mut stream) => {
            let target = format!("/api/file?path=pages/hello.md&token={token}");
            let request =
                format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .expect("timeout");
            stream.write_all(request.as_bytes()).expect("write");
            let mut buf = Vec::new();
            let _ = stream.read_to_end(&mut buf);
            assert!(!buf
                .windows(b"loopback-phrase".len())
                .any(|w| w == b"loopback-phrase"));
        }
    }
}

#[test]
fn open_refuses_sensitive_and_serves_standard() {
    let _turn = scrypt_turn();
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("in");
    fs::create_dir(&dir).expect("mkdir");
    fs::write(dir.join("wealth-core.md"), b"keep off the browser\n").expect("write");
    let sensitive = root.path().join("wealth.pqsnap");
    seal_dir(&dir, &sensitive, UNLOCK, Sensitivity::Sensitive).expect("seal sensitive");
    let refused = serve_archive(
        &sensitive,
        UNLOCK,
        ServeOpts {
            idle: Duration::from_secs(5),
        },
    )
    .expect_err("sensitive open");
    let text = refused.to_string();
    assert!(text.contains("sensitive"), "{text}");
    assert!(text.contains("ensembly-snapshot tui"), "{text}");

    let standard_dir = tempfile::tempdir().expect("tempdir");
    fs::write(standard_dir.path().join("pages.md"), b"a page\n").expect("write");
    let standard = root.path().join("pages.pqsnap");
    seal_dir(
        standard_dir.path(),
        &standard,
        UNLOCK,
        Sensitivity::Standard,
    )
    .expect("seal standard");
    let server = serve_archive(
        &standard,
        UNLOCK,
        ServeOpts {
            idle: Duration::from_secs(5),
        },
    )
    .expect("standard open");
    assert_eq!(server.addr.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
}

#[test]
fn search_over_http_keeps_utf8_snippets() {
    let _turn = scrypt_turn();
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("in");
    fs::create_dir(&dir).expect("mkdir");
    let start_line = format!("å{}hit—tail\n", "a".repeat(23));
    let stop_line = format!("hit{}—tail\n", "b".repeat(22));
    let body = format!("{start_line}{stop_line}åäö hit — “quote”\n");
    fs::write(dir.join("pages.md"), body.as_bytes()).expect("write");
    let snap = root.path().join("utf8.pqsnap");
    seal_dir(&dir, &snap, UNLOCK, Sensitivity::Standard).expect("seal");
    let server = serve_archive(
        &snap,
        UNLOCK,
        ServeOpts {
            idle: Duration::from_secs(8),
        },
    )
    .expect("serve");
    let host = format!("127.0.0.1:{}", server.addr.port());
    let token = server.url.split("token=").nth(1).expect("token").trim(); // pre-push-allow
    let (status, _, payload) = exchange(
        server.addr,
        "GET",
        &format!("/api/search?q=hit&token={token}"),
        &host,
        None,
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&payload));
    let text = String::from_utf8_lossy(&payload);
    assert!(text.contains("pages.md"), "{text}");
    assert!(text.contains("hit"), "{text}");
}

#[test]
fn on_demand_reader_decrypts_one_entry() {
    let held = shared();
    let _turn = scrypt_turn();
    let before = process_socket_count();
    let mut reader = TerminalReader::open(&held.snap, UNLOCK).expect("tui");
    reader.preview("pages/hello.md").expect("preview");
    assert!(reader.body_chunks() >= 2, "chunks {}", reader.body_chunks());
    assert_eq!(
        reader.body_chunks_decrypted(),
        1,
        "unrelated chunks were decrypted"
    );
    reader.preview("x-archive.js").expect("js");
    reader.lock();
    assert!(reader.view_empty());
    assert_eq!(process_socket_count(), before);
}

/// Count sockets owned by this process. `/proc/self/net` is namespace-wide, so
/// another test binary in `cargo test --workspace` can change that table.
fn process_socket_count() -> usize {
    let mut count = 0usize;
    let entries = fs::read_dir("/proc/self/fd").expect("/proc/self/fd");
    for entry in entries {
        let entry = entry.expect("fd entry");
        if let Ok(target) = fs::read_link(entry.path()) {
            if target
                .to_str()
                .is_some_and(|name| name.starts_with("socket:"))
            {
                count = count.saturating_add(1);
            }
        }
    }
    count
}

fn write_temp(name: &str, bytes: &[u8]) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("ensembly-snapshot-{}-{name}", std::process::id()));
    fs::write(&path, bytes).expect("write temp");
    path
}

fn split_frames(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut offset = HEADER_LEN;
    let mut frames = Vec::new();
    while offset + 5 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[offset + 1..offset + 5].try_into().expect("len"));
        let len = usize::try_from(len).expect("len fits");
        let end = offset + 5 + len;
        assert!(end <= bytes.len(), "frame overruns file");
        frames.push(bytes[offset..end].to_vec());
        offset = end;
    }
    assert_eq!(offset, bytes.len());
    frames
}

fn ustar(name: &str, data: &[u8]) -> Vec<u8> {
    let mut header = [0u8; 512];
    header[..name.len()].copy_from_slice(name.as_bytes());
    octal(&mut header[100..108], 0o644);
    octal(&mut header[108..116], 0);
    octal(&mut header[116..124], 0);
    octal(
        &mut header[124..136],
        u64::try_from(data.len()).expect("size"),
    );
    octal(&mut header[136..148], 0);
    header[148..156].fill(b' ');
    header[156] = b'0';
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
    let checksum = format!("{sum:06o}\0 ");
    assert_eq!(checksum.len(), 8);
    header[148..156].copy_from_slice(checksum.as_bytes());
    let mut out = header.to_vec();
    out.extend_from_slice(data);
    let padded = out.len().div_ceil(512) * 512;
    out.resize(padded, 0);
    out.extend_from_slice(&[0u8; 1024]);
    out
}

fn octal(slot: &mut [u8], value: u64) {
    let text = format!("{:0width$o}\0", value, width = slot.len() - 1);
    assert_eq!(text.len(), slot.len(), "{text}");
    slot.copy_from_slice(text.as_bytes());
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
    let text = String::from_utf8_lossy(&buf);
    let (head, payload) = text.split_once("\r\n\r\n").unwrap_or((text.as_ref(), ""));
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
    (status, headers, payload.as_bytes().to_vec())
}

fn header_eq(headers: &[(String, String)], name: &str, value: &str) -> bool {
    headers
        .iter()
        .any(|(key, got)| key.eq_ignore_ascii_case(name) && got == value)
}

fn header_value(headers: &[(String, String)], name: &str) -> String {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.clone())
        .unwrap_or_default()
}
