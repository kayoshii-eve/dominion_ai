#!/usr/bin/env bash
# The mutations are split over the CI jobs mutations-1 to mutations-N (31-engine-mutations-K.sh,
# each running engine/check_mutations.sh --shard K/N). This requires that no mutation is left
# out or run twice: the shard files are exactly 1 to N, each in its own part and with the same N,
# and the shards' lists (check_mutations.sh --list --shard K/N), put back in the order of the
# full list, are the full list. The script to ask is the first argument (default: the real one).
set -euo pipefail
cd "$(dirname "$0")/../.."
script=${1:-engine/check_mutations.sh}
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
fail() {
  echo "34-engine-mutation-shards: FAILED: $*" >&2
  exit 1
}

if [[ -e ci/checks/31-engine-mutations.sh ]]; then
  fail "ci/checks/31-engine-mutations.sh runs every mutation again next to the shards"
fi
files=(ci/checks/31-engine-mutations-*.sh)
n=${#files[@]}
[[ -e ${files[0]} ]] || fail "no ci/checks/31-engine-mutations-K.sh file"
for ((k = 1; k <= n; k++)); do
  file=ci/checks/31-engine-mutations-$k.sh
  [[ -e $file ]] || fail "$n shard files, but $file is missing"
  grep -qxF "# ci-part: mutations-$k" "$file" || fail "$file is not in the part mutations-$k"
  grep -qxF "./check_mutations.sh --no-unit-tests --shard $k/$n" "$file" ||
    fail "$file does not run './check_mutations.sh --no-unit-tests --shard $k/$n'"
done

"$script" --list >"$scratch/all"
total=$(wc -l <"$scratch/all" | tr -d ' ')
((total > 0)) || fail "$script lists no mutation"
: >"$scratch/joined"
for ((k = 1; k <= n; k++)); do
  "$script" --list --shard "$k/$n" >"$scratch/shard-$k"
  [[ -s $scratch/shard-$k ]] || fail "shard $k/$n holds no mutation"
  cat "$scratch/shard-$k" >>"$scratch/joined"
  echo "shard $k/$n: $(wc -l <"$scratch/shard-$k" | tr -d ' ') of $total mutations"
done
sort -n "$scratch/joined" >"$scratch/joined-sorted"
if ! diff "$scratch/all" "$scratch/joined-sorted" >"$scratch/diff"; then
  head -20 "$scratch/diff" >&2
  fail "the $n shards together are not the full list of $total mutations, each exactly once"
fi
echo "34-engine-mutation-shards: ok ($n shards, $total mutations, each in exactly one shard)"
