"""Checks for the liturgy tables.

The tables are the router. These tests name the failures the check must catch.
"""

import importlib.util
import hashlib
import json
import shutil
import tempfile
import unittest
from contextlib import redirect_stderr
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path

import check

ROOT = Path(__file__).resolve().parent


def row_skill(skill_id):
    return {
        "id": skill_id,
        "harness": "reference",
        "source": "reference",
        "path": f"reference/skills/{skill_id}/SKILL.md",
        "description": f"{skill_id} does one job.",
        "triggers": skill_id,
        "content_hash": "ab" * 32,
    }


def base_tables():
    return {
        "forests": [
            {
                "forest": "context",
                "entry_skill": "ai-optimization",
                "purpose": "Shrink context before synthesis.",
                "summit_proof": "The note names the files the next skill may open.",
                "status": "active",
                "origin": "seed",
            }
        ],
        "entries": [
            {
                "intent_pattern": "shrink context",
                "forest": "context",
                "entry_skill": "ai-optimization",
                "status": "active",
                "origin": "seed",
            }
        ],
        "next": [
            {
                "from_skill": "ai-optimization",
                "condition": "summit",
                "to_skill": "stop",
                "status": "active",
                "origin": "seed",
            }
        ],
        "guards": [
            {
                "skill": "ai-optimization",
                "precondition": "the intent is one sentence",
                "status": "active",
                "origin": "seed",
            }
        ],
        "harness_map": [
            {
                "harness": name,
                "install_rule": f"project skill root for {name}",
                "load_rule": "Read the index. Load one skill.",
            }
            for name in ("cursor", "grok", "claude", "codex")
        ],
        "skills": [row_skill("ai-optimization")],
    }


class ValidateTablesTest(unittest.TestCase):
    def test_valid_tables_have_no_findings(self):
        self.assertEqual(check.validate_tables(check.MIN_SCHEMA, base_tables()), [])

    def test_retry_limit_must_be_two(self):
        schema = json.loads(json.dumps(check.MIN_SCHEMA))
        schema["walk"]["retry_limit"] = 3
        findings = check.validate_tables(schema, base_tables())
        self.assertIn("bad-retry-limit: 3", findings)

    def test_duplicate_skill_key_is_flagged(self):
        tables = base_tables()
        tables["skills"].append(row_skill("ai-optimization"))
        findings = check.validate_tables(check.MIN_SCHEMA, tables)
        self.assertTrue(any(item.startswith("duplicate-name:") for item in findings))

    def test_same_id_on_two_sources_is_allowed(self):
        tables = base_tables()
        pinned = row_skill("ai-optimization")
        pinned["source"] = "pinned"
        pinned["harness"] = "cursor"
        pinned["path"] = ".cursor/skills/ai-optimization/SKILL.md"
        tables["skills"].append(pinned)
        self.assertEqual(check.validate_tables(check.MIN_SCHEMA, tables), [])

    def test_shared_trigger_is_flagged(self):
        tables = base_tables()
        other = row_skill("architecture-synthesis")
        other["triggers"] = "ai-optimization"
        tables["skills"].append(other)
        findings = check.validate_tables(check.MIN_SCHEMA, tables)
        self.assertTrue(any(item.startswith("overlapping-triggers:") for item in findings))

    def test_intent_pattern_subset_is_flagged(self):
        tables = base_tables()
        tables["entries"].append(
            {
                "intent_pattern": "shrink context now",
                "forest": "context",
                "entry_skill": "ai-optimization",
                "status": "active",
                "origin": "seed",
            }
        )
        findings = check.validate_tables(check.MIN_SCHEMA, tables)
        self.assertTrue(any(item.startswith("overlapping-triggers:") for item in findings))

    def test_entry_skill_must_match_the_forest(self):
        tables = base_tables()
        tables["entries"][0]["entry_skill"] = "other-skill"
        findings = check.validate_tables(check.MIN_SCHEMA, tables)
        self.assertTrue(any(item.startswith("bad-entry:") for item in findings))

    def test_short_row_is_a_finding(self):
        with self.assertRaises(ValueError):
            check.parse_tsv("id\tharness\nonly-id\n", ["id", "harness"])


class RefreshTest(unittest.TestCase):
    def test_hand_row_stays_when_the_skill_is_gone(self):
        rows = [
            {
                "from_skill": "tidy-commit-push",
                "condition": "hand-ship",
                "to_skill": "stop",
                "status": "active",
                "origin": "hand",
            }
        ]
        out = check.refresh_rules(rows, set(), ["from_skill", "to_skill"], None)
        self.assertEqual(out, rows)
        self.assertEqual(rows[0]["status"], "active")

    def test_missing_skill_is_marked_and_kept(self):
        rows = [
            {
                "from_skill": "old-skill",
                "condition": "summit",
                "to_skill": "stop",
                "status": "active",
                "origin": "seed",
            }
        ]
        out = check.refresh_rules(rows, set(), ["from_skill", "to_skill"], None)
        self.assertEqual(len(out), 1)
        self.assertEqual(out[0]["status"], "removed")
        self.assertEqual(rows[0]["status"], "active")

    def test_returned_skill_is_active_again(self):
        rows = [
            {
                "skill": "old-skill",
                "precondition": "seen",
                "status": "removed",
                "origin": "refresh",
            }
        ]
        out = check.refresh_rules(rows, {"old-skill"}, ["skill"], None)
        self.assertEqual(out[0]["status"], "active")

    def test_indexed_skills_do_not_grow_new_guard_rows(self):
        guards = [
            {
                "skill": "ai-optimization",
                "precondition": "the intent is one sentence",
                "status": "active",
                "origin": "seed",
            }
        ]

        def make(skill_id):
            return {
                "skill": skill_id,
                "precondition": "seen",
                "status": "active",
                "origin": "refresh",
            }

        present = {"ai-optimization", "ste-orwell-writing"}
        out = check.refresh_rules(guards, present, ["skill"], make, set())
        self.assertEqual(out, guards)

    def test_indexed_skill_is_not_a_new_id(self):
        old = [row_skill("ai-optimization")]
        self.assertEqual(check.new_skill_ids(old, old), set())
        found = [row_skill("ai-optimization"), row_skill("ste-orwell-writing")]
        self.assertEqual(check.new_skill_ids(old, found), {"ste-orwell-writing"})

    def test_new_skill_appends_once_and_the_second_pass_matches(self):
        def make(skill_id):
            return {
                "skill": skill_id,
                "precondition": "seen",
                "status": "active",
                "origin": "refresh",
            }

        once = check.refresh_rules([], {"b", "a"}, ["skill"], make)
        twice = check.refresh_rules(once, {"b", "a"}, ["skill"], make)
        self.assertEqual([item["skill"] for item in once], ["a", "b"])
        self.assertEqual(once, twice)

    def test_index_keeps_reference_rows_and_is_stable(self):
        old = [row_skill("ai-optimization")]
        installed = row_skill("ai-optimization")
        installed["source"] = "installed"
        installed["harness"] = "cursor"
        installed["path"] = ".cursor/skills/ai-optimization/SKILL.md"
        installed["content_hash"] = "cd" * 32
        found = [installed]
        once = check.refresh_index(old, found)
        twice = check.refresh_index(once, found)
        self.assertEqual(once, twice)
        sources = {(item["source"], item["harness"]) for item in once}
        self.assertEqual(sources, {("reference", "reference"), ("installed", "cursor")})

    def test_index_drops_a_stale_installed_row(self):
        stale = row_skill("gone")
        stale["source"] = "installed"
        stale["harness"] = "cursor"
        stale["path"] = ".cursor/skills/gone/SKILL.md"
        once = check.refresh_index([stale, row_skill("ai-optimization")], [])
        self.assertEqual([item["id"] for item in once], ["ai-optimization"])

    def test_reference_path_is_refused(self):
        with self.assertRaises(ValueError):
            check.refuse_reference_edit("reference/skills/ai-optimization/SKILL.md")


