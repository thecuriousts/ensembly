#!/usr/bin/env python3
"""Metrics helpers for Liturgy Guard: mutation, coverage, CRAP, formal, RC, drift."""

from __future__ import annotations

import ast
import importlib.util
import os
import re
import shutil
import subprocess
import sys
import tempfile
import trace
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
LITURGY = REPO / "liturgy-workflow"
CHECK = LITURGY / "check.py"
INVARIANTS = REPO / "docs" / "invariants.md"
ID_RE = re.compile(r"\b((?:INV|ST)-\d{3})\b")
TRANSITION_RE = re.compile(
    r"^\|\s*((?:INV|ST)-\d{3})\s*\|\s*([^|]+)\|\s*([^|]+)\|\s*([^|]+)\|",
    re.MULTILINE,
)


def fail(message: str) -> None:
    print(message, file=sys.stderr)
    raise SystemExit(1)


def run(cmd: list[str], cwd: Path | None = None, env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        cmd,
        cwd=cwd or REPO,
        env=env,
        text=True,
        capture_output=True,
        check=False,
    )


def executable_lines(path: Path) -> set[int]:
    source = path.read_text(encoding="utf-8")
    tree = ast.parse(source)
    lines: set[int] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.stmt) and hasattr(node, "lineno"):
            lines.add(node.lineno)
    return lines


def cyclomatic(node: ast.AST) -> int:
    score = 1
    for child in ast.walk(node):
        if isinstance(child, (ast.If, ast.For, ast.While, ast.ExceptHandler, ast.With, ast.Assert, ast.IfExp)):
            score += 1
        elif isinstance(child, ast.BoolOp):
            score += len(child.values) - 1
        elif isinstance(child, ast.comprehension):
            score += 1 + len(child.ifs)
    return score


def function_spans(path: Path) -> list[tuple[str, int, int, int]]:
    source = path.read_text(encoding="utf-8")
    tree = ast.parse(source)
    lines = source.splitlines()
    spans = []
    for node in tree.body:
        if isinstance(node, ast.FunctionDef):
            end = getattr(node, "end_lineno", node.lineno)
            spans.append((node.name, node.lineno, end, cyclomatic(node)))
        elif isinstance(node, ast.ClassDef):
            for item in node.body:
                if isinstance(item, ast.FunctionDef):
                    end = getattr(item, "end_lineno", item.lineno)
                    spans.append((f"{node.name}.{item.name}", item.lineno, end, cyclomatic(item)))
    if not spans:
        fail(f"no functions in {path}")
    _ = lines
    return spans


def cover_check_py() -> tuple[set[int], float]:
    tracer = trace.Trace(count=1, trace=0, ignoredirs=[sys.prefix, sys.exec_prefix])
    env_pythonpath = os.environ.get("PYTHONPATH", "")
    os.environ["PYTHONPATH"] = str(LITURGY) + (os.pathsep + env_pythonpath if env_pythonpath else "")

    def exercise() -> None:
        import unittest

        loader = unittest.TestLoader()
        suite = unittest.TestSuite()
        sys.path.insert(0, str(LITURGY))
        suite.addTests(loader.discover(str(LITURGY), pattern="test_check.py"))
        for layer in ("bdd", "tdd", "mbt", "pbt"):
            folder = REPO / "tests" / layer
            sys.path.insert(0, str(folder))
            suite.addTests(loader.discover(str(folder), pattern="test_*.py", top_level_dir=str(folder)))
        result = unittest.TextTestRunner(verbosity=1).run(suite)
        if not result.wasSuccessful():
            fail("coverage exercise failed")

    tracer.runfunc(exercise)
    counts = tracer.results().counts
    executed = {lineno for (filename, lineno), hits in counts.items() if Path(filename).resolve() == CHECK and hits > 0}
    needed = executable_lines(CHECK)
    covered = needed & executed
    percent = (100.0 * len(covered) / len(needed)) if needed else 0.0
    return executed, percent


def cmd_coverage() -> None:
    floor = float(os.environ.get("LITURGY_COVERAGE_MIN", "70"))
    _executed, percent = cover_check_py()
    print(f"coverage liturgy-workflow/check.py {percent:.1f}% floor {floor:.1f}%")
    llvm = shutil.which("cargo-llvm-cov")
    if llvm:
        result = run(["cargo", "llvm-cov", "--locked", "-p", "ensembly-schema", "--lib", "--features", "opportunity-finder"])
        print(result.stdout)
        if result.returncode != 0:
            fail("cargo-llvm-cov failed")
    else:
        print("cargo-llvm-cov not installed; Python trace coverage is the measured path")
    if percent + 1e-9 < floor:
        fail(f"coverage {percent:.1f}% is below floor {floor:.1f}%")


