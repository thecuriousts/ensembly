# vowit quickstart

Phase 1 commit provenance for this repo. The CLI lives in `crates/vowit` (`publish = false`) and uses ephemeral test keys only. Phase 2 biomarker capture stays blocked: no biomarker flags, env vars, readers, or health-data deps.

Local hooks are optional ergonomics. `git commit --no-verify` bypasses `pre-commit` and `commit-msg`; git still invokes `prepare-commit-msg` and `post-commit`, so leave the opt-in env vars unset when a commit must stay unsigned. CI remains the verification path. Advisory CI reports `HOLD` and does not block the pull request.

## Daily flow

Build the CLI, mint ephemeral keys, wrap metadata, commit with the receipt trailer, attach `refs/notes/vowit`, then verify.

```sh
cargo build --locked -p vowit
KEYDIR=$(mktemp -d)
target/debug/vowit keygen-ephemeral --out "$KEYDIR"

# meta.json is canonical vowit-meta-v1 with biomarker_ext set to JSON null.
# receipt_id is 32 lowercase hex and must match the trailer below.
target/debug/vowit wrap --meta meta.json --kem-pub "$KEYDIR/kem.pub" --out env.json

git commit -m "$(printf 'subject\n\nProvenance-Receipt: vowit:v1:<receipt_id>\n')"

target/debug/vowit sign --commit HEAD --env env.json --sign-priv "$KEYDIR/sign.priv.json" --attach-note

# keyring.json is a JSON array of sign.pub.json objects.
target/debug/vowit verify --commit HEAD --keyring keyring.json --mode hold
target/debug/vowit verify --commit HEAD --keyring keyring.json --mode enforce
```

`hold` prints JSON and exits `0` for `PASS`, `HOLD`, and `FAIL`. `enforce` exits non-zero for `HOLD` and `FAIL`. An unsigned commit is `HOLD` with `missing_note`.

## Optional local hooks

Nothing in this tree installs hooks. Copy them or point git at the templates:

```sh
git config core.hooksPath vowit/hooks
# or:
# cp vowit/hooks/prepare-commit-msg .git/hooks/prepare-commit-msg
# cp vowit/hooks/post-commit .git/hooks/post-commit
# chmod +x .git/hooks/prepare-commit-msg .git/hooks/post-commit
```

Opt in per commit. Unset vars leave the commit unchanged.

```sh
export VOWIT_RECEIPT_ID=<32-hex>
# or wrap during prepare-commit-msg:
export VOWIT_META=meta.json
export VOWIT_KEM_PUB="$KEYDIR/kem.pub"
export VOWIT_ENV_OUT=env.json

export VOWIT_ENV=env.json
export VOWIT_SIGN_PRIV="$KEYDIR/sign.priv.json"
# optional: VOWIT_STRICT=1 makes hook failures non-zero
```

`prepare-commit-msg` skips merge, squash, and amend, and skips a message that already has `Provenance-Receipt:`. `post-commit` runs `vowit sign --commit HEAD --env "$VOWIT_ENV" --sign-priv "$VOWIT_SIGN_PRIV" --attach-note`. Private key bytes stay in the `0600` file.

## `refs/notes/vowit` refspec

Git does not fetch notes by default. Use the helper:

```sh
vowit/hooks/vowit-notes.sh print origin
vowit/hooks/vowit-notes.sh configure origin
vowit/hooks/vowit-notes.sh push origin
vowit/hooks/vowit-notes.sh fetch origin
```

`configure` adds `+refs/notes/vowit:refs/notes/vowit` once. `push` sends `refs/notes/vowit` without force. `print` shows the commands and leaves config unchanged.

## Tests

```sh
cargo test --locked -p vowit
vowit/hooks/test-hooks.sh
```

The hook test uses a temp repo, ephemeral keys, and an empty keyring `[]` so unsigned commits report `HOLD` JSON and exit `0`.
