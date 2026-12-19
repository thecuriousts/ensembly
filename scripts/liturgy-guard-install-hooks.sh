#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
hook_dir=".git/hooks"
if [[ ! -d "$hook_dir" ]]; then
  echo "missing $hook_dir" >&2
  exit 1
fi
hook="$hook_dir/pre-push"
cat > "$hook" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
root="$(git rev-parse --show-toplevel)"
cd "$root"
bash scripts/liturgy-guard.sh
EOF
chmod +x "$hook"
echo "installed $hook"
