# Application ledger (Stage 1)

Ensembly is the **source of truth** for job applications and their exports
(operator decision, 26 Oct 2026). Chief of Staff keeps a copy; Linear and
Trello are **views only** and never win a conflict with this ledger.

## Row format

One JSON object per line (JSONL). Schema: [`schemas/application-ledger-row.schema.json`](../schemas/application-ledger-row.schema.json).
Code: `crates/ensembly-opportunity-finder/src/application_ledger.rs` (kernel feature `opportunity-finder`).

| Field | Rule |
|---|---|
| `company` | Non-blank. Kept because role titles alone are ambiguous ("Full-Stack Engineer, Creative Agents" does not name the employer) and every view groups by company.  |
| `role` | Non-blank posting title as shown on the posting. |
| `link` | `https://` canonical posting URL. Identity key of an application; a trailing `/application` is ignored when matching, and `append` refuses a link that ends in it. |
| `apply_url` | Optional `https://` application-form URL (for example the posting URL plus `/application`). Omitted from the JSON when absent. |
| `status` | `prepared`, `submitted`, `interview`, `rejected`, `withdrawn`, `silent-closed`. |
| `submit_time` | RFC 3339 / ISO 8601 with any numeric offset or `Z`/`z` (UTC). `null` for `prepared`, and for `withdrawn` when the application was dropped before sending (operator decision, 26 Oct 2026). A stored `submitted`, `interview`, `rejected`, or `silent-closed` row may omit the key, or use `null` or a blank string, when the time was never recorded. Readers keep that line, do not invent a timestamp, and warn. A new append still requires a time or `submit_time_unknown: true`. Exports show a missing sent time as `unknown`. |
| `submit_time_unknown` | Optional, only `true`. Says the application was sent but its time was never recorded (legacy records); `submit_time` is then null. Allowed only for `submitted`, `interview`, `rejected`, `silent-closed`, the statuses that otherwise need a time, so no one has to invent one. `prepared` and `withdrawn` already accept a null time. Exports show `unknown`. |
| `cv_version` | Non-blank label of the CV that was sent. `legacy-unknown` is the one explicit marker for rows migrated from records that never noted the CV (operator decision, 26 Oct 2026); ad-hoc markers such as `unknown`, `n/a`, `tbd` are refused. |
| `ksp_id` | Optional Linear issue id, `KSP-` plus digits. Omitted when unset. A value that does not match is an error. |

Unknown fields are refused, so personal details (phone, address) cannot ride along.

### Why these six statuses

They are the states that change what the operator does next: still to send
(`prepared`), waiting (`submitted`), act now (`interview`), closed by them
(`rejected`), closed by us (`withdrawn`), closed by silence after a long wait
(`silent-closed`). Offers and finer interview stages wait until a real row
needs them.

## Append-only

Never edit a line. A status change is a new line with the same `link`; the
last line per link is the current state. Other crates and the CLI route
appends through `KernelWriter` (`ensembly apps append`). A new ledger must
be initialised first (`KernelWriter::init_ledger`; the CLI does this when
the file does not exist). A retry with the same idempotency key
(`link_key` plus the record stage token) and the same payload writes
nothing and exits 0. The same key with a different payload is refused and
writes nothing. A missing or mismatched `.writer-hash` seal is refused;
the writer will not adopt current bytes.

### What the writer enforces

- For crate users, `KernelWriter` is the only published write API. Raw
  ledger and pulse write functions are crate-private.
- Writer identity is the `ENSEMBLY_WRITER` environment variable, checked
  as non-empty and safe. There is no list of machine names in the write
  path. A pulse or record write must name that configured value.
  `ENSEMBLY_WRITER` does not gate ledger append; the ledger seal and the
  `KernelWriter` API do.
- On Unix, a sealed ledger is marked read-only after each append. That
  change of mode does nothing on non-Unix systems.
- Pulse accident-guard triggers are installed on every canonical write
  open. They catch a forgotten raw INSERT. They are not a security
  boundary: a local process that can open the file can register the same
  SQL function or drop the trigger. File permissions and ownership limit
  local tooling. Anything beyond that is out of scope.
- Pulse pack import and export write a different store and are not gated
  by this writer.

### Correcting a row

Append a new row; never edit. Current state is the last line per canonical
`link` (`link_key`). A later stage for that link supersedes the earlier line.
Old bytes stay in the file. Because matching uses the canonical link, a row
stored with an `…/application` form link is superseded by a later row whose
`link` is the posting URL and whose `apply_url` carries the form URL.

A stored rejected row that never recorded a time, then a later `withdrawn`
row for the same posting:

```json
{"company":"Pebble Sample","role":"Widget Engineer","link":"https://jobs.example.test/pebble/1","status":"rejected","submit_time":null,"cv_version":"cv-sample-1"}
{"company":"Pebble Sample","role":"Widget Engineer","link":"https://jobs.example.test/pebble/1","status":"withdrawn","submit_time":null,"cv_version":"cv-sample-1"}
```

`ensembly apps validate` prints `warning: line 1: legacy: submit_time missing`
and exits 0. `ensembly apps validate --strict` prints the same warning and
exits 1. The ledger has no `status` subcommand; validate is the check.
Export, append, `record apps import`, and `record apps compare` use the same
read. They warn and do not fail on these lines. Invalid JSON, unknown fields,
duplicate keys, a bad version, and a malformed `ksp_id` stay errors. Every
other per-row rule on a stored line is the same kind of warning (`legacy: <rule>`,
with the line number): a blank company, role, or CV, an ad-hoc CV marker, a
non-https link or `apply_url`, a timestamp that is not RFC 3339, and an illegal
`submit_time_unknown`. `apps validate` still exits 0. `--strict` exits 1 and
names each rule. A new append is still checked strictly and writes nothing
when the new row breaks a rule.

