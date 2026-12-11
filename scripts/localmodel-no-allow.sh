#!/usr/bin/env bash
# Fail if any Rust file under the given directories silences dead_code, an unused lint, or
# the warnings group (which includes both). Spaced forms such as `# [allow(...)]` count too.
# Catches single-line and multi-line #[allow(...)] and #[expect(...)], inner #![...],
# and the same lints inside #[cfg_attr(..., allow(...))].
#   localmodel-no-allow.sh DIR...    scan DIR...
#   localmodel-no-allow.sh --self-test    prove the scan catches planted examples
set -euo pipefail

scan() {
  local hits
  hits=$(find "$@" -name '*.rs' -print0 | xargs -0 -r perl -0777 -ne '
    while (/(#\s*!?\s*\[(?:[^\[\]]|\[[^\[\]]*\])*\])/g) {
      my $attr = $1;
      if ($attr =~ /\b(?:allow|expect)\s*\(/ && $attr =~ /\b(?:dead_code|unused\w*|warnings)\b/) {
        $attr =~ s/\s+/ /g;
        print "$ARGV: $attr\n";
      }
    }
  ')
  if [ -n "$hits" ]; then
    echo "$hits"
    return 1
  fi
}

self_test() {
  local dir
  dir=$(mktemp -d)
  trap 'rm -rf "$dir"' RETURN
  mkdir "$dir/planted" "$dir/clean"
  printf '#[allow(dead_code)]\nfn a() {}\n' >"$dir/planted/single.rs"
  printf '#[allow(\n    clippy::too_many_lines,\n    dead_code\n)]\nfn b() {}\n' >"$dir/planted/multi.rs"
  printf '#[cfg_attr(test, allow(unused_variables))]\nfn c() {}\n' >"$dir/planted/cfg_attr.rs"
  printf '#[cfg_attr(\n    feature = "x",\n    expect(unused_imports)\n)]\nfn d() {}\n' >"$dir/planted/cfg_attr_multi.rs"
  printf '#![allow(unused)]\n' >"$dir/planted/inner.rs"
  printf '#[allow(warnings)]\nfn h() {}\n' >"$dir/planted/warnings.rs"
  printf '#[expect(\n    warnings\n)]\nfn i() {}\n' >"$dir/planted/expect_warnings.rs"
  printf '#[cfg_attr(test, allow(warnings))]\nfn j() {}\n' >"$dir/planted/cfg_attr_warnings.rs"
  printf '# [allow(dead_code)]\nfn k() {}\n' >"$dir/planted/spaced.rs"
  printf '#[derive(Debug)]\n// dead_code is deleted, never silenced\nfn e() {}\n#[allow(clippy::too_many_lines)]\nfn f() {}\n#[cfg_attr(test, derive(Clone))]\nstruct G;\n' >"$dir/clean/ok.rs"
  local missed=0 file
  for file in "$dir"/planted/*.rs; do
    if scan "$file" >/dev/null; then
      echo "self-test: missed ${file##*/}"
      missed=1
    fi
  done
  if ! scan "$dir/clean" >/dev/null; then
    echo "self-test: flagged clean code"
    missed=1
  fi
  [ "$missed" -eq 0 ] && echo "self-test: caught all planted examples, left clean code alone"
  return "$missed"
}

if [ "${1:-}" = "--self-test" ]; then
  self_test
else
  [ "$#" -gt 0 ] || { echo "usage: $0 DIR... | --self-test" >&2; exit 2; }
  if scan "$@"; then
    exit 0
  fi
  echo "unused code is deleted, never silenced" >&2
  exit 1
fi
