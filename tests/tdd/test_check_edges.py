"""Blind TDD checks for liturgy-workflow edges the operator never sees.

Layer: TDD. Bounds, malformed tables, host aliases, and refresh refusals.
"""

from __future__ import annotations

import sys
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


if __name__ == "__main__":
    unittest.main()