def cmd_crap() -> None:
    limit = float(os.environ.get("LITURGY_CRAP_MAX", "30"))
    executed, percent = cover_check_py()
    print(f"coverage used for CRAP {percent:.1f}%")
    worst = 0.0
    failed = []
    for name, start, end, complexity in function_spans(CHECK):
        needed = {lineno for lineno in executable_lines(CHECK) if start <= lineno <= end}
        if not needed:
            coverage = 1.0
        else:
            coverage = len(needed & executed) / len(needed)
        crap = (complexity ** 2) * ((1.0 - coverage) ** 3) + complexity
        print(f"CRAP {crap:.2f} cc={complexity} cov={coverage:.2f} {name}")
        worst = max(worst, crap)
        if crap > limit:
            failed.append(f"{name} CRAP {crap:.2f} > {limit:.0f}")
    print(f"worst CRAP {worst:.2f} limit {limit:.0f}")
    if failed:
        fail("CRAP limit exceeded:\n" + "\n".join(failed))


def load_check(path: Path):
    spec = importlib.util.spec_from_file_location("check_under_mutation", path)
    if spec is None or spec.loader is None:
        fail(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def mutant_killed(module) -> bool:
    try:
        module.parse_tsv("id\tharness\nskill\t\n", ["id", "harness"])
        empty_cell_killed = True
    except ValueError as exc:
        empty_cell_killed = "empty cell" not in str(exc)
    retry_findings = module.validate_decision(
        {
            "kind": "liturgy-route",
            "host": "laptop-1",
            "intent": "layered verification",
            "forest": "product",
            "entry": "liturgy-workflow",
            "walk": ["liturgy-workflow"],
            "summit": "ok",
            "retries": 3,
            "index_hash": "ab" * 32,
        }
    )
    retry_killed = not any(item.startswith("bad-retries:") for item in retry_findings)
    host_findings = module.validate_decision(
        {
            "kind": "liturgy-route",
            "host": "box",
            "intent": "layered verification",
            "forest": "product",
            "entry": "liturgy-workflow",
            "walk": ["liturgy-workflow"],
            "summit": "ok",
            "retries": 0,
            "index_hash": "ab" * 32,
        }
    )
    host_killed = not any(item.startswith("bad-host:") for item in host_findings)
    return empty_cell_killed or retry_killed or host_killed


def cmd_mutate() -> None:
    mutants = shutil.which("cargo-mutants")
    if mutants:
        print("cargo-mutants is installed; Python checker mutation still runs as the required kill proof")
    source = CHECK.read_text(encoding="utf-8")
    replacements = [
        (
            '        if any(cell == "" for cell in cells):\n            raise ValueError(f"line {index} has an empty cell")',
            "        if False:\n            raise ValueError(f\"line {index} has an empty cell\")",
        ),
        (
            'if not isinstance(record["retries"], int) or not 0 <= record["retries"] <= 2:',
            'if not isinstance(record["retries"], int) or not 0 <= record["retries"] <= 99:',
        ),
        (
            'HOST_ALIAS = ("laptop-1", "laptop-2", "mac-mini")',
            'HOST_ALIAS = ("laptop-1", "laptop-2", "mac-mini", "box")',
        ),
    ]
    killed = 0
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp) / "check.py"
        for old, new in replacements:
            if old not in source:
                fail(f"mutation anchor missing: {old}")
            mutated = source.replace(old, new, 1)
            if mutated == source:
                fail("mutation produced no change")
            work.write_text(mutated, encoding="utf-8")
            module = load_check(work)
            if not mutant_killed(module):
                fail(f"mutant survived: {old.splitlines()[0]}")
            killed += 1
            print(f"killed mutant: {old.splitlines()[0]}")
    if killed != len(replacements):
        fail("mutation kill count mismatch")
    print(f"mutation killed {killed} mutants")


def parse_invariant_ids(text: str) -> list[str]:
    ids = ID_RE.findall(text)
    ordered = []
    for item in ids:
        if item not in ordered:
            ordered.append(item)
    return ordered


