# Generic SDLC core

Stop retrofitting one-by-one human PR review onto agent output. Encode engineering judgment into the **environment** — codebase, checks, tools, and runtime boundaries — so tomorrow's agents inherit every fix automatically without remembering a chat correction.

Adapted from Grok Build's [Reinventing the SDLC around superintelligence](https://grok.com/news/reinvent-the-sdlc-around-superintelligence) (14 Dec 2026) with local enforcement tweaks. Like a commercial kitchen rather than a line-by-line inspection desk, quality holds at scale because the station, tools, and checks shape every dish. Lifecycle `Init → P0 → P6 → V → P7` applies to CLIs, libraries, engines, APIs, services, workers, protocols, and UIs for dual actors (`human ∪ agent`). Application profiles live beside this file.

## The inverted pyramid of constraints

Carry recurring judgment as low as possible — never rely on prose where code, CI, or a runtime boundary belongs:

| Tier | Mechanism | Strength & local tweak |
|---|---|---|
| **L0 (hard stop)** | Key custody & signed approvals | Below the pyramid. Irreversible or external actions require explicit signed human approval; never entrusted to an agent or prose alone. |
| **Tier 1 — Codebase & APIs** | Architecture, types, clean seams | Broadest leverage. The codebase is agent memory (a fast-growing bonsai). Agents copy what they read — including lint suppressions (`eslint-disable`, `#[allow(...)]`), which spread like viruses. Fix the source example first before adding a rule; delete anti-patterns and lock them out in CI. |
| **Tier 2 — Static analysis, CI & checked routes** | Liturgy Guard + Workflow Liturgy | Lints, compilers, BDD/TDD/MBT/PBT, mutation, coverage/CRAP, bidirectional drift, and **Workflow Liturgy lifting skills from prose into checked route tables** (`rules/*.tsv`, `index_hash`). |
| **Tier 3 — Formal & runtime verification** | Model proofs + `adaptate` | Bounded model checkers and proof assistants (Kani, TLA+, Alloy, P, Lean, Verus, CBMC) on state-heavy flows, **compact hand-owned regional Intent Specs + auto-generated Graph Snapshots (`diffGraph`, `Stately = ∅`)**, seeded-fault proofs, and `adaptate` runtime boundaries. |
| **Tier 4 — Prose** | Rules, skills, `AGENTS.md` | Advice only; advice can be ignored. **Ablate rules** (`check.py ablate` / evals): turn a rule off, rerun, delete if nothing changes; declare bankruptcy when rules go stale or contradict. |
| **Tier 5 — Human review comments** | One-off PR feedback | Narrowest tip. Every recurring correction must be promoted into Tier 1–3 so no engineer repeats it twice. |

## Core philosophy

- **Codebase as memory (bonsai):** prune copied workarounds and suppressions continuously; keep the desired pattern easiest to find.
- **Hands and eyes (evidence before the fix):** without running the software and inspecting output, an agent is a brain in a vat. Give agents a small driving CLI and feature map, and specify the convincing evidence before coding.
- **Build from the primary action outward**; plumbing serves the flow.
- **Abstractions are earned by repetition** (rule of three); leave zero dead code.
- **Every zero-state must pull the operator forward**; dead ends are the #1 failure mode.
- **Prove behavior before and after coding**: specs first, blind tests first, mutation-tested so green means the suite actually asserts.
- **Validate end-to-end with both a human and an agent**, then cut what does not deliver value.

## Enforcement

**Liturgy Workflow** sets the thinking order and checked skill routes. **Liturgy Guard** executes pre-push and CI checks (`liturgy-report.v1`). **`adaptate`** enforces runtime resilience.

Default loop on every feature, fix, and pull request:

