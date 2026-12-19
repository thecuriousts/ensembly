---
name: liturgy-workflow
description: >-
  Runs Liturgy Workflow for a new product build: Phases 0-7, BDD, blind TDD,
  and the Validation Phase of layered verification between Building and
  Releasing. Use for a new product build, layered verification, Screen 1
  design, or a PR that must prove behavior before release. Points to
  docs/liturgy/NEW-PRODUCT-BUILD-PROCEDURE.md and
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
Phase 0 → 1 → 2 → 3 → 4 → 5 → 6 → Validation Phase → Phase 7
```

**Mission:** Start a product from the primary action, prove behavior, then cut what does not earn its keep.

---

## When to use / skip

| Use | Skip |
|-----|------|
| New product build, first screen, or first thin slice | A one-line typo with a known path |
| Layered verification between Building and Releasing | A Liturgy Guard CI failure with no product-build question |
| A PR that needs BDD, blind TDD, mutation, coverage, and CRAP | Runtime stream repair that belongs only to `adaptate` |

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

- [ ] Phase 0 five lines exist.
- [ ] BDD and blind TDD ran before implementation.
- [ ] Screen 1, the transition matrix, empty states, platform notes, and plumbing choices are recorded.
- [ ] Liturgy Guard mutation, coverage, and CRAP checks passed.
- [ ] Runtime error paths name `adaptate`.
- [ ] The Validation Phase entry artifact ran, including the standing-rule check.
- [ ] Phase 7 human, agent, and metric checks ran, and non-value work was cut.
- [ ] Full depth, when needed, came from the two docs named above.