class DecisionTest(unittest.TestCase):
    def test_record_accepts_a_host_alias(self):
        record = {
            "kind": "liturgy-route",
            "host": "laptop-1",
            "intent": "shrink context",
            "forest": "context",
            "entry": "ai-optimization",
            "walk": ["ai-optimization"],
            "summit": "The note names the files.",
            "retries": 2,
            "index_hash": "ab" * 32,
        }
        self.assertEqual(check.validate_decision(record), [])

    def test_record_rejects_a_third_retry(self):
        record = {
            "kind": "liturgy-route",
            "host": "laptop-2",
            "intent": "shrink context",
            "forest": "context",
            "entry": "ai-optimization",
            "walk": ["ai-optimization"],
            "summit": "The note names the files.",
            "retries": 3,
            "index_hash": "ab" * 32,
        }
        self.assertIn("bad-retries: 3", check.validate_decision(record))


class RefreshCommandTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.data = Path(self.tmp.name) / "liturgy"
        shutil.copytree(ROOT / "rules", self.data / "rules")
        shutil.copytree(ROOT / "index", self.data / "index")
        self.skills = Path(self.tmp.name) / ".cursor" / "skills"
        self.skills.mkdir(parents=True)

    def tearDown(self):
        self.tmp.cleanup()

    def _write_skill(self, directory, skill_id, description):
        directory.mkdir(parents=True, exist_ok=True)
        text = f"---\nname: {skill_id}\ndescription: {description}\n---\n# {skill_id}\n"
        (directory / "SKILL.md").write_text(text, encoding="utf-8")

    def _refresh(self, extra=None):
        argv = ["refresh", "--root", str(self.skills), "--data", str(self.data)]
        if extra:
            argv.extend(extra)
        return check.main(argv)

    def test_refresh_writes_new_rows_and_a_second_run_is_empty(self):
        self._write_skill(self.skills / "plain-note", "plain-note", "Write one plain note.")
        (self.skills / "plain-note" / "SKILL.md.bak").write_text("old\n", encoding="utf-8")
        self._write_skill(self.skills / "old.bak" / "skip", "old-bak", "Skip this backup.")
        hidden = self.skills / "reference" / "hidden"
        self._write_skill(hidden, "hidden-skill", "Do not index.")
        outside = Path(self.tmp.name) / "outside-skill"
        outside.mkdir()
        (outside / "SKILL.md").write_text(
            "---\nname: linked-note\ndescription: >\n  Follow the link.\n---\n# linked\n",
            encoding="utf-8",
        )
        (self.skills / "linked-note").symlink_to(outside, target_is_directory=True)
        guards = self.data / "rules" / "guards.tsv"
        guards.write_text(
            guards.read_text(encoding="utf-8")
            + "gone-skill\tseen\tactive\tseed\n"
            + "hand-only\thand precondition\tactive\thand\n"
            + "plain-note\tseen\tremoved\trefresh\n",
            encoding="utf-8",
        )
        first = StringIO()
        with redirect_stdout(first):
            code = self._refresh()
        self.assertEqual(code, 0)
        index = (self.data / "index" / "skills.tsv").read_text(encoding="utf-8")
        guard_text = guards.read_text(encoding="utf-8")
        self.assertIn("plain-note\tcursor\tinstalled\tplain-note/SKILL.md\t", index)
        self.assertIn("linked-note\tcursor\tinstalled\tlinked-note/SKILL.md\t", index)
        self.assertIn("Follow the link.", index)
        self.assertIn("liturgy-workflow\treference\treference\t", index)
        self.assertNotIn("old-bak", index)
        self.assertNotIn("hidden-skill", index)
        self.assertNotIn("SKILL.md.bak", index)
        self.assertNotIn("/home/", index)
        self.assertNotIn(str(self.tmp.name), index)
        self.assertEqual(guard_text.count("plain-note\t"), 1)
        self.assertIn("plain-note\tseen\tactive\trefresh", guard_text)
        self.assertIn("linked-note\tseen\tactive\trefresh", guard_text)
        self.assertIn("gone-skill\tseen\tremoved\tseed", guard_text)
        self.assertIn("hand-only\thand precondition\tactive\thand", guard_text)
        self.assertNotIn("diff empty", first.getvalue())
        files = {
            path: path.read_bytes()
            for path in self.data.rglob("*")
            if path.is_file()
        }
        second = StringIO()
        with redirect_stdout(second):
            again = self._refresh()
        self.assertEqual(again, 0)
        self.assertEqual(second.getvalue().strip(), "diff empty")
        self.assertEqual(
            files,
            {path: path.read_bytes() for path in self.data.rglob("*") if path.is_file()},
        )
        self.assertEqual(check.index_hash_findings(self.data), [])

    def test_refresh_keeps_the_other_source(self):
        self._write_skill(self.skills / "plain-note", "plain-note", "Write one plain note.")
        self.assertEqual(self._refresh(["--source", "pinned"]), 0)
        self.assertEqual(self._refresh(["--source", "installed"]), 0)
        index = (self.data / "index" / "skills.tsv").read_text(encoding="utf-8")
        self.assertIn("plain-note\tcursor\tpinned\t", index)
        self.assertIn("plain-note\tcursor\tinstalled\t", index)

    def test_refresh_refuses_the_reference_folder(self):
        sample = self.data / "reference" / "skills" / "sample"
        self._write_skill(sample, "sample-skill", "Leave this file.")
        before = sample.joinpath("SKILL.md").read_bytes()
        index_before = (self.data / "index" / "skills.tsv").read_bytes()
        code = check.main(
            ["refresh", "--root", str(self.data / "reference" / "skills"), "--data", str(self.data)]
        )
        self.assertEqual(code, 1)
        self.assertEqual(sample.joinpath("SKILL.md").read_bytes(), before)
        self.assertEqual((self.data / "index" / "skills.tsv").read_bytes(), index_before)

    def test_refresh_asks_for_a_harness_when_the_root_has_none(self):
        bare = Path(self.tmp.name) / "skills-plain"
        self._write_skill(bare / "plain-note", "plain-note", "Write one plain note.")
        before = (self.data / "index" / "skills.tsv").read_bytes()
        code = check.main(["refresh", "--root", str(bare), "--data", str(self.data)])
        self.assertEqual(code, 2)
        self.assertEqual((self.data / "index" / "skills.tsv").read_bytes(), before)

    def test_default_command_checks_the_repo(self):
        self.assertEqual(check.main([]), 0)

    def test_unknown_command_is_refused(self):
        self.assertEqual(check.main(["nope"]), 2)


