#!/usr/bin/env bash
# ci-part: engine-runs
# The engine's release examples: a short self-check of complete games, a short observation
# check, and the caller's example.
set -euo pipefail
cd "$(dirname "$0")/../../engine"

# 2,000 games per agent and 200 replays, every step checked; exits non-zero on any failure.
cargo run --quiet --release --locked --example selfcheck -- 2000 200 1 1000
# 500 games per agent with every observation round-tripped, 5 determinized playouts per game,
# every log replayed, and 1,000 pairs of each two-world check; exits non-zero on any failure.
cargo run --quiet --release --locked --example obscheck -- 500 5 1000 1 1000
# The same over pool 0, every card setup accepts.
cargo run --quiet --release --locked --example selfcheck -- 2000 200 1 1000 0
cargo run --quiet --release --locked --example obscheck -- 500 5 1000 1 1000 0
# The caller's example runs to its end: a playout, a search over determinized states, a replay.
cargo run --quiet --release --locked --example caller
echo "32-engine-games: ok"
