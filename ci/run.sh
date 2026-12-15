#!/usr/bin/env bash
# Runs every ci/checks/*.sh in sorted name order from the repository root.
# A check without the executable bit counts as a failure, so it cannot be skipped silently.
set -u

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root" || exit 1

failed=()
count=0

for check in ci/checks/*.sh; do
  [ -e "$check" ] || continue
  if [ ! -x "$check" ]; then
    echo "--- FAILED (not executable, run chmod +x): $check"
    failed+=("$check")
    continue
  fi
  count=$((count + 1))
  echo "=== $check"
  if "$check"; then
    echo "--- ok: $check"
  else
    status=$?
    echo "--- FAILED (exit $status): $check"
    failed+=("$check")
  fi
done

echo
echo "=== summary: $count check(s), ${#failed[@]} failed"
if [ "${#failed[@]}" -gt 0 ]; then
  printf 'failed: %s\n' "${failed[@]}"
  exit 1
fi
