# Liturgy Guard placement

This map is the home for Liturgy Guard after project `init` on Visualizer.
Existing Vitest, MBT, and formal checks stay where they are. The four new
directories add layered proofs; they do not replace `packages/*/src/*.test.ts`.

## Placement map

| What                  | Where                                                                        |
| --------------------- | ---------------------------------------------------------------------------- |
| BDD specs             | `tests/bdd/`                                                                 |
| Blind TDD             | `tests/tdd/`                                                                 |
| Model-based tests     | `tests/mbt/`                                                                 |
| Property tests        | `tests/pbt/`                                                                 |
| Guard scripts         | `scripts/liturgy-guard.sh` and `scripts/liturgy-guard-*.sh`                  |
| CI                    | `.github/workflows/liturgy-guard.yml`                                        |
| Reviewable invariants | `docs/invariants.md`                                                         |
| Pre-push              | `.git/hooks/pre-push`, installed by `scripts/liturgy-guard-install-hooks.sh` |

## Existing homes kept intact

| What                    | Where                                                             |
| ----------------------- | ----------------------------------------------------------------- |
| Workspace unit tests    | `apps/web/src/**/*.test.*`, `packages/*/src/*.test.ts`            |
| Board model-based tests | `packages/sdk/src/board.mbt.test.ts` via `pnpm test:mbt`          |
| Formal reachability     | `scripts/verify-formal.ts` via `pnpm verify:formal`               |
| Repo check              | `pnpm check` (`vp check`, `vp test`, `test:mbt`, `verify:formal`) |
| Docs diagrams           | `pnpm docs:mermaid`                                               |
| UI preflight            | `pnpm check:ui`                                                   |

## Runners

Node 22 runs the new proofs with `node --test` and `--experimental-strip-types`.
`scripts/liturgy-register.mjs` resolves extensionless TypeScript imports used by
the SDK. No extra mutation or coverage package is required.

## Package manager names

`pnpm run liturgy:bdd`, `liturgy:tdd`, `liturgy:mbt`, `liturgy:pbt`,
`liturgy:mutate`, `liturgy:coverage`, `liturgy:crap`, `liturgy:formal`,
`liturgy:rc`, and `liturgy:guard`.
