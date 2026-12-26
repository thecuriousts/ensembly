# Liturgy Workflow

Liturgy is a router. It chooses which skill a harness loads for an intent. Ensembly stores the route. Liturgy code stays outside the Ensembly crates.

The default core skill is `liturgy-workflow`. Load it first. It runs Liturgy Workflow and initializes **Liturgy Guard** once per project, or when a repo updates its guardrails. Project-specific skills may sit beside it.

Building a skill forest with `prompts/refresh.prompt.md` is optional. Refresh discovers extra skills. A project can ship with `liturgy-workflow` alone.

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
| `rules/active-work.tsv` | Work phrases a skill id must contain before it is selected |
| `rules/selection.tsv` | Skill, source, decision, port path, and the reason |
| `index/skills.tsv` | Skill id, harness, source, path, description, triggers, and content hash |
| `index/index_hash` | Hash of the route tables and the skill index. The checker compares it in process |
| `user/` | Gitignored user layer. Refresh writes this machine's tables, hash, and ports here |
| `prompts/refresh.prompt.md` | Optional steps that discover roots, select skills, and port a script |
| `ported/` | Shipped copied scripts and tests. A refresh port lands under `user/ported/` |
| `DESIGN.md` | Design note for the skill-routing machine. Validation Phase links point at the portable skill tree |
| `reference/skills/` | Default skill files. The shipped default is `liturgy-workflow`, with `references/` and `overlays/`. Read them. Do not write them during refresh. |
| `MERGE-PATH.md` | How this router meets the flow stack |
| `check.py` | Checks the tables. `refresh` writes the user layer: index, selection, routes, and a port |

`origin` is `seed`, `refresh`, or `hand`. A refresh may add a row and may mark a row `removed`. It leaves a `hand` row unchanged. It does not delete rows.

Shipped `hand` patterns in `rules/entries.tsv` cover common engineering intents such as `bug fix`, `ui polish`, `pr review`, `fix bugs`, and `board polish`. An intent such as `fix board polish bugs` matches those rows and routes to `liturgy-workflow`.

The route record is a JSON object. Its fields are in `rules/schema.json`. An operator stores that object in the Ensembly record envelope `ext` bag, or as a pulse memory row.

## Refresh

Refresh is optional. The default skill `liturgy-workflow` already initializes Liturgy Guard. Run refresh only when the operator wants a skill forest.

Copy `prompts/refresh.prompt.md` into the repo where you work. Run it in Cursor, Grok, Claude, or Codex. The prompt resolves skill roots from `rules/harness-map.tsv`. Pass each root as a label:

```bash
python3 check.py refresh --root cursor-user=<user skills> --root cursor-plugin-cache=<plugin cache>
```

Refresh leaves the committed tables under `index/` and `rules/` unchanged. It writes `user/index/skills.tsv`, `user/index/index_hash`, `user/rules/selection.tsv`, `user/rules/entries.tsv`, `user/rules/forests.tsv`, `user/rules/next.tsv`, `user/rules/guards.tsv`, and any convert port under `user/ported/`. Pass `--user-dir <path>` or set `LITURGY_USER_DIR` to write a different user layer. `--user-dir` wins over the environment variable. The default `user/` directory is gitignored, so `git status` stays clean after a local refresh.

A label is `cursor-user`, `claude-user`, `agents-user`, `cursor-project`, or `cursor-plugin-cache`. A cache label may also end in `plugins-cache`, for example `agent-plugins-cache`. The command prints `missing-root: <label>` when that directory is absent. It does not invent rows for it. A publisher named `p10ns11y` or `thecuriousts` is `own-plugin`. Every other publisher in the cache is `marketplace`. When two cache layouts produce the same labeled path or the same selection key, refresh keeps one row. The kept copy is the higher quality row, then a clear license, then the later content hash.

An Agent Plugins 1.1 package is found by its root plugin.json. Read the name and the license from that file when `.cursor-plugin/plugin.json` is absent. When both files exist, `.cursor-plugin/plugin.json` wins. A manifest is accepted with or without `$schema`. Skills stay in `skills/`. A root `hooks.json` that names the Agent Plugins 1.1.0 schema is printed as `hooks: <plugin> 1.1.0`. That line is not an index column.

The command reads `rules/active-work.tsv`. A skill fits when its id contains every content word of one work row. It also needs a description of eight words and two steps or a code block. One copy wins. The others are `duplicate of <winner root>`. A winner with a self-contained script becomes `user/ported/<skill-id>/` when the license is clear. An unclear marketplace license is `port blocked: license` and is not copied.

A path stored in the index is the label plus the skill path. It is not a home path. The command follows symlinks. It skips a name that ends in `.bak`. It skips a directory named `reference`. It does not write `reference/`. It does not add a guard row per skill. A second run with no file change prints `diff empty`.

Labeled refresh also writes routing rows for each `keep` or `convert` skill. It adds a `refresh` forest when that skill is not already an entry, a `refresh` intent pattern from the skill id, and a `refresh` `next` row to `stop` when needed. It leaves every `hand` row unchanged.

A plain `--root <skills root>` still indexes one skills tree as `installed` or `pinned`. Pass `--harness cursor`, `grok`, `claude`, or `codex` when that path does not name the harness.

## Route

From this folder:

```bash
python3 check.py route --intent "new product build layered verification" --host laptop-1
```

The command matches the intent to the loaded `entries` table and prints one route record. Check, route, export-graph, and ablate load the shipped tables, then layer the user tables on top when that layer is present. The record carries the shipped hash, or the user hash when the user layer is present. Exit 0 is a table match. Exit 3 means the table had no row: the record names the direct harness route and says it fell back. Exit 1 means the index hash is stale or a named skill is missing. Fix the table, then refresh the hash. A shorter pattern such as `harvest` and a longer pattern such as `cursor transcript harvest` can both stay in the table. The longer match wins.

## Check

From this folder:

```bash
python3 check.py
python3 -m unittest test_check.py
python3 -m unittest discover -s ported -p 'test_*.py'
```

`python3 check.py` checks the shipped tables and the stored shipped index hash. When a user layer is present, it also checks that layer and its own hash. It does not write them. It exits 0 when the tables match the schema and the hash. Optional refresh writes the user layer:

```bash
python3 check.py refresh --root cursor-user=<user skills> --root cursor-plugin-cache=<plugin cache>
python3 check.py --user-dir <path>
```

## Graph, Overlay, and Ablation

```bash
python3 check.py export-graph [--out <path>]
python3 check.py verify-overlay --overlay visualizer [--against <repo-dir>]
python3 check.py ablate --intent "layered verification" --drop-entry "layered verification"
```

- `export-graph` validates the tables and graph soundness (no cycles, no dead ends, no unreachable edges), then prints byte-stable `graph-export.v1` JSON.
- `verify-overlay` checks `overlays/*/overlay.json` (`liturgy-overlay.v1`) SHA-256 digests and optionally diffs mirrored files against a local checkout. When `--against` is omitted, it prints a manifest-only note and still prints `overlay ok` when the manifest hashes match. Pass `--against <repo>` to check upstream drift.
- `ablate` runs read-only in-memory routing with one entry, edge, or forest removed and prints `liturgy-ablation.v1` JSON showing `changed` or `unchanged`.
