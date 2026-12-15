#!/usr/bin/env python3
"""Validate liturgy tables and apply one refresh pass.

The tables are data. `python3 check.py` checks them and does not write them.
`python3 check.py refresh --root <skills root>` writes the index and the rules.
The script does not start a service and it does not write the reference folder.
"""

from __future__ import annotations

import argparse
import difflib
import hashlib
import json
import re
import sys
from pathlib import Path

ID_TEXT = re.compile(r"^[a-z0-9][a-z0-9-]*$")
INTENT_TEXT = re.compile(r"^[a-z0-9]+(?: [a-z0-9]+)*$")
HASH_TEXT = re.compile(r"^[0-9a-f]{64}$")
HARNESSES = ("cursor", "grok", "claude", "codex")
SOURCES = ("installed", "pinned", "reference")
STATUSES = ("active", "removed")
ORIGINS = ("seed", "refresh", "hand")

TABLES = {
    "forests": {
        "file": "rules/forests.tsv",
        "columns": [
            "forest",
            "entry_skill",
            "purpose",
            "summit_proof",
            "status",
            "origin",
        ],
        "key": ["forest"],
    },
    "entries": {
        "file": "rules/entries.tsv",
        "columns": [
            "intent_pattern",
            "forest",
            "entry_skill",
            "status",
            "origin",
        ],
        "key": ["intent_pattern"],
    },
    "next": {
        "file": "rules/next.tsv",
        "columns": ["from_skill", "condition", "to_skill", "status", "origin"],
        "key": ["from_skill", "condition"],
    },
    "guards": {
        "file": "rules/guards.tsv",
        "columns": ["skill", "precondition", "status", "origin"],
        "key": ["skill", "precondition"],
    },
    "harness_map": {
        "file": "rules/harness-map.tsv",
        "columns": ["harness", "install_rule", "load_rule"],
        "key": ["harness"],
    },
    "skills": {
        "file": "index/skills.tsv",
        "columns": [
            "id",
            "harness",
            "source",
            "path",
            "description",
            "triggers",
            "content_hash",
        ],
        "key": ["id", "harness", "source"],
    },
}

MIN_SCHEMA = {
    "walk": {
        "retry_limit": 2,
        "states": ["entry", "guard", "next", "summit", "stop"],
    },
    "tables": TABLES,
}

RECORD_FIELDS = [
    "kind",
    "host",
    "intent",
    "forest",
    "entry",
    "walk",
    "summit",
    "retries",
    "index_hash",
]
HOST_ALIAS = ("laptop-1", "laptop-2", "mac-mini")


def parse_tsv(text, columns):
    if not text.endswith("\n"):
        raise ValueError("missing final newline")
    lines = text.splitlines()
    if not lines:
        raise ValueError("empty file")
    header = lines[0].split("\t")
    if header != list(columns):
        raise ValueError("header does not match the schema")
    rows = []
    for index, line in enumerate(lines[1:], start=2):
        if line == "":
            continue
        cells = line.split("\t")
        if len(cells) != len(columns):
            raise ValueError(f"line {index} has {len(cells)} cells")
        if any(cell == "" for cell in cells):
            raise ValueError(f"line {index} has an empty cell")
        rows.append(dict(zip(columns, cells)))
    return rows


def refuse_reference_edit(path):
    if str(path).startswith("reference/") or str(path) == "reference":
        raise ValueError(f"reference is read-only: {path}")


def refresh_rules(rows, present_ids, skill_fields, make_row, new_ids=None):
    present = set(present_ids)
    fresh = present if new_ids is None else set(new_ids)
    out = []
    known = set()
    for row in rows:
        copied = dict(row)
        ids = []
        for field in skill_fields:
            value = copied.get(field, "")
            if value and value != "stop":
                ids.append(value)
        if copied.get("origin") == "hand":
            out.append(copied)
            known.update(ids)
            continue
        known.update(ids)
        if ids and any(item not in present for item in ids):
            copied["status"] = "removed"
        elif (
            copied.get("status") == "removed"
            and ids
            and all(item in present for item in ids)
        ):
            copied["status"] = "active"
        out.append(copied)
    if make_row is not None:
        for skill_id in sorted(fresh - known):
            out.append(make_row(skill_id))
    return out


