"""Can the network hold the synergy of two cards? (docs/design/selfplay-base.md, section 7.) Fixed rules that play
chains are the only teacher, and only of this exam: no run of self-play learns from them. Needs PyTorch.

    uv run --group learn python bench/synergy.py stream DIR --chunks 0 122     decisions of games between the rules
    uv run --group learn python bench/synergy.py stream DIR --chunks 0 1 --kind judge   the same on kingdoms never taught
    uv run --group learn python bench/synergy.py truth DIR/truth.npz --games 4000
    uv run --group learn python bench/synergy.py teach DIR OUT --arms xs xs-sum --seed 1 --decisions 8e6 --device mps
    uv run --group learn python bench/synergy.py ask DIR/truth.npz WEIGHTS... --device mps

The synergy of cards A and B is value(2 A + 2 B) - value(2 A) - value(2 B) + value(neither), each added to the
same ``BASE_DECK``, against the same ``RIVAL_DECK``. The value is the chance to win, or the coins of the next turn.
``HELD`` pairs are in no kingdom that is taught, so a network has never seen their two cards in one game.
"""

from __future__ import annotations

import argparse
import itertools
import json
import time
from pathlib import Path

import numpy as np
import torch
from torch import nn

from dominion import FIRST_CARD, Game, VecEnv, layout
from dominion.bots import GREENING, FixedBot, OwnAtMost, Rule
from dominion.selfplay.collect import Answer, Start
from dominion.selfplay.kingdoms import Split, split
from dominion.selfplay.loop import Collector
from dominion.selfplay.net import SIZES, EntityTransformer, to_torch
from dominion.selfplay.tokens import NO_CARD, Tokens, tokenize

ORDER = (
    "Village", "Market", "Merchant", "Poacher", "Sentry", "Cellar", "Harbinger", "Vassal", "Throne Room", "Council Room",
    "Smithy", "Library", "Witch", "Moat", "Bandit", "Artisan", "Mine", "Remodel", "Workshop", "Bureaucrat", "Chapel",
)  # fmt: skip
"""The order in which the rules play: what gives an Action back first, then what draws."""
_PARTS = tuple(Rule(c, OwnAtMost(c, 2)) for c in ("Council Room", "Library", "Smithy", "Market", "Village"))
RULES = (FixedBot(GREENING, ORDER, False), FixedBot((*GREENING[:4], *_PARTS, GREENING[4]), ORDER, False))
"""Two ways to buy, money alone and the parts of a chain, that play their cards alike. Each seat of a game draws one."""

ASKED = (
    "Village", "Throne Room", "Market", "Merchant", "Cellar", "Smithy", "Council Room", "Library", "Witch", "Moat", "Silver", "Gold",
)  # fmt: skip
PAIRS = tuple(itertools.combinations(ASKED, 2))
HELD = frozenset({
    ("Village", "Smithy"), ("Village", "Library"), ("Throne Room", "Council Room"), ("Throne Room", "Witch"),
    ("Market", "Moat"), ("Merchant", "Smithy"), ("Cellar", "Library"), ("Smithy", "Witch"),
})  # fmt: skip
BASE_DECK = {"Copper": 4, "Estate": 1, "Silver": 2, "Gold": 1}
RIVAL_DECK = {"Copper": 4, "Estate": 1, "Silver": 3, "Gold": 2}
KINGDOMS, DEALS = 4, 32
"""Kingdoms a pair is asked on, and hands a deck is asked with on each."""
TURN = 9

ARMS = {
    **{s: (s, {}) for s in ("xxs", "xs", "s", "m")},
    "xs-sum": ("xs", {"plain": True}),
    "xs-1head": ("xs", {"heads": 1}),
    "xs-8heads": ("xs", {"heads": 8}),
    "xs-keys": ("xs", {"keys": 2}),
}
"""Size, and what is unlike the network of the product. With ``:win`` after its name an arm is taught by the
result of the game alone; else by the rules' plays and the coins of the turn too."""
CHUNK = 65_536


