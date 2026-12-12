//! `ensembly vault reseal` upgrades a legacy pack and `restore-dry-run` still opens it.

use std::process::Command;

fn ensembly(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ensembly"))
        .args(args)
        .env_remove("ENSEMBLY_UNLOCK")
        .env_remove("PERAM_UNLOCK")
        .output()
        .expect("ensembly binary runs")
}

#[test]
fn vault_reseal_legacy_pack_then_restore_dry_run() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("legacy.pack.json");
    std::fs::write(&pack, include_str!("fixtures/vault/legacy-pack-v1.json")).unwrap();
    let pack = pack.to_str().unwrap();

    let o = ensembly(&[
        "vault",
        "reseal",
        "--pack",
        pack,
        "--unlock",
        "legacy-fixture-unlock",
    ]);
    assert!(o.status.success(), "{o:?}");
    let report: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(report["resealed"], true);
    assert!(std::path::Path::new(report["legacy_copy"].as_str().unwrap()).exists());

    let o = ensembly(&[
        "restore-dry-run",
        "--pack",
        pack,
        "--unlock",
        "legacy-fixture-unlock",
    ]);
    assert!(o.status.success(), "{o:?}");
    let raw = std::fs::read_to_string(pack).unwrap();
    assert!(raw.contains("pqseal v1"));
}
