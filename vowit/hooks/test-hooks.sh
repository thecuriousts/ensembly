#!/bin/sh
# Exercise optional vowit hooks and refs/notes/vowit helpers in a temp repo.
# Uses ephemeral keys only. Host alias in fixtures: cloud-runner.
set -eu

ROOT=$(CDPATH='' cd -- "$(dirname "$0")/../.." && pwd)
HOOKS="$ROOT/vowit/hooks"
VOWIT_BIN=${VOWIT_BIN:-"$ROOT/target/debug/vowit"}
RECEIPT=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
FAILS=0

fail() {
  printf 'FAIL: %s\n' "$1" >&2
  FAILS=$((FAILS + 1))
}

pass() {
  printf 'ok: %s\n' "$1"
}

need_exec() {
  if [ ! -x "$1" ]; then
    fail "missing executable $1"
    return 1
  fi
  return 0
}

git_id() {
  git -c user.name=cloud-runner -c user.email=cloud-runner \
    -c commit.gpgsign=false "$@"
}

if [ ! -x "$VOWIT_BIN" ]; then
  cargo build --locked -p vowit --manifest-path "$ROOT/Cargo.toml"
fi
if [ ! -x "$VOWIT_BIN" ]; then
  printf 'vowit binary missing at %s\n' "$VOWIT_BIN" >&2
  exit 1
fi

need_exec "$HOOKS/prepare-commit-msg" || true
need_exec "$HOOKS/post-commit" || true
need_exec "$HOOKS/vowit-notes.sh" || true

WORKDIR=$(mktemp -d "${TMPDIR:-/tmp}/vowit-hooks.XXXXXX")
trap 'rm -rf "$WORKDIR"' EXIT INT HUP

KEYS="$WORKDIR/keys"
"$VOWIT_BIN" keygen-ephemeral --out "$KEYS" >/dev/null
META="$WORKDIR/meta.json"
# Canonical vowit-meta-v1 fixture. biomarker_ext stays JSON null.
printf '%s\n' '{"agent_class":"build","biomarker_ext":null,"coarse_region":null,"exec_env":"cloud","harness":"cursor-agent","harness_bin_sha256":null,"harness_version":"0.0.0","host_alias":"cloud-runner","iana_tz":"Etc/UTC","input_ref_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","receipt_id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","schema_version":"vowit-meta-v1","session_id":"sess-test-only","timestamp_utc":"2026-12-24T00:00:00Z"}' >"$META"

REPO="$WORKDIR/repo"
mkdir "$REPO"
cd "$REPO"
git_id init -q
git_id config user.name cloud-runner
git_id config user.email cloud-runner
git_id config commit.gpgsign false
printf 'one\n' >file.txt
git_id add file.txt
git_id commit -q -m 'unsigned base'
BASE=$(git rev-parse HEAD)

# --- prepare-commit-msg: opted out leaves the message untouched ---
MSG="$WORKDIR/msg-optout"
printf 'plain subject\n\n# comment\n' >"$MSG"
if "$HOOKS/prepare-commit-msg" "$MSG" message; then
  if grep -q 'Provenance-Receipt:' "$MSG"; then
    fail 'opted-out prepare-commit-msg appended a trailer'
  else
    pass 'opted-out prepare-commit-msg leaves message untouched'
  fi
else
  fail 'opted-out prepare-commit-msg exited non-zero'
fi

# --- prepare-commit-msg: skip merge / squash / amend ---
for src in merge squash commit; do
  MSG="$WORKDIR/msg-$src"
  printf 'skip %s\n' "$src" >"$MSG"
  if VOWIT_RECEIPT_ID=$RECEIPT "$HOOKS/prepare-commit-msg" "$MSG" "$src"; then
    if grep -q 'Provenance-Receipt:' "$MSG"; then
      fail "prepare-commit-msg mutated $src message"
    else
      pass "prepare-commit-msg skips $src"
    fi
  else
    fail "prepare-commit-msg $src exited non-zero"
  fi
done

