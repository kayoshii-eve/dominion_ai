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

if ! git rev-parse --git-dir >/dev/null 2>&1; then
  echo "33-engine-format: cannot list the Rust files: $root is not inside a git repository"
  exit 1
fi
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

status=0
for crate in engine python; do
  edition="$(sed -n 's/^edition *= *"\([0-9]*\)".*/\1/p' "$crate/Cargo.toml" | head -1)"
  if [ -z "$edition" ]; then
    echo "33-engine-format: no edition in $crate/Cargo.toml"
    exit 1
  fi

  # The list is read NUL-delimited (`-z`), so git does not quote a path with a non-ASCII character.
  # Every path git lists must be a regular file (or a symlink to one) that rustfmt can read, or the
  # check fails naming it. The one exception is a tracked file deleted from the working tree: there
  # is nothing to format, and it is counted in the printed line. A name with a newline in it cannot
  # be compared with cargo fmt's line-based output, so it fails too.
  listing="$scratch/list"
  git ls-files -z --cached --others --exclude-standard -- "$crate/*.rs" >"$listing"
  git ls-files -z --deleted -- "$crate/*.rs" >"$scratch/deleted"
  files=()
  skipped=0
  unreadable=0
  while IFS= read -r -d '' file; do
    case "$file" in
    *$'\n'*)
      echo "33-engine-format: cannot check a path with a newline in its name: ${file//$'\n'/\\n}"
      unreadable=1
      continue
      ;;
    esac
    if [ -f "$file" ]; then
      files+=("$file")
    elif [ ! -e "$file" ] && [ ! -L "$file" ] && grep -qxFz -- "$file" "$scratch/deleted"; then
      skipped=$((skipped + 1))
    else
      echo "33-engine-format: git lists $file but it is not a file rustfmt can read"
      unreadable=1
    fi
  done < <(LC_ALL=C sort -zu "$listing")
  if [ "$unreadable" -ne 0 ]; then
    exit 1
  fi
  if [ "${#files[@]}" -eq 0 ]; then
    echo "33-engine-format: no Rust file under $crate/"
    exit 1
  fi
  tree="$(printf '%s\n' "${files[@]}")"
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
  echo "33-engine-format: $crate: $total Rust files in the tree, cargo fmt reaches $have, the other $((total - have)) are checked here, $skipped tracked but deleted from the working tree"

  if ! rustfmt --edition "$edition" --check "${files[@]}"; then
    status=1
  fi
done

if [ "$status" -ne 0 ]; then
  echo "33-engine-format: FAILED, run rustfmt --edition 2021 on the files above (cargo fmt does not reach them all)"
  exit 1
fi
echo "33-engine-format: ok"
