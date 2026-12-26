"""One-player learning with practice: half of the games are taken up in the middle, with a deck drawn at
random, so that cards are played before the policy would buy them. The goal stays the same.

Credit runs on two clocks, after AlphaDefect (arXiv 2611.31076, section 2.3). A decision that changes the
deck (buying, and what a card trashes or gains) is judged along such decisions alone: the first purchase
is some fifteen steps from the end, not a hundred. A decision of play is judged up to the next of those.
The two kinds are standardised apart, and the first kept more open by its entropy.

``Net`` is the Transformer of ``net`` with two additions: sums over the deck, the hand and the cards still
to be drawn of everything ``effects`` says a card does, and scores read by a small network from the card's
row and the scene together. No card is named.
"""

from __future__ import annotations

from collections.abc import Iterator
from dataclasses import dataclass, replace

import numpy as np
import torch
from torch import nn

from dominion import card_name, layout
from dominion.selfplay import effects, effects_more
from dominion.selfplay.kingdoms import BASE, Kingdom, _ten
from dominion.selfplay.net import EntityTransformer, NetConfig, Output
from dominion.selfplay.solo import _BUY, _TERMINAL, _VILLAGES, _owned, CAP, FIRST_GAME, PILES, PILES_AHEAD, POINTS, PROVINCES, Ended, Games, Goal, Spec, Start, evaluate, held_out
from dominion.selfplay.solo_learn import MIDDLE, SPREAD, answer, drawn, widened
from dominion.selfplay.tokens import CARD_NUMBERS, FIRST_CARD, Tokens, tokenize
from dominion.selfplay.tokens import GOAL as GOAL_COLUMNS

_DEEP = [i for i, c in enumerate(effects.COLUMNS) if c in ("trash_hand", "trash_top", "gain_cost")]
_CHANGES = np.array([bool(row[_DEEP].any()) for row in np.nan_to_num(effects._TABLE)])
for _name, _row in effects_more.ROWS.items():
    _CHANGES[effects.card_number(_name)] = _row[_DEEP].any()
_AT = {n: CARD_NUMBERS.index(f"me_{n}") for n in ("hand", "deck", "discard", "in_play", "aside")}


class Net(EntityTransformer):
    def __init__(self, config: NetConfig, table: np.ndarray | None = None, goals: bool = False):
        """``goals``: whether it is told the goal of the game."""
        table = effects.table() if table is None else table
        super().__init__(config, table)
        w = config.width
        self.goal = nn.Linear(len(GOAL_COLUMNS), w) if goals else None
        self.sums = nn.Linear(3 * (table.shape[1] + 1), w)
        self.card_mlp = nn.Sequential(nn.Linear(2 * w, w), nn.GELU(), nn.Linear(w, 1))
        self.mode_mlp = nn.Sequential(nn.Linear(w, w), nn.GELU(), nn.Linear(w, FIRST_CARD))
        for mlp in (self.card_mlp, self.mode_mlp):
            nn.init.zeros_(mlp[-1].weight)
            nn.init.zeros_(mlp[-1].bias)

    def board(self, t: Tokens) -> tuple[torch.Tensor, torch.Tensor]:
        """The rows before the blocks, the scene first, and which are there."""
        n = t.card_numbers
        hand, drawable = n[..., _AT["hand"]], n[..., _AT["deck"]]
        owned = sum(n[..., i] for i in _AT.values())
        does = self.card_table[t.card]
        parts = []
        for count in (owned, hand, drawable):
            parts += [torch.einsum("nk,nkd->nd", count, does), count.sum(1, keepdim=True)]
        scene = self.scene_numbers(t.scene_numbers[:, : self.scene_columns]) + self.phase(t.phase) + self.step(t.step) + self.given(t.given)
        scene = scene + self.sums(torch.cat(parts, 1))
        x = torch.cat([scene[:, None], self.card_vectors(t.card) + self.card_numbers(n)], 1)
        return x, nn.functional.pad(t.card != self.card.num_embeddings - 1, (1, 0), value=True)

    def forward(self, t: Tokens) -> Output:
        x, seen = self.board(t)
        if self.goal is not None:
            x = torch.cat([x[:, :1] + self.goal(t.scene_numbers[:, self.scene_columns :])[:, None], x[:, 1:]], 1)
        for block in self.blocks:
            x = block(x, seen)
        x = self.norm(x)
        rows = x[:, 1:]
        cards = self.card_mlp(torch.cat([rows, x[:, :1].expand_as(rows)], -1)).squeeze(-1)
        scores = torch.cat([self.mode_mlp(x[:, 0]), cards], 1)
        policy = scores.gather(1, t.read).masked_fill(t.action < 0, -torch.inf).log_softmax(-1)
        return Output(policy, self.win(x[:, 0]).squeeze(-1))


