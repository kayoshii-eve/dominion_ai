"""Trains as examples/train_solitaire.py does and prints, per ``--window`` decisions, what the run
is doing: why a seed does or does not learn.

    uv run --locked --group learn python examples/diagnose_training.py --out runs/why --goal 5 --seed 2

It takes the arguments of train_solitaire.py, trains for ``--decisions`` and keeps no
checkpoint. Each line of ``<out>/diagnose.jsonl`` holds, over the updates of one window:

- ``reached``: the share of the games that ended which reached the goal
- ``entropy`` and ``explained_variance``: means of the updates
- ``buys``: cards bought per ended game
- ``offered``: Buy decisions at which a Province could be bought, and ``taken``, the share that did
- ``advantage_taken`` and ``advantage_declined``: the mean advantage, in turns, of those decisions
- ``p_offered`` and ``p_shadow``: on the window's last update, the mean probability the network
  after it gives a Province at those decisions, and would give it at every Buy decision, affordable
  or not
- ``critic_share``: on one minibatch of the window's last update, the value loss's part of the
  gradient norm on the layers the policy shares with the critic, value / (value + policy)
"""

from __future__ import annotations

import collections
import json
import sys
from pathlib import Path

import numpy as np
import torch

sys.path.insert(0, str(Path(__file__).parent))
import train_solitaire  # noqa: E402

from dominion import STOP  # noqa: E402
from dominion.layout import FIELDS, PHASES  # noqa: E402
from dominion.learn.features import featurize  # noqa: E402
from dominion.learn.net import to_torch  # noqa: E402
from dominion.learn.ppo import Trainer  # noqa: E402
from dominion.policies import choice_of  # noqa: E402
from dominion.solitaire import SETS  # noqa: E402


def probability(trainer: Trainer, rows: np.ndarray, province: int) -> float | None:
    if not rows.any():
        return None
    batch = trainer.rollout.batch
    mask = batch.mask[rows].copy()
    mask[:, province] = True
    with torch.no_grad():
        log_policy, _ = trainer.model(to_torch(featurize(batch.obs[rows], mask)))
    return float(f"{float(log_policy[:, province].exp().mean()):.2g}")


def critic_share(trainer: Trainer) -> float:
    """Changes no weight: the gradients are taken, not applied."""
    config, rollout = trainer.config, trainer.rollout
    batch = rollout.batch.take(np.arange(min(config.minibatch, len(rollout.batch))))
    n = len(batch)
    log_policy, value = trainer.model(to_torch(featurize(batch.obs, batch.mask)))
    advantage = torch.from_numpy(rollout.advantage[:n].astype(np.float32))
    normal = (advantage - advantage.mean()) / (advantage.std(correction=0) + 1e-8)
    logp = log_policy.gather(1, torch.from_numpy(batch.action)[:, None])[:, 0]
    ratio = (logp - torch.from_numpy(batch.logp)).exp()
    entropy = -(log_policy.exp() * log_policy).sum(1).mean()
    policy = -(ratio * normal).mean() - config.entropy * entropy
    returns = torch.from_numpy(rollout.returns[:n].astype(np.float32))
    critic = config.value_coef * (value - returns / config.value_scale).square().mean()
    shared = [p for part in (trainer.model.embed, trainer.model.slot, trainer.model.trunk) for p in part.parameters()]

    def norm(loss: torch.Tensor) -> float:
        grads = torch.autograd.grad(loss, shared, retain_graph=True)
        return float(torch.sqrt(sum(g.square().sum() for g in grads)))

    by_critic, by_policy = norm(critic), norm(policy)
    return by_critic / (by_critic + by_policy)


def main() -> None:
    window = 100_000
    if "--window" in sys.argv:
        at = sys.argv.index("--window")
        window = int(sys.argv[at + 1])
        del sys.argv[at : at + 2]
    args = train_solitaire.arguments()
    torch.set_num_threads(args.threads)
    torch.use_deterministic_algorithms(True)
    args.out.mkdir(parents=True, exist_ok=True)
    trainer = Trainer(train_solitaire.configuration(args), args.row_seed)
    cards = (*SETS[args.kingdom], "Copper", "Silver", "Gold", "Estate", "Duchy", "Province", "Curse")
    names = {choice_of(c): c for c in cards}
    province = choice_of("Province")
    path = args.out / "diagnose.jsonl"
    path.write_text("")

    logs, buys = [], collections.Counter()
    ended = reached = offered = 0
    advantages = {True: [], False: []}
    while trainer.decisions < args.decisions:
        log = trainer.step()
        logs.append(log)
        rollout, batch = trainer.rollout, trainer.rollout.batch
        buying = (batch.obs[:, FIELDS["asker_kind"].offset] == 0) & (
            batch.obs[:, FIELDS["asker"].offset] == PHASES.index("buy")
        )
        buys.update(names.get(a, "other") for a in batch.action[buying & (batch.action != STOP)].tolist())
        could = buying & batch.mask[:, province]
        offered += int(could.sum())
        for took in (True, False):
            advantages[took] += rollout.advantage[could & ((batch.action == province) == took)].tolist()
        ended += len(rollout.turns)
        reached += int(rollout.reached.sum())
        if trainer.decisions // window == (trainer.decisions - len(batch)) // window:
            continue
        taken = len(advantages[True])
        entry = {
            "decisions": trainer.decisions,
            "ended": ended,
            "reached": round(reached / ended, 3) if ended else None,
            "entropy": round(float(np.mean([x["entropy"] for x in logs])), 3),
            "explained_variance": round(float(np.mean([x["explained_variance"] for x in logs])), 3),
            "value_loss": round(float(np.mean([x["value_loss"] for x in logs])), 4),
            "critic_share": round(critic_share(trainer), 3),
            "offered": offered,
            "taken": round(taken / offered, 5) if offered else None,
            "p_offered": probability(trainer, could, province),
            "p_shadow": probability(trainer, buying, province),
            "advantage_taken": round(float(np.mean(advantages[True])), 2) if taken else None,
            "advantage_declined": round(float(np.mean(advantages[False])), 2) if offered > taken else None,
            "buys": {c: round(n / max(ended, 1), 2) for c, n in buys.most_common()},
        }
        with path.open("a") as f:
            f.write(json.dumps(entry) + "\n")
        print(json.dumps(entry), flush=True)
        logs, buys = [], collections.Counter()
        ended = reached = offered = 0
        advantages = {True: [], False: []}


if __name__ == "__main__":
    main()