class Block(nn.Module):
    """``net.Block`` with other ``heads``, ``keys`` times as wide queries and keys, or (``plain``) every row given
    the same mean of all rows in place of attention."""

    def __init__(self, width: int, heads: int = 4, keys: int = 1, plain: bool = False):
        super().__init__()
        self.heads, self.plain, self.split = heads, plain, [keys * width, keys * width, width]
        self.norm = nn.LayerNorm(width)
        self.project = nn.Linear(width, width if plain else sum(self.split))
        self.out = nn.Linear(width, width)
        self.feed = nn.Sequential(nn.LayerNorm(width), nn.Linear(width, 4 * width), nn.GELU(), nn.Linear(4 * width, width))

    def forward(self, x: torch.Tensor, seen: torch.Tensor) -> torch.Tensor:
        y = self.project(self.norm(x))
        if self.plain:
            mixed = ((y * seen[..., None]).sum(1, keepdim=True) / seen.sum(1)[:, None, None]).expand_as(x)
        else:
            q, k, v = (z.unflatten(-1, (self.heads, -1)).transpose(1, 2) for z in y.split(self.split, -1))
            mixed = nn.functional.scaled_dot_product_attention(q, k, v, attn_mask=seen[:, None, None]).transpose(1, 2).flatten(2)
        x = x + self.out(mixed)
        return x + self.feed(x)


def network(arm: str, seed: int) -> EntityTransformer:
    size, other = ARMS[arm.split(":")[0]]
    torch.manual_seed(seed)
    net = EntityTransformer(SIZES[size])
    if other:
        net.blocks = nn.ModuleList(Block(SIZES[size].width, **other) for _ in range(SIZES[size].layers))
    net.coins = nn.Linear(SIZES[size].width, 1)
    # The scene row past the last norm, which the network reads its chance to win from.
    net.norm.register_forward_hook(lambda module, given, out: setattr(net, "scene", out[:, 0]))
    return net


def holds(kingdom: tuple[str, ...], pair: tuple[str, str]) -> bool:
    return set(pair) <= {*kingdom, "Silver", "Gold"}


def drawn_kingdom(rng: np.random.Generator, pair: tuple[str, str] | None = None) -> tuple[str, ...]:
    """A training kingdom without a held pair, or one that holds ``pair`` and no other held pair."""
    s = split()
    while True:
        k = s.draw(rng)
        if (pair is None or holds(k, pair)) and not any(holds(k, h) for h in HELD if h != pair):
            return k


def thrown(decks: tuple[dict[str, int], dict[str, int]]) -> list[tuple[str, int]]:
    return [(c, m) for c, n in (("Copper", 14), ("Estate", 6)) if (m := n - sum(d.get(c, 0) for d in decks)) > 0]


def later(rng: np.random.Generator, kingdom: tuple[str, ...], turn: int, decks: tuple[dict[str, int], dict[str, int]]) -> Game:
    lists = tuple([(c, n) for c, n in d.items() if n] for d in decks)
    return Game.later(list(kingdom), int(rng.integers(2**62)), turn, lists, thrown(decks), 200)


_TAUGHT = [p for p in PAIRS if p not in HELD]
KINDS = {"chunk": 10_000, "judge": 20_000, "rich": 30_000}
"""Of taught games, and the seed of their first chunk. ``judge`` is on the kingdoms kept out of training. In
``rich`` ones each deck holds, on a lean base, two or three copies of up to three of the ``ASKED`` cards, as a rule
those of one of the ``PAIRS`` that is not held."""


class Taught:
    """Games between decks thinned alike by a random amount, to which each player added cards of the kingdom."""

    def __init__(self, seed: int, kind: str):
        self.rng, self.judge, self.rich = np.random.default_rng([seed, 77]), kind == "judge", kind == "rich"

    def next(self) -> Start:
        rng = self.rng
        kingdom, pair = split().new_sets[rng.integers(100)] if self.judge else (), None
        if self.rich:
            pair = _TAUGHT[rng.integers(len(_TAUGHT))]
        kingdom = kingdom or drawn_kingdom(rng, pair)
        low, high = ((2, 0, 1, 0), (7, 3, 4, 3)) if self.rich else ((1, 0, 0, 0), (8, 4, 5, 3))
        base = dict(zip(("Copper", "Estate", "Silver", "Gold"), rng.integers(low, high).tolist()))
        liked = [c for c in ASKED if c in (*kingdom, "Silver", "Gold")]
        decks = []
        for seat in rng.permutation(2).tolist():
            deck = dict(base)
            if self.rich:
                two = pair if seat else rng.choice(liked, 2, replace=False).tolist()
                kinds = {c for c in two if rng.random() < 0.8} | {c for c in rng.choice(liked, 1).tolist() if rng.random() < 0.25}
                for c in sorted(kinds):
                    deck[c] = deck.get(c, 0) + int(rng.integers(2, 4))
            else:
                for c in rng.choice(kingdom, int(rng.integers(5)), replace=False).tolist():
                    deck[c] = int(rng.integers(1, 4))
            for c in ("Silver", "Gold"):
                deck[c] += int(rng.integers(3)) * int(rng.integers(2))
            decks.append(deck)
        return Start(kingdom, "drawn", later(rng, kingdom, int(rng.integers(3, 16)), tuple(decks)))

    def ended(self, start: Start, result: object) -> None:
        pass