def new_skill_ids(old_rows, found_rows):
    old_ids = {row["id"] for row in old_rows}
    return {row["id"] for row in found_rows} - old_ids


def _collapse(text):
    return " ".join(str(text).replace("\t", " ").split())


def _frontmatter(text):
    lines = text.splitlines()
    if not lines or lines[0].strip() != "---":
        return {}
    data = {}
    index = 1
    folds = {">", "|", ">-", "|-", ">+", "|+"}
    while index < len(lines):
        line = lines[index]
        if line.strip() == "---":
            break
        if not line or line[0] in " \t#-" or ":" not in line:
            index += 1
            continue
        key, _, raw = line.partition(":")
        raw = raw.strip()
        if raw in folds:
            index += 1
            chunks = []
            while index < len(lines) and lines[index].strip() != "---":
                if lines[index][:1] not in " \t" and lines[index].strip() != "":
                    break
                chunks.append(lines[index].strip())
                index += 1
            data[key.strip()] = _collapse(" ".join(chunks))
            continue
        data[key.strip()] = raw.strip("\"'")
        index += 1
    return data


def _infer_harness(path):
    hints = {
        ".cursor": "cursor",
        ".grok": "grok",
        ".claude": "claude",
        ".codex": "codex",
        ".agents": "codex",
    }
    found = []
    for part in Path(path).parts:
        name = hints.get(part)
        if name and name not in found:
            found.append(name)
    if len(found) == 1:
        return found[0]
    return None


def _under_reference(data_root, skills_root):
    try:
        rel = Path(skills_root).resolve().relative_to(Path(data_root).resolve())
    except (OSError, ValueError):
        return False
    return bool(rel.parts) and rel.parts[0] == "reference"


def _iter_skill_files(root):
    seen = set()

    def walk(directory):
        try:
            real = directory.resolve()
        except OSError:
            return
        if real in seen or directory.name == "reference" or directory.name.endswith(".bak"):
            return
        seen.add(real)
        try:
            children = sorted(directory.iterdir(), key=lambda item: item.name)
        except OSError:
            return
        for child in children:
            if child.name.endswith(".bak") or child.name == "reference":
                continue
            if child.is_dir():
                yield from walk(child)
                continue
            if child.is_file() and child.name == "SKILL.md":
                rel = child.relative_to(root).as_posix()
                if rel.startswith("/") or ".." in rel.split("/"):
                    continue
                yield child, rel

    yield from walk(root)


def discover_skills(skills_root, harness, source):
    rows = []
    for path, rel in _iter_skill_files(Path(skills_root)):
        meta = _frontmatter(path.read_text(encoding="utf-8"))
        skill_id = str(meta.get("name", "")).strip()
        description = _collapse(meta.get("description", ""))
        if not ID_TEXT.fullmatch(skill_id):
            raise ValueError(f"bad-id: {rel}")
        if description == "":
            raise ValueError(f"bad-description: {skill_id}")
        rows.append(
            {
                "id": skill_id,
                "harness": harness,
                "source": source,
                "path": rel,
                "description": description,
                "triggers": skill_id,
                "content_hash": hashlib.sha256(path.read_bytes()).hexdigest(),
            }
        )
    return rows


def _render_tsv(columns, rows):
    lines = ["\t".join(columns)]
    for row in rows:
        cells = []
        for column in columns:
            cell = _collapse(row[column])
            if cell == "":
                raise ValueError(f"empty cell {column}")
            cells.append(cell)
        lines.append("\t".join(cells))
    return "\n".join(lines) + "\n"


