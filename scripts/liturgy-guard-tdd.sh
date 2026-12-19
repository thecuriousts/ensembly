#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
dir="tests/tdd"
if [[ ! -d "$dir" ]] || [[ -z "$(find "$dir" -type f -name 'test_*.py' | head -n 1)" ]]; then
  echo "missing tests in $dir" >&2
  exit 1
fi
python3 -m unittest discover -s "$dir" -p 'test_*.py' -v
