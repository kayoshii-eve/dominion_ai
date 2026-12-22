"""Compares learners trained by examples/train_solitaire.py on one goal (``--goal``, by default 5,
the 8 Provinces held) on games that chose nothing.

    uv run --locked --group learn python examples/compare_arms.py --kingdom "Deck Top" --seed 10006 \\
        --arm A=runs/a-seed1,runs/a-seed2 --arm C=runs/c-seed1,runs/c-seed2

Every learner and the evolved rule of the task play the same games. An arm's value of a game is
the mean of min(T, C) over its runs, and its difference from the first arm is paired by game: the
95% interval holds the chance of the games, not that of the training seeds, whose means are
printed one by one. The turn measures are those of ``dominion.solitaire_env.TurnMeter`` up to each
game's end, averaged over the arm's runs.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import numpy as np
import torch

from dominion import evolved
from dominion.evaluate import evaluate
from dominion.learn.net import NetConfig, PolicyValueNet
from dominion.learn.ppo import greedy
from dominion.solitaire import GOALS, SETS
from dominion.solitaire_env import TurnMeter

SHOWN = ("actions", "junk_trashed", "deck_seen", "coins", "cards", "deck_left", "chained", "rich", "whole_deck")


def learner_of(run: Path) -> tuple[object, int]:
    """The most probable legal action of the run's checkpoint, and the decisions it was trained on."""
    data = torch.load(run / "checkpoint.pt", weights_only=True)
    model = PolicyValueNet(NetConfig(**json.loads(data["config"])["net"]))
    model.load_state_dict(data["model"])
    return greedy(model), data["decisions"]


def played(policy, args: argparse.Namespace) -> tuple[np.ndarray, dict[str, float]]:
    meter = TurnMeter(args.games, args.cap)
    result = evaluate(policy, SETS[args.kingdom], args.goal, args.seed, args.games, cap=args.cap, rows=256, meter=meter)
    return result.values, meter.means(result.values)


def paired(values: np.ndarray, base: np.ndarray) -> str:
    difference = values - base
    half = 1.96 * difference.std(ddof=1) / np.sqrt(len(difference))
    return f"{difference.mean():+.2f} [{difference.mean() - half:+.2f}, {difference.mean() + half:+.2f}]"


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--kingdom", choices=tuple(SETS), required=True)
    p.add_argument("--goal", type=int, choices=tuple(GOALS), default=5)
    p.add_argument("--arm", action="append", required=True, metavar="NAME=RUN[,RUN]")
    p.add_argument("--seed", type=int, required=True, help="of the games; one that chose nothing")
    p.add_argument("--games", type=int, default=2000)
    p.add_argument("--cap", type=int, default=100)
    args = p.parse_args()
    torch.set_num_threads(1)

    print(f"{args.kingdom}, goal {args.goal}, seed {args.seed}, {args.games} games")
    columns = ("arm", "decisions", "turns by run", "turns", "minus first arm [95%]", *SHOWN)
    print("| " + " | ".join(columns) + " |")
    print("|" + "---|" * len(columns))
    base = None
    arms = [(name, runs.split(",")) for name, runs in (a.split("=", 1) for a in args.arm)]
    for name, runs in [*arms, ("evolved rule", [None])]:
        values, measures, decisions = [], [], []
        for run in runs:
            if run is None:
                policy, count = evolved.bot_of(args.kingdom, args.goal), 0
            else:
                policy, count = learner_of(Path(run))
            v, m = played(policy, args)
            values.append(v)
            measures.append(m)
            decisions.append(count)
        mean = np.mean(values, axis=0)
        base = mean if base is None else base
        cells = [
            name,
            ", ".join(f"{d / 1e6:.2f}e6" for d in decisions if d) or "-",
            ", ".join(f"{v.mean():.2f}" for v in values),
            f"{mean.mean():.2f}",
            paired(mean, base),
            *(f"{np.mean([m[s] for m in measures]):.3f}" for s in SHOWN),
        ]
        print("| " + " | ".join(cells) + " |", flush=True)


if __name__ == "__main__":
    main()