ENDS = 1 + 3 * CAP
"""The ways a game may end: 0 for a goal not reached, then ``Ended.end`` 1 to 3 at each turn 1 to ``CAP``."""


def end_class(e: Ended) -> int:
    return 1 + (e.end - 1) * CAP + min(e.turns, CAP) - 1 if e.end else 0


class GoalNet(Net):
    """The goal is a row of its own. It attends to the board and the board not to it, so what the network
    makes of the board is one for all goals, and further goals asked at the same decision change nothing in
    each other's answers. An action's score is read from its card's row and the goal's together; the goal's
    row says the value and, as ``Output.ending``, logits ``(n, ENDS)`` of when and how the game ends."""

    def __init__(self, config: NetConfig, table: np.ndarray | None = None):
        super().__init__(config, table, goals=True)
        w = config.width
        self.ends = nn.Linear(w, ENDS)
        self.card_mlp = nn.Sequential(nn.Linear(3 * w, w), nn.GELU(), nn.Linear(w, 1))
        self.mode_mlp = nn.Sequential(nn.Linear(2 * w, w), nn.GELU(), nn.Linear(w, FIRST_CARD))
        for last in (self.card_mlp[-1], self.mode_mlp[-1], self.ends):
            nn.init.zeros_(last.weight)
            nn.init.zeros_(last.bias)

    def forward(self, t: Tokens) -> Output:
        board, seen = self.board(t)
        n, k, _ = board.shape
        x = torch.cat([board, self.goal(t.scene_numbers[:, self.scene_columns :])[:, None]], 1)
        mask = nn.functional.pad(seen, (0, 1), value=False)[:, None, :].repeat(1, k + 1, 1)
        mask[:, -1, -1] = True  # the goal's row sees itself; ``Block`` adds the axis of the heads
        for block in self.blocks:
            x = block.masked(x, mask[:, None])
        x = self.norm(x)
        scene, rows, goal = x[:, 0], x[:, 1:-1], x[:, -1]
        wide = goal[:, None].expand_as(rows)
        cards = self.card_mlp(torch.cat([rows, wide, rows * wide], -1)).squeeze(-1)
        scores = torch.cat([self.mode_mlp(torch.cat([scene, goal], -1)), cards], 1)
        policy = scores.gather(1, t.read).masked_fill(t.action < 0, -torch.inf).log_softmax(-1)
        return Output(policy, self.win(goal).squeeze(-1), self.ends(goal))


def middle(rng: np.random.Generator, kingdom: Kingdom, turn: int, goal: Goal = Goal()) -> Start:
    """A drawn deck at least one Province short of the goal's points."""
    while (start := _drawn_deck(rng, kingdom, turn)).value(goal) > (goal.need - 6 if goal.kind in (PROVINCES, POINTS) else 99):
        pass
    return start


def goal_drawn(rng: np.random.Generator) -> Goal:
    """Two to eight Provinces (40 in 100), 18 to 48 points (25), three piles (15), three piles with 6 to 24
    points (20)."""
    kind = int(rng.choice(4, p=(0.40, 0.25, 0.15, 0.20)))
    need = {PROVINCES: 6 * int(rng.integers(2, 9)), POINTS: 6 * int(rng.integers(3, 9)), PILES: 0, PILES_AHEAD: 6 * int(rng.integers(1, 5))}
    return Goal(kind, need[kind])


def low_piles(rng: np.random.Generator, kingdom: Kingdom, start: Start | None) -> Start:
    """``start``, or a new game, with four piles down to two to eight cards: the other player bought the rest."""
    start = start or Start(1, (("Copper", 7), ("Estate", 3)))
    deck, trash, other = dict(start.deck), dict(start.trash), []
    for c in map(str, rng.choice([*kingdom, "Estate", "Duchy"], 4, replace=False)):
        full = 8 if c in ("Estate", "Duchy", "Gardens") or c in effects_more.VICTORY else 10
        gone = full - int(rng.integers(2, 9)) - max(deck.get(c, 0) + trash.get(c, 0) - 3 * (c == "Estate"), 0)
        if gone > 0:
            other.append((c, gone))
    return replace(start, other=tuple(other))