class Ruled:
    """The rules as the player of a ``Collector``; a seat of a game keeps its way to buy."""

    def __init__(self, collector: Collector):
        self.collector = collector

    def answer(self, tokens: Tokens, rows: np.ndarray, roots: object) -> Answer:
        c = self.collector
        obs, mask = c._batch.obs[rows], c._batch.mask[rows]
        game = np.array([c._games[i][0] for i in rows.tolist()], np.uint64)
        who = ((2 * game + layout.get(obs, "viewer").astype(np.uint64)) * np.uint64(0x9E3779B97F4A7C15) >> np.uint64(40)) & np.uint64(1)
        same = tokens.action == played_by(who.astype(np.int64), obs, mask)[:, None]
        return Answer(same.argmax(1), same.astype(np.float32), np.zeros(len(rows), np.float32))


def played_by(who: np.ndarray, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
    act = np.zeros(len(obs), np.int64)
    for i, rule in enumerate(RULES):
        rows = np.flatnonzero(who == i)
        if len(rows):
            act[rows] = rule(obs[rows], mask[rows])
    return act


_BUY = layout.PHASES.index("buy")


def coins_of_turns(d: object) -> np.ndarray:
    """For the first decision of each seat's own turn, the tens of coins it had when it could first buy; else nan."""
    t = d.tokens
    mine = t.scene_numbers[:, 5] == 1
    turn = np.stack([d.game, d.seat, np.rint(t.scene_numbers[:, 0] * 10).astype(np.int64)], 1)
    out = np.full(len(mine), np.nan, np.float32)
    own = np.flatnonzero(mine)
    first = own[np.append(True, (turn[own][1:] != turn[own][:-1]).any(1))]
    buys = own[(t.phase[own] == _BUY) & (t.scene_numbers[own, 4] == 0)]
    at = np.searchsorted(first, buys, "right") - 1
    paid, index = np.unique(at, return_index=True)
    out[first[paid]] = t.scene_numbers[buys[index], 3]
    return out


def stream(out: Path, first: int, last: int, kind: str) -> None:
    """Chunks ``first`` to ``last`` of about ``CHUNK`` decisions, whole games only. The games of one call go on
    from chunk to chunk; its first chunk has too many short ones, fewer the fewer games are side by side."""
    out.mkdir(parents=True, exist_ok=True)
    seed = KINDS[kind] + first
    c = Collector(128 if kind == "judge" else 512, seed, starts=Taught(seed, kind), kingdoms=Split(split().train, (), ()))
    for i in range(first, last):
        path = out / f"{kind}-{i}.npz"
        began = time.time()
        d = c.collect(Ruled(c), CHUNK)
        t = d.tokens._replace(card_numbers=d.tokens.card_numbers.astype(np.float16), scene_numbers=d.tokens.scene_numbers.astype(np.float16))
        with path.with_suffix(".new").open("wb") as f:
            np.savez_compressed(f, column=d.column, result=d.result, game=d.game, seat=d.seat, coins=coins_of_turns(d), **t._asdict())
        path.with_suffix(".new").rename(path)
        print(path.name, len(d.column), "decisions", len(c.played), "games", round(time.time() - began, 1), "s", flush=True)


def load(path: Path) -> tuple[Tokens, dict[str, np.ndarray]]:
    with np.load(path) as f:
        a = {k: f[k] for k in f.files}
    for k in ("card_numbers", "scene_numbers"):
        a[k] = a[k].astype(np.float32)
    return Tokens(*(a.pop(k) for k in Tokens._fields)), a


def asked_games(pair: tuple[str, str], each: int, seed: int) -> tuple[list[Game], np.ndarray, np.ndarray]:
    """``each`` games of every deck on every kingdom of ``pair``: the games, whose deck (neither, A, B, both), and
    the kingdom. The asked deck is on move, in seat 0 of half of the games."""
    rng = np.random.default_rng([5, PAIRS.index(pair)])
    kingdoms = [drawn_kingdom(rng, pair) for _ in range(KINGDOMS)]
    rng = np.random.default_rng([6, PAIRS.index(pair), seed])
    games, decks, where = [], [], []
    for w, k in enumerate(kingdoms):
        for deck in range(4):
            mine = dict(BASE_DECK)
            for bit, c in enumerate(pair):
                mine[c] = mine.get(c, 0) + 2 * (deck >> bit & 1)
            for j in range(each):
                seat = j % 2
                games.append(later(rng, k, TURN + seat, (mine, RIVAL_DECK) if seat == 0 else (RIVAL_DECK, mine)))
                decks.append(deck)
                where.append(w)
    return games, np.array(decks), np.array(where)


def play_out(games: list[Game], seed: int, answer: object) -> tuple[np.ndarray, np.ndarray]:
    """The share of the win of the player on move, and the coins of its first turn, by game, when
    ``answer(who, obs, mask)`` plays both seats; ``who`` is the way to buy drawn for the row's seat."""
    n, rng = len(games), np.random.default_rng([7, seed])
    env = VecEnv(n, 5, kingdom=split().train[:10], turn_limit=200)
    b = env.reset()
    env.place(np.arange(n), games, rng.integers(2**62, size=n), b)
    mine, ways = b.seat.astype(np.intp).copy(), rng.integers(2, size=(n, 2))
    turn = layout.get(b.obs, "turn_number").copy()
    won, coins, open_ = np.full(n, np.nan), np.full(n, np.nan), np.ones(n, bool)
    while open_.any():
        rows = np.flatnonzero(open_)
        obs, mask = b.obs[rows], b.mask[rows]
        buys = np.isnan(coins[rows]) & (layout.get(obs, "asker_kind") == 0) & (layout.get(obs, "asker") == _BUY) & (layout.get(obs, "turn_number") == turn[rows])
        coins[rows[buys]] = layout.get(obs, "turn_coins")[buys]
        act = b.mask.argmax(1)
        act[rows] = answer(ways[rows, b.seat[rows].astype(np.intp)], obs, mask)
        b = env.step(act)
        done = b.done & open_
        won[done] = (b.outcome[np.arange(n), mine][done] + 1) / 2
        open_ &= ~done
    return won, coins


def table(won: np.ndarray, coins: np.ndarray, decks: np.ndarray) -> np.ndarray:
    """``(4, 2, 2)``: by deck, of the chance to win and the coins, the mean and its standard error."""
    return np.array([[(x[decks == d].mean(), x[decks == d].std() / (decks == d).sum() ** 0.5) for x in (won, coins)] for d in range(4)])


def truth(out: Path, games: int, part: int, parts: int) -> None:
    """What the decks of every pair are worth when the rules play on, ``games`` a deck. What is in the file stays."""
    file = out.with_name(f"{out.stem}-{part}.npz")
    rows = dict(np.load(file)) if file.exists() else {}
    for i, pair in enumerate(PAIRS):
        if i % parts != part or str(i) in rows:
            continue
        began, came = time.time(), []
        for again in range(-(-games // 1000)):  # 4,000 games side by side: a row of the engine takes 0.1 MB
            g, decks, _ = asked_games(pair, 1000 // KINGDOMS, 10 + again)
            came.append((*play_out(g, 1000 * i + again, played_by), decks))
        rows[str(i)] = table(*(np.concatenate(x) for x in zip(*came)))
        print(*pair, np.round(synergy(rows[str(i)][:, :, 0]), 3), round(time.time() - began, 1), "s", flush=True)
        np.savez(file, **rows)


def true_values(path: Path) -> np.ndarray:
    """``(pairs, 4, 2, 2)`` from the parts of ``truth``."""
    out = np.full((len(PAIRS), 4, 2, 2), np.nan)
    for f in path.parent.glob(f"{path.stem}-*.npz"):
        with np.load(f) as rows:
            for i in rows.files:
                out[int(i)] = rows[i]
    return out


def synergy(values: np.ndarray) -> np.ndarray:
    """Of values by deck along the first axis: both - A - B + neither."""
    return values[3] - values[1] - values[2] + values[0]


class Questions:
    """The positions of every pair, as tokens, and what a network says of them."""

    def __init__(self) -> None:
        self.tokens, self.decks = [], []
        for pair in PAIRS:
            g, decks, _ = asked_games(pair, DEALS, 2)
            seen = [x.observe(x.decision[0]) for x in g]
            self.tokens.append(tokenize(np.stack([o for o, _ in seen]), np.stack([m for _, m in seen])))
            self.decks.append(decks)

    def said(self, net: EntityTransformer, device: str) -> np.ndarray:
        """``(pairs, 4, 2)``: the mean chance to win and coins by deck; coins nan without that readout."""
        out = np.full((len(PAIRS), 4, 2), np.nan)
        with torch.no_grad():
            for i, (t, decks) in enumerate(zip(self.tokens, self.decks)):
                win = torch.sigmoid(net(to_torch(t, device)).win).cpu().numpy()
                coins = 10 * net.coins(net.scene)[:, 0].cpu().numpy() if hasattr(net, "coins") else np.full(len(win), np.nan)
                out[i] = [[x[decks == d].mean() for x in (win, coins)] for d in range(4)]
        return out


def compare(said: np.ndarray, true: np.ndarray) -> dict[str, object]:
    """The synergies a network says against the true ones, over the pairs of cards seen together and over the
    held ones: the slope through 0 (1: right in size, 0: none), corrected for the noise of the truth; the
    correlation; of the pairs whose truth is 3 standard errors from 0, the share with the right sign."""
    out = {}
    held = np.array([p in HELD for p in PAIRS])
    for v, name in enumerate(("win", "coins")):
        real = np.array([synergy(x[:, v, 0]) for x in true])
        error = np.array([(x[:, v, 1] ** 2).sum() ** 0.5 for x in true])
        says = np.array([synergy(x[:, v]) for x in said])
        for group, of in (("seen", ~held), ("held", held)):
            of = of & ~np.isnan(real) & ~np.isnan(says)
            if of.sum() < 3:
                continue
            r, s, e = real[of], says[of], error[of]
            sure = abs(r) > 3 * e
            out[f"{name} {group}"] = {
                "slope": round(float((r * s).sum() / max((r**2 - e**2).sum(), 1e-9)), 3),
                "r": round(float(np.corrcoef(r, s)[0, 1]), 3),
                "sign": [int((np.sign(s) == np.sign(r))[sure].sum()), int(sure.sum())],
                "size": round(float(abs(r).mean()), 3),
            }
    return out


def judged(net: EntityTransformer, test: tuple[Tokens, dict[str, np.ndarray]], device: str) -> dict[str, float]:
    """On games of kingdoms never taught: how often the likeliest action is the rule's, where the rule plays an
    Action card or answers one and two or more actions are legal; how much of the results and the coins it explains."""
    t, a = test
    n = len(a["column"])
    right, win, coins = np.empty(n, bool), np.empty(n), np.empty(n)
    with torch.no_grad():
        for part in np.array_split(np.arange(n), n // 4096 + 1):
            out = net(to_torch(Tokens(*(x[part] for x in t)), device))
            right[part] = out.policy.argmax(1).cpu().numpy() == a["column"][part]
            win[part] = torch.sigmoid(out.win).cpu().numpy()
            coins[part] = net.coins(net.scene)[:, 0].cpu().numpy()
    choice = (t.action >= 0).sum(1) > 1
    action = choice & (t.phase == layout.PHASES.index("action"))
    result, paid = (a["result"] + 1) / 2, ~np.isnan(a["coins"])
    left = lambda said, came: float(1 - ((said - came) ** 2).mean() / came.var())  # noqa: E731
    return {
        "plays": round(float(right[action].mean()), 4),
        "win explained": round(left(win, result), 4),
        "coins explained": round(left(coins[paid], a["coins"][paid]), 4),
    }


def teach(data: Path, out: Path, arms: list[str], seed: int, decisions: float, device: str, first: int, kind: str) -> None:
    """Every arm learns the same chunks, from ``first`` on, each once kept for two epochs, as an update of self-play."""
    out.mkdir(parents=True, exist_ok=True)
    questions, true, test = Questions(), true_values(data / "truth.npz"), load(data / "judge-0.npz")
    nets = {a: network(a, seed).to(device) for a in arms}
    learners = {a: torch.optim.AdamW(n.parameters(), 5e-4, weight_decay=0.01) for a, n in nets.items()}
    rng, seen, step = np.random.default_rng(seed), 0, 250_000
    seconds = dict.fromkeys(arms, 0.0)
    for i in itertools.count(first):
        while not (chunk := data / f"{kind}-{i}.npz").exists():  # a ``stream`` beside it may still write
            time.sleep(1)
        t, a = load(chunk)
        n = len(a["column"])
        orders = [rng.permutation(n) for _ in range(2)]
        for arm, net in nets.items():
            began = time.time()
            for order in orders:
                for at in range(0, n - 4095, 4096):
                    learners[arm].zero_grad()
                    for part in np.split(order[at : at + 4096], 4):
                        (loss(net, t, a, part, device, arm.endswith(":win")) / 4096).backward()
                    nn.utils.clip_grad_norm_(net.parameters(), 1.0)
                    learners[arm].step()
            float(next(net.parameters()).detach().sum())  # waits for the device
            seconds[arm] += time.time() - began
            if device == "mps":  # else what every arm once held stays held
                torch.mps.empty_cache()
        seen += n
        if seen < step and seen < decisions:
            continue
        step *= 2
        for arm, net in nets.items():
            line = {"arm": arm, "seed": seed, "decisions": seen, "seconds": round(seconds[arm], 1)}
            line |= judged(net, test, device) | compare(questions.said(net, device), true)
            with (out / "log.jsonl").open("a") as f:
                f.write(json.dumps(line) + "\n")
            print(json.dumps(line), flush=True)
            torch.save(net.state_dict(), out / f"{arm.replace(':', '-')}-{seed}-{seen}.pt")
        if seen >= decisions:
            return


def loss(net: EntityTransformer, t: Tokens, a: dict[str, np.ndarray], part: np.ndarray, device: str, win_only: bool) -> torch.Tensor:
    column, result, coins = (torch.from_numpy(a[k][part]).to(device) for k in ("column", "result", "coins"))
    said = net(to_torch(Tokens(*(x[part] for x in t)), device))
    out = nn.functional.binary_cross_entropy_with_logits(said.win, (result + 1) / 2, reduction="sum")
    if win_only:
        return out
    paid = ~torch.isnan(coins)
    out = out + 10 * ((net.coins(net.scene)[:, 0] - torch.nan_to_num(coins)) ** 2 * paid).sum()
    return out - said.policy.gather(1, column[:, None]).sum()


def loaded(path: Path, device: str) -> EntityTransformer:
    """A network of this bench or of a run of ``selfplay.run``, from its weights."""
    w = torch.load(path, map_location=device)
    if "coins.weight" in w:
        net = network(path.stem.rsplit("-", 2)[0].replace("-win", ""), 0)
    else:
        net = EntityTransformer(next(c for c in SIZES.values() if c.width == len(w["norm.weight"])))
    net.load_state_dict(w)
    return net.to(device)


def main() -> None:
    p = argparse.ArgumentParser(description="Can the network hold the synergy of two cards?")
    sub = p.add_subparsers(dest="what", required=True)
    s = sub.add_parser("stream")
    s.add_argument("out", type=Path)
    s.add_argument("--chunks", type=int, nargs=2, required=True)
    s.add_argument("--kind", choices=KINDS, default="chunk")
    s = sub.add_parser("truth")
    s.add_argument("out", type=Path)
    s.add_argument("--games", type=int, default=4000)
    s.add_argument("--part", type=int, nargs=2, default=(0, 1), help="which part of how many")
    s = sub.add_parser("teach")
    s.add_argument("data", type=Path)
    s.add_argument("out", type=Path)
    s.add_argument("--arms", nargs="+", default=["xs"])
    s.add_argument("--seed", type=int, default=1)
    s.add_argument("--kind", choices=KINDS, default="chunk")
    s.add_argument("--first", type=int, default=0, help="the chunk it begins with")
    s.add_argument("--decisions", type=float, default=8e6)
    s.add_argument("--device", default="cpu")
    s = sub.add_parser("ask")
    s.add_argument("truth", type=Path)
    s.add_argument("weights", type=Path, nargs="+")
    s.add_argument("--device", default="cpu")
    a = p.parse_args()
    if a.what == "stream":
        stream(a.out, *a.chunks, a.kind)
    elif a.what == "truth":
        truth(a.out, a.games, *a.part)
    elif a.what == "teach":
        teach(a.data, a.out, a.arms, a.seed, a.decisions, a.device, a.first, a.kind)
    else:
        questions, true = Questions(), true_values(a.truth)
        for path in a.weights:
            print(json.dumps({"weights": str(path)} | compare(questions.said(loaded(path, a.device), a.device), true)), flush=True)


if __name__ == "__main__":
    main()
