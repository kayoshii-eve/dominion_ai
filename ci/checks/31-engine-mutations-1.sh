#!/usr/bin/env bash
# ci-part: mutations-1
# Shard 1 of 4 of the engine crate's mutations, which the compiler or a test must reject (the
# deal is described in engine/check_mutations.sh). The unit tests run in 30-engine.sh, so the
# script checks only its mutations. ci/checks/34-engine-mutation-shards.sh requires shards 1 to N
# of this name, each with its own part and --shard K/N with one N, so no mutation is left out.
set -euo pipefail
cd "$(dirname "$0")/../../engine"

./check_mutations.sh --no-unit-tests --shard 1/4