A ledger that predates the writer seal is not adopted by append. The operator
runs `ensembly apps adopt-seal --ledger PATH --sha256 HEX --reason TEXT`
after checking the bytes. See the no-assistant runbook.

There is no later-row kind that replaces the same `link_key` and the same
stage. That pair is the idempotency key. The same key with a different
payload (for example a second `rejected` line that only adds `submit_time`)
is a conflict: `ensembly apps append` writes nothing. There is no correction
row kind.

## Where data lives

| What | Path | Git |
|---|---|---|
| Real rows | `data/local/applications/ledger.jsonl` | local-only (`data/` is gitignored) |
| Exports | `data/local/applications/exports/applications.{csv,md}` | local-only |
| Fictional sample | `crates/ensembly-opportunity-finder/fixtures/application-ledger-sample.jsonl` | committed |
| Fictional legacy submit time | `crates/ensembly-opportunity-finder/fixtures/ledger-legacy-submit-time.jsonl` | committed |
| Fictional legacy row rules | `crates/ensembly-opportunity-finder/fixtures/ledger-legacy-rules.jsonl` | committed |

## CLI

```bash
cargo run -p ensembly-kernel -- apps validate
cargo run -p ensembly-kernel -- apps validate --strict
cargo run -p ensembly-kernel -- apps append --company "Example" --role "Engineer" \
  --link https://jobs.example.test/1 --apply-url https://jobs.example.test/1/application --status submitted \
  --submit-time 2026-10-26T18:59:00+01:00 --cv-version cv-sample-1
cargo run -p ensembly-kernel -- apps export   # byte-identical on re-run; each file replaced atomically (temp + rename)
```

Exports list current state only, ordered by submit instant, then link;
rows without a time (`prepared`, unsent `withdrawn`) come last, ordered by link.

### TRACKER.md (`apps export --tracker`)

```bash
ensembly apps export --tracker [--join FILE] [--prepared FILE] [--stamp "YYYY-MM-DD HH:MM"] [--out-dir DIR]
```

Writes only `DIR/TRACKER.md` (temp file + rename) and prints a JSON summary.
It replaces the ops script `gen_tracker.py` and is byte-equal to it for the
same inputs (golden test `crates/ensembly-kernel/tests/tracker_golden.rs`, synthetic
fixtures in `crates/ensembly-opportunity-finder/fixtures/tracker/`). Code:
`crates/ensembly-opportunity-finder/src/tracker.rs`.

- Current state: last ledger row per tracker link key, ordered as in the exports.
- `--join`: side file with Posted, Lane, Linear, Trello, Pack per row. Format by
  extension: `.md` (a hand tracker table; lines after it are carried as notes),
  `.jsonl` (keys = column names) or `.csv` (header = column names).
- Join key: first URL in the cell, without `#…`, `?…`, a trailing `/`,
  `/application` or `/apply`, lowercased; the ledger's `link`, then `apply_url`.
  Fallback: company + role without parentheticals, only when one row is left.
  Like the script, a ledger row with no `apply_url` can take a side row that
  has no URL (key ""); fix once the script is retired.
- Side rows that match no ledger row, then the `--prepared` rows, form the
  "Prepared, not submitted" section, status as written.
- The header line still names gen_tracker.py so the bytes match; change it
  when the script is retired.

Company audits (the gate before a pack or an application) live in a separate store: see [COMPANY-AUDIT.md](COMPANY-AUDIT.md).

## Record adapter

The ledger stays the source of truth. `ensembly record apps import` reads it and appends record events. It does not rewrite or delete ledger rows. A second import of the same rows appends nothing, including when the writer or the import clock differs. The idempotency key is the canonical link plus the stage. Sameness uses ledger fields only. A row with no submit time stores the import clock and marks `synthetic_time`; that clock is not compared. A corrected submit time on the same stage is refused: import does not rewrite the stored event. Append a later ledger stage, then import again. A return to an earlier stage appends a new event under the key `<link>\t<stage>\t<N>` at a higher version, where `N` is 1 plus the logged events for that link and stage; the first visit keeps `<link>\t<stage>`, and replay shows the latest stage. When `<link>\t<stage>\t<N>` would pass 200 characters, the re-entry key is a leading part of the link, `~`, the first 16 hex characters of the SHA-256 of the full link, then `\t<stage>\t<N>`, built to fit 200 characters, so a key that is valid on the first visit stays valid on re-entry. Other links import as usual. New writes use the configured `ENSEMBLY_WRITER` identity.

| Ledger status | Record stage |
|---|---|
| prepared | intended |
| submitted | submitted |
| interview | next-stage:1 |
| rejected | rejected, evidence source `legacy-unknown` |
| withdrawn | withdrawn |
| silent-closed | silent |
| none | confirmed (no ledger source) |

`ensembly record apps compare` replays the log and prints matches and mismatches per link key, including submit time on `submitted` and `silent`. It writes nothing. Exit 1 means a link differs. Exit 2 means the ledger or the log could not be read: a missing log, or a directory given as the log, is an error. Import may create a missing log. Compare does not.
