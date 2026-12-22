"""Model-based walks for liturgy routing and the ensembly record statechart.

Layer: MBT.
INV-001 INV-002 INV-003 INV-006 INV-007 INV-011 INV-012 INV-013
INV-016 INV-018 INV-019 INV-021
ST-001 ST-002 ST-003 ST-004 ST-005 ST-006 ST-007 ST-008 ST-009
ST-013 ST-014
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
LITURGY = REPO / "liturgy-workflow"
RECORD_RS = REPO / "crates" / "ensembly-schema" / "src" / "record.rs"
SCHEMA = LITURGY / "rules" / "schema.json"
sys.path.insert(0, str(LITURGY))

import check  # noqa: E402


def load_tables():
    tables = {}
    for name, spec in check.TABLES.items():
        tables[name] = check.parse_tsv(
            (LITURGY / spec["file"]).read_text(encoding="utf-8"),
            spec["columns"],
        )
    return tables


class LiturgyWalkModel(unittest.TestCase):
    def test_inv_001_walk_states_match_schema(self):
        schema = json.loads(SCHEMA.read_text(encoding="utf-8"))
        self.assertEqual(
            schema["walk"]["states"],
            ["entry", "guard", "next", "summit", "stop"],
        )

    def test_inv_002_retry_limit_is_two(self):
        schema = json.loads(SCHEMA.read_text(encoding="utf-8"))
        self.assertEqual(schema["walk"]["retry_limit"], 2)

    def test_st_001_entry_walk_starts_at_liturgy_workflow(self):
        tables = load_tables()
        record, how = check.route_intent(
            tables, "layered verification", "ab" * 32, "laptop-1"
        )
        self.assertEqual(how, "match")
        self.assertEqual(record["entry"], "liturgy-workflow")
        self.assertEqual(record["walk"][0], "liturgy-workflow")

    def test_st_002_guard_row_names_primary_action(self):
        tables = load_tables()
        guards = [
            row
            for row in tables["guards"]
            if row["status"] == "active" and row["skill"] == "liturgy-workflow"
        ]
        self.assertTrue(guards)
        self.assertEqual(guards[0]["skill"], "liturgy-workflow")
        self.assertIn("primary action", guards[0]["precondition"])

    def test_st_003_next_from_entry_is_stop_after_summit(self):
        tables = load_tables()
        walk = check._walk_from("liturgy-workflow", tables["next"])
        self.assertEqual(walk, ["liturgy-workflow"])

    def test_st_004_matched_route_carries_summit_proof(self):
        tables = load_tables()
        record, how = check.route_intent(
            tables, "layered verification", "ab" * 32, "laptop-2"
        )
        self.assertEqual(how, "match")
        self.assertIn("liturgy-workflow", record["summit"])

    def test_st_005_retry_count_stays_inside_limit(self):
        record = {
            "kind": "liturgy-route",
            "host": "laptop-1",
            "intent": "layered verification",
            "forest": "product",
            "entry": "liturgy-workflow",
            "walk": ["liturgy-workflow"],
            "summit": "ok",
            "retries": 2,
            "index_hash": "ab" * 32,
        }
        self.assertEqual(check.validate_decision(record), [])

    def test_inv_006_unmatched_intent_falls_back(self):
        tables = load_tables()
        record, how = check.route_intent(
            tables, "quarterly budget review", "cd" * 32, "mac-mini"
        )
        self.assertEqual(how, "fallback")
        self.assertEqual(record["walk"], ["direct-harness"])

    def test_inv_007_host_alias_is_required(self):
        self.assertEqual(check.HOST_ALIAS, ("laptop-1", "laptop-2", "mac-mini"))


class RecordStatechartModel(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.src = RECORD_RS.read_text(encoding="utf-8")

    def test_inv_011_status_variants_are_present(self):
        for name in (
            "Intended",
            "Submitted",
            "Confirmed",
            "Rejected",
            "NextStage",
            "Silent",
            "Expired",
            "Withdrawn",
        ):
            self.assertIn(name, self.src)

    def test_st_006_intended_submit_moves_to_submitted(self):
        self.assertIn("(Status::Intended, Submit)", self.src)
        self.assertIn("Ok(Status::Submitted { submit: sub })", self.src)

    def test_st_007_submitted_confirm_moves_to_confirmed(self):
        self.assertIn("(Status::Submitted { .. }, Confirm)", self.src)
        self.assertIn("Ok(Status::Confirmed { evidence: e })", self.src)

    def test_st_008_submitted_advance_opens_next_stage(self):
        self.assertIn("(Status::Submitted { .. }, Advance)", self.src)
        self.assertIn("Ok(Status::NextStage { n: 1, evidence: e })", self.src)

    def test_st_009_intended_withdraw_moves_to_withdrawn(self):
        self.assertIn("(Status::Intended, Withdraw)", self.src)
        self.assertIn("Ok(Status::Withdrawn)", self.src)

    def test_inv_012_event_kinds_are_present(self):
        for name in (
            "Submit",
            "Confirm",
            "Reject",
            "Advance",
            "Silence",
            "Withdraw",
            "Expire",
        ):
            self.assertIn(name, self.src)

    def test_inv_013_legal_edges_match_statechart_in_schema_tests(self):
        self.assertIn("fn legal_transition_edges_match_statechart", self.src)
        self.assertIn("assert_eq!(edges.len(), 18);", self.src)

    def test_inv_003_schema_crate_legal_edges_pass(self):
        result = subprocess.run(
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "ensembly-schema",
                "--features",
                "opportunity-finder",
                "--lib",
                "legal_transition_edges_match_statechart",
            ],
            cwd=REPO,
            text=True,
            capture_output=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("1 passed", result.stdout)
        self.assertIn("legal_transition_edges_match_statechart", result.stdout)


def run_kernel_lib_test(name: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [
            "cargo",
            "test",
            "--locked",
            "-p",
            "ensembly-kernel",
            "--lib",
            name,
        ],
        cwd=REPO,
        text=True,
        capture_output=True,
        check=False,
    )


class AgentClaimCompleteModel(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.src = (REPO / "crates" / "ensembly-kernel" / "src" / "agent.rs").read_text(
            encoding="utf-8"
        )

    def test_inv_016_claim_sets_claimed_and_agent_id(self):
        self.assertIn("node.status = TaskStatus::Claimed;", self.src)
        self.assertIn("node.claimed_by = Some(self.id.clone());", self.src)
        result = run_kernel_lib_test("claim_and_complete_hootl_only")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("claim_and_complete_hootl_only", result.stdout)

    def test_inv_018_claim_refuses_non_hootl_work(self):
        self.assertIn("node.realm != TaskRealm::Digital", self.src)
        self.assertIn("node.status != TaskStatus::Open", self.src)
        self.assertIn("AgentError::NotClaimable", self.src)

    def test_inv_019_complete_sets_done(self):
        self.assertIn("node.status = TaskStatus::Done;", self.src)
        result = run_kernel_lib_test("claim_and_complete_hootl_only")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_inv_021_claim_next_reports_no_work(self):
        self.assertIn("AgentError::NoWork", self.src)
        result = run_kernel_lib_test("claim_next_reports_no_work_on_empty_graph")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("claim_next_reports_no_work_on_empty_graph", result.stdout)

    def test_st_013_open_claim_moves_to_claimed(self):
        self.assertIn("node.status != TaskStatus::Open", self.src)
        self.assertIn("node.status = TaskStatus::Claimed;", self.src)

    def test_st_014_claimed_complete_moves_to_done(self):
        self.assertIn("node.status != TaskStatus::Claimed", self.src)
        self.assertIn("node.status = TaskStatus::Done;", self.src)


class PortableSkillAndGraphModel(unittest.TestCase):
    def test_inv_022_skill_tree_hash_covers_nested_files(self):
        skill = LITURGY / "reference" / "skills" / "liturgy-workflow"
        first = check.skill_tree_hash(skill)
        second = check.skill_tree_hash(skill)
        self.assertEqual(first, second)
        self.assertEqual(len(first), 64)
        rows = check.parse_tsv(
            (LITURGY / "index" / "skills.tsv").read_text(encoding="utf-8"),
            check.TABLES["skills"]["columns"],
        )
        row = next(item for item in rows if item["id"] == "liturgy-workflow")
        self.assertEqual(row["content_hash"], first)

    def test_inv_023_skill_tree_findings_rejects_unknown_top_level_entries(self):
        with tempfile.TemporaryDirectory() as tmp:
            skill = Path(tmp) / "liturgy-workflow"
            skill.mkdir()
            (skill / "SKILL.md").write_text("# skill\n", encoding="utf-8")
            (skill / "extra.txt").write_text("no\n", encoding="utf-8")
            (skill / "scripts").mkdir()
            findings = check.skill_tree_findings(skill)
            self.assertIn("unknown-skill-file: extra.txt", findings)
            self.assertIn("unknown-skill-dir: scripts", findings)

    def test_inv_024_export_graph_is_deterministic_and_sound(self):
        tables = load_tables()
        self.assertEqual(check.check_graph_soundness(tables), [])
        first = json.dumps(check.export_graph(LITURGY), indent=2, sort_keys=True)
        second = json.dumps(check.export_graph(LITURGY), indent=2, sort_keys=True)
        self.assertEqual(first, second)
        cyclic = {
            "forests": [{"forest": "f", "entry_skill": "x", "status": "active"}],
            "next": [{"from_skill": "x", "condition": "loop", "to_skill": "x", "status": "active"}],
        }
        findings = check.check_graph_soundness(cyclic)
        self.assertTrue(any(item.startswith("cycle:") for item in findings))
        self.assertTrue(any(item.startswith("dead-end:") for item in findings))

    def test_inv_026_overlay_manifest_validates_and_catches_tamper(self):
        skill = LITURGY / "reference" / "skills" / "liturgy-workflow"
        self.assertEqual(check.overlay_manifest_findings(skill), [])
        with tempfile.TemporaryDirectory() as tmp:
            copy_skill = Path(tmp) / "liturgy-workflow"
            ov = copy_skill / "overlays" / "visualizer"
            ov.mkdir(parents=True)
            manifest = (skill / "overlays" / "visualizer" / "overlay.json").read_text(encoding="utf-8")
            (ov / "overlay.json").write_text(manifest, encoding="utf-8")
            (ov / "invariants.md").write_text("tampered\n", encoding="utf-8")
            findings = check.overlay_manifest_findings(copy_skill)
            self.assertTrue(any(item.startswith("bad-hash:") for item in findings))
            self.assertTrue(any(item.startswith("missing-file:") for item in findings))


if __name__ == "__main__":
    unittest.main()
