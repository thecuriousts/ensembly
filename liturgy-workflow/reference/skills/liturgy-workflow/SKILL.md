---
name: liturgy-workflow
description: >-
  Runs Liturgy Workflow for a new product build: Liturgy Guard project init,
  Phases 0-7, BDD, blind TDD, and the Validation Phase of layered verification
  between Building and Releasing. Use for project init, a new product build,
  layered verification, Screen 1 design, or a PR that must prove behavior
  before release. Points to docs/liturgy/NEW-PRODUCT-BUILD-PROCEDURE.md and
  docs/liturgy/liturgy-workflow-validation.md. Liturgy Guard runs CI.
  adaptate runs at runtime.
---

# Liturgy Workflow

> **Load rule:** This file is the skill home for **Liturgy Workflow**. Full depth stays in [docs/liturgy/NEW-PRODUCT-BUILD-PROCEDURE.md](../../../../docs/liturgy/NEW-PRODUCT-BUILD-PROCEDURE.md) and [docs/liturgy/liturgy-workflow-validation.md](../../../../docs/liturgy/liturgy-workflow-validation.md). Layered Verification lives in this skill. Do not open a second skill for it.

```text
// Names
Liturgy Workflow : this procedure (thinking order, Phases 0-7, Validation Phase)
Liturgy Guard    : CI and pre-push enforcement
adaptate         : runtime enforcement

// Order
Init (once per project) → Phase 0 → 1 → 2 → 3 → 4 → 5 → 6 → Validation Phase → Phase 7
```

**Mission:** Start a product from the primary action, prove behavior, then cut what does not earn its keep.

---

## When to use / skip

| Use | Skip |
|-----|------|
| Project `init`, or an update to a repo's Liturgy Guard checks | A one-line typo with a known path |
| New product build, first screen, or first thin slice | A Liturgy Guard CI failure with no product-build question |
| Layered verification between Building and Releasing | Runtime stream repair that belongs only to `adaptate` |
| A PR that needs BDD, blind TDD, mutation, coverage, and CRAP | |

---

## Names and homes

1. Call the procedure **Liturgy Workflow**.
   Why: One name keeps the thinking order distinct from CI and runtime.

2. Call CI enforcement **Liturgy Guard**.
   Why: Liturgy Guard runs the checks this procedure names.

3. Call runtime enforcement **`adaptate`**.
   Why: `adaptate` owns railway errors, choke points, and streams.

4. Keep layered verification inside this skill.
   Why: Validation is a phase of Liturgy Workflow. It is not a separate skill.

5. Open the two docs named above when a phase needs full depth.
   Why: Those files are the single home for the long procedure and the entry artifact.

6. Treat `liturgy-workflow` as the only default skill a project needs.
   Why: Project-specific skills may sit beside it. Building a skill forest with `prompts/refresh.prompt.md` is optional.

---

## Enforcement

Liturgy Workflow sets the sequence. Liturgy Guard and `adaptate` supply the automated checks.

1. Write the thinking order here and in the procedure doc.
   Why: Prose cannot replace a Liturgy Guard check, a mutation test, or an `adaptate` boundary.

2. Let Liturgy Guard run pre-push and CI on every PR.
   Why: State-transition drift, weak tests, coverage, and CRAP need a machine check.

3. Route runtime errors through `adaptate`.
   Why: High-throughput agent streams must fail cleanly and leave UI controls usable.

---

## Liturgy Guard Project init Contract

Run this contract once per project, or when updating a repo's guardrails. Write the files. Then run the commands. A prose plan does not finish `init`.

### 1. Repo inspection and placement

1. Read the stack files that exist: `package.json`, `Cargo.toml`, `pyproject.toml`, `.github/workflows/`, existing tests, and existing hooks.
   Why: Placement follows the repo that is already there.

2. Declare this placement map for the repo, then write it into `docs/liturgy-guard-placement.md`:

| What | Where |
|------|--------|
| BDD specs | `tests/bdd/` |
| Blind TDD | `tests/tdd/` |
| Model-based tests | `tests/mbt/` |
| Property tests | `tests/pbt/` |
| Guard scripts | `scripts/liturgy-guard.sh` and `scripts/liturgy-guard.*` layer scripts |
| CI | `.github/workflows/liturgy-guard.yml` |
| Reviewable invariants | `docs/invariants.md` |
| Pre-push | `.git/hooks/pre-push` or the repo's existing hook runner |

   Why: One map tells the next agent where each proof lives.

