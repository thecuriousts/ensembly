#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

report_out="${LITURGY_REPORT_OUT:-}"
layers_file=""
overall="pass"

write_report() {
  if [[ -z "$report_out" ]] || [[ -z "$layers_file" ]]; then
    return 0
  fi
  local commit
  commit="$(git rev-parse HEAD 2>/dev/null || echo unknown)"
  python3 - "$report_out" "$commit" "$overall" "$layers_file" <<'PY'
import json, sys
from pathlib import Path
out_path, commit, overall, layers_path = sys.argv[1:5]
layers = []
for line in Path(layers_path).read_text(encoding="utf-8").splitlines():
    if not line:
        continue
    name, status, duration_ms = line.split("\t")
    layers.append({"name": name, "status": status, "duration_ms": int(duration_ms)})
report = {
    "schema_version": "liturgy-report.v1",
    "repo": "thecuriousts/ensembly",
    "commit": commit,
    "status": overall,
    "layers": layers,
}
dest = Path(out_path)
dest.parent.mkdir(parents=True, exist_ok=True)
dest.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
PY
  rm -f "$layers_file"
}

if [[ -n "$report_out" ]]; then
  layers_file="$(mktemp)"
  trap 'rc=$?; if [[ $rc -ne 0 ]]; then overall="fail"; fi; write_report' EXIT
fi

now_ms() {
  python3 -c 'import time; print(int(time.monotonic() * 1000))'
}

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
  start="$(now_ms)"
  if bash "$script"; then
    end="$(now_ms)"
    if [[ -n "$layers_file" ]]; then
      printf '%s\tpass\t%d\n' "$layer" "$((end - start))" >> "$layers_file"
    fi
  else
    end="$(now_ms)"
    if [[ -n "$layers_file" ]]; then
      printf '%s\tfail\t%d\n' "$layer" "$((end - start))" >> "$layers_file"
    fi
    overall="fail"
    exit 1
  fi
done
echo "liturgy-guard passed"
