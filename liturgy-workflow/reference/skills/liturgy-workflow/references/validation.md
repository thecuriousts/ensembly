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
**Contracts:** `graph-export.v1` · `liturgy-report.v1` · `liturgy-overlay.v1` · `liturgy-ablation.v1`.
**Tradeoff:** `τ_proof = 10–15 min / PR ≪ τ_debug(bad merge)`. **Full Procedure:** [sdlc-core.md](sdlc-core.md)
