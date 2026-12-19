# Liturgy Workflow: design (provisional name; design only, no code)

Status: for review. Nothing is built or pushed. Builds on `DESIGN.md` (liturgy, step 1). Where it differs, the doc says why.

> **Canonical Naming & Validation Phase Ownership (19 Dec 2026):** Liturgy Workflow is **Liturgy Workflow** (working procedure and thinking order); codebase `liturgy` is **Liturgy Guard** (executable CI enforcement), paired with `adaptate` at runtime. Flow's `verify` state (`V["verify"]`) enters the **Layered Verification Validation Phase** directly inside Flow (`reference/skills/liturgy-workflow/references/validation.md`, full procedure `reference/skills/liturgy-workflow/references/sdlc-core.md`) — never a separate standalone skill or plugin. Agents load Flow, Flow points to the thin declarative validation entry artifact for layer names and diagram, and Liturgy Guard executes the prescribed CI checks.

## 1. What it is, in plain words

A harness has 50-60 skills and plugins. A prompt arrives. The harness should not load all of them. It should load **one** skill, do that step, then load the **next**, and so on until the work is done.

Think of a forest and a mountain.

- The agent starts at the bottom of an unknown forest. It knows a few spots and a few cues.
- Each step shows the next best place to go.
- The top of the mountain is the finished work for that prompt.

Liturgy Workflow is the map of that forest, made once, ahead of time. The agent never has to explore it.

The exact mapping:

