//! Application ledger (Stage 1) — Ensembly is SoT for job applications.
//! Append-only JSONL; later row for the same `link` supersedes earlier ones.
//! A sent row that omits `submit_time` stays readable. The line is not rewritten.
//!
//! # Compile-fail checks
//!
//! ```compile_fail
//! let _ = ensembly_opportunity_finder::application_ledger::append_row;
//! ```
use std::path::Path;

pub use ensembly_schema::{link_key, LedgerRow, Status, SubmitTime};

/// One ledger row.
pub type Row = LedgerRow;

/// Real rows live here: under `data/`, which `.gitignore` keeps local-only.
pub const DEFAULT_LEDGER_PATH: &str = "data/local/applications/ledger.jsonl";
/// Explicit marker for rows migrated from records that never noted which CV was sent.
pub const LEGACY_UNKNOWN_CV: &str = "legacy-unknown";
/// Warning text for a stored sent row that omits `submit_time`.
pub const LEGACY_SUBMIT_TIME: &str = "legacy: submit_time missing";
pub const DEFAULT_EXPORT_DIR: &str = "data/local/applications/exports";

/// `submit_time` must be RFC 3339 with a numeric offset or `Z`/`z` (UTC).
pub(crate) fn check_submit_time(t: &str) -> anyhow::Result<()> {
    ensembly_schema::check_submit_time(t).map_err(anyhow::Error::msg)
}

/// Checks for a new row. A sent status still needs a time or `submit_time_unknown`.
pub fn validate_row(r: &Row) -> anyhow::Result<()> {
    validate_stored_row(r)?;
    ensembly_schema::Checked::check(r).map_err(anyhow::Error::msg)?;
    Ok(())
}

/// Body checks for stored rows and for new rows.
/// The submit-time requirement for sent statuses is not one of them.
fn validate_stored_row(r: &Row) -> anyhow::Result<()> {
    if let Some(msg) = ledger_body_problems(r).into_iter().next() {
        anyhow::bail!("{msg}");
    }
    if let Some(t) = r.submit_time.as_deref() {
        check_submit_time(t)?;
    }
    Ok(())
}

fn ledger_body_problems(r: &Row) -> Vec<String> {
    let mut out = Vec::new();
    for (name, v) in [
        ("company", &r.company),
        ("role", &r.role),
        ("cv_version", &r.cv_version),
    ] {
        if v.trim().is_empty() {
            out.push(format!("{name} must not be blank"));
        }
    }
    const AD_HOC_UNKNOWN: [&str; 8] = ["unknown", "n/a", "na", "none", "?", "-", "legacy", "tbd"];
    if AD_HOC_UNKNOWN.contains(&r.cv_version.trim().to_lowercase().as_str()) {
        out.push(format!(
            "cv_version {:?}: use the explicit marker \"{LEGACY_UNKNOWN_CV}\" when the CV is not recorded",
            r.cv_version
        ));
    }
    if !r.link.starts_with("https://") || r.link.len() <= "https://".len() {
        out.push("link must be an https URL".into());
    }
    if let Some(u) = &r.apply_url {
        if !u.starts_with("https://") || u.len() <= "https://".len() {
            out.push("apply_url must be an https URL".into());
        }
    }
    out
}

/// One newer rule a stored row breaks. The line is not rewritten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyNote {
    pub line: usize,
    pub rule: String,
}

/// One read of an append-only ledger.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LedgerRead {
    pub rows: Vec<Row>,
    /// 1-based file lines of sent rows that omit `submit_time` and do not set
    /// `submit_time_unknown`. The bytes are left as written.
    pub legacy_submit_time: Vec<usize>,
    /// Every newer per-row rule, including a missing `submit_time`.
    pub legacy: Vec<LegacyNote>,
}

/// `warning: line N: legacy: <rule>`
pub fn legacy_rule_warning(line: usize, rule: &str) -> String {
    format!("warning: line {line}: legacy: {rule}")
}

/// `warning: line N: legacy: submit_time missing`
pub fn legacy_submit_time_warning(line: usize) -> String {
    legacy_rule_warning(line, "submit_time missing")
}

/// Error text when `--strict` refuses any stored legacy rule. `None` when there are none.
pub fn legacy_rules_failure(notes: &[LegacyNote]) -> Option<String> {
    if notes.is_empty() {
        return None;
    }
    Some(
        notes
            .iter()
            .map(|n| format!("legacy: {} on line {}", n.rule, n.line))
            .collect::<Vec<_>>()
            .join("; "),
    )
}

/// Error text when `--strict` refuses legacy rows. `None` when there are none.
pub fn legacy_submit_time_failure(lines: &[usize]) -> Option<String> {
    if lines.is_empty() {
        return None;
    }
    let listed = lines
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!("{LEGACY_SUBMIT_TIME} on line(s) {listed}"))
}

fn sent_status_name(status: &str) -> bool {
    matches!(
        status,
        "submitted" | "interview" | "rejected" | "silent-closed"
    )
}

/// True when the stored JSON is a sent row whose time was never recorded.
/// A real timestamp, or an explicit `submit_time_unknown: true`, is not legacy.
fn is_missing_submit_time_check(err: &str) -> bool {
    err.contains("submit_time is required when status is")
}

