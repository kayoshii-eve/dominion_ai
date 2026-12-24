"""Is anything learnt from the facts of row version 7 (``tokens.FACTS``)? Supervised, no self-play: the network
with them and without them learns a question whose answer is one of these facts, on positions from the
middle of an effect (docs/design/selfplay-base.md, section 7). Needs PyTorch.

    uv run --group learn python bench/facts.py

``sentry``  At Sentry's question on its second card: was the first one kept?
``order``   With two cards owed another play: which is played next? Every position appears twice, the
            second time as a changed row with the plays in the reverse order, so the counts cannot say.
``militia`` At the discard Militia asks for: does the other player know a card of this hand?
``picked``  At the second discard of Militia: which card is picked already?
``deck``    In the other player's turn: have they seen the top card of their deck, which the deciding player
            has not?

A question about a card is answered by the card rows: the network scores every row, as it does a
legal action. A yes-or-no question is answered where it says the chance to win, and half its
positions are a yes. The positions to judge come from other games than the positions to learn from.
"""

from __future__ import annotations

import argparse
import itertools
import time
from collections.abc import Callable
from dataclasses import dataclass

import numpy as np
import torch
from torch import nn

import dominion
from dominion import FIRST_CARD, STOP, card_number, layout
from dominion.selfplay import kingdoms
from dominion.selfplay.net import SIZES, EntityTransformer, NetConfig, to_torch
from dominion.selfplay.tokens import NO_CARD, Tokens, tokenize

_KEEP = 2  # Sentry's mode that leaves the card on the deck


def _asks(obs: np.ndarray, card: str) -> np.ndarray:
    return (layout.get(obs, "asker_kind") == 1) & (layout.get(obs, "asker") == card_number(card))


