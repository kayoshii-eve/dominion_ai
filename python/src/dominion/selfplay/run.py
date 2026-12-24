"""One run of way A: self-play, an update, a line of ``log.jsonl``, again (docs/design/selfplay-base.md,
section 4). Needs PyTorch.

    uv run --locked --group learn python -m dominion.selfplay.run OUT --size xs --seed 1 --decisions 4e6 --device mps

The same command goes on from ``OUT/last.pt`` where it stopped, as if it never had; with more
``--decisions`` it goes further. An interrupt or a SIGTERM ends the update at work, saves and leaves.
The weights of every evaluation stay in ``OUT/<decisions>.pt``.
"""

from __future__ import annotations

import argparse
import json
import os
import signal
import threading
import time
from dataclasses import asdict, dataclass, replace
from pathlib import Path
from typing import Any

import numpy as np
import torch

from dominion import FIRST_CARD, card_name, card_number, layout
from dominion._core import ACTIONS
from dominion.bots import BigMoneyGreening, BigSmithy
from dominion.policies import Uniform
from dominion.selfplay import effects
from dominion.selfplay.collect import Decisions
from dominion.selfplay.ending import endings
from dominion.selfplay.evaluation import versus
from dominion.selfplay.explore import Backward, explained
from dominion.selfplay.kingdoms import Kingdom, Split, split
from dominion.selfplay.loop import Collector
from dominion.selfplay.net import SIZES, EntityTransformer
from dominion.selfplay.opponents import ChapelMoney, DoubleWitch, VillageSmithy
from dominion.selfplay.ppo import Estimate, Learner, Sampler, Settings, estimate, outcomes
from dominion.selfplay.tokens import CARD_NUMBERS

RIVALS = {
    "uniform": Uniform,
    "money": BigMoneyGreening,
    "smithy": BigSmithy,
    "witch": DoubleWitch,
    "village": VillageSmithy,
    "chapel": ChapelMoney,
}
"""The fixed players a run is measured against, each on kingdoms that hold the cards it plays."""

CARD_VECTORS = {"learnt": lambda: None, "effects": effects.table}
"""What a run's card vectors start from: the ``card_table`` of its network."""

_BUY = layout.PHASES.index("buy")
_PROVINCE = card_number("Province")
_TICK, _LATE = 1.0, 3.0  # seconds: see _Awake


@dataclass(frozen=True)
class Config:
    """What the numbers of a run follow from, with the device."""

    size: str
    seed: int
    kingdom: Kingdom | None = None  # None: drawn anew for every game
    rows: int = 1024  # games side by side
    settings: Settings = Settings()
    facts: bool = False  # ``net.NetConfig.facts``
    foresee: bool = False  # ``net.NetConfig.foresee``
    backward: float = 0.0  # share of the games side by side that begin near their end: ``explore.Backward``
    card_vectors: str = "learnt"  # a key of ``CARD_VECTORS``


class _Awake:
    """``seconds`` of wall time spent inside, without the time the process stood still, as under a
    SIGSTOP: a thread ticks every ``_TICK``, and a tick later than ``_LATE`` counts as one ``_TICK``."""

    def __enter__(self) -> _Awake:
        self.seconds, self._over = 0.0, threading.Event()
        self._thread = threading.Thread(target=self._count, args=(time.monotonic(),), daemon=True)
        self._thread.start()
        return self

    def __exit__(self, *_: object) -> None:
        self._over.set()
        self._thread.join()

    def _count(self, last: float) -> None:
        over = False
        while not over:
            over = self._over.wait(_TICK)
            now = time.monotonic()
            self.seconds += now - last if now - last < _LATE else _TICK
            last = now