def _write_skill_tree(skill, extra=None):
    skill.mkdir(parents=True, exist_ok=True)
    (skill / "SKILL.md").write_text(
        "---\nname: liturgy-workflow\ndescription: Portable skill tree.\n---\n# skill\n",
        encoding="utf-8",
    )
    refs = skill / "references"
    refs.mkdir()
    (refs / "sdlc-core.md").write_text("# core\n", encoding="utf-8")
    overlay = skill / "overlays" / "visualizer"
    overlay.mkdir(parents=True)
    (overlay / "README.md").write_text("# overlay\n", encoding="utf-8")
    (overlay / "liturgy-scripts.json").write_text('{"scripts": {}}\n', encoding="utf-8")
    if extra:
        extra(skill)


class SkillTreeTest(unittest.TestCase):
    def test_references_folder_is_allowed(self):
        with tempfile.TemporaryDirectory() as tmp:
            skill = Path(tmp) / "liturgy-workflow"
            _write_skill_tree(skill)
            self.assertEqual(check.skill_tree_findings(skill), [])

    def test_nested_overlay_project_and_json_are_allowed(self):
        with tempfile.TemporaryDirectory() as tmp:
            skill = Path(tmp) / "liturgy-workflow"
            _write_skill_tree(skill)
            nested = skill / "overlays" / "visualizer" / "liturgy-scripts.json"
            self.assertTrue(nested.is_file())
            self.assertEqual(check.skill_tree_findings(skill), [])

    def test_unknown_top_level_skill_subdirectory_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            skill = Path(tmp) / "liturgy-workflow"
            _write_skill_tree(skill)
            (skill / "scripts").mkdir()
            (skill / "scripts" / "extra.sh").write_text("echo no\n", encoding="utf-8")
            findings = check.skill_tree_findings(skill)
            self.assertTrue(any(item.startswith("unknown-skill-dir:") for item in findings))
            self.assertTrue(any("scripts" in item for item in findings))

    def test_skill_tree_hash_covers_references_and_overlays(self):
        with tempfile.TemporaryDirectory() as tmp:
            skill = Path(tmp) / "liturgy-workflow"
            _write_skill_tree(skill)
            first = check.skill_tree_hash(skill)
            second = check.skill_tree_hash(skill)
            self.assertEqual(first, second)
            self.assertRegex(first, r"^[0-9a-f]{64}$")
            only_skill = Path(tmp) / "plain"
            only_skill.mkdir()
            (only_skill / "SKILL.md").write_bytes((skill / "SKILL.md").read_bytes())
            self.assertNotEqual(first, check.skill_tree_hash(only_skill))
            (skill / "overlays" / "visualizer" / "liturgy-scripts.json").write_text(
                '{"scripts": {"liturgy:guard": "bash scripts/liturgy-guard.sh"}}\n',
                encoding="utf-8",
            )
            self.assertNotEqual(first, check.skill_tree_hash(skill))

    def test_skill_tree_skips_pycache_and_bak_entries(self):
        with tempfile.TemporaryDirectory() as tmp:
            skill = Path(tmp) / "liturgy-workflow"
            _write_skill_tree(skill)
            (skill / "__pycache__").mkdir()
            (skill / "notes.bak").write_text("backup\n", encoding="utf-8")
            self.assertEqual(check.skill_tree_findings(skill), [])

    def test_shipped_skill_tree_matches_the_index_hash(self):
        skill = ROOT / "reference" / "skills" / "liturgy-workflow"
        self.assertTrue((skill / "references").is_dir())
        self.assertTrue((skill / "overlays" / "visualizer").is_dir())
        self.assertEqual(check.skill_tree_findings(skill), [])
        rows = check.parse_tsv(
            (ROOT / "index" / "skills.tsv").read_text(encoding="utf-8"),
            check.TABLES["skills"]["columns"],
        )
        row = next(item for item in rows if item["id"] == "liturgy-workflow")
        self.assertEqual(row["content_hash"], check.skill_tree_hash(skill))
        skill_text = (skill / "SKILL.md").read_text(encoding="utf-8")
        self.assertNotIn("docs/liturgy/", skill_text)
        self.assertNotIn("/" + "workspace" + "/", skill_text)
        self.assertIn("references/sdlc-core.md", skill_text)
        self.assertIn("overlays/visualizer/", skill_text)
        self.assertGreaterEqual(skill_text.count("```mermaid"), 2)


