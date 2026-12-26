"""BDD specs for the liturgy-workflow checker CLI.

Layer: BDD. Each case names Given / When / Then against the live checker.
"""

from __future__ import annotations

import json
import subprocess
import sys
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
LITURGY = REPO / "liturgy-workflow"
CHECK = LITURGY / "check.py"


def run_check(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(CHECK), *args],
        cwd=LITURGY,
        text=True,
        capture_output=True,
        check=False,
    )


class CheckCliBdd(unittest.TestCase):
    def test_given_valid_tables_when_check_runs_then_findings_are_zero(self):
        """Given the shipped liturgy tables. When check.py runs. Then findings are 0."""
        result = run_check()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("findings 0", result.stdout)

    def test_given_layered_intent_when_route_runs_then_product_forest_matches(self):
        """Given a layered-verification intent. When route runs. Then the product forest matches."""
        result = run_check(
            "route",
            "--intent",
            "new product build layered verification",
            "--host",
            "laptop-1",
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        record = json.loads(result.stdout)
        self.assertEqual(record["kind"], "liturgy-route")
        self.assertEqual(record["forest"], "product")
        self.assertEqual(record["entry"], "liturgy-workflow")
        self.assertEqual(record["walk"], ["liturgy-workflow"])
        self.assertEqual(record["host"], "laptop-1")
        self.assertNotIn("fallback", record)

    def test_given_unknown_intent_when_route_runs_then_direct_harness_fallback(self):
        """Given an unmatched intent. When route runs. Then the checker falls back and exits 3."""
        result = run_check(
            "route",
            "--intent",
            "quarterly budget review",
            "--host",
            "mac-mini",
        )
        self.assertEqual(result.returncode, 3, result.stdout + result.stderr)
        record = json.loads(result.stdout)
        self.assertEqual(record["fallback"], "direct-harness")
        self.assertEqual(record["walk"], ["direct-harness"])
        self.assertIn("fell back", result.stderr)

    def test_given_unknown_command_when_check_runs_then_usage_is_printed(self):
        """Given an unknown command. When check.py runs. Then usage is printed and exit is 2."""
        result = run_check("not-a-command")
        self.assertEqual(result.returncode, 2)
        self.assertIn("usage:", result.stderr)


class NewCliCommandsBdd(unittest.TestCase):
    def test_given_shipped_tables_when_export_graph_runs_then_contract_is_deterministic(self):
        """Given shipped liturgy tables. When export-graph runs twice. Then output is identical graph-export.v1 JSON."""
        first = run_check("export-graph")
        second = run_check("export-graph")
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        self.assertEqual(second.returncode, 0, second.stdout + second.stderr)
        self.assertEqual(first.stdout, second.stdout)
        payload = json.loads(first.stdout)
        self.assertEqual(payload["schema_version"], "graph-export.v1")
        self.assertEqual(payload["id"], "liturgy-workflow")

    def test_given_shipped_overlay_when_verify_overlay_runs_then_ok(self):
        """Given the visualizer overlay manifest. When verify-overlay runs. Then it reports overlay ok."""
        result = run_check("verify-overlay", "--overlay", "visualizer")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("overlay ok", result.stdout)
        self.assertIn("manifest-only", result.stdout)
        self.assertIn("--against", result.stdout)

    def test_given_board_polish_intent_when_route_runs_then_product_forest_matches(self):
        """Given a board polish bug intent. When route runs. Then the product forest matches."""
        result = run_check(
            "route",
            "--intent",
            "fix board polish bugs",
            "--host",
            "laptop-1",
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        record = json.loads(result.stdout)
        self.assertEqual(record["forest"], "product")
        self.assertEqual(record["entry"], "liturgy-workflow")
        self.assertNotIn("fallback", record)

    def test_given_layered_entry_when_ablated_then_route_delta_is_changed(self):
        """Given a matched intent. When its entry row is ablated. Then delta is changed and files stay untouched."""
        result = run_check(
            "ablate",
            "--intent",
            "layered verification",
            "--drop-entry",
            "layered verification",
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report["schema_version"], "liturgy-ablation.v1")
        self.assertEqual(report["delta"], "changed")
        self.assertEqual(report["baseline"]["how"], "match")
        self.assertEqual(report["ablated"]["how"], "fallback")


if __name__ == "__main__":
    unittest.main()