1. **Check `R`.** Before coding a fix, draft the failing test and mutation plan. Escalate novel bug classes before editing unless a standing rule already covers them.
2. **BDD.** Write `Given / When / Then` specs for observable human and agent use before design or code.
3. **Blind TDD.** Write tests for invisible edges (races, disconnects, bounds, partial failure, idempotency, transition guards) before implementation, blind to internals. Confirm red, then write minimal code.
4. **Mutation.** Deliberately perturb the code (or run the repo's AST/mutation runner). The suite must turn red — zero surviving mutants.
5. **Coverage and CRAP.** High complexity with low coverage blocks merge: cut branches or add targeted tests.

## Phase 0 — Problem, actors, metrics, kill criteria, and evidence

Write six lines before opening an editor:

1. **Problem statement:** one plain sentence.
2. **Primary actors:** `human ∪ agent`, plus their target environment.
3. **Single most frequent action** (the 80% path).
4. **Success and activation metrics (1–3).**
5. **Kill / cut criteria.**
6. **Upfront evidence:** the exact artifact that proves the slice works (fixtures, traces, video, screenshots, `liturgy-report.v1`).

## Phase 1 — Primary surface first (`Surface_1`)

Build `Surface_1` only: the primary command, API, op, or screen. Bound the scope. Include a worked example. Write BDD specs before code. Build **one deterministic verification path** (driving CLI + feature map) so an agent unfamiliar with the repo can launch it, reach `Surface_1`, and capture the agreed evidence without human mediation. Never design or build every surface at once.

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

Model non-trivial flows as an explicit state machine `M` (states + transitions + guards), backed by Liturgy Guard, MBT, BDD, and blind TDD.

**Intent Spec vs. Graph Snapshot (no self-parity trap, no Cartesian toil):**
- Keep a **compact hand-owned regional Intent Spec** (`liturgy-intent.v1`) declaring rules per region, guards, forbidden predicates, and behavioral invariants. Never auto-generate it from code — otherwise a broken machine validates itself.
- Pair it with an **auto-generated committed Graph Snapshot** (`graph-export.v1`, e.g., `liturgy:snapshot`) so every PR prints a compact `diffGraph` (`+state / -state / +edge / -edge`) alongside a reviewable visual statechart (`Stately = ∅`).
- Intentional flow change: edit the regional intent rule → update the machine → regenerate the snapshot.

## Phase 3 — Zero-state / first-use contract

Every zero or uninitialized state names one actionable next step and a worked example. No blank dead end. Pair the next step with the connected outcome.

## Phase 4 — Native target environments

Treat each OS, runtime, or form-factor as a native target (`target_i ⊥ target_j`). Ship the primary target first. Give secondary targets intentional treatment instead of a broken squeeze.

## Phase 5 — `flow ≠ plumbing` + bonsai pruning

Keep flow decisions separate from storage, transport, and background work.

1. Choose plumbing that matches artifact size and lifecycle.
2. Start with as few files as possible; write direct concrete code first.
3. Extract an adapter only at the third caller (rule of three); prefer seams that are easy to delete.
4. Actively prune copied workarounds and suppressions before they spread as agent templates.
5. Leave zero dead code.

## Phase 6 — Hardening

Before a thin slice meets real users or external agents:

1. Mutation, coverage, and CRAP stay inside Liturgy Guard thresholds.
2. `adaptate(error, offline, timeout, partial)`: retry with budget, cancel in-flight work, and preserve input on network, storage, and background paths.
3. Security, privacy, and L0 approvals: keep credentials, tokens, personal data, and real machine names out of bundles, public repos, and logs. Gate destructive or external actions behind explicit confirmation (or signed approval where required).
4. Observability: log or time the core action and its failure modes (latency, reject reason, retries, dead-letter).
5. Versioning and rollback: version state schemas, keep changes in small reversible PRs, and name the rollback step before release.

## Validation Phase `V`

`V` sits between Building and Releasing. Load [validation.md](validation.md) for layer names, symbols, and the diagram. Liturgy Guard executes the CI checks: `Check R → BDD → TDD → MBT → PBT → Mutation → Formal → adaptate → RC → Prod`.

- **MBT vs. Formal:** MBT proves the implementation matches `M`. Formal verification proves `M` is sound against declared invariants.
- **Independent oracle + seeded faults:** verify live transitions against the hand-owned Intent Spec, and prove seeded faults (dropped transition, dead end, unreachable state, duplicate event, wrong target, dropped guard, regression invariants) turn red.
- **Bidirectional drift:** fail both when a declared invariant/transition lacks a **passing** executed test and when a code state, enum variant, or event is missing from `docs/invariants.md`.
- **Equal review weight:** a missed invariant is silent, so `Weight_review(I) = Weight_review(M)`.

## Phase 7 — Trusted feedback loop, E2E & subtraction

Start with a loop small enough to trust: `report → reproduce → fix + evidence → post-release verify`.

1. **Human:** cold start through the primary action, reload, undo, and start-over.
2. **Agent:** the same contract (CLI / MCP / API / UI) with determinism, clear errors, and clean handoff.
3. **Metrics:** check Phase 0 signals.
4. **Promote recurring fixes into Tier 1–3:** turn every recurring failure or RC break into a codebase/API fix, invariant `I'`, BDD spec `Spec'`, Liturgy Guard standing rule `R'`, or `adaptate` boundary — never just a review comment or another paragraph of prose.
5. **Ablate and subtract:** turn off stale rules or skills (`check.py ablate` / evals), drop anything showing zero delta, and delete unused code, dead stubs, and speculative features before expanding scope.

## Open upgrades

1. **Evidence-first verification path:** one deterministic app-driving CLI and machine-readable feature map per product repo (Stage 2).
2. **Automated rule/skill ablation pipeline:** eval-driven ablation feeding `selection.tsv` and flagging zero-delta rules for removal (Stage 4).
3. **Post-release ingestion loop:** `report → reproduce → failing-spec queue → Ensembly record → Visualizer L6 surface` closing Stage 5 back into Stage 1.
