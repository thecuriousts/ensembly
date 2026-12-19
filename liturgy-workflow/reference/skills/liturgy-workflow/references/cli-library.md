# CLI / library / engine application reference

This profile specializes the generic SDLC core for command-line tools, libraries, and engines. Load [sdlc-core.md](sdlc-core.md) first.

## Primary command / API surface (`Surface_1`)

Ship one primary command or public API first. Bound flags and types. Include a worked invocation or call in the first-use path. Write BDD specs for the observable contract before code.

## Zero-state: `--help` / quick-start

`--help` and the library quick-start are the zero-state. Each names one next command or call and a worked example. An empty argv or missing required input must print that next step, not a stack trace.

## Demand-driven expansion

Add `Surface_{n+1}` (subcommand, extra public function, extra engine op) only when `Surface_n` demands it. Model flags, sessions, and engine modes as state machine `M` with a transition matrix.

## `deny(dead_code, unused)`

Treat unused exports, dead flags, and parked helpers as defects. Enable the language deny for dead code and unused items. Delete rather than silence.

## Deterministic tests

Unit, BDD, TDD, MBT, and PBT runs must be deterministic: fixed seeds, no wall-clock races, no order-dependent fixtures. Mutation must flip a green suite to red.

## Native targets

Ship the primary OS or runtime first. Secondary targets get intentional builds, not a broken cross-compile squeeze.

## Semver and rollback

Public API and CLI flags follow semver. Name the rollback step (previous tag or yanked release) before a public cut. Persist on-disk formats with an explicit version field.
