"""Property checks for liturgy-workflow and record invariants.

Layer: PBT.
INV-004 INV-005 INV-008 INV-009 INV-010 INV-014 INV-015
INV-017 INV-020
ST-010 ST-011 ST-012
"""

from __future__ import annotations

import random
import string
import subprocess
import sys
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
LITURGY = REPO / "liturgy-workflow"
RECORD_RS = REPO / "crates" / "ensembly-schema" / "src" / "record.rs"
AGENT_RS = REPO / "crates" / "ensembly-kernel" / "src" / "agent.rs"
sys.path.insert(0, str(LITURGY))

import check  # noqa: E402

RNG = random.Random(20261219)
COLUMNS = ["id", "harness", "source"]


def token(length: int = 8) -> str:
    alphabet = string.ascii_lowercase + string.digits
    return "".join(RNG.choice(alphabet) for _ in range(length))


class ParseTsvProperties(unittest.TestCase):
    def test_inv_004_round_trip_keeps_generated_rows(self):
        for _ in range(40):
            rows = []
            lines = ["\t".join(COLUMNS)]
            for _row in range(RNG.randint(1, 6)):
                item = {
                    "id": token(),
                    "harness": RNG.choice(["cursor", "grok", "claude", "codex"]),
                    "source": RNG.choice(["installed", "pinned", "reference"]),
                }
                rows.append(item)
                lines.append("\t".join(item[col] for col in COLUMNS))
            text = "\n".join(lines) + "\n"
            parsed = check.parse_tsv(text, COLUMNS)
            self.assertEqual(parsed, rows)

    def test_inv_005_missing_newline_always_fails(self):
        for _ in range(20):
            body = "\t".join(COLUMNS) + "\n" + "\t".join(token() for _ in COLUMNS)
            with self.assertRaises(ValueError):
                check.parse_tsv(body, COLUMNS)

    def test_inv_008_empty_cells_always_fail(self):
        for _ in range(20):
            cells = [token(), token(), token()]
            cells[RNG.randrange(3)] = ""
            text = "\t".join(COLUMNS) + "\n" + "\t".join(cells) + "\n"
            with self.assertRaises(ValueError):
                check.parse_tsv(text, COLUMNS)


class RouteProperties(unittest.TestCase):
    def _tables(self):
        tables = {}
        for name, spec in check.TABLES.items():
            tables[name] = check.parse_tsv(
                (LITURGY / spec["file"]).read_text(encoding="utf-8"),
                spec["columns"],
            )
        return tables

    def test_inv_009_matched_route_always_validates(self):
        tables = self._tables()
        stored = (LITURGY / "index" / "index_hash").read_text(encoding="utf-8").strip()
        for host in check.HOST_ALIAS:
            record, how = check.route_intent(
                tables, "layered verification extra words", stored, host
            )
            self.assertEqual(how, "match")
            self.assertEqual(record["host"], host)
            self.assertEqual(check.validate_decision(record), [])

    def test_inv_010_unmatched_generated_intents_fall_back(self):
        tables = self._tables()
        stored = (LITURGY / "index" / "index_hash").read_text(encoding="utf-8").strip()
        for _ in range(25):
            intent = " ".join(token(5) for _ in range(3))
            if "layered" in intent or "verification" in intent:
                continue
            record, how = check.route_intent(tables, intent, stored, "laptop-1")
            self.assertEqual(how, "fallback")
            self.assertEqual(record["fallback"], "direct-harness")
            self.assertEqual(check.validate_decision(record), [])

    def test_inv_014_retries_above_two_always_fail(self):
        for retries in range(3, 12):
            record = {
                "kind": "liturgy-route",
                "host": "laptop-1",
                "intent": "layered verification",
                "forest": "product",
                "entry": "liturgy-workflow",
                "walk": ["liturgy-workflow"],
                "summit": "ok",
                "retries": retries,
                "index_hash": "ab" * 32,
            }
            findings = check.validate_decision(record)
            self.assertTrue(any(item.startswith("bad-retries:") for item in findings))


class RecordProperties(unittest.TestCase):
    def test_inv_015_transition_requires_evidence_or_time_on_named_arms(self):
        src = RECORD_RS.read_text(encoding="utf-8")
        self.assertIn('return Err(err("submit needs SubmitTime"));', src)
        self.assertIn('return Err(err("confirm needs Evidence"));', src)
        self.assertIn('return Err(err("silence needs since time"));', src)
        self.assertIn('return Err(err("expire needs Rfc3339Time"));', src)

    def test_st_010_confirmed_advance_opens_next_stage(self):
        src = RECORD_RS.read_text(encoding="utf-8")
        self.assertIn("(Status::Confirmed { .. }, Advance)", src)

    def test_st_011_submitted_silence_moves_to_silent(self):
        src = RECORD_RS.read_text(encoding="utf-8")
        self.assertIn("(Status::Submitted { .. }, Silence)", src)
        self.assertIn("Ok(Status::Silent { since: t })", src)

    def test_st_012_submitted_expire_moves_to_expired(self):
        src = RECORD_RS.read_text(encoding="utf-8")
        self.assertIn("(Status::Submitted { .. }, Expire)", src)
        self.assertIn("Ok(Status::Expired { at: t })", src)


class AgentClaimProperties(unittest.TestCase):
    def test_inv_017_off_path_claim_always_refused(self):
        src = AGENT_RS.read_text(encoding="utf-8")
        self.assertIn("not on critical path", src)
        result = subprocess.run(
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "ensembly-kernel",
                "--lib",
                "claim_rejects_off_critical_path",
            ],
            cwd=REPO,
            text=True,
            capture_output=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("claim_rejects_off_critical_path", result.stdout)

    def test_inv_020_foreign_complete_always_refused(self):
        src = AGENT_RS.read_text(encoding="utf-8")
        self.assertIn("AgentError::NotOwned", src)
        self.assertIn("claimed_by.as_deref() != Some(self.id.as_str())", src)
        result = subprocess.run(
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "ensembly-kernel",
                "--lib",
                "claim_and_complete_hootl_only",
            ],
            cwd=REPO,
            text=True,
            capture_output=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("claim_and_complete_hootl_only", result.stdout)


class AblationProperties(unittest.TestCase):
    def test_inv_025_ablate_is_read_only_and_reports_delta(self):
        tables = {}
        for name, spec in check.TABLES.items():
            tables[name] = check.parse_tsv(
                (LITURGY / spec["file"]).read_text(encoding="utf-8"),
                spec["columns"],
            )
        before_bytes = {
            spec["file"]: (LITURGY / spec["file"]).read_bytes()
            for spec in check.TABLES.values()
        }
        stored = (LITURGY / "index" / "index_hash").read_text(encoding="utf-8").strip()
        for _ in range(15):
            intent = f"layered verification {token(4)}"
            base_rec, base_how = check.route_intent(tables, intent, stored, RNG.choice(check.HOST_ALIAS))
            ablated = check.ablate_tables(tables, drop_entry="layered verification")
            abl_rec, abl_how = check.route_intent(ablated, intent, stored, base_rec["host"])
            self.assertEqual(base_how, "match")
            self.assertEqual(abl_how, "fallback")
            self.assertNotEqual((base_how, base_rec), (abl_how, abl_rec))
        after_bytes = {
            spec["file"]: (LITURGY / spec["file"]).read_bytes()
            for spec in check.TABLES.values()
        }
        self.assertEqual(before_bytes, after_bytes)


if __name__ == "__main__":
    unittest.main()
