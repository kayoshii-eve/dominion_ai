#!/usr/bin/env bash
# ci-part: python
# The learners (dominion.learn, dominion.selfplay): installs the dependency group learn (PyTorch) and runs its tests.
# 40-python.sh runs the other tests without the group, where these are skipped.
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
export UV_PYTHON_PREFERENCE=only-managed
cd "$(dirname "$0")/../../python"

uv sync --locked --group learn
# A missing PyTorch fails here instead of skipping the tests; on Linux only the CPU build may be in.
uv run --locked --group learn python - <<'PY'
import sys
from importlib import metadata

import torch

import dominion.learn  # noqa: F401

names = (d.metadata["Name"].lower() for d in metadata.distributions())
cuda = sorted(n for n in names if n.startswith(("nvidia", "cuda", "triton")))
print(f"torch {torch.__version__}, CUDA {torch.version.cuda}, CUDA packages {cuda}")
if sys.platform == "linux" and (torch.version.cuda or cuda):
    sys.exit("a CUDA build or package came in")
PY
uv run --locked --group learn pytest -q -s tests/test_learn.py tests/test_ppo.py tests/test_selfplay.py tests/test_way_a.py tests/test_ending.py tests/test_explore.py
# The speed script of docs/research/transformer-speed.md on its smallest case: it runs, it measures nothing.
uv run --locked --group learn python bench/transformer_speed.py --quick
echo "41-learn: ok"
