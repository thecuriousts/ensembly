#!/bin/sh
# Install the ensembly CLI from this checkout and wire it into one or more harnesses.
# Local checkout only: no curl|sh, no sudo, no toolchain installs, no marketplace edits.
# Safe to re-run. Exit 0 done, 1 a step failed or a prerequisite is missing, 2 bad arguments.
set -eu

usage() {
  cat <<'EOF'
usage: scripts/install.sh [--harness cursor|claude|grok|cli|all] [--prefix DIR] [--update] [--from-source] [--features LIST] [--dry-run]

  --harness H   what to wire after the CLI is installed (default: cli)
                  cli     the `ensembly` binary only
                  cursor  copy the ensembly plugin into ~/.cursor/plugins/local
                  claude  link the ensembly skills into ${CLAUDE_CONFIG_DIR:-~/.claude}/skills
                  grok    print how to load the plugin in Grok Bot (writes nothing)
                  all     every one of the above
  --prefix DIR  install root; the binary lands in DIR/bin (default: cargo's own)
  --update      git pull --ff-only in this checkout, then reinstall
  --from-source skip GitHub release assets; build with cargo only
  --features LIST
                comma-separated cargo features for a source build.
                Default: features already enabled on the installed binary.
                ENSEMBLY_FEATURES is that list when this flag is omitted.
  --dry-run     print every command, run none
EOF
}

say() { printf '%s\n' "$*"; }
warn() { printf 'warn: %s\n' "$*" >&2; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

# Print each command; run it unless --dry-run.
run() {
  printf '+ %s\n' "$*"
  [ "$DRY_RUN" = 1 ] || "$@"
}

# install.root from cargo config (after CARGO_INSTALL_ROOT); else $CARGO_HOME.
install_root_from_toml() {
  file=$1
  [ -f "$file" ] || return 1
  awk '
    /^\[install\]/ { in_install=1; next }
    /^\[/ { in_install=0 }
    in_install && /^[[:space:]]*root[[:space:]]*=/ {
      sub(/^[^=]*=[[:space:]]*/, "", $0)
      gsub(/"/, "", $0)
      gsub(/\047/, "", $0)
      sub(/[[:space:]]*#.*$/, "", $0)
      gsub(/[[:space:]]+$/, "", $0)
      print $0
      exit 0
    }
  ' "$file"
}

expand_tilde() {
  p=$1
  if [ "$p" = "~" ]; then
    printf '%s' "$HOME"
  elif [ "${p#\~/}" != "$p" ]; then
    printf '%s' "$HOME/${p#\~/}"
  else
    printf '%s' "$p"
  fi
}

cargo_install_root() {
  if [ -n "${CARGO_INSTALL_ROOT:-}" ]; then
    printf '%s' "$CARGO_INSTALL_ROOT"
    return 0
  fi
  cargo_home=${CARGO_HOME:-$HOME/.cargo}
  for file in "$REPO/.cargo/config.toml" "$cargo_home/config.toml" "$cargo_home/config"; do
    root=$(install_root_from_toml "$file" 2>/dev/null || true)
    if [ -n "$root" ]; then
      expand_tilde "$root"
      return 0
    fi
  done
  printf '%s' "$cargo_home"
}

HARNESS=cli
PREFIX=
UPDATE=0
FROM_SOURCE=0
DRY_RUN=0
FEATURES_SET=0
FEATURES_RAW=
while [ $# -gt 0 ]; do
  case $1 in
    --harness) [ $# -ge 2 ] || { usage >&2; exit 2; }; HARNESS=$2; shift 2 ;;
    --harness=*) HARNESS=${1#--harness=}; shift ;;
    --prefix) [ $# -ge 2 ] || { usage >&2; exit 2; }; PREFIX=$2; shift 2 ;;
    --prefix=*) PREFIX=${1#--prefix=}; shift ;;
    --update) UPDATE=1; shift ;;
    --from-source) FROM_SOURCE=1; shift ;;
    --features) [ $# -ge 2 ] || { usage >&2; exit 2; }; FEATURES_SET=1; FEATURES_RAW=$2; shift 2 ;;
    --features=*) FEATURES_SET=1; FEATURES_RAW=${1#--features=}; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) printf 'error: unknown argument: %s\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done
if [ "$FEATURES_SET" = 0 ] && [ "${ENSEMBLY_FEATURES+x}" = x ]; then
  FEATURES_SET=1
  FEATURES_RAW=$ENSEMBLY_FEATURES
fi
case $HARNESS in
  cursor|claude|grok|cli|all) ;;
  *) printf 'error: --harness must be cursor, claude, grok, cli or all (got %s)\n' "$HARNESS" >&2; exit 2 ;;
esac
REPO=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
# shellcheck disable=SC1091
. "$REPO/scripts/resolve_release_location.sh"
PLUGIN=$REPO/marketplaces/grokbot/ensembly
[ -f "$REPO/crates/ensembly-kernel/Cargo.toml" ] || die "not an ensembly checkout: $REPO"
[ -d "$PLUGIN/skills" ] || die "plugin folder missing: $PLUGIN"
: "${HOME:?HOME must be set}"

release_target() {
  os=$(uname -s)
  arch=$(uname -m)
  case $os in
    Darwin)
      case $arch in
        arm64) printf '%s' 'aarch64-apple-darwin' ;;
        x86_64) printf '%s' 'x86_64-apple-darwin' ;;
        *) return 1 ;;
      esac ;;
    Linux)
      case $arch in
        x86_64) printf '%s' 'x86_64-unknown-linux-gnu' ;;
        aarch64|arm64) printf '%s' 'aarch64-unknown-linux-gnu' ;;
        *) return 1 ;;
      esac ;;
    *) return 1 ;;
  esac
}

