#!/usr/bin/env bash
# ci-part: engine
# The engine crate: formatting, a warning-free check of every target, the tests (which print
# the state and frame sizes), and the card numbers against main's copy. The mutations are
# 31-engine-mutations-K.sh, the release examples 32-engine-games.sh.
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
cd "$(dirname "$0")/../../engine"

cargo fmt --check
RUSTFLAGS="-D warnings" cargo check --locked --all-targets
# All tests run here, once: ThinLTO within the crate (`false` means that) saves more of their time
# than it adds to the build.
CARGO_PROFILE_TEST_LTO=false cargo test --locked -- --nocapture

# The frozen line of ids.txt lives in the file it protects, so a branch can re-pin a
# renumbering with --freeze. main's copy is the one a branch cannot edit: every numbered line
# of it must still be in place here. A CI checkout has no origin/main, so fetch it.
base_ref=origin/main
if ! git rev-parse --verify --quiet "$base_ref" >/dev/null; then
  git fetch --quiet --no-tags --depth=1 origin main
  base_ref=FETCH_HEAD
fi
mkdir -p target
if git show "$base_ref:data/cards/ids.txt" >target/ids-base.txt 2>/dev/null; then
  uv run ../tools/cards/validate.py --base target/ids-base.txt
else
  echo "30-engine: $base_ref has no data/cards/ids.txt yet; nothing to compare"
fi
echo "30-engine: ok"
