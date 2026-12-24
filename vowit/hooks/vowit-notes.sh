#!/bin/sh
# Ergonomic helper for refs/notes/vowit. Safe by default: no force-push.
# Usage: vowit-notes.sh configure|push|fetch|print [remote]
set -eu

CMD=${1:-}
REMOTE=${2:-origin}
REFSPEC='+refs/notes/vowit:refs/notes/vowit'
NOTE_REF='refs/notes/vowit'

usage() {
  printf 'usage: vowit-notes.sh configure|push|fetch|print [remote]\n' >&2
  exit 2
}

need_remote() {
  if ! git remote get-url "$REMOTE" >/dev/null 2>&1; then
    printf 'vowit-notes: remote %s is not configured\n' "$REMOTE" >&2
    exit 1
  fi
}

print_cmds() {
  printf 'git config --add remote.%s.fetch %s\n' "$REMOTE" "$REFSPEC"
  printf 'git fetch --no-tags %s %s\n' "$REMOTE" "$REFSPEC"
  printf 'git push %s %s\n' "$REMOTE" "$NOTE_REF"
}

case $CMD in
  print)
    print_cmds
    ;;
  configure)
    need_remote
    if git config --get-all "remote.$REMOTE.fetch" 2>/dev/null | grep -Fxq "$REFSPEC"; then
      exit 0
    fi
    git config --add "remote.$REMOTE.fetch" "$REFSPEC"
    ;;
  fetch)
    need_remote
    git fetch --no-tags "$REMOTE" "$REFSPEC"
    ;;
  push)
    need_remote
    git push "$REMOTE" "$NOTE_REF"
    ;;
  *)
    usage
    ;;
esac
