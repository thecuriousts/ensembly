#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
for layer in bdd tdd mbt pbt mutate coverage crap formal rc drift; do
  script="scripts/liturgy-guard-${layer}.sh"
  if [[ ! -f "$script" ]]; then
    echo "missing $script" >&2
    exit 1
  fi
  if [[ ! -x "$script" ]]; then
    echo "not executable $script" >&2
    exit 1
  fi
  echo "== liturgy-guard ${layer} =="
  bash "$script"
done
echo "liturgy-guard passed"
