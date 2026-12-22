"""Prints what the most probable legal action of each run's checkpoint buys per game up to one goal
(``--goal``, by default 5, the 8 Provinces held) over games 0 to 99 of seed 10002.

    uv run --locked --group learn python examples/buys_of.py --kingdom "Deck Top" runs/a runs/b
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

import torch

sys.path.insert(0, str(Path(__file__).parent))
from compare_arms import learner_of  # noqa: E402
import train_solitaire  # noqa: E402

from dominion.solitaire import GOALS, SETS  # noqa: E402


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--kingdom", choices=tuple(SETS), required=True)
    p.add_argument("--goal", type=int, choices=tuple(GOALS), default=5)
    p.add_argument("runs", nargs="+", type=Path)
    args = p.parse_args()
    torch.set_num_threads(1)
    settings = argparse.Namespace(kingdom=args.kingdom, goal=args.goal, cap=100, eval_seed=10002, buys=100)
    for run in args.runs:
        policy, _ = learner_of(run)
        print(run.name, end=" ", flush=True)
        train_solitaire.buys(policy, settings)


if __name__ == "__main__":
    main()
