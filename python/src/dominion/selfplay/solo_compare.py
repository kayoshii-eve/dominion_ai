"""One-player learning without a value: games are judged against other games of the same kingdom.

An update takes a few kingdoms. In each, the policy plays ``GROUP`` games, and every decision of a game
is credited with the game's result less the group's mean: nothing predicts how a game ends.

Beside them ways of buying are searched. A ``Way`` names cards to get and starting cards to trash for a
whole game; where it names nothing the policy decides, so it asks "the policy, but with these cards".
Random ways play a few games, the best are varied and play again, and the last one meets the policy on
fresh games with the same seeds. Only if it wins there by a clear margin are its games learnt, by the
likelihood of what it did. A way that loses teaches nothing, so trying a card never speaks against it.
"""

from __future__ import annotations

from dataclasses import dataclass, replace

import numpy as np
import torch

from dominion import layout
from dominion._core import FIRST_CARD, card_number
from dominion.selfplay.kingdoms import BASE, Kingdom, _ten
from dominion.selfplay.solo import _BUY, _MINE, _PROVINCE, FIRST_GAME, Ended, Games, Spec, held_out
from dominion.selfplay.solo_learn import answer, drawn, widened
from dominion.selfplay.tokens import NO_CARD, Tokens, tokenize

KINGDOMS, GROUP = 4, 32
RANDOM, FIRST, KEEP, VARIED, SECOND, LAST = 40, 4, 8, 24, 4, 12
CLEAR = 1.0
"""The least margin, in turns, a way must win by; and at least two standard errors."""

_GOLD, _ESTATE, _COPPER, _CURSE = (card_number(c) for c in ("Gold", "Estate", "Copper", "Curse"))
_TRASHERS = {card_number(c) for c in ("Chapel", "Remodel", "Moneylender")}
_GAINERS = {(card_number("Workshop"), 0), (card_number("Remodel"), 1), (card_number("Artisan"), 0)}


@dataclass(frozen=True)
class Way:
    copies: tuple[tuple[int, int], ...]  # (card number, copies), the most wanted first
    trash: int = 0  # 0 nothing, 1 Curses and Estates, 2 Coppers too
    gold: bool = True  # Gold comes before its cards

    @staticmethod
    def draw(rng: np.random.Generator, kingdom: Kingdom) -> Way:
        cards = rng.choice([card_number(c) for c in kingdom], rng.integers(1, 5), replace=False)
        return Way(tuple((int(c), int(rng.integers(1, 5))) for c in cards), int(rng.integers(3)), bool(rng.integers(2)))

    def varied(self, rng: np.random.Generator, kingdom: Kingdom) -> Way:
        copies, kind = list(self.copies), rng.integers(6)
        others = [card_number(c) for c in kingdom if card_number(c) not in dict(copies)]
        if kind <= 1 and others:
            copies.insert(int(rng.integers(len(copies) + 1)), (int(rng.choice(others)), int(rng.integers(1, 5))))
        elif kind == 2 and len(copies) > 1:
            copies.pop(int(rng.integers(len(copies))))
        elif kind == 3:
            return replace(self, trash=int(rng.integers(3)))
        elif kind == 4:
            return replace(self, gold=not self.gold)
        else:
            i = int(rng.integers(len(copies)))
            copies[i] = (copies[i][0], max(1, copies[i][1] + int(rng.choice([-1, 1, 2]))))
        return replace(self, copies=tuple(copies))

    def wants(self, obs: np.ndarray, mask: np.ndarray, rng: np.random.Generator) -> int:
        """The action it names at one row, or -1 where the policy decides."""
        asker, card = int(layout.get(obs, "asker")), layout.get(obs, "card")
        if layout.get(obs, "asker_kind") == 1:
            step = int(layout.get(obs, "step"))
            if asker in _TRASHERS and step == 0:
                bad = (_CURSE, _ESTATE, _COPPER)[: (0, 2, 3)[self.trash]]
                return next((FIRST_CARD + c for c in bad if mask[FIRST_CARD + c]), -1)
            if (asker, step) not in _GAINERS:
                return -1
        elif asker != _BUY or mask[FIRST_CARD + _PROVINCE] or (self.gold and mask[FIRST_CARD + _GOLD]):
            return -1
        own = layout.get(obs, "known")[_MINE].sum(0)
        return next((FIRST_CARD + c for c, n in self.copies if mask[FIRST_CARD + c] and own[card == c].sum() < n), -1)


@dataclass
class Moves:
    """The decisions of one game that had a choice."""

    tokens: list
    column: list
    before: list


