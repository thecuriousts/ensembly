"""Blind TDD checks for liturgy-workflow edges the operator never sees.

Layer: TDD. Bounds, malformed tables, host aliases, and refresh refusals.
"""

from __future__ import annotations

import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
LITURGY = REPO / "liturgy-workflow"
sys.path.insert(0, str(LITURGY))

import check  # noqa: E402


class ParseTsvEdges(unittest.TestCase):
    def test_missing_final_newline_is_refused(self):
        with self.assertRaises(ValueError) as raised:
            check.parse_tsv("id\tharness", ["id", "harness"])
        self.assertIn("missing final newline", str(raised.exception))

    def test_empty_cell_is_refused(self):
        with self.assertRaises(ValueError) as raised:
            check.parse_tsv("id\tharness\nskill\t\n", ["id", "harness"])
        self.assertIn("empty cell", str(raised.exception))

    def test_header_mismatch_is_refused(self):
        with self.assertRaises(ValueError) as raised:
            check.parse_tsv("id\tname\nskill\tcursor\n", ["id", "harness"])
        self.assertIn("header does not match", str(raised.exception))

    def test_short_row_is_refused(self):
        with self.assertRaises(ValueError) as raised:
            check.parse_tsv("id\tharness\nonly-id\n", ["id", "harness"])
        self.assertIn("cells", str(raised.exception))


class DecisionEdges(unittest.TestCase):
    def _record(self, **overrides):
        record = {
            "kind": "liturgy-route",
            "host": "laptop-1",
            "intent": "layered verification",
            "forest": "product",
            "entry": "liturgy-workflow",
            "walk": ["liturgy-workflow"],
            "summit": "The walk names liturgy-workflow.",
            "retries": 0,
            "index_hash": "ab" * 32,
        }
        record.update(overrides)
        return record

    def test_host_outside_alias_list_is_refused(self):
        findings = check.validate_decision(self._record(host="box"))
        self.assertTrue(any(item.startswith("bad-host:") for item in findings))

    def test_third_retry_is_refused(self):
        findings = check.validate_decision(self._record(retries=3))
        self.assertTrue(any(item.startswith("bad-retries:") for item in findings))

    def test_retry_limit_two_is_accepted(self):
        self.assertEqual(check.validate_decision(self._record(retries=2)), [])

    def test_short_index_hash_is_refused(self):
        findings = check.validate_decision(self._record(index_hash="abcd"))
        self.assertTrue(any(item.startswith("bad-record: index_hash") for item in findings))


class RefreshEdges(unittest.TestCase):
    def test_reference_folder_edit_is_refused(self):
        with self.assertRaises(ValueError) as raised:
            check.refuse_reference_edit("reference/skills/liturgy-workflow/SKILL.md")
        self.assertIn("reference is read-only", str(raised.exception))

    def test_shipped_tables_validate(self):
        findings = check.validate_root(LITURGY)
        self.assertEqual(findings, [])


class SelectionEdges(unittest.TestCase):
    def _row(self, **overrides):
        row = {
            "skill": "note-route",
            "source": "user",
            "harness": "cursor",
            "root": "cursor-user",
            "decision": "keep",
            "convert_to": "none",
            "port_path": "none",
            "reason": "fit note route",
        }
        row.update(overrides)
        return row

    def test_keep_row_with_fit_reason_is_accepted(self):
        findings = check._validate_selection([self._row()], LITURGY)
        self.assertEqual(findings, [])

    def test_duplicate_selection_key_is_flagged(self):
        findings = check._validate_selection([self._row(), self._row()], LITURGY)
        self.assertTrue(any(item.startswith("duplicate-name: selection") for item in findings))

    def test_blocked_row_needs_license_reason(self):
        findings = check._validate_selection(
            [self._row(decision="blocked", reason="nope", port_path="none")],
            LITURGY,
        )
        self.assertTrue(any(item.startswith("bad-port:") for item in findings))

    def test_convert_row_without_port_tests_is_flagged(self):
        findings = check._validate_selection(
            [
                self._row(
                    decision="convert",
                    convert_to="script",
                    port_path="ported/missing-skill",
                    reason="fit convert",
                )
            ],
            LITURGY,
        )
        self.assertTrue(any(item.startswith("missing-port:") for item in findings))

    def test_reject_row_needs_known_reason(self):
        findings = check._validate_selection(
            [self._row(decision="reject", reason="later")],
            LITURGY,
        )
        self.assertTrue(any(item.startswith("bad-reason:") for item in findings))

    def test_absolute_root_is_refused(self):
        findings = check._validate_selection(
            [self._row(root="/opt/skills")],
            LITURGY,
        )
        self.assertTrue(any(item.startswith("bad-path:") for item in findings))


