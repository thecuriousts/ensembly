#!/usr/bin/env python3
"""Metrics helpers for Liturgy Guard: mutation, coverage, CRAP, formal, RC, drift."""

from __future__ import annotations

import ast
import copy
import importlib.util
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import trace
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
LITURGY = REPO / "liturgy-workflow"
CHECK = LITURGY / "check.py"
INVARIANTS = REPO / "docs" / "invariants.md"
RECORD_RS = REPO / "crates" / "ensembly-schema" / "src" / "record.rs"
ID_RE = re.compile(r"\b((?:INV|ST)-\d{3})\b")
TRANSITION_RE = re.compile(
    r"^\|\s*((?:INV|ST)-\d{3})\s*\|\s*([^|]+)\|\s*([^|]+)\|\s*([^|]+)\|",
    re.MULTILINE,
)

MUTATION_TARGETS = {
    "parse_tsv",
    "validate_decision",
    "_skill_path_is_bad",
    "skill_tree_findings",
    "overlay_manifest_findings",
    "index_hash_findings",
    "check_graph_soundness",
}

COMPARE_SWAPS = {
    ast.Eq: ast.NotEq,
    ast.NotEq: ast.Eq,
    ast.In: ast.NotIn,
    ast.NotIn: ast.In,
    ast.LtE: ast.Gt,
    ast.Gt: ast.LtE,
}

BOOL_SWAPS = {
    ast.And: ast.Or,
    ast.Or: ast.And,
}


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
    return spans


def cover_check_py() -> tuple[set[int], float]:
    tracer = trace.Trace(count=1, trace=0, ignoredirs=[sys.prefix, sys.exec_prefix])
    env_pythonpath = os.environ.get("PYTHONPATH", "")
    os.environ["PYTHONPATH"] = str(LITURGY) + (os.pathsep + env_pythonpath if env_pythonpath else "")

    def exercise() -> None:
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
        coverage = 1.0 if not needed else len(needed & executed) / len(needed)
        crap = (complexity ** 2) * ((1.0 - coverage) ** 3) + complexity
        print(f"CRAP {crap:.2f} cc={complexity} cov={coverage:.2f} {name}")
        worst = max(worst, crap)
        if crap > limit:
            failed.append(f"{name} CRAP {crap:.2f} > {limit:.0f}")
    print(f"worst CRAP {worst:.2f} limit {limit:.0f}")
    if failed:
        fail("CRAP limit exceeded:\n" + "\n".join(failed))