class Run:
    def __init__(self, config: Config, device: str):
        self.config = config
        torch.manual_seed(config.seed)
        self.net = EntityTransformer(
            replace(SIZES[config.size], facts=config.facts, foresee=config.foresee), CARD_VECTORS[config.card_vectors]()
        ).to(device)
        self.draws, self.orders = (np.random.default_rng([config.seed, i]) for i in (1, 2))
        self.player = Sampler(self.net, self.draws)
        self.learner = Learner(self.net, config.settings, self.orders)
        fixed = config.kingdom and Split(tuple(sorted(config.kingdom)), (), ())
        self.collector = Collector(config.rows, config.seed, kingdoms=fixed, backward=config.backward)
        self.kingdoms = [fixed.train] if fixed else list(split().new_sets)
        self.order = Backward()
        self.updates = self.decisions = 0
        self.seconds = 0.0  # of playing and learning, without what the process stood still

    def update(self) -> dict[str, Any]:
        """Plays, learns once, and says how it went."""
        stopped = len(self.collector.stopped)
        with _Awake() as clock:
            played = self.collector.collect(self.player, self.config.settings.decisions)
            settings = self.config.settings
            learned = estimate(played, settings.trace, settings.margin, settings.margin_scale)
            if self.config.foresee:
                learned = learned._replace(ending=endings(played, self.collector.played))
            losses = self.learner.learn(played, learned)
        self.seconds += clock.seconds
        self.updates += 1
        self.decisions += len(played.column)
        ages = self.collector.ages
        games = self.collector.played
        result, said = outcomes(played, settings.margin, settings.margin_scale), (played.value + 1) / 2
        return {
            "decisions": self.decisions,
            "updates": self.updates,
            "optimizer_steps": int(max(v["step"] for v in self.learner.optimizer.state.values())),
            "seconds": round(self.seconds, 1),
            "load": round(os.getloadavg()[0], 1),
            **_rounded({k: v for k, v in losses._asdict().items() if k not in ("steps", "blocks")}),
            "steps": losses.steps,
            "blocks": _rounded(losses.blocks),
            "age": _rounded({"mean": ages.mean(), "most": ages.max(), "over_2": (ages > 2).mean()}),
            "ties": round(float((played.result == 0).mean()), 4),
            "explained": round(float(1 - ((result - said) ** 2).mean() / result.var()), 4),
            "games": len(games),
            "game_decisions": round(len(played.column) / len(games), 1),
            "capped": sum(g.capped for g in games) / len(games),
            "stopped": (len(self.collector.stopped) - stopped) / len(games),
            "buys": buys(played, learned),
            **(self._drawn(played) if self.config.backward else {}),
        }

    def _drawn(self, played: Decisions) -> dict[str, Any]:
        """Of the games begun near their end, by distance: how many seats, how much of the results the
        chance said at a seat's first decision explains, and the share won by the player on move. Tells
        the order, which sets how far the next games begin."""
        first = np.append(True, (played.game[1:] != played.game[:-1]) | (played.seat[1:] != played.seat[:-1]))
        where = {g.game: (int(g.start.situation), g.position.decision[0]) for g in self.collector.played if g.start.situation}
        distance, mover = np.array([where.get(g, (-1, 0)) for g in played.game[first].tolist()]).T
        said, result = (played.value[first] + 1) / 2, (played.result[first] + 1) / 2
        moves, parts = mover == played.seat[first], {}
        for d in np.unique(distance[distance >= 0]).tolist():
            of = distance == d
            won = round(float(result[of & moves].mean()), 3) if (of & moves).any() else None
            parts[str(d)] = [int(of.sum()), round(explained(said[of], result[of]), 3), won]
        share = round(float(np.isin(played.game, list(where)).mean()), 3)
        line = {"reach": self.collector.reach, "drawn_share": share, "drawn": parts}
        drawn = distance >= 0
        self.order.saw(distance[drawn], moves[drawn], said[drawn], result[drawn])
        self.collector.reach = self.order.reach
        return line

    def evaluate(self, rivals: list[str], games: int, kingdoms: int = 64) -> dict[str, Any]:
        """The most likely actions against each of ``rivals``: about ``games`` games on up to
        ``kingdoms`` kingdoms kept out of training, or on the one the run trains on."""
        player, out = Sampler(self.net, np.random.default_rng(0)), {}
        for name in rivals:
            bot = RIVALS[name](7)
            those = [k for k in self.kingdoms if set(getattr(bot, "PLAYS", ())) <= set(k)][:kingdoms]
            if those:
                r = versus(player, bot, those, max(2, games // (2 * len(those))), 900)
                out[name] = {"games": 2 * r.pairs, "kingdoms": len(those), **_rounded({"rate": r.rate, "low": r.low, "high": r.high})}
                out[name] |= {"capped": r.capped / (2 * r.pairs), **_rounded(asdict(r.habits))}
        return out

    def state(self) -> dict[str, Any]:
        return {
            "config": self.config,
            "net": self.net.state_dict(),
            "optimizer": self.learner.optimizer.state_dict(),
            "collector": self.collector.state(),
            "random": [g.bit_generator.state for g in (self.draws, self.orders)],
            "counts": (self.updates, self.decisions, self.seconds),
            "order": vars(self.order).copy(),
        }

    def restore(self, state: dict[str, Any]) -> None:
        if state["config"] != self.config:
            raise ValueError(f"the run was started as {state['config']}, not {self.config}")
        self.net.load_state_dict(state["net"])
        self.learner.optimizer.load_state_dict(state["optimizer"])
        self.collector.restore(state["collector"])
        for g, was in zip((self.draws, self.orders), state["random"]):
            g.bit_generator.state = was
        self.updates, self.decisions, self.seconds = state["counts"]
        vars(self.order).update(state["order"])


def buys(played: Decisions, learned: Estimate) -> dict[str, dict[str, float]]:
    """By card, over the decisions of the Buy phase that offered it: how many, the mean probability
    of buying it, how often it was bought and the mean advantage then, and the mean chance to win that
    was said and that came. But for Province itself, only decisions that did not offer Province."""
    t = played.tokens
    buying = (t.phase == _BUY) & (t.card_numbers[:, :, CARD_NUMBERS.index("asks")] == 0).all(1)
    row, column = np.nonzero((t.action >= FIRST_CARD) & buying[:, None])
    card = t.action[row, column] - FIRST_CARD
    rich = np.zeros(len(buying), bool)
    rich[row[card == _PROVINCE]] = True
    use = (card == _PROVINCE) | ~rich[row]
    row, column, card = row[use], column[use], card[use]
    bought = played.column[row] == column

    def total(x: np.ndarray) -> np.ndarray:
        return np.bincount(card, x, ACTIONS - FIRST_CARD)

    offers, taken = total(np.ones(len(row))), total(bought)
    sums = (played.policy[row, column], bought * learned.advantage[row], (played.value[row] + 1) / 2, (played.result[row] + 1) / 2)
    probability, gain, said, won = (total(x) for x in sums)
    return {
        card_name(int(c)): {
            "offers": int(offers[c]),
            "bought": int(taken[c]),
            **_rounded({
                "probability": probability[c] / offers[c],
                "gain": gain[c] / taken[c] if taken[c] else float("nan"),
                "said": said[c] / offers[c],
                "won": won[c] / offers[c],
            }),
        }
        for c in np.flatnonzero(offers)
    }


def _rounded(values: dict[str, float]) -> dict[str, float | None]:
    """For a line of JSON, which has no nan."""
    return {k: None if np.isnan(v) else round(float(v), 4) for k, v in values.items()}


def _save(what: object, path: Path) -> None:
    torch.save(what, path.with_suffix(".new"))
    os.replace(path.with_suffix(".new"), path)


def go(run: Run, out: Path, decisions: float, every: int, all_every: int, games: int, stop: list[bool]) -> None:
    """Runs to ``decisions`` or until ``stop`` is no longer empty. Each ``every`` updates and at the end
    it is measured against uniform and money over ``games`` games each, each ``all_every`` and at the
    end against all."""
    out.mkdir(parents=True, exist_ok=True)
    last, log = out / "last.pt", out / "log.jsonl"
    lines = 0
    if last.exists():
        state = torch.load(last, map_location="cpu", weights_only=False)
        run.restore(state["run"])
        lines = state["lines"]
    kept = log.read_text().splitlines(keepends=True)[:lines] if log.exists() else []
    log.write_text("".join(kept))  # what was written after the last save is played again
    while run.decisions < decisions and not stop:
        line = run.update()
        done = run.decisions >= decisions
        measured = done or run.updates % every == 0
        if measured:
            rivals = list(RIVALS) if done or run.updates % all_every == 0 else ["uniform", "money"]
            line["against"] = run.evaluate(rivals, games)
            _save(run.net.state_dict(), out / f"{run.decisions}.pt")
        with log.open("a") as f:
            f.write(json.dumps(line) + "\n")
        lines += 1
        if measured or stop:
            _save({"run": run.state(), "lines": lines}, last)


def main() -> None:
    p = argparse.ArgumentParser(description="One run of way A.")
    p.add_argument("out", type=Path)
    p.add_argument("--size", choices=SIZES, default="xs")
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--decisions", type=float, default=4e6)
    p.add_argument("--device", default="cpu")
    p.add_argument("--rows", type=int, default=Config.rows)
    p.add_argument("--trace", type=float, default=Settings.trace, help="the lambda of GAE")
    p.add_argument("--card-vectors", choices=CARD_VECTORS, default=Config.card_vectors, help="what they start from")
    p.add_argument("--facts", action="store_true", help="the network reads tokens.FACTS")
    p.add_argument("--foresee", action="store_true", help="the network also says at every decision how the game will end")
    p.add_argument("--backward", type=float, default=0.0, help="share of games begun near their end, then ever farther")
    p.add_argument("--kingdom", help="ten cards with commas between: every game is on them")
    p.add_argument("--every", type=int, default=16, help="updates from one evaluation to the next")
    p.add_argument("--all-every", type=int, default=64, help="the same against every fixed player")
    p.add_argument("--games", type=int, default=512, help="of each match of an evaluation")
    args = p.parse_args()
    kingdom = tuple(sorted(args.kingdom.split(","))) if args.kingdom else None
    stop: list[bool] = []
    for s in (signal.SIGINT, signal.SIGTERM):
        signal.signal(s, lambda *_: stop.append(True))
    settings = Settings(trace=args.trace)
    config = Config(
        args.size, args.seed, kingdom, args.rows, settings, args.facts, args.foresee, args.backward, args.card_vectors
    )
    run = Run(config, args.device)
    go(run, args.out, args.decisions, args.every, args.all_every, args.games, stop)


if __name__ == "__main__":
    main()
