#!/usr/bin/env bash
# landed.sh OWNER/REPO SHA: exits 0 when every part of the checks has passed on this commit and
# none failed there, by the check runs GitHub keeps of it (`gh`). It exits 1 in every other case,
# a question GitHub does not answer included, so that the caller runs the checks.
set -euo pipefail
cd "$(dirname "$0")/.."
runs=$(gh api --paginate "repos/$1/commits/$2/check-runs?per_page=100" \
  --jq '.check_runs[] | select(.app.slug == "github-actions") | "\(.name): \(.conclusion)"') || exit 1
parts=$(ci/run.sh --list-parts)
[ -n "$parts" ] || exit 1
for part in $parts; do
  if ! grep -qxF "ci ($part): success" <<<"$runs" || grep -qxE "ci \($part\): (failure|timed_out)" <<<"$runs"; then
    echo "landed: $part has not passed on $2"
    exit 1
  fi
done
echo "landed: $(wc -w <<<"$parts" | tr -d ' ') parts passed on $2"