def load_module_from(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        fail(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _collect_mutation_sites(tree: ast.Module) -> list[tuple[str, int, str, int]]:
    """Return list of (fn_name, node_index, kind, op_index)."""
    sites: list[tuple[str, int, str, int]] = []
    for stmt in tree.body:
        if not isinstance(stmt, ast.FunctionDef) or stmt.name not in MUTATION_TARGETS:
            continue
        for idx, node in enumerate(ast.walk(stmt)):
            if isinstance(node, ast.Compare):
                for op_i, op in enumerate(node.ops):
                    if type(op) in COMPARE_SWAPS:
                        sites.append((stmt.name, idx, "cmp", op_i))
            elif isinstance(node, ast.BoolOp) and type(node.op) in BOOL_SWAPS:
                sites.append((stmt.name, idx, "bool", 0))
    return sites


def _apply_ast_mutation(tree: ast.Module, site: tuple[str, int, str, int]) -> tuple[ast.Module, str]:
    fn_name, node_index, kind, op_index = site
    cloned = copy.deepcopy(tree)
    for stmt in cloned.body:
        if not isinstance(stmt, ast.FunctionDef) or stmt.name != fn_name:
            continue
        node = list(ast.walk(stmt))[node_index]
        if kind == "cmp" and isinstance(node, ast.Compare):
            old_op = node.ops[op_index]
            new_op = COMPARE_SWAPS[type(old_op)]()
            node.ops[op_index] = new_op
            label = f"{fn_name}:L{getattr(node, 'lineno', 0)} {type(old_op).__name__}->{type(new_op).__name__}"
            return cloned, label
        if kind == "bool" and isinstance(node, ast.BoolOp):
            old_op = node.op
            new_op = BOOL_SWAPS[type(old_op)]()
            node.op = new_op
            label = f"{fn_name}:L{getattr(node, 'lineno', 0)} {type(old_op).__name__}->{type(new_op).__name__}"
            return cloned, label
    fail(f"mutation site not found: {site}")
    raise AssertionError("unreachable")


def _load_mutation_test_modules() -> tuple[list[object], unittest.TestSuite]:
    """Load real Python check suites (skipping cargo-test subprocess classes)."""
    sys.path.insert(0, str(LITURGY))
    sys.path.insert(0, str(REPO / "tests" / "tdd"))
    sys.path.insert(0, str(REPO / "tests" / "mbt"))
    sys.path.insert(0, str(REPO / "tests" / "pbt"))
    import test_check  # type: ignore[import-not-found]
    import test_check_edges  # type: ignore[import-not-found]
    import test_invariants  # type: ignore[import-not-found]
    import test_walk_and_record  # type: ignore[import-not-found]

    loader = unittest.TestLoader()
    suite = unittest.TestSuite()
    suite.addTests(loader.loadTestsFromModule(test_check_edges))
    suite.addTests(loader.loadTestsFromModule(test_check))
    suite.addTests(loader.loadTestsFromTestCase(test_walk_and_record.LiturgyWalkModel))
    suite.addTests(loader.loadTestsFromTestCase(test_invariants.ParseTsvProperties))
    suite.addTests(loader.loadTestsFromTestCase(test_invariants.RouteProperties))
    return [test_check_edges, test_check, test_walk_and_record, test_invariants], suite


def _run_suite_with_check(modules: list[object], suite: unittest.TestSuite, module_obj: object) -> bool:
    prev_sys = sys.modules.get("check")
    prev_refs = [(mod, getattr(mod, "check")) for mod in modules]
    sys.modules["check"] = module_obj  # type: ignore[assignment]
    for mod in modules:
        setattr(mod, "check", module_obj)
    try:
        result = unittest.TextTestRunner(stream=io.StringIO(), failfast=True).run(suite)
        return result.wasSuccessful()
    finally:
        if prev_sys is None:
            sys.modules.pop("check", None)
        else:
            sys.modules["check"] = prev_sys
        for mod, old_ref in prev_refs:
            setattr(mod, "check", old_ref)


def cmd_mutate() -> None:
    mutants = shutil.which("cargo-mutants")
    if mutants:
        print("cargo-mutants is installed; Python AST mutation still runs as the required kill proof")
    source = CHECK.read_text(encoding="utf-8")
    tree = ast.parse(source)
    sites = _collect_mutation_sites(tree)
    if len(sites) < 10:
        fail(f"mutation produced too few sites: {len(sites)} (expected >= 10)")

    test_modules, _ = _load_mutation_test_modules()

    def build_suite():
        loader = unittest.TestLoader()
        suite = unittest.TestSuite()
        for mod in test_modules:
            if mod.__name__ in ("test_check_edges", "test_check"):
                suite.addTests(loader.loadTestsFromModule(mod))
            elif mod.__name__ == "test_walk_and_record":
                suite.addTests(loader.loadTestsFromTestCase(mod.LiturgyWalkModel))
            elif mod.__name__ == "test_invariants":
                suite.addTests(loader.loadTestsFromTestCase(mod.ParseTsvProperties))
                suite.addTests(loader.loadTestsFromTestCase(mod.RouteProperties))
        return suite

    with tempfile.TemporaryDirectory() as tmp:
        tmp_lw = Path(tmp) / "liturgy-workflow"
        shutil.copytree(
            LITURGY,
            tmp_lw,
            ignore=shutil.ignore_patterns("__pycache__", "*.bak"),
        )
        work = tmp_lw / "check.py"

        # Baseline must pass before mutating.
        base_mod = load_module_from("check_baseline", work)
        if not _run_suite_with_check(test_modules, build_suite(), base_mod):
            fail("mutation baseline failed before injecting mutants")

        killed = 0
        survivors: list[str] = []
        for index, site in enumerate(sites):
            mutated_tree, label = _apply_ast_mutation(tree, site)
            work.write_text(ast.unparse(mutated_tree) + "\n", encoding="utf-8")
            mutated_mod = load_module_from(f"check_mutant_{index}", work)
            passed = _run_suite_with_check(test_modules, build_suite(), mutated_mod)
            if passed:
                survivors.append(label)
            else:
                killed += 1

    print(f"mutation generated {len(sites)} killed {killed} survived {len(survivors)}")
    if survivors:
        for label in survivors:
            print(f"survivor: {label}", file=sys.stderr)
        fail(f"mutation failed: {len(survivors)} surviving mutant(s)")


def parse_invariant_ids(text: str) -> list[str]:
    ids = ID_RE.findall(text)
    ordered = []
    for item in ids:
        if item not in ordered:
            ordered.append(item)
    return ordered


def _parse_rust_enum_variants(source: str, enum_name: str) -> list[str]:
    """Extract top-level variant identifiers from a Rust enum using brace depth."""
    match = re.search(rf"\bpub\s+enum\s+{re.escape(enum_name)}\s*\{{", source)
    if not match:
        fail(f"could not locate pub enum {enum_name} in {RECORD_RS}")
    start = match.end()
    depth = 1
    pos = start
    while pos < len(source) and depth > 0:
        ch = source[pos]
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
        pos += 1
    body = source[start : pos - 1]
    variants: list[str] = []
    inner_depth = 0
    for raw_line in body.splitlines():
        line = raw_line.split("//", 1)[0].strip()
        if inner_depth == 0 and line and not line.startswith("#"):
            vmatch = re.match(r"^([A-Z][A-Za-z0-9_]*)\b", line)
            if vmatch:
                variants.append(vmatch.group(1))
        inner_depth += line.count("{") - line.count("}")
    return variants


class _PassingTestRecorder(unittest.TestResult):
    def __init__(self) -> None:
        super().__init__()
        self.passed_ids: list[str] = []

    def addSuccess(self, test: unittest.TestCase) -> None:
        super().addSuccess(test)
        self.passed_ids.append(test.id())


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

    sys.path.insert(0, str(LITURGY))
    import check  # type: ignore[import-not-found]

    tables = check._load_tables(LITURGY)
    soundness = check.check_graph_soundness(tables)
    if soundness:
        fail("formal graph soundness failed: " + ", ".join(soundness))
    first = json.dumps(check.export_graph(LITURGY), indent=2, sort_keys=True)
    second = json.dumps(check.export_graph(LITURGY), indent=2, sort_keys=True)
    if first != second:
        fail("formal graph export is non-deterministic")

    print(f"formal invariants {len(ids)} structured transitions {len(st_rows)} graph sound deterministic")
    kani = shutil.which("kani") or shutil.which("cargo-kani")
    if kani:
        result = run(["cargo", "test", "--locked", "-p", "evalbench-core", "--test", "kani_gate", "--", "--ignored", "--nocapture"])
        print(result.stdout)
        if result.returncode != 0:
            fail("kani check failed")
    elif os.environ.get("LITURGY_REQUIRE_KANI") == "1":
        fail("kani is required (LITURGY_REQUIRE_KANI=1) but not installed")
    else:
        print("kani not installed; invariant table and graph soundness are the formal check")


def cmd_drift() -> None:
    if not INVARIANTS.is_file():
        fail("missing docs/invariants.md")
    text = INVARIANTS.read_text(encoding="utf-8")
    ids = parse_invariant_ids(text)
    if not ids:
        fail("no invariant IDs to drift-check")

    # Direction 1: every declared INV-/ST- ID must match a passing test method in tests/mbt or tests/pbt.
    loader = unittest.TestLoader()
    suite = unittest.TestSuite()
    for folder in (REPO / "tests" / "mbt", REPO / "tests" / "pbt"):
        if not folder.is_dir():
            fail(f"missing {folder}")
        sys.path.insert(0, str(folder))
        suite.addTests(loader.discover(str(folder), pattern="test_*.py", top_level_dir=str(folder)))
    recorder = _PassingTestRecorder()
    suite.run(recorder)
    if not recorder.wasSuccessful():
        fail(f"drift: tests/mbt or tests/pbt failed ({len(recorder.failures)} failures, {len(recorder.errors)} errors)")
    passed_blob = "\n".join(recorder.passed_ids).lower()
    missing = [item for item in ids if item.lower().replace("-", "_") not in passed_blob]
    if missing:
        fail("drift: IDs missing from passing tests/mbt or tests/pbt methods: " + ", ".join(missing))

    # Direction 2: code enums and walk states must be declared in docs/invariants.md.
    record_src = RECORD_RS.read_text(encoding="utf-8")
    reverse_missing: list[str] = []
    for enum_name in ("Status", "EventKind"):
        for variant in _parse_rust_enum_variants(record_src, enum_name):
            if variant not in text:
                reverse_missing.append(f"{enum_name}::{variant}")
    schema = json.loads((LITURGY / "rules" / "schema.json").read_text(encoding="utf-8"))
    for state in schema.get("walk", {}).get("states", []):
        if state not in text:
            reverse_missing.append(f"walk.{state}")
    if reverse_missing:
        fail("reverse-drift: code symbols missing from docs/invariants.md: " + ", ".join(reverse_missing))

    print(f"drift checked {len(ids)} IDs across {len(recorder.passed_ids)} passing tests (bidirectional ok)")


def cmd_rc() -> None:
    sys.path.insert(0, str(LITURGY))
    import check  # type: ignore[import-not-found]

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

    # Tampered overlay.json SHA-256 must fail.
    with tempfile.TemporaryDirectory() as tmp:
        skill = Path(tmp) / "liturgy-workflow"
        ov = skill / "overlays" / "demo"
        ov.mkdir(parents=True)
        (ov / "a.md").write_text("tampered\n", encoding="utf-8")
        (ov / "overlay.json").write_text(
            json.dumps(
                {
                    "schema_version": check.OVERLAY_SCHEMA,
                    "overlay": "demo",
                    "repo": "org/demo",
                    "commit": "a" * 40,
                    "files": {"a.md": {"upstream": "docs/a.md", "sha256": "0" * 64}},
                }
            ),
            encoding="utf-8",
        )
        ov_findings = check.overlay_manifest_findings(skill)
        if not any(item.startswith("bad-hash:") for item in ov_findings):
            fail("RC tampered overlay manifest was not caught")
    cases.append("overlay-tamper")

    # Unknown ablate target must raise ValueError.
    tables = check._load_tables(LITURGY)
    expect_error("ablate-unknown", lambda: check.ablate_tables(tables, drop_entry="no such entry"))

    # Graph soundness must catch a cycle and a dead end.
    cyclic = {
        "forests": [{"forest": "f", "entry_skill": "a", "status": "active"}],
        "next": [
            {"from_skill": "a", "condition": "go", "to_skill": "b", "status": "active"},
            {"from_skill": "b", "condition": "back", "to_skill": "a", "status": "active"},
        ],
    }
    cycle_findings = check.check_graph_soundness(cyclic)
    if not any(item.startswith("cycle:") for item in cycle_findings) or not any(
        item.startswith("dead-end:") for item in cycle_findings
    ):
        fail("RC graph soundness failed to catch cycle and dead-end")
    cases.append("graph-cycle-dead-end")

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
