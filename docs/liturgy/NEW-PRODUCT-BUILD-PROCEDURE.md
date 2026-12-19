# New Product Build Procedure (Liturgy Workflow)

> **Generic SDLC core.** Lifecycle `P0 → P6 → V → P7` applies to CLIs, libraries, engines, APIs, services, protocols, and UIs. `P0` names the problem, actors (human ∪ agent), primary action, 1–3 metrics, and kill criteria. `P1` builds Surface_1 only (command, API, op, or screen) with bounded scope, a worked example, and BDD before code. `P2` adds Surface_{n+1} only when Surface_n demands it, with state machine `M` and a transition matrix. `P3` gives every zero or uninitialized state an actionable next step and a worked example. `P4` treats each target as native per OS, runtime, or form-factor and ships the primary target first. `P5` keeps flow separate from plumbing, keeps file count minimal, extracts an adapter only at the third caller, and leaves zero dead code. `P6` covers `adaptate` for error, offline, timeout, and partial failure, plus security/privacy, observability, versioning, and rollback. `V` is the Validation Phase between Building and Releasing. `P7` runs E2E for human and agent, checks `P0` metrics, and subtracts unused work.
>
> **Web/UI Reference Profile.** Screen 1 single-viewport, `desktop ⊥ tablet ⊥ mobile`, empty-view CTA, and a11y rules below are the Web/UI Reference Profile of that core.

A reusable, phase-by-phase build procedure for starting any new product and shipping every PR. Combines Peramanathan's core product-building principles (19 Dec 2026) with BDD, blind TDD, mutation testing, coverage, CRAP analysis, and standard engineering safeguards.

---

## Core Philosophy

- **Build from the primary action outward**, never from a full wireframe deck.
- **Plumbing serves the flow**, never the other way around.
- **Abstractions are earned by repetition**, never invented on Day 1.
- **Every view must pull the user forward**; dead-end empty states are the #1 failure mode.
- **Prove behavior before and after coding** — specs first, blind tests first, mutation-tested so green actually means something.
- **Validate end-to-end with both a human and an agent**, then ruthlessly cut what does not deliver value.

---

## Enforcement Architecture: Liturgy Workflow, Liturgy Guard & `adaptate`

This document is **not** the enforcement layer — it is the thinking order. Real enforcement lives in code, CI, and runtime boundaries below it:

1. **Liturgy Workflow (this document):** The product-design lifecycle — governs how we think, specify (BDD + blind TDD), and sequence any new build or feature.
2. **Liturgy Guard (in-repo, CI + pre-push):** Lives inside the repository and runs automatically on pre-push checks and CI on every PR — catching state-transition drift, logical mistakes, and weak tests via model-based tests, BDD/TDD suites, mutation testing, coverage, and CRAP analysis.
3. **`adaptate` (runtime layer):** Handles runtime errors gracefully via railway programming, choke-point detection, streaming support, and native module support, tuned for high-throughput agent streams.

**Rule of thumb:** Liturgy Workflow sets the sequence; Liturgy Guard and `adaptate` provide the real automated teeth below it. Never rely on stacking prose rules where a Liturgy Guard check, mutation test, model-based test, or `adaptate` boundary belongs.

---


- **Single-home wiring (Flow → Validation Entry Artifact → Guard):** Agents load **Liturgy Workflow** (`/workspace/ops/rules/NEW-PRODUCT-BUILD-PROCEDURE.md`). At the **Validation Phase** (between Building and Releasing), Flow points to its thin declarative entry artifact (`/workspace/ops/rules/liturgy-workflow-validation.md`) for layer names, symbols, and diagram. **Liturgy Guard** executes the CI checks Flow prescribes, and `adaptate` enforces runtime resilience. Layered Verification is owned by Flow — not a separate standalone skill or plugin.

## Default Build & PR Verification Loop: BDD → Blind TDD → Mutation, Coverage & CRAP

Every feature, bug fix, and PR follows this default loop across **Liturgy Workflow** (specification order) and **Liturgy Guard** (automated CI + pre-push enforcement):

1. **BDD (Before the feature — real user & agent use cases):**
   - Write real use cases as `Given / When / Then` specs *before* designing or coding the feature, translated directly into automated acceptance tests.
   - Specs describe observable behavior and intent (not implementation details) so a broken machine with a matching unit test cannot slip past.
2. **Blind TDD (Before implementation — invisible technical edge cases):**
   - Write tests for technical edge cases the user never sees (races, disconnects, boundary inputs, partial failures, idempotency, state-transition guards) *before* writing implementation code, blind to the source internals.
   - Red → Green → Refactor: confirm the test fails for the right reason before writing the minimal code to pass it.