def play(net, specs: list[Spec], rng: np.random.Generator, keep=lambda spec: False, wait=lambda: None, rows: int = 768):
    """Every game to its end, in order, with the moves of those ``keep`` names."""
    tagged = [Spec(s.kingdom, s.seed, s.plan, i) for i, s in enumerate(specs)]
    games, ended = Games(iter(tagged), min(rows, len(tagged))), {}
    moves = {i: Moves([], [], []) for i, s in enumerate(specs) if keep(s)}
    while len(ended) < len(tagged):
        wait()
        actions = np.zeros(0, np.int64)
        if len(games.rows):
            obs, mask = games.obs, games.mask
            t = tokenize(obs, mask)
            p, _ = answer(net, t)
            column = drawn(p, rng)
            choice = mask.sum(1) > 1
            for j, i in enumerate(games.rows):
                spec = games.spec[i]
                if spec.plan is not None and choice[j] and (named := spec.plan.wants(obs[j], mask[j], rng)) >= 0:
                    column[j] = np.flatnonzero(t.action[j] == named)[0]
                if choice[j] and spec.tag in moves:
                    m = moves[spec.tag]
                    m.tokens.append(tuple(x[j] for x in t))
                    m.column.append(int(column[j]))
                    m.before.append(float(np.log(max(p[j, column[j]], 1e-30))))
            actions = t.action[np.arange(len(column)), column]
        ended.update({e.spec.tag: e for _, e in games.step(actions)})
    return [ended[i] for i in range(len(tagged))], moves


@dataclass
class Found:
    kingdom: Kingdom
    way: Way
    margin: float
    error: float
    policy: list[Ended]
    best: list[Ended]
    policy_moves: list[Moves]
    best_moves: list[Moves]

    @property
    def won(self) -> bool:
        return self.margin > max(CLEAR, 2 * self.error)


def search(net, kingdoms: list[Kingdom], rng: np.random.Generator, wait=lambda: None) -> tuple[list[Found], int]:
    """The best way found in each kingdom against the policy, and the games played."""
    scores: list[dict[Way, list[float]]] = [{} for _ in kingdoms]
    count = 0

    def trial(ways: list[list[Way]], n: int) -> None:
        nonlocal count
        seeds = [[int(s) for s in rng.integers(1 << 62, size=n)] for _ in kingdoms]
        specs = [Spec(k, s, w) for k, ws, ss in zip(kingdoms, ways, seeds) for w in ws for s in ss]
        ended, _ = play(net, specs, rng, wait=wait)
        count += len(ended)
        at = 0
        for i, ws in enumerate(ways):
            for w in ws:
                scores[i].setdefault(w, []).extend(e.result for e in ended[at : at + n])
                at += n

    def top(i: int, n: int, least: int = 0) -> list[Way]:
        able = [w for w, r in scores[i].items() if len(r) >= least]
        return sorted(able, key=lambda w: -np.mean(scores[i][w]))[:n]

    trial([list({Way.draw(rng, k) for _ in range(RANDOM)}) for k in kingdoms], FIRST)
    best = [top(i, KEEP) for i in range(len(kingdoms))]
    trial([list({*b, *(b[int(rng.integers(len(b)))].varied(rng, k) for _ in range(VARIED))}) for b, k in zip(best, kingdoms)], SECOND)
    trial([top(i, KEEP) for i in range(len(kingdoms))], LAST)
    ways = [top(i, 1, LAST)[0] for i in range(len(kingdoms))]

    specs = []
    for k, w in zip(kingdoms, ways):
        seeds = [int(s) for s in rng.integers(1 << 62, size=GROUP)]
        specs += [Spec(k, s) for s in seeds] + [Spec(k, s, w) for s in seeds]
    ended, moves = play(net, specs, rng, keep=lambda s: True, wait=wait)
    count += len(ended)
    found = []
    for i, (k, w) in enumerate(zip(kingdoms, ways)):
        a, b = 2 * i * GROUP, (2 * i + 1) * GROUP
        own, other = ended[a:b], ended[b : b + GROUP]
        gap = np.array([y.result - x.result for x, y in zip(own, other)])
        found.append(Found(k, w, float(gap.mean()), float(gap.std(ddof=1) / GROUP**0.5), own, other,
                           [moves[j] for j in range(a, b)], [moves[j] for j in range(b, b + GROUP)]))  # fmt: skip
    return found, count


def credits(results: np.ndarray, moves: np.ndarray) -> np.ndarray:
    """Each result less the mean of the group, over its spread (at least one turn). A game counts in the
    mean as often as it has ``moves``: a slow game has more of them, and with a plain mean the credits
    learnt from would add up to less than 0 and speak against whatever is played."""
    return (results - np.average(results, weights=moves)) / max(float(results.std(ddof=1)), 1.0)


