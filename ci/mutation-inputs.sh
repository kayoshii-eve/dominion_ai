#!/usr/bin/env bash
# Prints one word that names everything the mutation checks read (31-engine-mutations-K.sh): the
# committed files, the compiler and the runner image. The workflow does not repeat a shard that
# passed with the same word. check_mutations.sh copies only the crate and data/, but cargo and git
# also read files at the root, so every top-level entry counts except the ones named here, which
# no part of the engine's build or tests opens. A new entry counts until it is named. The script
# reads the commit, not the working tree, and stops when something it needs is missing.
set -euo pipefail
cd "$(dirname "$0")/.."
unread=$'\t(\\.claude|docs|prototypes|python|tools|GLOSSARY\\.md|LICENSE|README\\.md)$'
listed=$(git ls-tree HEAD)
for tree in engine data ci .github; do
  grep -q $'^040000 tree .*\t'"${tree//./\\.}\$" <<<"$listed" || {
    echo "mutation-inputs: the commit has no $tree/" >&2
    exit 1
  }
done
read_entries=$(grep -Ev "$unread" <<<"$listed")
compiler=$(rustc -vV)
printf '%s\n%s\nimage %s %s\n' "$read_entries" "$compiler" "${ImageOS:-}" "${ImageVersion:-}" |
  git hash-object --stdin