# --- prepare-commit-msg: skip when trailer already present ---
MSG="$WORKDIR/msg-existing"
printf 'already\n\nProvenance-Receipt: vowit:v1:%s\n' "$RECEIPT" >"$MSG"
if VOWIT_RECEIPT_ID=$RECEIPT "$HOOKS/prepare-commit-msg" "$MSG" message; then
  COUNT=$(grep -c 'Provenance-Receipt:' "$MSG" || true)
  if [ "$COUNT" -eq 1 ]; then
    pass 'prepare-commit-msg skips existing Provenance-Receipt'
  else
    fail 'prepare-commit-msg duplicated Provenance-Receipt'
  fi
else
  fail 'prepare-commit-msg existing trailer exited non-zero'
fi

# --- prepare-commit-msg: VOWIT_RECEIPT_ID appends before comments ---
MSG="$WORKDIR/msg-receipt"
printf 'opt in\n\n# keep comment\n' >"$MSG"
if VOWIT_RECEIPT_ID=$RECEIPT "$HOOKS/prepare-commit-msg" "$MSG" message; then
  if grep -q "Provenance-Receipt: vowit:v1:$RECEIPT" "$MSG" &&
    awk '
      /^Provenance-Receipt:/ { seen=1 }
      /^# keep comment/ { if (!seen) exit 1 }
    ' "$MSG"; then
    pass 'prepare-commit-msg appends trailer before comments'
  else
    fail 'prepare-commit-msg trailer placement'
  fi
else
  fail 'prepare-commit-msg VOWIT_RECEIPT_ID exited non-zero'
fi

# --- prepare-commit-msg: wrap path writes envelope and trailer ---
MSG="$WORKDIR/msg-wrap"
ENV_OUT="$WORKDIR/wrap.env.json"
printf 'wrap path\n' >"$MSG"
if VOWIT_META="$META" VOWIT_KEM_PUB="$KEYS/kem.pub" VOWIT_ENV_OUT="$ENV_OUT" \
  VOWIT_BIN="$VOWIT_BIN" "$HOOKS/prepare-commit-msg" "$MSG" message; then
  if [ -f "$ENV_OUT" ] && grep -q "Provenance-Receipt: vowit:v1:$RECEIPT" "$MSG"; then
    pass 'prepare-commit-msg wrap path writes envelope and trailer'
  else
    fail 'prepare-commit-msg wrap path missing envelope or trailer'
  fi
else
  fail 'prepare-commit-msg wrap path exited non-zero'
fi

# --- live commit with hooks: trailer + post-commit note ---
git_id config core.hooksPath "$HOOKS"
printf 'two\n' >>file.txt
git_id add file.txt
ENV_LIVE="$WORKDIR/live.env.json"
"$VOWIT_BIN" wrap --meta "$META" --kem-pub "$KEYS/kem.pub" --out "$ENV_LIVE" >/dev/null
if VOWIT_RECEIPT_ID=$RECEIPT VOWIT_ENV="$ENV_LIVE" \
  VOWIT_SIGN_PRIV="$KEYS/sign.priv.json" VOWIT_BIN="$VOWIT_BIN" \
  git_id commit -q -m 'hook signed'; then
  LIVE=$(git rev-parse HEAD)
  if git log -1 --format=%B | grep -q "Provenance-Receipt: vowit:v1:$RECEIPT" &&
    git notes --ref=vowit show "$LIVE" >/dev/null 2>&1; then
    pass 'hooks append trailer and attach refs/notes/vowit'
  else
    fail 'live hook commit missing trailer or note'
  fi
else
  fail 'live hook commit failed'
fi

# --- --no-verify must not be blocked; git still runs prepare-commit-msg ---
printf 'three\n' >>file.txt
git_id add file.txt
if VOWIT_RECEIPT_ID=$RECEIPT git_id commit -q --no-verify -m 'no-verify commit'; then
  pass '--no-verify commit is not blocked by hooks'
else
  fail '--no-verify commit failed'
fi
printf 'three-b\n' >>file.txt
git_id add file.txt
if git_id commit -q --no-verify -m 'unsigned no-verify'; then
  if git log -1 --format=%B | grep -q 'Provenance-Receipt:'; then
    fail 'opted-out --no-verify commit gained a trailer'
  else
    pass 'opted-out --no-verify leaves commit unsigned'
  fi