class OverlayAndGraphEdges(unittest.TestCase):
    def _make_overlay(self, root: Path, files: dict[str, str], commit: str | None = None, schema: str | None = None):
        skill = root / "reference" / "skills" / "liturgy-workflow"
        ov = skill / "overlays" / "demo"
        ov.mkdir(parents=True, exist_ok=True)
        entries = {}
        for name, content in files.items():
            p = ov / name
            p.write_text(content, encoding="utf-8")
            upstream = "package.json#scripts.liturgy:*" if name == "liturgy-scripts.json" else f"docs/{name}"
            entries[name] = {"upstream": upstream, "sha256": hashlib.sha256(p.read_bytes()).hexdigest()}
        manifest = {
            "schema_version": schema or check.OVERLAY_SCHEMA,
            "overlay": "demo",
            "repo": "org/demo",
            "commit": commit or ("a" * 40),
            "files": entries,
        }
        (ov / "overlay.json").write_text(json.dumps(manifest), encoding="utf-8")
        return skill, ov

    def test_overlay_manifest_accepts_valid_manifest_and_rejects_bad_fields(self):
        with tempfile.TemporaryDirectory() as tmp:
            skill, ov = self._make_overlay(Path(tmp), {"guide.md": "ok\n"})
            self.assertEqual(check.overlay_manifest_findings(skill), [])
            # Bad schema
            bad = json.loads((ov / "overlay.json").read_text(encoding="utf-8"))
            bad["schema_version"] = "wrong"
            bad["repo"] = ""
            bad["commit"] = "short"
            (ov / "overlay.json").write_text(json.dumps(bad), encoding="utf-8")
            findings = check.overlay_manifest_findings(skill)
            self.assertTrue(any("schema" in f for f in findings))
            self.assertTrue(any("repo" in f for f in findings))
            self.assertTrue(any("commit" in f for f in findings))

    def test_overlay_manifest_rejects_missing_and_tampered_files_and_bad_paths(self):
        with tempfile.TemporaryDirectory() as tmp:
            skill, ov = self._make_overlay(Path(tmp), {"guide.md": "ok\n"})
            (ov / "guide.md").write_text("tampered\n", encoding="utf-8")
            findings = check.overlay_manifest_findings(skill)
            self.assertTrue(any(f.startswith("bad-hash:") for f in findings))
            (ov / "guide.md").unlink()
            findings = check.overlay_manifest_findings(skill)
            self.assertTrue(any(f.startswith("missing-file:") for f in findings))
            bad = {
                "schema_version": check.OVERLAY_SCHEMA,
                "overlay": "demo",
                "repo": "org/demo",
                "commit": "a" * 40,
                "files": {"../escape.md": {"upstream": "docs/x.md", "sha256": "0" * 64}},
            }
            (ov / "overlay.json").write_text(json.dumps(bad), encoding="utf-8")
            self.assertTrue(any("path" in f for f in check.overlay_manifest_findings(skill)))

    def test_verify_overlay_against_matching_and_drifted_repo(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = root / "data"
            self._make_overlay(
                data,
                {
                    "guide.md": "same\n",
                    "liturgy-scripts.json": json.dumps({"scripts": {"liturgy:guard": "bash scripts/liturgy-guard.sh"}}),
                },
            )
            upstream = root / "upstream"
            (upstream / "docs").mkdir(parents=True)
            (upstream / "docs" / "guide.md").write_text("same\n", encoding="utf-8")
            (upstream / "package.json").write_text(
                json.dumps({"scripts": {"test": "echo hi", "liturgy:guard": "bash scripts/liturgy-guard.sh"}}),
                encoding="utf-8",
            )
            self.assertEqual(check.verify_overlay(data, "demo", upstream), [])
            (upstream / "docs" / "guide.md").write_text("drifted\n", encoding="utf-8")
            (upstream / "package.json").write_text(json.dumps({"scripts": {}}), encoding="utf-8")
            findings = check.verify_overlay(data, "demo", upstream)
            self.assertIn("drift-overlay: guide.md", findings)
            self.assertIn("drift-overlay: liturgy-scripts.json", findings)

    def test_verify_overlay_missing_manifest_is_reported(self):
        with tempfile.TemporaryDirectory() as tmp:
            findings = check.verify_overlay(Path(tmp), "missing")
            self.assertTrue(any(f.startswith("missing-file:") for f in findings))

    def test_graph_soundness_catches_cycle_dead_end_and_unreachable(self):
        tables = {
            "forests": [{"forest": "f", "entry_skill": "a", "status": "active"}],
            "next": [
                {"from_skill": "a", "condition": "go", "to_skill": "b", "status": "active"},
                {"from_skill": "b", "condition": "back", "to_skill": "a", "status": "active"},
                {"from_skill": "orphan", "condition": "end", "to_skill": "stop", "status": "active"},
            ],
        }
        findings = check.check_graph_soundness(tables)
        self.assertTrue(any(f.startswith("cycle:") for f in findings))
        self.assertTrue(any(f.startswith("dead-end:") for f in findings))
        self.assertTrue(any(f == "unreachable-skill: orphan" for f in findings))

    def test_diff_graph_reports_added_and_removed(self):
        before = {"entries": [{"intent_pattern": "a"}], "guards": [], "transitions": []}
        after = {"entries": [{"intent_pattern": "b"}], "guards": [], "transitions": []}
        delta = check.diff_graph(before, after)
        self.assertTrue(delta["changed"])
        self.assertEqual(delta["entries"]["added"], [{"intent_pattern": "b"}])
        self.assertEqual(delta["entries"]["removed"], [{"intent_pattern": "a"}])
        self.assertFalse(check.diff_graph(before, before)["changed"])

    def test_ablate_tables_drops_entry_edge_forest_and_refuses_unknown(self):
        tables = check._load_tables(LITURGY)
        without_entry = check.ablate_tables(tables, drop_entry="layered verification")
        self.assertEqual(len(without_entry["entries"]), len(tables["entries"]) - 1)
        without_edge = check.ablate_tables(tables, drop_edge="liturgy-workflow:summit")
        self.assertEqual(len(without_edge["next"]), len(tables["next"]) - 1)
        without_forest = check.ablate_tables(tables, drop_forest="product")
        self.assertFalse(any(r["forest"] == "product" for r in without_forest["forests"]))
        self.assertFalse(any(r["forest"] == "product" for r in without_forest["entries"]))
        self.assertEqual(len(without_forest["forests"]), len(tables["forests"]) - 1)
        with self.assertRaises(ValueError):
            check.ablate_tables(tables, drop_entry="does not exist")
        with self.assertRaises(ValueError):
            check.ablate_tables(tables)

    def test_validate_decision_and_path_and_index_edges(self):
        self.assertTrue(check._skill_path_is_bad("../etc/passwd"))
        self.assertTrue(check._skill_path_is_bad("/abs/path"))
        self.assertTrue(check._skill_path_is_bad("/home/user/x"))
        self.assertFalse(check._skill_path_is_bad("cursor-user/skill/SKILL.md"))
        self.assertTrue(any("not an object" in f for f in check.validate_decision("bad")))
        self.assertTrue(any("missing" in f for f in check.validate_decision({})))
        bad_kind = {
            "kind": "other",
            "host": "laptop-1",
            "intent": "x",
            "forest": "f",
            "entry": "e",
            "walk": [],
            "summit": "s",
            "retries": -1,
            "index_hash": "short",
        }
        findings = check.validate_decision(bad_kind)
        self.assertTrue(any("kind" in f for f in findings))
        self.assertTrue(any("walk" in f for f in findings))
        self.assertTrue(any("retries" in f for f in findings))
        self.assertTrue(any("index_hash" in f for f in findings))
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.assertTrue(any(f.startswith("missing-file:") for f in check.index_hash_findings(root)))


if __name__ == "__main__":
    unittest.main()
