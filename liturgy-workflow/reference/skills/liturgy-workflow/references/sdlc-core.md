# Generic SDLC core

Lifecycle `P0 → P6 → V → P7` applies to CLIs, libraries, engines, APIs, services, workers, protocols, and UIs. Application profiles live beside this file. This file holds the generic engineering substance only.

## Core philosophy

- Build from the primary action outward.
- Plumbing serves the flow.
- Abstractions are earned by repetition.
- Every zero-state must pull the operator forward.
- Prove behavior before and after coding: specs first, blind tests first, mutation-tested so green means the suite asserts.
- Validate end-to-end with both a human and an agent, then cut what does not deliver value.

## Enforcement

Liturgy Workflow is the thinking order. Liturgy Guard runs CI and pre-push checks. `adaptate` enforces runtime resilience. Do not stack prose where a Guard check, mutation test, model-based test, or `adaptate` boundary belongs.

Default loop on every feature, fix, and pull request:

1. **BDD.** Write `Given / When / Then` specs for observable human and agent use before design or code.
2. **Blind TDD.** Write tests for invisible edges (races, disconnects, bounds, partial failure, idempotency, transition guards) before implementation. Confirm red, then write the minimal code.
3. **Mutation.** After green, break the code in one meaningful way. The suite must turn red.
4. **Coverage and CRAP.** High complexity with low coverage blocks merge: cut branches or add targeted tests.

## Phase 0 — Problem, actors, metrics, kill criteria

Write five lines before opening an editor:

1. Problem statement: one plain sentence.
2. Primary actors: human and, when applicable, agent, plus environment.
3. Single most frequent action.
4. Success and activation metrics (1–3).
5. Kill / cut criteria.

## Phase 1 — Primary surface first (`Surface_1`)

Build `Surface_1` only: the primary command, API, op, or screen. Bound the scope. Include a worked example. Write BDD specs before code. Never design or build every surface at once.

## Phase 2 — Demand-driven expansion (`Surface_{n+1}`) + model `M`

Add `Surface_{n+1}` only when `Surface_n` demands it. Map every transition before code:

| Transition | Question |
|---|---|
| Forward commit | What state is created and persisted? |
| Reload | What survives a restart vs what resets? |
| Back / reset | How does the operator return without orphan state? |
| Undo | Can the last committed action reverse in one step? |
| Start over | How does a new input avoid stale state? |
| Concurrent triggers | What happens if a second action fires while the first is in flight? |

Model non-trivial flows as an explicit state machine `M` (states + transitions + guards) and a transition matrix, backed by Liturgy Guard, MBT, BDD, and blind TDD.

## Phase 3 — Zero-state / first-use contract

Every zero or uninitialized state names one actionable next step and a worked example. No blank dead end. Pair the next step with the connected outcome.

## Phase 4 — Native target environments

Treat each OS, runtime, or form-factor as a native target (`target_i ⊥ target_j`). Ship the primary target first. Give secondary targets intentional treatment.

## Phase 5 — `flow ≠ plumbing`

Keep flow decisions separate from storage, transport, and background work.

1. Choose plumbing that matches artifact size and lifecycle.
2. Start with as few files as possible. Write direct concrete code first.
3. Extract an adapter only at the third caller (rule of three). Prefer seams that are easy to delete.
4. Leave zero dead code.

## Phase 6 — Hardening

Before a thin slice meets real users or external agents:

1. Mutation, coverage, and CRAP stay inside Liturgy Guard thresholds.
2. `adaptate(error, offline, timeout, partial)`: retry, cancel, and preserve input on network, storage, and background paths.
3. Security and privacy: keep credentials, tokens, personal data, and real machine names out of bundles, public repos, and logs. Destructive or external actions need explicit confirmation.
4. Observability: log or time the core action and its failure modes.
5. Versioning and rollback: version state schemas, keep changes in small reversible pull requests, and name the rollback step before release.

## Validation Phase `V`

`V` sits between Building and Releasing. Load [validation.md](validation.md) for layer names, symbols, and the diagram. Liturgy Guard executes the CI checks. Layers: Check `R` → BDD → TDD → MBT → PBT → Mutation → Formal → `adaptate` → RC → Prod.

MBT proves the implementation matches `M`. Formal verification proves `M` is sound against declared invariants. A missed invariant is silent, so the invariant list carries the same review weight as the model.

## Phase 7 — Human + agent E2E + subtraction

1. Human: cold start through the primary action, reload, undo, and start-over.
2. Agent: the same contract (CLI / MCP / API / UI) with determinism, clear errors, and clean handoff.
3. Metrics: check Phase 0 signals.

Then subtract unused code, dead stubs, and speculative features. Add the next surface only after the current thin loop is solid.

## Open upgrades

1. Evidence-first verification: one deterministic driver and feature map per repo.
2. Formal checks and reviewable statecharts in Phase 2 for state-heavy flows.
3. Post-release loop: fold recurrence back into Liturgy Guard or `adaptate`.
