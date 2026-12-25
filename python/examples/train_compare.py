"""Trains by comparing games of the same kingdom (``dominion.selfplay.solo_compare``), without a value.

    python examples/train_compare.py --out DIR --start WEIGHTS.pt [--hours 10]

Writes ``updates.jsonl``, ``evals.jsonl``, ``status.txt``, ``last.pt``, ``best.pt``; goes on from ``last.pt``.
Stops at an evaluation when the held-out turns have not come down by ``BETTER`` for ``PATIENCE`` updates.
"""

import argparse
import collections
import json
import math
import time
from pathlib import Path

import numpy as np
import torch
from train_solo import Pause, append, evaluation, save

from dominion import card_name
from dominion.selfplay import effects
from dominion.selfplay.net import EntityTransformer, NetConfig
from dominion.selfplay.solo import summary
from dominion.selfplay.solo_compare import KINGDOMS, Learner, Settings, arrays, kingdoms, search

BETTER, PATIENCE = 0.1, 250


def words(way) -> str:
    return ", ".join(f"{n} {card_name(c)}" for c, n in way.copies) + ("", "; trash Estates", "; trash Estates, Coppers")[way.trash]


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--start", type=Path, required=True)
    p.add_argument("--hours", type=float, default=10.0)
    p.add_argument("--updates", type=int, default=10**9)
    p.add_argument("--eval-every", type=int, default=25)
    p.add_argument("--device", default="mps" if torch.backends.mps.is_available() else "cpu")
    p.add_argument("--pause", default="0455-0700,1150-1210,1505-1532")
    p.add_argument("--battery", type=Path)
    a = p.parse_args()
    out = a.out
    out.mkdir(parents=True, exist_ok=True)
    net = EntityTransformer(NetConfig(384, 8, facts=True), effects.table()).to(a.device)
    learner = Learner(net, Settings())
    state = {"update": 0, "games": 0, "begun": time.time(), "best": 1e9, "best_at": 0, "resumed": 0}
    if (out / "last.pt").exists():
        data = torch.load(out / "last.pt", weights_only=True, map_location=a.device)
        net.load_state_dict(data["net"])
        learner.optimizer.load_state_dict(data["optimizer"])
        learner.steps, state = data["steps"], json.loads(data["state"])
        state["resumed"] += 1
    else:
        net.load_state_dict(torch.load(a.start, weights_only=True, map_location=a.device)["net"])

    def say(text: str) -> None:
        (out / "status.txt").write_text(f"{time.strftime('%m-%d %H:%M')} {text}\n")

    wait = Pause(a.pause, a.battery, say)
    rng = np.random.default_rng([20261225, state["resumed"]])
    torch.manual_seed(1 + state["resumed"])
    recent, wins = collections.deque(maxlen=100), collections.deque(maxlen=40)

    def evaluated() -> None:
        said = evaluation(net, wait)
        turns = (said["held_greedy"]["turns"] + said["held_drawn"]["turns"]) / 2
        if turns < state["best"] - BETTER:
            state["best"], state["best_at"] = turns, state["update"]
            save(out / "best.pt", {"net": net.state_dict(), "config": "{}"})
        append(out / "evals.jsonl", {"update": state["update"], "games": state["games"], "best": state["best"],
                                     "hours": round((time.time() - state["begun"]) / 3600, 3), **said})  # fmt: skip
        save(out / "last.pt", {"net": net.state_dict(), "optimizer": learner.optimizer.state_dict(),
                               "steps": learner.steps, "state": json.dumps(state)})  # fmt: skip

    if not state["update"]:
        evaluated()
    why = ""
    while not why:
        t0 = time.time()
        found, count = search(net, kingdoms(rng, KINGDOMS), rng, wait)
        t1 = time.time()
        said = learner.learn(arrays(found))
        state["update"] += 1
        state["games"] += count
        for f in found:
            recent.extend(f.policy)
            wins.append(f)
        s = summary(list(recent))
        won = [f for f in wins if f.won]
        append(out / "updates.jsonl", {
            "update": state["update"], "games": state["games"], "steps": learner.steps, "search_s": round(t1 - t0, 1),
            "learn_s": round(time.time() - t1, 1), **said, **{f"policy_{k}": round(v, 3) for k, v in s.items()},
            "ways": [{"way": words(f.way), "margin": round(f.margin, 2), "error": round(f.error, 2), "won": f.won,
                      "turns": round(float(np.mean([e.turns for e in f.best])), 2),
                      "policy_turns": round(float(np.mean([e.turns for e in f.policy])), 2)} for f in found],
        })  # fmt: skip
        say(f"update {state['update']} games {state['games']} | last 100 policy games: turns {s['turns']:.2f} reached {s['reached']:.2f}"
            f" actions/turn {s['actions_per_turn']:.2f} trashed {s['trashed']:.1f} deck {s['deck']:.1f} | entropy {said['entropy']:.3f}"
            f" kl {said['kl']:.4f} | ways that beat the policy {len(won)}/{len(wins)}, by {np.mean([f.margin for f in won] or [0]):.2f}"
            f" | best eval {state['best']:.2f}")  # fmt: skip
        if not all(math.isfinite(v) for v in said.values()):
            why = "a loss is not finite"
            break
        if time.time() - state["begun"] > a.hours * 3600 or state["update"] >= a.updates:
            why = "time"
        if why or state["update"] % a.eval_every == 0:
            evaluated()
            if state["update"] - state["best_at"] >= PATIENCE:
                why = why or f"no better by {BETTER} turns for {PATIENCE} updates"
    (out / "done.json").write_text(json.dumps({"why": why, **state}))


if __name__ == "__main__":
    main()
