# vowit SPEC — commit provenance and multifactor tracing (v1 core)

**Status:** Approved 24 Dec 2026 for spec publication and the minimum core proof-of-work slice.

**Issue:** [`thecuriousts/ensembly#137`](https://github.com/thecuriousts/ensembly/issues/137)

**Decision:** [`#137` comment 8042357124](https://github.com/thecuriousts/ensembly/issues/137#issuecomment-8042357124)

**Decision record:** [`docs/DECISIONS.md`](../docs/DECISIONS.md) section `vowit commit provenance & multifactor tracing (2026-12-24)`

**KSP id:** `KSP-TBD` (Linear over free issue limit)

This document is the implementation contract for Steward. `vowit/` holds specs, schemas, and later golden vectors. It is a non-crate root folder, matching `liturgy-workflow/`. The Rust build lives at `crates/vowit` in a later Steward pull request. This spec pull request does not add that crate.

---

## 1. Goal, placement, non-goals

**Goal.** Every human or agent commit can be traced to exact private context (harness, version, session, timestamp, timezone, execution environment, host alias) without leaking host, path, or location data into public git history. Public proof is a compact trailer plus a hybrid signature note. Full context stays in `T2` ciphertext.

**Placement.**

| Surface | Path | Role |
|---------|------|------|
| Spec / schemas / vectors | `vowit/` at repo root | This file now; golden vectors land with the crate pull request |
| Rust crate | `crates/vowit` | `publish = false`, binary `vowit`, `edition = "2021"`, `rust-version = "1.90"`, inherit `[workspace.lints]` from root `Cargo.toml` |
| Workspace | root `Cargo.toml` | Current members are the 12 `crates/*` packages. Adding `crates/vowit` is Steward work after this spec lands |

`crates/vowit` has zero dependencies on, and this spec requires zero edits to, `ensembly-localmodel` or `ensembly-bundle`. Those crates keep their own schemas (merged PR `#136`).

**Out of scope for v1.**

- `shrincs-exp` code (spec-only lab profile in §9)
- `Lineage-Ref`
- Real personal key issuance
- Prompt-taint and geo/TZ anomaly engines (deferred to `visualizer#174` private verifier)
- `#104` (bundle restore path check)
- `Q9` (off-box backup target)
- Any union schema with `ensembly-localmodel` or `ensembly-bundle`
- Production `SLH-DSA` offline root (deferred; FIPS 205)
- Phase 2 live and learned biomarkers (`vowit-bio-ext-v1`; §11). Phase 1 requires `biomarker_ext` to be exact JSON `null`

**Phase 1 zero-biomarker surface.** `crates/vowit` Phase 1 MUST have zero biomarker CLI flags, zero biomarker environment variables, zero wearable / HealthKit / PLSI readers, and zero health-data dependencies.

**Registry check (24 Dec 2026).** `vowit` returned `404` on `crates.io` and `npm`. `probelabs/vow` is an unrelated tool.

**Related context.** `p10ns11y/visualizer#174`; `thecuriousts/ensembly#135` and merged PR `#136` (`94b5bb2a`); pinned keeper design `p10ns11y/arch-machine/blob/234a7959725f5cb9fca629ee6231808368704923/arch-design/keeper.md`.

---

## 2. Architecture

```mermaid
flowchart TD
  C["Commit object<br/>tree · parents · message<br/>compact 1-line Provenance-* trailers"]
  M["vowit-meta-v1<br/>plaintext multifactor context"]
  T2["T2 encrypt<br/>ML-KEM-768 + AES-256-GCM"]
  E["vowit-t2-env-v1<br/>ciphertext-only envelope<br/>+ ciphertext_sha256"]
  S["Sign vowit-sign-input-v1<br/>domain: vowit-pow-v1\\0"]
  N["vowit-note-v1<br/>refs/notes/vowit"]
  V["vowit verify --mode hold|enforce"]
  C --> S
  M --> T2 --> E --> S
  S --> N --> V
  C --> V
```

Pipeline, in order:

1. Build `vowit-meta-v1` from private capture fields. Zero prompt text.
2. Seal that JSON as `vowit-t2-env-v1`. Compute `ciphertext_sha256`.
3. Read the git commit object: `tree`, `parents` in header order, raw `message` bytes including `Provenance-*` trailers.
4. Sign `vowit-sign-input-v1` with domain separator `b"vowit-pow-v1\0"`.
5. Store `vowit-note-v1` on `refs/notes/vowit`.
6. Verify with `vowit verify --mode hold|enforce`.

Environments: `local` (host aliases `laptop-1`, `laptop-2`, `mac-mini`), `cloud` (`cloud-runner`), and `remote`.

---

## 3. Separate keypairs and algorithm IDs

Signing keys and KEM keys are never reused for the other role.

| Role | `alg_id` / scheme | Notes |
|------|-------------------|--------|
| Encryption (`T2`) | `ml-kem-768+aes-256-gcm` | Separate KEM keypair. Never reuse signing keys. |
| Signing (v1 default) | `ed25519+ml-dsa-65` | Hybrid AND-combiner. **Both** signatures must verify. Fail closed if either fails. |
| Deferred production root | `SLH-DSA` (FIPS 205) | Offline root / key-event certs. Not v1. |
| Lab-only future profile | `shrincs-exp` | Not built in v1. See §9. |

**Sizes (FIPS 204 `ML-DSA-65`).** Public key 1,952 B. Signature 3,309 B. Combined pk + sig 5,261 B. Hybrid note stores one `Ed25519` signature (64 B) plus one `ML-DSA-65` signature (3,309 B), about 3.4 KB of signature bytes before base64.

**`sign_key_id`.** First 16 lowercase hex characters (64 bits) of SHA-256 over the canonical public-key bundle:

```json
{"alg_id":"ed25519+ml-dsa-65","ed25519_pk_b64":"<std-b64>","mldsa65_pk_b64":"<std-b64>"}
```

Canonical encoding is §4. Hash the UTF-8 canonical JSON bytes. Take hex digest `[0..16]`.

**`kem_key_id`.** First 16 lowercase hex characters of SHA-256 over the ASCII bytes of `mlkem768_ek_b64` (standard padded base64 of the `ML-KEM-768` encapsulation key, no line wraps).

---

## 4. Canonical encoding rules

These rules apply to every JSON object that is hashed, signed, sealed, or stored as a note.

1. UTF-8 JSON.
2. Object keys sorted lexicographically by Unicode scalar value.
3. No insignificant whitespace.
4. No trailing newline in signed or hashed bytes. Stored files may end with one trailing newline; verifiers strip at most one trailing newline before parse, then re-canonicalize.
5. No floating-point numbers. Allowed JSON types: integers, strings, booleans, `null`, arrays, objects.
6. Hex digests strictly lowercase `[0-9a-f]`.
7. Base64 strictly standard padded RFC 4648 (`A–Z a–z 0–9 + /` with `=` padding). No line wraps. No URL-safe alphabet.

Canonicalization procedure: parse JSON, reject unknown keys, reject floats, emit keys in sorted order with compact separators `,` and `:`.

### 4.1 `vowit-meta-v1` (plaintext only, before `T2` sealing)

This object never enters public git, trailers, notes, or CI logs.

| Field | Type | Rule |
|-------|------|------|
| `schema_version` | string | Exact `"vowit-meta-v1"` |
| `receipt_id` | string | 16 random bytes as 32 lowercase hex chars |
| `host_alias` | string | Alias only: `laptop-1`, `laptop-2`, `mac-mini`, or `cloud-runner` |
| `exec_env` | string | `"local"` \| `"cloud"` \| `"remote"` |
| `harness` | string | Harness name, no path |
| `harness_version` | string | Version string |
| `harness_bin_sha256` | string or `null` | 64 lowercase hex, or `null` |
| `session_id` | string | Private session identifier. Never copied to public surfaces |
| `timestamp_utc` | string | RFC 3339 with `Z` suffix |
| `iana_tz` | string | IANA timezone name |
| `coarse_region` | string or `null` | Optional coarse region. Weight `0` for KDF, unlock, or trust |
| `agent_class` | string | `"human"` \| `"plan"` \| `"build"` \| `"review"` \| `"ops"` |
| `input_ref_sha256` | string | 64 lowercase hex of the task/issue ref. Zero prompt text |
| `biomarker_ext` | exact JSON `null` in v1 | Strictly inside `T2` ciphertext. **Phase 1 rule:** ALL paths (`wrap`, `unwrap`, and any verifier parsing `vowit-meta-v1`) MUST require exact JSON `null`. Reject an omitted key, `""`, `"null"`, `{}`, `[]`, `0`, `false`, floats, and unknown sibling keys such as `biomarkers`, `health`, or `bio_ext`. Phase 2 shape is §11 and remains blocked. |

Unknown fields are rejected. Missing required fields are rejected. The key `"biomarker_ext"` stays in the schema and in Appendix A.

**Non-echoing errors.** Schema and redaction errors report only the rule and field path (example: `schema: biomarker_ext must be null in v1`). They NEVER echo the rejected value.

### 4.2 `vowit-t2-env-v1` (ciphertext-only outer envelope)

| Field | Type | Rule |
|-------|------|------|
| `schema_version` | string | Exact `"vowit-t2-env-v1"` |
| `encryption_scheme` | string | Exact `"ml-kem-768+aes-256-gcm"` |
| `kem_key_id` | string | 16 lowercase hex chars (§3) |
| `encapsulated_key_b64` | string | Standard padded base64 of the `ML-KEM-768` ciphertext (encapsulation) |
| `nonce_b64` | string | Standard padded base64 of a 12-byte random AES-GCM nonce |
| `ciphertext_b64` | string | Standard padded base64 of AES-256-GCM ciphertext \|\| 16-byte tag |
| `ciphertext_sha256` | string | 64 lowercase hex of SHA-256 over the **decoded** `ciphertext_b64` bytes (raw ciphertext\|\|tag, not the base64 text, not the nonce) |
| `bytes` | integer | Byte length of those same decoded ciphertext bytes |

**HKDF-SHA256 (RFC 5869).**

- `ikm` = `ML-KEM-768` shared secret (32 B)
- `salt` = 32 zero bytes (HashLen zeros; salt omitted)
- `info` = `b"vowit-t2-env-v1\0" || kem_key_id` where `kem_key_id` is the 16 ASCII hex characters
- Output length = 32 B AES-256 key

**AAD (additional authenticated data).**

```text
AAD = b"vowit-t2-env-v1\0" || kem_key_id || b"\0" || encapsulated_key_b64
```

`encapsulated_key_b64` is the exact ASCII base64 string stored in the envelope. A swapped envelope or a tampered `kem_key_id` fails GCM authentication.

**Constant-length padding (no length oracle).** Before encryption, frame the canonical plaintext as:

```text
u32_be(len) || canonical_utf8_json || 0x00_pad
```

Pad with `0x00` bytes to **1,024 B**. If `4 + len > 1024`, pad to the next multiple of 1,024 B. `len` is the canonical JSON byte length. This keeps `vowit-t2-env-v1.bytes` identical for standard `vowit-meta-v1` (`1024 + 16 = 1040` B, including the AES-GCM tag) whether `biomarker_ext` is `null` or later populated, so ciphertext length cannot reveal opt-in or biomarker state.

**Seal steps.**

1. Validate `vowit-meta-v1`, including exact JSON `null` for `biomarker_ext` in v1. Canonicalize to UTF-8 bytes `P`.
2. Frame `P` with the constant-length padding above. Call the framed bytes `F`.
3. Encapsulate to the recipient `ML-KEM-768` public key → `(encapsulated_key, shared_secret)`.
4. Derive the AES-256 key with HKDF as above.
5. Draw a 12-byte random nonce.
6. AES-256-GCM encrypt `F` with that key, nonce, and AAD → ciphertext\|\|tag.
7. Set `ciphertext_sha256` and `bytes` from the decoded ciphertext\|\|tag bytes.
8. Emit canonical `vowit-t2-env-v1`.

**Open steps.** Recompute `ciphertext_sha256` from decoded `ciphertext_b64`. Fail if it does not match the stored digest. Rebuild AAD. AES-GCM decrypt to framed bytes `F`. Read `u32_be` `len`. Reject if `len` is out of bounds for `F`, or if any pad byte after the JSON is nonzero. Parse and validate `vowit-meta-v1` from the `len` JSON bytes, including exact JSON `null` for `biomarker_ext` in v1. `unwrap` still outputs the exact canonical `vowit-meta-v1` JSON bytes, stripped of framing (no trailing newline on stdout is required; tests compare canonical bytes).

### 4.3 `vowit-sign-input-v1` (anti-transplant, zero-circularity)

Signed bytes:

```text
signed_bytes = b"vowit-pow-v1\0" || canonical_json(vowit-sign-input-v1)
```

| Field | Type | Rule |
|-------|------|------|
| `alg_id` | string | Exact `"ed25519+ml-dsa-65"` |
| `ciphertext_sha256` | string | Copied from the envelope; 64 lowercase hex |
| `commit_tree_sha` | string | 40 lowercase hex `tree` from the commit object |
| `message_sha256` | string | 64 lowercase hex SHA-256 over the exact raw UTF-8 commit message bytes from the git object, including `Provenance-*` trailers, excluding git notes |
| `parent_shas` | array of string | 40 lowercase hex parent SHAs in **git commit header order**. Empty array for a root commit |
| `receipt_id` | string | 32 lowercase hex; must match `vowit-meta-v1` and the `Provenance-Receipt` trailer |
| `schema_version` | string | Exact `"vowit-sign-input-v1"` |
| `sig_version` | string | Exact `"vowit-pow-v1"` |
| `sign_key_id` | string | 16 lowercase hex (§3) |

**Why `commit_sha` is not inside the signed bytes.** The commit SHA is the hash of the commit object, and the commit object includes the message. Putting `commit_sha` in the signed payload would require the signature to exist before the commit exists, or would force a second rewrite of the commit after signing. Binding `commit_tree_sha`, `parent_shas`, and `message_sha256` avoids that circularity.

**How transplant fails.** At verify time the verifier loads commit `<sha>`, recomputes `tree`, `parents` in header order, and `message_sha256` from that object, rebuilds `vowit-sign-input-v1`, and checks both signatures. A note copied onto another commit fails because the tree, parent order, or message bytes differ. A rewritten trailer changes `message_sha256` and fails.

Both `Ed25519` and `ML-DSA-65` sign the same `signed_bytes`. Verification is AND: either failure is `FAIL`.

### 4.4 `vowit-note-v1` (stored at `refs/notes/vowit`)

Git notes attach this JSON to the commit. The note is not part of `message_sha256`.

| Field | Type | Rule |
|-------|------|------|
| `schema_version` | string | Exact `"vowit-note-v1"` |
| `sig_version` | string | Exact `"vowit-pow-v1"` |
| `alg_id` | string | Exact `"ed25519+ml-dsa-65"` |
| `receipt_id` | string | 32 lowercase hex |
| `sign_key_id` | string | 16 lowercase hex |
| `ciphertext_sha256` | string | 64 lowercase hex |
| `ed25519_sig_b64` | string | Standard padded base64 of the 64-byte `Ed25519` signature |
| `mldsa65_sig_b64` | string | Standard padded base64 of the 3,309-byte `ML-DSA-65` signature |

The `T2` envelope is private storage. Public git holds the commit, the compact trailers, and this note.

---

## 5. Public / private boundary and trailers

### 5.1 Commit trailers (1-line, compact)

Each trailer occupies one line. No folded values.

```text
Provenance-Receipt: vowit:v1:<receipt_id>
Provenance-Class: <agent_class>
Provenance-Version: vowit-pow-v1
```

Optional:

```text
Provenance-Class: <agent_class> m:<12-hex-salted-hash>
Provenance-TZ-Band: utc±N
```

- `Provenance-Receipt` value is `vowit:v1:` plus the 32-hex `receipt_id`.
- `Provenance-Class` is the `agent_class` token. An optional opaque `m:<12-hex-salted-hash>` may follow after one space. The salt stays private.
- `Provenance-Version` is exactly `vowit-pow-v1`.
- `Provenance-TZ-Band` is a rounded integer UTC offset bucket (`utc+0`, `utc-5`, `utc+1`) or the trailer is omitted. Exact IANA names stay in `T2` ciphertext.

`sign` fails if `Provenance-Receipt` is missing or malformed; it binds that `receipt_id` into `vowit-sign-input-v1` without decrypting the `T2` envelope. Matching against decrypted `vowit-meta-v1.receipt_id` happens only when a private verifier runs `unwrap`; public `verify` checks that the trailer matches the signed `vowit-sign-input-v1.receipt_id`.

### 5.2 Hard redaction deny list

Public trailers, notes, and CI logs must not contain:

- Real hostnames
- OS usernames
- Home paths of the form `/home/<user>` or `/Users/<user>`
- Tailscale / CGNAT addresses in the `100.x` range
- Tailnet DNS suffix names
- Cities or GPS coordinates
- Raw session IDs
- Binary paths
- Prompts
- Tokens or secrets
- Biomarker and health-key patterns, including `biomarker*`, `biomarkers`, `health`, `bio_ext`, `hrv`, `spo2`, `heart_rate`, and `sleep_stage`

`"biomarker_ext"` is completely absent from outer `vowit-t2-env-v1` (not even `null`), from trailers, and from `refs/notes/vowit`.

A redaction hit is verdict `FAIL`. Schema and redaction errors stay non-echoing: rule and field path only.

### 5.3 `Co-authored-by`

The existing `Co-authored-by` Gmail rule stays unchanged. Provenance relies only on cryptographic signatures. `author`, `committer`, and `Co-authored-by` text are not proof.

---

## 6. Minimum core CLI contract (`crates/vowit` v1)

v1 uses ephemeral test keys only. No real personal keys are read or written.

Private key files are created with mode `0600`. The process zeroizes secret key material after use.

### 6.1 `vowit keygen-ephemeral --out <dir>`

Creates `<dir>` if needed. Writes separate sign and KEM keypairs. Touches zero real personal keys.

Required outputs under `<dir>`:

| File | Mode | Contents |
|------|------|----------|
| `sign.priv.json` | `0600` | Canonical JSON with `ed25519` and `ml-dsa-65` secret keys (base64) |
| `sign.pub.json` | `0644` | Canonical public bundle used for `sign_key_id` |
| `kem.priv` | `0600` | `ML-KEM-768` decapsulation key bytes |
| `kem.pub` | `0644` | `ML-KEM-768` encapsulation key bytes |

Print `sign_key_id` and `kem_key_id` to stdout.

### 6.2 `vowit wrap --meta <json-file> --kem-pub <file> --out <env-file>`

Validates `vowit-meta-v1`, seals to `vowit-t2-env-v1`, writes `<env-file>`, and prints `ciphertext_sha256` as 64 lowercase hex plus a newline. In v1, `wrap` requires exact JSON `null` for `biomarker_ext`, rejects the omitted key and every non-null stand-in listed in §4.1, exits non-zero, and reports a non-echoing error.

### 6.3 `vowit unwrap --env <env-file> --kem-priv <file>`

Verifies `ciphertext_sha256` and AES-GCM AAD, then checks constant-length padding. On success, writes the exact canonical `vowit-meta-v1` JSON to stdout, stripped of framing. On digest mismatch, GCM failure, bad padding, or v1 `biomarker_ext` that is not exact JSON `null`, exit non-zero and write nothing of the plaintext. Errors stay non-echoing.

### 6.4 `vowit sign --commit <sha> --env <env-file> --sign-priv <file> [--attach-note]`

1. Read commit `tree`, `parents` in header order, and raw `message` bytes.
2. Read `ciphertext_sha256` from `--env`.
3. Parse `Provenance-Receipt: vowit:v1:<receipt_id>` from the commit message. Exit non-zero if the trailer is missing or malformed. That `receipt_id` is the value bound into `vowit-sign-input-v1`. The operator must have written the same `receipt_id` that `wrap` sealed; Public `verify` checks the trailer against the signed `receipt_id`; matching against decrypted `vowit-meta-v1.receipt_id` happens only on `unwrap`.
4. Build and sign `vowit-sign-input-v1`.
5. Emit `vowit-note-v1` JSON on stdout.
6. If `--attach-note` is set, write that JSON to `refs/notes/vowit` for `<sha>`.

`--sign-priv` is `sign.priv.json` from `keygen-ephemeral`.

### 6.5 `vowit verify --commit <sha> --keyring <file> [--mode hold|enforce] [--note <file>]`

Default `--mode` is `hold`.

`--keyring` is a JSON array of public signing bundles (`sign.pub.json` objects). `--note` overrides `refs/notes/vowit` for tests.

Stdout is one structured JSON object:

```json
{"commit_sha":"<40-hex>","reason_codes":["..."],"receipt_id":"<32-hex-or-empty>","sign_key_id":"<16-hex-or-empty>","verdict":"PASS"}
```

`verdict` is `"PASS"` | `"HOLD"` | `"FAIL"`.

| Condition | Verdict | `reason_codes` (minimum) |
|-----------|---------|--------------------------|
| Valid note, both signatures verify, trailers match, redaction clean | `PASS` | `[]` |
| Missing note or unsigned commit | `HOLD` | `missing_note` |
| Unknown `sign_key_id` | `HOLD` | `unknown_key` |
| Invalid `Ed25519` or `ML-DSA-65` signature, transplant, trailer mismatch, schema error | `FAIL` | `bad_signature` / `transplant` / `trailer_mismatch` / `schema` |
| Redaction deny-list hit | `FAIL` | `redaction` |

**Missing note / unsigned commit in `hold` mode returns `HOLD`, never `PASS`.**

**Exit codes (locked for Steward).**

| Mode | `PASS` | `HOLD` | `FAIL` | Bad CLI args |
|------|--------|--------|--------|--------------|
| `hold` (default) | exit `0` | exit `0` | exit `0` | non-zero |
| `enforce` | exit `0` | non-zero | non-zero | non-zero |

`hold` exits `0` for every policy verdict (`PASS`, `HOLD`, and `FAIL`) and still prints structured JSON. Phase 1 CI stays advisory and non-blocking while it flags pull requests. `enforce` exits non-zero for both `HOLD` and `FAIL`. Invalid signatures and redaction hits still appear as `FAIL` in the verdict JSON under `hold`.

### 6.6 Optional local hooks

Optional `prepare-commit-msg` and `post-commit` hooks may call the same subcommands for ergonomics. Hooks never substitute for CI. `git commit --no-verify` skips hooks. CI remains the re-verification path.

---

## 7. Crypto crate selection and hygiene (Steward)

When adding `crates/vowit`:

1. Pin exact crate versions in `Cargo.toml` / `Cargo.lock`.
2. Check license compatibility with the workspace MIT license.
3. Check MSRV against `rust-version = "1.90"`.
4. Zeroize secret key material in memory (`zeroize`).
5. Reject unaudited aggregator bundles (`pqm`, `pqc-sig`) unless separately reviewed.
6. Evaluate pure-Rust FIPS crates first: `ml-kem`, `ml-dsa`, `ed25519-dalek`, `aes-gcm`, `hkdf`, `sha2`, `zeroize`.
7. Inherit `[workspace.lints]` from root `Cargo.toml`.
8. Keep `publish = false`.
9. Do not add dependencies on `ensembly-localmodel` or `ensembly-bundle`.
10. Phase 1 MUST have zero biomarker CLI flags, zero biomarker environment variables, zero wearable / HealthKit / PLSI readers, and zero health-data dependencies.

PQC crate audit for production issuance stays deferred (§ decision record).

---

## 8. Three-tier key model, `keeper.md` checks, and `visualizer#174` key cleanup

| Tier | Rule |
|------|------|
| Cold offline root | Never in cloud, git, or a bot computer. Strong passphrase. Revocation cert at setup. |
| Per-host daily keys | Unique keypair per host alias (`laptop-1`, `laptop-2`, `mac-mini`). 1-year expiry. Never clone across hosts. Revoke and re-issue on loss. |
| Cloud / CI | Ephemeral per-run / OIDC identity only (`cloud-runner`). Zero persistent personal keys. |
| Restore drill | Once a year, restore into a clean temp dir, verify sign + decrypt, then wipe. |

**Open prerequisites before any real key issuance.**

1. `keeper` secret-store versus signing-oracle reality: confirm whether daily signing keys are released as secrets or used only through a signing oracle.
2. `keeper.md` `§0` says any **2 of 3** (passphrase · offline · device). `§7` invariant 2 says **k floor = `DEFAULT_K` (3)**. Resolve that mismatch in keeper code before issuing real daily keys.
3. `keeper.md` stores the offline share as a plaintext escrow file. Treat that as outstanding key-ceremony work.
4. `visualizer#174` GPG/SSH cleanup: expired, unnamed, and no-expiry keys must be finished before real daily `vowit` keys are issued.

v1 Steward work uses ephemeral test keys only and does not wait on those prerequisites.

---

## 9. Opt-in `shrincs-exp` lab profile (spec-only, not built in v1)

`SHRINCS` (BIP 363 draft v0.2.0, numbered 15 Dec 2026) is refused for default/production. A future opt-in single-host lab profile may exist. v1 does not implement it.

### 9.1 Verified pk + sig sizes

| Scheme | pk | sig | pk + sig |
|--------|----|-----|----------|
| `SHRINCS` stateful | 48 B | 548–4,615 B | 596–4,663 B |
| `SHRINCS` stateless fallback | 48 B | 5,777 B | 5,825 B |
| `ML-DSA-65` | 1,952 B | 3,309 B | 5,261 B |
| `SLH-DSA-128s` | 32 B | 7,856 B | 7,888 B |

### 9.2 Guardrails if a later lab build is approved

- Single host only
- Throwaway keys and throwaway commits
- CI marks the proof untrusted
- No production default, no cloned daily keys, no cloud persistent personal keys

### 9.3 Lab / niche candidates

1. Offline root / revocation certs (lab candidate only; production root stays deferred to FIPS 205 `SLH-DSA`, 32 B pk at `128s`).
2. Single-use cloud / agent-run keys (deleted after one short run).
3. `T3` backup Merkle-root anchor (lab only; PR `#136` `T3` anchor spec unchanged).
4. Air-gapped QR / NFC transport (smallest combined pk + sig on stateful path).
5. Short 48 B trust pin.
6. State-loss fallback drill (crash-mid-sign and restore fallback to stateless mode).

**Precision notes.**

- For pubkey-only pins without a signature, `SLH-DSA-128s` pk is 32 B, which is smaller than `SHRINCS` 48 B.
- `SHRINCS` stateless fallback 5,825 B is larger than `ML-DSA-65` 5,261 B.
- Production offline root stays deferred to FIPS 205 `SLH-DSA`.
- PR `#136` `T3` anchor spec is unchanged.

---

## 10. Honest threat floor

From `docs/DECISIONS.md` `L195–L197` and `keeper.md` §7:

- Local hooks are skippable (`--no-verify`).
- An unlocked session plus `malware-as-user` cannot be fully defeated in pure software. Malware running as the operator can forge claimed metadata and invoke unlocked keys.
- `location` / `coarse_region` have weight `0` for KDF, unlock, or trust (`keeper.md` §7: public ISP IP / GeoIP weight = 0).
- Signatures prove enrolled key possession and byte/tree/message/ciphertext binding only. They do not prove host integrity, prompt honesty, or that self-reported metadata is true.
- Self-reported metadata is not a security guarantee.

---

## 11. Phase 2 extension: live & learned biomarkers (`vowit-bio-ext-v1`, not built in v1)

**Status: Blocked until conditions 1–4 below are verified in code + tests and reviewed again.** Phase 1's `PASS-WITH-CONDITIONS` does not clear Phase 2. This interface does not expand or block the Phase 1 `crates/vowit` core proof-of-work build. Phase 1 `wrap` / `unwrap` continue to require exact JSON `null` for `biomarker_ext`.

Advisory factor only. `biomarker_ext` lives inside `T2` ciphertext. It is never a KDF input, hard unlock factor, or sole trust factor. Readings are noisy, drift with illness, stress, and age, and cannot be rotated if leaked. Wearable and app exports remain spoofable software inputs under the `malware-as-user` limit.

Two inputs, coarse bands only. Zero floats. No raw time series. No diagnoses. No exact capture timestamps or wear-gap durations inside `biomarker_ext`.

- *Live biomarkers:* wearable or fitness-app snapshot freshness bucket.
- *Learned biomarkers:* on-device personal baseline/drift model.

Placeholder shape for Phase 2 review (not accepted by v1 `wrap`):

```json
{"baseline_match_band":"match","ext_version":"vowit-bio-ext-v1","live_freshness_band":"fresh","model_version_sha256":null,"source_class":"wearable"}
```

Allowed enums: `source_class` is `"wearable"` | `"fitness-app"` | `"manual-band"`; `live_freshness_band` is `"fresh"` | `"stale"` | `"absent"`; `baseline_match_band` is `"match"` | `"mild_drift"` | `"strong_drift"` | `"absent"`; `model_version_sha256` is 64 lowercase hex or `null`. Keys in the example above are shown in canonical sorted order.

### Condition 1. GDPR Art. 9 (Sweden/EU + *Dataskyddslagen* SFS 2018:218)

Wearable/fitness readings and inferred baseline/drift states remain pseudonymised special-category health data. They are not anonymous. The household exemption does not apply once the data touches shared/public repos, CI, multi-host systems, or external backups.

- Separate, unbundled, revocable, off-by-default opt-in per host and source
- Owner `self`-only; never family, other, patient, or sample
- Zero employer or employment-compliance use (*Dataskyddslagen* 3 kap. 2 § / Art. 9(2)(b))
- Explicit TTLs for live snapshots and learned-baseline state
- Zero raw wearable time series in git, `vowit` envelopes, or `T3` packs

### Condition 2. Art. 17 erasure and crypto-shredding

Sealing `biomarker_ext` under the 1-year `kem_key_id` breaks selective erasure and leaves old ciphertexts in `T3`/escrow. Phase 2 MUST either:

- (a) keep `biomarker_ext` strictly host-local and out of `T3`/git history, OR
- (b) seal it under a separate, short-lived, rotatable biomarker DEK excluded from `T3` backups, offline root escrow, and Shamir shards, so destroying that DEK crypto-shreds past biomarker fields without breaking commit provenance.

Also required: a local erasure log/tombstone to prevent restore resurrection, and purging learned baseline model weights/stats on erasure. Those weights memorize personal baselines and are Art. 9 data.

### Condition 3. No public side channels

Zero biomarker presence/state or soft `HOLD` in public trailers, `refs/notes/vowit`, outer `vowit-t2-env-v1`, `Provenance-Version`, `sig_version`, `alg_id`, or public CI check statuses/conclusions/logs/merge gates. Soft `HOLD` / confidence notes run strictly in an offline/private local verifier. Use constant-length padded ciphertext (§4.2). Use coarse freshness buckets only (`"fresh"` | `"stale"` | `"absent"`). Zero plaintext `biomarker_ext` hash in public commitments. Owner-only `T2` decryption keys.

Missing, stale, or drifted readings fail soft in that private verifier. They never hard-block commits and never surface on public CI.

### Condition 4. Hard-lock `cloud = Never` and isolate storage

- Hard-lock **`cloud = Never`** inside `vowit`. No `AskEach` / `KeepExisting` fallback. Any future cloud egress requires separate PLSI Privacy Guard `controller/egress` approval.
- Do not route health data through `ensembly-localmodel`, tailnet forwarding, or the shared bot computer. Zero health `input_ref` / timestamps / confidence logged to `calls.jsonl` or `Q9` backups.
- Dedicated host-local loopback-only (`127.0.0.1`) runtime on the same device as the wearable export. `0600` encrypted host-local model weights, never in git, agent workspace checkouts, cloud agents, or CI. Synthetic fixtures only in tests.
- Separate from the PLSI health store: never read PLSI instance directories or write PLSI `events.jsonl`. Any future shared feed uses a one-way owner-approved coarse snapshot emitter only. Zero outbound network egress.
- Schema isolation: lives strictly inside `vowit`'s own `T2` payload. Zero coupling to `ensembly-localmodel` or `ensembly-bundle`.

---

## 12. Red-to-green acceptance criteria (Steward `crates/vowit` pull request)

These tests land with the crate, not with this spec pull request. Golden vectors use clearly marked test-only ephemeral keys.

1. Valid commit + `vowit-note-v1` returns `PASS` (both `Ed25519` and `ML-DSA-65` verified).
2. Note transplanted to another commit (changed tree, parent order, or message) fails verification.
3. Tampered `ciphertext_sha256`, tampered `Ed25519` sig, or tampered `ML-DSA-65` sig fails verification (AND-combiner).
4. Tampered `kem_key_id` or `encapsulated_key_b64` fails `unwrap` GCM AAD check.
5. Redaction lint catches fixtures containing `/home/<example>`, a `100.x` CGNAT address, a tailnet DNS suffix, raw session/hostname patterns, or biomarker/health-key patterns in trailers or notes.
6. Round-trip `wrap` → `unwrap` reproduces exact `vowit-meta-v1` bytes.
7. `verify --mode hold` flags unsigned/invalid commits without falsely returning `PASS`; `--mode enforce` exits non-zero.
8. Deterministic committed golden test vectors (clearly marked test-only ephemeral keys).
9. Negative golden test vectors for `biomarker_ext`: omitted key, `""`, `"null"`, `{}`, `"ok"`, `1.0`, `[]`, `false`, `0`, and an extra unknown sibling key such as `biomarkers`. Both `wrap` and `unwrap` fail closed. Error output is non-echoing (rule and field path only).
10. Constant-length padding check: `vowit-t2-env-v1.bytes == 1040` for standard v1 metadata.

`hold` mode: unsigned commit → `HOLD` + exit `0`. Invalid signature → `FAIL` + exit `0`. `enforce` mode: `HOLD` or `FAIL` → non-zero exit.

---

## Appendix A. Canonical field order (sorted keys)

`vowit-meta-v1`: `agent_class`, `biomarker_ext`, `coarse_region`, `exec_env`, `harness`, `harness_bin_sha256`, `harness_version`, `host_alias`, `iana_tz`, `input_ref_sha256`, `receipt_id`, `schema_version`, `session_id`, `timestamp_utc`

Phase 1: `biomarker_ext` MUST be exact JSON `null`. Omitted key, `""`, `"null"`, `{}`, `[]`, `0`, `false`, floats, and unknown sibling keys are rejected.

`vowit-t2-env-v1`: `bytes`, `ciphertext_b64`, `ciphertext_sha256`, `encapsulated_key_b64`, `encryption_scheme`, `kem_key_id`, `nonce_b64`, `schema_version`

`vowit-sign-input-v1`: `alg_id`, `ciphertext_sha256`, `commit_tree_sha`, `message_sha256`, `parent_shas`, `receipt_id`, `schema_version`, `sig_version`, `sign_key_id`

`vowit-note-v1`: `alg_id`, `ciphertext_sha256`, `ed25519_sig_b64`, `mldsa65_sig_b64`, `receipt_id`, `schema_version`, `sig_version`, `sign_key_id`

Public signing bundle: `alg_id`, `ed25519_pk_b64`, `mldsa65_pk_b64`