release_repo_root() {
  printf '%s' "${ENSEMBLY_RELEASE_REPO:-https://github.com/thecuriousts/ensembly}"
}

# Verify one asset using its line from SHA256SUMS. Fail closed on missing file or bad digest.
verify_release_checksum() {
  sums_file=$1
  asset_name=$2
  if [ ! -f "$sums_file" ]; then
    die "release checksum file missing: $sums_file"
  fi
  dir=$(CDPATH='' cd -- "$(dirname -- "$sums_file")" && pwd)
  # shellcheck disable=SC2155
  line=$(grep -F " ${asset_name}" "$sums_file" || true)
  if [ -z "$line" ]; then
    die "no SHA256SUMS entry for ${asset_name}"
  fi
  if [ ! -f "${dir}/${asset_name}" ]; then
    die "release asset missing for checksum: ${asset_name}"
  fi
  if ! (cd "$dir" && printf '%s\n' "$line" | checksum_from_sums -); then
    die "checksum verification failed for ${asset_name}"
  fi
}

checksum_from_sums() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum -c "$@"
  else
    shasum -a 256 -c "$@"
  fi
}

release_repo_canonical() {
  printf '%s' "$1" | sed 's#/*$##'
}

resolve_latest_release_tag() {
  root=$(release_repo_canonical "$1")
  loc=""
  loc=$(curl -sS -D - -o /dev/null "${root}/releases/latest" 2>/dev/null | awk '/^[Ll]ocation:/ {sub(/\r$/,"",$2); print $2; exit}') || loc=
  if [ -z "$loc" ]; then
    return 1
  fi
  tag=""
  tag=$(resolve_release_location "$root" "$loc") || return 1
  printf '%s' "$tag"
}

