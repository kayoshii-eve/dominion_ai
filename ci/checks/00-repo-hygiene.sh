#!/usr/bin/env bash
# Fails when sources/ (any letter case) or a PDF is tracked, when a tracked file exceeds 1 MB,
# when shellcheck finds problems, or when git itself fails.
set -u -o pipefail

max_bytes=1048576
status=0

tmp="$(mktemp)" || exit 1
trap 'rm -f "$tmp"' EXIT

git_failed() {
  echo "error: git failed: $*"
  exit 1
}

tracked_sources="$(git ls-files -z -- ':(icase)sources' | tr '\0' '\n')" || git_failed "ls-files sources"
if [ -n "$tracked_sources" ]; then
  echo "error: files under sources/ are tracked (docs/adr/0007):"
  echo "$tracked_sources"
  status=1
fi

tracked_pdfs="$(git ls-files -z -- ':(icase)*.pdf' | tr '\0' '\n')" || git_failed "ls-files pdf"
if [ -n "$tracked_pdfs" ]; then
  echo "error: PDF files are tracked (docs/adr/0007):"
  echo "$tracked_pdfs"
  status=1
fi

git ls-files -z >"$tmp" || git_failed "ls-files"
while IFS= read -r -d '' file; do
  [ -f "$file" ] || continue
  size="$(wc -c <"$file")"
  if [ "$size" -gt "$max_bytes" ]; then
    echo "error: tracked file larger than 1 MB: $file ($size bytes)"
    status=1
  fi
done <"$tmp"

if command -v shellcheck >/dev/null 2>&1; then
  git ls-files -z -- 'ci/*.sh' 'tools/hooks/*' >"$tmp" || git_failed "ls-files scripts"
  scripts=()
  while IFS= read -r -d '' script; do
    scripts+=("$script")
  done <"$tmp"
  if [ "${#scripts[@]}" -gt 0 ]; then
    shellcheck "${scripts[@]}" || status=1
  fi
else
  echo "notice: shellcheck not found on PATH, skipping shell lint"
fi

exit "$status"