fn raw_legacy_submit_time(line: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
        return false;
    };
    let Some(obj) = value.as_object() else {
        return false;
    };
    let Some(status) = obj.get("status").and_then(|v| v.as_str()) else {
        return false;
    };
    if !sent_status_name(status) {
        return false;
    }
    match obj.get("submit_time_unknown") {
        None | Some(serde_json::Value::Null) => {}
        Some(_) => return false,
    }
    match obj.get("submit_time") {
        None | Some(serde_json::Value::Null) => true,
        Some(serde_json::Value::String(s)) if s.trim().is_empty() => true,
        _ => false,
    }
}

/// Parse JSONL (blank lines ignored). Errors name the 1-based line.
/// A stored row that breaks a newer per-row rule is kept. Its rule text is
/// listed in [`LedgerRead::legacy`]. Invalid JSON, unknown fields, duplicate
/// keys, a bad version, and a malformed `ksp_id` stay errors. New appends still
/// use [`validate_row`].
pub fn read_ledger(text: &str) -> anyhow::Result<LedgerRead> {
    let mut rows = Vec::new();
    let mut legacy_submit_time = Vec::new();
    let mut legacy = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let line_no = i + 1;
        let omitted_time = raw_legacy_submit_time(line);
        let (decoded, check) = ensembly_schema::decode_line_without_check::<Row>(line)
            .map_err(|e| anyhow::anyhow!("line {line_no}: {e}"))?;
        ensembly_schema::check_ksp_id(decoded.value.ksp_id.as_deref())
            .map_err(|e| anyhow::anyhow!("line {line_no}: {e}"))?;
        if omitted_time {
            legacy_submit_time.push(line_no);
            legacy.push(LegacyNote {
                line: line_no,
                rule: "submit_time missing".into(),
            });
        }
        if let Err(err) = check {
            // A missing submit_time on a sent row is the legacy warning above.
            // Any other check failure on that same line is still reported.
            if !(omitted_time && is_missing_submit_time_check(&err)) {
                legacy.push(LegacyNote {
                    line: line_no,
                    rule: err,
                });
            }
        }
        for rule in ledger_body_problems(&decoded.value) {
            legacy.push(LegacyNote {
                line: line_no,
                rule,
            });
        }
        rows.push(decoded.value);
    }
    Ok(LedgerRead {
        rows,
        legacy_submit_time,
        legacy,
    })
}

/// Parse JSONL (blank lines ignored). Errors name the 1-based line.
pub fn parse_ledger(text: &str) -> anyhow::Result<Vec<Row>> {
    Ok(read_ledger(text)?.rows)
}

/// Current state: last row per `link` wins; sorted by (submit_time, link), prepared (no time) last.
pub fn current_rows(rows: &[Row]) -> Vec<Row> {
    let mut latest: std::collections::BTreeMap<&str, &Row> = std::collections::BTreeMap::new();
    for r in rows {
        latest.insert(link_key(&r.link), r);
    }
    let mut v: Vec<Row> = latest.into_values().cloned().collect();
    v.sort_by(|a, b| {
        let key = |r: &Row| {
            let instant = r
                .submit_time
                .as_deref()
                .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
                .map(|d| d.timestamp());
            (instant.is_none(), instant, r.link.clone())
        };
        key(a).cmp(&key(b))
    });
    v
}

/// Export text for the submit time: the time, "unknown", else `none`.
fn time_cell<'a>(r: &'a Row, none: &'a str) -> &'a str {
    match (r.submit_time(), &r.submit_time) {
        (Some(SubmitTime::Known(_)), Some(t)) => t,
        (Some(_), _) => "unknown",
        (None, _) => none,
    }
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn export_csv(rows: &[Row]) -> String {
    let mut s = String::from("company,role,link,apply_url,status,submit_time,cv_version\n");
    for r in current_rows(rows) {
        let f = [
            r.company.as_str(),
            r.role.as_str(),
            r.link.as_str(),
            r.apply_url.as_deref().unwrap_or(""),
            r.status.as_str(),
            time_cell(&r, ""),
            r.cv_version.as_str(),
        ];
        s.push_str(&f.iter().map(|x| csv_field(x)).collect::<Vec<_>>().join(","));
        s.push('\n');
    }
    s
}

fn md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\n', '\r'], " ")
}

pub fn export_markdown(rows: &[Row]) -> String {
    let mut s = String::from(
        "| Company | Role | Status | Submitted | CV version | Link | Apply |\n|---|---|---|---|---|---|---|\n",
    );
    for r in current_rows(rows) {
        s.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} |\n",
            md_cell(&r.company),
            md_cell(&r.role),
            r.status.as_str(),
            md_cell(time_cell(&r, "—")),
            md_cell(&r.cv_version),
            md_cell(&r.link),
            md_cell(r.apply_url.as_deref().unwrap_or("—")),
        ));
    }
    s
}

/// Row with surrounding whitespace trimmed and the link reduced to its identity
/// key, so cosmetic variants of the same state compare equal.
fn same_state_key(r: &Row) -> Row {
    let t = |s: &str| s.trim().to_string();
    Row {
        company: t(&r.company),
        role: t(&r.role),
        link: link_key(r.link.trim()).to_string(),
        apply_url: r
            .apply_url
            .as_deref()
            .map(|u| t(u).trim_end_matches('/').to_string()),
        status: r.status,
        submit_time: r.submit_time.as_deref().map(t),
        submit_time_unknown: r.submit_time_unknown,
        cv_version: t(&r.cv_version),
        ksp_id: r.ksp_id.as_deref().map(t),
    }
}