3. **Mutation Testing (Prove the tests actually assert something):**
   - After the fix or feature passes, deliberately break the code in one small, meaningful way (or run the repo's mutation runner such as Stryker / `cargo-mutants`).
   - **Hard rule:** The test suite *must* turn red. If it stays green, the test was never asserting the behavior — strengthen the test before shipping.
4. **Coverage & CRAP Analysis (Complexity × Lack of Coverage):**
   - Measure line/branch coverage alongside **CRAP** (Change Risk Anti-Patterns: cyclomatic complexity vs. test coverage).
   - High-complexity, low-coverage functions are merge blockers: either simplify the code (cut branches) or add targeted tests until CRAP drops back within threshold.

---

## Phase 0 — Problem, Audience & Success Criteria *(Industry Baseline)*

Before opening a design tool or editor, write five lines:

1. **Problem statement:** One plain sentence describing the pain being solved.
2. **Primary users:** Name both the **human** user and (if applicable) the **agent** user, plus their environment.
3. **Single most frequent action:** The one action users will perform 80% of the time.
4. **Success & activation metrics (1–3 max):** Concrete signals that prove value (e.g., time to first completed artifact, % of sessions reaching a usable output, agent task completion rate).
5. **Kill / cut criteria:** What evidence would make you drop a feature or pivot before investing further.

---

## Phase 1 — Design-First Pass on Screen 1 Only

*Rule: Never jump ahead and design or build all screens at once.*

1. **Scope to Screen 1 only:** Center the entire first screen around the **single most frequent user action**.
2. **Design-first pass before coding:**
   - Optimize for simplicity, spacing rhythm, and alignment against existing elements.
   - Introduce as few new elements, controls, and concepts as possible.
   - Keep one clear focal point per view.
   - **Single-viewport discipline:** Fit every important interactive anchor within the first viewport without scrolling (reduce or reposition elements rather than stacking).
3. **Worked-out examples upfront:** Include realistic, interactive or inspectable examples right on Screen 1 so newcomers immediately see what a connected, finished result looks like before committing effort.
4. **Write Screen 1 BDD specs first:** Capture the primary user & agent flows as `Given / When / Then` scenarios before coding.

---

## Phase 2 — Demand-Driven Next Screen & Full Transition Matrix

*Rule: Screen 2 is forced into existence only by what Screen 1's primary action demands — never pre-drawn.*

Once Screen 1's primary action demands a second view, map **every transition** between the minimal screens before writing code:

| Transition | Question you must answer explicitly |
|---|---|
| **Forward commit** | What state is created and persisted when the user submits or commits? |
| **Page refresh / reload** | What survives a hard refresh vs. what cleanly resets? |
| **Go back / reset to start** | How does the user return to Screen 1 without losing context or leaving orphan state? |
| **Undo a committed choice** | Can the last committed action be reversed in one step cleanly? |
| **Start over with a different prompt/input** | How does the user pivot cleanly without stale state leaking from the prior attempt? |
| **Concurrent / repeated triggers** | What happens if the user double-clicks or fires a second action while the first is in flight? |

- Model non-trivial flows as an **explicit state machine** (states + transitions + guards), not scattered boolean flags, backed by **Liturgy Guard** checks, model-based tests, BDD scenarios, and blind TDD edge-case tests.

---

## Phase 3 — Empty States & Forward Momentum

*Rule: Empty states are the biggest risk in any new product.*

1. **One unmistakable next step:** On every empty view or transition point, place **one** highly visible hint or action — using deliberate color and placement — that grabs attention and moves the user forward (e.g., `"Connect ACP"` on an empty canvas).
2. **Zero dead ends:** Never show a blank white box, generic "No items yet", or passive placeholder with no immediate action.
3. **Show the connected outcome:** Pair the primary CTA with a worked-out example or preview so the user understands *why* taking that step pays off.

---

## Phase 4 — Platform-Specific Treatment (Not 1:1 Responsive)

*Rule: Treat desktop, tablet, and mobile as distinct surfaces using each device's strengths — not a one-to-one responsive squeeze.*

- **Desktop:** Pointer precision, keyboard shortcuts, spatial layout, rich ambient/background context where space permits.
- **Tablet:** Pen/touch ergonomics, clean split or focused canvas, generous touch targets.
- **Mobile:** Thumb-first, single-action flows, stripped-down chrome — defer or drop secondary desktop panels instead of cramming them into narrow stacks.
- Ship the primary target platform cleanly first; give secondary platforms intentional treatment rather than broken responsive shrinkage.

---

## Phase 5 — Separate UI Flow from Technical Plumbing (Zero Upfront Abstractions)

*Rule: Keep UI flow decisions completely separate from storage, transport, and background processes. Plumbing serves the flow.*

1. **Choose plumbing that matches real artifact sizes and lifecycles:**
   - Do not force large or binary agent artifacts/images into `localStorage` (quota-limited and fragile). Link to local file storage or cloud object storage when artifacts outgrow browser storage.
   - Keep background processes (runners, SSE streams, workers) decoupled from UI components so UI transitions stay clean and cancelable.
2. **Start with as few files as possible:**
   - Write direct, concrete code first. No generic repositories, plugin buses, or premature interfaces.
3. **Let abstractions emerge from real pressure (Rule of Three):**
   - Example evolution:
     1. Start with one concrete `localStorage` module.
     2. When local file persistence is actually needed, add a concrete filesystem module.
     3. Only when a third backend (or shared caller pressure) appears, extract a thin `StorageAdapter` interface with concrete adapters (`local`, `R2`, `S3`).
   - Prefer clean seams that are easy to delete over speculative frameworks.

---

## Phase 6 — Engineering Hardening Checklist *(Liturgy Guard + `adaptate`)*

Before putting the thin slice in front of real users or external agents, close these standard gaps:

1. **Mutation Testing, Coverage & CRAP Check (Liturgy Guard):**
   - Every changed module passes BDD + blind TDD tests, survives a deliberate mutation probe (test goes red when broken), and stays within coverage and CRAP thresholds.
2. **Error, Offline, Timeout & Partial-Failure States (`adaptate`):**
   - Route streaming and runtime error paths through `adaptate` (railway programming, choke-point detection, native streaming support) so high-throughput agent streams fail cleanly without wedging UI controls.
   - Every network call, storage write, and background process must provide retry, cancel, and preservation of user input.
3. **Accessibility (a11y):**
   - Full keyboard navigation for the core flow and visible focus rings.
   - Predictable focus management across view transitions and modals.
   - Sufficient color contrast in both light and dark modes; honor `prefers-reduced-motion`.
4. **Security, Privacy & Secret Hygiene:**
   - Keep credentials, tokens, personal data, and real machine hostnames out of client bundles, public repos, and logs.
   - Check destructive or external agent actions behind explicit user confirmation.
5. **Lightweight Observability:**
   - Log or time the core user/agent action and failure modes so you can see where runs stall without guessing.
6. **Versioning, Release & Rollback:**
   - Define how state/data schemas version (so saved artifacts don't break on upgrades), keep changes behind small reversible PRs, and know the exact rollback step before any public release.

---

## Validation Phase — Layered Verification *(Between Building and Releasing)*

> **Single Home:** Owned by **Liturgy Workflow** (not a separate standalone skill or plugin). Agents load Flow; Flow points to the entry artifact below (`/workspace/ops/rules/liturgy-workflow-validation.md`) for layer names, symbols, and diagram; **Liturgy Guard** executes the CI checks Flow prescribes.

### Entry Artifact (Declarative Spec & Compact Diagram)

```mermaid
flowchart LR
  G[Check R] --> B[BDD] --> T[TDD] --> M[MBT] --> P[PBT] --> U[Mutation] --> F[Formal] --> A[adaptate] --> RC[RC Chaos/Pen] --> Prod[Prod]
  I[Invariants I, Model M] -.-> F & M
  RC -.->|break f| I & G & B
```

- **Architecture:** `Liturgy Workflow` (spec order) · `Liturgy Guard` (CI) · `adaptate` (runtime). **Domain:** `C, M, S(M), I, R, RC, P`.
- **Check:** `Check(b) ⇔ (b ∈ R) ∨ Yes(Peramanathan, {t_fail, δ_plan})` — novel bug class escalates before fix.
- **Layers:** `1. BDD: Spec(u) ≺ C` · `2. TDD: T_blind(e) ≺ C` · `3. MBT: ∀π ∈ Paths(M): C(π) ≡ M(π)` · `4. PBT: ∀x ~ D_rand: I(C(x))` · `5. Mutation: ∀δ ∈ Δ(C): T(C) = pass ⇒ T(C ⊕ δ) = fail (+ coverage, CRAP)` · `6. Formal: ∀s ∈ S(M): I(s)` (`Weight_review(I) = Weight_review(M)`) · `7. RC: Ψ(RC) = Chaos(RC) ∧ PenTest(RC) ⇒ RC → P` (`f ↦ I', Spec', R'`).
- **Stately = ∅:** `Export(M_src → chart) ∧ Diff(chart, chart_HEAD) ∧ Inventory_src(M_src)` (source AST, not XState runtime).
- **Tradeoff:** `τ_proof = 10–15 min / PR ≪ τ_debug(bad merge)`.

### Detailed Reference


Every build and PR runs through seven stacked proof layers across **Liturgy Workflow** (specification and reviewable artifacts), **Liturgy Guard** (automated pre-push and CI enforcement), and **Release Candidate Verification** across alpha, beta, and release-candidate builds before anything promotes to production. Each layer catches a class of failure the others cannot.

```mermaid
flowchart TB
  check["Standing-Rule Check<br/>Draft failing test + mutation plan<br/>Standing rule covers class -> proceed | Novel bug -> owner yes"]
  l1["1. BDD — Given/When/Then specs<br/>Proves observable user & agent intent"]
  l2["2. Blind TDD — Invisible edge-case tests<br/>Proves technical boundaries before coding"]
  l3["3. MBT — Model-Based Testing<br/>Proves implementation follows state machine model"]
  l4["4. PBT — Property-Based Testing<br/>Empirical random-input stress on invariants"]
  l5["5. Mutation Testing (+ Coverage & CRAP)<br/>Proves tests actually fail when code breaks"]
  l6["6. Formal Verification<br/>Mathematical proof that model satisfies declared invariants"]
  inv["Reviewable Artifacts (equal weight)<br/>Statechart + Explicit Invariant List"]
  rt["adaptate Runtime Layer<br/>Railway errors, choke-point detection, native streaming"]
  l7["7. Release Candidate Verification — Alpha / Beta / RC<br/>Monkey/chaos testing + pen testing on RC (territory vs. map)"]
  prod["Production Release<br/>Promoted only after RC is stable"]

  check --> l1 --> l2 --> l3 --> l4 --> l5 --> l6 --> rt --> l7 --> prod
  inv -.->|"defines what is proved"| l6
  inv -.->|"guards against silent gaps"| l3
  l7 -.->|"feeds breaks back as new invariants"| inv
  l7 -.->|"feeds breaks back as new BDD specs"| l1
  l7 -.->|"feeds breaks back into Liturgy Guard standing rules"| check
```

### The Seven Proof Layers

1. **BDD (Behavior-Driven Development):** Real user and agent use cases are written as `Given / When / Then` specifications before the feature is built and translated directly into automated acceptance tests. BDD exists to anchor the build to observable product intent rather than internal code structure. It solves what lower-level tests cannot: preventing a technically passing implementation from solving the wrong user problem or drifting from agreed behavior.

2. **TDD (Blind Test-Driven Development):** Tests for technical edge cases the user never sees — race conditions, mid-stream disconnects, boundary inputs, partial failures, and idempotency — are written before the implementation and blind to the source code. Blind TDD exists to force clear interfaces and prevent confirmation-bias tests tailored to whatever code was already written. It solves invisible internal failure modes that high-level BDD scenarios are too coarse to exercise.

3. **MBT (Model-Based Testing):** Model-based testing walks every path and transition sequence the state machine model allows against the running code. It exists to verify that the live implementation never diverges from the designed statechart as features evolve. It solves multi-step state-transition drift and sequence bugs that isolated unit tests miss because hand-written tests rarely cover every path combination.

4. **PBT (Property-Based Testing):** Property-based testing throws large volumes of generated, randomized inputs at the code to stress-test declared invariants, shrinking any failure to a minimal counterexample. It exists to uncover weird input shapes, encoding edge cases, and unexpected interactions that humans never think to hand-write. It is empirical rather than exhaustive, solving the blind spot of hand-picked example inputs without requiring a full formal model of every data helper.

5. **Mutation Testing (+ Coverage & CRAP Analysis):** After a fix or feature turns green, the code is deliberately broken in one small, meaningful way (manually or via a mutation runner such as Stryker or `cargo-mutants`); the test suite must turn red, or the test was never asserting the behavior. Paired with branch coverage and CRAP analysis (cyclomatic complexity vs. coverage), it exists to test the tests themselves. It solves the silent false-green trap where high coverage numbers hide weak or tautological assertions.

6. **Formal Verification:** Formal verification mathematically proves that declared invariants hold across every reachable state of the model — with no sampling, no heuristics, and no comparison against a test run. It exists to eliminate whole classes of deadlocks, impossible states, and protocol violations before code ever ships. It solves the soundness gap that empirical tests cannot close: proving properties hold universally rather than only on the paths or inputs you happened to execute.

7. **Release Candidate Verification (Alpha, Beta & RC Stages):** Rigorous verification runs against the alpha, beta, and release-candidate builds — never against live production — combining monkey and chaos testing that throws random, extreme, and malformed inputs at the release candidate with security pen testing, then feeding every failure directly back into the invariant list, BDD specs, and Liturgy Guard as new standing rules; only after the release candidate is stable does it promote to production. It exists because of the map-versus-territory gap: earlier proofs (MBT, PBT, and formal verification) are only as good as the assumptions encoded in them, and the deployed release candidate is where unencoded real-world assumptions surface before real users hit them. It solves what unit, model, and formal layers alone cannot — discovering environment interactions, extreme input failures, and security exposures nobody imagined upfront, and permanently turning each discovered gap into an automated pre-merge proof on every future PR.

### Key Distinctions & Critical Caveat

- **MBT vs. Formal Verification:** MBT proves the **implementation matches the model**; formal verification proves the **model itself is sound** against the invariants you declared.
- **Oracle test vs. Formal Verification:** An oracle test compares actual output to a reference; formal verification proves properties outright — related in spirit, different in mechanism.
- **Critical caveat — missed invariants are silent:** Formal verification only proves what you write down; any invariant you forget to declare is never checked. Therefore, **the invariant list is itself a first-class reviewable artifact carrying the same review weight as the statechart**.

### Standing-Rule Check & Accepted Tradeoff

- **Standing-rule check (before any fix begins):** Before writing a fix, the agent drafts the failing test and mutation plan and posts it to Peramanathan for a yes, unless a standing rule already covers that class of bug. **Novel bugs always escalate** before coding starts.
- **Accepted tradeoff:** Spending **10–15 minutes of proof per PR** is an explicit, accepted cost — far cheaper than spending hours debugging a bad merge in production.

---


## Phase 7 — Thin End-to-End Validation & Ruthless Subtraction

*Rule: Build end-to-end with limited features first, validate against reality, and cut everything that does not earn its keep.*

Run the complete end-to-end slice against three tests:

1. **Does it work for a human?** Watch a real session from cold start (empty state) through the primary action, refresh, undo, and start-over.
2. **Does it work for an agent?** Run a real agent through the same contract (CLI / MCP / API / UI) and verify determinism, clear errors, and clean handoff.
3. **Does it bring measurable value?** Check against Phase 0's success metrics.

**Then subtract:**
- Delete unused code, dead stubs, and speculative features immediately (never silence or park them).
- Only add the next feature or screen after the current thin loop is proven solid.

---

## Open SDLC Upgrades *(Remaining Gaps to Close)*

Automated rule enforcement is already covered by **Liturgy Guard** (pre-push + CI + model-based tests + BDD/TDD + mutation/coverage/CRAP) and **`adaptate`** (runtime railway/choke-point/streaming layer). Three open items remain to harden this procedure further:

1. **Evidence-first verification path:** Build one deterministic app-driving CLI and feature map per repo so agents launch the app, reach a feature, and return agreed-upon proof (trace, video, or screenshot) before and after every fix.
2. **Formal verification & reviewable statecharts in Phase 2:** Require formal model checks (`verify:formal` / TLA+ / Alloy / Kani) and visual statecharts alongside screenshots for state-heavy flows.
3. **Post-release verification loop:** After shipping, verify that fixes held under real usage and fold any recurrence back into Liturgy Guard checks or `adaptate` boundaries.

---

## New Build & PR Quick-Start Checklist (Run at Day 0 & Every PR)

- [ ] **Phase 0:** Problem, human + agent users, primary action, 1–3 metrics, and kill criteria written.
- [ ] **BDD + Blind TDD:** Real user/agent `Given / When / Then` specs and blind technical edge-case tests written *before* implementation.
- [ ] **Phase 1:** Design-first pass done for **Screen 1 only**; fits in first viewport; worked-out examples included.
- [ ] **Phase 2:** Next screen derived from Screen 1's demand; transition matrix (refresh, back/reset, undo, start over, double-submit) mapped into explicit state machines backed by Liturgy Guard.
- [ ] **Phase 3:** Every empty state has **one** high-visibility CTA/hint pulling the user forward.
- [ ] **Phase 4:** Primary platform designed natively; mobile/tablet differences noted (no forced 1:1 squeeze).
- [ ] **Phase 5:** Flow separated from plumbing; storage fits artifact sizes; minimal files, zero upfront abstractions.
- [ ] **Phase 6:** Mutation check killed (deliberate break turns test red), coverage + CRAP within threshold, runtime error/streaming paths routed through `adaptate`, a11y + privacy + schema versioning checked.
- [ ] **Phase 7:** End-to-end thin slice tested with both a human and an agent; non-value features cut before expanding scope.
