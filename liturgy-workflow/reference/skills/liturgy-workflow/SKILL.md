---
name: liturgy-workflow
description: Project init, Phases 0-7, Validation Phase, Liturgy Guard, adaptate, references/, and overlays/visualizer/.
---

# Liturgy Workflow

Workflow := thinking order for Phases 0-7 and V.
Liturgy Guard := CI + pre-push enforcement. `adaptate` := runtime enforcement.
Home := {references/, overlays/visualizer/}.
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

```mermaid
flowchart LR
  Init --> P0 --> P1 --> P2 --> P3 --> P4 --> P5 --> P6 --> V --> P7
  P1 --- S1["Surface_1"]
  P2 --- Sn["Surface_n+1 + M"]
  P3 --- Z["zero-state"]
  P4 --- N["native targets"]
  P5 --- F["flow ≠ plumbing"]
  P6 --- A["adaptate hardening"]
  V --- Val["Validation Phase V"]
  P7 --- E["E2E + subtraction"]
```

P0 := (problem, actors_{human∪agent}, action*, metrics[1..3], kill).
P1 := Surface_1 only (primary entry: command, API, op, or screen) ∧ bounded scope ∧ worked example ∧ BDD ≺ code.
P2 := Surface_{n+1} only when Surface_n demands it ∧ state machine M ∧ transition matrix.
P3 := ∀ zero/uninitialized state: actionable next step ∧ worked example.
P4 := target_i ⊥ target_j (native per OS, runtime, or form-factor). Ship primary target first.
P5 := flow ≠ plumbing ∧ |files| minimal ∧ adapter only at 3rd caller ∧ zero dead code.
P6 := adaptate(error, offline, timeout, partial) ∧ security/privacy ∧ observability ∧ versioning ∧ rollback.
V := Validation Phase between Building and Releasing.
P7 := E2E(human ∧ agent) ∧ metrics(P0) ∧ subtract unused work.
Loop := BDD ≺ design ≺ code; T_blind ≺ implementation; red then green; mutate; coverage; CRAP.
Depth := references/sdlc-core.md. Profile := references/{web-ui,cli-library,service-api}.md.

## Validation Phase V

```mermaid
flowchart LR
  G[Check R] --> B[BDD] --> T[TDD] --> M[MBT] --> P[PBT] --> U[Mutation] --> F[Formal] --> A[adaptate] --> RC[RC Chaos/Pen] --> Prod[Prod]
  I[Invariants I, Model M] -.-> F & M
  RC -.->|break f| I & G & B
```

Entry artifact := references/validation.md. Full procedure := references/sdlc-core.md.

## References

- Generic SDLC: [references/sdlc-core.md](references/sdlc-core.md)
- Validation Phase: [references/validation.md](references/validation.md)
- Web/UI: [references/web-ui.md](references/web-ui.md)
- CLI / library / engine: [references/cli-library.md](references/cli-library.md)
- Service / API / worker: [references/service-api.md](references/service-api.md)

## Worked Overlay

Init result on a real Web/UI + runner + SDK project: [overlays/visualizer/](overlays/visualizer/).
