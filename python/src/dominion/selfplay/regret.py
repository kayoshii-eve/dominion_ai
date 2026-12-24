"""What each kind of decision costs a player: the chance to win it leaves on the table, measured by
playing on (docs/design/selfplay-base.md, section 6). NumPy only."""

from __future__ import annotations

from collections.abc import Sequence
from typing import NamedTuple

import numpy as np

from dominion import Game, VecEnv, card_name, card_number, layout
from dominion.selfplay.collect import TURN_CAP, Player
from dominion.selfplay.evaluation import Rival, _answer, _Tables
from dominion.selfplay.kingdoms import Kingdom


class Asked(NamedTuple):
    """A decision with two legal actions or more, as its player sees it."""

    kind: str
    game: Game
    obs: np.ndarray  # (OBS_LEN,) int16
    mask: np.ndarray  # (ACTIONS,) bool


def kinds(obs: np.ndarray) -> np.ndarray:
    """The kind of each decision: ``action``; ``buy`` by its player's own turn, or ``buy, end`` with
    four Provinces or fewer left or two empty piles; otherwise the card that asks."""
    phase, by_card = layout.get(obs, "asker"), layout.get(obs, "asker_kind") == 1
    own = (layout.get(obs, "turn_number").astype(int) + 1 - layout.get(obs, "viewer")) // 2
    card, supply = layout.get(obs, "card"), layout.get(obs, "known")[:, layout.ZONES.index("supply")]
    late = (supply * (card == card_number("Province"))).sum(1) <= 4
    late |= ((supply == 0) & (card >= 0)).sum(1) >= 2
    buys = np.where(late, "buy, end", np.where(own <= 4, "buy, turns 1-4", "buy, later"))
    names = [card_name(int(c)) if b else "" for c, b in zip(phase, by_card)]
    plain = np.where(phase == layout.PHASES.index("buy"), buys, "action")
    return np.where(by_card, np.array(names, object), plain.astype(object))


def asked(player: Rival, other: Rival, kingdoms: Sequence[Kingdom], pairs: int, seed: int, share: float) -> list[Asked]:
    """The share ``share`` of the decisions of ``player`` in ``pairs`` pairs of games on each kingdom."""
    rng, out = np.random.default_rng(seed), []
    tables = _Tables(kingdoms, np.random.SeedSequence(seed).generate_state(len(kingdoms), np.uint64), pairs)
    open_ = np.ones(len(tables.mine), bool)
    while open_.any():
        obs, mask, mine = tables.column("obs"), tables.column("mask"), tables.column("seat") == tables.mine
        open_ &= layout.get(obs, "turn_number") <= TURN_CAP
        kept = np.flatnonzero(open_ & mine & (mask.sum(1) > 1) & (rng.random(len(mine)) < share))
        for i, kind in zip(kept.tolist(), kinds(obs[kept])):
            out.append(Asked(kind, tables.sample_game(i, int(rng.integers(2**62))), obs[i].copy(), mask[i].copy()))
        actions = mask.argmax(1)
        for rival, rows in ((player, np.flatnonzero(open_ & mine)), (other, np.flatnonzero(open_ & ~mine))):
            if len(rows):
                actions[rows] = _answer(rival, obs[rows], mask[rows], rows, tables)
        tables.step(actions)
        open_ &= ~tables.column("done")
    return out


def playouts(player: Player, tries: Sequence[tuple[Game, int]], times: int, seed: int, rows: int = 2048) -> np.ndarray:
    """``(len(tries), times)``: the share of the win that the deciding player of each game gets when it
    takes the action and ``player`` plays both seats to the end by its most likely actions. Every time
    the cards it does not see are dealt again; the ``t``-th deal is the same for every action of a game."""
    many = len(tries) * times
    out, rows = np.zeros(many), min(rows, many)
    seats = np.array([game.decision[0] for game, _ in tries])
    env = VecEnv(rows, 1, turn_limit=TURN_CAP)
    batch, job, following = env.reset(), np.full(rows, -1), 0
    free = np.arange(rows)
    while True:
        begin = free[: many - following]
        if len(begin):
            jobs = np.arange(following, following + len(begin))
            env.place(begin, [tries[j // times][0] for j in jobs], [seed * 1_000_003 + j % times for j in jobs], batch)
            job[begin], following = jobs, following + len(begin)
        going = np.flatnonzero(job >= 0)
        if not len(going):
            return out.reshape(len(tries), times)
        actions = batch.mask.argmax(1)
        actions[begin] = [tries[job[i] // times][1] for i in begin]
        rest = np.setdiff1d(going, begin)
        if len(rest):
            actions[rest] = _answer(player, batch.obs[rest], batch.mask[rest], rest, env)
        batch = env.step(actions, out=batch)
        free = going[batch.done[going]]
        out[job[free]] = (batch.outcome[free, seats[job[free] // times]] + 1) / 2
        job[free] = -1


class Cost(NamedTuple):
    """Of the decisions of one kind: what each player's choice wins less than the best one found."""

    many: int
    best: np.ndarray  # (many,) the chance to win after the best action found
    chosen: np.ndarray  # (players, many) the same after each player's choice


def cost(player: Player, positions: Sequence[Asked], choices: np.ndarray, seed: int, tried: int = 64, again: int = 200) -> Cost:
    """``choices`` is ``(players, many)`` engine actions. Every legal action is played on ``tried`` times
    to find the best; then that one and the choices again, with other deals, and only these count."""
    tries = [(p.game, int(a)) for p in positions for a in np.flatnonzero(p.mask)]
    said = playouts(player, tries, tried, 2 * seed).mean(1)
    many = [int(p.mask.sum()) for p in positions]
    best = [int(np.flatnonzero(p.mask)[s.argmax()]) for p, s in zip(positions, np.split(said, np.cumsum(many)[:-1]))]
    every = np.concatenate([[best], choices])
    last = sorted({(i, int(a)) for column in every for i, a in enumerate(column)})
    found = dict(zip(last, playouts(player, [(positions[i].game, a) for i, a in last], again, 2 * seed + 1).mean(1)))
    out = np.array([[found[i, int(a)] for i, a in enumerate(column)] for column in every])
    return Cost(len(positions), out[0], out[1:])
