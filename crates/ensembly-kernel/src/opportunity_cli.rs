//! Opportunity-finder CLI (`apps` and `record apps`).

use anyhow::Result;
use clap::Subcommand;
use std::path::{Path, PathBuf};

#[derive(Subcommand)]
pub enum RecordAppsCmd {
    /// Append one record event per current ledger row. Does not write the ledger.
    Import {
        #[arg(long)]
        ledger: PathBuf,
        #[arg(long)]
        log: PathBuf,
        /// Writer identity; must match the configured ENSEMBLY_WRITER value.
        #[arg(long)]
        writer: String,
        /// Local RFC 3339 time when a row has no submit time. Marked synthetic.
        #[arg(long)]
        at: Option<String>,
    },
    /// Replay the record log and diff it against the ledger. Writes nothing.
    /// Exit 1 when a link differs. Exit 2 when the ledger or the log cannot be read.
    Compare {
        #[arg(long)]
        ledger: PathBuf,
        #[arg(long)]
        log: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum AppsCmd {
    /// Company audit store (scam-risk / due-diligence gate before packs and applications)
    Audit {
        /// Audit store JSONL (default data/local/applications/company-audits.jsonl; local-only)
        #[arg(long)]
        store: Option<PathBuf>,
        #[command(subcommand)]
        sub: AuditCmd,
    },
    /// Validate every line; print row count and current-state count.
    /// A stored sent row that omits `submit_time` is a warning. `--strict` exits 1.
    Validate {
        /// Exit 1 when a stored sent row omits submit_time
        #[arg(long)]
        strict: bool,
    },
    /// Append one validated row (identical row refused)
    Append {
        #[arg(long)]
        company: String,
        #[arg(long)]
        role: String,
        /// Canonical posting URL (not the form URL)
        #[arg(long)]
        link: String,
        /// Optional application-form URL (e.g. …/application)
        #[arg(long)]
        apply_url: Option<String>,
        /// prepared|submitted|interview|rejected|withdrawn|silent-closed
        #[arg(long)]
        status: String,
        /// RFC 3339 with numeric offset or Z (omit only for prepared)
        #[arg(long)]
        submit_time: Option<String>,
        /// Sent, but the time was never recorded (submit_time stays null)
        #[arg(long, default_value_t = false)]
        submit_time_unknown: bool,
        #[arg(long)]
        cv_version: String,
    },
    /// Seal a pre-existing ledger or audit file after the operator names its sha256.
    /// A missing seal stays refused on append. This does not replace a seal that exists.
    AdoptSeal {
        /// Ledger JSONL to seal. Mutually exclusive with --store.
        #[arg(long, conflicts_with = "store")]
        ledger: Option<PathBuf>,
        /// Company-audit JSONL to seal. Mutually exclusive with --ledger.
        #[arg(long, conflicts_with = "ledger")]
        store: Option<PathBuf>,
        /// sha256 of the current file bytes, 64 hex characters.
        #[arg(long)]
        sha256: String,
        /// Why these bytes are being adopted. Required. One line.
        #[arg(long)]
        reason: String,
    },
    /// Write applications.csv + applications.md (byte-identical on re-run), or TRACKER.md with --tracker
    Export {
        /// Output dir (default data/local/applications/exports)
        #[arg(long)]
        out_dir: Option<PathBuf>,
        /// Write only TRACKER.md (ledger state joined with a side file), atomically
        #[arg(long)]
        tracker: bool,
        /// Side file keyed by canonical link: Posted, Lane, Linear, Trello, Pack (.md hand tracker, .jsonl or .csv)
        #[arg(long, requires = "tracker")]
        join: Option<PathBuf>,
        /// Extra rows for the "Prepared, not submitted" section (.md, .jsonl or .csv)
        #[arg(long, requires = "tracker")]
        prepared: Option<PathBuf>,
        /// Header time "YYYY-MM-DD HH:MM" (default: now, local time)
        #[arg(long, requires = "tracker")]
        stamp: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum AuditCmd {
    /// Validate every line (or a FILE instead of the store); print counts.
    /// A stored row that breaks a newer rule warns and still exits 0.
    Validate {
        /// Validate this JSONL file instead of the store
        file: Option<PathBuf>,
        /// Exit 1 when any stored row breaks a newer per-row rule
        #[arg(long)]
        strict: bool,
    },
    /// Append audits from a JSONL FILE ('-' = stdin): all lines validated first; rows already stored are skipped
    Append { file: PathBuf },
    /// Write company-audits.csv + .md (byte-identical on re-run)
    Export {
        /// Output dir (default data/local/applications/exports)
        #[arg(long)]
        out_dir: Option<PathBuf>,
    },
    /// Print JSON status for a company name or domain; exit 0 pass, 3 = flag (not approvable), 4 block, 5 unaudited or stale.
    /// A stored row that breaks a newer rule warns on stderr and does not change that exit code.
    Status {
        query: String,
        /// Evaluate staleness at this RFC 3339 time instead of now (tests/replays)
        #[arg(long)]
        now: Option<String>,
        /// Exit 1 when any stored row breaks a newer per-row rule (no status JSON)
        #[arg(long)]
        strict: bool,
    },
}
fn read_side(p: Option<&std::path::Path>) -> Result<ensembly_kernel::tracker::Side> {
    use ensembly_kernel::tracker as tr;
    let Some(p) = p else {
        return Ok(tr::Side::default());
    };
    let text =
        std::fs::read_to_string(p).map_err(|e| anyhow::anyhow!("read {}: {e}", p.display()))?;
    tr::parse_side(&text, tr::SideFormat::from_path(p))
        .map_err(|e| anyhow::anyhow!("{}: {e}", p.display()))
}

/// `apps export --tracker`: TRACKER.md into `dir`, replaced atomically.
fn export_tracker(
    rows: &[ensembly_kernel::application_ledger::Row],
    dir: &std::path::Path,
    join: Option<&std::path::Path>,
    prepared: Option<&std::path::Path>,
    stamp: Option<String>,
) -> Result<()> {
    use ensembly_kernel::tracker as tr;
    let side = read_side(join)?;
    let extra = read_side(prepared)?;
    let t = tr::build(rows, &side, &extra.rows);
    let stamp = stamp.unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d %H:%M").to_string());
    std::fs::create_dir_all(dir)?;
    tr::write_atomic(
        &dir.join(tr::TRACKER_FILE),
        tr::render(&t, &stamp).as_bytes(),
    )?;
    println!(
        "{}",
        tr::summary(&t, side.rows.len(), tr::current_rows(rows).len())
    );
    Ok(())
}

fn read_file(p: &PathBuf) -> Result<String> {
    std::fs::read_to_string(p).map_err(|e| anyhow::anyhow!("read {}: {e}", p.display()))
}

fn report_ledger_legacy(
    read: &ensembly_kernel::application_ledger::LedgerRead,
    strict: bool,
) -> Result<()> {
    use ensembly_kernel::application_ledger as al;
    for note in &read.legacy {
        eprintln!("{}", al::legacy_rule_warning(note.line, &note.rule));
    }
    if !strict {
        return Ok(());
    }
    let mut parts = Vec::new();
    if let Some(msg) = al::legacy_submit_time_failure(&read.legacy_submit_time) {
        parts.push(msg);
    }
    for note in read
        .legacy
        .iter()
        .filter(|n| n.rule != "submit_time missing")
    {
        parts.push(format!("legacy: {} on line {}", note.rule, note.line));
    }
    if !parts.is_empty() {
        anyhow::bail!("{}", parts.join("; "));
    }
    Ok(())
}

/// Print legacy submit-time warnings when the file reads. A missing file or a
/// real parse error is left to the command that owns that exit code.
fn note_ledger_legacy(path: &Path) -> Result<()> {
    use ensembly_kernel::application_ledger as al;
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(());
    };
    let Ok(read) = al::read_ledger(&text) else {
        return Ok(());
    };
    report_ledger_legacy(&read, false)
}

fn read_ledger_rows(
    path: &Path,
    strict: bool,
) -> Result<Vec<ensembly_kernel::application_ledger::Row>> {
    use ensembly_kernel::application_ledger as al;
    let text = read_file(&path.to_path_buf())?;
    let read = al::read_ledger(&text)?;
    report_ledger_legacy(&read, strict)?;
    Ok(read.rows)
}

pub fn cmd_apps(ledger: Option<PathBuf>, sub: AppsCmd) -> Result<()> {
    use ensembly_kernel::application_ledger as al;
    let ledger = ledger.unwrap_or_else(|| PathBuf::from(al::DEFAULT_LEDGER_PATH));
    match sub {
        AppsCmd::Audit { store, sub } => cmd_audit(store, sub),
        AppsCmd::Validate { strict } => {
            let rows = read_ledger_rows(&ledger, strict)?;
            println!(
                "ok: {} rows, {} current applications",
                rows.len(),
                al::current_rows(&rows).len()
            );
            Ok(())
        }
        AppsCmd::Append {
            company,
            role,
            link,
            apply_url,
            status,
            submit_time,
            submit_time_unknown,
            cv_version,
        } => {
            let status: al::Status = serde_json::from_value(serde_json::Value::String(status))
                .map_err(|e| anyhow::anyhow!("status: {e}"))?;
            let row = al::Row {
                company,
                role,
                link,
                apply_url,
                status,
                submit_time,
                submit_time_unknown: submit_time_unknown.then_some(true),
                cv_version,
                ksp_id: None,
            };
            al::validate_row(&row)?;
            note_ledger_legacy(&ledger)?;
            let writer = ensembly_kernel::KernelWriter::open_ledger(&ledger)?;
            if !ledger.exists() {
                writer.init_ledger()?;
            }
            let receipt = writer.append_ledger(&row)?;
            if receipt.appended {
                println!("appended: {} ({})", row.link, row.status.as_str());
            } else {
                println!("already present: {} ({})", row.link, row.status.as_str());
            }
            Ok(())
        }
        AppsCmd::AdoptSeal {
            ledger,
            store,
            sha256,
            reason,
        } => adopt_seal_cmd(ledger, store, &sha256, &reason),
        AppsCmd::Export {
            out_dir,
            tracker: true,
            join,
            prepared,
            stamp,
        } => {
            let rows = read_ledger_rows(&ledger, false)?;
            let dir = out_dir.unwrap_or_else(|| PathBuf::from(al::DEFAULT_EXPORT_DIR));
            export_tracker(&rows, &dir, join.as_deref(), prepared.as_deref(), stamp)
        }
        AppsCmd::Export { out_dir, .. } => {
            let rows = read_ledger_rows(&ledger, false)?;
            let dir = out_dir.unwrap_or_else(|| PathBuf::from(al::DEFAULT_EXPORT_DIR));
            al::write_exports(&rows, &dir)?;
            println!(
                "exported {} applications to {}",
                al::current_rows(&rows).len(),
                dir.display()
            );
            Ok(())
        }
    }
}

fn read_audit_store(store: &PathBuf) -> Result<ensembly_kernel::company_audit::AuditStore> {
    use ensembly_kernel::company_audit as ca;
    match std::fs::read_to_string(store) {
        Ok(t) => ca::parse_audit_store(&t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ca::AuditStore::default()),
        Err(e) => Err(anyhow::anyhow!("read {}: {e}", store.display())),
    }
}

fn report_legacy(notes: &[ensembly_kernel::company_audit::LegacyNote], strict: bool) -> Result<()> {
    use ensembly_kernel::company_audit as ca;
    for note in notes {
        eprintln!("{}", ca::legacy_rule_warning(note.line, &note.rule));
    }
    if strict {
        if let Some(msg) = ca::legacy_rules_failure(notes) {
            anyhow::bail!("{msg}");
        }
    }
    Ok(())
}

fn adopt_seal_cmd(
    ledger: Option<PathBuf>,
    store: Option<PathBuf>,
    sha256: &str,
    reason: &str,
) -> Result<()> {
    use ensembly_kernel::application_ledger as al;
    use ensembly_kernel::company_audit as ca;
    use ensembly_kernel::seal_adopt::{adopt_seal, adoption_line};
    let (path, count): (PathBuf, fn(&str) -> anyhow::Result<usize>) = match (ledger, store) {
        (Some(path), None) => (path, |text| {
            let read = al::read_ledger(text)?;
            for note in &read.legacy {
                eprintln!("{}", al::legacy_rule_warning(note.line, &note.rule));
            }
            Ok(read.rows.len())
        }),
        (None, Some(path)) => (path, |text| {
            let read = ca::parse_audit_store(text)?;
            for note in &read.legacy {
                eprintln!("{}", ca::legacy_rule_warning(note.line, &note.rule));
            }
            Ok(read.rows.len())
        }),
        _ => anyhow::bail!("pass exactly one of --ledger or --store"),
    };
    let adoption = adopt_seal(&path, sha256, reason, count)?;
    println!("{}", adoption_line(&adoption));
    Ok(())
}

fn cmd_audit(store: Option<PathBuf>, sub: AuditCmd) -> Result<()> {
    use ensembly_kernel::application_ledger as al;
    use ensembly_kernel::company_audit as ca;
    let store = store.unwrap_or_else(|| PathBuf::from(ca::DEFAULT_AUDIT_PATH));
    match sub {
        AuditCmd::Validate { file, strict } => audit_validate(&store, file, strict),
        AuditCmd::Append { file } => {
            if store.is_file() {
                if let Ok(text) = std::fs::read_to_string(&store) {
                    if let Ok(parsed) = ca::parse_audit_store(&text) {
                        report_legacy(&parsed.legacy, false)?;
                    }
                }
            }
            let text = if file.as_os_str() == "-" {
                let mut t = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut t)?;
                t
            } else {
                read_file(&file)?
            };
            let (n, skipped) = ca::append_audits(&store, &text)?;
            println!("appended {n}, skipped {skipped} already stored");
            Ok(())
        }
        AuditCmd::Export { out_dir } => {
            let parsed = read_audit_store(&store)?;
            report_legacy(&parsed.legacy, false)?;
            let dir = out_dir.unwrap_or_else(|| PathBuf::from(al::DEFAULT_EXPORT_DIR));
            ca::write_exports(&parsed.rows, &dir)?;
            println!(
                "exported {} companies to {}",
                ca::current_audits(&parsed.rows).len(),
                dir.display()
            );
            Ok(())
        }
        AuditCmd::Status { query, now, strict } => audit_status(&store, &query, now, strict),
    }
}

fn audit_validate(store: &PathBuf, file: Option<PathBuf>, strict: bool) -> Result<()> {
    use ensembly_kernel::company_audit as ca;
    let parsed = match file {
        Some(f) => ca::parse_audit_store(&read_file(&f)?)?,
        None => read_audit_store(store)?,
    };
    report_legacy(&parsed.legacy, strict)?;
    println!(
        "ok: {} audits, {} companies",
        parsed.rows.len(),
        ca::current_audits(&parsed.rows).len()
    );
    for i in ca::dangling_reuse(&parsed.rows) {
        eprintln!("warning: audit {} ({}) has a reused_from that names no earlier stored audit of that domain", i + 1, parsed.rows[i].domain);
    }
    Ok(())
}

fn audit_status(store: &PathBuf, query: &str, now: Option<String>, strict: bool) -> Result<()> {
    use ensembly_kernel::company_audit as ca;
    let parsed = read_audit_store(store)?;
    report_legacy(&parsed.legacy, strict)?;
    let rows = parsed.rows;
    let now = match now {
        Some(t) => {
            chrono::DateTime::parse_from_rfc3339(&t).map_err(|e| anyhow::anyhow!("--now: {e}"))?
        }
        None => chrono::Local::now().fixed_offset(),
    };
    let (status, audit) = ca::status_for(&rows, query, now);
    let out = serde_json::json!({
        "query": query,
        "status": status,
        "company": audit.as_ref().map(|a| a.company.clone()),
        "domain": audit.as_ref().map(|a| a.domain.clone()),
        "verdict": audit.as_ref().map(|a| a.effective_verdict()),
        "audited_at": audit.as_ref().map(|a| a.audited_at.clone()),
        "stale_after_days": ca::STALE_AFTER_DAYS,
    });
    println!("{out}");
    std::process::exit(ca::audit_exit_code(status));
}

pub fn cmd_record_apps(cmd: RecordAppsCmd) -> Result<()> {
    match cmd {
        RecordAppsCmd::Import {
            ledger,
            log,
            writer,
            at,
        } => {
            note_ledger_legacy(&ledger)?;
            let at = at.unwrap_or_else(ensembly_schema::record_now_local);
            let receipt = ensembly_kernel::import_ledger(&ledger, &log, &writer, &at)
                .map_err(anyhow::Error::msg)?;
            println!("{}", serde_json::to_string(&receipt)?);
            Ok(())
        }
        RecordAppsCmd::Compare { ledger, log } => {
            note_ledger_legacy(&ledger)?;
            match ensembly_kernel::compare_files(&ledger, &log) {
                Ok(report) => finish_compare(&report),
                Err(err) => {
                    eprintln!("Error: {err}");
                    std::process::exit(2);
                }
            }
        }
    }
}

pub(crate) fn finish_compare(report: &ensembly_schema::CompareReport) -> Result<()> {
    println!("{}", serde_json::to_string(report)?);
    if !report.mismatches.is_empty() {
        std::process::exit(1);
    }
    Ok(())
}
