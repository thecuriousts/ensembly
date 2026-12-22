# Invariants

Reviewable invariant list and state-transition table for ensembly and liturgy-workflow.
Liturgy Guard reads this file in the formal and drift checks.
Each ID must appear in `tests/mbt/` or `tests/pbt/`.

## Invariant list

| ID | Statement | Source |
| --- | --- | --- |
| INV-001 | The liturgy walk states are entry, guard, next, summit, stop. | `liturgy-workflow/rules/schema.json` |
| INV-002 | The liturgy retry limit is 2. | `liturgy-workflow/rules/schema.json` |
| INV-003 | Record legal edges match the schema statechart test. | `crates/ensembly-schema/src/record.rs` |
| INV-004 | A well-formed TSV with a final newline round-trips through `parse_tsv`. | `liturgy-workflow/check.py` |
| INV-005 | `parse_tsv` refuses a table that lacks a final newline. | `liturgy-workflow/check.py` |
| INV-006 | An unmatched intent falls back to the direct harness route. | `liturgy-workflow/check.py` |
| INV-007 | Route hosts are only laptop-1, laptop-2, and mac-mini. | `liturgy-workflow/check.py` |
| INV-008 | `parse_tsv` refuses a row with an empty cell. | `liturgy-workflow/check.py` |
| INV-009 | A matched route record validates for every host alias. | `liturgy-workflow/check.py` |
| INV-010 | A generated unmatched intent falls back and still validates. | `liturgy-workflow/check.py` |
| INV-011 | Record status variants are Intended, Submitted, Confirmed, Rejected, NextStage, Silent, Expired, Withdrawn. | `crates/ensembly-schema/src/record.rs` |
| INV-012 | Record event kinds are Submit, Confirm, Reject, Advance, Silence, Withdraw, Expire. | `crates/ensembly-schema/src/record.rs` |
| INV-013 | The schema crate keeps `legal_transition_edges_match_statechart` with 18 legal edges. | `crates/ensembly-schema/src/record.rs` |
| INV-014 | A route record with retries above 2 is refused. | `liturgy-workflow/check.py` |
| INV-015 | Submit, Confirm, Silence, and Expire refuse a missing time or evidence payload. | `crates/ensembly-schema/src/record.rs` |
| INV-016 | Claim of an open digital HOOTL task on the critical path sets status Claimed and records the agent id. | `crates/ensembly-kernel/src/agent.rs` |
| INV-017 | Direct claim refuses a task that is not on the critical path. | `crates/ensembly-kernel/src/agent.rs` |
| INV-018 | Claim refuses a task that is not open digital HOOTL work. | `crates/ensembly-kernel/src/agent.rs` |
| INV-019 | Complete by the claiming agent sets status Done. | `crates/ensembly-kernel/src/agent.rs` |
| INV-020 | Complete refuses a task claimed by a different agent. | `crates/ensembly-kernel/src/agent.rs` |
| INV-021 | `claim_next` returns NoWork when no open digital HOOTL task is on the critical path. | `crates/ensembly-kernel/src/agent.rs` |
| INV-022 | `skill_tree_hash` covers `SKILL.md`, `references/`, and `overlays/` deterministically. | `liturgy-workflow/check.py` |
| INV-023 | `skill_tree_findings` rejects unknown top-level skill files or subdirectories. | `liturgy-workflow/check.py` |
| INV-024 | `export_graph` is byte-deterministic and `check_graph_soundness` rejects cycles, dead ends, and unreachable edges. | `liturgy-workflow/check.py` |
| INV-025 | `ablate_tables` runs read-only in memory and `run_ablate` reports route delta (`changed` or `unchanged`). | `liturgy-workflow/check.py` |
| INV-026 | `overlay_manifest_findings` rejects missing mirrored files and SHA-256 mismatches in `overlays/*/overlay.json`. | `liturgy-workflow/check.py` |

## State-transition table

| ID | From | Event | To | Source |
| --- | --- | --- | --- | --- |
| ST-001 | entry | intent match | liturgy-workflow | `route_intent` |
| ST-002 | guard | primary action named | liturgy-workflow load | `rules/guards.tsv` |
| ST-003 | next | summit | stop | `rules/next.tsv` |
| ST-004 | summit | matched route | summit proof recorded | `route_intent` |
| ST-005 | retry | retries = 2 | accepted | `validate_decision` |
| ST-006 | Intended | Submit | Submitted | `record::transition` |
| ST-007 | Submitted | Confirm | Confirmed | `record::transition` |
| ST-008 | Submitted | Advance | NextStage n=1 | `record::transition` |
| ST-009 | Intended | Withdraw | Withdrawn | `record::transition` |
| ST-010 | Confirmed | Advance | NextStage n=1 | `record::transition` |
| ST-011 | Submitted | Silence | Silent | `record::transition` |
| ST-012 | Submitted | Expire | Expired | `record::transition` |
| ST-013 | Open | claim | Claimed | `AgentWorker::claim` |
| ST-014 | Claimed | complete | Done | `AgentWorker::complete` |