| Plain word | In the tool |
|---|---|
| Spot | a skill (or a plugin's skill) |
| Cue | its description and trigger phrases |
| Step | a transition between two skills |
| Summit | the done state of a forest, with a summit check |
| Trail | a walk on the state machine, entry to summit |
| Bottom of the forest | the `start` state of the machine |

It is the workflow twin of `liturgy`. `liturgy` checks the Visualizer's flow machine (stages, modes, views). This tool builds and checks a machine whose states are skills.

## 2. Core idea: a state machine, walked one skill at a time

The tool reads every skill and plugin **once** and maps their links into a state machine. This reuses DESIGN.md as is: forests by domain, Kahn order, one graph per forest, loners, the machine form M_k (node = state, next = `done`, optional = `skip`, back = `retry`, plus `start` and `alone`).

The progressive path is a walk on that machine.

1. **Start.** Match the prompt to one entry skill. Load it. This first skill is mandatory.
2. **Step.** When the loaded skill is finished, ask the table: "from here, where next?" Unload it. Load only that one.
3. **Branch.** If several edges leave the skill, a guard picks one. Guards are listed in a fixed order. First match wins.
4. **Back edge.** A review or verify skill may send the walk back to an earlier skill. Each back edge has a retry limit, so the walk always ends.
5. **Summit check.** At the final state, check that the summit's precondition holds (the required skills ran and the summit skill reported its evidence). Only then is the work done.

At most one skill is loaded at a time, including on error. This is A6 in DESIGN.md.

Why it differs from `intelli-route` (prior art, a hand-written route card): intelli-route picks up to four skills at once from a manifest written by hand for about a dozen skills. Liturgy Workflow loads one at a time, and generates the table from the skills themselves. The two can meet: intelli-route's `when` lines become optional hand-written overrides (section 5).

```mermaid
flowchart LR
  P["prompt"] --> M["match: rules"] --> E["entry skill"]
  E -->|"done + guard"| S2["next skill"]
  S2 -->|"done"| V["verify"]
  V -->|"fail, retry limit"| S2
  V -->|"pass"| T["summit check"]
  E -.optional.-> O["optional skill"] -.-> S2
```

## 3. Input: discovery

Read in place. Never copy skills into the host repo (A1). The tool is given a list of sources as data (`sources.tsv`: alias, ref, root, as liturgy already has). A fetch script, not the tool, checks out refs.

Layouts it understands, found by rule, not by name:

- **Plugins repo** (`p10ns11y/plugins`, branch `main`). Three root catalogs (`.grok-plugin`, `.claude-plugin`, `.cursor-plugin` `marketplace.json`) list plugins as name, source, description. Each plugin has `.cursor-plugin/plugin.json` (some also a root `plugin.json`) with `"skills": "./skills/"`. Skills sit at `<plugin>/skills/<id>/SKILL.md`. At the time of writing: about 27 plugins and 52 `SKILL.md` files.
- **Standalone library** (`p10ns11y/skills`, branch `master`). Flat: `<id>/SKILL.md`, about 59 files. Some entries are symlinks into the plugins repo. Four older names are redirect stubs, with their old text archived.
- **Vendored sets** such as pstack (poteto): `skills/<id>/SKILL.md` plus playbooks. Credit stays in a NOTICE, as liturgy does today.
- **Harness-installed dirs**: `~/.cursor/skills`, `.agents/skills`, `.claude/skills`. These are what the harness really has. They are the source of truth for "installed". The repos are the source of truth for "pinned content".

Each skill gets a row: id, source alias, kind (skill, playbook, stub), path, **commit and content digest** (sha256 of the file). The same id with the same digest merges. The same id with a different digest keeps both and picks by source rank (DESIGN.md A3). Symlinks resolve to their target and merge by digest. Real data has 11 names that appear in both repos, so this rule matters.

The harness list decides what is *installed*. A skill in a repo but not installed is reported, not routed.

## 4. Read-once parsing

**Pass 1: frontmatter only.** Read `name` and `description` (folded `>` text is common; some also carry `version`). Pull out cue terms: quoted phrases, slash commands, and the "Use when / Use for / Not for" clauses. This is enough for most skills. A skill with no description, or a name that does not match its folder, is a finding.

**Pass 2: full text, only when needed.** Read the body of a skill only if:

- it is **ambiguous**: two or more skills compete for the same intent; or
- its **links cannot be inferred** from descriptions (no neighbours, no mentions, not a stub).

**Ambiguity, deterministically.** Two skills are ambiguous when any of these hold:

1. they share an exact cue phrase or slash command;
2. their cue term sets overlap at or above a fixed threshold (Jaccard, starting at 0.5; tuned once against the real set, then frozen);
3. they have the same id or name.

No similarity model. Same input, same list.

**What pass 2 extracts**, by fixed patterns: "after X", "then X", "before X", "load X first", "prefer X", "not for ... use X", ids named in the body, a first action. Link strength follows DESIGN.md: explicit chain 3, neighbours or "after x" 2, id mention 1, redirect stub is an alias. Guards ("if the repo has tests") are rarely inferable. They come from the override file (section 5).

**First action** for an entry = the first list item under the first heading named like steps, workflow, procedure, start. If none, the description's first sentence, and the skill gets a warning.

**Cache by digest.** Facts from pass 1 and pass 2 are stored per digest (`cache/<digest>.tsv`). If the digest is unchanged, the file is not read again. A changed digest invalidates that skill and its edges only. The cache is derived data. Deleting it only costs time.

## 5. Output

Two files, byte-stable (UTF-8, LF, sorted keys and rows, same input gives the same bytes and sha256, as in A5/A7).

**`routes.json`** is the DESIGN.md graph schema with two additions. One per forest:

`{schema, forest, entry, summit, order:[id], nodes:[{id, phase, sources, first_action}], edges:[{from, to, kind, conf, guard}], standalone:[id], alt:[forest]}`

- `kind` is `next`, `optional`, or `back`.
- `summit` is the last state of the forest: out-degree 0 and highest phase, unless an override names it.
- `guard` is a named condition, empty if none. `always` marks an automatic hop (a redirect stub hands over to its target).
- `standalone` holds loners: skills with no edges. Each is its own tiny entry.
- A cycle is broken at its weakest edge (lowest conf, then lexical). That edge is kept as `back`, with a retry limit. This is A4.

**`next.tsv`** is the lookup the harness uses at run time: `from, to, kind, guard, conf`, sorted. It answers "where next from here". Together with `entries.tsv` (`forest, entry, cues, first_action`) it answers "where do I start". Neither file lists "everything" to the agent. The harness reads one entry row, then one `next` row at a time.

**`overrides.tsv`** (hand-written, small, reviewed): extra edges, guards, summit names, and entry hints. It is where intelli-route's `when` lines could go. Overrides always beat inferred facts. Every override that names a missing skill is a finding.

**Matching a prompt, rules first.** Tokenise the prompt the same way as cues. Score each entry: quoted phrase or slash command 3, shared term 1. Highest score wins. Ties: source rank, then phase, then id. Below a floor, return no entry and list the runner-ups (`alt`). Rules only, no model.

**Later hook, interface only (A9):** if rules cannot place the prompt, a `choose(prompt, candidates) -> Option<entry>` call may break the tie. It can only pick among the candidates the rules returned. It is not built.

## 6. Versus a plain llms.txt index

llms.txt is a flat list of what exists: titles, links, short notes. It is good for "what is here".

Liturgy Workflow adds what a flat list cannot say:

| | llms.txt | Liturgy Workflow |
|---|---|---|
| What exists | yes | yes (the index) |
| Entry for a prompt | no | yes, per forest, ranked |
| Order and links | no | next / optional / back edges |
| First action | no | yes, per entry |
| Branch choice | no | guards, fixed order |
| Done | no | summit and summit check |
| Load cost | the model reads the list | one entry row, then one next row at a time |
| Is it correct? | nobody checks | checks in CI (section 7) |

It can still *emit* an llms.txt as a by-product, from the same index. The reverse is not possible.

## 7. Checks in CI

Like `liturgy check` for flows. Run on committed index, cache and goldens. Never fetch refs in CI (A12).

- **Duplicate names**: same id, different digest, no rank to decide.
- **Overlapping triggers**: the ambiguity list from section 4, minus pairs an override has resolved.
- **Dead end**: a non-final skill with no way forward.
- **Unreachable**: a skill no entry can reach, and that is not a loner.
- **Missing reference**: a link, override or catalog entry that names no real skill or file.
- **Stale digest**: a pinned digest no longer matches the file at that ref.
- **Installed but unrouted** and **routed but not installed**.
- **Cycle with no retry limit**; **summit unreachable** from its entry.
- **Missing first action** (warning).
- **Golden diff**: `routes.json` and `next.tsv` match the frozen copies, byte for byte.

Test fixture: about 14 skills covering merge, symlink, stub, cycle, tie, loner, overlap (as DESIGN.md plans). Shuffle input, run twice, compare bytes.

## 8. Tie-in to the four liturgy generalization steps

Today liturgy is about 1,576 lines of std-only Rust (index reader in `lib.rs`, flow checker in `flow.rs`, a JSON reader, a small CLI). Its alias list is a fixed enum (`pstack`, `ub-mode`), its flow checker expects a stage region and a mode region, and the walker reads `on` targets only: guards and `always` are skipped. Digests are read from `external.tsv`, not computed.

| Step | What it does for liturgy | What it gives Liturgy Workflow |
|---|---|---|
| (a) config file for regions, states, views | a project names its own regions, states and views | the same file names **forests and phases** (the phase rank, the summit rule, retry limits). So a harness can say "my phases are frame, plan, build, verify" without code |
| (b) sources from data | `sources.tsv` rows replace the alias enum | **discovery** (section 3): every repo, harness dir and vendored set is a row. Adding pstack or a new library is a data change |
| (c) guards and `always` | the flow checker reads them, so more machines check properly | **the walk** (section 2): guards choose branches, `always` is the redirect hop, back edges are review loops. It also needs the same rule liturgy needs: every guard branch has a fallback, so no dead end |
| (d) own repo, plain CLI | any exported machine, not just the Visualizer's | Liturgy Workflow is a second subcommand on the same CLI. It takes a sources list and a harness list, and prints routes |

**Added in this doc, with the step it builds on:**

1. *Progressive loading, one skill at a time*: builds on (c) for the walk and on the generic graph core. The `run` host with `loaded <= 1` is DESIGN.md A6, unchanged.
2. *Forest to mountain framing*: builds on (a). Phases (bottom to top) and the summit come from the config file, not from code.
3. *State machine as the mechanism*: builds on (c) first (guards, `always`, back edges), then on the graph core for the machine form (M_k) and checks.
4. *Discovery and read-once*: builds on (b). Digest-keyed cache lives beside the index reader.

**What the two tools can share:**

- the index reader (rows, digests, merge by id and digest, rank): generic after (b);
- the graph core (nodes, edges, Kahn order, cycle break, loners, byte-stable writer, JSON reader);
- the checks: dead end, unreachable, duplicate, missing reference;
- the fixtures and golden harness.

**What stays separate:** the flow checker's views and choreography rows (flow only); frontmatter parsing, cue extraction, ambiguity and prompt matching (workflow only).

**One crate or two?** One crate, three modules (`core`, `flow`, `workflow`), one CLI with two subcommands. Reason: subtract first. A second crate only pays when a third user appears or the tool must ship alone. The seams are deletable: removing `workflow/` leaves liturgy as it is. If it later splits, `core` becomes its own crate and nothing else moves.

**Where this differs from DESIGN.md.** DESIGN.md closed "no new repo" on 28 Nov, for the Visualizer-hosted slice. Step (d) reverses that for the generic tool only. Reason: a skill-routing tool for the harnesses should not live inside one product's monorepo. The Visualizer keeps its copy until the move. Needs Peramanathan's yes.

Two small std-only costs: sha256 (about 80 lines; liturgy has none today) and a frontmatter reader (flat keys and folded text only, no YAML crate).

## 9. Open questions for review

1. **Own repo now or later?** Step (d) says own repo. Start inside the Visualizer repo for two PRs, or open the new repo first?
2. **Who writes guards?** Inference cannot find most guards. Accept a small hand-written `overrides.tsv` as the norm?
3. **Installed vs pinned.** If a harness dir differs from the pinned repo copy, which wins for routing: installed (what runs) or pinned (what was reviewed)? The design says installed wins and a stale digest is a finding.
4. **intelli-route.** Keep it as the hand-written fast path and let Liturgy Workflow replace it only when its goldens match? Or retire it?
5. **Summit evidence.** What counts as proof at the summit: a named output file, a verify command exit code, or a person's yes? Likely a mix by forest.
6. **Retry limit.** Start at 2 per back edge. Right number?
