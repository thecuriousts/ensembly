# Visualizer improvements after init

Liturgy Workflow `init` on [p10ns11y/visualizer](https://github.com/p10ns11y/visualizer) surfaced four concrete findings. Pull request [#141](https://github.com/p10ns11y/visualizer/pull/141) (`cd757494`, merged into `8396a81f`) resolved them.

1. Wired `checkRequest` into `packages/runner/src/server.ts` so loopback host, origin, and JSON content-type checks are actually enforced on runner HTTP endpoints (`INV-011`).
2. Replaced bare JSON-parse `catch` blocks with structured HTTP `400` error responses.
3. Deleted unused `gapInputs` helper in `packages/sdk/src/handoff.ts` (zero dead code).
4. Stabilized `live-harness.test.ts` so suite runs are deterministic.