try_install_from_release() {
  root=$(release_repo_root)
  tgt=$1
  tag=""
  tag=$(resolve_latest_release_tag "$root") || return 1
  ver=${tag#ensembly-cli--v}
  asset="ensembly-${ver}-${tgt}.tar.gz"
  base="${root}/releases/download/${tag}"
  say "release asset $asset"
  if ! curl -fsSL -o "$2/$asset" "${base}/${asset}"; then
    return 1
  fi
  if ! curl -fsSL -o "$2/SHA256SUMS" "${base}/SHA256SUMS"; then
    die "failed to download SHA256SUMS for ${tag}"
  fi
  verify_release_checksum "$2/SHA256SUMS" "$asset"
  run tar -xzf "$2/$asset" -C "$2"
  unpacked="$2/ensembly-${ver}-${tgt}/ensembly"
  [ -f "$unpacked" ] || die "release archive missing binary: $unpacked"
  if [ -n "$PREFIX" ]; then
    run mkdir -p "$PREFIX/bin"
    run cp "$unpacked" "$PREFIX/bin/ensembly"
    run chmod +x "$PREFIX/bin/ensembly"
    BIN_DIR=$PREFIX/bin
  else
    root_bin=$(cargo_install_root)
    run mkdir -p "${root_bin}/bin"
    run cp "$unpacked" "${root_bin}/bin/ensembly"
    run chmod +x "${root_bin}/bin/ensembly"
    BIN_DIR=$(CDPATH='' cd -- "${root_bin}" && pwd)/bin
  fi
  case $(uname -s) in
    Darwin)
      quarantine_path="${BIN_DIR}/ensembly"
      warn "If macOS blocks the binary, run: xattr -d com.apple.quarantine ${quarantine_path:?}"
      ;;
  esac
  return 0
}

# --- prerequisites: report, never install ---
need_cargo=1
missing=0
if ! command -v git >/dev/null 2>&1; then
  missing=1
  warn "git not found. Install it from your OS packages (macOS: xcode-select --install; Debian/Ubuntu: apt install git; Fedora: dnf install git)."
fi
target=$(release_target 2>/dev/null || true)
if [ "$FROM_SOURCE" = 0 ] && [ -n "$target" ] && command -v curl >/dev/null 2>&1; then
  need_cargo=0
fi
if [ "$need_cargo" = 1 ]; then
  if ! command -v cargo >/dev/null 2>&1; then
    missing=1
    warn "cargo not found. Install Rust with rustup: see https://rustup.rs and read the installer before you run it."
    warn "rust-toolchain.toml pins the toolchain; rustup fetches it on the first build."
  elif ! command -v rustup >/dev/null 2>&1; then
    warn "rustup not found; cargo must already be the version in rust-toolchain.toml."
  fi
fi
[ "$missing" = 0 ] || die "missing prerequisites above; re-run when they are on PATH"
if [ -n "$PREFIX" ] && [ "$DRY_RUN" = 0 ]; then
  mkdir -p -- "$PREFIX"
  PREFIX=$(CDPATH='' cd -- "$PREFIX" && pwd)
fi
say "repo $REPO"
say "harness $HARNESS"

# --- update ---
if [ "$UPDATE" = 1 ]; then
  run git -C "$REPO" pull --ff-only
fi

# Keep cargo features already enabled (opportunity-finder and any later pack).
# BIN/ensembly-features records the list. `ensembly features` is the report;
# an older binary is probed with `ensembly apps --help` (exit 0 means the pack).
# feat_names is the space-separated result of the collectors below.