def _drawn_deck(rng: np.random.Generator, kingdom: Kingdom, turn: int) -> Start:
    """A deck of about a card a turn: Silver and Gold and one to six of the ten kinds, each as likely, in
    random shares; in half the decks some starting cards are trashed; later ones hold up to three Provinces."""
    deck, gone = {"Copper": 7, "Estate": 3}, {}
    if rng.random() < 0.5:
        share = rng.random()
        for c in list(deck):
            if n := int(rng.binomial(deck[c], share)):
                gone[c], deck[c] = n, deck[c] - n
    kinds = [str(c) for c in rng.choice(kingdom, int(rng.integers(1, 7)), replace=False)] + ["Silver", "Gold"]
    many = int(rng.integers(max(1, turn - 2), turn + 5))
    for c, n in zip(kinds, rng.multinomial(many, rng.dirichlet(np.ones(len(kinds))))):
        deck[c] = deck.get(c, 0) + min(int(n), 8 if c == "Gardens" or c in effects_more.VICTORY else 10)
    if turn >= 8 and (p := int(rng.integers(0, 4))):
        deck["Province"] = p
    return Start(turn, tuple((c, n) for c, n in deck.items() if n), tuple(gone.items()))


INTRIGUE = tuple(effects_more.INTRIGUE)


def mixed(kingdoms: int = 200, new: tuple[str, ...] = INTRIGUE) -> tuple[Kingdom, ...]:
    """Kingdoms for evaluation, half of the ten from ``new`` or as many as it has, the others of the base set."""
    rng, found, many = np.random.default_rng([20261226, len(new)]), {}, min(5, len(new))
    while len(found) < kingdoms:
        cards = [*rng.choice(new, many, replace=False), *rng.choice(BASE, 10 - many, replace=False)]
        found[tuple(sorted(map(str, cards)))] = None
    return tuple(found)


_COST = {c: int(effects._TABLE[effects.card_number(c)][effects.COLUMNS.index("cost_coins")]) for c in (*BASE, "Silver")}
_COST |= {c: int(r[effects.COLUMNS.index("cost_coins")]) for c, r in effects_more.ROWS.items()}


def opening(rng: np.random.Generator, kingdom: Kingdom) -> Start:
    """The third turn, two purchases made: with 4 and 3 coins in five games of six, else with 5 and 2, each
    drawn evenly from the ten kinds and Silver at that price or less. With 2 there may be nothing to buy."""
    deck = {"Copper": 7, "Estate": 3}
    for coins in (4, 3) if rng.random() < 5 / 6 else (5, 2):
        if on_offer := [c for c in (*kingdom, "Silver") if _COST[c] <= coins]:
            c = str(rng.choice(on_offer))
            deck[c] = deck.get(c, 0) + 1
    return Start(3, tuple(deck.items()))


def source(rng: np.random.Generator, progress: list[float], ramp: float = 3e6, pool: tuple[str, ...] = BASE, goals: bool = False, openings: float = 0.0, fade: tuple[float, float] = (1e15, 2e15)) -> Iterator[Spec]:
    """Training games without end; ``progress[0]`` is the decisions learnt. At first all are practice from
    late turns; by ``ramp`` half are whole games and practice begins anywhere from turn 2. A share ``openings``
    of all begins after a drawn ``opening``: a chance to learn the use of cards, and seldom the opening to
    play, so it falls to 0 between the two numbers of decisions ``fade``."""
    kept = {*held_out(), *mixed(), FIRST_GAME}
    while True:
        kingdom = _ten(rng, pool)
        if kingdom in kept:
            continue
        x = min(1.0, progress[0] / ramp)
        goal = goal_drawn(rng) if goals else Goal()
        start = middle(rng, kingdom, int(rng.integers(round(9 - 7 * x), 15)), goal) if rng.random() < 1 - 0.5 * x else None
        if openings and rng.random() < openings * float(np.interp(progress[0], fade, (1, 0))):
            start = opening(rng, kingdom)
        if goal.kind in (PILES, PILES_AHEAD):
            start = low_piles(rng, kingdom, start)
        yield Spec(kingdom, int(rng.integers(1 << 62)), None, 0, start, goal)