class RootTest(unittest.TestCase):
    def test_repo_tables_match_the_schema(self):
        self.assertEqual(check.validate_root(ROOT), [])

    def test_hash_mismatch_is_a_finding(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            shutil.copytree(ROOT / "rules", root / "rules")
            shutil.copytree(ROOT / "index", root / "index")
            skill = root / "reference" / "skills" / "liturgy-workflow"
            skill.mkdir(parents=True)
            (skill / "SKILL.md").write_text("changed\n", encoding="utf-8")
            text = (root / "index" / "skills.tsv").read_text(encoding="utf-8")
            # Point one reference row at this file with a hash that cannot match.
            lines = text.splitlines()
            header, rows = lines[0], lines[1:]
            rows = [row for row in rows if not row.startswith("liturgy-workflow\t")]
            rows.append(
                "liturgy-workflow\treference\treference\t"
                "reference/skills/liturgy-workflow/SKILL.md\t"
                "changed\tliturgy-workflow\t" + ("ab" * 32)
            )
            (root / "index" / "skills.tsv").write_text(
                header + "\n" + "\n".join(rows) + "\n", encoding="utf-8"
            )
            findings = check.validate_root(root)
            self.assertTrue(any(item.startswith("bad-hash:") for item in findings))

    def test_default_skill_names_the_project_init_contract(self):
        skill = (
            ROOT / "reference" / "skills" / "liturgy-workflow" / "SKILL.md"
        ).read_text(encoding="utf-8")
        readme = (ROOT / "README.md").read_text(encoding="utf-8")
        for needle in (
            "Liturgy Guard Project init Contract",
            "liturgy:bdd",
            "liturgy:tdd",
            "liturgy:mbt",
            "liturgy:pbt",
            "liturgy:mutate",
            "liturgy:coverage",
            "liturgy:crap",
            "liturgy:formal",
            "liturgy:rc",
            "liturgy:guard",
            "tests/bdd/",
            "tests/tdd/",
            "tests/mbt/",
            "tests/pbt/",
            "scripts/liturgy-guard",
            ".github/workflows/liturgy-guard.yml",
            "docs/invariants.md",
            "prompts/refresh.prompt.md",
        ):
            self.assertIn(needle, skill)
        self.assertIn("Liturgy Workflow", skill)
        self.assertIn("Liturgy Guard", skill)
        self.assertIn("`adaptate`", skill)
        self.assertIn("optional", readme.lower())
        self.assertIn("liturgy-workflow", readme)
        self.assertIn("Liturgy Guard", readme)


class LabeledRefreshTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.data = Path(self.tmp.name) / "liturgy"
        shutil.copytree(ROOT / "rules", self.data / "rules")
        shutil.copytree(ROOT / "index", self.data / "index")
        (self.data / "rules" / "active-work.tsv").write_text(
            "work\nnote route\ncount lines\nmeasure lines\n",
            encoding="utf-8",
        )
        self.user = ROOT / "fixtures" / "cursor-user"
        self.cache = Path(self.tmp.name) / "cache"
        shutil.copytree(ROOT / "fixtures" / "cursor-plugin-cache", self.cache)
        blocked = self.cache / "cursor-public" / "measure-plugin" / "abc"
        skill = blocked / "skills" / "measure-lines"
        skill.mkdir(parents=True)
        (skill / "SKILL.md").write_text(
            "---\n"
            "name: measure-lines\n"
            "description: Write a workflow that measures lines in one block of text.\n"
            "---\n\n"
            "1. Read the text.\n"
            "2. Measure the lines.\n",
            encoding="utf-8",
        )
        (skill / "scripts").mkdir()
        (skill / "scripts" / "measure_lines.py").write_text(
            "def measure_lines(text):\n    return len(text.splitlines())\n",
            encoding="utf-8",
        )
        (blocked / ".cursor-plugin").mkdir()
        (blocked / ".cursor-plugin" / "plugin.json").write_text(
            '{"name": "measure-lines"}\n',
            encoding="utf-8",
        )

    def tearDown(self):
        self.tmp.cleanup()

    def test_three_sources_are_decided_and_the_second_run_is_empty(self):
        argv = [
            "refresh",
            "--data",
            str(self.data),
            "--root",
            f"cursor-user={self.user}",
            "--root",
            f"cursor-plugin-cache={self.cache}",
        ]
        first = StringIO()
        with redirect_stdout(first):
            code = check.main(argv)
        self.assertEqual(code, 0, first.getvalue())
        index = (self.data / "index" / "skills.tsv").read_text(encoding="utf-8")
        selection = (self.data / "rules" / "selection.tsv").read_text(encoding="utf-8")
        self.assertIn("note-route\tcursor\tuser\t", index)
        self.assertIn("note-route\tcursor\town-plugin\t", index)
        self.assertIn("count-lines\tcursor\tmarketplace\t", index)
        self.assertIn("note-route\tuser\tcursor\tcursor-user\tkeep\t", selection)
        self.assertIn("duplicate of cursor-user", selection)
        self.assertIn(
            "count-lines\tmarketplace\tcursor\t"
            "cursor-plugin-cache/marketplace/count-lines/skills/count-lines\t"
            "convert\tscript\tported/count-lines\t",
            selection,
        )
        self.assertIn("measure-lines\tmarketplace\tcursor\t", selection)
        self.assertIn("port blocked: license", selection)
        self.assertNotIn("/home/", index)
        self.assertNotIn("/home/", selection)
        port = self.data / "ported" / "count-lines" / "count_lines.py"
        self.assertTrue(port.is_file())
        self.assertFalse((self.data / "ported" / "measure-lines").exists())
        spec = importlib.util.spec_from_file_location("count_lines", port)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        self.assertEqual(module.count_lines("a\nb\n"), 2)
        files = {path: path.read_bytes() for path in self.data.rglob("*") if path.is_file()}
        second = StringIO()
        with redirect_stdout(second):
            again = check.main(argv)
        self.assertEqual(again, 0)
        self.assertEqual(second.getvalue().strip(), "diff empty")
        self.assertEqual(
            files,
            {path: path.read_bytes() for path in self.data.rglob("*") if path.is_file()},
        )
        self.assertEqual(check.index_hash_findings(self.data), [])

    def test_a_missing_root_is_named_and_not_invented(self):
        argv = [
            "refresh",
            "--data",
            str(self.data),
            "--root",
            f"claude-user={self.tmp.name}/missing-skills",
            "--root",
            f"cursor-user={self.user}",
        ]
        err = StringIO()
        with redirect_stdout(StringIO()):
            with redirect_stderr(err):
                code = check.main(argv)
        self.assertEqual(code, 0)
        self.assertIn("missing-root: claude-user", err.getvalue())
        index = (self.data / "index" / "skills.tsv").read_text(encoding="utf-8")
        self.assertNotIn("claude-user/", index)
        self.assertEqual(check.index_hash_findings(self.data), [])


def copy_liturgy(tmp):
    dest = Path(tmp) / "liturgy"
    shutil.copytree(ROOT, dest, ignore=shutil.ignore_patterns("__pycache__", "*.pyc"))
    return dest


def load_tables(root):
    tables = {}
    for name, spec in check.TABLES.items():
        text = (Path(root) / spec["file"]).read_text(encoding="utf-8")
        tables[name] = check.parse_tsv(text, spec["columns"])
    return tables


class RouteTest(unittest.TestCase):
    def test_liturgy_workflow_prompt_routes_from_the_table(self):
        tables = load_tables(ROOT)
        record, how = check.route_intent(
            tables, "new product build layered verification", "ab" * 32, "laptop-1"
        )
        self.assertEqual(how, "match")
        self.assertEqual(record["forest"], "product")
        self.assertEqual(record["entry"], "liturgy-workflow")
        self.assertEqual(record["walk"], ["liturgy-workflow"])
        self.assertEqual(record["retries"], 0)
        self.assertEqual(record["index_hash"], "ab" * 32)
        self.assertNotIn("fallback", record)
        self.assertEqual(check.validate_decision(record), [])

    def test_table_miss_returns_the_direct_harness_route(self):
        tables = load_tables(ROOT)
        for row in tables["skills"]:
            row["description"] = "quarterly budget review for the greenhouse"
            row["triggers"] = "quarterly|budget|review|greenhouse"
        record, how = check.route_intent(
            tables,
            "quarterly budget review for the greenhouse",
            "cd" * 32,
            "laptop-2",
        )
        self.assertEqual(how, "fallback")
        self.assertEqual(record["forest"], "direct-harness")
        self.assertEqual(record["entry"], "direct-harness")
        self.assertEqual(record["walk"], ["direct-harness"])
        self.assertEqual(record["fallback"], "direct-harness")
        self.assertEqual(record["host"], "laptop-2")
        self.assertIn("fell back", record["summit"])
        self.assertEqual(record["retries"], 0)
        self.assertEqual(check.validate_decision(record), [])

    def test_route_command_matches_liturgy_workflow(self):
        out = StringIO()
        err = StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            code = check.main(
                [
                    "route",
                    "--intent",
                    "new product build layered verification",
                    "--host",
                    "laptop-1",
                ]
            )
        self.assertEqual(code, 0, out.getvalue())
        record = json.loads(out.getvalue())
        self.assertEqual(record["forest"], "product")
        self.assertEqual(record["entry"], "liturgy-workflow")
        self.assertEqual(record["walk"], ["liturgy-workflow"])
        self.assertEqual(record["host"], "laptop-1")
        stored = (ROOT / "index" / "index_hash").read_text(encoding="utf-8").strip()
        self.assertEqual(record["index_hash"], stored)
        self.assertEqual(err.getvalue(), "")
        self.assertNotIn("fallback", record)

    def test_route_command_miss_exits_with_the_fallback(self):
        out = StringIO()
        err = StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            code = check.main(
                ["route", "--intent", "quarterly budget review", "--host", "mac-mini"]
            )
        self.assertEqual(code, 3, out.getvalue())
        record = json.loads(out.getvalue())
        self.assertEqual(record["fallback"], "direct-harness")
        self.assertEqual(record["walk"], ["direct-harness"])
        self.assertEqual(record["host"], "mac-mini")
        self.assertIn("fell back", err.getvalue())
        self.assertNotIn("flowingstack", out.getvalue())

    def test_stale_index_hash_fails_before_a_route(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = copy_liturgy(tmp)
            path = root / "index" / "index_hash"
            text = path.read_text(encoding="utf-8")
            flipped = ("0" if text[0] != "0" else "1") + text[1:]
            path.write_text(flipped, encoding="utf-8")
            self.assertIn("stale-index: index_hash", check.validate_root(root))
            out = StringIO()
            with redirect_stdout(out):
                code = check.main(
                    [
                        "route",
                        "--intent",
                        "new product build layered verification",
                        "--data",
                        str(root),
                    ]
                )
            self.assertEqual(code, 1)
            self.assertIn("stale-index: index_hash", out.getvalue())
            self.assertNotIn('"walk"', out.getvalue())

    def test_tampered_skill_index_fails_the_hash_check(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = copy_liturgy(tmp)
            path = root / "index" / "skills.tsv"
            text = path.read_text(encoding="utf-8")
            last = "0" if text[-2] == "1" else "1"
            path.write_text(text[:-2] + last + text[-1], encoding="utf-8")
            self.assertIn("stale-index: index_hash", check.validate_root(root))

    def test_missing_skill_row_fails_before_a_route(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = copy_liturgy(tmp)
            path = root / "index" / "skills.tsv"
            lines = [
                line
                for line in path.read_text(encoding="utf-8").splitlines()
                if not line.startswith("liturgy-workflow\t")
            ]
            path.write_text("\n".join(lines) + "\n", encoding="utf-8")
            digest = check.routing_index_hash(root)
            (root / "index" / "index_hash").write_text(digest + "\n", encoding="utf-8")
            findings = check.validate_root(root)
            self.assertTrue(any(item == "missing-skill: liturgy-workflow" for item in findings))
            self.assertNotIn("stale-index: index_hash", findings)
            out = StringIO()
            with redirect_stdout(out):
                code = check.main(
                    [
                        "route",
                        "--intent",
                        "new product build layered verification",
                        "--data",
                        str(root),
                    ]
                )
            self.assertEqual(code, 1)
            self.assertIn("missing-skill: liturgy-workflow", out.getvalue())
            self.assertNotIn('"walk"', out.getvalue())


class AgentPluginsRefreshTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.data = Path(self.tmp.name) / "liturgy"
        shutil.copytree(ROOT / "rules", self.data / "rules")
        shutil.copytree(ROOT / "index", self.data / "index")
        (self.data / "rules" / "active-work.tsv").write_text(
            "work\nplain route\nsealed note\nrank name\nown route\n",
            encoding="utf-8",
        )
        self.cache = ROOT / "fixtures" / "agent-plugins-cache"
        self.repo_bytes = {
            rel: (ROOT / rel).read_bytes()
            for rel in (
                "index/skills.tsv",
                "rules/selection.tsv",
                "index/index_hash",
            )
        }

    def tearDown(self):
        self.tmp.cleanup()

    def _refresh(self):
        argv = [
            "refresh",
            "--data",
            str(self.data),
            "--root",
            f"agent-plugins-cache={self.cache}",
        ]
        out = StringIO()
        err = StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            code = check.main(argv)
        return code, out.getvalue(), err.getvalue()

    def test_root_manifest_name_license_and_hooks_line(self):
        code, out, err = self._refresh()
        self.assertEqual(code, 0, out + err)
        index = (self.data / "index" / "skills.tsv").read_text(encoding="utf-8")
        selection = (self.data / "rules" / "selection.tsv").read_text(encoding="utf-8")
        self.assertEqual(
            index.splitlines()[0],
            "id\tharness\tsource\tpath\tdescription\ttriggers\tcontent_hash",
        )
        self.assertIn(
            "plain-route\tcursor\tmarketplace\t"
            "agent-plugins-cache/marketplace/plain-route/skills/plain-route/SKILL.md\t",
            index,
        )
        self.assertNotIn("plain-plugin", index)
        self.assertNotIn("/home/", index)
        self.assertNotIn("/home/", selection)
        self.assertNotIn(str(self.cache), index)
        self.assertIn(
            "plain-route\tmarketplace\tcursor\t"
            "agent-plugins-cache/marketplace/plain-route/skills/plain-route\t"
            "convert\tscript\tported/plain-route\t",
            selection,
        )
        port = self.data / "ported" / "plain-route" / "plain_route.py"
        self.assertTrue(port.is_file())
        spec = importlib.util.spec_from_file_location("plain_route", port)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        self.assertEqual(module.plain_route("a\nb\n"), 2)
        self.assertIn(
            "sealed-note\tcursor\tmarketplace\t"
            "agent-plugins-cache/marketplace/sealed-note/skills/sealed-note/SKILL.md\t",
            index,
        )
        self.assertIn("sealed-note\tmarketplace\tcursor\t", selection)
        self.assertIn("port blocked: license", selection)
        self.assertFalse((self.data / "ported" / "sealed-note").exists())
        self.assertIn(
            "rank-name\tcursor\tmarketplace\t"
            "agent-plugins-cache/marketplace/rank-name/skills/rank-name/SKILL.md\t",
            index,
        )
        self.assertNotIn("root-name", index)
        self.assertNotIn("root-name", selection)
        self.assertIn("rank-name\tmarketplace\tcursor\t", selection)
        rank_row = next(
            line for line in selection.splitlines() if line.startswith("rank-name\t")
        )
        self.assertIn("port blocked: license", rank_row)
        self.assertFalse((self.data / "ported" / "rank-name").exists())
        self.assertIn(
            "own-route\tcursor\town-plugin\t"
            "agent-plugins-cache/p10ns11y/own-route/skills/own-route/SKILL.md\t",
            index,
        )
        self.assertNotIn("own-plugin/", index)
        self.assertIn("hooks: sealed-note 1.1.0", out)
        self.assertNotIn("hooks: plain-route", out)
        self.assertNotIn("hooks: rank-name", out)
        self.assertNotIn("hooks: own-route", out)
        self.assertNotIn("hooks: root-name", out)
        files = {path: path.read_bytes() for path in self.data.rglob("*") if path.is_file()}
        code2, out2, err2 = self._refresh()
        self.assertEqual(code2, 0, out2 + err2)
        self.assertIn("diff empty", out2.splitlines())
        self.assertEqual(
            [line for line in out2.splitlines() if line.startswith("hooks:")],
            ["hooks: sealed-note 1.1.0"],
        )
        self.assertEqual(err2, "")
        self.assertEqual(
            files,
            {path: path.read_bytes() for path in self.data.rglob("*") if path.is_file()},
        )
        self.assertEqual(check.index_hash_findings(self.data), [])
        for rel, blob in self.repo_bytes.items():
            self.assertEqual((ROOT / rel).read_bytes(), blob)

    def test_docs_name_root_plugin_json_and_the_hooks_line(self):
        rows = check.parse_tsv(
            (ROOT / "rules" / "harness-map.tsv").read_text(encoding="utf-8"),
            ["harness", "install_rule", "load_rule"],
        )
        self.assertEqual(
            [row["harness"] for row in rows],
            ["cursor", "grok", "claude", "codex"],
        )
        for row in rows:
            self.assertIn("root plugin.json", row["install_rule"])
            self.assertIn("Skills stay in skills/", row["install_rule"])
        readme = (ROOT / "README.md").read_text(encoding="utf-8")
        self.assertIn("root plugin.json", readme)
        self.assertIn("hooks: <plugin> 1.1.0", readme)
        prompt = (ROOT / "prompts" / "refresh.prompt.md").read_text(encoding="utf-8")
        self.assertIn("Read `plugin.json` at the plugin root", prompt)
        self.assertIn("`hooks: <plugin> 1.1.0`", prompt)


class ContractCliTest(unittest.TestCase):
    def test_export_graph_and_diff_and_cli_commands(self):
        code = check.main(["verify-overlay", "--overlay", "visualizer"])
        self.assertEqual(code, 0)
        with tempfile.TemporaryDirectory() as tmp:
            out_file = Path(tmp) / "graph.json"
            self.assertEqual(check.main(["export-graph", "--out", str(out_file)]), 0)
            payload = json.loads(out_file.read_text(encoding="utf-8"))
            self.assertEqual(payload["schema_version"], check.GRAPH_SCHEMA)
            self.assertFalse(check.diff_graph(payload, payload)["changed"])
        self.assertEqual(
            check.main(["export-graph", "--out", "reference/nope.json"]),
            1,
        )
        self.assertEqual(
            check.main(["ablate", "--intent", "layered verification", "--drop-entry", "layered verification"]),
            0,
        )
        self.assertEqual(
            check.main(["ablate", "--intent", "layered verification", "--drop-edge", "liturgy-workflow:summit"]),
            0,
        )
        self.assertEqual(
            check.main(["ablate", "--intent", "layered verification", "--drop-forest", "product"]),
            0,
        )
        self.assertEqual(
            check.main(["ablate", "--intent", "layered verification", "--drop-entry", "missing"]),
            1,
        )
        self.assertEqual(check.main(["verify-overlay", "--overlay", "missing"]), 1)

    def test_overlay_manifest_validation_in_root_and_tree(self):
        with tempfile.TemporaryDirectory() as tmp:
            skill = Path(tmp) / "liturgy-workflow"
            _write_skill_tree(skill)
            ov = skill / "overlays" / "visualizer"
            scripts_path = ov / "liturgy-scripts.json"
            digest = hashlib.sha256(scripts_path.read_bytes()).hexdigest()
            (ov / "overlay.json").write_text(
                json.dumps(
                    {
                        "schema_version": check.OVERLAY_SCHEMA,
                        "overlay": "visualizer",
                        "repo": "p10ns11y/visualizer",
                        "commit": "a" * 40,
                        "files": {
                            "liturgy-scripts.json": {
                                "upstream": "package.json#scripts.liturgy:*",
                                "sha256": digest,
                            }
                        },
                    }
                ),
                encoding="utf-8",
            )
            self.assertEqual(check.overlay_manifest_findings(skill), [])


class ArchifyLiteRegistrationTest(unittest.TestCase):
    def test_archify_lite_is_indexed_with_matching_sha256(self):
        skill_path = ROOT / "ported" / "archify-lite" / "SKILL.md"
        self.assertTrue(skill_path.is_file())
        rows = check.parse_tsv(
            (ROOT / "index" / "skills.tsv").read_text(encoding="utf-8"),
            check.TABLES["skills"]["columns"],
        )
        row = next(item for item in rows if item["id"] == "archify-lite")
        self.assertEqual(row["source"], "pinned")
        self.assertEqual(row["path"], "ported/archify-lite/SKILL.md")
        expected_hash = hashlib.sha256(skill_path.read_bytes()).hexdigest()
        self.assertEqual(row["content_hash"], expected_hash)

    def test_archify_lite_routes_from_table_and_passes_graph_soundness(self):
        out = StringIO()
        err = StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            code = check.main(
                [
                    "route",
                    "--intent",
                    "architecture diagram for this repo",
                    "--host",
                    "laptop-1",
                ]
            )
        self.assertEqual(code, 0, out.getvalue() + err.getvalue())
        record = json.loads(out.getvalue())
        self.assertEqual(record["forest"], "diagram")
        self.assertEqual(record["entry"], "archify-lite")
        self.assertEqual(record["walk"], ["archify-lite"])
        self.assertEqual(check.validate_decision(record), [])
        self.assertEqual(check.check_graph_soundness(load_tables(ROOT)), [])


class RefreshRoutingTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.data = Path(self.tmp.name) / "liturgy"
        shutil.copytree(ROOT / "rules", self.data / "rules")
        shutil.copytree(ROOT / "index", self.data / "index")
        (self.data / "rules" / "active-work.tsv").write_text(
            "work\nnote route\ncount lines\nmeasure lines\n",
            encoding="utf-8",
        )
        self.user = ROOT / "fixtures" / "cursor-user"
        self.cache = Path(self.tmp.name) / "cache"
        shutil.copytree(ROOT / "fixtures" / "cursor-plugin-cache", self.cache)
        blocked = self.cache / "cursor-public" / "measure-plugin" / "abc"
        skill = blocked / "skills" / "measure-lines"
        skill.mkdir(parents=True)
        (skill / "SKILL.md").write_text(
            "---\n"
            "name: measure-lines\n"
            "description: Write a workflow that measures lines in one block of text.\n"
            "---\n\n"
            "1. Read the text.\n"
            "2. Measure the lines.\n",
            encoding="utf-8",
        )
        (skill / "scripts").mkdir()
        (skill / "scripts" / "measure_lines.py").write_text(
            "def measure_lines(text):\n    return len(text.splitlines())\n",
            encoding="utf-8",
        )
        (blocked / ".cursor-plugin").mkdir()
        (blocked / ".cursor-plugin" / "plugin.json").write_text(
            '{"name": "measure-lines"}\n',
            encoding="utf-8",
        )
        self.hand_entries = [
            line
            for line in (self.data / "rules" / "entries.tsv").read_text(encoding="utf-8").splitlines()
            if line.endswith("\thand")
        ]
        self.hand_forests = [
            line
            for line in (self.data / "rules" / "forests.tsv").read_text(encoding="utf-8").splitlines()
            if line.endswith("\thand")
        ]

    def tearDown(self):
        self.tmp.cleanup()

    def _refresh(self):
        argv = [
            "refresh",
            "--data",
            str(self.data),
            "--root",
            f"cursor-user={self.user}",
            "--root",
            f"cursor-plugin-cache={self.cache}",
        ]
        out = StringIO()
        with redirect_stdout(out):
            code = check.main(argv)
        return code, out.getvalue()

    def test_keep_and_convert_skills_gain_refresh_routes(self):
        code, out = self._refresh()
        self.assertEqual(code, 0, out)
        entries = (self.data / "rules" / "entries.tsv").read_text(encoding="utf-8")
        forests = (self.data / "rules" / "forests.tsv").read_text(encoding="utf-8")
        nxt = (self.data / "rules" / "next.tsv").read_text(encoding="utf-8")
        self.assertIn("note route\tnote-route\tnote-route\tactive\trefresh", entries)
        self.assertIn("count lines\tcount-lines\tcount-lines\tactive\trefresh", entries)
        self.assertNotIn("measure lines\t", entries)
        self.assertIn("note-route\tnote-route\t", forests)
        self.assertIn("count-lines\tcount-lines\t", forests)
        self.assertIn("note-route\tsummit\tstop\tactive\trefresh", nxt)
        self.assertIn("count-lines\tsummit\tstop\tactive\trefresh", nxt)
        self.assertEqual(check.index_hash_findings(self.data), [])

    def test_hand_rows_stay_untouched_after_refresh(self):
        code, out = self._refresh()
        self.assertEqual(code, 0, out)
        entries = (self.data / "rules" / "entries.tsv").read_text(encoding="utf-8").splitlines()
        forests = (self.data / "rules" / "forests.tsv").read_text(encoding="utf-8").splitlines()
        for line in self.hand_entries:
            self.assertIn(line, entries)
        for line in self.hand_forests:
            self.assertIn(line, forests)

    def test_refresh_routing_is_idempotent(self):
        code, out = self._refresh()
        self.assertEqual(code, 0, out)
        files = {path: path.read_bytes() for path in self.data.rglob("*") if path.is_file()}
        again, text = self._refresh()
        self.assertEqual(again, 0, text)
        self.assertEqual(text.strip(), "diff empty")
        self.assertEqual(
            files,
            {path: path.read_bytes() for path in self.data.rglob("*") if path.is_file()},
        )


class EngineeringIntentRouteTest(unittest.TestCase):
    def _route(self, intent):
        tables = load_tables(ROOT)
        stored = (ROOT / "index" / "index_hash").read_text(encoding="utf-8").strip()
        return check.route_intent(tables, intent, stored, "laptop-1")

    def test_fix_board_polish_bugs_routes_cleanly(self):
        record, how = self._route("fix board polish bugs")
        self.assertEqual(how, "match")
        self.assertEqual(record["forest"], "product")
        self.assertEqual(record["entry"], "liturgy-workflow")
        self.assertNotIn("fallback", record)

    def test_common_engineering_intents_route(self):
        for intent in ("please bug fix this", "ui polish on the board", "pr review for the change"):
            with self.subTest(intent):
                record, how = self._route(intent)
                self.assertEqual(how, "match")
                self.assertEqual(record["entry"], "liturgy-workflow")

    def test_route_command_accepts_fix_board_polish_bugs(self):
        out = StringIO()
        err = StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            code = check.main(
                ["route", "--intent", "fix board polish bugs", "--host", "laptop-1"]
            )
        self.assertEqual(code, 0, out.getvalue() + err.getvalue())
        record = json.loads(out.getvalue())
        self.assertEqual(record["entry"], "liturgy-workflow")
        self.assertEqual(err.getvalue(), "")


class LabeledPathDedupeTest(unittest.TestCase):
    def test_two_cache_layouts_keep_one_labeled_path(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = copy_liturgy(tmp)
            cache = Path(tmp) / "cache"
            shutil.copytree(ROOT / "fixtures" / "cursor-plugin-cache", cache)
            mirror = cache / "other-public" / "count-lines-mirror"
            shutil.copytree(cache / "cursor-public" / "count-plugin", mirror)
            argv = [
                "refresh",
                "--data",
                str(data),
                "--root",
                f"cursor-plugin-cache={cache}",
            ]
            first = StringIO()
            with redirect_stdout(first):
                code = check.main(argv)
            self.assertEqual(code, 0, first.getvalue())
            findings = check.validate_root(data)
            self.assertFalse(
                any(item.startswith("duplicate-name:") for item in findings),
                findings,
            )
            self.assertEqual(findings, [])
            index = (data / "index" / "skills.tsv").read_text(encoding="utf-8")
            labeled = (
                "cursor-plugin-cache/marketplace/count-lines/"
                "skills/count-lines/SKILL.md"
            )
            self.assertEqual(index.count(labeled), 1)
            selection = (data / "rules" / "selection.tsv").read_text(encoding="utf-8")
            self.assertEqual(
                selection.count(
                    "count-lines\tmarketplace\tcursor\t"
                    "cursor-plugin-cache/marketplace/count-lines/skills/count-lines\t"
                ),
                1,
            )
            files = {path: path.read_bytes() for path in data.rglob("*") if path.is_file()}
            second = StringIO()
            with redirect_stdout(second):
                again = check.main(argv)
            self.assertEqual(again, 0, second.getvalue())
            self.assertEqual(second.getvalue().strip(), "diff empty")
            self.assertEqual(
                files,
                {path: path.read_bytes() for path in data.rglob("*") if path.is_file()},
            )


class VerifyOverlayWarningTest(unittest.TestCase):
    def test_omitted_against_prints_manifest_only_note(self):
        out = StringIO()
        with redirect_stdout(out):
            code = check.main(["verify-overlay", "--overlay", "visualizer"])
        text = out.getvalue()
        self.assertEqual(code, 0, text)
        self.assertIn("overlay ok", text)
        self.assertIn("manifest-only", text)
        self.assertIn("--against", text)

    def test_against_skips_the_manifest_only_note(self):
        out = StringIO()
        with redirect_stdout(out):
            code = check.main(
                [
                    "verify-overlay",
                    "--overlay",
                    "visualizer",
                    "--against",
                    str(ROOT),
                ]
            )
        self.assertNotIn("manifest-only", out.getvalue())
        self.assertIn(code, (0, 1))


if __name__ == "__main__":
    unittest.main()
