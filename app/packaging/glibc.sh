#!/usr/bin/env bash
# glibc.sh <version> <file or folder>...: fails when a program or library there needs a newer glibc than <version>.
set -euo pipefail
max=$1; shift
bad=0; seen=0
while IFS= read -r -d '' f; do
  needs=$({ objdump -T "$f" 2>/dev/null || true; } | { grep -oE 'GLIBC_2\.[0-9]+' || true; } | sort -Vu | tail -1)
  [ -n "$needs" ] || continue
  seen=1
  if [ "$(printf '%s\n' "GLIBC_$max" "$needs" | sort -V | tail -1)" != "GLIBC_$max" ]; then
    echo "::error::$f needs $needs, and GLIBC_$max is the most it may" >&2
    bad=1
  fi
done < <(find "$@" -type f -print0)
[ "$seen" = 1 ] || { echo "::error::nothing in $* names a glibc" >&2; exit 1; }
exit $bad