def goal_games(each: int = 100) -> dict[str, list[Spec]]:
    """Held-out kingdoms from the first turn, the same for every goal and network."""
    asked = {"provinces 2": Goal(PROVINCES, 12), "provinces 4": Goal(), "provinces 6": Goal(PROVINCES, 36), "provinces 8": Goal(PROVINCES, 48),
             "points 24": Goal(POINTS, 24), "points 42": Goal(POINTS, 42), "piles": Goal(PILES, 0), "piles with 12": Goal(PILES_AHEAD, 12)}  # fmt: skip
    out = {}
    for name, goal in asked.items():
        rng = np.random.default_rng(27)
        low = goal.kind in (PILES, PILES_AHEAD)
        out[name] = [Spec(k, 6_500_000 + i, None, 0, low_piles(rng, k, None) if low else None, goal) for i, k in enumerate(held_out()[:each])]
    return out


@dataclass(frozen=True)
class Settings:
    rows: int = 512
    decisions: int = 32_768
    epochs: int = 2
    ends: float = 0.25  # weight of the loss of ``GoalNet.ends``
    minibatch: int = 2048
    piece: int = 2048  # of a minibatch at once; smaller for a large network
    trace: float = 0.95
    clip: float = 0.2
    entropy_play: float = 0.01
    entropy_deck: float = 0.03
    value: float = 0.5
    rate: float = 3e-4
    warmup: int = 300
    slower: tuple[float, float] = (20e6, 1 / 3)
    """From so many decisions learnt on, the rate times this: at the full rate a run of 26M fell apart."""
    decay: float = 0.01
    norm: float = 1.0
    drift: float = 0.03
    average: float = 0.995  # of the weights, by step, for evaluation
    ruled: tuple[float, float] | None = None
    """Decisions learnt until which ``trash_rule`` always holds, and by which it has faded out. What it
    chose is learnt by its likelihood, and is no evidence for or against the policy's own taste."""
    copy: float = 0.5
    mimic: float = 0.5
    """Weight of the loss of ``Learner.lessons``, a player's own decisions; it falls to 0 between the two
    numbers of decisions ``mimic_fade``, for the lessons are where to begin and not where to end."""
    mimic_fade: tuple[float, float] = (5e6, 20e6)
    judge_first: float = 5e5
    """With lessons, so many decisions teach the value alone: one that knows nothing would undo the lessons."""
    power: float = 0.0
    """How much a turn saved by a better deck (``solo_power``) adds to the advantage of what made it so, at
    first; it falls to 0 between the two numbers of decisions ``power_fade``. The value does not learn it,
    or it would take it back: so while it is on it bends the aim a little, and it is for the beginning only."""
    power_fade: tuple[float, float] = (10e6, 20e6)
    power_trace: float = 0.8  # by decision, back to the beginning of the turn


def changes_deck(obs: np.ndarray) -> np.ndarray:
    kind, asker = layout.get(obs, "asker_kind"), layout.get(obs, "asker")
    return np.where(kind == 1, _CHANGES[np.clip(asker, 0, len(_CHANGES) - 1)], (kind == 0) & (asker == _BUY))


_COIN = np.nan_to_num(effects._TABLE)[:, effects.COLUMNS.index("coins")]
_NUMBER = {n: effects.card_number(n) for n in ("Estate", "Copper", "Chapel", "Remodel", "Moneylender", "Sentry")}
KEEP_COINS = 3


def trash_rule(obs: np.ndarray, mask: np.ndarray) -> int:
    """The user's rule for the beginning of learning: when a card trashes, every Estate and Copper goes, but
    a Copper stays if the deck would be left with ``KEEP_COINS`` coins or fewer (what all its cards always
    give). The action it asks for at one row, or -1 where it says nothing. A Mine is left out: it improves
    a Treasure and thins nothing."""
    if layout.get(obs, "asker_kind") != 1 or layout.get(obs, "step") != 0:
        return -1
    asker, card, known = int(layout.get(obs, "asker")), layout.get(obs, "card"), layout.get(obs, "known")
    if asker not in _NUMBER.values():
        return -1
    estate, copper = _NUMBER["Estate"], _NUMBER["Copper"]
    owned = known[[layout.ZONES.index(f"{z}0") for z in _AT]].sum(0) + 0
    coins = float((owned * _COIN[np.clip(card, 0, len(_COIN) - 1)] * (card >= 0)).sum())
    coins -= float((layout.get(obs, "picked") * (card == copper)).sum())  # chosen for the trash already
    if asker == _NUMBER["Sentry"]:  # asks about the card on top: 0 trashes it
        top = layout.get(obs, "deck_position")[0]
        if layout.get(obs, "answered")[0] and top[1] == copper:
            coins -= 1
        return 0 if top[0] == estate or (top[0] == copper and coins - 1 > KEEP_COINS) else -1
    if mask[FIRST_CARD + estate]:
        return FIRST_CARD + estate
    return FIRST_CARD + copper if mask[FIRST_CARD + copper] and coins - 1 > KEEP_COINS else -1


