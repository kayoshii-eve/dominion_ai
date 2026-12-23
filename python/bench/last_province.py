"""Task 1 of docs/design/selfplay-base.md (section 8.1): one Province is left and can be bought, which
ends the game at once, won or lost. Way A learns from such positions alone, playing on from them
against itself, and is then asked about positions of other games.

    uv run --locked --group learn python bench/last_province.py --seed 1 --decisions 1e6 --device mps

The positions come from games between fixed bots on training kingdoms: the decision that buys the
last Province with the last Buy. What buying gives is the engine's answer. ``near`` keeps the
positions where the points after it are at most that far apart: further apart, every action that does
not buy loses as well, and nothing is there to be learned.
"""

from __future__ import annotations

import argparse
import json
import time
from collections.abc import Sequence
from dataclasses import dataclass

import numpy as np
import torch

from dominion import FIRST_CARD, VecEnv, act, layout
from dominion.bots import BigMoneyGreening, BigSmithy
from dominion.policies import choice_of
from dominion.selfplay.collect import Start
from dominion.selfplay.kingdoms import split
from dominion.selfplay.loop import Collector
from dominion.selfplay.net import SIZES, EntityTransformer
from dominion.selfplay.opponents import DoubleWitch, VillageSmithy
from dominion.selfplay.ppo import Learner, Sampler, Settings, estimate
from dominion.selfplay.tokens import tokenize

PROVINCE = choice_of("Province")


@dataclass(frozen=True)
class Position:
    start: Start
    wins: bool  # buying the last Province wins the game; otherwise it loses it
    apart: int  # the points between the players after it


def positions(count: int, seed: int, near: int) -> list[Position]:
    """``count`` positions, as many that win as that lose, one a game at most. A tie is left out."""
    split_, rng = split(), np.random.default_rng(seed)
    found: dict[bool, list[Position]] = {True: [], False: []}
    while min(map(len, found.values())) < count // 2:
        kingdom, rows = split_.draw(rng), 32
        a, b = (bot(int(rng.integers(2**31))) for bot in rng.choice([BigMoneyGreening, BigSmithy, DoubleWitch, VillageSmithy], 2))
        if not all(set(bot.PLAYS) <= set(kingdom) for bot in (a, b)):
            continue
        env = VecEnv(rows, int(rng.integers(2**62)), kingdom=kingdom, turn_limit=200)
        batch, open_ = env.reset(), np.ones(rows, bool)
        while open_.any():
            left = (layout.get(batch.obs, "known")[:, layout.ZONES.index("supply")] * (layout.get(batch.obs, "card") == PROVINCE - FIRST_CARD)).sum(1)
            last = (left == 1) & batch.mask[:, PROVINCE] & (layout.get(batch.obs, "asker_kind") == 0) & (layout.get(batch.obs, "turn_buys") == 1)
            for i in np.flatnonzero(open_ & last).tolist():
                game = env.sample_game(i, int(rng.integers(2**62)))
                me, after = game.decision[0], game.clone(0)
                after.step(PROVINCE)
                (points, won, _, _) = after.result
                apart = abs(points[me] - points[1 - me])
                if won[me] and apart <= near:
                    found[won[me] > 0].append(Position(Start(kingdom, "last Province", game), won[me] > 0, apart))
                open_[i] = False
            batch = env.step(act(batch, a, b), out=batch)
            open_ &= ~batch.done
    some = found[True][: count // 2] + found[False][: count // 2]
    return [some[i] for i in rng.permutation(len(some))]


class Positions:
    """``collect.Starts``: each position in turn, dealt again each time."""

    def __init__(self, those: Sequence[Position]):
        self.those, self.at = those, 0

    def next(self) -> Start:
        self.at += 1
        return self.those[(self.at - 1) % len(self.those)].start

    def ended(self, start: Start, result: Sequence[int]) -> None:
        pass


def judged(player: Sampler, those: Sequence[Position]) -> dict[str, float]:
    """Shares of ``those`` where the likeliest action is right: to buy where it wins, not to where it loses."""
    seen = [p.start.position.observe(p.start.position.decision[0]) for p in those]
    tokens = tokenize(np.stack([o for o, _ in seen]), np.stack([m for _, m in seen]))
    answer = player.answer(tokens, np.arange(len(those)), None)
    legal = np.where(tokens.action >= 0, answer.policy, -1)
    buys = tokens.action[np.arange(len(those)), legal.argmax(1)] == PROVINCE
    wins = np.array([p.wins for p in those])
    chance = (answer.value + 1) / 2
    close = np.array([p.apart for p in those]) <= 2
    return {
        "right": float((buys == wins).mean()),
        "right_where_it_wins": float(buys[wins].mean()),
        "right_where_it_loses": float(1 - buys[~wins].mean()),
        "right_within_2_points": float((buys == wins)[close].mean()),
        "chance_where_it_wins": float(chance[wins].mean()),
        "chance_where_it_loses": float(chance[~wins].mean()),
    }


def main() -> None:
    p = argparse.ArgumentParser(description="Task 1: the last Province.")
    p.add_argument("--size", choices=SIZES, default="xs")
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--decisions", type=float, default=1e6)
    p.add_argument("--device", default="cpu")
    p.add_argument("--positions", type=int, default=4000, help="to learn from; 1,000 others judge")
    p.add_argument("--near", type=int, default=6)
    args = p.parse_args()
    begun = time.perf_counter()
    those, others = positions(args.positions, args.seed, args.near), positions(1000, args.seed + 1_000_000, args.near)
    print(f"{len(those)} + {len(others)} positions in {time.perf_counter() - begun:.0f} s", flush=True)
    torch.manual_seed(args.seed)
    net, settings = EntityTransformer(SIZES[args.size]).to(args.device), Settings()
    player = Sampler(net, np.random.default_rng([args.seed, 1]))
    learner = Learner(net, settings, np.random.default_rng([args.seed, 2]))
    collector = Collector(1024, args.seed, starts=Positions(those))
    asked, decisions, begun = Sampler(net, np.random.default_rng(0)), 0, time.perf_counter()
    while True:
        said = {k: round(v, 3) for k, v in judged(asked, others).items()}
        print(json.dumps({"decisions": decisions, "seconds": round(time.perf_counter() - begun), **said}), flush=True)
        if decisions >= args.decisions:
            return
        played = collector.collect(player, settings.decisions)
        learner.learn(played, estimate(played, settings.trace))
        decisions += len(played.column)


if __name__ == "__main__":
    main()
