#!/usr/bin/env bash
# Prints one word that names everything the mutation checks read (31-engine-mutations-K.sh): the
# committed trees engine/, data/, ci/ and .github/, and the compiler. check_mutations.sh copies
# only the crate and data/, so a commit that changes nothing here gives the same verdict, and the
# workflow does not repeat a shard that passed with the same word. It reads the commit, not the
# working tree, and stops when a tree or the compiler is missing.
set -euo pipefail
cd "$(dirname "$0")/.."
trees=(engine data ci .github)
listed=$(git ls-tree HEAD "${trees[@]}")
[[ $(grep -c '^040000 tree ' <<<"$listed") == "${#trees[@]}" ]] || {
  echo "mutation-inputs: the commit lacks one of: ${trees[*]}" >&2
  exit 1
}
compiler=$(rustc -vV)
printf '%s\n%s\n' "$listed" "$compiler" | git hash-object --stdin
