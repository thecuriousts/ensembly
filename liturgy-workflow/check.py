#!/usr/bin/env python3
"""Validate liturgy tables, route one intent, and apply one refresh pass.

The tables are data. `python3 check.py` checks them and does not write them.
`python3 check.py route --intent <text>` prints one route record.
`python3 check.py refresh --root <skills root>` writes the user layer.
The script does not start a service and it does not write the reference folder.
"""

from __future__ import annotations

import argparse
import difflib
import hashlib
import json
import os
import re
import sys
from pathlib import Path

ID_TEXT = re.compile(r"^[a-z0-9][a-z0-9_-]*$")
INTENT_TEXT = re.compile(r"^[a-z0-9]+(?: [a-z0-9]+)*$")
HASH_TEXT = re.compile(r"^[0-9a-f]{64}$")
HARNESSES = ("cursor", "grok", "claude", "codex")
SOURCES = ("installed", "pinned", "reference", "user", "own-plugin", "marketplace")
DECISIONS = ("keep", "reject", "convert", "blocked")
CONVERT_TO = ("none", "workflow", "script", "test")
SELECTION_SPEC = {
    "file": "rules/selection.tsv",
    "columns": [
        "skill",
        "source",
        "harness",
        "root",
        "decision",
        "convert_to",
        "port_path",
        "reason",
    ],
    "key": ["skill", "source", "harness", "root"],
}
ACTIVE_SPEC = {
    "file": "rules/active-work.tsv",
    "columns": ["work"],
    "key": ["work"],
}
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
        "key": ["id", "harness", "source", "path"],
    },
}

HASH_FILES = (
    "rules/forests.tsv",
    "rules/entries.tsv",
    "rules/next.tsv",
    "index/skills.tsv",
)
USER_LAYER_FILES = HASH_FILES + (
    "index/index_hash",
    "rules/selection.tsv",
    "rules/guards.tsv",
)
USER_WRITE_TABLES = ("skills", "forests", "entries", "next", "guards")
DIRECT_HARNESS = "direct-harness"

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
SKILL_TOP_DIRS = ("overlays", "references")
SKILL_SKIP_NAMES = {"__pycache__"}
OVERLAY_SCHEMA = "liturgy-overlay.v1"
GRAPH_SCHEMA = "graph-export.v1"
ABLATION_SCHEMA = "liturgy-ablation.v1"
COMMIT_TEXT = re.compile(r"^[0-9a-f]{40}$")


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


def intent_pattern_for_skill(skill_id):
    return " ".join(part for part in re.split(r"[-_]+", skill_id) if part)


def _pattern_overlaps(pattern, existing):
    tokens = _tokens(pattern)
    for other in existing:
        if tokens == _tokens(other):
            return True
    return False


def sync_refresh_routes(forests, entries, next_rows, skill_ids):
    forests = [dict(row) for row in forests]
    entries = [dict(row) for row in entries]
    next_rows = [dict(row) for row in next_rows]
    forests_by_entry = {
        row["entry_skill"]: row
        for row in forests
        if row.get("status", "active") == "active"
    }
    forest_names = {row["forest"] for row in forests}
    patterns = [row["intent_pattern"] for row in entries]
    active_patterns = [
        row["intent_pattern"]
        for row in entries
        if row.get("status", "active") == "active"
    ]
    next_keys = {(row["from_skill"], row["condition"]) for row in next_rows}
    active_next_from = {
        row["from_skill"]
        for row in next_rows
        if row.get("status", "active") == "active"
    }
    for skill_id in sorted(skill_ids):
        forest_row = forests_by_entry.get(skill_id)
        if forest_row is None:
            forest_name = skill_id
            if forest_name in forest_names or not ID_TEXT.fullmatch(skill_id):
                continue
            forest_row = {
                "forest": forest_name,
                "entry_skill": skill_id,
                "purpose": f"Route intents that name {skill_id}.",
                "summit_proof": f"The walk names {skill_id}.",
                "status": "active",
                "origin": "refresh",
            }
            forests.append(forest_row)
            forest_names.add(forest_name)
            forests_by_entry[skill_id] = forest_row
        pattern = intent_pattern_for_skill(skill_id)
        if (
            INTENT_TEXT.fullmatch(pattern)
            and pattern not in patterns
            and not _pattern_overlaps(pattern, active_patterns)
        ):
            entries.append(
                {
                    "intent_pattern": pattern,
                    "forest": forest_row["forest"],
                    "entry_skill": skill_id,
                    "status": "active",
                    "origin": "refresh",
                }
            )
            patterns.append(pattern)
            active_patterns.append(pattern)
        if skill_id not in active_next_from and (skill_id, "summit") not in next_keys:
            next_rows.append(
                {
                    "from_skill": skill_id,
                    "condition": "summit",
                    "to_skill": "stop",
                    "status": "active",
                    "origin": "refresh",
                }
            )
            next_keys.add((skill_id, "summit"))
            active_next_from.add(skill_id)
    forests.sort(key=lambda row: row["forest"])
    entries.sort(key=lambda row: row["intent_pattern"])
    next_rows.sort(key=lambda row: (row["from_skill"], row["condition"]))
    return forests, entries, next_rows


def _load_refresh_tables(data_root, user_dir):
    loaded = {}
    for name in TABLES:
        path = layered_path(data_root, user_dir, TABLES[name]["file"])
        text = path.read_text(encoding="utf-8")
        loaded[name] = (text, parse_tsv(text, TABLES[name]["columns"]))
    return loaded


def _write_user_tables(data_root, user_dir, updated):
    diffs = []
    for name in USER_WRITE_TABLES:
        spec = TABLES[name]
        new_text = _render_tsv(spec["columns"], updated[name])
        current = _current_table_text(data_root, user_dir, spec["file"])
        diff = write_user_text(user_dir, spec["file"], new_text, current)
        if diff:
            diffs.extend(diff)
    diffs.extend(sync_user_index_hash(user_dir))
    return diffs


def apply_refresh(data_root, roots, source, user_dir=None):
    data_root = Path(data_root)
    user_dir = resolve_user_dir(data_root, user_dir)
    found = []
    for skills_root, harness in roots:
        skills_root = Path(skills_root)
        if _under_reference(data_root, skills_root):
            raise ValueError("reference is read-only: reference/")
        if not skills_root.is_dir():
            raise ValueError("missing-root")
        found.extend(discover_skills(skills_root, harness, source))
    loaded = _load_refresh_tables(data_root, user_dir)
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
    found_ids = {row["id"] for row in found}
    updated["forests"], updated["entries"], updated["next"] = sync_refresh_routes(
        updated["forests"], updated["entries"], updated["next"], found_ids
    )
    return _write_user_tables(data_root, user_dir, updated)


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


def _walk_from(entry, next_rows):
    walk = [entry]
    current = entry
    seen = {entry}
    active = _active(next_rows)
    while True:
        options = [row for row in active if row["from_skill"] == current]
        if len(options) != 1:
            break
        nxt = options[0]["to_skill"]
        if nxt == "stop" or nxt in seen:
            break
        walk.append(nxt)
        seen.add(nxt)
        current = nxt
    return walk


