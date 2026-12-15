//! Backup / restore-dry-run for T1 ops ledger (product path).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use thiserror::Error;

use crate::store::{OpsBundle, OpsStore, StoreError};
use crate::vault::{is_legacy, reseal, seal, unseal, SealedBlob, VaultError};

#[derive(Debug, Error)]
pub enum BackupError {
    #[error("store: {0}")]
    Store(#[from] StoreError),
    #[error("vault: {0}")]
    Vault(#[from] VaultError),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("restore dry-run failed: {0}")]
    DryRun(String),
    #[error("a backup already exists at {0}; move it away or delete it, then retry")]
    LegacyCopyExists(String),
    #[error("a leftover file exists at {0}; move it away or delete it, then retry")]
    TempExists(String),
    #[error("{0} is a symlink; pass the real pack path")]
    SymlinkPack(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupPack {
    pub format: String,
    pub created_at: DateTime<Utc>,
    /// Sealed ops bundle (hybrid pqseal; legacy AES-GCM still reads). Without unlock key, unreadable.
    pub sealed_ops: SealedBlob,
    pub note: String,
}

impl BackupPack {
    /// Written by `create_backup_pack`; `sealed_ops` must be a pqseal envelope.
    pub const FORMAT: &'static str = "ensembly-backup-pack-v2";
    /// Read-only; `vault reseal` upgrades it.
    pub const FORMAT_LEGACY: &'static str = "peram-backup-pack-v1";

    fn open_ops(&self, unlock: &[u8]) -> Result<Vec<u8>, BackupError> {
        match self.format.as_str() {
            Self::FORMAT if is_legacy(&self.sealed_ops) => Err(VaultError::Malformed.into()),
            Self::FORMAT | Self::FORMAT_LEGACY => Ok(unseal(&self.sealed_ops, unlock)?),
            other => Err(BackupError::DryRun(format!("unknown pack format {other}"))),
        }
    }
}

/// Create encrypted backup pack from open ops store.
pub fn create_backup_pack(store: &OpsStore, unlock: &[u8]) -> Result<BackupPack, BackupError> {
    let bundle = store.export_bundle()?;
    let plain = serde_json::to_vec_pretty(&bundle)?;
    let sealed = seal(&plain, unlock)?;
    Ok(BackupPack {
        format: BackupPack::FORMAT.into(),
        created_at: Utc::now(),
        sealed_ops: sealed,
        note: "T1 ops snapshot; unlock required. T2 vault packs are separate (peram-vault).".into(),
    })
}

pub fn write_backup_pack(path: impl AsRef<Path>, pack: &BackupPack) -> Result<(), BackupError> {
    if let Some(parent) = path.as_ref().parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(pack)?;
    fs::write(path, json)?;
    Ok(())
}

pub fn read_backup_pack(path: impl AsRef<Path>) -> Result<BackupPack, BackupError> {
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

/// Restore dry-run: unseal into temp store, verify snapshot loads, **do not** write primary.
pub fn restore_dry_run(
    pack: &BackupPack,
    unlock: &[u8],
) -> Result<RestoreDryRunReport, BackupError> {
    let plain = pack.open_ops(unlock)?;
    let bundle: OpsBundle = serde_json::from_slice(&plain)
        .map_err(|e| BackupError::DryRun(format!("bundle parse: {e}")))?;
    if !crate::store::is_known_ops_bundle_format(&bundle.format) {
        return Err(BackupError::DryRun(format!(
            "unexpected bundle format {}",
            bundle.format
        )));
    }
    let temp = OpsStore::open_in_memory()?;
    temp.import_bundle(&bundle)?;
    let snap = temp
        .load_snapshot()?
        .ok_or_else(|| BackupError::DryRun("no wait_snapshot in pack".into()))?;
    let pending_open = snap
        .pending
        .iter()
        .filter(|p| matches!(p.status, crate::approvals::ApprovalStatus::Pending))
        .count();
    Ok(RestoreDryRunReport {
        ok: true,
        schema_version: bundle.schema_version,
        kv_keys: bundle.kv.len(),
        snapshot_phase: snap.phase,
        open_pending: pending_open,
        message: "restore dry-run OK — primary store not modified".into(),
    })
}

/// Apply restore into a target store (destructive for those keys).
pub fn restore_apply(
    store: &OpsStore,
    pack: &BackupPack,
    unlock: &[u8],
) -> Result<(), BackupError> {
    let plain = pack.open_ops(unlock)?;
    let bundle: OpsBundle = serde_json::from_slice(&plain)?;
    store.import_bundle(&bundle)?;
    Ok(())
}

/// Rewrite a legacy pack as a hybrid pack. The original bytes are kept at
/// `<pack>.legacy-v1.bak` (never overwritten) before the pack is replaced.
pub fn reseal_backup_pack(
    path: impl AsRef<Path>,
    unlock: &[u8],
) -> Result<ResealReport, BackupError> {
    let path = path.as_ref();
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(BackupError::SymlinkPack(path.display().to_string()));
    }
    let raw = fs::read(path)?;
    let mut pack: BackupPack = serde_json::from_slice(&raw)?;
    if pack.format == BackupPack::FORMAT {
        pack.open_ops(unlock)?;
        return Ok(ResealReport {
            pack: path.display().to_string(),
            resealed: false,
            legacy_copy: None,
            suite: pack.sealed_ops.suite,
        });
    }
    pack.open_ops(unlock)?;
    pack.sealed_ops = reseal(&pack.sealed_ops, unlock)?;
    pack.format = BackupPack::FORMAT.into();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    let legacy_copy = path.with_file_name(format!("{name}.legacy-v1.bak"));
    let tmp = path.with_file_name(format!("{name}.reseal.tmp"));
    let perms = meta.permissions();
    write_new(&legacy_copy, &raw, &perms).map_err(|e| exists_or_io(e, &legacy_copy, true))?;
    let json = serde_json::to_string_pretty(&pack)?;
    write_new(&tmp, json.as_bytes(), &perms).map_err(|e| exists_or_io(e, &tmp, false))?;
    fs::rename(&tmp, path)?;
    Ok(ResealReport {
        pack: path.display().to_string(),
        resealed: true,
        legacy_copy: Some(legacy_copy.display().to_string()),
        suite: pack.sealed_ops.suite,
    })
}

fn exists_or_io(e: std::io::Error, path: &Path, legacy_copy: bool) -> BackupError {
    if e.kind() != std::io::ErrorKind::AlreadyExists {
        return e.into();
    }
    let shown = path.display().to_string();
    if legacy_copy {
        BackupError::LegacyCopyExists(shown)
    } else {
        BackupError::TempExists(shown)
    }
}

/// Create `path` (never overwriting), restrict it first, then give it `perms`.
fn write_new(path: &Path, data: &[u8], perms: &fs::Permissions) -> std::io::Result<()> {
    use std::io::Write;
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let mut f = opts.open(path)?;
    f.set_permissions(perms.clone())?;
    f.write_all(data)?;
    f.sync_all()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResealReport {
    pub pack: String,
    pub resealed: bool,
    pub legacy_copy: Option<String>,
    pub suite: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreDryRunReport {
    pub ok: bool,
    pub schema_version: i64,
    pub kv_keys: usize,
    pub snapshot_phase: String,
    pub open_pending: usize,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::{apply_decision, upsert_pending_from_actions, Snapshot};
    use crate::digital_flow::{run_cycle, DigitalFlow};
    use chrono::TimeZone;

    #[test]
    fn backup_restore_dry_run_preserves_closed_bill_gate() {
        let now = Utc.with_ymd_and_hms(2026, 7, 15, 14, 0, 0).unwrap();
        let store = OpsStore::open_in_memory().unwrap();
        let mut snap = upsert_pending_from_actions(
            &[(
                "apply".into(),
                "Apply".into(),
                "job_application_submit".into(),
                true,
            )],
            None,
            now,
        );
        let flow = DigitalFlow::bill_pay("flow-bill_pay", "electric", now);
        let (flow, approval, _) = run_cycle(&flow, "approve", "operator", now).unwrap();
        store.save_flow(&flow).unwrap();
        // merge approval into snap
        snap.pending.push(approval);
        snap.status = crate::approvals::derive_status(&snap.pending);
        store.save_snapshot(&snap).unwrap();

        let pack = create_backup_pack(&store, b"test-unlock").unwrap();
        // wrong key fails
        assert!(restore_dry_run(&pack, b"nope").is_err());
        let report = restore_dry_run(&pack, b"test-unlock").unwrap();
        assert!(report.ok);
        assert!(report.kv_keys >= 1);

        // apply to fresh store and verify bill auth not pending
        let dest = OpsStore::open_in_memory().unwrap();
        restore_apply(&dest, &pack, b"test-unlock").unwrap();
        let loaded = dest.load_snapshot().unwrap().unwrap();
        let bill = loaded
            .pending
            .iter()
            .find(|p| p.id == "auth-flow-bill_pay")
            .expect("bill auth row");
        assert!(matches!(
            bill.status,
            crate::approvals::ApprovalStatus::Approved
        ));
        let open: Vec<_> = crate::approvals::list_pending(&loaded);
        assert!(!open.iter().any(|p| p.id == "auth-flow-bill_pay"));
    }

    #[test]
    fn file_pack_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = OpsStore::open_in_memory().unwrap();
        let now = Utc.with_ymd_and_hms(2026, 7, 15, 12, 0, 0).unwrap();
        store.save_snapshot(&Snapshot::empty(now)).unwrap();
        let pack = create_backup_pack(&store, b"k").unwrap();
        let path = dir.path().join("backup.peram.json");
        write_backup_pack(&path, &pack).unwrap();
        let read = read_backup_pack(&path).unwrap();
        let report = restore_dry_run(&read, b"k").unwrap();
        assert!(report.ok);
    }

    #[test]
    fn approve_then_backup_consistency() {
        let now = Utc.with_ymd_and_hms(2026, 7, 15, 12, 0, 0).unwrap();
        let store = OpsStore::open_in_memory().unwrap();
        let snap = upsert_pending_from_actions(
            &[(
                "x".into(),
                "X".into(),
                "job_application_submit".into(),
                true,
            )],
            None,
            now,
        );
        let snap = apply_decision(&snap, "auth-x", "approve", "op", now).unwrap();
        store.save_snapshot(&snap).unwrap();
        let pack = create_backup_pack(&store, b"k").unwrap();
        let r = restore_dry_run(&pack, b"k").unwrap();
        assert_eq!(r.open_pending, 0);
    }

    fn legacy_pack_in(dir: &Path) -> std::path::PathBuf {
        let path = dir.join("legacy.pack.json");
        fs::write(
            &path,
            include_str!("../tests/fixtures/vault/legacy-pack-v1.json"),
        )
        .unwrap();
        path
    }

    fn dir_entries(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn reseal_never_overwrites_existing_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = legacy_pack_in(dir.path());
        let original = fs::read(&path).unwrap();
        let bak = dir.path().join("legacy.pack.json.legacy-v1.bak");
        fs::write(&bak, b"earlier backup, keep me").unwrap();
        let before = dir_entries(dir.path());

        let err = reseal_backup_pack(&path, b"legacy-fixture-unlock").unwrap_err();
        assert!(matches!(err, BackupError::LegacyCopyExists(_)), "{err}");
        let msg = err.to_string();
        assert!(msg.contains("a backup already exists at"), "{msg}");
        assert!(
            msg.contains("move it away or delete it, then retry"),
            "{msg}"
        );
        assert_eq!(fs::read(&bak).unwrap(), b"earlier backup, keep me");
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(dir_entries(dir.path()), before);
    }

    #[test]
    fn reseal_wrong_passphrase_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = legacy_pack_in(dir.path());
        let original = fs::read(&path).unwrap();
        let before = dir_entries(dir.path());

        let err = reseal_backup_pack(&path, b"wrong").unwrap_err();
        assert!(matches!(err, BackupError::Vault(VaultError::UnlockDenied)));
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(dir_entries(dir.path()), before);
    }

    #[test]
    fn reseal_refuses_leftover_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = legacy_pack_in(dir.path());
        let tmp = dir.path().join("legacy.pack.json.reseal.tmp");
        fs::write(&tmp, b"leftover").unwrap();
        let err = reseal_backup_pack(&path, b"legacy-fixture-unlock").unwrap_err();
        assert!(matches!(err, BackupError::TempExists(_)), "{err}");
        assert_eq!(fs::read(&tmp).unwrap(), b"leftover");
    }

    #[cfg(unix)]
    #[test]
    fn reseal_refuses_symlinked_pack() {
        let dir = tempfile::tempdir().unwrap();
        let real = legacy_pack_in(dir.path());
        let original = fs::read(&real).unwrap();
        let link = dir.path().join("link.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let before = dir_entries(dir.path());

        let err = reseal_backup_pack(&link, b"legacy-fixture-unlock").unwrap_err();
        assert!(matches!(err, BackupError::SymlinkPack(_)), "{err}");
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read(&real).unwrap(), original);
        assert_eq!(dir_entries(dir.path()), before);
    }

    #[cfg(unix)]
    #[test]
    fn reseal_keeps_original_file_mode() {
        use std::os::unix::fs::PermissionsExt;
        for mode in [0o600, 0o640] {
            let dir = tempfile::tempdir().unwrap();
            let path = legacy_pack_in(dir.path());
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            let report = reseal_backup_pack(&path, b"legacy-fixture-unlock").unwrap();
            let mode_of = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode_of(&path), mode);
            assert_eq!(mode_of(Path::new(&report.legacy_copy.unwrap())), mode);
        }
    }

    #[test]
    fn legacy_pack_fixture_restores() {
        let dir = tempfile::tempdir().unwrap();
        let pack = read_backup_pack(legacy_pack_in(dir.path())).unwrap();
        assert!(is_legacy(&pack.sealed_ops));
        assert!(restore_dry_run(&pack, b"legacy-fixture-unlock").unwrap().ok);
    }

    #[test]
    fn reseal_legacy_pack_keeps_copy_and_restores() {
        let dir = tempfile::tempdir().unwrap();
        let path = legacy_pack_in(dir.path());
        let original = fs::read(&path).unwrap();
        assert!(reseal_backup_pack(&path, b"wrong").is_err());
        assert_eq!(fs::read(&path).unwrap(), original);

        let report = reseal_backup_pack(&path, b"legacy-fixture-unlock").unwrap();
        assert!(report.resealed);
        let copy = report.legacy_copy.unwrap();
        assert_eq!(fs::read(&copy).unwrap(), original);
        let pack = read_backup_pack(&path).unwrap();
        assert_eq!(pack.format, BackupPack::FORMAT);
        assert_eq!(pack.sealed_ops.suite, crate::vault::VAULT_SUITE);
        assert!(restore_dry_run(&pack, b"legacy-fixture-unlock").unwrap().ok);

        let again = reseal_backup_pack(&path, b"legacy-fixture-unlock").unwrap();
        assert!(!again.resealed);
        assert!(again.legacy_copy.is_none());
    }

    #[test]
    fn new_format_pack_refuses_legacy_blob() {
        let dir = tempfile::tempdir().unwrap();
        let mut pack = read_backup_pack(legacy_pack_in(dir.path())).unwrap();
        pack.format = BackupPack::FORMAT.into();
        assert!(matches!(
            restore_dry_run(&pack, b"legacy-fixture-unlock").unwrap_err(),
            BackupError::Vault(VaultError::Malformed)
        ));
    }
}
