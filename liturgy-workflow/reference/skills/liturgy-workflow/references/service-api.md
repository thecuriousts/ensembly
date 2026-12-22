# Service / API / worker application reference

This profile specializes the generic SDLC core for services, APIs, and workers. Load [sdlc-core.md](sdlc-core.md) first.

## Contract-first endpoints and schemas

Write the endpoint list, request/response schemas, and error shapes before handler code. `Surface_1` is the primary endpoint or job type. Extra endpoints appear only when the primary contract demands them.

## Idempotency and backpressure

Writes that can retry must be idempotent (client key or natural key). Bound queues, payload size, and concurrency. A saturated worker sheds load with a named error instead of unbounded buffering.

## `adaptate(error, timeout, offline, partial)`

Every network hop, store write, and background job handles error, timeout, offline, and partial failure. Retry with a budget, cancel in-flight work, and preserve the caller's input. Return structured errors, not bare parse catches.

## Telemetry

Log or time the core request and its failure modes: latency, reject reason, retry count, and dead-letter. Keep secrets and personal data out of logs.

## Zero-state

A new deploy or empty store exposes a health or capability document and a worked request example. Operators must see the next call without reading source.

## Staged rollout and rollback

Promote through alpha / beta / RC. Keep schema changes backward compatible for one version. Name the rollback (previous revision, drain, replay) before production traffic. Liturgy Guard RC checks run on the candidate, never on live production.
