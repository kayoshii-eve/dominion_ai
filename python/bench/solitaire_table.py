"""The table of the fixed rules in solitaire: docs/research/solitaire-baselines.md.

Every fixed rule of the package (``dominion.policies``, ``dominion.bots``), of
bench/learner_budget.py and of examples/solitaire.py, on every kingdom of
``dominion.solitaire.SETS`` that has the cards the rule buys, at a learning seed and at an
evaluation seed, by ``dominion.evaluate``. Then, per kingdom and goal, the strongest rule and the
next one as ranked at the learning seed, and their difference at the evaluation seed. Rules that
play every game of an evaluation alike are one entry there.

    uv run --locked python bench/solitaire_table.py

The tables go to stdout and depend on the arguments but not on ``--rows``; the time taken and
the load go to stderr.
"""

from __future__ import annotations

import argparse
import os
import sys
import time
from pathlib import Path

import numpy as np

from dominion.evaluate import CAP, GOALS, ROWS, compare, evaluate_goals
from dominion.solitaire import SETS

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "examples"))
from learner_budget import LEARNERS  # noqa: E402
from solitaire import learner_of  # noqa: E402

# The rule's name here, the kingdom cards it buys, and the policy for a kingdom and seed.
# ``militia-every`` and ``witch-every`` are the ``militia`` and ``witch`` of examples/solitaire.py:
# they buy the Attack whenever they cannot afford a Gold.
RULES = {
    **{
        name: (cards, lambda kingdom, seed, name=name: LEARNERS[name](seed))
        for name, cards in (
            ("money", ()),
            ("money-greening", ()),
            ("smithy", ("Smithy",)),
            ("smithy-plain", ("Smithy",)),
            ("smithy-pure", ("Smithy",)),
            ("militia", ("Militia",)),
            ("militia-plain", ("Militia",)),
        )
    },
    "militia-every": (("Militia",), lambda kingdom, seed: learner_of("militia", kingdom, seed)),
    "witch-every": (("Witch",), lambda kingdom, seed: learner_of("witch", kingdom, seed)),
    "piles": ((), lambda kingdom, seed: learner_of("piles", kingdom, seed)),
}


def number(x: float) -> str:
    return "-" if np.isnan(x) else f"{x:.2f}"


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--games", type=int, default=2000)
    p.add_argument("--learning-seed", type=int, default=1)
    p.add_argument("--evaluation-seed", type=int, default=10001)
    p.add_argument("--cap", type=int, default=CAP)
    p.add_argument("--rows", type=int, default=ROWS)
    args = p.parse_args()
    seeds = (args.learning_seed, args.evaluation_seed)

    start = time.perf_counter()
    results = {}
    for kingdom_name, kingdom in SETS.items():
        for rule, (cards, make) in RULES.items():
            if not set(cards) <= set(kingdom):
                continue
            for seed in seeds:
                results[kingdom_name, rule, seed] = evaluate_goals(
                    make(kingdom, seed), kingdom, seed, args.games, cap=args.cap, rows=args.rows
                )
    seconds = time.perf_counter() - start
    evaluations = len(results)

    learn, judge = seeds
    print(f"{args.games} games per entry, cap {args.cap} own turns, learning seed {learn}, evaluation seed {judge}.")
    for kingdom_name in SETS:
        rules = [r for r in RULES if (kingdom_name, r, learn) in results]
        for goal in GOALS:
            print(f"\n#### {kingdom_name}, goal {goal}\n")
            print(f"| rule | reached ({learn}) | mean min(T, C) ({learn}) | reached ({judge}) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |")
            print("|---|---:|---:|---:|---:|---:|---|---:|---:|")
            for rule in rules:
                a = results[kingdom_name, rule, learn][goal].summary()
                b = results[kingdom_name, rule, judge][goal].summary()
                spread = "-" if np.isnan(b.p10) else f"{b.p10:.0f} to {b.p90:.0f}"
                median = "-" if np.isnan(b.median) else f"{b.median:.0f}"
                print(
                    f"| `{rule}` | {a.reached} | {number(a.mean)} | {b.reached} | {number(b.mean_reached)} |"
                    f" {median} | {spread} | {number(b.mean)} | {number(b.stderr)} |"
                )

    print(f"\n#### Strongest and second (ranked at seed {learn}, compared at seed {judge})\n")
    print(f"| kingdom | goal | strongest | reached | mean min(T, C) | second | mean min(T, C) | difference, 95% interval |")
    print("|---|---:|---|---:|---:|---|---:|---|")
    for kingdom_name in SETS:
        for goal in GOALS:
            groups: dict[bytes, list[str]] = {}
            for rule in RULES:
                if (kingdom_name, rule, learn) in results:
                    key = b"".join(results[kingdom_name, rule, seed][goal].values.tobytes() for seed in seeds)
                    groups.setdefault(key, []).append(rule)
            ranked = sorted(groups.values(), key=lambda g: results[kingdom_name, g[0], learn][goal].values.mean())
            first, second = (results[kingdom_name, g[0], judge][goal] for g in ranked[:2])
            a, b = first.summary(), second.summary()
            d = compare(first, second)
            names = [" = ".join(f"`{r}`" for r in g) for g in ranked[:2]]
            print(
                f"| {kingdom_name} | {goal} | {names[0]} | {a.reached} | {a.mean:.2f} | {names[1]} | {b.mean:.2f} |"
                f" {d.mean:.2f} [{d.low:.2f}, {d.high:.2f}] |"
            )
    print(
        f"{evaluations} evaluations of {args.games} games in {seconds:.1f} s"
        f" ({evaluations / seconds:.2f} per second, {evaluations * args.games / seconds:,.0f} games per second),"
        f" rows {args.rows}, load {', '.join(f'{x:.1f}' for x in os.getloadavg())}",
        file=sys.stderr,
    )


if __name__ == "__main__":
    main()
