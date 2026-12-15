#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../prototypes/python"
uv run --locked selfcheck --games 500 --seed 1
