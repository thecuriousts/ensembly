# Visualizer worked overlay

This overlay records what Liturgy Workflow `init` produces on a real Web/UI + runner + SDK project.

Live tree: [p10ns11y/visualizer](https://github.com/p10ns11y/visualizer) `main` at `8396a81f0030078b6bbc4c245526c68a817fef16`, after pull requests [#140](https://github.com/p10ns11y/visualizer/pull/140) and [#141](https://github.com/p10ns11y/visualizer/pull/141).

| File | What it mirrors |
| --- | --- |
| [liturgy-guard-placement.md](liturgy-guard-placement.md) | `docs/liturgy-guard-placement.md` at `8396a81f` |
| [invariants.md](invariants.md) | `docs/invariants.md` (`INV-001`..`INV-014`, `TR-001`..`TR-013`) |
| [liturgy-scripts.json](liturgy-scripts.json) | The 10 `liturgy:*` scripts in `package.json` |
| [improvements.md](improvements.md) | Findings `init` surfaced and how `#141` (`cd757494`, merged into `8396a81f`) resolved them |
| [overlay.json](overlay.json) | Integrity manifest (`liturgy-overlay.v1`) pinning upstream commit and SHA-256 digests |

Load the generic core from [../../references/sdlc-core.md](../../references/sdlc-core.md) and the Web/UI profile from [../../references/web-ui.md](../../references/web-ui.md). This overlay is a worked result, not a second procedure.