3. If the repo already has a test tree, keep those tests and add the four directories above. Move a test only when its layer is clear.
   Why: A forced move hides coverage that already works.

### 2. Package manager updates

Wire these runnable names in `package.json`, `Cargo.toml`, `pyproject.toml`, or the repo task runner: `liturgy:bdd`, `liturgy:tdd`, `liturgy:mbt`, `liturgy:pbt`, `liturgy:mutate`, `liturgy:coverage`, `liturgy:crap`, `liturgy:formal`, `liturgy:rc`, `liturgy:guard`.

1. Node: add the ten names under `scripts` in `package.json`. Each script calls the matching `scripts/liturgy-guard-*.sh`.
2. Python: add the ten names under `[tool.liturgy.scripts]` in `pyproject.toml`, and keep `scripts/liturgy-guard.sh` as the runner CI calls.
3. Rust: add the ten names under `[package.metadata.liturgy]` in `Cargo.toml`, and add matching Makefile or justfile targets. Cargo has no scripts table.
4. Add only the dev dependencies the chosen runners need. Node: the repo's test runner plus a mutation and coverage tool already used by the repo, or `@stryker-mutator/core` and `c8` when none exist. Python: `pytest`, `hypothesis`, `mutmut`, and `coverage` when none exist. Rust: `cargo-mutants` and `cargo-llvm-cov` when none exist.
   Why: Liturgy Guard must be able to run the same ten names on every stack.

Example Node scripts:

```json
{
  "scripts": {
    "liturgy:bdd": "bash scripts/liturgy-guard-bdd.sh",
    "liturgy:tdd": "bash scripts/liturgy-guard-tdd.sh",
    "liturgy:mbt": "bash scripts/liturgy-guard-mbt.sh",
    "liturgy:pbt": "bash scripts/liturgy-guard-pbt.sh",
    "liturgy:mutate": "bash scripts/liturgy-guard-mutate.sh",
    "liturgy:coverage": "bash scripts/liturgy-guard-coverage.sh",
    "liturgy:crap": "bash scripts/liturgy-guard-crap.sh",
    "liturgy:formal": "bash scripts/liturgy-guard-formal.sh",
    "liturgy:rc": "bash scripts/liturgy-guard-rc.sh",
    "liturgy:guard": "bash scripts/liturgy-guard.sh"
  }
}
```

### 3. Executable test and guard script scaffolding

Write real scripts. Each script exits non-zero when its layer is missing or fails.

1. Write `scripts/liturgy-guard.sh` as the dispatcher. It runs, in order: BDD, blind TDD, MBT, PBT, mutation, coverage, CRAP, formal, RC, then the drift check.
2. Write one layer script per proof:
   - `scripts/liturgy-guard-bdd.sh` runs `tests/bdd/`
   - `scripts/liturgy-guard-tdd.sh` runs `tests/tdd/`
   - `scripts/liturgy-guard-mbt.sh` runs `tests/mbt/`
   - `scripts/liturgy-guard-pbt.sh` runs `tests/pbt/`
   - `scripts/liturgy-guard-mutate.sh` runs the repo mutation runner
   - `scripts/liturgy-guard-coverage.sh` measures coverage
   - `scripts/liturgy-guard-crap.sh` fails when CRAP is above the repo limit (default 30)
   - `scripts/liturgy-guard-formal.sh` reads `docs/invariants.md` and runs the repo model checker, or fails when the invariant list is empty
   - `scripts/liturgy-guard-rc.sh` runs the repo chaos and pen checks for an RC build
3. Write `scripts/liturgy-guard-drift.sh`. It fails when a declared state transition or invariant in `docs/invariants.md` has no matching test under `tests/mbt/` or `tests/pbt/`.
4. Install a pre-push check that runs `liturgy:guard` (or `bash scripts/liturgy-guard.sh` when the runner has no script table).
5. Seed each test directory with one failing-then-passing starter that names the layer. Do not leave an empty directory that a later run would skip.
   Why: An empty layer is a silent pass. Liturgy Guard must fail loud.

Starter dispatcher:

