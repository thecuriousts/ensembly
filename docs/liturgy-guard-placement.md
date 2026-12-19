# Liturgy Guard placement

This map is the home for Liturgy Guard proofs in ensembly.
Existing crate tests, `features/`, `qa/`, and `liturgy-workflow/test_check.py` stay where they are.

## Stack

- Rust workspace at the repo root (`Cargo.toml`, resolver 2, members under `crates/`).
- Python checker at `liturgy-workflow/check.py` with `test_check.py`.
- GitHub workflows under `.github/workflows/`. Actions are pinned to 40-character SHAs.
- No root Makefile or justfile existed before this init. Task names now live in `Makefile` and `[workspace.metadata.liturgy]`.
- No committed pre-push hook. `scripts/liturgy-guard-install-hooks.sh` writes `.git/hooks/pre-push`.

## Placement map

| What | Where |
| --- | --- |
| BDD specs | `tests/bdd/` |
| Blind TDD | `tests/tdd/` |
| Model-based tests | `tests/mbt/` |
| Property tests | `tests/pbt/` |
| Guard scripts | `scripts/liturgy-guard.sh` and `scripts/liturgy-guard-*.sh` |
| CI | `.github/workflows/liturgy-guard.yml` |
| Reviewable invariants | `docs/invariants.md` |
| Pre-push | `.git/hooks/pre-push` via `make install-liturgy-hooks` |

## Runner names

| Name | Command |
| --- | --- |
| `liturgy:bdd` | `bash scripts/liturgy-guard-bdd.sh` |
| `liturgy:tdd` | `bash scripts/liturgy-guard-tdd.sh` |
| `liturgy:mbt` | `bash scripts/liturgy-guard-mbt.sh` |
| `liturgy:pbt` | `bash scripts/liturgy-guard-pbt.sh` |
| `liturgy:mutate` | `bash scripts/liturgy-guard-mutate.sh` |
| `liturgy:coverage` | `bash scripts/liturgy-guard-coverage.sh` |
| `liturgy:crap` | `bash scripts/liturgy-guard-crap.sh` |
| `liturgy:formal` | `bash scripts/liturgy-guard-formal.sh` |
| `liturgy:rc` | `bash scripts/liturgy-guard-rc.sh` |
| `liturgy:guard` | `bash scripts/liturgy-guard.sh` |

Makefile targets use a hyphen: `liturgy-bdd`, `liturgy-tdd`, `liturgy-mbt`, `liturgy-pbt`, `liturgy-mutate`, `liturgy-coverage`, `liturgy-crap`, `liturgy-formal`, `liturgy-rc`, `liturgy-guard`, plus `install-liturgy-hooks`.

## Dispatcher order

`bdd`, `tdd`, `mbt`, `pbt`, `mutate`, `coverage`, `crap`, `formal`, `rc`, `drift`.