def _sentry(obs: np.ndarray, mask: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    answered = layout.get(obs, "answered")
    second = _asks(obs, "Sentry") & (answered.sum(1) == 1) & mask[:, :STOP].any(1)
    return second, answered[:, _KEEP].astype(np.int64)


def _next(obs: np.ndarray) -> np.ndarray:
    return (layout.get(obs, "owed_at") & 1).argmax(1)


def _order(obs: np.ndarray, mask: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    two = (layout.get(obs, "plays_owed") > 0).sum(1) >= 2
    if two.any():  # only positions whose answer the reverse order changes
        two &= _next(obs) != _next(reversed_order(obs))
    return two, _next(obs)


def _militia(obs: np.ndarray, mask: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    return _asks(obs, "Militia"), (layout.get(obs, "hand_shown") > 0).any(1).astype(np.int64)


def _picked(obs: np.ndarray, mask: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    picked = layout.get(obs, "picked")
    return _asks(obs, "Militia") & (picked.sum(1) == 1), picked.argmax(1)


def _deck(obs: np.ndarray, mask: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    other = 1 - layout.get(obs, "viewer").astype(int)
    rows = np.arange(len(obs))
    hidden = layout.get(obs, "deck_position")[rows, other, 0] == layout.UNKNOWN_POSITION
    theirs = layout.get(obs, "turn_player") == other  # in one's own turn the answer is all but always no
    return hidden & theirs, (layout.get(obs, "deck_shown")[rows, other] & 1).astype(np.int64)


def reversed_order(obs: np.ndarray) -> np.ndarray:
    """``obs`` with the plays owed, 15 at most, in the reverse order."""
    out = obs.copy()
    n = np.minimum(layout.get(obs, "plays_owed").sum(1), 15)[:, None]
    bits = layout.get(obs, "owed_at").astype(np.int64)
    layout.get(out, "owed_at")[:] = sum(
        np.where(i < n, (bits >> np.maximum(n - 1 - i, 0) & 1) << i, 0) for i in range(15)
    )
    return out


@dataclass(frozen=True)
class Task:
    needs: tuple[str, ...]  # in every kingdom of the games, and bought and played more often
    ask: Callable[[np.ndarray, np.ndarray], tuple[np.ndarray, np.ndarray]]  # which rows, and their answers
    card: bool = False  # the answer is a card slot, not yes or no


TASKS = {
    "sentry": Task(("Sentry",), _sentry),
    "order": Task(("Throne Room", "Vassal", "Cellar", "Village"), _order, card=True),
    "militia": Task(("Militia", "Bureaucrat", "Moat"), _militia),
    "picked": Task(("Militia",), _picked, card=True),
    "deck": Task(("Sentry", "Bureaucrat"), _deck),
}


def positions(task: Task, count: int, seed: int) -> tuple[np.ndarray, np.ndarray, np.ndarray, int]:
    """``count`` rows with their legal entries and answers, and the games they were met in. A yes-or-no
    task gets as many of each answer. The games are uniform but for Actions, played when one can be, and
    the task's cards, bought and played more often."""
    rng = np.random.default_rng(seed)
    rest = [c for c in kingdoms.BASE if c not in task.needs]
    wanted = [FIRST_CARD + card_number(c) for c in task.needs]
    want = [count] if task.card else [count // 2, count - count // 2]
    kept: list[list[tuple[np.ndarray, ...]]] = [[] for _ in want]
    have, games = [0] * len(want), 0
    for turn in itertools.count():
        kingdom = (*task.needs, *(str(c) for c in rng.choice(rest, 10 - len(task.needs), replace=False)))
        env = dominion.VecEnv(256, seed + turn, kingdom=kingdom)
        batch, open_ = env.reset(), np.ones(256, bool)
        games += 256
        while open_.any():
            here, answer = task.ask(batch.obs, batch.mask)
            for i, size in enumerate(want):
                rows = np.flatnonzero(open_ & here & (task.card or answer == i))[: size - have[i]]
                if len(rows):
                    kept[i].append((batch.obs[rows], batch.mask[rows], answer[rows]))
                    have[i] += len(rows)
            if have == want:
                obs, mask, answers = (np.concatenate(x) for x in zip(*(part for side in kept for part in side)))
                return obs, mask, answers, games
            score = rng.random(batch.mask.shape) * batch.mask
            score[:, wanted] *= 4
            score[:, STOP] *= 0.2
            batch = env.step(score.argmax(1))
            open_ &= ~batch.done
    raise AssertionError("unreachable")


def dataset(name: str, count: int, seed: int) -> tuple[Tokens, torch.Tensor, int]:
    task = TASKS[name]
    obs, mask, answer, games = positions(task, count // 2 if name == "order" else count, seed)
    if name == "order":
        other = reversed_order(obs)
        obs, mask = np.concatenate([obs, other]), np.concatenate([mask, mask])
        answer = np.concatenate([answer, _next(other)])
    t = tokenize(obs, mask)
    if task.card:  # every card row is a choice, and the answer's column is its slot
        here = t.card != NO_CARD
        t = t._replace(
            action=np.where(here, FIRST_CARD + np.minimum(t.card, NO_CARD - 1), -1),
            read=np.where(here, FIRST_CARD + np.arange(t.card.shape[1]), 0),
        )
    return to_torch(t), torch.from_numpy(answer.astype(np.int64)), games


def take(t: Tokens, rows: torch.Tensor, device: str) -> Tokens:
    return Tokens(*(x[rows].to(device) for x in t))


def said(net: EntityTransformer, t: Tokens, card: bool) -> torch.Tensor:
    out = net(t)
    return out.policy.argmax(1) if card else (out.win > 0).long()


def learn(config: NetConfig, task: Task, train, judge, seed: int, epochs: int, device: str) -> float:
    """The share of ``judge`` answered right after ``epochs`` passes over ``train``."""
    torch.manual_seed(seed)
    net = EntityTransformer(config).to(device)
    optimizer = torch.optim.AdamW(net.parameters(), 1e-3)
    order = torch.Generator().manual_seed(seed)
    t, answer = train
    for _ in range(epochs):
        for rows in torch.randperm(len(answer), generator=order).split(256):
            out, right = net(take(t, rows, device)), answer[rows].to(device)
            if task.card:
                loss = nn.functional.nll_loss(out.policy, right)
            else:
                loss = nn.functional.binary_cross_entropy_with_logits(out.win, right.float())
            optimizer.zero_grad()
            loss.backward()
            optimizer.step()
    with torch.no_grad():
        rows = torch.arange(len(judge[1]))
        hits = [said(net, take(judge[0], part, device), task.card).cpu() == judge[1][part] for part in rows.split(1024)]
    return float(torch.cat(hits).float().mean())


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--tasks", default=",".join(TASKS))
    p.add_argument("--size", choices=SIZES, default="xs")
    p.add_argument("--seeds", type=int, default=3)
    p.add_argument("--positions", type=int, default=8192, help="to learn from; a quarter as many others judge")
    p.add_argument("--epochs", type=int, default=20)
    p.add_argument("--device", default="cpu")
    args = p.parse_args()
    for name in args.tasks.split(","):
        begin = time.perf_counter()
        *train, games = dataset(name, args.positions, 1)
        *judge, others = dataset(name, args.positions // 4, 100_001)
        made = time.perf_counter() - begin
        print(f"{name}: {len(train[1])} positions of {games} games to learn from, {len(judge[1])} of {others} others to judge, "
              f"made in {made:.0f} s", flush=True)  # fmt: skip
        for facts in (False, True):
            config = NetConfig(SIZES[args.size].width, SIZES[args.size].layers, facts)
            begin = time.perf_counter()
            right = [learn(config, TASKS[name], train, judge, seed, args.epochs, args.device) for seed in range(1, args.seeds + 1)]
            print(f"  {'with' if facts else 'without'} the facts: right in {np.mean(right):.3f} "
                  f"({', '.join(f'{r:.3f}' for r in right)}), {time.perf_counter() - begin:.0f} s", flush=True)  # fmt: skip


if __name__ == "__main__":
    main()
