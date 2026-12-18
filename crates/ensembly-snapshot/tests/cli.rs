use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ensembly-snapshot")
}

#[test]
fn help_has_no_passphrase_flag() {
    let output = Command::new(bin())
        .arg("--help")
        .env_remove("ENSEMBLY_UNLOCK")
        .output()
        .expect("help");
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    assert!(text.contains("seal"));
    assert!(text.contains("verify"));
    assert!(text.contains("open"));
    assert!(text.contains("tui"));
    assert!(text.contains("sensitivity"));
    assert!(!text.contains("--pass"));
    assert!(!text.contains("--unlock"));
    assert!(!text.contains("password"));
}

#[test]
fn empty_unlock_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("note.md"), b"note\n").expect("write");
    let snap = dir.path().join("empty.pqsnap");
    let output = Command::new(bin())
        .args([
            "seal",
            "--in",
            dir.path().to_str().expect("utf8"),
            "--out",
            snap.to_str().expect("utf8"),
        ])
        .env("ENSEMBLY_UNLOCK", "")
        .output()
        .expect("seal");
    assert!(!output.status.success());
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("unlock denied"), "{err}");
}

#[test]
fn seal_verify_ls_and_open_lock() {
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("in");
    fs::create_dir(&dir).expect("mkdir");
    fs::write(dir.join("note.md"), b"hello from box\n").expect("write");
    let snap = root.path().join("note.pqsnap");
    let snap_s = snap.to_str().expect("utf8");
    let in_s = dir.to_str().expect("utf8");
    let sealed = run(&[
        "seal",
        "--in",
        in_s,
        "--out",
        snap_s,
        "--sensitivity",
        "standard",
    ]);
    assert!(sealed.contains("sealed"), "{sealed}");
    assert!(sealed.contains("sha256="), "{sealed}");
    let verified = run(&["verify", snap_s]);
    assert!(verified.contains("verified"), "{verified}");
    let listed = run(&["ls", snap_s]);
    assert!(listed.contains("note.md"), "{listed}");

    let mut child = Command::new(bin())
        .args(["open", snap_s, "--idle-timeout-secs", "8"])
        .env("ENSEMBLY_UNLOCK", "snapshot-passphrase")
        .env_remove("http_proxy")
        .env_remove("https_proxy")
        .env_remove("HTTP_PROXY")
        .env_remove("HTTPS_PROXY")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    let stdout = child.stdout.take().expect("stdout");
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).expect("url");
    let line = line.trim();
    assert!(line.starts_with("http://127.0.0.1:"), "{line}");
    let (host, token) = line
        .trim_start_matches("http://")
        .split_once("/?token=")
        .expect("token");
    assert_eq!(token.len(), 64);
    let mut stream = TcpStream::connect(host).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .expect("timeout");
    let request = format!(
        "POST /api/lock?token={token} HTTP/1.1\r\nHost: {host}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).expect("lock");
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    assert!(
        String::from_utf8_lossy(&buf).contains("200"),
        "{}",
        String::from_utf8_lossy(&buf)
    );
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("wait") {
            if !status.success() {
                let mut err = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = stderr.read_to_string(&mut err);
                }
                panic!("open exited {status}: {err}");
            }
            break;
        }
        if start.elapsed() > Duration::from_secs(12) {
            let _ = child.kill();
            panic!("open did not exit after lock");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn sensitive_open_is_refused_and_tui_stays_local() {
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("in");
    fs::create_dir(&dir).expect("mkdir");
    fs::write(dir.join("wealth-core.md"), b"finance note\n").expect("write");
    let snap = root.path().join("wealth.pqsnap");
    let snap_s = snap.to_str().expect("utf8");
    let in_s = dir.to_str().expect("utf8");
    let sealed = run(&["seal", "--in", in_s, "--out", snap_s]);
    assert!(sealed.contains("sealed"), "{sealed}");

    let opened = Command::new(bin())
        .args(["open", snap_s])
        .env("ENSEMBLY_UNLOCK", "snapshot-passphrase")
        .output()
        .expect("open");
    assert!(!opened.status.success());
    let err = String::from_utf8_lossy(&opened.stderr);
    let out = String::from_utf8_lossy(&opened.stdout);
    assert!(err.contains("sensitive"), "{err}");
    assert!(err.contains("ensembly-snapshot tui"), "{err}");
    assert!(!out.contains("http://"), "{out}");

    let mut child = Command::new(bin())
        .args(["tui", snap_s])
        .env("ENSEMBLY_UNLOCK", "snapshot-passphrase")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("tui");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"q")
        .expect("quit");
    let output = child.wait_with_output().expect("wait");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("ensembly-snapshot tui"), "{text}");
    assert!(text.contains("sensitive"), "{text}");
    assert!(!text.contains("http://"), "{text}");
}

fn run(args: &[&str]) -> String {
    let output = Command::new(bin())
        .args(args)
        .env("ENSEMBLY_UNLOCK", "snapshot-passphrase")
        .output()
        .expect("command");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "args {args:?}\n{stdout}\n{stderr}");
    stdout
}
