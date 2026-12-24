"""Does the network read one card more or less? Trains it on positions whose answer is counted, once
for each way of giving a number of cards (``FORMS``), and measures what it learnt
(docs/design/selfplay-base.md, section 1). Needs PyTorch.

    uv run --locked --group learn python bench/counts.py --device mps

``level``: the chance that the other player's next turn can end the game while it leads, two piles
being empty. Each example shows one hidden hand, and the bit is whether that hand does it, so the
chance is what the network is left to learn; the test positions have it counted over all hands.
``change``: the same positions twice, one card apart, and how the said difference follows the true one.
``buy``: the decisions of ``choices.py endings``. The network is taught the counted chance to win of
each purchase as the value of the row after it, and takes the purchase it values most on positions it
never saw.
"""

from __future__ import annotations

import argparse
import itertools
import sys
import time
from collections.abc import Iterator
from math import comb, tau
from multiprocessing import Pool
from pathlib import Path

import numpy as np
import torch
from torch import nn

sys.path.insert(0, str(Path(__file__).parent))
import choices  # noqa: E402

import dominion  # noqa: E402
from dominion import FIRST_CARD, STOP, card_name, card_number, layout  # noqa: E402
from dominion._core import ACTIONS  # noqa: E402
from dominion.selfplay.net import SIZES, EntityTransformer, to_torch  # noqa: E402
from dominion.selfplay.tokens import CARD_NUMBERS, FACTS, Tokens, tokenize  # noqa: E402

BATCH = 1024
HAND = choices.HAND
"""The kinds of the other player's hand that differ in what a turn can take; ``dead`` is all others."""


# The ways of giving a number of cards


FORMS = ("tenth", "units", "marks", "table", "waves")
"""Each the same for every zone and card. ``tenth``, the network's own: the number over 10. ``units``:
the number itself. The others add to ``tenth`` one weight a column, width and feature: ``marks`` "at
least k" for k to ``CAP``, ``table`` a vector for each number to ``CAP``, ``waves`` a sine and a cosine
of each of ``PERIODS``."""
CAP = 12
PERIODS = (3, 6, 12, 24, 48, 96)
COUNT_COLUMNS = tuple(
    i for i, n in enumerate(CARD_NUMBERS)
    if not (n == "asks" or n in FACTS or n.endswith("_discard_top") or n.startswith(("me_deck_", "other_deck_")))
)
"""The columns of ``Tokens.card_numbers`` that count cards in tens. The others mark positions, or are
the facts, which are given as they are."""


def count_features(n: torch.Tensor, form: str) -> torch.Tensor:
    """``(..., 12)`` of numbers of cards ``n``, all 0 for none."""
    k = torch.arange(1, CAP + 1, device=n.device)
    if form == "marks":
        return (n[..., None] >= k).float()
    if form == "table":
        return (n.clamp(max=CAP)[..., None] == k).float()
    angle = n[..., None] * (tau / torch.tensor(PERIODS, device=n.device))
    return torch.cat([angle.sin(), angle.cos() - 1], -1)


class Counts(nn.Module):
    """The numbers of the card rows given by ``form``, in the place of the network's ``card_numbers``."""

    def __init__(self, form: str, linear: nn.Linear):
        super().__init__()
        self.form, self.linear = form, linear
        if form != "units":
            self.of_count = nn.Linear(len(COUNT_COLUMNS) * CAP, linear.out_features, bias=False)

    def forward(self, numbers: torch.Tensor) -> torch.Tensor:
        columns = torch.tensor(COUNT_COLUMNS, device=numbers.device)
        if self.form == "units":
            scale = torch.ones(numbers.shape[-1], device=numbers.device)
            scale[columns] = 10
            return self.linear(numbers * scale)
        n = (numbers[..., columns] * 10).round()
        return self.linear(numbers) + self.of_count(count_features(n, self.form).flatten(-2))


def network(size: str, form: str, device: str) -> EntityTransformer:
    """The network of ``size`` given numbers of cards by ``form``."""
    net = EntityTransformer(SIZES[size])
    if form != "tenth":
        net.card_numbers = Counts(form, net.card_numbers)
    return net.to(device)


# The positions of level and change