def _file_diff(label, old, new):
    if old == new:
        return []
    lines = [label]
    for item in difflib.ndiff(old.splitlines(), new.splitlines()):
        if item.startswith("+ ") or item.startswith("- "):
            lines.append(item[0] + item[2:])
    return lines


def _guard_row(skill_id):
    return {
        "skill": skill_id,
        "precondition": "seen",
        "status": "active",
        "origin": "refresh",
    }


def apply_refresh(data_root, roots, source):
    data_root = Path(data_root)
    found = []
    for skills_root, harness in roots:
        skills_root = Path(skills_root)
        if _under_reference(data_root, skills_root):
            raise ValueError("reference is read-only: reference/")
        if not skills_root.is_dir():
            raise ValueError("missing-root")
        found.extend(discover_skills(skills_root, harness, source))
    loaded = {}
    for name in TABLES:
        path = data_root / TABLES[name]["file"]
        loaded[name] = (
            path.read_text(encoding="utf-8"),
            parse_tsv(path.read_text(encoding="utf-8"), TABLES[name]["columns"]),
        )
    old_skills = loaded["skills"][1]
    new_ids = new_skill_ids(old_skills, found)
    held = [dict(row) for row in old_skills if row["source"] not in ("reference", source)]
    base = [row for row in old_skills if row["source"] in ("reference", source)]
    index_rows = refresh_index(base, found) + held
    index_rows.sort(key=lambda item: (item["id"], item["harness"], item["source"], item["path"]))
    present = {row["id"] for row in index_rows}
    fields = {
        "forests": ["entry_skill"],
        "entries": ["entry_skill"],
        "next": ["from_skill", "to_skill"],
        "guards": ["skill"],
    }
    updated = {"skills": index_rows}
    for name, skill_fields in fields.items():
        maker = _guard_row if name == "guards" else None
        updated[name] = refresh_rules(loaded[name][1], present, skill_fields, maker, new_ids)
    diffs = []
    for name in ("skills", "forests", "entries", "next", "guards"):
        spec = TABLES[name]
        new_text = _render_tsv(spec["columns"], updated[name])
        old_text = loaded[name][0]
        diff = _file_diff(spec["file"], old_text, new_text)
        if diff:
            (data_root / spec["file"]).write_text(new_text, encoding="utf-8")
            diffs.extend(diff)
    return diffs


def refresh_index(old_rows, found_rows):
    kept = [dict(row) for row in old_rows if row.get("source") == "reference"]
    fresh = []
    for row in found_rows:
        copied = dict(row)
        path = str(copied.get("path", ""))
        if copied.get("source") == "reference" or path.startswith("reference/"):
            refuse_reference_edit(path if path.startswith("reference/") else "reference/")
        fresh.append(copied)
    rows = kept + fresh
    rows.sort(key=lambda item: (item["id"], item["harness"], item["source"], item["path"]))
    return rows


def _active(rows):
    return [row for row in rows if row.get("status", "active") == "active"]


def _tokens(pattern):
    return set(pattern.split(" "))


def validate_decision(record):
    findings = []
    if not isinstance(record, dict):
        return ["bad-record: not an object"]
    for field in RECORD_FIELDS:
        if field not in record:
            findings.append(f"bad-record: missing {field}")
    if findings:
        return findings
    if record["kind"] != "liturgy-route":
        findings.append(f"bad-record: kind {record['kind']}")
    if record["host"] not in HOST_ALIAS:
        findings.append(f"bad-host: {record['host']}")
    if not isinstance(record["retries"], int) or not 0 <= record["retries"] <= 2:
        findings.append(f"bad-retries: {record['retries']}")
    if not isinstance(record["walk"], list) or not record["walk"]:
        findings.append("bad-record: walk")
    if not HASH_TEXT.fullmatch(str(record["index_hash"])):
        findings.append("bad-record: index_hash")
    return findings


