#!/usr/bin/env bash
# Builds both prototypes and runs every language measurement, Rust and Python interleaved.
# Results go to prototypes/bench/results/<date>/ (a numeric suffix is added if that exists).
# ROUNDS (default 7) sets how many interleaved rounds the timed series runs.
set -euo pipefail

bench="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
protos="$(dirname "$bench")"
rust="$protos/rust"
py="$protos/python"
build="$bench/.build"
rounds="${ROUNDS:-7}"

day="$(date +%Y-%m-%d)"
out="$bench/results/$day"
n=2
while [ -e "$out" ]; do
  out="$bench/results/$day-$n"
  n=$((n + 1))
done
mkdir -p "$out" "$build"
echo "results: $out"

echo "== build"
(cd "$rust" && cargo build --release --locked -v --target-dir "$build/target-default") \
  >"$out/build-rust.log" 2>&1
(cd "$rust" && cargo build --release --locked -v --features mimalloc --target-dir "$build/target-mimalloc") \
  >"$out/build-rust-mimalloc.log" 2>&1
(cd "$py" && uv sync --locked) >"$out/build-python.log" 2>&1
if [ ! -x "$build/venv-rust/bin/python" ]; then
  uv venv --python 3.12 "$build/venv-rust" >"$out/build-binding.log" 2>&1
fi
VIRTUAL_ENV="$build/venv-rust" uv pip install 'maturin>=1.9.4,<2.0' >>"$out/build-binding.log" 2>&1
(cd "$rust" && VIRTUAL_ENV="$build/venv-rust" "$build/venv-rust/bin/maturin" develop --release -m py/Cargo.toml) \
  >>"$out/build-binding.log" 2>&1

harness=("$py/.venv/bin/python" "$bench/bench.py"
  --out "$out"
  --rust-dir "$rust"
  --rust-bin "$build/target-default/release"
  --rust-mimalloc-bin "$build/target-mimalloc/release"
  --python-venv "$py/.venv"
  --rust-venv "$build/venv-rust")

echo "== environment"
"${harness[@]}" env
echo "== selfcheck"
"${harness[@]}" selfcheck
echo "== sanity: seeds, same-work counts"
"${harness[@]}" sanity
echo "== timed series, $rounds rounds"
"${harness[@]}" series --rounds "$rounds"
echo "== profiles (not part of the reported timings)"
"${harness[@]}" profile
echo "== engine line counts"
"$py/.venv/bin/python" "$bench/loc.py" "$protos" >"$out/loc.json"
echo "== summary"
"$py/.venv/bin/python" "$bench/summarize.py" "$out"
echo "== sanitize paths"
"$py/.venv/bin/python" "$bench/sanitize_paths.py" "$out"