def template() -> np.ndarray:
    """One row of a game of ``choices.ENDINGS`` whose counts the positions overwrite."""
    env = dominion.VecEnv(1, 1, kingdom=choices.ENDINGS)
    return env.reset().obs[0].copy()


TEMPLATE = template()
NUMBERS = layout.get(TEMPLATE, "card")[: int(layout.get(TEMPLATE, "kinds"))].astype(int)
NAMES = [card_name(c) for c in NUMBERS]
K = len(NAMES)
SLOT = {n: i for i, n in enumerate(NAMES)}
UNPLAYED = {"Bandit": 5, "Chapel": 2, "Militia": 4, "Mine": 5, "Moneylender": 4}
"""The cards of ``choices.ENDINGS`` that ``choices`` leaves out, with their costs: the other player owns
none, and their piles are bought from like any other."""
COST = np.array([{**choices.COST, **UNPLAYED, "Curse": 0}[n] for n in NAMES])
ZONE = {z: i for i, z in enumerate(layout.ZONES)}
KIND = np.array([HAND.index(n) if n in HAND else 0 for n in NAMES])
"""The column of ``HAND`` of each card slot."""
COSTS = 9


def reach() -> tuple[np.ndarray, np.ndarray]:
    """Every hand of 5 by ``HAND``, and for each and each cost the most cards of one pile of that cost
    that one turn with it can empty."""
    hands = np.array([h for h in itertools.product(range(6), repeat=len(HAND)) if sum(h) == 5])
    most = np.zeros((len(hands), COSTS), int)
    for i, h in enumerate(hands):
        for t in choices.takes(tuple(int(x) for x in h)):
            for cost in range(COSTS):
                bought = min(t.buys, t.coins // cost) if cost else t.buys
                most[i, cost] = max(most[i, cost], bought + (t.gains if cost <= 4 else 0))
    return hands, most


HANDS, MOST = reach()
CHOOSE = np.array([[comb(n, k) for k in range(6)] for n in range(512)], np.float64)


class Positions:
    """``n`` positions after the deciding player's turn, the other player to move: the supply, both
    players' cards by slot, and two piles empty."""

    def __init__(self, rng: np.random.Generator, n: int):
        r = np.arange(n)
        supply = rng.integers(1, 13, (n, K))
        for name, low, high in (("Copper", 14, 61), ("Silver", 8, 41), ("Gold", 3, 31), ("Curse", 1, 11), ("Province", 1, 9)):
            supply[:, SLOT[name]] = rng.integers(low, high, n)
        key = rng.random((n, K))
        key[:, SLOT["Province"]] = 2
        key[:, SLOT["Copper"]] = key[:, SLOT["Silver"]] = key[:, SLOT["Gold"]] = 2
        order = key.argsort(1)
        supply[r, order[:, 0]] = supply[r, order[:, 1]] = 0
        self.low = order[:, 2]
        near = rng.random(n) < 0.7
        supply[r[near], self.low[near]] = rng.integers(1, 6, int(near.sum()))
        self.supply = supply
        self.mine, self.theirs = self._deck(rng, n), self._deck(rng, n, without=UNPLAYED)

    @staticmethod
    def _deck(rng: np.random.Generator, n: int, without: dict[str, int] | None = None) -> np.ndarray:
        mean = rng.gamma(0.6, 1.8, (n, K)) * rng.choice([0.5, 1.0, 2.0], (n, 1), p=[0.3, 0.55, 0.15])
        d = rng.poisson(mean)
        d[:, SLOT["Copper"]] += rng.integers(0, 8, n)
        d[:, SLOT["Estate"]] += rng.integers(0, 4, n)
        d[:, [SLOT[name] for name in without or ()]] = 0
        d[:, SLOT["Copper"]] += np.maximum(0, 6 - d.sum(1))
        return d

    def points(self, cards: np.ndarray) -> np.ndarray:
        fixed = np.array([choices.POINTS.get(n, 0) for n in NAMES])
        return cards @ fixed + cards[:, SLOT["Gardens"]] * (cards.sum(1) // 10)

    def ahead(self) -> np.ndarray:
        return self.points(self.theirs) > self.points(self.mine)

    def hidden(self) -> np.ndarray:
        """``(n, len(HAND))`` of the other player's cards."""
        return np.stack([self.theirs[:, KIND == j].sum(1) for j in range(len(HAND))], 1)

    def most(self) -> np.ndarray:
        """``(n, COSTS)`` the fewest cards of a pile of each cost that is not empty."""
        out = np.full((len(self.supply), COSTS), 999)
        for cost in range(COSTS):
            piles = np.where(self.supply > 0, self.supply, 999)[:, COST == cost]
            if piles.shape[1]:
                out[:, cost] = piles.min(1)
        return out

    def chance(self) -> np.ndarray:
        """The counted chance, over all hands."""
        pool, fewest, out = self.hidden(), self.most(), np.zeros(len(self.supply))
        for at in range(0, len(out), 512):
            part = slice(at, at + 512)
            ways = CHOOSE[pool[part][:, None, :], HANDS[None]].prod(2)  # (m, hands)
            can = (fewest[part][:, None, :] <= MOST[None]).any(2)
            out[part] = (ways * can).sum(1) / ways.sum(1)
        return out * self.ahead()

    def draw(self, rng: np.random.Generator) -> np.ndarray:
        """One hidden hand each, and whether it ends the game while leading."""
        pool = self.hidden()
        n = len(pool)
        hand = np.zeros_like(pool)
        for _ in range(5):
            at = (rng.random(n) * pool.sum(1)).astype(int)
            kind = (pool.cumsum(1) <= at[:, None]).sum(1)
            pool[np.arange(n), kind] -= 1
            hand[np.arange(n), kind] += 1
        place = 6 ** np.arange(len(HAND))[::-1]
        index = np.searchsorted(HANDS @ place, hand @ place)
        return (self.most() <= MOST[index]).any(1) & self.ahead()

    def tokens(self) -> Tokens:
        n = len(self.supply)
        obs = np.tile(TEMPLATE, (n, 1))
        known = layout.get(obs, "known")
        known[:] = 0
        size = layout.get(obs, "size")
        size[:] = 0
        unknown = layout.get(obs, "unknown")
        unknown[:] = 0
        unknown[:, :K] = self.theirs
        total = self.theirs.sum(1)
        for zone, cards in (("supply", self.supply), ("discard0", self.mine)):
            known[:, ZONE[zone], :K] = cards
            size[:, ZONE[zone]] = cards.sum(1)
        size[:, ZONE["hand1"]] = np.minimum(total, 5)
        size[:, ZONE["deck1"]] = total - np.minimum(total, 5)
        for field, value in (("turn_buys", 0), ("turn_actions", 0), ("turn_coins", 0), ("turn_bought", 1),
                             ("turn_number", 29), ("phase", layout.PHASES.index("buy"))):  # fmt: skip
            obs[:, layout.FIELDS[field].offset] = value
        for field in ("deck_position", "discard_top"):
            f = layout.FIELDS[field]
            obs[:, f.offset : f.offset + f.length] = -1
        mask = np.zeros((n, ACTIONS), bool)
        mask[:, STOP] = True
        return tokenize(obs, mask)

    def changed(self, what: str) -> "Positions":
        """A copy one card apart: ``pile N`` or ``Provinces N``, or a Gold for a Copper of the other player."""
        out = object.__new__(Positions)
        out.low, out.supply, out.mine, out.theirs = self.low, self.supply.copy(), self.mine, self.theirs.copy()
        r = np.arange(len(self.low))
        if what.startswith("pile"):
            out.supply[r, self.low] = int(what.split()[1])
        elif what.startswith("Provinces"):
            out.supply[:, SLOT["Province"]] = int(what.split()[1])
        else:
            move = out.theirs[:, SLOT["Copper"]] > 0
            out.theirs[move, SLOT["Copper"]] -= 1
            out.theirs[move, SLOT["Gold"]] += 1
        return out


PAIRS = ("pile 3 2", "pile 2 1", "Provinces 2 1", "a Gold for a Copper")


def pairs(rng: np.random.Generator, n: int) -> dict[str, tuple[Tokens, Tokens, np.ndarray]]:
    """For each of ``PAIRS``: the two sides and the true change of the chance."""
    p = Positions(rng, 6 * n)
    keep = np.flatnonzero(p.ahead())[:n]
    for name in ("low", "supply", "mine", "theirs"):
        setattr(p, name, getattr(p, name)[keep])
    out = {}
    for what in PAIRS:
        if what == "a Gold for a Copper":
            a, b = p, p.changed(what)
        else:
            kind, high, low = what.split()
            a, b = p.changed(f"{kind} {high}"), p.changed(f"{kind} {low}")
        out[what] = (a.tokens(), b.tokens(), b.chance() - a.chance())
    return out


def take(tokens: Tokens, rows) -> Tokens:
    return Tokens(*(x[rows] for x in tokens))


def said(net: nn.Module, tokens: Tokens, device: str) -> np.ndarray:
    out = []
    with torch.no_grad():
        for at in range(0, len(tokens.card), BATCH):
            out.append(torch.sigmoid(net(to_torch(take(tokens, slice(at, at + BATCH)), device)).win).cpu().numpy())
    return np.concatenate(out)


def learn(net: nn.Module, batches: Iterator[tuple[Tokens, np.ndarray]], steps: int, device: str) -> None:
    """Cross-entropy of the chance to win with each batch's targets, as way A's critic learns."""
    optimizer = torch.optim.AdamW(net.parameters(), 1e-3, weight_decay=0.01)
    schedule = torch.optim.lr_scheduler.OneCycleLR(optimizer, 1e-3, total_steps=steps, pct_start=0.05)
    for tokens, target in itertools.islice(batches, steps):
        win = net(to_torch(tokens, device)).win
        loss = nn.functional.binary_cross_entropy_with_logits(win, torch.from_numpy(target.astype(np.float32)).to(device))
        optimizer.zero_grad()
        loss.backward()
        optimizer.step()
        schedule.step()


def examples(seed: int) -> Iterator[tuple[Tokens, np.ndarray]]:
    rng = np.random.default_rng([seed, 2])
    while True:
        p = Positions(rng, 16 * BATCH)
        tokens, bits = p.tokens(), p.draw(rng)
        for at in range(0, 16 * BATCH, BATCH):
            yield take(tokens, slice(at, at + BATCH)), bits[at : at + BATCH]


# The decisions of choices.py


def _count(found: choices.Found) -> tuple[np.ndarray, dict[int, float]]:
    p = choices.read(found.row)
    win = choices.purchase(p).win
    return found.row, {choices._number(c): v for c, v in win.items()}


def counted(path: Path, many: int, seed: int, jobs: int) -> tuple[np.ndarray, list[dict[int, float]]]:
    """``many`` rows of ``choices.ending_positions`` with the counted chance of each purchase, kept in
    ``path``. They follow from ``many`` and ``seed`` alone."""
    if not path.exists():
        rows, wins = [], []
        with Pool(jobs) as pool:
            for block in itertools.count():
                found = [f for f, _ in choices.ending_positions(768, seed + block)][: many - len(rows)]
                for row, win in pool.map(_count, found):
                    rows.append(row)
                    wins.append(win)
                if len(rows) == many:
                    break
        actions = np.full((many, max(map(len, wins))), -1)
        values = np.zeros(actions.shape)
        for i, win in enumerate(wins):
            actions[i, : len(win)], values[i, : len(win)] = list(win), list(win.values())
        path.parent.mkdir(parents=True, exist_ok=True)
        np.savez_compressed(path, row=np.stack(rows), action=actions, win=values)
    kept = np.load(path)
    wins = [{int(a): float(v) for a, v in zip(*x) if a >= 0} for x in zip(kept["action"], kept["win"])]
    return kept["row"], wins


def after(rows: np.ndarray, wins: list[dict[int, float]]) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """The row after each counted purchase (the card to the discard pile, the Buy gone), with the
    position it is of and its counted chance."""
    of = np.repeat(np.arange(len(rows)), [len(w) for w in wins])
    bought = [a for w in wins for a in w]
    value = np.array([v for w in wins for v in w.values()])
    out = rows[of].copy()
    known, size = layout.get(out, "known"), layout.get(out, "size")
    cards, me = layout.get(out, "card"), layout.get(out, "viewer").astype(int)
    for i, action in enumerate(bought):
        if action == STOP:
            continue
        slot = int(np.flatnonzero(cards[i] == action - FIRST_CARD)[0])
        for zone, by in (("supply", -1), (f"discard{me[i]}", 1)):
            known[i, ZONE[zone], slot] += by
            size[i, ZONE[zone]] += by
        out[i, layout.FIELDS["turn_coins"].offset] -= choices.COST[card_name(action - FIRST_CARD)]
    out[:, layout.FIELDS["turn_buys"].offset] = 0
    out[:, layout.FIELDS["turn_bought"].offset] = 1
    return out, of, value


def stop_only(rows: np.ndarray) -> Tokens:
    mask = np.zeros((len(rows), ACTIONS), bool)
    mask[:, STOP] = True
    return tokenize(rows, mask)


def most_points(row: np.ndarray, win: dict[int, float]) -> int:
    """The counted purchase that adds the most points at once."""
    owned = choices.read(row).owned

    def points(action: int) -> int:
        return choices.points(owned + choices.Counter([] if action == STOP else [card_name(action - FIRST_CARD)]))

    return max(win, key=points)


def after_tokens(rows: np.ndarray, wins: list[dict[int, float]]) -> tuple[Tokens, np.ndarray, np.ndarray]:
    """``after`` as tokens, some positions at a time: the rows themselves would not fit in memory."""
    parts, of, value = [], [], []
    for at in range(0, len(rows), 2048):
        out, position, chance = after(rows[at : at + 2048], wins[at : at + 2048])
        parts.append(stop_only(out))
        of.append(position + at)
        value.append(chance)
    return Tokens(*(np.concatenate(x) for x in zip(*parts))), np.concatenate(of), np.concatenate(value)


def buy_test(rows: np.ndarray, wins: list[dict[int, float]]) -> tuple[Tokens, np.ndarray, dict[str, list[int]]]:
    """The test rows after each purchase, and two sets of positions: ``clear``, where the best purchase is
    0.05 better than the next, and ``hard``, where taking the most points at once gives 0.05 away."""
    tokens, of, _ = after_tokens(rows, wins)
    second = [sorted(w.values())[-2:] if len(w) > 1 else [0, 0] for w in wins]
    sets = {
        "clear": [i for i, (b, a) in enumerate(second) if a - b >= 0.05],
        "hard": [i for i, w in enumerate(wins) if max(w.values()) - w[most_points(rows[i], w)] >= 0.05],
    }
    return tokens, of, sets


def buy_score(value: np.ndarray, of: np.ndarray, wins: list[dict[int, float]], which: list[int]) -> tuple[float, float]:
    """Over the positions ``which``: how often the purchase valued most is a best one, and the counted
    chance to win it gives away."""
    lost = []
    start = np.searchsorted(of, np.arange(len(wins) + 1))
    for i in which:
        w = list(wins[i].values())
        lost.append(max(w) - w[int(value[start[i] : start[i + 1]].argmax())])
    lost = np.array(lost)
    return float((lost < 1e-9).mean()), float(lost.mean())


def decisions(tokens: Tokens, value: np.ndarray, seed: int) -> Iterator[tuple[Tokens, np.ndarray]]:
    rng = np.random.default_rng([seed, 3])
    while True:
        order = rng.permutation(len(value))
        for at in range(0, len(order) - BATCH + 1, BATCH):
            yield take(tokens, order[at : at + BATCH]), value[order[at : at + BATCH]]


def speed(forms: list[str], size: str, device: str, rounds: int = 40) -> None:
    """Rows a second of answering and of one step of learning, in batches of ``BATCH`` rows of real
    games; the forms take turns, and the median of their rounds is printed."""
    env = dominion.VecEnv(BATCH, 5, kingdom=choices.ENDINGS)
    batch, play = env.reset(), dominion.policies.Uniform(5)
    for _ in range(40):
        batch = env.step(play(batch.obs, batch.mask))
    tokens = to_torch(tokenize(batch.obs, batch.mask), device)
    target = torch.full((BATCH,), 0.5, device=device)
    nets = {f: network(size, f, device) for f in forms}
    optimizers = {f: torch.optim.AdamW(n.parameters(), 1e-4) for f, n in nets.items()}
    times = {(f, part): [] for f in forms for part in ("answer", "learn")}

    def wait() -> None:
        torch.zeros(1, device=device).cpu()

    for _ in range(rounds):
        for form, net in nets.items():
            wait()
            begin = time.perf_counter()
            with torch.no_grad():
                net(tokens).win.cpu()
            times[form, "answer"].append(time.perf_counter() - begin)
            begin = time.perf_counter()
            optimizers[form].zero_grad()
            nn.functional.binary_cross_entropy_with_logits(net(tokens).win, target).backward()
            optimizers[form].step()
            wait()
            times[form, "learn"].append(time.perf_counter() - begin)
    for form, net in nets.items():
        answer, step = (BATCH / np.median(times[form, part][5:]) for part in ("answer", "learn"))
        weights = sum(x.numel() for x in net.parameters())
        print(f"speed {form} {size}: weights {weights}, answers {answer:.0f} rows/s, learns {step:.0f} rows/s")


def main() -> None:
    p = argparse.ArgumentParser(description="How each way of giving a number of cards learns counted positions.")
    p.add_argument("--forms", nargs="+", choices=FORMS, default=list(FORMS))
    p.add_argument("--parts", nargs="+", choices=("count", "level", "buy", "speed"), default=["level", "buy", "speed"],
                   help="count only counts the positions of buy and keeps them")  # fmt: skip
    p.add_argument("--size", choices=SIZES, default="xs")
    p.add_argument("--seeds", type=int, nargs="+", default=[1])
    p.add_argument("--examples", type=float, default=1e6, help="of the level")
    p.add_argument("--buy-examples", type=float, default=1e6, help="rows after a purchase, drawn again and again")
    p.add_argument("--positions", type=int, default=60_000, help="counted to learn purchases from, a fifth of it to test")
    p.add_argument("--jobs", type=int, default=2)
    p.add_argument("--counted", type=Path, default=Path("target/counted"), help="where the counted positions are kept")
    p.add_argument("--device", default="cpu")
    args = p.parse_args()

    if "speed" in args.parts:
        speed(args.forms, args.size, args.device)
        args.parts.remove("speed")
    if "level" in args.parts:
        rng = np.random.default_rng(1)
        test = Positions(rng, 4000)
        truth, shown = test.chance(), test.tokens()
        apart = pairs(np.random.default_rng(4), 4000)
        print(f"level: truth mean {truth.mean():.3f} sd {truth.std():.3f}; true mean change "
              + ", ".join(f"{n} {d.mean():+.3f} (over 0.1 in {(np.abs(d) > 0.1).sum()})" for n, (_, _, d) in apart.items()))  # fmt: skip
    if "buy" in args.parts or "count" in args.parts:
        train = counted(args.counted / f"train-{args.positions}.npz", args.positions, 1000, args.jobs)
        held = counted(args.counted / f"test-{args.positions // 5}.npz", args.positions // 5, 1, args.jobs)
        taught, _, value = after_tokens(*train)
        judged = buy_test(*held)
        print(f"buy: taught {len(train[0])} positions ({len(value)} purchases), tested {len(held[0])}, "
              + ", ".join(f"{name} {len(s)}" for name, s in judged[2].items()))  # fmt: skip
        if "count" in args.parts:
            return

    for form, seed in itertools.product(args.forms, args.seeds):
        for part in args.parts:
            torch.manual_seed(seed)
            net = network(args.size, form, args.device)
            begin = time.perf_counter()
            if part == "level":
                learn(net, examples(seed), int(args.examples) // BATCH, args.device)
                now = said(net, shown, args.device)
                line = f"rmse {np.sqrt(((now - truth) ** 2).mean()):.4f} corr {np.corrcoef(now, truth)[0, 1]:.3f}"
                for name, (a, b, true) in apart.items():
                    d = said(net, b, args.device) - said(net, a, args.device)
                    big = np.abs(true) > 0.1
                    line += (f" | {name}: corr {np.corrcoef(d, true)[0, 1]:.2f} error {np.abs(d - true).mean():.4f}"
                             f" said {d[big].mean() / true[big].mean():.2f}")  # fmt: skip
            else:
                learn(net, decisions(taught, value, seed), int(args.buy_examples) // BATCH, args.device)
                shown_, of, sets = judged
                value_ = said(net, shown_, args.device)
                line = " | ".join(
                    "{}: right {:.3f} gives away {:.4f}".format(name, *buy_score(value_, of, held[1], s)) for name, s in sets.items()
                )
            weights = sum(x.numel() for x in net.parameters())
            print(f"{part} {form} {args.size} seed {seed}: {line} | weights {weights}, {time.perf_counter() - begin:.0f} s", flush=True)


if __name__ == "__main__":
    main()
