//! Scaling checks for append commit and version-scoped feed (run with `--release`).
//!
//! Set `RECORD_SCALE_BENCH=1` to seed 1k / 10k / 100k logs. The property check is
//! structural: each commit appends without rewriting the prefix, and the bytes
//! the process reads stay far below the log length. Wall-clock ratios flake on
//! shared runners (CI once reported 4.14 from 1.67ms vs 6.92ms) while a scan of
//! the log would read about the full file and grow with event count.

use ensembly_schema::{
    commit_json, feed_json, grew_without_rewrite, snapshot_json, AggregateId, CommitFault,
    EventEnvelope, EventId, IdempotencyKey, JsonPayload, Rfc3339Time, Source, UnitOfWork, Version,
    SCHEMA_VERSION_LEGACY,
};
use std::path::{Path, PathBuf};

/// Upper bound on bytes read during one append commit.
/// Honest commits read a tail window (64 KiB) a small constant number of times.
/// A full-log scan at 100k events reads tens of megabytes.
const COMMIT_RCHAR_MAX: u64 = 512 * 1024;

fn ensure_harness_identity() {
    if std::env::var_os("ENSEMBLY_WRITER").is_none() {
        std::env::set_var("ENSEMBLY_WRITER", "laptop-1");
    }
    if std::env::var_os("ENSEMBLY_NODE").is_none() {
        std::env::set_var("ENSEMBLY_NODE", "laptop-1");
    }
}

fn temp_log() -> (PathBuf, PathBuf) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("record-scale-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    (dir.clone(), dir.join("events.jsonl"))
}

fn fixture_event_id(n: u64) -> EventId {
    const BASES: [&str; 4] = [
        "01JCV1Q8Z00000000000000000",
        "01JCV1Q8Z10000000000000000",
        "01JCV1Q8Z20000000000000000",
        "01JCV1Q8Z30000000000000000",
    ];
    EventId(BASES[(n as usize) % BASES.len()].parse().unwrap())
}

fn synth_event(n: u64) -> EventEnvelope<JsonPayload> {
    EventEnvelope::with_payload(
        fixture_event_id(n),
        AggregateId(format!("agg://example.test/scale/{n}")),
        IdempotencyKey(format!("scale-key-{n}")),
        Version(n),
        Rfc3339Time::new("2026-10-26T18:59:00+01:00").unwrap(),
        Rfc3339Time::new("2026-10-26T19:00:00+01:00").unwrap(),
        Source::Owner,
        SCHEMA_VERSION_LEGACY,
        JsonPayload(serde_json::json!({
            "writer": "laptop-1",
            "note": format!("n={n}")
        })),
    )
}

fn seed_log(log: &Path, count: usize) {
    for n in 1..=count {
        let unit = UnitOfWork {
            events: vec![synth_event(n as u64)],
        };
        let json = serde_json::to_string(&unit.events).unwrap();
        commit_json(log, &json, &CommitFault::default()).unwrap();
    }
}

fn proc_rchar() -> u64 {
    let text = std::fs::read_to_string("/proc/self/io").expect("linux /proc/self/io");
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("rchar:") {
            return rest.trim().parse().expect("rchar integer");
        }
    }
    panic!("rchar missing from /proc/self/io");
}

fn commit_one(log: &Path, n: u64) -> (Vec<u8>, Vec<u8>, u64) {
    let before = std::fs::read(log).unwrap();
    let unit = UnitOfWork {
        events: vec![synth_event(n)],
    };
    let json = serde_json::to_string(&unit.events).unwrap();
    let rchar_before = proc_rchar();
    commit_json(log, &json, &CommitFault::default()).unwrap();
    let rchar_after = proc_rchar();
    let after = std::fs::read(log).unwrap();
    (before, after, rchar_after.saturating_sub(rchar_before))
}

fn assert_append_commit(log: &Path, n: u64) -> u64 {
    let (before, after, rchar) = commit_one(log, n);
    assert!(
        grew_without_rewrite(&before, &after),
        "commit must append without rewriting the prefix"
    );
    let log_len = u64::try_from(before.len()).expect("log length fits u64");
    assert!(
        rchar <= COMMIT_RCHAR_MAX,
        "append commit read {rchar} bytes on a {log_len}-byte log (max {COMMIT_RCHAR_MAX}); a full scan would grow with n"
    );
    if log_len >= 1024 * 1024 {
        assert!(
            rchar < log_len / 4,
            "append commit read {rchar} bytes on a {log_len}-byte log; work must stay far below log length"
        );
    }
    rchar
}

#[test]
fn record_log_scaling_commit_and_feed() {
    ensure_harness_identity();
    if std::env::var_os("RECORD_SCALE_BENCH").is_none() {
        let (_dir, log) = temp_log();
        seed_log(&log, 50);
        assert_append_commit(&log, 51);
        let snap = snapshot_json(&log, None).unwrap();
        assert_eq!(snap.facts.len(), 51);
        let feed = feed_json(&log, snap.at.0.saturating_sub(10)).unwrap();
        assert_eq!(feed.events.len(), 10);
        return;
    }

    let host = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("model name"))
                .map(|l| l.split(':').nth(1).unwrap_or("").trim().to_string())
        })
        .unwrap_or_else(|| "unknown".into());
    eprintln!("record scale bench (release build recommended); cpu={host}");

    for count in [1_000usize, 10_000, 100_000] {
        let (_dir, log) = temp_log();
        seed_log(&log, count.saturating_sub(1));
        let n = u64::try_from(count).expect("count fits u64");
        let rchar = assert_append_commit(&log, n);
        let log_bytes = std::fs::metadata(&log).unwrap().len();

        let snap = snapshot_json(&log, None).unwrap();
        let since = n.saturating_sub(10);
        let feed = feed_json(&log, since).unwrap();
        assert_eq!(feed.events.len(), 10);
        assert_eq!(snap.facts.len(), count);

        eprintln!("events={count} commit_rchar={rchar} log_bytes={log_bytes}");
    }
}

#[test]
fn old_pre_slice2_fixture_loads_unchanged() {
    let fixture = include_str!("../fixtures/scenarios/pre-slice2-a-happy.jsonl");
    let (_dir, log) = temp_log();
    std::fs::write(&log, fixture).unwrap();
    let snap = snapshot_json(&log, None).unwrap();
    assert_eq!(snap.facts.len(), 2);
    assert_eq!(snap.at.0, 2);
}
