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


if __name__ == "__main__":
    unittest.main()
