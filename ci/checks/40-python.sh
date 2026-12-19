#!/usr/bin/env bash
# ci-part: python
# The Python package (python/): the binding crate's format, warning-free check and tests, the
# package built by maturin through uv, its tests, a short match of the two reference policies,
# and the engine's batch checks at a small size. A uv-managed CPython is used throughout, so the
# interpreter the crate links against is the one the tests run on.
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
export UV_PYTHON_PREFERENCE=only-managed
cd "$(dirname "$0")/../../python"

uv sync --locked
PYO3_PYTHON="$(uv run --locked python -c 'import sys; print(sys.executable)')"
export PYO3_PYTHON
cargo fmt --check
RUSTFLAGS="-D warnings" cargo check --locked --all-targets
cargo test --locked
uv run --locked pytest -q
uv run --locked python examples/match.py --games 2000 --rows 256 --seed 1

cd ../engine
# 5 games with every observation round-tripped, 2,000 sampled and 200 opening pairs, 1,000 pairs
# in and after possessed turns, rows of kingdoms with Possession and Outpost, 200 games per
# setting against State::step, 20 games at four batch sizes, over every kingdom card the engine runs; exits
# non-zero on any failure.
cargo run --quiet --release --locked --example batch -- check 5 2000 200 200 20 1
echo "40-python: ok"