collect_feature_names() {
  text=$1
  status=0
  names=$(printf '%s\n' "$text" | awk '
    /^[[:space:]]*$/ { next }
    /^[[:space:]]*#/ { next }
    {
      gsub(/,/, " ")
      n = split($0, parts, /[[:space:]]+/)
      for (i = 1; i <= n; i++) {
        if (parts[i] == "") continue
        if (parts[i] !~ /^[A-Za-z0-9][A-Za-z0-9_-]*$/) exit 2
        print parts[i]
      }
    }
  ') || status=$?
  if [ "$status" -ne 0 ]; then
    return 1
  fi
  feat_names=$(printf '%s\n' "$names" | awk 'NF { print }' | sort -u | awk '
    NF { if (line != "") line = line " "; line = line $0 }
    END { printf "%s", line }
  ')
}

installed_bin_path() {
  if [ -n "$PREFIX" ]; then
    printf '%s\n' "$PREFIX/bin/ensembly"
  else
    root_bin=$(cargo_install_root)
    printf '%s\n' "${root_bin}/bin/ensembly"
  fi
}

# Sets feat_names. Exit 0 when the report is readable.
probe_binary_features() {
  bin=$1
  status=0
  out=$("$bin" features 2>/dev/null) || status=$?
  if [ "$status" -eq 0 ]; then
    collect_feature_names "$out" || return 1
    return 0
  fi
  if [ "$status" -ne 2 ]; then
    return 1
  fi
  status=0
  "$bin" apps --help >/dev/null 2>&1 || status=$?
  if [ "$status" -eq 0 ]; then
    feat_names=opportunity-finder
    return 0
  fi
  if [ "$status" -eq 2 ]; then
    feat_names=
    return 0
  fi
  return 1
}

# Binary report union the recorded file. Missing binary and missing file is
# an empty list (a first install). A binary that will not answer, with no
# readable file, is unknown.
probe_installed_features() {
  bin=$1
  file="$(dirname -- "$bin")/ensembly-features"
  from_bin=
  from_file=
  have_bin=0
  have_file=0
  if [ -x "$bin" ] && probe_binary_features "$bin"; then
    have_bin=1
    from_bin=$feat_names
  fi
  if [ -f "$file" ]; then
    text=$(cat "$file" 2>/dev/null) || text=
    if collect_feature_names "$text"; then
      have_file=1
      from_file=$feat_names
    fi
  fi
  if [ "$have_bin" = 1 ] || [ "$have_file" = 1 ]; then
    collect_feature_names "$from_bin $from_file"
    return 0
  fi
  if [ ! -e "$bin" ] && [ ! -f "$file" ]; then
    feat_names=
    return 0
  fi
  return 1
}

# shellcheck disable=SC2086
features_missing() {
  prev=$1
  next=$2
  missing=
  for name in $prev; do
    case " $next " in
      *" $name "*) ;;
      *) missing="$missing $name" ;;
    esac
  done
  printf '%s' "${missing# }"
}

warn_features_unknown() {
  extra=
  if [ "${RELEASE_OK:-0}" = 1 ]; then
    extra=' The release asset was installed.'
  fi
  warn "features unknown:${extra} could not read enabled features from the installed ensembly. Optional packs may be dropped, including opportunity-finder (ensembly apps). Restore with: sh scripts/install.sh --from-source --features opportunity-finder"
}

warn_dropped() {
  shown=$(printf '%s' "$1" | tr ' ' ',')
  extra=
  if [ "${RELEASE_OK:-0}" = 1 ]; then
    extra=' The release asset was installed.'
  fi
  warn "dropped features: ${shown}.${extra} This install does not enable them. Restore with: sh scripts/install.sh --from-source --features ${shown}"
}

record_features() {
  dir=$1
  list=$2
  dest=$dir/ensembly-features
  printf '+ record features in %s\n' "$dest"
  if [ "$DRY_RUN" = 1 ]; then
    return 0
  fi
  tmp=$(mktemp "$dir/ensembly-features.XXXXXX") || die "mktemp failed"
  {
    printf '%s\n' '# ensembly cargo features, one name per line'
    # shellcheck disable=SC2086
    for name in $list; do
      printf '%s\n' "$name"
    done
  } > "$tmp"
  mv "$tmp" "$dest"
}

source_install() {
  set -- cargo install --path "$REPO/crates/ensembly-kernel" --locked --force --bin ensembly
  if [ -n "$BUILD_FEATURES" ]; then
    set -- "$@" --features "$(printf '%s' "$BUILD_FEATURES" | tr ' ' ',')"
  fi
  if [ -n "$PREFIX" ]; then
    set -- "$@" --root "$PREFIX"
  fi
  run "$@"
  if [ -n "$PREFIX" ]; then
    BIN_DIR=$PREFIX/bin
  else
    BIN_DIR=$(CDPATH='' cd -- "$(cargo_install_root)" && pwd)/bin
  fi
}