```bash
#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
for layer in bdd tdd mbt pbt mutate coverage crap formal rc drift; do
  script="scripts/liturgy-guard-${layer}.sh"
  if [[ ! -x "$script" ]]; then
    echo "missing $script" >&2
    exit 1
  fi
  bash "$script"
done
```

Starter layer script pattern (replace `bdd` with the layer name):

```bash
#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
dir="tests/bdd"
if [[ ! -d "$dir" ]] || [[ -z "$(find "$dir" -type f | head -n 1)" ]]; then
  echo "missing tests in $dir" >&2
  exit 1
fi
if [[ -f package.json ]]; then
  npm test -- "$dir"
elif [[ -f pyproject.toml ]]; then
  python3 -m pytest "$dir"
elif [[ -f Cargo.toml ]]; then
  cargo test --test '*'
else
  echo "no test runner for $dir" >&2
  exit 1
fi
```

### 4. CI step wiring

1. Write or update `.github/workflows/liturgy-guard.yml` so Liturgy Guard runs on every pull request.
2. The job checks out the repo, installs the stack, and runs `liturgy:guard` or `bash scripts/liturgy-guard.sh`.
3. A failed Liturgy Guard check stops the pull request from merging. Mark the job as required in the repo's branch protection when the operator can do that.
   Why: A check that can be skipped does not protect the merge.

```yaml
name: liturgy-guard
on:
  pull_request:
  push:
    branches: [master]
jobs:
  liturgy-guard:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Run Liturgy Guard
        run: bash scripts/liturgy-guard.sh
```

Pin the checkout action the same way the repo already pins actions. If the repo has no pin file, keep the major tag and record that pin as a follow-up.

### 5. Repo improvement suggestions

After the files exist, report concrete findings from the inspection. Name each finding and the file.

1. Dead code: unused modules, unused exports, and tests that never run.
2. Missing invariants: state or data rules that `docs/invariants.md` does not yet name.
3. Runtime error seams for `adaptate`: error, offline, timeout, and partial-failure paths that currently throw or hang.
4. Flaky tests: tests that depend on time, order, network, or a real host name. Use host aliases such as `laptop-1`.
   Why: `init` is also a first read of the repo. The operator needs the list before Phase 0 starts.

### 6. Single-home and optional skill forests

1. `liturgy-workflow` is the only default skill a project must load, alongside any project-specific skills the repo already owns.
2. Building a skill forest with `prompts/refresh.prompt.md` is optional. Refresh discovers extra skills. It does not replace this contract.
   Why: A project can ship with one skill and a working Liturgy Guard.

### Init done when

- [ ] Placement map is written and the four test directories exist.
- [ ] The ten `liturgy:*` names run from the package manager or task runner.
- [ ] Guard scripts, the drift check, and the pre-push check exit non-zero on a missing layer.
- [ ] `.github/workflows/liturgy-guard.yml` runs on every pull request.
- [ ] Improvement findings are listed with file names.
- [ ] The skill forest refresh was offered as optional and was not required.

---

## Default loop

Every feature, bug fix, and PR follows this loop.

1. Write BDD `Given / When / Then` specs before design or code.
   Why: Specs name observable intent so a passing unit test cannot hide the wrong product.

2. Write blind TDD tests for races, disconnects, bounds, partial failure, and idempotency before implementation.
   Why: Blind tests force a clear interface and catch edges the user never sees.

3. Confirm each new test fails for the right reason, then write the minimal code that passes.
   Why: A test that never failed does not prove the behavior.

4. After green, break the code in one small way, or run the repo mutation runner.
   Why: The suite must turn red. A suite that stays green never asserted the behavior.

5. Measure coverage and CRAP.
   Why: High complexity with low coverage is a merge blocker. Cut branches or add tests.

---

## Phase 0 — Problem, audience, and success

Write five lines before a design tool or editor opens.

1. Write one sentence for the problem.
   Why: A vague pain produces a vague first screen.

2. Name the human user and, when present, the agent user, plus their environment.
   Why: The same product often has two operators with different contracts.

3. Name the single most frequent action.
   Why: Screen 1 exists to serve that action.

4. Name one to three success metrics.
   Why: Later subtraction needs a measure of value.

5. Name kill or cut criteria.
   Why: Evidence to drop a feature must exist before more work starts.

---

## Phase 1 — Design-first pass on Screen 1 only

