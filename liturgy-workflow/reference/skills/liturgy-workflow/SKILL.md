---
name: liturgy-workflow
description: Project init, Phases 0-7, Validation Phase, Liturgy Guard, adaptate, docs/liturgy/NEW-PRODUCT-BUILD-PROCEDURE.md, and docs/liturgy/liturgy-workflow-validation.md.
---

# Liturgy Workflow

Workflow := thinking order for Phases 0-7 and V.
Liturgy Guard := CI + pre-push enforcement. `adaptate` := runtime enforcement.
Home := {docs/liturgy/NEW-PRODUCT-BUILD-PROCEDURE.md, docs/liturgy/liturgy-workflow-validation.md}.
DefaultSkill := {liturgy-workflow}. Forest build from prompts/refresh.prompt.md is optional.
V ⊂ this skill. Order := Init → P0 → P1 → P2 → P3 → P4 → P5 → P6 → V → P7.

## Liturgy Guard Project init Contract

Init(Repo) → (Layout, PkgScripts[10], GuardScripts, CI, Improvements).
1. Read extant stack files. Placement follows Repo.
2. Layout := docs/liturgy-guard-placement.md ∧ docs/invariants.md ∧ tests/{bdd,tdd,mbt,pbt}/ = tests/bdd/ ∧ tests/tdd/ ∧ tests/mbt/ ∧ tests/pbt/.
3. Keep an existing test tree. Move a test only when its layer is clear.
PkgScripts[10] := {liturgy:bdd, liturgy:tdd, liturgy:mbt, liturgy:pbt, liturgy:mutate, liturgy:coverage, liturgy:crap, liturgy:formal, liturgy:rc, liturgy:guard}.
4. Bind PkgScripts[10] in the repo package manager or task runner. Stack syntax stays in Repo.
GuardScripts := scripts/liturgy-guard*.sh ∧ pre-push(liturgy:guard).
5. Dispatch order: bdd, tdd, mbt, pbt, mutate, coverage, crap, formal, rc, drift.
6. Drift fails when a declared transition or invariant has no test in tests/mbt/ or tests/pbt/.
Missing layer ∨ empty layer ⇒ exit ≠ 0. ∅ ≠ pass.
CI := .github/workflows/liturgy-guard.yml on every pull request.
Improvements := {dead code, missing invariants, adaptate error seams, flaky tests} × file names.
Init writes files. A prose plan does not finish Init.

## Lifecycle P0 → P6 → V → P7

P0 := (problem, actors_{human∪agent}, action*, metrics[1..3], kill).
P1 := Surface_1 only (primary entry: command, API, op, or screen) ∧ bounded scope ∧ worked example ∧ BDD ≺ code.
P2 := Surface_{n+1} only when Surface_n demands it ∧ state machine M ∧ transition matrix.
P3 := ∀ zero/uninitialized state: actionable next step ∧ worked example.
P4 := target_i ⊥ target_j (native per OS, runtime, or form-factor). Ship primary target first.
P5 := flow ≠ plumbing ∧ |files| minimal ∧ adapter only at 3rd caller ∧ zero dead code.
P6 := adaptate(error, offline, timeout, partial) ∧ security/privacy ∧ observability ∧ versioning ∧ rollback.
V := Validation Phase between Building and Releasing.
P7 := E2E(human ∧ agent) ∧ metrics(P0) ∧ subtract unused work.
Ref(Web/UI) := docs/liturgy/NEW-PRODUCT-BUILD-PROCEDURE.md (single-viewport Screen 1, desktop ⊥ tablet ⊥ mobile, empty-view CTA, a11y).
Loop := BDD ≺ design ≺ code; T_blind ≺ implementation; red then green; mutate; coverage; CRAP.
Depth := docs/liturgy/NEW-PRODUCT-BUILD-PROCEDURE.md.

## Validation Phase V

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
**Tradeoff:** `τ_proof = 10–15 min / PR ≪ τ_debug(bad merge)`. **Full Procedure:** `docs/liturgy/NEW-PRODUCT-BUILD-PROCEDURE.md`