_TRASHES = np.nan_to_num(effects._TABLE)[:, effects.COLUMNS.index("trash_hand")] > 0


def power_left(power, obs: np.ndarray) -> np.ndarray:
    """``Power.turns`` for the goal and the deck of each row, less the cards already chosen for the trash; 0
    for the goals of piles."""
    from dominion.selfplay.solo_power import NUMBERS

    card, owned = layout.get(obs, "card"), _owned(obs)
    asker = np.clip(layout.get(obs, "asker"), 0, len(_TRASHES) - 1)
    trashing = (layout.get(obs, "asker_kind") == 1) & _TRASHES[asker]
    owned = owned - layout.get(obs, "picked") * trashing[:, None]
    kind, need, value = layout.get(obs, "known")[:, layout.ZONES.index("trash"), -5:-2].astype(np.float64).T
    count = np.stack([(owned * (card == c)).sum(1) for c in NUMBERS], 1)
    return np.where(kind <= POINTS + 1, power.turns(count, np.maximum(need - value, 0)), 0.0)


def credit(left: np.ndarray, turn: np.ndarray, after: float, trace: float) -> np.ndarray:
    """For one game's decisions in order, the turns ``left`` by the deck's power that each saved, and with
    ``trace`` what the later ones of the same turn saved. ``after`` is what is left when they are over."""
    saved = left - np.append(left[1:], after)
    for i in range(len(saved) - 2, -1, -1):
        if turn[i] == turn[i + 1]:
            saved[i] += trace * saved[i + 1]
    return saved


def two_clocks(value: np.ndarray, deep: np.ndarray, end: float, trace: float) -> tuple[np.ndarray, np.ndarray]:
    """Advantages and value targets of one game's decisions in order; ``end`` is its result, or the value
    of the decision that follows this piece."""
    n = len(value)
    gain, d_deep, v_deep, d_play, after = np.empty(n), 0.0, end, 0.0, end
    for i in range(n - 1, -1, -1):
        if deep[i]:
            d_deep = v_deep - value[i] + trace * d_deep
            gain[i], v_deep, d_play = d_deep, value[i], 0.0
        else:
            d_play = after - value[i] + trace * d_play
            gain[i] = d_play
        after = value[i]
    return gain, gain + value


def stacked(taken: list[tuple]) -> Tokens:
    """Single decisions as one batch."""
    fields = []
    for f, name in enumerate(Tokens._fields):
        col = [d[f] for d in taken]
        if name in ("action", "read"):
            wide = np.full((len(col), max(map(len, col))), -1 if name == "action" else 0, np.int64)
            for row, x in zip(wide, col):
                row[: len(x)] = x
            col = wide
        fields.append(np.asarray(col))
    return Tokens(*fields)