1. Scope the first pass to Screen 1.
   Why: Later screens stay undrawn until Screen 1 demands them.

2. Center Screen 1 on the most frequent action.
   Why: One focal point keeps the first viewport usable.

3. Fit every important interactive anchor in the first viewport.
   Why: A scrolled first action hides the product.

4. Put a worked-out example on Screen 1.
   Why: A newcomer needs to see a finished result before committing effort.

5. Write Screen 1 BDD specs before coding.
   Why: The primary human and agent flows must be named before implementation.

---

## Phase 2 — Demand-driven next screen and transition matrix

1. Add Screen 2 only when Screen 1's primary action demands it.
   Why: A pre-drawn deck invents screens the flow does not need.

2. Map forward commit, refresh, back or reset, undo, start over, and concurrent triggers.
   Why: Each transition must say what persists, what resets, and what a double submit does.

3. Model a non-trivial flow as an explicit state machine.
   Why: Scattered flags hide illegal states. Liturgy Guard, model-based tests, BDD, and blind TDD then have a model to check.

---

## Phase 3 — Empty states and forward momentum

1. Put one visible next action on every empty view.
   Why: A blank box is the most common dead end.

2. Pair that action with a worked-out example or preview.
   Why: The user needs to see why the next step pays off.

---

## Phase 4 — Platform-specific treatment

1. Treat desktop, tablet, and mobile as distinct surfaces.
   Why: A one-to-one squeeze drops the strengths of each device.

2. Ship the primary platform cleanly first.
   Why: Secondary platforms need intentional treatment after the core loop works.

---

## Phase 5 — UI flow separate from plumbing

1. Keep storage, transport, and background work off the UI flow decisions.
   Why: Plumbing serves the flow.

2. Match storage to real artifact size and lifecycle.
   Why: Large or binary artifacts do not belong in quota-limited browser storage.

3. Start with as few files as possible and no speculative interface.
   Why: Abstractions are earned by repetition. Extract a thin adapter only when a third backend or shared caller appears.

---

## Phase 6 — Engineering hardening

1. Confirm Liturgy Guard mutation, coverage, and CRAP checks pass.
   Why: Green tests that survive a deliberate break are the hardening proof.

2. Route error, offline, timeout, and partial-failure paths through `adaptate`.
   Why: Retry, cancel, and preserved input keep a failed stream from wedging the UI.

3. Check keyboard access, focus, contrast, and reduced motion on the core flow.
   Why: The primary action must work without a pointer.

4. Keep credentials, tokens, personal data, and real machine names out of client bundles, public repos, and logs.
   Why: Privacy is default-deny. Use host aliases such as `laptop-1`.

5. Log or time the core action and its failure modes.
   Why: A stalled run must be visible without guesswork.

6. Name schema versioning, small reversible PRs, and the rollback step.
   Why: A public release needs a known undo.

---

## Validation Phase — Layered Verification

This phase sits between Building and Releasing. Liturgy Workflow owns it. Liturgy Guard executes the CI checks. `adaptate` enforces runtime resilience.

### Entry artifact

The 19-line declarative artifact from `docs/liturgy/liturgy-workflow-validation.md`:

# Liturgy Workflow — Validation Phase (Entry Artifact)
```mermaid
flowchart LR
  G[Check R] --> B[BDD] --> T[TDD] --> M[MBT] --> P[PBT] --> U[Mutation] --> F[Formal] --> A[adaptate] --> RC[RC Chaos/Pen] --> Prod[Prod]
  I[Invariants I, Model M] -.-> F & M
  RC -.->|break f| I & G & B
```
**Ownership:** Owned by `Liturgy Workflow` (Validation Phase between Building and Releasing; not a standalone skill or plugin). Executed in CI by `Liturgy Guard` · Runtime: `adaptate`.
**Domain:** code `C`, model `M`, reachable states `S(M)`, invariants `I`, standing rules `R`, candidate `RC`, production `P`.
**Check:** `Check(b) ⇔ (b ∈ R) ∨ Yes(Peramanathan, {t_fail, δ_plan})` — novel bug class escalates before fix.
1. **BDD:** `Spec(u) ≺ C` — observable `Given/When/Then` predicate before code.
2. **TDD:** `T_blind(e) ≺ C` — blind test function over invisible technical edges before code.
3. **MBT:** `∀π ∈ Paths(M): C(π) ≡ M(π)` — path-walk conformance of `C` to model `M`.
4. **PBT:** `∀x ~ D_rand: I(C(x))` — empirical randomized sampling of invariants `I`.
5. **Mutation:** `∀δ ∈ Δ(C): T(C) = pass ⇒ T(C ⊕ δ) = fail` (`+ coverage, CRAP`) — perturbation flips pass to fail.
6. **Formal:** `∀s ∈ S(M): I(s)` — universal proof over reachable states (no sampling, no oracle); `i ∉ I` silent ⇒ `Weight_review(I) = Weight_review(M)`.
7. **RC:** `Ψ(RC) = Chaos(RC) ∧ PenTest(RC)`; stable `Ψ(RC) ⇒ RC → P` (alpha/beta/RC only); break `f ↦ (I ∪ {i_f}, Spec ∪ {u_f}, R ∪ {r_f})`.
**Stately = ∅:** `Export(M_src → chart) ∧ Diff(chart, chart_HEAD) ∧ Inventory_src(M_src)` (from source, not XState runtime).
**Tradeoff:** `τ_proof = 10–15 min / PR ≪ τ_debug(bad merge)`. **Full Procedure:** `/workspace/ops/rules/NEW-PRODUCT-BUILD-PROCEDURE.md`

Repo homes for the same artifact and the long procedure:

- [docs/liturgy/liturgy-workflow-validation.md](../../../../docs/liturgy/liturgy-workflow-validation.md)
- [docs/liturgy/NEW-PRODUCT-BUILD-PROCEDURE.md](../../../../docs/liturgy/NEW-PRODUCT-BUILD-PROCEDURE.md)

### Seven proof layers

1. Run BDD so observable user and agent intent is specified before code.
   Why: A technically passing build can still solve the wrong problem.

2. Run blind TDD on invisible technical edges.
   Why: High-level scenarios miss races, disconnects, and partial failure.

3. Run MBT so every model path matches the live code.
   Why: Isolated unit tests miss multi-step transition drift.

4. Run PBT on declared invariants with generated inputs.
   Why: Hand-picked examples miss odd encodings and interactions.

5. Run mutation testing with coverage and CRAP.
   Why: Coverage can stay high while assertions stay tautological.

6. Run formal verification so every reachable state satisfies declared invariants.
   Why: Empirical tests cannot prove a property for every state. Review the invariant list with the same weight as the statechart. A missed invariant is silent.

7. Run release-candidate chaos and pen checks on alpha, beta, and RC builds, then promote only a stable candidate.
   Why: Earlier proofs hold only the assumptions written into them. Feed each break back into invariants, BDD specs, and Liturgy Guard standing rules.

### Standing-rule check

1. Before a fix, draft the failing test and the mutation plan.
   Why: Novel bug classes escalate for a yes before coding starts. A standing rule that already covers the class may proceed.

2. Spend the 10–15 minutes of proof per PR.
   Why: That cost is smaller than debugging a bad merge after release.

MBT proves the implementation matches the model. Formal verification proves the model is sound against declared invariants. An oracle test compares output to a reference. Formal verification proves the property.

---

## Phase 7 — Thin end-to-end validation and subtraction

1. Watch a human session from empty state through the primary action, refresh, undo, and start over.
   Why: The product must work for a person on the real path.

2. Run an agent through the same contract.
   Why: CLI, MCP, API, or UI must stay deterministic, with clear errors and a clean handoff.

3. Check the result against Phase 0 metrics.
   Why: A working slice that misses the success measure does not earn more scope.

4. Delete unused code, dead stubs, and speculative features.
   Why: The next screen or feature waits until the current thin loop is solid.

---

## Done when

- [ ] Liturgy Guard project `init` ran once, or the existing guardrails were updated.
- [ ] Phase 0 five lines exist.
- [ ] BDD and blind TDD ran before implementation.
- [ ] Screen 1, the transition matrix, empty states, platform notes, and plumbing choices are recorded.
- [ ] Liturgy Guard mutation, coverage, and CRAP checks passed.
- [ ] Runtime error paths name `adaptate`.
- [ ] The Validation Phase entry artifact ran, including the standing-rule check.
- [ ] Phase 7 human, agent, and metric checks ran, and non-value work was cut.
- [ ] Full depth, when needed, came from the two docs named above.
