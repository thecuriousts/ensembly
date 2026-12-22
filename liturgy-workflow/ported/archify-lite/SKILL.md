---
name: archify-lite
description: >-
  Emit a compact cited diagram IR (<= 6 KB) and project it to Excalidraw,
  SVG, or lightweight HTML-in-canvas without committing 1 MB runtimes into
  source repos.
---

# Archify-Lite

## Why this exists

Architecture diagrams often fail in two ways: they drift from the code into vague prose, or they bloat source repos with megabyte-sized HTML runtimes. Archify-Lite keeps a single cited diagram IR under 6 KB, verifies every cited edge against `HEAD`, and projects that IR to lightweight canvas targets while keeping full Archify HTML bundles isolated on `gh-pages`.

## Formal Contract

```text
IR          := (type ∈ {architecture, workflow, sequence, dataflow, lifecycle}, V, E, G, C), |IR| ≤ 6 KB
Targets     := {Excalidraw (SheetItem[]), SVG (image/svg+xml), HTML_lite (html-in-canvas ∨ sandbox_iframe)}
Presets     := {editorial, classic, signal-flow, blueprint, sketch, pastel, playbook, notebook}
Order       := Read(HEAD) ≺ Emit(IR) ≺ Verify(C) ≺ Project(Targets)
Separation  := SourceRepo ⊥ HeavyRuntime(~1.2 MB HTML → gh-pages only)
Invariant   := ∀e ∈ E: cited(e) ⇒ exists_at(HEAD, path, lines); ∅ prose bloat; ∅ 1 MB runtime in source repos
Equivalence := Project(IR, Target_i) ≡ IR
```

Presets credit: [tt-a1i/archify](https://github.com/tt-a1i/archify) (Apache-2.0).

## Steps

Warning: Never duplicate rules already defined in [AGENTS.md](../../../AGENTS.md), [liturgy-workflow/README.md](../../README.md), or [liturgy-workflow/rules/](../../rules/). Link to those files instead.

1. Read the source repo at `HEAD` and collect every node, edge, group, and citation.
   Why: A diagram must describe the current code, not a memory of older files.

2. Select one diagram type from `architecture`, `workflow`, `sequence`, `dataflow`, or `lifecycle`.
   Why: One diagram type keeps the graph focused on a single question.

3. Write the compact `IR` with fields `type`, `V`, `E`, `G`, and `C` under 6 KB.
   Why: A small IR stays cheap to review, diff, and pass between agents.

Warning: Never invent file paths or line numbers in any citation.

4. Verify that every cited edge in `E` matches an existing file path and line range at `HEAD`.
   Why: Unverified citations mislead reviewers and break trust in the diagram.

5. Select one preset from `editorial`, `classic`, `signal-flow`, `blueprint`, `sketch`, `pastel`, `playbook`, or `notebook`.
   Why: Named presets from Archify (Apache-2.0) give consistent styling without hand-tuned CSS.

6. Project the `IR` to editable Excalidraw `SheetItem[]` when users need live canvas edits.
   Why: Excalidraw items let humans move boxes and annotate the graph directly.

7. Project the `IR` to `image/svg+xml` when a static vector image fits docs or pull requests.
   Why: Pure SVG renders everywhere with small diffs and no runtime script.

8. Project the `IR` to `html-in-canvas` with a `sandbox="allow-scripts"` iframe fallback for interactive views.
   Why: Lightweight HTML-in-canvas adds pan and zoom while the sandboxed iframe isolates untrusted scripts.

Warning: Never commit the full ~1.2 MB Archify HTML runtime into a source repo branch.

9. Publish full Archify HTML bundles only to `gh-pages` or an external static host.
   Why: Keeping heavy HTML out of source repo branches prevents repository bloat and noisy diffs.

10. Verify the `IR` byte size, citation validity, and target output before handoff.
    Why: A final check catches oversized payloads, broken citations, or missing elements before review.

## Projection Targets

| Target | Format | Use |
| --- | --- | --- |
| Excalidraw | Editable `SheetItem[]` | Live canvas editing and direct annotation |
| SVG | Static `image/svg+xml` | Docs, READMEs, and pull request diffs |
| HTML_lite | `html-in-canvas` ∨ `<iframe sandbox="allow-scripts">` | Interactive pan/zoom without heavy runtimes |
| Full Archify HTML | ~1.2 MB standalone bundle | Deploy only to `gh-pages`; never commit to source repo branches |

## References

- Repo product law: [AGENTS.md](../../../AGENTS.md)
- Router overview and commands: [liturgy-workflow/README.md](../../README.md)
- Routing tables and schema: [liturgy-workflow/rules/](../../rules/)
- Upstream presets (Apache-2.0): [https://github.com/tt-a1i/archify](https://github.com/tt-a1i/archify)

## Done when:

- The `IR` has a valid `type`, non-empty `V` and `E`, and byte length `≤ 6 KB`.
- Every cited edge in `E` resolves to a real file path and line range at `HEAD`.
- One named preset from the eight Archify presets is selected.
- At least one target (`SheetItem[]`, `image/svg+xml`, or `html-in-canvas` / `sandbox="allow-scripts"` iframe) renders without dropping `V` or `E`.
- No ~1.2 MB Archify HTML runtime file exists in the source repo working tree.