else
  fail 'opted-out --no-verify commit failed'
fi

# --- post-commit failure is non-destructive unless VOWIT_STRICT=1 ---
git_id config --unset core.hooksPath
printf 'four\n' >>file.txt
git_id add file.txt
git_id commit -q -m "$(printf 'needs note\n\nProvenance-Receipt: vowit:v1:%s\n' "$RECEIPT")"
SOFT=$(git rev-parse HEAD)
if VOWIT_ENV="$WORKDIR/missing.env.json" VOWIT_SIGN_PRIV="$KEYS/sign.priv.json" \
  VOWIT_BIN="$VOWIT_BIN" "$HOOKS/post-commit"; then
  if [ "$(git rev-parse HEAD)" = "$SOFT" ]; then
    pass 'post-commit failure leaves commit in place'
  else
    fail 'post-commit failure moved HEAD'
  fi
else
  fail 'post-commit failure blocked without VOWIT_STRICT'
fi
if VOWIT_STRICT=1 VOWIT_ENV="$WORKDIR/missing.env.json" \
  VOWIT_SIGN_PRIV="$KEYS/sign.priv.json" VOWIT_BIN="$VOWIT_BIN" \
  "$HOOKS/post-commit"; then
  fail 'VOWIT_STRICT=1 post-commit succeeded on missing envelope'
else
  pass 'VOWIT_STRICT=1 post-commit fails loud'
fi

# --- vowit-notes.sh print / configure / fetch / push ---
REMOTE="$WORKDIR/remote.git"
git_id clone -q --bare "$REPO" "$REMOTE"
git_id remote add origin "$REMOTE"
PRINT=$("$HOOKS/vowit-notes.sh" print origin)
if printf '%s\n' "$PRINT" | grep -q "refs/notes/vowit" &&
  ! git config --get-all remote.origin.fetch | grep -q 'refs/notes/vowit'; then
  pass 'vowit-notes.sh print shows commands without changing config'
else
  fail 'vowit-notes.sh print mutated config or omitted refspec'
fi
"$HOOKS/vowit-notes.sh" configure origin
"$HOOKS/vowit-notes.sh" configure origin
FETCH_COUNT=$(git config --get-all remote.origin.fetch | grep -c 'refs/notes/vowit' || true)
if [ "$FETCH_COUNT" -eq 1 ]; then
  pass 'vowit-notes.sh configure is idempotent'
else
  fail "vowit-notes.sh configure count=$FETCH_COUNT"
fi
if git notes --ref=vowit show "$LIVE" >/dev/null 2>&1; then
  "$HOOKS/vowit-notes.sh" push origin
  git update-ref -d refs/notes/vowit
  "$HOOKS/vowit-notes.sh" fetch origin
  if git notes --ref=vowit show "$LIVE" >/dev/null 2>&1; then
    pass 'vowit-notes.sh push and fetch restore refs/notes/vowit'
  else
    fail 'vowit-notes.sh fetch did not restore note'
  fi
else
  fail 'live note missing before notes helper push'
fi

# --- unsigned commit + empty keyring [] is HOLD JSON exit 0 ---
EMPTY="$WORKDIR/empty-keyring.json"
printf '%s\n' '[]' >"$EMPTY"
set +e
HOLD_JSON=$("$VOWIT_BIN" verify --commit "$BASE" --keyring "$EMPTY" --mode hold)
HOLD_EC=$?
set -e
if [ "$HOLD_EC" -eq 0 ] &&
  printf '%s\n' "$HOLD_JSON" | grep -q '"verdict":"HOLD"'; then
  pass 'unsigned commit with empty keyring is HOLD exit 0'
else
  fail "empty keyring hold verify exit=$HOLD_EC json=$HOLD_JSON"
fi

if [ "$FAILS" -ne 0 ]; then
  printf '%s failure(s)\n' "$FAILS" >&2
  exit 1
fi
printf 'all hook checks passed\n'
exit 0
