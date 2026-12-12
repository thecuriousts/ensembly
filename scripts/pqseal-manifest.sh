#!/bin/sh
# pqseal tree hash: SRC holds pqseal.rs and pqseal/. For each file, relative to SRC
# and sorted bytewise (LC_ALL=C), emit "path\0sha256hex\n"; the hash is sha256 of that stream.
# Usage: pqseal-manifest.sh SRC            print the hash
#        pqseal-manifest.sh --check SRC M  exit 1 unless the hash equals the first word of M
set -eu
tree_hash() {
  (cd "$1" && { echo pqseal.rs; find pqseal -type f; } | LC_ALL=C sort | while IFS= read -r f; do
    printf '%s\0%s\n' "$f" "$(sha256sum "$f" | cut -d' ' -f1)"
  done) | sha256sum | cut -d' ' -f1
}
if [ "${1:-}" = "--check" ] && [ $# -eq 3 ]; then
  want=$(cut -d' ' -f1 "$3" | head -n1)
  got=$(tree_hash "$2")
  [ "$got" = "$want" ] || { printf 'FAIL pqseal tree %s != manifest %s\n' "$got" "$want" >&2; exit 1; }
  printf 'ok: pqseal tree %s\n' "$got"
elif [ $# -eq 1 ]; then
  tree_hash "$1"
else
  printf 'usage: pqseal-manifest.sh SRC | --check SRC MANIFEST\n' >&2
  exit 2
fi