def route_intent(tables, intent, index_hash, host="laptop-1"):
    words = set(re.findall(r"[a-z0-9]+", intent.lower()))
    matches = []
    for row in _active(tables["entries"]):
        tokens = _tokens(row["intent_pattern"])
        if tokens and tokens <= words:
            matches.append(row)
    intent_text = _collapse(intent)
    if not matches:
        return (
            {
                "kind": "liturgy-route",
                "host": host,
                "intent": intent_text,
                "forest": DIRECT_HARNESS,
                "entry": DIRECT_HARNESS,
                "walk": [DIRECT_HARNESS],
                "summit": "fell back to the direct harness route",
                "retries": 0,
                "index_hash": index_hash,
                "fallback": DIRECT_HARNESS,
            },
            "fallback",
        )
    matches.sort(key=lambda row: (-len(_tokens(row["intent_pattern"])), row["intent_pattern"]))
    chosen = matches[0]
    forest = next(row for row in _active(tables["forests"]) if row["forest"] == chosen["forest"])
    return (
        {
            "kind": "liturgy-route",
            "host": host,
            "intent": intent_text,
            "forest": chosen["forest"],
            "entry": chosen["entry_skill"],
            "walk": _walk_from(chosen["entry_skill"], tables["next"]),
            "summit": forest["summit_proof"],
            "retries": 0,
            "index_hash": index_hash,
        },
        "match",
    )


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


def _validate_walk(schema):
    findings = []
    limit = schema.get("walk", {}).get("retry_limit")
    if limit != 2:
        findings.append(f"bad-retry-limit: {limit}")
    states = schema.get("walk", {}).get("states")
    if states != MIN_SCHEMA["walk"]["states"]:
        findings.append("bad-schema: states")
    return findings


def _validate_row_keys(tables):
    findings = []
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
    return findings


def _home_marker():
    return "/" + "home" + "/"


def _skill_path_is_bad(path):
    parts = path.split("/")
    return ".." in parts or parts[0] == "" or path.startswith("/") or _home_marker() in path


def _validate_skills(tables):
    findings = []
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
        if _skill_path_is_bad(row["path"]):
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
    return findings, skill_ids


def _validate_forests(tables, skill_ids):
    findings = []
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
    return findings, forests


def _validate_entries(tables, forests):
    findings = []
    patterns = []
    for row in _active(tables["entries"]):
        if not INTENT_TEXT.fullmatch(row["intent_pattern"]):
            findings.append(f"bad-intent: {row['intent_pattern']}")
        forest = forests.get(row["forest"])
        if forest is None or row["entry_skill"] != forest["entry_skill"]:
            findings.append(f"bad-entry: {row['intent_pattern']}")
        patterns.append(row["intent_pattern"])
    for left_index, left in enumerate(patterns):
        left_tokens = _tokens(left)
        for right in patterns[left_index + 1 :]:
            right_tokens = _tokens(right)
            if left_tokens == right_tokens:
                findings.append(f"overlapping-triggers: {left} | {right}")
    return findings


def _validate_next(tables, skill_ids):
    findings = []
    for row in _active(tables["next"]):
        if not ID_TEXT.fullmatch(row["from_skill"]) or not ID_TEXT.fullmatch(row["condition"]):
            findings.append(f"bad-id: {row['from_skill']}")
        if row["from_skill"] not in skill_ids:
            findings.append(f"missing-skill: {row['from_skill']}")
        if row["to_skill"] != "stop" and row["to_skill"] not in skill_ids:
            findings.append(f"missing-skill: {row['to_skill']}")
        if row["to_skill"] != "stop" and not ID_TEXT.fullmatch(row["to_skill"]):
            findings.append(f"bad-id: {row['to_skill']}")
    return findings


def _validate_guard_rows(tables, skill_ids):
    findings = []
    for row in _active(tables["guards"]):
        if row["skill"] not in skill_ids:
            findings.append(f"missing-skill: {row['skill']}")
    return findings


def _validate_harness_map(tables):
    findings = []
    harnesses = [row["harness"] for row in tables["harness_map"]]
    if harnesses != list(HARNESSES) and sorted(harnesses) != sorted(HARNESSES):
        findings.append("bad-harness: map")
    if len(harnesses) != len(set(harnesses)) or set(harnesses) != set(HARNESSES):
        findings.append("bad-harness: map")
    return findings


def validate_tables(schema, tables):
    findings = []
    findings.extend(_validate_walk(schema))
    findings.extend(_validate_row_keys(tables))
    if any(name not in tables for name in TABLES):
        return findings
    skill_findings, skill_ids = _validate_skills(tables)
    findings.extend(skill_findings)
    forest_findings, forests = _validate_forests(tables, skill_ids)
    findings.extend(forest_findings)
    findings.extend(_validate_entries(tables, forests))
    findings.extend(_validate_next(tables, skill_ids))
    findings.extend(_validate_guard_rows(tables, skill_ids))
    findings.extend(_validate_harness_map(tables))
    return findings