class Collector:
    def __init__(self, games: Games, net: Net, settings: Settings, rng: np.random.Generator, power=None):
        self.power = power  # ``solo_power.Power``, for ``Settings.power``
        self.games, self.net, self.s, self.rng = games, net, settings, rng
        self.seen = 0.0  # decisions learnt so far
        self.held: list[list] = [[] for _ in range(games.n)]
        self.story: list[list] = [[] for _ in range(games.n)]
        """Decisions of the games in play, for what is only known at their end: the first of each and half of
        the others. A game lasts longer than a ``collect``, so its early decisions have no end in ``chains``."""

    def collect(self, wait=lambda: None) -> tuple[dict, list[Ended]]:
        ended, chains, count, g, share, past = [], [], 0, self.games, 0.0, []
        if self.s.ruled:
            share = float(np.interp(self.seen, self.s.ruled, (1, 0)))
        while count < self.s.decisions:
            wait()
            rows, actions = g.rows, np.zeros(0, np.int64)
            if len(rows):
                obs, mask = g.obs, g.mask
                t = tokenize(obs, mask)
                p, value = answer(self.net, t)
                column, deep, many = drawn(p, self.rng), changes_deck(obs), mask.sum(1) > 1
                left = power_left(self.power, obs) if self.power is not None else np.zeros(len(rows))
                number = layout.get(obs, "turn_number")
                for j, i in enumerate(rows):
                    if many[j]:
                        ruled = share > 0 and (want := trash_rule(obs[j], mask[j])) >= 0 and self.rng.random() < share
                        if ruled:
                            column[j] = np.flatnonzero(t.action[j] == want)[0]
                        self.held[i].append((tuple(x[j] for x in t), int(column[j]), float(p[j, column[j]]), float(value[j]), bool(deep[j]), ruled, float(left[j]), int(number[j])))
                        if not self.story[i] or self.rng.random() < 0.5:
                            self.story[i].append(self.held[i][-1][0])
                count += int(many.sum())
                actions = t.action[np.arange(len(rows)), column]
            for i, e in g.step(actions):
                ended.append(e)
                past += [(d, end_class(e)) for d in self.story[i]]
                self.story[i] = []
                if self.held[i]:
                    chains.append((self.held[i], e.result, 0.0 if e.reached else self.held[i][-1][6]))
                self.held[i] = []
        for i, c in enumerate(self.held):
            if len(c) > 1:
                chains.append((c[:-1], c[-1][3], c[-1][6]))
                self.held[i] = c[-1:]
        gain, target = [], []
        weight = self.s.power * float(np.interp(self.seen, self.s.power_fade, (1, 0)))
        for c, end, after in chains:
            a, b = two_clocks(np.array([d[3] for d in c]), np.array([d[4] for d in c]), end, self.s.trace)
            if weight:
                a = a + weight * credit(np.array([d[6] for d in c]), np.array([d[7] for d in c]), after, self.s.power_trace)
            gain.append(a)
            target.append(b)
        taken = [d for c, _, _ in chains for d in c]
        return {
            "past": (stacked([d for d, _ in past]), np.array([c for _, c in past], np.int64)) if past else None,
            "tokens": stacked([d[0] for d in taken]), "column": np.array([d[1] for d in taken]), "deep": np.array([d[4] for d in taken]), "ruled": np.array([d[5] for d in taken]),
            "before": np.log(np.maximum([d[2] for d in taken], 1e-30)).astype(np.float32),
            "value": np.array([d[3] for d in taken], np.float32),
            "gain": np.concatenate(gain).astype(np.float32), "target": np.concatenate(target).astype(np.float32),
        }, ended  # fmt: skip


def lessons(path) -> tuple[Tokens, np.ndarray]:
    """A player's decisions from a file of ``obs`` rows, ``mask`` and ``action``, all for four Provinces, as
    tokens and the column of the action taken. Playing out Treasures is left out: it teaches nothing."""
    from dominion.selfplay.solo import _piles, worth
    from dominion.selfplay.tokens import write_goal

    with np.load(path) as z:
        obs, mask, action = z["obs"], z["mask"], z["action"]
    treasure = (layout.get(obs, "asker_kind") == 0) & (layout.get(obs, "asker") == layout.PHASES.index("treasure"))
    obs, mask, action = obs[~treasure], mask[~treasure], action[~treasure]
    card, pile, goal = layout.get(obs, "card"), _piles(obs)[:, 0], Goal()
    low = np.sort(np.where(card >= 0, pile, 99), 1)[:, :3].sum(1)
    empty = ((pile == 0) & (card >= 0)).sum(1)
    write_goal(obs, np.stack([np.full(len(obs), goal.kind + 1), np.full(len(obs), goal.need), worth(card, _owned(obs)), low, empty], 1))
    tokens = widened(tokenize(obs, mask))
    return tokens, (tokens.action == action[:, None]).argmax(1)


