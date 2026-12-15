# Workflow liturgy

Liturgy is a router. It chooses which skill a harness loads for an intent. Ensembly stores the route. Liturgy code stays outside the Ensembly crates.

Load the index first. Then load one skill. Skills sit in forests. Each forest has one entry skill. A route walks entry, precondition, next, and a summit proof. A failed precondition may be retried twice.

An installed copy and a pinned repo copy can both be in the index. Different content hashes mean the copies differ.

## Files

| File | What it is for |
| --- | --- |
| `rules/schema.json` | Column names, the walk, the retry limit, and the route record shape |
| `rules/forests.tsv` | Forest name, entry skill, purpose, and summit proof |
| `rules/entries.tsv` | Intent pattern, forest, and entry skill |
| `rules/next.tsv` | From skill, condition, and to skill |
| `rules/guards.tsv` | Skill and the precondition that must hold before it loads |
| `rules/harness-map.tsv` | Harness, where it installs skills, and how it loads one |
| `index/skills.tsv` | Skill id, harness, source, path, description, triggers, and content hash |
| `prompts/refresh.prompt.md` | Steps that rebuild the index in any harness |
| `reference/skills/` | Sample skill files. Read them. Do not write them. |
| `MERGE-PATH.md` | How this router meets the flow stack |
| `check.py` | Checks the tables. `refresh` writes the index and the rules |

`origin` is `seed`, `refresh`, or `hand`. A refresh may add a row and may mark a row `removed`. It leaves a `hand` row unchanged. It does not delete rows.

The route record is a JSON object. Its fields are in `rules/schema.json`. An operator stores that object in the Ensembly record envelope `ext` bag, or as a pulse memory row.

## Refresh

Copy `prompts/refresh.prompt.md` into the repo where you work. Run it in Cursor, Grok, Claude, or Codex. The prompt resolves skill roots from `rules/harness-map.tsv`. For the fixed part, run:

```bash
python3 check.py refresh --root <skills root>
```

Pass every resolved root to that one command. Pass `--harness cursor`, `grok`, `claude`, or `codex` when the root path does not name the harness. The command follows symlinks. It skips a name that ends in `.bak`. It skips a directory named `reference`. It does not write `reference/`. A second run with no file change prints `diff empty`.

## Check

From this folder:

```bash
python3 check.py
python3 check.py refresh --root <skills root>
python3 -m unittest test_check.py
```

`python3 check.py` checks the tables and does not write them. It exits 0 when the tables match the schema. The refresh command writes `index/skills.tsv` and the rules files.