def cmd_formal() -> None:
    if not INVARIANTS.is_file():
        fail("missing docs/invariants.md")
    text = INVARIANTS.read_text(encoding="utf-8")
    ids = parse_invariant_ids(text)
    if not ids:
        fail("docs/invariants.md has no INV- or ST- IDs")
    if "INV-001" not in ids:
        fail("docs/invariants.md is missing INV-001")
    if "| ID |" not in text or "## Invariant list" not in text or "## State-transition table" not in text:
        fail("docs/invariants.md is missing the required tables")
    transitions = TRANSITION_RE.findall(text)
    st_rows = [row for row in transitions if row[0].startswith("ST-")]
    if not st_rows:
        fail("docs/invariants.md has no structured state transitions")
    print(f"formal invariants {len(ids)} structured transitions {len(st_rows)}")
    kani = shutil.which("kani") or shutil.which("cargo-kani")
    if kani:
        result = run(["cargo", "test", "--locked", "-p", "evalbench-core", "--test", "kani_gate", "--", "--ignored", "--nocapture"])
        print(result.stdout)
        if result.returncode != 0:
            fail("kani check failed")
    else:
        print("kani not installed; invariant table structure is the formal check")


def cmd_drift() -> None:
    if not INVARIANTS.is_file():
        fail("missing docs/invariants.md")
    text = INVARIANTS.read_text(encoding="utf-8")
    ids = parse_invariant_ids(text)
    if not ids:
        fail("no invariant IDs to drift-check")
    haystack = []
    for folder in (REPO / "tests" / "mbt", REPO / "tests" / "pbt"):
        if not folder.is_dir():
            fail(f"missing {folder}")
        for path in folder.rglob("*"):
            if path.is_file() and path.suffix in {".py", ".md", ".txt"}:
                haystack.append(path.read_text(encoding="utf-8"))
    blob = "\n".join(haystack)
    missing = [item for item in ids if item not in blob]
    if missing:
        fail("drift: IDs missing from tests/mbt or tests/pbt: " + ", ".join(missing))
    print(f"drift checked {len(ids)} IDs")


def cmd_rc() -> None:
    sys.path.insert(0, str(LITURGY))
    import check

    cases = []

    def expect_error(label, fn):
        try:
            fn()
        except ValueError:
            cases.append(label)
            return
        fail(f"RC case did not fail: {label}")

    expect_error("missing-newline", lambda: check.parse_tsv("id\tharness", ["id", "harness"]))
    expect_error("empty-cell", lambda: check.parse_tsv("id\tharness\nskill\t\n", ["id", "harness"]))
    expect_error("bad-header", lambda: check.parse_tsv("nope\n", ["id"]))
    expect_error("reference-edit", lambda: check.refuse_reference_edit("reference/skills/x/SKILL.md"))

    findings = check.validate_decision(
        {
            "kind": "liturgy-route",
            "host": "box",
            "intent": "layered verification",
            "forest": "product",
            "entry": "liturgy-workflow",
            "walk": ["liturgy-workflow"],
            "summit": "ok",
            "retries": 0,
            "index_hash": "ab" * 32,
        }
    )
    if not any(item.startswith("bad-host:") for item in findings):
        fail("RC host alias check failed")
    cases.append("bad-host")

    traversal = check.validate_tables(
        check.MIN_SCHEMA,
        {
            "skills": [
                {
                    "id": "liturgy-workflow",
                    "harness": "reference",
                    "source": "reference",
                    "path": "../etc/passwd",
                    "description": "x",
                    "triggers": "x",
                    "content_hash": "ab" * 32,
                }
            ],
            "forests": [],
            "entries": [],
            "next": [],
            "guards": [],
            "harness_map": [{"harness": name, "install_rule": "x", "load_rule": "y"} for name in check.HARNESSES],
        },
    )
    if not any(item.startswith("bad-path:") for item in traversal):
        fail("RC path traversal was not refused")
    cases.append("path-traversal")

    unknown = run([sys.executable, str(CHECK), "not-a-command"], cwd=LITURGY)
    if unknown.returncode != 2:
        fail("RC unknown command did not exit 2")
    cases.append("unknown-command")

    refresh = run(
        [sys.executable, str(CHECK), "refresh", "--root", str(LITURGY / "reference" / "skills")],
        cwd=LITURGY,
    )
    if refresh.returncode == 0:
        fail("RC refresh of reference folder succeeded")
    cases.append("reference-refresh")

    print("RC cases passed: " + ", ".join(cases))


def main(argv: list[str]) -> None:
    if len(argv) != 2:
        fail("usage: liturgy_guard_metrics.py mutate|coverage|crap|formal|rc|drift")
    command = argv[1]
    dispatch = {
        "mutate": cmd_mutate,
        "coverage": cmd_coverage,
        "crap": cmd_crap,
        "formal": cmd_formal,
        "rc": cmd_rc,
        "drift": cmd_drift,
    }
    if command not in dispatch:
        fail(f"unknown command {command}")
    dispatch[command]()


if __name__ == "__main__":
    main(sys.argv)
