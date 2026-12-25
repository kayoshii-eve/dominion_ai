"""Reading ahead in one-player games: at a decision, many games are played on from what the player
knows, the hidden cards dealt anew each time, and the action whose games end soonest is taken.

A tree remembers the decisions met. At one the search knows, the action follows UCB1 over the mean
result alone: every legal action is tried before any is tried again, and the policy's taste has no say
there. At a new one the game is played on to its end by the policy (``value`` None), or a value says how
it would end. No card is named anywhere. NumPy only; the networks are functions the caller gives.
"""

from __future__ import annotations

from collections.abc import Callable

import numpy as np

from dominion import layout
from dominion.batch import VecEnv
from dominion.selfplay.solo import _BUY, _MINE, _PROVINCE, _SUPPLY, CAP, FIRST_GAME, GOAL, MISSING
from dominion.solitaire import decline, own_turn_of

SPREAD = 2.5
"""How far one game's turns lie from their mean, in turns: the scale of UCB1's margin."""

Policy = Callable[[np.ndarray, np.ndarray], np.ndarray]  # (obs, mask) -> actions
Value = Callable[[np.ndarray, np.ndarray], np.ndarray]  # (obs, mask) -> results, in turns below 0


class Node:
    __slots__ = ("actions", "count", "done", "total")

    def __init__(self, actions: np.ndarray):
        self.actions, n = actions, len(actions)
        self.count, self.done, self.total = np.zeros(n), np.zeros(n), np.zeros(n)

    def choose(self, rng: np.random.Generator) -> int:
        fresh = np.flatnonzero(self.count == 0)
        if len(fresh):
            i = int(rng.choice(fresh))
        else:
            mean = np.divide(self.total, self.done, out=np.full(len(self.done), -np.inf), where=self.done > 0)
            if not np.isfinite(mean).any():
                i = int(self.count.argmin())
            else:
                mean = np.where(self.done > 0, mean, mean[np.isfinite(mean)].mean())
                i = int((mean + SPREAD * np.sqrt(np.log(self.count.sum()) / self.count)).argmax())
        self.count[i] += 1
        return i


def key(obs: np.ndarray, mask: np.ndarray) -> bytes:
    """What tells two decisions apart. When buying it is the turn, the money and the cards owned, not
    where they lie: deals that differ in the order of the deck still meet there. What may be bought is told
    too: cards trashed are owned by nobody, so a pile may be empty in one of two such games alone."""
    if int(layout.get(obs, "asker_kind")) == 0 and int(layout.get(obs, "asker")) == _BUY:
        owned = layout.get(obs, "known")[_MINE].sum(0, dtype=np.int64) + layout.get(obs, "unknown")
        at = [int(layout.get(obs, n)) for n in ("turn_number", "turn_coins", "turn_buys")]
        return b"buy" + np.array([*at, *owned], np.int16).tobytes() + np.packbits(mask).tobytes()
    return obs.tobytes()


def best(actions: np.ndarray, count: np.ndarray, mean: np.ndarray) -> int:
    """The action with the best mean among those read at least a third as often as the most read one."""
    return int(actions[np.where(count >= count.max() / 3, mean, -np.inf).argmax()])


class Reader:
    def __init__(self, rows: int, games: int, seed: int, policy: Policy, value: Value | None = None):
        self.rows, self.games, self.policy, self.value = rows, games, policy, value
        self.env = VecEnv(rows, 1, kingdom=FIRST_GAME)
        self.batch = self.env.reset()
        self.rng = np.random.default_rng(seed)
        self.played = 0

    def read(self, roots: list) -> list[tuple[np.ndarray, np.ndarray, np.ndarray]]:
        """``roots`` are functions ``seed -> Game`` dealing from what the player knows. For each root the
        legal actions, the games through each and their mean result."""
        trees: list[dict[bytes, Node]] = [{} for _ in roots]
        first: list[Node | None] = [None] * len(roots)
        left = np.repeat(np.arange(len(roots)), self.games)
        left = left.reshape(len(roots), -1).T.ravel()  # in turn, so that all roots grow together
        at, of = 0, np.full(self.rows, -1)
        path: list[list[tuple[Node, int]]] = [[] for _ in range(self.rows)]
        inside = np.zeros(self.rows, bool)

        def deal(free: np.ndarray) -> None:
            nonlocal at
            take = left[at : at + len(free)]
            at += len(take)
            of[free] = -1
            some = free[: len(take)]
            of[some] = take
            inside[some] = True
            if len(some):
                games = [roots[r](int(self.rng.integers(1 << 62))) for r in take]
                self.env.place(some, games, self.rng.integers(1 << 62, size=len(some)).astype(np.uint64), self.batch)
            for i in some:
                path[i] = []

        def finish(rows: np.ndarray, results: np.ndarray) -> None:
            for i, r in zip(rows, results):
                for node, a in path[i]:
                    node.done[a] += 1
                    node.total[a] += r
            self.played += len(rows)

        deal(np.arange(self.rows))
        while (of >= 0).any():
            batch = self.batch
            answers, _ = decline(batch.mask)
            mine = np.flatnonzero((of >= 0) & (batch.seat == 0))
            ask, told = [], []
            for i in mine[inside[mine]]:
                legal = np.flatnonzero(batch.mask[i])
                if len(legal) == 1:
                    answers[i] = legal[0]
                    continue
                r, k = of[i], key(batch.obs[i], batch.mask[i])
                node = trees[r].get(k)
                if node is None:
                    node = trees[r][k] = Node(legal)
                    if first[r] is None:
                        first[r] = node
                    elif self.value is not None:
                        told.append(i)
                        continue
                    else:
                        inside[i] = False
                        continue
                a = node.choose(self.rng)
                path[i].append((node, a))
                answers[i] = node.actions[a]
            ended = np.zeros(self.rows, bool)
            if told:
                t = np.array(told)
                finish(t, self.value(batch.obs[t], batch.mask[t]))
                ended[t] = True
            ask = mine[~inside[mine]]
            if len(ask):
                answers[ask] = self.policy(batch.obs[ask], batch.mask[ask])
            turn = own_turn_of(layout.get(batch.obs, "turn_number").astype(np.int64), 0)
            # A row whose reading just ended is stepped once more and then dealt anew: its game no longer counts.
            self.env.step(answers, out=batch)
            card = layout.get(batch.obs, "card")
            supply = np.where(batch.done[:, None], batch.ended_supply, layout.get(batch.obs, "known")[:, _SUPPLY])
            card = np.where(batch.done[:, None], batch.ended_card, card)
            gone = 8 - (supply.astype(np.int64) * (card == _PROVINCE)).sum(1)
            now = own_turn_of(layout.get(batch.obs, "turn_number").astype(np.int64), 0)
            live = (of >= 0) & ~ended
            good = live & (gone >= GOAL)
            bad = live & ~good & (batch.done | ((now > CAP) & (layout.get(batch.obs, "turn_player") == 0)))
            over = np.flatnonzero(good | bad)
            finish(over, np.where(good, -turn, -CAP - MISSING * (GOAL - gone))[over])
            ended[over] = True
            if ended.any():
                deal(np.flatnonzero(ended))
        out = []
        for n in first:
            out.append((n.actions, n.done.copy(), np.divide(n.total, n.done, out=np.full(len(n.done), -99.0), where=n.done > 0)))
        return out
