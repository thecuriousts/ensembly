//! ensembly-kernel — Game of Peram life control plane (Rust iron-peak).
//!
//! Operator CLI (`bin/swarm.js` + `src/*`) is the live day/turn/graph host.
//! Control-plane features expand here.
//!
//! Layers: privacy · realm · approvals · digital_flow · turn/rank_now ·
//! life-state S · DepGraph G · CP+P · UncertaintyDive · MsgBus · Runtime/Agents ·
//! T1 SQLite store · sealed backup · T2 vault seal bridge · episodic memory sink.

pub mod agent;
pub mod approvals;
pub mod backup;
pub mod channel_pulse;
pub mod clock;
pub mod critical_path;
#[cfg(feature = "opportunity-finder")]
pub mod decision;
pub mod digital_flow;
pub mod doctor;
pub mod graph;
pub mod hitl;
pub mod life_state;
pub mod memory_sink;
pub mod msg_bus;
pub mod paths;
mod pqseal;
pub mod privacy;
pub mod pulse_core;
pub mod pulse_index;
pub mod pulse_pack;
pub mod pulse_supersede;
pub mod realm;
pub mod runtime;
pub mod store;
pub mod trigger;
pub mod turn;
pub mod uncertainty_dive;
mod vault;
mod write_guard;
pub mod writer;
#[cfg(feature = "opportunity-finder")]
mod writer_decision;
#[cfg(feature = "opportunity-finder")]
pub mod writer_ledger;

pub use approvals::{
    apply_decision, apply_physical_decision, derive_status, list_pending,
    upsert_pending_from_actions, upsert_physical, ApprovalStatus, Snapshot, SnapshotStatus,
};
pub use backup::{
    create_backup_pack, read_backup_pack, restore_apply, restore_dry_run, write_backup_pack,
    BackupPack, RestoreDryRunReport,
};
pub use channel_pulse::{
    project_wait_snapshot, read_channel_pulse, reconcile_channel_pulse, resolve_focus_plan,
    seed_live_channel_actions, write_channel_pulse, ReconcileReport, DEFAULT_CHANNEL_PULSE_PATH,
};
pub use clock::{
    clock_status, parse_chronyc_tracking_csv, parse_sntp_output, parse_src_kind,
    peer_offset_and_err, peer_src_token, sample_latest, validate_ntp_hostname, validate_peer_alias,
    ClockSample, ClockSrcKind, ClockStatusReport, ParsedClockOffset, PeerClockTransport,
    PeerExchange, PeerTransportError, SampleOpts, UnwiredPeerTransport, CLOCK_UNKNOWN_ERR_US,
    DEFAULT_CLOCK_CACHE_NAME, DEFAULT_CLOCK_MAX_AGE_S, DEFAULT_CLOCK_SAMPLE_TIMEOUT,
    DEFAULT_SNTP_SERVER,
};
pub use critical_path::{compute_critical_path, explain_node, CriticalPathReport};
#[cfg(feature = "opportunity-finder")]
pub use decision::{AnsweredMetrics, Band, FittedModel, FlagList, Phase, Score};
pub use digital_flow::{
    activate, decide, execute_dry_run, flow_to_approval_record, map_flow_status_to_approval,
    run_cycle, DigitalFlow, FlowStatus,
};
#[cfg(feature = "opportunity-finder")]
pub use ensembly_schema::PackRef;
#[cfg(feature = "opportunity-finder")]
pub use ensembly_schema::{
    audit_exit_code, audit_exit_status, EXIT_BLOCK, EXIT_FLAG, EXIT_UNAUDITED_OR_STALE,
};
pub use ensembly_schema::{EXIT_ERROR, EXIT_PASS, EXIT_PULSE_REFUSED_WRITE, EXIT_USAGE};
pub use graph::{DepGraph, GateKind, TaskNode, TaskRealm, TaskStatus};
pub use life_state::{LifeState, LoopRegime, OutcomeMetrics};
pub use memory_sink::MemorySink;
pub use msg_bus::{BusMessage, ManualCmd, MsgBus};
pub use paths::{
    env_alias, migrate_local_paths_at, resolve_memory_path, resolve_ops_db, LocalPathMigrateReport,
    DEFAULT_AGENT_ID, DEFAULT_MEMORY_PATH, DEFAULT_OPS_PATH, LEGACY_AGENT_ID, LEGACY_MEMORY_PATH,
    LEGACY_OPS_PATH,
};
pub use privacy::{classify_item, private_path_patterns, Classifiable, Classification, Visibility};
pub use pulse_pack::{
    export_pulse_pack, import_pulse_pack, local_pulse_status, read_pulse_pack, write_pulse_pack,
    ArchiveEvent, MemoryTrace, PulseExportOpts, PulseImportOpts, PulseImportReport, PulsePack,
    PulsePackStatus, DEFAULT_ARCHIVE_SIDECAR, PULSE_PACK_FORMAT, PULSE_PACK_FORMAT_LEGACY,
};
pub use realm::{classify_realm, Realm};
pub use runtime::{Runtime, TickReport};
pub use store::{
    is_known_ops_bundle_format, OpsBundle, OpsStore, OPS_BUNDLE_FORMAT, OPS_BUNDLE_FORMAT_LEGACY,
};
pub use turn::{
    actions_from_dep_graph, actions_from_fixture_json, actions_from_fixture_path,
    actions_from_snapshot, build_channel_ir, channel_pulse_content_hash, context_at, rank_now,
    select_next_auth, select_next_physical, snapshot_channel_fingerprint, Action, ChannelAct,
    ChannelPulseIr, ContextFrame, FocusItem, FocusPlan, ScheduleSlot, CHANNEL_IR_VERSION,
};
pub use uncertainty_dive::{plan_dive, DiveReport, DEFAULT_PROBE_BUDGET, DIVE_IR_VERSION};
pub use vault::{
    export_denied_for_class, reseal, seal, unseal, unwrap_xwing_seed, wrap_xwing_seed, SealedBlob,
    VaultError, WrappedSeed, VAULT_SUITE,
};
pub use writer::{KernelWriter, WriterError};
#[cfg(feature = "opportunity-finder")]
pub use writer_decision::DecisionWriteReceipt;

#[cfg(feature = "opportunity-finder")]
pub use ensembly_opportunity_finder::{
    self, application_ledger, apps_record, company_audit, compare_files, import_ledger, seal_adopt,
    tracker, Audit, GateStatus, ImportReceipt, LedgerRow, Status,
};
#[cfg(feature = "opportunity-finder")]
pub use writer_ledger::{idempotency_key, LedgerWriteReceipt};

#[cfg(feature = "localmodel")]
pub use ensembly_localmodel;

/// Kernel banner for CLI / hosts.
pub fn kernel_version() -> &'static str {
    concat!(
        "ensembly-kernel ",
        env!("CARGO_PKG_VERSION"),
        " rust-life-control s+g+cp dive msgbus hitl-hootl t1-sqlite t2-seal episodic-memory"
    )
}