def mimic(net: Net, taught: tuple[Tokens, np.ndarray], epochs: int = 25, rate: float = 1e-3, seed: int = 1) -> float:
    """Fits the policy to ``lessons`` and says the share it then chooses alike."""
    device, rng, (tokens, column) = next(net.parameters()).device, np.random.default_rng(seed), taught
    optimizer = torch.optim.AdamW(net.parameters(), rate, weight_decay=0.05)
    tokens, right = Tokens(*(torch.from_numpy(x).to(device) for x in tokens)), torch.from_numpy(column).to(device)
    for _ in range(epochs):
        for part in np.array_split(rng.permutation(len(column)), max(len(column) // 64, 1)):
            part = torch.from_numpy(part).to(device)
            optimizer.zero_grad()
            nn.functional.nll_loss(net(Tokens(*(x[part] for x in tokens))).policy, right[part]).backward()
            nn.utils.clip_grad_norm_(net.parameters(), 1.0)
            optimizer.step()
    with torch.no_grad():
        return float((net(tokens).policy.argmax(1) == right).float().mean())


class Learner:
    def __init__(self, net: Net, settings: Settings, taught: tuple[Tokens, np.ndarray] | None = None):
        self.lessons = None
        if taught:
            device = next(net.parameters()).device
            self.lessons = Tokens(*(torch.from_numpy(x).to(device) for x in taught[0])), torch.from_numpy(taught[1]).to(device)
        self.net, self.s, self.steps, self.seen = net, settings, 0, 0.0
        self.device = next(net.parameters()).device
        self.optimizer = torch.optim.AdamW(net.parameters(), settings.rate, weight_decay=settings.decay)
        self.mean = {k: v.detach().clone() for k, v in net.state_dict().items()}

    def learn(self, data: dict) -> dict:
        s, n, deep = self.s, len(data["column"]), data["deep"]
        normal = data["gain"].copy()
        own = ~data["ruled"]
        for part in (deep & own, ~deep & own):
            if part.any():
                normal[part] = (normal[part] - normal[part].mean()) / max(float(normal[part].std()), 0.1)
        put = lambda x: torch.from_numpy(x).to(self.device)  # noqa: E731
        tokens = Tokens(*map(put, widened(data["tokens"])))
        normal[~own] = 0
        free = put(own.astype(np.float32))
        gain, column, before = put(normal), put(data["column"]), put(data["before"])
        open_ = put(np.where(deep, s.entropy_deck, s.entropy_play).astype(np.float32))
        target, size, rows, epochs = put((data["target"] - np.float32(MIDDLE)) / np.float32(SPREAD)), min(s.minibatch, n), [], 0
        past, ends = data["past"] if isinstance(self.net, GoalNet) else None, []
        if past:
            told, classes = Tokens(*map(put, widened(past[0]))), put(past[1])
            shares = torch.randperm(len(classes), device=self.device).tensor_split(max(n // size, 1))
        teach, play, alike = 0.0, 1.0, []
        if self.lessons:
            teach, play = s.mimic * float(np.interp(self.seen, s.mimic_fade, (1, 0))), float(self.seen >= s.judge_first)
        for _ in range(s.epochs):
            order, first = torch.randperm(n, device=self.device), len(rows)
            for at in range(0, n - size + 1, size):
                whole = order[at : at + size]
                self.optimizer.zero_grad()
                told_all, sums = (1 - free[whole]).sum().clamp(min=size / 64), 0.0
                for part in whole.split(s.piece):  # the same gradient as at once, in less memory
                    out = self.net(Tokens(*(x[part] for x in tokens)))
                    moved = out.policy.gather(1, column[part, None])[:, 0] - before[part]
                    ratio, g = moved.exp(), gain[part]
                    policy = -torch.minimum(ratio * g, ratio.clamp(1 - s.clip, 1 + s.clip) * g).sum() / size
                    value = nn.functional.smooth_l1_loss(out.win, target[part], reduction="sum") / size
                    entropy = -(out.policy.exp() * out.policy.masked_fill(out.policy == -torch.inf, 0)).sum(1)
                    copied = -((1 - free[part]) * out.policy.gather(1, column[part, None])[:, 0]).sum() / told_all
                    (play * (policy + s.copy * copied - (open_[part] * entropy).sum() / size) + s.value * value).backward()
                    drift = ((ratio - 1 - moved) * free[part]).sum() / size
                    sums = sums + torch.stack([policy, value, entropy.sum() / size, drift]).detach()
                if past and epochs == 0 and len(share := shares[at // size]):  # once: it is no guess of the policy's
                    for part in share.split(s.piece):
                        loss = nn.functional.cross_entropy(self.net(Tokens(*(x[part] for x in told))).ending, classes[part], reduction="sum") / len(share)
                        (s.ends * loss).backward()
                        ends.append(loss.detach() * len(share) / len(part))
                if teach:
                    part = torch.randint(len(self.lessons[1]), (128,), device=self.device)
                    loss = nn.functional.nll_loss(self.net(Tokens(*(x[part] for x in self.lessons[0]))).policy, self.lessons[1][part])
                    (teach * loss).backward()
                    alike.append(loss.detach())
                norm = nn.utils.clip_grad_norm_(self.net.parameters(), s.norm)
                self.steps += 1
                for group in self.optimizer.param_groups:
                    group["lr"] = s.rate * min(1.0, self.steps / s.warmup) * (s.slower[1] if self.seen >= s.slower[0] else 1)
                self.optimizer.step()
                with torch.no_grad():
                    keep = min(s.average, self.steps / (self.steps + 10))
                    now = self.net.state_dict()
                    for k, v in self.mean.items():
                        v.lerp_(now[k], 1 - keep) if v.is_floating_point() else v.copy_(now[k])
                    rows.append(torch.cat([sums, norm[None]]))
            epochs += 1
            if float(torch.stack(rows[first:])[:, 3].mean()) > s.drift:
                break
        said = torch.stack(rows).float().cpu().numpy().mean(0).tolist()
        if self.device.type == "mps":
            torch.mps.empty_cache()
        left = np.var(data["target"] - data["value"]) / max(float(np.var(data["target"])), 1e-8)
        return {**dict(zip(("policy", "value", "entropy", "kl", "grad_norm"), said)), "explained": float(1 - left), "lessons": float(torch.stack(alike).mean()) if alike else 0.0, "ends": float(torch.stack(ends).mean()) if ends else 0.0,
                "epochs": epochs, "learned": n, "ruled": float(data["ruled"].mean()), "deep": float(deep.mean())}  # fmt: skip


# The exam of using cards: decks nobody chose, and no card singled out.

ACTIONS = tuple(c for c in BASE if c != "Gardens")


def exam_decks(each: int = 24, names: tuple[str, ...] = ACTIONS) -> dict[str, list[Spec]]:
    """For every card of ``names`` ``each`` random midgame decks that hold two copies of it, else of the base set."""
    out = {}
    for a, name in enumerate(names):
        a += 100 * (names is not ACTIONS)
        rng, specs = np.random.default_rng([2026, a]), []
        for i in range(each):
            others = [c for c in BASE if c != name]
            kingdom = tuple(sorted([name, *map(str, rng.choice(others, 9, replace=False))]))
            s = middle(rng, kingdom, int(rng.integers(4, 9)))
            deck = {**dict(s.deck), name: 2}
            specs.append(Spec(kingdom, 9_000_000 + 1000 * a + i, None, 0, Start(s.turn, tuple(deck.items()), s.trash)))
        out[name] = specs
    return out


def without(policy, name: str):
    """The same policy that may not play ``name``."""
    from dominion import card_number

    at, action = FIRST_CARD + card_number(name), layout.PHASES.index("action")

    def played(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        mask = mask.copy()
        turn = (layout.get(obs, "asker_kind") == 0) & (layout.get(obs, "asker") == action)
        mask[turn, at] = False
        return policy(obs, mask)

    return played


def village_first(net, kingdoms: tuple[Kingdom, ...]) -> tuple[int, int]:
    """With one Action left and both a village and a terminal Action to play: how often the village was, and
    how often there was the choice, over a game in each of ``kingdoms``."""
    from dominion.selfplay.solo_learn import policy_of

    policy, said = policy_of(net), [0, 0]
    villages, terminals = ([FIRST_CARD + c for c in k] for k in (_VILLAGES, _TERMINAL))

    def counted(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        action = policy(obs, mask)
        turn = (layout.get(obs, "asker_kind") == 0) & (layout.get(obs, "asker") == layout.PHASES.index("action"))
        both = turn & (layout.get(obs, "turn_actions") == 1) & mask[:, villages].any(1) & mask[:, terminals].any(1)
        said[0] += int(np.isin(action[both], villages).sum())
        said[1] += int(both.sum())
        return action

    evaluate(counted, [Spec(k, 8_000_000 + i) for i, k in enumerate(kingdoms)])
    return said[0], said[1]


__all__ = ["CAP", "Net", "card_name"]