warn_source_feature_loss() {
  if [ "$PREV_KNOWN" = 0 ]; then
    warn_features_unknown
    return 0
  fi
  dropped=$(features_missing "$PREV_FEATURES" "$BUILD_FEATURES")
  if [ -n "$dropped" ]; then
    warn_dropped "$dropped"
  fi
}

note_release_feature_loss() {
  if [ "$PREV_KNOWN" = 0 ]; then
    warn_features_unknown
    rm -f "$BIN_DIR/ensembly-features"
    return 0
  fi
  if ! probe_binary_features "$BIN_DIR/ensembly"; then
    if [ -n "$PREV_FEATURES" ]; then
      warn_dropped "$PREV_FEATURES"
    fi
    rm -f "$BIN_DIR/ensembly-features"
    return 0
  fi
  new_features=$feat_names
  wanted=$PREV_FEATURES
  if [ "$FEATURES_SET" = 1 ] && collect_feature_names "$PREV_FEATURES $BUILD_FEATURES"; then
    wanted=$feat_names
  fi
  dropped=$(features_missing "$wanted" "$new_features")
  if [ -n "$dropped" ]; then
    warn_dropped "$dropped"
  fi
  # A release binary that omits a pack must not erase it from the recorded
  # list. The next source update unions that file with the binary probe.
  if collect_feature_names "$wanted $new_features"; then
    record_features "$BIN_DIR" "$feat_names"
  else
    record_features "$BIN_DIR" "$new_features"
  fi
}

# --- CLI ---
BUILD_FEATURES=
if [ "$FEATURES_SET" = 1 ]; then
  collect_feature_names "$FEATURES_RAW" || die "invalid feature name in --features / ENSEMBLY_FEATURES"
  BUILD_FEATURES=$feat_names
fi
PREV_KNOWN=0
PREV_FEATURES=
if probe_installed_features "$(installed_bin_path)"; then
  PREV_KNOWN=1
  PREV_FEATURES=$feat_names
fi
if [ "$FEATURES_SET" = 0 ] && [ "$PREV_KNOWN" = 1 ]; then
  BUILD_FEATURES=$PREV_FEATURES
fi

RELEASE_OK=0
if [ "$FROM_SOURCE" = 0 ] && [ -n "$target" ] && command -v curl >/dev/null 2>&1; then
  if [ "$DRY_RUN" = 1 ]; then
    say "+ try GitHub release asset for target $target ($(release_repo_root)/releases/latest redirect)"
  else
    tmp=$(mktemp -d) || die "mktemp failed"
    trap 'rm -rf "$tmp"' EXIT HUP INT TERM
    if try_install_from_release "$target" "$tmp"; then
      RELEASE_OK=1
    fi
    trap - EXIT HUP INT TERM
    rm -rf "$tmp"
  fi
fi
if [ "$RELEASE_OK" = 0 ]; then
  if [ "$FROM_SOURCE" = 0 ]; then
    warn "no matching release for $target; building from source with cargo"
  fi
  warn_source_feature_loss
  source_install
  record_features "$BIN_DIR" "$BUILD_FEATURES"
else
  note_release_feature_loss
fi
case :${PATH}: in
  *:"$BIN_DIR":*) ;;
  *) warn "$BIN_DIR is not on PATH. Add it, e.g.: export PATH=\"$BIN_DIR:\$PATH\"" ;;
esac
if [ "$DRY_RUN" = 0 ]; then
  [ -x "$BIN_DIR/ensembly" ] || die "installed binary missing: $BIN_DIR/ensembly"
  "$BIN_DIR/ensembly" version >/dev/null || die "installed binary does not run: $BIN_DIR/ensembly"
fi