def validate_tables(schema, tables):
    findings = []
    limit = schema.get("walk", {}).get("retry_limit")
    if limit != 2:
        findings.append(f"bad-retry-limit: {limit}")
    states = schema.get("walk", {}).get("states")
    if states != MIN_SCHEMA["walk"]["states"]:
        findings.append("bad-schema: states")
    for name, spec in TABLES.items():
        rows = tables.get(name)
        if rows is None:
            findings.append(f"missing-table: {name}")
            continue
        seen = set()
        for row in rows:
            key = tuple(row[field] for field in spec["key"])
            if key in seen:
                label = " ".join(f"{field}={row[field]}" for field in spec["key"])
                findings.append(f"duplicate-name: {name} {label}")
            seen.add(key)
            if "status" in row and row["status"] not in STATUSES:
                findings.append(f"bad-status: {name} {row['status']}")
            if "origin" in row and row["origin"] not in ORIGINS:
                findings.append(f"bad-origin: {name} {row['origin']}")
    if any(name not in tables for name in TABLES):
        return findings

    skill_ids = {row["id"] for row in tables["skills"]}
    triggers = {}
    for row in tables["skills"]:
        if not ID_TEXT.fullmatch(row["id"]):
            findings.append(f"bad-id: {row['id']}")
        if row["harness"] not in HARNESSES and row["harness"] != "reference":
            findings.append(f"bad-harness: {row['harness']}")
        if row["source"] not in SOURCES:
            findings.append(f"bad-source: {row['source']}")
        if not HASH_TEXT.fullmatch(row["content_hash"]):
            findings.append(f"bad-hash: {row['id']}")
        parts = row["path"].split("/")
        if ".." in parts or parts[0] == "":
            findings.append(f"bad-path: {row['path']}")
        if row["source"] == "reference" and not (
            row["path"].startswith("reference/skills/") and row["path"].endswith("/SKILL.md")
        ):
            findings.append(f"bad-path: {row['path']}")
        for token in row["triggers"].split("|"):
            if token == "":
                findings.append(f"bad-trigger: {row['id']}")
                continue
            triggers.setdefault(token, set()).add(row["id"])
    for token, ids in sorted(triggers.items()):
        if len(ids) > 1:
            findings.append(f"overlapping-triggers: {token}")

    forests = {row["forest"]: row for row in _active(tables["forests"])}
    entries_seen = set()
    for row in _active(tables["forests"]):
        if not ID_TEXT.fullmatch(row["forest"]) or not ID_TEXT.fullmatch(row["entry_skill"]):
            findings.append(f"bad-id: {row['forest']}")
        if row["entry_skill"] not in skill_ids:
            findings.append(f"missing-skill: {row['entry_skill']}")
        if row["entry_skill"] in entries_seen:
            findings.append(f"duplicate-name: forest-entry {row['entry_skill']}")
        entries_seen.add(row["entry_skill"])

    patterns = []
    for row in _active(tables["entries"]):
        if not INTENT_TEXT.fullmatch(row["intent_pattern"]):
            findings.append(f"bad-intent: {row['intent_pattern']}")
        forest = forests.get(row["forest"])
        if forest is None:
            findings.append(f"bad-entry: {row['intent_pattern']}")
        elif row["entry_skill"] != forest["entry_skill"]:
            findings.append(f"bad-entry: {row['intent_pattern']}")
        patterns.append(row["intent_pattern"])
    for left_index, left in enumerate(patterns):
        left_tokens = _tokens(left)
        for right in patterns[left_index + 1 :]:
            right_tokens = _tokens(right)
            if left_tokens <= right_tokens or right_tokens <= left_tokens:
                findings.append(f"overlapping-triggers: {left} | {right}")

    for row in _active(tables["next"]):
        if not ID_TEXT.fullmatch(row["from_skill"]) or not ID_TEXT.fullmatch(row["condition"]):
            findings.append(f"bad-id: {row['from_skill']}")
        if row["from_skill"] not in skill_ids:
            findings.append(f"missing-skill: {row['from_skill']}")
        if row["to_skill"] != "stop" and row["to_skill"] not in skill_ids:
            findings.append(f"missing-skill: {row['to_skill']}")
        if row["to_skill"] != "stop" and not ID_TEXT.fullmatch(row["to_skill"]):
            findings.append(f"bad-id: {row['to_skill']}")

    for row in _active(tables["guards"]):
        if row["skill"] not in skill_ids:
            findings.append(f"missing-skill: {row['skill']}")

    harnesses = [row["harness"] for row in tables["harness_map"]]
    if harnesses != list(HARNESSES) and sorted(harnesses) != sorted(HARNESSES):
        findings.append("bad-harness: map")
    if len(harnesses) != len(set(harnesses)) or set(harnesses) != set(HARNESSES):
        findings.append("bad-harness: map")
    return findings