def _hash_file(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _skill_tree_files(skill_dir):
    skill_dir = Path(skill_dir)
    files = []
    if not skill_dir.is_dir():
        return files
    for path in skill_dir.rglob("*"):
        if not path.is_file():
            continue
        if any(part in SKILL_SKIP_NAMES or part.endswith(".bak") for part in path.parts):
            continue
        files.append(path)
    files.sort(key=lambda item: item.relative_to(skill_dir).as_posix())
    return files


def skill_tree_hash(skill_dir):
    skill_dir = Path(skill_dir)
    digest = hashlib.sha256()
    for path in _skill_tree_files(skill_dir):
        rel = path.relative_to(skill_dir).as_posix()
        digest.update(rel.encode("utf-8"))
        digest.update(b"\0")
        digest.update(path.read_bytes())
        digest.update(b"\0")
    return digest.hexdigest()


def skill_tree_findings(skill_dir):
    skill_dir = Path(skill_dir)
    findings = []
    if not skill_dir.is_dir():
        return [f"missing-file: {skill_dir.as_posix()}"]
    if not (skill_dir / "SKILL.md").is_file():
        findings.append(f"missing-file: {(skill_dir / 'SKILL.md').as_posix()}")
    for child in sorted(skill_dir.iterdir(), key=lambda item: item.name):
        if child.name in SKILL_SKIP_NAMES or child.name.endswith(".bak"):
            continue
        if child.is_file():
            if child.name != "SKILL.md":
                findings.append(f"unknown-skill-file: {child.name}")
            continue
        if child.is_dir() and child.name not in SKILL_TOP_DIRS:
            findings.append(f"unknown-skill-dir: {child.name}")
    return findings


def _overlay_path_bad(name):
    return not name or "/" in name or ".." in name.split("/")


def _validate_overlay_file(overlay_dir, name, spec):
    if _overlay_path_bad(name):
        return [f"bad-overlay: path {name}"]
    if not isinstance(spec, dict):
        return [f"bad-overlay: file spec {name}"]
    target = overlay_dir / name
    if not target.is_file():
        return [f"missing-file: {overlay_dir.name}/{name}"]
    expected = str(spec.get("sha256", ""))
    if not HASH_TEXT.fullmatch(expected):
        return [f"bad-overlay: sha256 {name}"]
    if _hash_file(target) != expected:
        return [f"bad-hash: overlay {overlay_dir.name}/{name}"]
    return []


def _validate_overlay_manifest(manifest_path):
    data = _json_object(manifest_path)
    label = manifest_path.parent.name
    if data is None:
        return [f"bad-overlay: invalid json {label}"]
    findings = []
    if data.get("schema_version") != OVERLAY_SCHEMA:
        findings.append(f"bad-overlay: schema {label}")
    if not str(data.get("repo", "")).strip():
        findings.append(f"bad-overlay: repo {label}")
    if not COMMIT_TEXT.fullmatch(str(data.get("commit", ""))):
        findings.append(f"bad-overlay: commit {label}")
    files = data.get("files")
    if not isinstance(files, dict) or not files:
        findings.append(f"bad-overlay: files {label}")
        return findings
    for name, spec in sorted(files.items()):
        findings.extend(_validate_overlay_file(manifest_path.parent, name, spec))
    return findings


def overlay_manifest_findings(skill_dir):
    overlays_dir = Path(skill_dir) / "overlays"
    if not overlays_dir.is_dir():
        return []
    findings = []
    for manifest in sorted(overlays_dir.glob("*/overlay.json")):
        findings.extend(_validate_overlay_manifest(manifest))
    return findings


def _upstream_scripts_match(local_file, upstream_file):
    local_data = _json_object(local_file)
    upstream_data = _json_object(upstream_file)
    if local_data is None or upstream_data is None:
        return False
    expected = local_data.get("scripts", {})
    actual = {
        key: value
        for key, value in upstream_data.get("scripts", {}).items()
        if str(key).startswith("liturgy:")
    }
    return expected == actual


def _check_upstream_file(overlay_dir, against_dir, name, spec):
    upstream = str(spec.get("upstream", ""))
    if not upstream:
        return []
    local_file = overlay_dir / name
    if "#" in upstream:
        rel, _, frag = upstream.partition("#")
        if frag != "scripts.liturgy:*":
            return []
        target = Path(against_dir) / rel
        if not target.is_file() or not _upstream_scripts_match(local_file, target):
            return [f"drift-overlay: {name}"]
        return []
    target = Path(against_dir) / upstream
    if not target.is_file() or _hash_file(target) != _hash_file(local_file):
        return [f"drift-overlay: {name}"]
    return []


def verify_overlay(data_root, overlay_name, against_dir=None):
    data_root = Path(data_root)
    skill_dir = data_root / "reference" / "skills" / "liturgy-workflow"
    overlay_dir = skill_dir / "overlays" / overlay_name
    manifest = overlay_dir / "overlay.json"
    if not manifest.is_file():
        return [f"missing-file: overlays/{overlay_name}/overlay.json"]
    findings = overlay_manifest_findings(skill_dir)
    if against_dir is None or findings:
        return findings
    data = _json_object(manifest) or {}
    for name, spec in sorted(data.get("files", {}).items()):
        findings.extend(_check_upstream_file(overlay_dir, against_dir, name, spec))
    return findings


def _next_adj(next_rows):
    adj = {}
    for row in _active(next_rows):
        adj.setdefault(row["from_skill"], []).append(row["to_skill"])
    for key in adj:
        adj[key].sort()
    return adj


def _has_cycle_from(start, adj):
    visiting = set()
    visited = set()

    def dfs(node):
        if node in visiting:
            return True
        if node in visited or node == "stop":
            return False
        visiting.add(node)
        for nxt in adj.get(node, ()):
            if dfs(nxt):
                return True
        visiting.remove(node)
        visited.add(node)
        return False

    return dfs(start)


def _reaches_stop(start, adj):
    queue = [start]
    seen = set()
    while queue:
        node = queue.pop(0)
        if node == "stop":
            return True
        if node in seen:
            continue
        seen.add(node)
        queue.extend(adj.get(node, ()))
    return False


def _reachable_from(starts, adj):
    seen = set()
    queue = list(starts)
    while queue:
        node = queue.pop(0)
        if node == "stop" or node in seen:
            continue
        seen.add(node)
        queue.extend(adj.get(node, ()))
    return seen


def check_graph_soundness(tables):
    adj = _next_adj(tables.get("next", []))
    entries = sorted({row["entry_skill"] for row in _active(tables.get("forests", []))})
    findings = []
    for node in sorted(adj):
        if _has_cycle_from(node, adj):
            findings.append(f"cycle: {node}")
    for entry in entries:
        if not _reaches_stop(entry, adj):
            findings.append(f"dead-end: {entry}")
    reachable = _reachable_from(entries, adj)
    for node in sorted(adj):
        if node not in reachable:
            findings.append(f"unreachable-skill: {node}")
    return findings


def export_graph(data_root, user_dir=None):
    root = Path(data_root)
    schema = json.loads((root / "rules" / "schema.json").read_text(encoding="utf-8"))
    tables = _load_tables(root, user_dir)
    stored = stored_index_hash(root, user_dir)
    forests = sorted(
        [
            {
                "forest": row["forest"],
                "entry_skill": row["entry_skill"],
                "summit_proof": row["summit_proof"],
            }
            for row in _active(tables["forests"])
        ],
        key=lambda item: item["forest"],
    )
    entries = sorted(
        [
            {
                "intent_pattern": row["intent_pattern"],
                "forest": row["forest"],
                "entry_skill": row["entry_skill"],
            }
            for row in _active(tables["entries"])
        ],
        key=lambda item: item["intent_pattern"],
    )
    guards = sorted(
        [
            {"skill": row["skill"], "precondition": row["precondition"]}
            for row in _active(tables["guards"])
        ],
        key=lambda item: (item["skill"], item["precondition"]),
    )
    transitions = sorted(
        [
            {"from": row["from_skill"], "condition": row["condition"], "to": row["to_skill"]}
            for row in _active(tables["next"])
        ],
        key=lambda item: (item["from"], item["condition"], item["to"]),
    )
    return {
        "schema_version": GRAPH_SCHEMA,
        "id": "liturgy-workflow",
        "index_hash": stored,
        "walk_states": list(schema["walk"]["states"]),
        "retry_limit": schema["walk"]["retry_limit"],
        "forests": forests,
        "entries": entries,
        "guards": guards,
        "transitions": transitions,
    }


def _section_diff(before_items, after_items):
    old_map = {json.dumps(item, sort_keys=True): item for item in before_items}
    new_map = {json.dumps(item, sort_keys=True): item for item in after_items}
    added = [new_map[key] for key in sorted(set(new_map) - set(old_map))]
    removed = [old_map[key] for key in sorted(set(old_map) - set(new_map))]
    return {"added": added, "removed": removed}


def diff_graph(before, after):
    sections = {}
    changed = False
    for name in ("entries", "guards", "transitions"):
        delta = _section_diff(before.get(name, []), after.get(name, []))
        sections[name] = delta
        if delta["added"] or delta["removed"]:
            changed = True
    return {"changed": changed, **sections}


def _copy_tables(tables):
    return {name: [dict(row) for row in rows] for name, rows in tables.items()}


def ablate_tables(tables, drop_entry=None, drop_edge=None, drop_forest=None):
    copied = _copy_tables(tables)
    if drop_entry is not None:
        kept = [
            row
            for row in copied["entries"]
            if not (row.get("status", "active") == "active" and row["intent_pattern"] == drop_entry)
        ]
        if len(kept) == len(copied["entries"]):
            raise ValueError("ablate target not found")
        copied["entries"] = kept
        return copied
    if drop_edge is not None:
        from_skill, _, condition = drop_edge.partition(":")
        kept = [
            row
            for row in copied["next"]
            if not (
                row.get("status", "active") == "active"
                and row["from_skill"] == from_skill
                and row["condition"] == condition
            )
        ]
        if len(kept) == len(copied["next"]):
            raise ValueError("ablate target not found")
        copied["next"] = kept
        return copied
    if drop_forest is not None:
        kept = [
            row
            for row in copied["forests"]
            if not (row.get("status", "active") == "active" and row["forest"] == drop_forest)
        ]
        if len(kept) == len(copied["forests"]):
            raise ValueError("ablate target not found")
        copied["forests"] = kept
        copied["entries"] = [row for row in copied["entries"] if row["forest"] != drop_forest]
        return copied
    raise ValueError("ablate target not found")


def resolve_user_dir(data_root, user_dir=None):
    if user_dir:
        return Path(user_dir)
    env = os.environ.get("LITURGY_USER_DIR", "").strip()
    if env:
        return Path(env)
    return Path(data_root) / "user"


def user_layer_present(user_dir):
    user_dir = Path(user_dir)
    if not user_dir.is_dir():
        return False
    return any((user_dir / rel).is_file() for rel in USER_LAYER_FILES)


def layered_path(data_root, user_dir, rel):
    user_path = Path(user_dir) / rel
    if user_path.is_file():
        return user_path
    return Path(data_root) / rel


def routing_index_hash(root):
    root = Path(root)
    digest = hashlib.sha256()
    for rel in HASH_FILES:
        digest.update(rel.encode("utf-8"))
        digest.update(b"\0")
        digest.update((root / rel).read_bytes())
    return digest.hexdigest()


def index_hash_findings(root):
    root = Path(root)
    findings = []
    for rel in HASH_FILES:
        if not (root / rel).is_file():
            findings.append(f"missing-file: {rel}")
    path = root / "index" / "index_hash"
    if not path.is_file():
        findings.append("missing-file: index/index_hash")
    if findings:
        return findings
    stored = path.read_text(encoding="utf-8").strip()
    if stored != routing_index_hash(root):
        findings.append("stale-index: index_hash")
    return findings


def user_index_hash_findings(user_dir):
    user_dir = Path(user_dir)
    findings = []
    for rel in HASH_FILES:
        if not (user_dir / rel).is_file():
            findings.append(f"missing-file: user {rel}")
    path = user_dir / "index" / "index_hash"
    if not path.is_file():
        findings.append("missing-file: user index/index_hash")
    if findings:
        return findings
    stored = path.read_text(encoding="utf-8").strip()
    if stored != routing_index_hash(user_dir):
        findings.append("stale-index: user index_hash")
    return findings


def stored_index_hash(data_root, user_dir=None):
    user_dir = resolve_user_dir(data_root, user_dir)
    if user_layer_present(user_dir) and (user_dir / "index" / "index_hash").is_file():
        return (user_dir / "index" / "index_hash").read_text(encoding="utf-8").strip()
    return (Path(data_root) / "index" / "index_hash").read_text(encoding="utf-8").strip()


def sync_index_hash(root):
    root = Path(root)
    path = root / "index" / "index_hash"
    new = routing_index_hash(root) + "\n"
    old = path.read_text(encoding="utf-8") if path.is_file() else ""
    diff = _file_diff("index/index_hash", old, new)
    if diff:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(new, encoding="utf-8")
    return diff


def _current_table_text(data_root, user_dir, rel):
    user_path = Path(user_dir) / rel
    if user_path.is_file():
        return user_path.read_text(encoding="utf-8")
    shipped = Path(data_root) / rel
    if shipped.is_file():
        return shipped.read_text(encoding="utf-8")
    return ""


def write_user_text(user_dir, rel, new_text, current_text):
    path = Path(user_dir) / rel
    diff = _file_diff(rel, current_text, new_text)
    existing = path.read_text(encoding="utf-8") if path.is_file() else None
    if existing != new_text:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(new_text, encoding="utf-8")
    return diff


def sync_user_index_hash(user_dir):
    user_dir = Path(user_dir)
    path = user_dir / "index" / "index_hash"
    new = routing_index_hash(user_dir) + "\n"
    old = path.read_text(encoding="utf-8") if path.is_file() else ""
    return write_user_text(user_dir, "index/index_hash", new, old)


def _load_table_file(path, columns):
    return parse_tsv(path.read_text(encoding="utf-8"), columns)


def _schema_findings(schema):
    findings = []
    for name, spec in TABLES.items():
        got = schema.get("tables", {}).get(name, {})
        if got.get("columns") != spec["columns"] or got.get("key") != spec["key"]:
            findings.append(f"bad-schema: {name}")
        if got.get("file") != spec["file"]:
            findings.append(f"bad-schema: {name} file")
    return findings


def _load_tables_at(path_for, bad_prefix=""):
    findings = []
    tables = {}
    for name, spec in TABLES.items():
        path = path_for(spec["file"])
        if not path.is_file():
            findings.append(f"missing-file: {spec['file']}")
            tables[name] = []
            continue
        try:
            tables[name] = _load_table_file(path, spec["columns"])
        except ValueError as exc:
            findings.append(f"bad-row: {bad_prefix}{spec['file']}: {exc}")
            tables[name] = []
    return tables, findings


def _reference_skill_findings(root, skills, inspect_tree=True):
    findings = []
    for row in skills:
        if row.get("source") != "reference":
            continue
        path = Path(root) / row["path"]
        if not path.is_file():
            findings.append(f"missing-file: {row['path']}")
            continue
        if not inspect_tree:
            continue
        skill_dir = path.parent
        findings.extend(skill_tree_findings(skill_dir))
        findings.extend(overlay_manifest_findings(skill_dir))
        if skill_tree_hash(skill_dir) != row["content_hash"]:
            findings.append(f"bad-hash: {row['id']}")
    return findings


def _user_selection_findings(user_dir):
    selection_path = Path(user_dir) / SELECTION_SPEC["file"]
    if not selection_path.is_file():
        return []
    try:
        rows = parse_tsv(
            selection_path.read_text(encoding="utf-8"),
            SELECTION_SPEC["columns"],
        )
    except ValueError as exc:
        return [f"bad-row: user {SELECTION_SPEC['file']}: {exc}"]
    return _validate_selection(rows, user_dir)


def _user_layer_findings(root, user_dir, schema):
    findings = list(user_index_hash_findings(user_dir))
    layered, load_findings = _load_tables_at(
        lambda rel: layered_path(root, user_dir, rel),
        bad_prefix="user ",
    )
    findings.extend(load_findings)
    findings.extend(validate_tables(schema, layered))
    findings.extend(_user_selection_findings(user_dir))
    findings.extend(
        _reference_skill_findings(root, layered.get("skills", []), inspect_tree=False)
    )
    return findings


def _decision_findings(root):
    decision_path = Path(root) / "index" / "last-decision.json"
    if not decision_path.is_file():
        return []
    return validate_decision(json.loads(decision_path.read_text(encoding="utf-8")))


def validate_root(root, user_dir=None):
    root = Path(root)
    user_dir = resolve_user_dir(root, user_dir)
    schema_path = root / "rules" / "schema.json"
    if not schema_path.is_file():
        return ["missing-file: rules/schema.json"]
    schema = json.loads(schema_path.read_text(encoding="utf-8"))
    findings = _schema_findings(schema)
    shipped, load_findings = _load_tables_at(lambda rel: root / rel)
    findings.extend(load_findings)
    findings.extend(validate_tables(schema, shipped))
    findings.extend(_reference_skill_findings(root, shipped["skills"]))
    findings.extend(_validate_extra(root, schema))
    findings.extend(index_hash_findings(root))
    if user_layer_present(user_dir):
        findings.extend(_user_layer_findings(root, user_dir, schema))
    findings.extend(_decision_findings(root))
    return findings


_WORK_STOP = {
    "a",
    "an",
    "the",
    "to",
    "for",
    "and",
    "or",
    "with",
    "from",
    "when",
    "that",
    "this",
    "into",
    "over",
    "one",
    "use",
    "not",
    "but",
    "can",
    "any",
    "all",
    "its",
    "via",
    "per",
    "our",
    "you",
    "how",
    "why",
    "who",
    "out",
    "off",
    "too",
    "let",
    "see",
    "new",
    "old",
    "get",
    "run",
    "add",
    "set",
    "are",
    "was",
    "has",
    "had",
}
_CLEAR_LICENSE = ("mit", "apache", "bsd", "isc", "unlicense", "0bsd")


def _content_words(text):
    return [
        word
        for word in re.findall(r"[a-z0-9]+", text.lower())
        if len(word) >= 3 and word not in _WORK_STOP
    ]


def _public_text(text, limit=240):
    cleaned = _collapse(text)
    cleaned = re.sub(r"/home/[A-Za-z0-9._-]+", "home", cleaned)
    cleaned = re.sub(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b", "mailbox", cleaned)
    if limit and len(cleaned) > limit:
        cleaned = cleaned[:limit].rstrip()
    return cleaned


def _slug_id(name, folder):
    raw = str(name or "").strip().strip("\"'")
    if ID_TEXT.fullmatch(raw):
        return raw
    folder_name = Path(folder).name.lower()
    if ID_TEXT.fullmatch(folder_name):
        return folder_name
    slug = re.sub(r"[^a-z0-9_-]+", "-", raw.lower()).strip("-")
    if ID_TEXT.fullmatch(slug):
        return slug
    slug = re.sub(r"[^a-z0-9_-]+", "-", folder_name).strip("-")
    return slug if ID_TEXT.fullmatch(slug) else ""


def _quality(description, body):
    score = 0
    if len(description.split()) >= 8:
        score += 1
    steps = 0
    for line in body.splitlines():
        if re.match(r"^(\d+\.|-)\s+\S", line.strip()):
            steps += 1
    if steps >= 2:
        score += 1
    if "```" in body:
        score += 1
    return score


def _route_count(name, _description, work_rows):
    id_words = set(_content_words(name))
    count = 0
    for work in work_rows:
        needed = _content_words(work)
        if not needed:
            continue
        if all(word in id_words for word in needed):
            count += 1
    return count


_AGENT_HOOKS_SCHEMA = "https://agent-plugins.org/schemas/1.1.0/hooks.schema.json"


def _json_object(path):
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    if isinstance(data, dict):
        return data
    return None


def _manifest_file(directory):
    directory = Path(directory)
    cursor = directory / ".cursor-plugin" / "plugin.json"
    if cursor.is_file():
        return cursor
    root = directory / "plugin.json"
    if root.is_file():
        return root
    return None


def _license_from_manifest(directory):
    path = _manifest_file(directory)
    if path is None:
        return None
    data = _json_object(path)
    if data is None:
        return ""
    return str(data.get("license") or "").lower()


def _license_kind(start, stop):
    current = Path(start)
    stop = Path(stop).resolve()
    while True:
        for name in ("LICENSE", "LICENSE.md", "LICENSE.txt"):
            path = current / name
            if not path.is_file():
                continue
            text = path.read_text(encoding="utf-8", errors="replace")[:800].lower()
            if any(token in text for token in _CLEAR_LICENSE) or "permission is hereby granted" in text:
                return "clear"
            return "unclear"
        license_name = _license_from_manifest(current)
        if license_name is not None:
            if any(token in license_name for token in _CLEAR_LICENSE):
                return "clear"
            if license_name:
                return "unclear"
        if current.resolve() == stop or current == current.parent:
            break
        current = current.parent
    return "unclear"


def _self_contained(script):
    names = {
        path.stem
        for path in script.parent.iterdir()
        if path.is_file() and path.suffix in {".py", ".sh"}
    }
    text = script.read_text(encoding="utf-8", errors="replace")
    for line in text.splitlines():
        match = re.match(r"\s*(?:from|import)\s+([A-Za-z_][A-Za-z0-9_]*)", line)
        if match and match.group(1) in names:
            return False
    return True


def _choose_script(skill_dir):
    found = []
    for path in skill_dir.rglob("*"):
        if not path.is_file():
            continue
        if any(part in path.parts for part in ("node_modules", ".git", "__pycache__")):
            continue
        if path.suffix not in {".py", ".sh"} or path.name.startswith("test_"):
            continue
        if path.stat().st_size > 20000 or not _self_contained(path):
            continue
        found.append(path)
    if not found:
        return None
    found.sort(key=lambda path: (path.suffix != ".py", path.stat().st_size, path.name))
    return found[0]


def _plugin_name(plugin_root, fallback):
    path = _manifest_file(plugin_root)
    name = fallback
    if path is not None:
        data = _json_object(path)
        if data is not None:
            name = data.get("name") or fallback
    slug = re.sub(r"[^a-z0-9_-]+", "-", str(name).lower()).strip("-")
    return slug or fallback


def _hooks_line(plugin_root, plugin_name):
    path = Path(plugin_root) / "hooks.json"
    if not path.is_file():
        return ""
    data = _json_object(path)
    if not data or data.get("$schema") != _AGENT_HOOKS_SCHEMA:
        return ""
    return f"hooks: {plugin_name} 1.1.0"


def _is_cache_label(label):
    return label.endswith("plugin-cache") or label.endswith("plugins-cache")


def _read_skill(path):
    text = path.read_text(encoding="utf-8", errors="replace")
    meta = _frontmatter(text)
    body = text.split("---", 2)[2] if text.startswith("---") and text.count("---") >= 2 else text
    return meta, body


def _harness_for_label(label):
    if label.startswith("claude"):
        return "claude"
    if label.startswith("agents") or label.startswith("codex"):
        return "codex"
    if label.startswith("grok"):
        return "grok"
    return "cursor"


def _publisher(name):
    low = name.lower()
    if low.startswith("p10ns11y"):
        return "own-plugin", "p10ns11y"
    if low.startswith("thecuriousts"):
        return "own-plugin", "thecuriousts"
    if name.startswith("."):
        return "", ""
    return "marketplace", "marketplace"


def _found_rank(item):
    quality = item.get("quality")
    if quality is None:
        quality = _quality(item.get("description", ""), item.get("body", ""))
    return (
        quality,
        1 if item.get("license") == "clear" else 0,
        item.get("content_hash", ""),
        item.get("root", ""),
        item.get("description", ""),
    )


def _keep_better(store, order, key, item):
    current = store.get(key)
    if current is None:
        store[key] = item
        order.append(key)
        return
    if _found_rank(item) > _found_rank(current):
        store[key] = item


def dedupe_found_skills(rows):
    by_skill = {}
    skill_order = []
    for item in rows:
        _keep_better(
            by_skill,
            skill_order,
            (item["id"], item["harness"], item["source"], item["path"]),
            item,
        )
    by_select = {}
    select_order = []
    for skill_key in skill_order:
        item = by_skill[skill_key]
        _keep_better(
            by_select,
            select_order,
            (item["id"], item["source"], item["harness"], item.get("root", "")),
            item,
        )
    return [by_select[key] for key in select_order]


def discover_labeled(root, label, harness):
    root = Path(root)
    rows = []
    notes = []
    seen = set()
    if _is_cache_label(label):
        found, notes = _discover_cache(root, label, harness, seen)
        rows.extend(found)
    else:
        source = "user"
        for path, rel in _iter_skill_files(root):
            real = path.resolve()
            if real in seen:
                continue
            seen.add(real)
            item = _skill_item(path, f"{label}/{rel}", source, harness, label, "", root)
            if item:
                rows.append(item)
    return dedupe_found_skills(rows), notes


def _inside_skill(skill, stop):
    current = skill.parent.parent
    stop = Path(stop).resolve()
    while current != current.parent:
        if current.resolve() == stop:
            return False
        if (current / "SKILL.md").is_file():
            return True
        current = current.parent
    return False


def _discover_cache(root, label, harness, seen):
    rows = []
    notes = []
    if not root.is_dir():
        return rows, notes
    for publisher in sorted(root.iterdir(), key=lambda item: item.name):
        if not publisher.is_dir():
            continue
        source, owner = _publisher(publisher.name)
        if not source:
            continue
        for plugin in sorted(publisher.iterdir(), key=lambda item: item.name):
            if not plugin.is_dir() or plugin.name.startswith("."):
                continue
            hashes = sorted(path for path in plugin.iterdir() if path.is_dir())
            if not hashes:
                continue
            plugin_root = hashes[-1]
            plugin_name = _plugin_name(plugin_root, plugin.name)
            added = 0
            for skill in plugin_root.rglob("SKILL.md"):
                if any(part in skill.parts for part in ("node_modules", ".git", "reference")):
                    continue
                if any(part.endswith(".bak") for part in skill.parts):
                    continue
                if _inside_skill(skill, plugin_root):
                    continue
                real = skill.resolve()
                if real in seen:
                    continue
                seen.add(real)
                meta, _body = _read_skill(skill)
                skill_id = _slug_id(meta.get("name", ""), skill.parent)
                if not skill_id:
                    continue
                rel_under = skill.relative_to(plugin_root).as_posix()
                rel = f"{label}/{owner}/{plugin_name}/{rel_under}"
                root_label = rel.rsplit("/", 1)[0]
                item = _skill_item(skill, rel, source, harness, root_label, plugin_name, plugin_root)
                if item:
                    rows.append(item)
                    added += 1
            if added:
                line = _hooks_line(plugin_root, plugin_name)
                if line:
                    notes.append(line)
    return rows, notes


def _skill_item(path, rel, source, harness, root_label, plugin, license_stop):
    meta, body = _read_skill(path)
    skill_id = _slug_id(meta.get("name", ""), path.parent)
    if not skill_id:
        return None
    description = _public_text(meta.get("description", "") or skill_id)
    if not description:
        description = skill_id
    script = _choose_script(path.parent)
    kind = "clear" if source != "marketplace" else _license_kind(path.parent, license_stop)
    return {
        "id": skill_id,
        "harness": harness,
        "source": source,
        "path": rel,
        "description": description,
        "triggers": skill_id,
        "content_hash": hashlib.sha256(path.read_bytes()).hexdigest(),
        "body": body,
        "license": kind,
        "script": script,
        "plugin": plugin,
        "root": root_label,
    }


def decide_selection(found, work_rows):
    prepared = []
    for item in found:
        route = _route_count(item["id"], item["description"], work_rows)
        quality = _quality(item["description"], item["body"])
        prepared.append({**item, "route": route, "quality": quality})
    winners = {}
    for item in prepared:
        if item["route"] < 1 or item["quality"] < 2:
            continue
        group = winners.setdefault(item["id"], [])
        group.append(item)
    winner_keys = set()
    for group in winners.values():
        group.sort(
            key=lambda item: (
                -{"user": 3, "own-plugin": 2, "marketplace": 1}.get(item["source"], 0),
                -1 if item["plugin"] in {item["id"], "flowingstack"} else 0,
                -item["quality"],
                -item["route"],
                item["root"],
            )
        )
        winner_keys.add((group[0]["id"], group[0]["source"], group[0]["harness"], group[0]["root"]))
    rows = []
    for item in prepared:
        key = (item["id"], item["source"], item["harness"], item["root"])
        convert_to = "none"
        port_path = "none"
        if item["route"] < 1:
            decision = "reject"
            reason = "fit"
        elif item["quality"] < 2:
            decision = "reject"
            reason = "quality"
        elif key not in winner_keys:
            decision = "reject"
            winner = winners[item["id"]][0]
            reason = f"duplicate of {winner['root']}"
        elif item["script"] is not None and item["license"] != "clear":
            decision = "blocked"
            reason = "port blocked: license"
        elif item["script"] is not None:
            decision = "convert"
            convert_to = "script"
            port_path = f"ported/{item['id']}"
            reason = f"fit route {item['route']} quality {item['quality']} convert script"
        else:
            decision = "keep"
            reason = f"fit route {item['route']} quality {item['quality']}"
        rows.append(
            {
                "skill": item["id"],
                "source": item["source"],
                "harness": item["harness"],
                "root": item["root"],
                "decision": decision,
                "convert_to": convert_to,
                "port_path": port_path,
                "reason": reason,
            }
        )
    rows.sort(key=lambda item: (item["skill"], item["source"], item["harness"], item["root"]))
    return rows


def _write_port(data_root, skill_id, script):
    dest = Path(data_root) / "ported" / skill_id
    dest.mkdir(parents=True, exist_ok=True)
    text = script.read_text(encoding="utf-8", errors="replace")
    text = text.replace("for AI IDEs", "for a harness")
    text = text.replace("for AI coding", "for a harness")
    script_path = dest / script.name
    if not script_path.is_file() or script_path.read_text(encoding="utf-8") != text:
        script_path.write_text(text, encoding="utf-8")
    test = dest / "test_port.py"
    if test.is_file():
        return f"ported/{skill_id}"
    test.write_text(
        "import subprocess\n"
        "import unittest\n"
        "from pathlib import Path\n"
        "\n"
        "\n"
        "class PortScriptTest(unittest.TestCase):\n"
        "    def test_script_parses(self):\n"
        f"        path = Path(__file__).with_name({script.name!r})\n"
        "        source = path.read_text(encoding='utf-8')\n"
        "        if path.suffix == '.py':\n"
        "            compile(source, path.name, 'exec')\n"
        "            return\n"
        "        done = subprocess.run(['bash', '-n', str(path)], check=False)\n"
        "        self.assertEqual(done.returncode, 0)\n"
        "\n"
        "\n"
        "if __name__ == '__main__':\n"
        "    unittest.main()\n",
        encoding="utf-8",
    )
    return f"ported/{skill_id}"


def _selection_root_is_bad(root_value):
    return _home_marker() in root_value or root_value.startswith("/") or ".." in root_value.split("/")


def _selection_port_findings(row, root):
    findings = []
    if row["decision"] == "blocked":
        if row["reason"] != "port blocked: license" or row["port_path"] != "none":
            findings.append(f"bad-port: {row['skill']}")
        if (root / "ported" / row["skill"]).exists():
            findings.append(f"bad-port: {row['skill']}")
        return findings
    if row["decision"] == "convert":
        if row["convert_to"] not in ("workflow", "script", "test") or row["port_path"] == "none":
            findings.append(f"bad-port: {row['skill']}")
        port = root / row["port_path"]
        tests = list(port.glob("test_*.py")) if port.is_dir() else []
        if not tests:
            findings.append(f"missing-port: {row['skill']}")
        return findings
    if row["port_path"] != "none" or row["convert_to"] != "none":
        findings.append(f"bad-port: {row['skill']}")
    return findings


def _selection_reason_findings(row):
    findings = []
    if row["reason"] == "":
        findings.append(f"bad-reason: {row['skill']}")
    if row["decision"] == "reject" and not (
        row["reason"] == "fit" or row["reason"] == "quality" or row["reason"].startswith("duplicate of ")
    ):
        findings.append(f"bad-reason: {row['skill']}")
    if row["decision"] == "keep" and not row["reason"].startswith("fit "):
        findings.append(f"bad-reason: {row['skill']}")
    return findings


def _selection_row_findings(row, root, seen):
    findings = []
    key = tuple(row[field] for field in SELECTION_SPEC["key"])
    if key in seen:
        findings.append(f"duplicate-name: selection {row['skill']}")
    seen.add(key)
    if row["source"] not in ("user", "own-plugin", "marketplace"):
        findings.append(f"bad-source: {row['source']}")
    if row["harness"] not in HARNESSES:
        findings.append(f"bad-harness: {row['harness']}")
    if not ID_TEXT.fullmatch(row["skill"]):
        findings.append(f"bad-id: {row['skill']}")
    if row["decision"] not in DECISIONS:
        findings.append(f"bad-decision: {row['decision']}")
    if row["convert_to"] not in CONVERT_TO:
        findings.append(f"bad-convert: {row['convert_to']}")
    if _selection_root_is_bad(row["root"]):
        findings.append(f"bad-path: {row['root']}")
    findings.extend(_selection_reason_findings(row))
    findings.extend(_selection_port_findings(row, root))
    return findings


def _validate_selection(rows, root):
    findings = []
    seen = set()
    for row in rows:
        findings.extend(_selection_row_findings(row, root, seen))
    return findings


def _validate_extra(root, schema):
    findings = []
    for name, spec in (("selection", SELECTION_SPEC), ("active_work", ACTIVE_SPEC)):
        got = schema.get("tables", {}).get(name, {})
        if got.get("columns") != spec["columns"] or got.get("key") != spec["key"]:
            findings.append(f"bad-schema: {name}")
        if got.get("file") != spec["file"]:
            findings.append(f"bad-schema: {name} file")
        path = root / spec["file"]
        if not path.is_file():
            findings.append(f"missing-file: {spec['file']}")
            continue
        try:
            rows = parse_tsv(path.read_text(encoding="utf-8"), spec["columns"])
        except ValueError as exc:
            findings.append(f"bad-row: {spec['file']}: {exc}")
            continue
        if name == "active_work" and not rows:
            findings.append("missing-table: active_work")
        if name == "selection":
            findings.extend(_validate_selection(rows, root))
    return findings


def _load_work(data_root):
    path = Path(data_root) / ACTIVE_SPEC["file"]
    rows = parse_tsv(path.read_text(encoding="utf-8"), ACTIVE_SPEC["columns"])
    return [row["work"] for row in rows]


def apply_labeled_refresh(data_root, scans, user_dir=None):
    data_root = Path(data_root)
    user_dir = resolve_user_dir(data_root, user_dir)
    found = []
    notes = []
    scanned_sources = set()
    for label, skills_root, harness in scans:
        skills_root = Path(skills_root)
        if _under_reference(data_root, skills_root):
            raise ValueError("reference is read-only: reference/")
        if _is_cache_label(label):
            scanned_sources.update(("own-plugin", "marketplace"))
        else:
            scanned_sources.add("user")
        found_rows, found_notes = discover_labeled(skills_root, label, harness)
        found.extend(found_rows)
        notes.extend(found_notes)
    found = dedupe_found_skills(found)
    work = _load_work(data_root)
    selection = decide_selection(found, work)
    by_port = {}
    for item in found:
        if item["script"] is not None:
            by_port[(item["id"], item["source"], item["harness"], item["root"])] = item["script"]
    for row in selection:
        if row["decision"] != "convert":
            continue
        script = by_port.get((row["skill"], row["source"], row["harness"], row["root"]))
        if script is not None:
            _write_port(user_dir, row["skill"], script)
    loaded = _load_refresh_tables(data_root, user_dir)
    old_skills = loaded["skills"][1]
    base = [row for row in old_skills if row["source"] not in scanned_sources]
    fresh = [
        {
            "id": item["id"],
            "harness": item["harness"],
            "source": item["source"],
            "path": item["path"],
            "description": item["description"],
            "triggers": item["triggers"],
            "content_hash": item["content_hash"],
        }
        for item in found
    ]
    index_rows = refresh_index([row for row in base if row["source"] == "reference"], fresh)
    held = [dict(row) for row in base if row["source"] != "reference"]
    index_rows = index_rows + held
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
        updated[name] = refresh_rules(loaded[name][1], present, skill_fields, None, set())
    selected = {
        row["skill"]
        for row in selection
        if row["decision"] in ("keep", "convert") and row["skill"] in present
    }
    updated["forests"], updated["entries"], updated["next"] = sync_refresh_routes(
        updated["forests"], updated["entries"], updated["next"], selected
    )
    diffs = _write_user_tables(data_root, user_dir, updated)
    selection_text = _render_tsv(SELECTION_SPEC["columns"], selection)
    current_selection = _current_table_text(data_root, user_dir, SELECTION_SPEC["file"])
    diff = write_user_text(user_dir, SELECTION_SPEC["file"], selection_text, current_selection)
    if diff:
        diffs.extend(diff)
    return diffs, sorted(set(notes))


def _load_tables(root, user_dir=None):
    root = Path(root)
    user_dir = resolve_user_dir(root, user_dir)
    tables = {}
    for name, spec in TABLES.items():
        path = layered_path(root, user_dir, spec["file"])
        tables[name] = parse_tsv(path.read_text(encoding="utf-8"), spec["columns"])
    return tables


def _cli_root(data):
    return Path(data) if data else Path(__file__).resolve().parent


def run_route(argv):
    parser = argparse.ArgumentParser(prog="python3 check.py route")
    parser.add_argument("--intent", required=True)
    parser.add_argument("--host", choices=HOST_ALIAS, default="laptop-1")
    parser.add_argument("--data")
    parser.add_argument("--user-dir")
    try:
        args = parser.parse_args(argv)
    except SystemExit as exc:
        return int(exc.code or 0)
    data = _cli_root(args.data)
    findings = validate_root(data, args.user_dir)
    if findings:
        for item in findings:
            print(item)
        print(f"findings {len(findings)}")
        return 1
    stored = stored_index_hash(data, args.user_dir)
    record, how = route_intent(_load_tables(data, args.user_dir), args.intent, stored, args.host)
    print(json.dumps(record, indent=2))
    if how == "fallback":
        print("fell back to the direct harness route", file=sys.stderr)
        return 3
    return 0


def _check(root, user_dir=None):
    findings = validate_root(root, user_dir)
    for item in findings:
        print(item)
    print(f"findings {len(findings)}")
    return 1 if findings else 0


def run_check(argv):
    parser = argparse.ArgumentParser(prog="python3 check.py")
    parser.add_argument("--data")
    parser.add_argument("--user-dir")
    try:
        args = parser.parse_args(argv)
    except SystemExit as exc:
        return int(exc.code or 0)
    return _check(_cli_root(args.data), args.user_dir)


def run_refresh(argv):
    parser = argparse.ArgumentParser(prog="python3 check.py refresh")
    parser.add_argument("--root", action="append", required=True)
    parser.add_argument("--data")
    parser.add_argument("--harness", choices=HARNESSES)
    parser.add_argument("--source", choices=("installed", "pinned"), default="installed")
    parser.add_argument("--user-dir")
    try:
        args = parser.parse_args(argv)
    except SystemExit as exc:
        return int(exc.code or 0)
    data = _cli_root(args.data)
    labeled = [item for item in args.root if "=" in item and not item.startswith("/")]
    if labeled and len(labeled) != len(args.root):
        print("pass every root as <label>=<path> or as a plain path", file=sys.stderr)
        return 2
    if labeled:
        scans = []
        for item in args.root:
            label, _, raw = item.partition("=")
            if not re.fullmatch(r"[a-z0-9][a-z0-9-]*", label):
                print("bad-label", file=sys.stderr)
                return 2
            path = Path(raw)
            if not path.is_dir():
                print(f"missing-root: {label}", file=sys.stderr)
                continue
            scans.append((label, path, _harness_for_label(label)))
        if not scans:
            print("diff empty")
            return 0
        try:
            diffs, notes = apply_labeled_refresh(data, scans, args.user_dir)
        except ValueError as exc:
            print(str(exc), file=sys.stderr)
            return 1
        if diffs:
            print("\n".join(diffs))
        else:
            print("diff empty")
        for note in notes:
            print(note)
        return 0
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
        diffs = apply_refresh(data, roots, args.source, args.user_dir)
    except ValueError as exc:
        print(str(exc), file=sys.stderr)
        return 1
    if diffs:
        print("\n".join(diffs))
    else:
        print("diff empty")
    return 0


def run_verify_overlay(argv):
    parser = argparse.ArgumentParser(prog="python3 check.py verify-overlay")
    parser.add_argument("--overlay", default="visualizer")
    parser.add_argument("--against")
    parser.add_argument("--data")
    try:
        args = parser.parse_args(argv)
    except SystemExit as exc:
        return int(exc.code or 0)
    data = Path(args.data) if args.data else Path(__file__).resolve().parent
    findings = verify_overlay(data, args.overlay, args.against)
    for item in findings:
        print(item)
    if findings:
        print(f"findings {len(findings)}")
        return 1
    if args.against is None:
        print(
            "note: manifest-only check; pass --against <repo> to check upstream drift"
        )
    print("overlay ok")
    return 0


def run_export_graph(argv):
    parser = argparse.ArgumentParser(prog="python3 check.py export-graph")
    parser.add_argument("--data")
    parser.add_argument("--user-dir")
    parser.add_argument("--out")
    try:
        args = parser.parse_args(argv)
    except SystemExit as exc:
        return int(exc.code or 0)
    data = _cli_root(args.data)
    findings = validate_root(data, args.user_dir)
    if not findings:
        findings = check_graph_soundness(_load_tables(data, args.user_dir))
    if findings:
        for item in findings:
            print(item)
        print(f"findings {len(findings)}")
        return 1
    payload = json.dumps(export_graph(data, args.user_dir), indent=2, sort_keys=True) + "\n"
    if args.out:
        out_path = Path(args.out)
        if _under_reference(data, out_path) or str(args.out).startswith("reference/"):
            print("reference is read-only", file=sys.stderr)
            return 1
        out_path.write_text(payload, encoding="utf-8")
        return 0
    sys.stdout.write(payload)
    return 0


def _ablate_target_label(args):
    if args.drop_entry is not None:
        return f"entry:{args.drop_entry}"
    if args.drop_edge is not None:
        return f"edge:{args.drop_edge}"
    return f"forest:{args.drop_forest}"


def run_ablate(argv):
    parser = argparse.ArgumentParser(prog="python3 check.py ablate")
    parser.add_argument("--intent", required=True)
    parser.add_argument("--host", choices=HOST_ALIAS, default="laptop-1")
    parser.add_argument("--data")
    parser.add_argument("--user-dir")
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--drop-entry")
    group.add_argument("--drop-edge")
    group.add_argument("--drop-forest")
    try:
        args = parser.parse_args(argv)
    except SystemExit as exc:
        return int(exc.code or 0)
    data = _cli_root(args.data)
    findings = validate_root(data, args.user_dir)
    if findings:
        for item in findings:
            print(item)
        print(f"findings {len(findings)}")
        return 1
    tables = _load_tables(data, args.user_dir)
    stored = stored_index_hash(data, args.user_dir)
    schema = json.loads((data / "rules" / "schema.json").read_text(encoding="utf-8"))
    base_rec, base_how = route_intent(tables, args.intent, stored, args.host)
    try:
        ablated = ablate_tables(tables, args.drop_entry, args.drop_edge, args.drop_forest)
    except ValueError as exc:
        print(str(exc), file=sys.stderr)
        return 1
    abl_findings = validate_tables(schema, ablated) + check_graph_soundness(ablated)
    abl_rec, abl_how = route_intent(ablated, args.intent, stored, args.host)
    delta = "changed" if (base_how, base_rec) != (abl_how, abl_rec) else "unchanged"
    report = {
        "schema_version": ABLATION_SCHEMA,
        "intent": args.intent,
        "target": _ablate_target_label(args),
        "baseline": {"how": base_how, "record": base_rec},
        "ablated": {"how": abl_how, "record": abl_rec},
        "delta": delta,
        "ablated_findings": abl_findings,
    }
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0


def main(argv=None):
    args = sys.argv[1:] if argv is None else list(argv)
    if not args or args[0].startswith("-"):
        return run_check(args)
    if args[0] == "refresh":
        return run_refresh(args[1:])
    if args[0] == "route":
        return run_route(args[1:])
    if args[0] == "export-graph":
        return run_export_graph(args[1:])
    if args[0] == "verify-overlay":
        return run_verify_overlay(args[1:])
    if args[0] == "ablate":
        return run_ablate(args[1:])
    print(
        "usage: python3 check.py [refresh --root <skills root> | route --intent <text> | "
        "export-graph | verify-overlay | ablate]",
        file=sys.stderr,
    )
    return 2


if __name__ == "__main__":
    sys.exit(main())
