#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../../prototypes/rust"
cargo build --release --locked -p engine --bins
./target/release/selfcheck --games 2000 --seed 1
