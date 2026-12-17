#!/usr/bin/env bash
# ci-part: engine-runs
# The mutations of the engine crate that the compiler must reject. The unit tests run in
# 30-engine.sh, so the script checks only its mutations.
set -euo pipefail
cd "$(dirname "$0")/../../engine"

./check_mutations.sh --no-unit-tests
