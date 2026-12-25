#!/usr/bin/env bash
# Prints one word that names everything the mutation checks read (31-engine-mutations-K.sh): the
# committed files, the compiler and the runner image. The workflow does not repeat a shard that
# passed with the same word. check_mutations.sh copies only the crate and data/, but cargo and git
# also read files at the root, so every top-level entry counts except the ones named here, which
# no part of the engine's build or tests opens; of engine/, every entry except the ones that
# check_mutations.sh does not copy. A new entry counts until it is named. The script reads the
# commit, not the working tree, and stops when something it needs is missing.
set -euo pipefail
cd "$(dirname "$0")/.."
unread=$'\t(\\.claude|docs|prototypes|python|tools|GLOSSARY\\.md|LICENSE|README\\.md)$'
unread_engine=$'\t(\\.gitignore|examples|tests|rustfmt\\.toml)$'
listed=$(git ls-tree HEAD)
for tree in engine data ci .github; do
  grep -q $'^040000 tree .*\t'"${tree//./\\.}\$" <<<"$listed" || {
    echo "mutation-inputs: the commit has no $tree/" >&2
    exit 1
  }
done
read_entries=$(grep -Ev "$unread" <<<"$listed" | grep -v $'^040000 tree .*\tengine$')
read_engine=$(git ls-tree HEAD:engine | grep -Ev "$unread_engine")
for file in Cargo.lock Cargo.toml build.rs check_mutations.sh src; do
  grep -q $'\t'"${file//./\\.}\$" <<<"$read_engine" || {
    echo "mutation-inputs: the commit has no engine/$file" >&2
    exit 1
  }
done
compiler=$(rustc -vV)
printf '%s\nengine:\n%s\n%s\nimage %s %s\n' "$read_entries" "$read_engine" "$compiler" "${ImageOS:-}" "${ImageVersion:-}" |
  git hash-object --stdin