# Link src at dest. An existing link to src is fine; anything else is left alone.
SKIPPED=0
link() {
  src=$1
  dest=$2
  if [ -L "$dest" ]; then
    cur=$(readlink "$dest")
    if [ "$cur" = "$src" ]; then
      say "ok $dest"
      return 0
    fi
    warn "skip $dest: links to $cur, not this checkout. Remove it and re-run to relink."
    SKIPPED=1
    return 0
  fi
  if [ -e "$dest" ]; then
    warn "skip $dest: exists and is not a link. Move it aside and re-run."
    SKIPPED=1
    return 0
  fi
  run mkdir -p "$(dirname -- "$dest")"
  run ln -s "$src" "$dest"
}

# Copy src to dest. Cursor skips symlinks in ~/.cursor/plugins/local that point outside it,
# so Cursor gets a real copy. A copy this script made (marker file) or an old link to src is
# replaced; anything else is left alone.
MARKER=.ensembly-installed-from
copy_plugin() {
  src=$1
  dest=$2
  if [ -L "$dest" ]; then
    cur=$(readlink "$dest")
    if [ "$cur" != "$src" ]; then
      warn "skip $dest: links to $cur, not this checkout. Remove it and re-run."
      SKIPPED=1
      return 0
    fi
    run rm -- "$dest"
  elif [ -e "$dest" ]; then
    if [ -f "$dest/$MARKER" ] && [ "$(cat "$dest/$MARKER")" = "$src" ]; then
      run rm -rf -- "$dest"
    else
      warn "skip $dest: exists and was not installed from this checkout. Move it aside and re-run."
      SKIPPED=1
      return 0
    fi
  fi
  # Marker first, then contents: an interrupted copy still carries the marker,
  # so the next run replaces it instead of skipping it.
  run mkdir -p "$dest"
  printf '+ record source in %s\n' "$dest/$MARKER"
  [ "$DRY_RUN" = 1 ] || printf '%s\n' "$src" > "$dest/$MARKER"
  run cp -R "$src/." "$dest/"
}

wire_cursor() {
  say "== cursor"
  copy_plugin "$PLUGIN" "$HOME/.cursor/plugins/local/ensembly"
  say "Restart Cursor (or run Developer: Reload Window), then load the \`ensembly\` skill. \`ensembly doctor --offline\` lists the plugin."
  say "The copy does not follow git pull; re-run this script (add --update to pull first) to refresh it. A re-run replaces the copy, so edits made inside it are lost."
}

wire_claude() {
  say "== claude"
  skills_dir=${CLAUDE_CONFIG_DIR:-$HOME/.claude}/skills
  for skill in "$PLUGIN"/skills/*/; do
    skill=${skill%/}
    link "$skill" "$skills_dir/${skill##*/}"
  done
  say "Start a new Claude Code session; the skills show as ensembly, record-layer, verified-retrieve."
  say "Per-session alternative (no links): claude --plugin-dir \"$PLUGIN\""
}

wire_grok() {
  say "== grok (manual; nothing written)"
  say "1. In Grok Bot, install a local plugin from this folder: $PLUGIN"
  say "2. In any bot, load the \`ensembly\` skill, then \`record-layer\` or \`verified-retrieve\`."
  say "3. Optional, Grok Build MCP (read-only memory and record view):"
  say "     cargo install --path \"$REPO/crates/ensembly-agents\" --locked --bin ensembly-mcp"
  say "     grok mcp add --scope project ensembly -- ensembly-mcp"
}

case $HARNESS in
  cursor) wire_cursor ;;
  claude) wire_claude ;;
  grok) wire_grok ;;
  all) wire_cursor; wire_claude; wire_grok ;;
  cli) ;;
esac

say "== next"
say "ensembly init            # writes ${XDG_CONFIG_HOME:-$HOME/.config}/ensembly/config.toml"
say "ensembly doctor --offline"
[ "$DRY_RUN" = 0 ] || say "dry run: nothing was changed"
[ "$SKIPPED" = 0 ] || die "some links or copies were skipped (see warnings)"
say "done"