def _hash_file(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def validate_root(root):
    root = Path(root)
    schema_path = root / "rules" / "schema.json"
    if not schema_path.is_file():
        return ["missing-file: rules/schema.json"]
    schema = json.loads(schema_path.read_text(encoding="utf-8"))
    findings = []
    for name, spec in TABLES.items():
        got = schema.get("tables", {}).get(name, {})
        if got.get("columns") != spec["columns"] or got.get("key") != spec["key"]:
            findings.append(f"bad-schema: {name}")
        if got.get("file") != spec["file"]:
            findings.append(f"bad-schema: {name} file")
    tables = {}
    for name, spec in TABLES.items():
        path = root / spec["file"]
        if not path.is_file():
            findings.append(f"missing-file: {spec['file']}")
            tables[name] = []
            continue
        try:
            tables[name] = parse_tsv(path.read_text(encoding="utf-8"), spec["columns"])
        except ValueError as exc:
            findings.append(f"bad-row: {spec['file']}: {exc}")
            tables[name] = []
    findings.extend(validate_tables(schema, tables))
    for row in tables["skills"]:
        if row.get("source") != "reference":
            continue
        path = root / row["path"]
        if not path.is_file():
            findings.append(f"missing-file: {row['path']}")
            continue
        if _hash_file(path) != row["content_hash"]:
            findings.append(f"bad-hash: {row['id']}")
    decision_path = root / "index" / "last-decision.json"
    if decision_path.is_file():
        findings.extend(validate_decision(json.loads(decision_path.read_text(encoding="utf-8"))))
    return findings


def _check(root):
    findings = validate_root(root)
    for item in findings:
        print(item)
    print(f"findings {len(findings)}")
    return 1 if findings else 0


def run_refresh(argv):
    parser = argparse.ArgumentParser(prog="python3 check.py refresh")
    parser.add_argument("--root", action="append", required=True)
    parser.add_argument("--data")
    parser.add_argument("--harness", choices=HARNESSES)
    parser.add_argument("--source", choices=("installed", "pinned"), default="installed")
    try:
        args = parser.parse_args(argv)
    except SystemExit as exc:
        return int(exc.code or 0)
    data = Path(args.data) if args.data else Path(__file__).resolve().parent
    roots = []
    for item in args.root:
        path = Path(item)
        if _under_reference(data, path):
            print("reference is read-only: reference/", file=sys.stderr)
            return 1
        harness = args.harness or _infer_harness(path)
        if harness is None:
            print("pass --harness cursor, grok, claude, or codex", file=sys.stderr)
            return 2
        roots.append((path, harness))
    try:
        diffs = apply_refresh(data, roots, args.source)
    except ValueError as exc:
        print(str(exc), file=sys.stderr)
        return 1
    if diffs:
        print("\n".join(diffs))
    else:
        print("diff empty")
    return 0


def main(argv=None):
    args = sys.argv[1:] if argv is None else list(argv)
    if not args:
        return _check(Path(__file__).resolve().parent)
    if args[0] != "refresh":
        print("usage: python3 check.py [refresh --root <skills root>]", file=sys.stderr)
        return 2
    return run_refresh(args[1:])


if __name__ == "__main__":
    sys.exit(main())