def kingdoms(rng: np.random.Generator, n: int, kept=frozenset({*held_out(), FIRST_GAME})) -> list[Kingdom]:
    out = []
    while len(out) < n:
        if (k := _ten(rng, BASE)) not in kept:
            out.append(k)
    return out


@dataclass(frozen=True)
class Settings:
    epochs: int = 2
    minibatch: int = 1024
    clip: float = 0.2
    entropy: float = 0.003
    imitate: float = 0.5
    rate: float = 1e-4
    warmup: int = 200
    decay: float = 0.01
    norm: float = 1.0
    drift: float = 0.03


def arrays(found: list[Found]) -> dict:
    """The decisions to learn from. ``credit`` is of the policy's own games, ``copy`` the weight of the
    likelihood in a winning way's games; one of the two is 0."""
    tokens, column, before, credit, copy = [], [], [], [], []
    for f in found:
        groups = [(f.policy_moves, credits(np.array([e.result for e in f.policy]), np.array([len(m.column) for m in f.policy_moves])), np.zeros(GROUP))]
        if f.won:
            groups.append((f.best_moves, np.zeros(GROUP), np.full(GROUP, min(f.margin / 2, 1.5))))
        for games, own, other in groups:
            for m, c, w in zip(games, own, other):
                tokens += m.tokens
                column += m.column
                before += m.before
                credit += [c] * len(m.column)
                copy += [w] * len(m.column)
    fields = []
    for i, name in enumerate(Tokens._fields):
        values = [t[i] for t in tokens]
        if name in ("action", "read") or len({v.shape for v in values}) > 1:
            shape = np.max([v.shape for v in values], 0)
            absent = {"action": -1, "card": NO_CARD}.get(name, 0)
            wide = np.full((len(values), *shape), absent, values[0].dtype)
            for row, v in zip(wide, values):
                row[tuple(slice(n) for n in v.shape)] = v
            fields.append(wide)
        else:
            fields.append(np.array(values))
    return {"tokens": Tokens(*fields), "column": np.array(column),
            **{k: np.array(v, np.float32) for k, v in (("before", before), ("credit", credit), ("copy", copy))}}  # fmt: skip


class Learner:
    def __init__(self, net, settings: Settings):
        self.net, self.settings, self.steps = net, settings, 0
        self.device = next(net.parameters()).device
        self.optimizer = torch.optim.AdamW(net.parameters(), settings.rate, weight_decay=settings.decay)

    def learn(self, data: dict) -> dict:
        s, n = self.settings, len(data["column"])
        put = lambda x: torch.from_numpy(x).to(self.device)  # noqa: E731
        tokens = Tokens(*map(put, widened(data["tokens"])))
        column, before, credit, copy = (put(data[k]) for k in ("column", "before", "credit", "copy"))
        size, rows, epochs = min(s.minibatch, n), [], 0
        for _ in range(s.epochs):
            order, first = torch.randperm(n, device=self.device), len(rows)
            for at in range(0, n - size + 1, size):
                part = order[at : at + size]
                out = self.net(Tokens(*(x[part] for x in tokens)))
                said = out.policy.gather(1, column[part, None])[:, 0]
                moved, own = said - before[part], (copy[part] == 0).float()
                ratio, g = moved.clamp(max=10).exp(), credit[part]
                policy = -(own * torch.minimum(ratio * g, ratio.clamp(1 - s.clip, 1 + s.clip) * g)).mean()
                imitation = -(copy[part] * said).mean()
                entropy = -(out.policy.exp() * out.policy.masked_fill(out.policy == -torch.inf, 0)).sum(1).mean()
                self.optimizer.zero_grad()
                (policy + s.imitate * imitation - s.entropy * entropy).backward()
                norm = torch.nn.utils.clip_grad_norm_(self.net.parameters(), s.norm)
                self.steps += 1
                for group in self.optimizer.param_groups:
                    group["lr"] = s.rate * min(1.0, self.steps / s.warmup)
                self.optimizer.step()
                with torch.no_grad():
                    kl = ((ratio - 1 - moved) * own).sum() / own.sum().clamp(min=1)
                    rows.append(torch.stack([policy, imitation, entropy, kl, norm]))
            epochs += 1
            if float(torch.stack(rows[first:])[:, 3].mean()) > s.drift:
                break
        if self.device.type == "mps":
            torch.mps.empty_cache()
        said = torch.stack(rows).float().cpu().numpy().mean(0).tolist()
        return {**dict(zip(("policy", "imitation", "entropy", "kl", "grad_norm"), said)), "epochs": epochs, "learned": n}
