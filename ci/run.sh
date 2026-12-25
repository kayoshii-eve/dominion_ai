#!/usr/bin/env bash
# Runs every ci/checks/*.sh in sorted name order from the repository root.
# A check without the executable bit counts as a failure, so it cannot be skipped silently.
#
# With --part NAME, runs only the checks of that part. A check names its part on a line
# "# ci-part: NAME"; a check without one is in the part "rest". The workflow runs one job per
# part and passes --parts with its number of jobs: the run fails unless the checks name exactly
# that many parts, so a check whose part no job runs cannot pass unnoticed.
# With --list-parts, it prints the parts, one a line, and runs nothing.
set -u

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root" || exit 1

part=""
parts=""
list=no
if [ "$*" = "--list-parts" ]; then
  list=yes
  shift
fi
while [ "$#" -ge 2 ] && [ -n "$2" ]; do
  case "$1" in
    --part) part="$2" ;;
    --parts) parts="$2" ;;
    *) break ;;
  esac
  shift 2
done
if [ "$#" -gt 0 ]; then
  echo "usage: ci/run.sh [--list-parts | --part NAME [--parts N]]"
  exit 2
fi

if [ -n "$parts" ] && ! [[ $parts =~ ^[1-9][0-9]{0,3}$ ]]; then
  echo "--- FAILED: --parts must be a positive integer of one to four digits, got: $parts"
  exit 2
fi

part_of() {
  local name
  name="$(sed -n 's/^# ci-part: *\([a-z0-9-]*\) *$/\1/p' "$1" | head -1)"
  echo "${name:-rest}"
}

known="$(for check in ci/checks/*.sh; do [ -e "$check" ] && part_of "$check"; done | sort -u)"
if [ "$list" = yes ]; then
  echo "$known"
  exit 0
fi

if [ -n "$part" ]; then
  listed="$(tr '\n' ' ' <<<"$known" | sed 's/ $//')"
  if ! grep -qxF -- "$part" <<<"$known"; then
    echo "--- FAILED: no check is in part $part; the parts are: $listed"
    exit 1
  fi
  if [ -n "$parts" ] && [ "$(wc -l <<<"$known")" -ne "$parts" ]; then
    echo "--- FAILED: the checks name the parts $listed, but the workflow runs $parts jobs"
    exit 1
  fi
fi

failed=()
count=0

for check in ci/checks/*.sh; do
  [ -e "$check" ] || continue
  if [ -n "$part" ] && [ "$(part_of "$check")" != "$part" ]; then
    continue
  fi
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
