#!/usr/bin/env bash
# ci-part: engine
# rustfmt over every Rust file of the engine and python crates. `cargo fmt` follows `mod`
# declarations from the crate roots, so it never reaches the card files (the registry that
# declares them is generated into OUT_DIR and brought in by `include!`); a new file that no `mod`
# names would be missed the same way. The file list is what git tracks plus what is untracked and
# not ignored, so this check and the repository agree on what a source file is (a build directory
# is ignored by .gitignore and so never read; a tracked file in a directory that merely has the
# name `target` or `.venv` is read). Edition and options are the crate's: the edition from its
# Cargo.toml, the options from the rustfmt.toml next to it.
set -euo pipefail
cd "$(dirname "$0")/../.."
root="$PWD"

status=0
for crate in engine python; do
  edition="$(sed -n 's/^edition *= *"\([0-9]*\)".*/\1/p' "$crate/Cargo.toml" | head -1)"
  if [ -z "$edition" ]; then
    echo "33-engine-format: no edition in $crate/Cargo.toml"
    exit 1
  fi

  # A file git still lists but that is gone from the working tree (deleted, not yet committed) is not read.
  tree=""
  while IFS= read -r file; do
    if [ -f "$file" ]; then tree+="$file"$'\n'; fi
  done < <(git ls-files --cached --others --exclude-standard -- "$crate/*.rs" | LC_ALL=C sort -u)
  tree="${tree%$'\n'}"
  if [ -z "$tree" ]; then
    echo "33-engine-format: no Rust file under $crate/"
    exit 1
  fi
  reached="$(cd "$crate" && { cargo fmt --check -- -v 2>&1 || true; } | sed -n "s|^Formatting $root/$crate/||p" | sed "s|^|$crate/|" | LC_ALL=C sort -u)"
  total="$(grep -c . <<<"$tree")"
  have="$(grep -c . <<<"$reached" || true)"
  # Everything cargo fmt reaches must be in the list, or the list is not looking in the right place.
  stray="$(LC_ALL=C comm -13 <(echo "$tree") <(echo "$reached"))"
  if [ -n "$stray" ]; then
    echo "33-engine-format: cargo fmt reaches files git does not list:"
    echo "$stray"
    exit 1
  fi
  echo "33-engine-format: $crate: $total Rust files in the tree, cargo fmt reaches $have, the other $((total - have)) are checked here"

  files=()
  while IFS= read -r file; do files+=("$file"); done <<<"$tree"
  if ! rustfmt --edition "$edition" --check "${files[@]}"; then
    status=1
  fi
done

if [ "$status" -ne 0 ]; then
  echo "33-engine-format: FAILED, run rustfmt --edition 2021 on the files above (cargo fmt does not reach them all)"
  exit 1
fi
echo "33-engine-format: ok"
