#!/usr/bin/env bash
# ci-part: engine
# rustfmt over every Rust file under engine/ and python/, found by walking the tree. `cargo fmt`
# follows `mod` declarations from the crate roots, so it never reaches the card files (the
# registry that declares them is generated into OUT_DIR and brought in by `include!`); a new
# file that no `mod` names would be missed the same way. Edition and options are the crate's:
# the edition from its Cargo.toml, the options from the rustfmt.toml next to it.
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

  tree="$(find "$crate" \( -name target -o -name .venv \) -prune -o -type f -name '*.rs' -print | LC_ALL=C sort)"
  if [ -z "$tree" ]; then
    echo "33-engine-format: no Rust file under $crate/"
    exit 1
  fi
  reached="$(cd "$crate" && { cargo fmt --check -- -v 2>&1 || true; } | sed -n "s|^Formatting $root/$crate/||p" | sed "s|^|$crate/|" | LC_ALL=C sort -u)"
  total="$(grep -c . <<<"$tree")"
  have="$(grep -c . <<<"$reached" || true)"
  # Everything cargo fmt reaches must be in the walk, or the walk is not looking in the right place.
  stray="$(LC_ALL=C comm -13 <(echo "$tree") <(echo "$reached"))"
  if [ -n "$stray" ]; then
    echo "33-engine-format: cargo fmt reaches files the walk did not find:"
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