/// Open a JSONL store for appending. If the file is non-empty and its last
/// byte is not a newline (for example after a hand edit), write one first so
/// the next row starts on its own line.
pub(crate) fn open_jsonl_append(path: &Path) -> anyhow::Result<std::fs::File> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)?;
    if f.metadata()?.len() > 0 {
        f.seek(SeekFrom::End(-1))?;
        let mut last = [0u8; 1];
        f.read_exact(&mut last)?;
        if last[0] != b'\n' {
            f.write_all(b"\n")?;
        }
    }
    Ok(f)
}

/// Append one validated row. A row equal to an existing one (ignoring surrounding
/// whitespace and a trailing slash or `/application` on the link) is refused with an
/// error (CLI exit 1), never written twice. No file lock: one writer at a time.
pub(crate) fn append_row(path: &Path, r: &Row) -> anyhow::Result<()> {
    use std::io::Write;
    validate_row(r)?;
    if link_key(&r.link) != r.link.trim_end_matches('/') {
        anyhow::bail!("link must be the canonical posting URL; put the form URL in apply_url");
    }
    let existing = match std::fs::read_to_string(path) {
        Ok(t) => parse_ledger(&t)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    let key = same_state_key(r);
    if existing.iter().any(|x| same_state_key(x) == key) {
        anyhow::bail!("identical row already in ledger for {}", r.link);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = open_jsonl_append(path)?;
    writeln!(f, "{}", serde_json::to_string(r)?)?;
    Ok(())
}

/// Replace `path` atomically: write a temp file in the same directory, flush
/// it to disk, then rename it over `path`. A reader sees the old or the new
/// file, never a half-written one; on error the temp file is removed.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("no file name in {}", path.display()))?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = dir.join(format!(
        ".{}.tmp-{}-{nanos}",
        name.to_string_lossy(),
        std::process::id()
    ));
    let result = (|| -> anyhow::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Write `applications.csv` + `applications.md` into `dir` (byte-identical on re-run).
pub fn write_exports(rows: &[Row], dir: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    write_atomic(&dir.join("applications.csv"), export_csv(rows).as_bytes())?;
    write_atomic(
        &dir.join("applications.md"),
        export_markdown(rows).as_bytes(),
    )?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../fixtures/application-ledger-sample.jsonl");

    fn row(link: &str, status: &str, t: Option<&str>) -> String {
        let t = t
            .map(|s| format!("\"{s}\""))
            .unwrap_or_else(|| "null".into());
        format!(
            r#"{{"company":"Acme Fictional","role":"Engineer, Widgets","link":"{link}","status":"{status}","submit_time":{t},"cv_version":"cv-sample-1"}}"#
        )
    }

    #[test]
    fn sample_fixture_parses_to_nonempty_rows() {
        let rows = parse_ledger(SAMPLE).expect("sample valid");
        assert!(rows.len() >= 3, "empty parse must fail this test");
        assert_eq!(rows[0].company, "Northwind Fictional AB");
    }

    #[test]
    fn rejects_unknown_status() {
        let err = parse_ledger(&row(
            "https://example.test/j/1",
            "ghosted",
            Some("2026-10-26T18:59:00+01:00"),
        ))
        .unwrap_err();
        assert!(err.to_string().contains("line 1"), "{err}");
    }

    #[test]
    fn rejects_missing_offset_and_accepts_rfc3339_offsets() {
        let bare = row(
            "https://example.test/j/1",
            "submitted",
            Some("2026-10-26T18:59:00"),
        );
        let read = read_ledger(&bare).unwrap();
        assert!(
            read.legacy
                .iter()
                .any(|n| n.line == 1 && n.rule.contains("RFC 3339")),
            "{:?}",
            read.legacy
        );
        let stored: Row = serde_json::from_str(&bare).unwrap();
        assert!(validate_row(&stored).is_err());
        for t in [
            "2026-07-01T10:00:00+02:00",
            "2026-10-26T18:59:00+05:30",
            "2026-03-15T12:00:00-05:00",
            "2026-10-26T18:59:00Z",
            "2026-10-26T18:59:00z",
        ] {
            assert!(
                parse_ledger(&row("https://example.test/j/1", "submitted", Some(t))).is_ok(),
                "{t}"
            );
        }
    }

    #[test]
    fn submit_time_required_unless_prepared() {
        let r: Row =
            serde_json::from_str(&row("https://example.test/j/1", "submitted", None)).unwrap();
        assert!(validate_row(&r).is_err());
        assert!(parse_ledger(&row("https://example.test/j/1", "prepared", None)).is_ok());
    }

    #[test]
    fn rejects_unknown_fields_and_non_https_link() {
        let extra = r#"{"company":"A","role":"R","link":"https://x.test/1","status":"prepared","submit_time":null,"cv_version":"v","phone":"000"}"#;
        assert!(parse_ledger(extra).is_err());
        let http = row("http://example.test/j/1", "prepared", None);
        let read = read_ledger(&http).unwrap();
        assert!(
            read.legacy.iter().any(|n| n.rule.contains("https URL")),
            "{:?}",
            read.legacy
        );
        let stored: Row = serde_json::from_str(&http).unwrap();
        assert!(validate_row(&stored).is_err());
        let blank = r#"{"company":"A","role":" ","link":"https://x.test/1","status":"prepared","submit_time":null,"cv_version":"v"}"#;
        let read = read_ledger(blank).unwrap();
        assert!(
            read.legacy
                .iter()
                .any(|n| n.rule == "role must not be blank"),
            "{:?}",
            read.legacy
        );
        let stored: Row = serde_json::from_str(blank).unwrap();
        assert!(validate_row(&stored).is_err());
    }

    #[test]
    fn later_row_for_same_link_supersedes() {
        let text = format!(
            "{}\n{}\n",
            row(
                "https://example.test/j/1",
                "submitted",
                Some("2026-10-26T18:59:00+01:00")
            ),
            row(
                "https://example.test/j/1",
                "rejected",
                Some("2026-10-26T18:59:00+01:00")
            )
        );
        let cur = current_rows(&parse_ledger(&text).unwrap());
        assert_eq!(cur.len(), 1);
        assert_eq!(cur[0].status, Status::Rejected);
    }

    #[test]
    fn current_rows_sort_by_instant_not_string() {
        // 01:00+02:00 (23:00Z) is earlier than 00:30+01:00 (23:30Z) though it sorts later as a string
        let text = format!(
            "{}\n{}\n",
            row(
                "https://example.test/j/a",
                "submitted",
                Some("2026-10-25T00:30:00+01:00")
            ),
            row(
                "https://example.test/j/b",
                "submitted",
                Some("2026-10-25T01:00:00+02:00")
            )
        );
        let cur = current_rows(&parse_ledger(&text).unwrap());
        assert_eq!(cur[0].link, "https://example.test/j/b");
    }

    #[test]
    fn apply_url_is_optional_and_must_be_https() {
        let with = r#"{"company":"A","role":"R","link":"https://x.test/j/1","apply_url":"https://x.test/j/1/application","status":"prepared","submit_time":null,"cv_version":"v"}"#;
        let rows = parse_ledger(with).unwrap();
        assert_eq!(
            rows[0].apply_url.as_deref(),
            Some("https://x.test/j/1/application")
        );
        let bad = with.replace("\"apply_url\":\"https://", "\"apply_url\":\"http://");
        let read = read_ledger(&bad).unwrap();
        assert!(
            read.legacy
                .iter()
                .any(|n| n.rule.contains("apply_url must be an https URL")),
            "{:?}",
            read.legacy
        );
        let stored: Row = serde_json::from_str(&bad).unwrap();
        assert!(validate_row(&stored).is_err());
        // absent apply_url is not serialised, so pre-apply_url rows round-trip byte-for-byte
        let line = row("https://example.test/j/1", "prepared", None);
        let r = &parse_ledger(&line).unwrap()[0];
        assert_eq!(serde_json::to_string(r).unwrap(), line);
    }

    #[test]
    fn application_suffix_row_is_superseded_by_canonical_link_row() {
        let text = format!(
            "{}\n{}\n",
            row(
                "https://jobs.example.test/acme/1/application",
                "submitted",
                Some("2026-10-26T18:59:00+01:00")
            ),
            r#"{"company":"Acme Fictional","role":"Engineer, Widgets","link":"https://jobs.example.test/acme/1","apply_url":"https://jobs.example.test/acme/1/application","status":"submitted","submit_time":"2026-10-26T18:59:00+01:00","cv_version":"cv-sample-1"}"#
        );
        let cur = current_rows(&parse_ledger(&text).unwrap());
        assert_eq!(cur.len(), 1, "{cur:?}");
        assert_eq!(cur[0].link, "https://jobs.example.test/acme/1");
        assert!(cur[0].apply_url.is_some());
    }

    #[test]
    fn append_refuses_application_suffix_in_link() {
        let dir = tempfile::tempdir().unwrap();
        let r: Row = serde_json::from_str(&row(
            "https://example.test/j/9/application",
            "submitted",
            Some("2026-10-26T20:08:00+01:00"),
        ))
        .unwrap();
        let err = append_row(&dir.path().join("l.jsonl"), &r).unwrap_err();
        assert!(err.to_string().contains("apply_url"), "{err}");
    }

    #[test]
    fn exports_carry_apply_url_column() {
        let rows = parse_ledger(SAMPLE).unwrap();
        let csv = export_csv(&rows);
        assert!(
            csv.starts_with("company,role,link,apply_url,status,submit_time,cv_version\n"),
            "{csv}"
        );
        assert!(csv.contains("https://jobs.example.test/northwind/1001/apply"));
        let md = export_markdown(&rows);
        assert!(
            md.contains("| Company | Role | Status | Submitted | CV version | Link | Apply |"),
            "{md}"
        );
    }

    #[test]
    fn legacy_unknown_is_the_only_unknown_cv_marker() {
        let mk = |cv: &str| {
            format!(
                r#"{{"company":"A","role":"R","link":"https://x.test/1","status":"rejected","submit_time":"2026-09-04T17:12:00+02:00","cv_version":"{cv}"}}"#
            )
        };
        assert!(parse_ledger(&mk(LEGACY_UNKNOWN_CV)).is_ok());
        assert_eq!(LEGACY_UNKNOWN_CV, "legacy-unknown");
        for ad_hoc in [
            "unknown", "Unknown", "n/a", "none", "?", "-", "legacy", "tbd",
        ] {
            let read = read_ledger(&mk(ad_hoc)).unwrap();
            assert!(
                read.legacy
                    .iter()
                    .any(|n| n.rule.contains("legacy-unknown")),
                "{ad_hoc}: {:?}",
                read.legacy
            );
            let stored: Row = serde_json::from_str(&mk(ad_hoc)).unwrap();
            assert!(validate_row(&stored).is_err(), "{ad_hoc}");
        }
    }

    #[test]
    fn append_after_legacy_rejected_without_submit_time_keeps_the_old_line() {
        let legacy = row("https://jobs.example.test/pebble/1", "rejected", None);
        let omitted = {
            let mut v: serde_json::Value = serde_json::from_str(&legacy).unwrap();
            v.as_object_mut().unwrap().remove("submit_time");
            serde_json::to_string(&v).unwrap()
        };
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("l.jsonl");
        let body = format!("{legacy}\n\n{omitted}\n");
        std::fs::write(&p, &body).unwrap();
        let fresh: Row = serde_json::from_str(&row(
            "https://jobs.example.test/quarry/2",
            "submitted",
            Some("2026-10-26T18:59:00+01:00"),
        ))
        .unwrap();
        append_row(&p, &fresh).unwrap_or_else(|e| panic!("history blocked append: {e}"));
        let after = std::fs::read_to_string(&p).unwrap();
        assert!(
            after.starts_with(&body),
            "old rows were rewritten:\n{after}"
        );
        let read = read_ledger(&after).unwrap();
        assert_eq!(read.legacy_submit_time, vec![1, 3]);
        assert_eq!(
            legacy_submit_time_warning(1),
            "warning: line 1: legacy: submit_time missing"
        );
        assert!(legacy_submit_time_failure(&[1, 3])
            .unwrap()
            .contains("legacy: submit_time missing"));
        assert!(legacy_submit_time_failure(&[]).is_none());
        let cur = current_rows(&read.rows);
        assert!(cur
            .iter()
            .any(|r| r.link == "https://jobs.example.test/quarry/2"));
        assert!(matches!(
            cur.iter()
                .find(|r| r.link.contains("pebble"))
                .unwrap()
                .submit_time(),
            Some(SubmitTime::Unknown)
        ));
    }

    #[test]
    fn unparseable_json_still_blocks_append_and_a_bad_new_row_is_not_written() {
        let legacy = row("https://jobs.example.test/pebble/1", "rejected", None);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("l.jsonl");
        let broken = "{not json\n";
        std::fs::write(&p, broken).unwrap();
        let fresh: Row = serde_json::from_str(&row(
            "https://jobs.example.test/quarry/2",
            "submitted",
            Some("2026-10-26T18:59:00+01:00"),
        ))
        .unwrap();
        let err = append_row(&p, &fresh).unwrap_err();
        assert!(err.to_string().contains("line 1"), "{err}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), broken);

        let body = format!("{legacy}\n");
        std::fs::write(&p, &body).unwrap();
        let bad: Row = serde_json::from_str(&legacy).unwrap();
        let err = append_row(&p, &bad).unwrap_err();
        assert!(err.to_string().contains("submit_time"), "{err}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), body);
    }

    #[test]
    fn later_stage_for_the_same_link_supersedes_a_legacy_row() {
        let legacy = row("https://jobs.example.test/pebble/1", "rejected", None);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("l.jsonl");
        let body = format!("{legacy}\n");
        std::fs::write(&p, &body).unwrap();
        let later: Row = serde_json::from_str(&row(
            "https://jobs.example.test/pebble/1",
            "withdrawn",
            None,
        ))
        .unwrap();
        append_row(&p, &later).unwrap();
        let after = std::fs::read_to_string(&p).unwrap();
        assert!(after.starts_with(&body), "old row was rewritten:\n{after}");
        let cur = current_rows(&parse_ledger(&after).unwrap());
        assert_eq!(cur.len(), 1);
        assert_eq!(cur[0].status, Status::Withdrawn);
        assert!(read_ledger(&after).unwrap().legacy_submit_time == vec![1]);
    }

    #[test]
    fn legacy_sent_rows_read_as_unknown_but_new_writes_stay_strict() {
        assert!(parse_ledger(&row("https://example.test/j/1", "withdrawn", None)).is_ok());
        assert!(parse_ledger(&row(
            "https://example.test/j/1",
            "withdrawn",
            Some("2026-09-06T16:55:00+02:00")
        ))
        .is_ok());
        for st in ["submitted", "interview", "rejected", "silent-closed"] {
            let rows = parse_ledger(&row("https://example.test/j/1", st, None))
                .unwrap_or_else(|e| panic!("{st}: {e}"));
            assert_eq!(rows[0].submit_time(), Some(SubmitTime::Unknown), "{st}");
            assert!(
                export_csv(&rows).contains(&format!(",{st},unknown,cv-sample-1")),
                "{st}"
            );
            let r: Row = serde_json::from_str(&row("https://example.test/j/1", st, None)).unwrap();
            let dir = tempfile::tempdir().unwrap();
            let err = append_row(&dir.path().join("l.jsonl"), &r).unwrap_err();
            assert!(
                err.to_string().contains("submit_time_unknown"),
                "{st}: {err}"
            );
        }
        let text = format!(
            "{}\n{}\n",
            row("https://example.test/j/w", "withdrawn", None),
            row(
                "https://example.test/j/s",
                "submitted",
                Some("2026-09-06T16:55:00+02:00")
            )
        );
        let rows = parse_ledger(&text).unwrap();
        let csv = export_csv(&rows);
        assert!(
            csv.lines()
                .last()
                .unwrap()
                .contains(",withdrawn,,cv-sample-1"),
            "{csv}"
        );
        assert_eq!(current_rows(&rows)[1].link, "https://example.test/j/w");
    }

    fn unknown_time_row(status: &str, time: &str, flag: &str) -> String {
        format!(
            r#"{{"company":"Acme Fictional","role":"Engineer, Widgets","link":"https://example.test/j/u","status":"{status}","submit_time":{time},"submit_time_unknown":{flag},"cv_version":"legacy-unknown"}}"#
        )
    }

    #[test]
    fn sent_status_with_unknown_time_is_representable_and_exported_as_unknown() {
        for st in ["submitted", "interview", "rejected", "silent-closed"] {
            let rows = parse_ledger(&unknown_time_row(st, "null", "true"))
                .unwrap_or_else(|e| panic!("{st}: {e}"));
            assert_eq!(rows[0].submit_time_unknown, Some(true));
            assert!(
                export_csv(&rows).contains(&format!(",{st},unknown,legacy-unknown")),
                "{st}"
            );
            assert!(
                export_markdown(&rows).contains(&format!("| {st} | unknown |")),
                "{st}"
            );
        }
    }

    #[test]
    fn submit_time_unknown_is_strict() {
        // flag with a time, flag on statuses that already allow null, and explicit false are refused on write
        for (line, needle) in [
            (
                unknown_time_row("rejected", "\"2026-09-04T17:12:00+02:00\"", "true"),
                "needs submit_time null",
            ),
            (
                unknown_time_row("prepared", "null", "true"),
                "only for sent statuses",
            ),
            (
                unknown_time_row("withdrawn", "null", "true"),
                "only for sent statuses",
            ),
            (
                unknown_time_row("rejected", "null", "false"),
                "either true or absent",
            ),
        ] {
            let read = read_ledger(&line).unwrap();
            assert!(
                read.legacy.iter().any(|n| n.rule.contains(needle)),
                "{needle}: {:?}",
                read.legacy
            );
            let stored: Row = serde_json::from_str(&line).unwrap();
            assert!(validate_row(&stored).is_err(), "{needle}");
        }
    }

    #[test]
    fn stored_rule_fixture_warns_every_rule_and_a_valid_append_still_writes() {
        let text = include_str!("../fixtures/ledger-legacy-rules.jsonl");
        let read = read_ledger(text).unwrap();
        for needle in [
            "company must not be blank",
            "role must not be blank",
            "cv_version must not be blank",
            "legacy-unknown",
            "link must be an https URL",
            "apply_url must be an https URL",
            "RFC 3339",
            "either true or absent",
            "needs submit_time null",
            "only for sent statuses",
            "submit_time missing",
        ] {
            assert!(
                read.legacy.iter().any(|n| n.rule.contains(needle)),
                "{needle}: {:?}",
                read.legacy
            );
        }
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("ledger.jsonl");
        std::fs::write(&p, text).unwrap();
        let before = std::fs::read(&p).unwrap();
        let bad: Row =
            serde_json::from_str(&row("http://jobs.example.test/new", "prepared", None)).unwrap();
        assert!(append_row(&p, &bad).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), before);
        let good: Row = serde_json::from_str(&row(
            "https://jobs.example.test/quarry/9",
            "submitted",
            Some("2026-10-26T18:59:00+01:00"),
        ))
        .unwrap();
        append_row(&p, &good).unwrap();
        let after = std::fs::read_to_string(&p).unwrap();
        assert!(after.starts_with(text));
        assert!(after.contains("quarry/9"));
    }

    #[test]
    fn legacy_submit_time_still_reports_other_check_errors() {
        let missing = r#"{"company":"Pebble Sample","role":"Widget Engineer","link":"http://jobs.example.test/pebble/1","status":"rejected","submit_time":null,"cv_version":"unknown"}"#;
        let read = read_ledger(missing).unwrap();
        assert!(
            read.legacy
                .iter()
                .any(|n| n.line == 1 && n.rule == "submit_time missing"),
            "{:?}",
            read.legacy
        );
        assert!(
            read.legacy.iter().any(|n| n.rule.contains("https URL")),
            "{:?}",
            read.legacy
        );
        assert!(
            read.legacy
                .iter()
                .any(|n| n.rule.contains("legacy-unknown")),
            "{:?}",
            read.legacy
        );
        let bad_time = row(
            "https://jobs.example.test/pebble/2",
            "submitted",
            Some("2026-10-26T18:59:00"),
        );
        let read = read_ledger(&bad_time).unwrap();
        assert!(
            read.legacy.iter().any(|n| n.rule.contains("RFC 3339")),
            "{:?}",
            read.legacy
        );
        assert!(
            !read.legacy.iter().any(|n| n.rule == "submit_time missing"),
            "a bad timestamp is not the missing-time rule: {:?}",
            read.legacy
        );
        assert!(is_missing_submit_time_check(
            "submit_time is required when status is rejected (if it was never recorded, set submit_time_unknown: true)"
        ));
        assert!(!is_missing_submit_time_check(
            "submit_time_unknown is either true or absent"
        ));
    }

    #[test]
    fn a_made_up_time_is_never_required() {
        for st in [
            "prepared",
            "submitted",
            "interview",
            "rejected",
            "withdrawn",
            "silent-closed",
        ] {
            let plain = row("https://example.test/j/1", st, None);
            let flagged = unknown_time_row(st, "null", "true");
            assert!(
                parse_ledger(&plain).is_ok() || parse_ledger(&flagged).is_ok(),
                "{st} needs a time"
            );
        }
    }

    #[test]
    fn append_refuses_whitespace_and_trailing_slash_variants_of_the_same_row() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("l.jsonl");
        let r: Row = serde_json::from_str(&row(
            "https://example.test/j/9",
            "submitted",
            Some("2026-10-26T20:08:00+01:00"),
        ))
        .unwrap();
        append_row(&p, &r).unwrap();
        let mut v = r.clone();
        v.link.push('/');
        v.role = format!(" {} ", v.role);
        assert!(
            append_row(&p, &v).is_err(),
            "variant appended as a new state"
        );
        assert_eq!(std::fs::read_to_string(&p).unwrap().lines().count(), 1);
    }

    const SCHEMA: &str = include_str!("../schemas/application-ledger-row.schema.json");

    fn str_array(v: &serde_json::Value) -> Vec<&str> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect()
    }

    /// Every field Rust can write is in the schema, and nothing else.
    fn assert_schema_keys_match_rust(props: &serde_json::Map<String, serde_json::Value>) {
        let full = r#"{"company":"A","role":"R","link":"https://x.test/1","apply_url":"https://x.test/1/application","status":"rejected","submit_time":null,"submit_time_unknown":true,"cv_version":"v","ksp_id":"KSP-7"}"#;
        let full: serde_json::Value =
            serde_json::to_value(&parse_ledger(full).unwrap()[0]).unwrap();
        let mut rust_keys: Vec<_> = full.as_object().unwrap().keys().cloned().collect();
        let mut schema_keys: Vec<_> = props.keys().cloned().collect();
        rust_keys.sort();
        schema_keys.sort();
        assert_eq!(rust_keys, schema_keys);
    }

    /// Status enum == Rust Status.
    fn assert_status_enum_matches_rust(props: &serde_json::Map<String, serde_json::Value>) {
        let all = [
            Status::Prepared,
            Status::Submitted,
            Status::Interview,
            Status::Rejected,
            Status::Withdrawn,
            Status::SilentClosed,
        ];
        assert_eq!(
            str_array(&props["status"]["enum"]),
            all.iter().map(|s| s.as_str()).collect::<Vec<_>>()
        );
    }

    /// The submit_time pattern agrees with the Rust time check.
    fn assert_time_pattern_agrees(re: &regex::Regex) {
        for (t, ok) in [
            ("2026-10-20T09:15:00+02:00", true),
            ("2026-10-20T09:15:00+05:30", true),
            ("2026-10-20T09:15+02:00", false),
            ("2026-10-20T09:15:00Z", true),
            ("2026-10-20T09:15:00z", true),
        ] {
            assert_eq!(re.is_match(t), ok, "schema {t}");
            assert_eq!(check_submit_time(t).is_ok(), ok, "rust {t}");
        }
    }

    /// One sample line satisfies required + known keys + patterns.
    fn assert_line_fits_schema(line: &str, schema: &serde_json::Value, time_re: &regex::Regex) {
        let props = schema["properties"].as_object().unwrap();
        let link_re = regex::Regex::new(props["link"]["pattern"].as_str().unwrap()).unwrap();
        let v: serde_json::Value = serde_json::from_str(line).unwrap();
        let o = v.as_object().unwrap();
        for k in str_array(&schema["required"]) {
            assert!(o.contains_key(k), "{k} missing: {line}");
        }
        assert!(
            o.keys().all(|k| props.contains_key(k)),
            "key not in schema: {line}"
        );
        assert!(link_re.is_match(o["link"].as_str().unwrap()));
        if let Some(t) = o["submit_time"].as_str() {
            assert!(time_re.is_match(t), "{t}");
        }
    }

    fn prepared_row(ksp_id: Option<&str>) -> String {
        let mut line = serde_json::json!({
            "company": "Acme Fictional",
            "role": "Engineer, Widgets",
            "link": "https://example.test/j/ksp",
            "status": "prepared",
            "submit_time": null,
            "cv_version": "cv-sample-1"
        });
        if let Some(id) = ksp_id {
            line["ksp_id"] = serde_json::Value::String(id.to_string());
        }
        line.to_string()
    }

    #[test]
    fn ksp_id_valid_and_absent_pass_validation() {
        let with = parse_ledger(&prepared_row(Some("KSP-7"))).expect("KSP-7");
        assert_eq!(with[0].ksp_id.as_deref(), Some("KSP-7"));
        validate_row(&with[0]).expect("KSP-7 validates");

        let without = parse_ledger(&prepared_row(None)).expect("absent");
        assert_eq!(without[0].ksp_id, None);
        validate_row(&without[0]).expect("absent ksp_id validates");
    }

    #[test]
    fn ksp_id_malformed_fails_validation() {
        for bad in ["ksp-7", "KSP-", "KSP-7a", "JIRA-1", ""] {
            let err = parse_ledger(&prepared_row(Some(bad))).expect_err(bad);
            let msg = err.to_string();
            assert!(
                msg.contains("ksp_id") && msg.contains("^KSP-[0-9]+$"),
                "{bad}: {msg}"
            );
            let mut row = parse_ledger(&prepared_row(None)).unwrap().remove(0);
            row.ksp_id = Some(bad.to_string());
            let err = validate_row(&row).expect_err(bad);
            assert!(err.to_string().contains("ksp_id"), "{bad}: {err}");
        }
    }

    #[test]
    fn omitted_ksp_id_serializes_without_the_field() {
        let row = parse_ledger(&prepared_row(None)).unwrap().remove(0);
        let out = serde_json::to_string(&row).unwrap();
        assert!(!out.contains("ksp_id"), "{out}");
        let value: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(value.get("ksp_id").is_none(), "{value}");
    }

    #[test]
    fn ksp_id_schema_pattern_matches_rust() {
        let schema: serde_json::Value = serde_json::from_str(SCHEMA).unwrap();
        let pattern = schema["properties"]["ksp_id"]["pattern"]
            .as_str()
            .expect("ksp_id pattern");
        assert_eq!(pattern, "^KSP-[0-9]+$");
        let re = regex::Regex::new(pattern).unwrap();
        for (id, ok) in [
            ("KSP-7", true),
            ("KSP-42", true),
            ("ksp-7", false),
            ("KSP-", false),
            ("KSP-7a", false),
            ("JIRA-1", false),
            ("", false),
        ] {
            assert_eq!(re.is_match(id), ok, "schema {id}");
            let mut row = parse_ledger(&prepared_row(None)).unwrap().remove(0);
            row.ksp_id = Some(id.to_string());
            assert_eq!(validate_row(&row).is_ok(), ok, "rust {id}");
        }
        assert!(schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .all(|k| k != "ksp_id"));
    }

    #[test]
    fn schema_matches_rust_rules_and_accepts_the_sample() {
        let schema: serde_json::Value = serde_json::from_str(SCHEMA).unwrap();
        let props = schema["properties"].as_object().unwrap();
        assert_schema_keys_match_rust(props);
        assert_status_enum_matches_rust(props);
        let re = regex::Regex::new(props["submit_time"]["pattern"].as_str().unwrap()).unwrap();
        assert_time_pattern_agrees(&re);
        let lines: Vec<&str> = SAMPLE.lines().filter(|l| !l.trim().is_empty()).collect();
        for line in &lines {
            assert_line_fits_schema(line, &schema, &re);
        }
        assert!(lines.len() >= 3, "sample must not be empty");
    }

    #[test]
    fn csv_export_has_header_and_rows_and_escapes() {
        let rows = parse_ledger(SAMPLE).unwrap();
        let csv = export_csv(&rows);
        assert!(csv.contains("\"Engineer, Widgets\""), "{csv}");
        assert!(csv.lines().count() > 1, "header-only export must fail");
    }

    #[test]
    fn markdown_export_has_table_rows_and_escapes_pipes() {
        let md = export_markdown(&parse_ledger(SAMPLE).unwrap());
        assert!(md.contains("Platform \\| Infra"), "{md}");
        assert!(md.lines().filter(|l| l.starts_with("| ")).count() >= 4);
    }

    #[test]
    fn exports_are_deterministic_regardless_of_input_order() {
        let rows = parse_ledger(SAMPLE).unwrap();
        let mut rev = rows.clone();
        rev.reverse();
        // reversing changes supersede order only for duplicate links; sample has none
        assert_eq!(export_csv(&rows), export_csv(&rows));
        assert_eq!(export_csv(&rows), export_csv(&rev));
        assert_eq!(export_markdown(&rows), export_markdown(&rev));
    }

    #[test]
    fn append_after_missing_final_newline_keeps_rows_apart() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("ledger.jsonl");
        std::fs::write(&p, SAMPLE.trim_end_matches('\n')).unwrap();
        let before = parse_ledger(SAMPLE).unwrap().len();
        let r: Row = serde_json::from_str(&row(
            "https://example.test/j/nl",
            "submitted",
            Some("2026-10-26T20:08:00+01:00"),
        ))
        .unwrap();
        append_row(&p, &r).unwrap();
        let rows = parse_ledger(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(rows.len(), before + 1);
    }

    #[test]
    fn append_validates_and_writes_one_line() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("ledger.jsonl");
        let r: Row = serde_json::from_str(&row(
            "https://example.test/j/9",
            "submitted",
            Some("2026-10-26T20:08:00+01:00"),
        ))
        .unwrap();
        append_row(&p, &r).unwrap();
        append_row(&p, &r).unwrap_err(); // exact duplicate refused (idempotent append)
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert_eq!(parse_ledger(&text).unwrap()[0], r);
        let mut bad = r.clone();
        bad.submit_time = None;
        assert!(append_row(&p, &bad).is_err());
    }

    /// An atomic replace gives each export a new inode (temp file + rename);
    /// an in-place write would truncate the file a reader may have open.
    #[cfg(unix)]
    pub(crate) fn assert_replaced_atomically(dir: &Path, names: &[&str], write: &dyn Fn()) {
        use std::os::unix::fs::MetadataExt;
        write();
        let ino = |n: &str| std::fs::metadata(dir.join(n)).unwrap().ino();
        let before: Vec<u64> = names.iter().map(|n| ino(n)).collect();
        let held = std::fs::read(dir.join(names[0])).unwrap();
        write();
        for (n, b) in names.iter().zip(&before) {
            assert_ne!(ino(n), *b, "{n} was rewritten in place");
        }
        assert_eq!(std::fs::read(dir.join(names[0])).unwrap(), held);
        let left: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| !names.contains(&n.as_str()))
            .collect();
        assert!(left.is_empty(), "temp files left: {left:?}");
    }

    #[cfg(unix)]
    #[test]
    fn write_exports_replaces_files_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let rows = parse_ledger(SAMPLE).unwrap();
        assert_replaced_atomically(
            dir.path(),
            &["applications.csv", "applications.md"],
            &|| write_exports(&rows, dir.path()).unwrap(),
        );
    }

    #[test]
    fn write_exports_twice_is_byte_identical() {
        let dir = tempfile::tempdir().unwrap();
        let rows = parse_ledger(SAMPLE).unwrap();
        write_exports(&rows, dir.path()).unwrap();
        let a = (
            std::fs::read(dir.path().join("applications.csv")).unwrap(),
            std::fs::read(dir.path().join("applications.md")).unwrap(),
        );
        write_exports(&rows, dir.path()).unwrap();
        let b = (
            std::fs::read(dir.path().join("applications.csv")).unwrap(),
            std::fs::read(dir.path().join("applications.md")).unwrap(),
        );
        assert_eq!(a, b);
        assert!(!a.0.is_empty() && !a.1.is_empty());
    }
}
