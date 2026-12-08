# QA: applications ledger record adapter

```text
ledger -> record, append only
re-import      ledger fields only; writer and clock ignored; appended 0
after plan     replay; a stage that differs -> non-zero, names the link; log unchanged
compare        stage, submit time, and silent since
               exit 1 mismatch
               exit 2 error, including a missing log or a directory given as the log
no submit time import clock is stored and marked synthetic
writers        configured ENSEMBLY_WRITER identity; fixtures use laptop-1, laptop-2, mac-mini

re-entry       submitted -> interview -> submitted appends key link, stage, N (N = 2 first)
               first visit keeps link, stage; the ledger stays the truth; the log is never rewritten
               over 200 chars: link prefix + ~ + 16 hex of SHA-256(link) + stage + N, built to fit 200
               other links import as usual
```

Run from the repo root. Fixtures in the tests are invented. Hosts are laptop-1, laptop-2, and mac-mini.

1. `cargo test --locked -p ensembly-schema --features opportunity-finder --test apps_record`
   Expect: every ledger status maps; `offered` is refused; a second plan is empty for another writer or clock; a changed ledger field conflicts; a return to an earlier stage re-enters under a numbered key and does not block other links; compare lists a submit-time mismatch; an open status is not mapped as intended.
2. `cargo test --locked -p ensembly-kernel --features opportunity-finder --test apps_record_cli`
   Expect: a second import with no clock flag, and a second import as another writer, append nothing; a return to submitted exits 0, appends one re-entry event, keeps the old log lines and the ledger bytes, and a second import appends nothing; compare mismatch exits 1; a missing log or a directory exits 2.
   Pack code: `crates/ensembly-opportunity-finder` (`ensembly_opportunity_finder::apps_record`); CLI is behind kernel feature `opportunity-finder`.
3. `cargo fmt --all --check`
4. `cargo clippy --locked --workspace --all-targets -- -D warnings`
5. `cargo test --locked -p ensembly-schema -p ensembly-kernel --features opportunity-finder -p ensembly-opportunity-finder -p ensembly-agents`
6. Privacy and host-alias scans on the diff. Expect zero hits. No email, home path, or hostname outside laptop-1, laptop-2, and mac-mini in the new files.
