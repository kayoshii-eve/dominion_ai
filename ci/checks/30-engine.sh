#!/usr/bin/env bash
# The engine crate: formatting, a warning-free check of every target, the tests (which print
# the state and frame sizes), and the mutations that the compiler must reject.
set -euo pipefail
cd "$(dirname "$0")/../../engine"

cargo fmt --check
RUSTFLAGS="-D warnings" cargo check --locked --all-targets
cargo test --locked -- --nocapture
./check_mutations.sh
echo "30-engine: ok"
