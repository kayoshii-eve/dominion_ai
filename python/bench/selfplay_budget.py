"""The numbers of docs/design/selfplay-base.md: how games of the shared base end, and what they cost.

    uv run --group learn python bench/selfplay_budget.py ends --player uniform|untrained|money|smithy
    uv run python bench/selfplay_budget.py pairs
    uv run python bench/selfplay_budget.py sizes
    uv run python bench/selfplay_budget.py ladder --sizes xxs,xs,s,m,l --seeds 3 --games 1000
    uv run python bench/selfplay_budget.py engine
    uv run python bench/selfplay_budget.py laps --player uniform|money|smithy
    uv run python bench/selfplay_budget.py opening
    uv run --group learn python bench/selfplay_budget.py speed --size s --device mps --seconds 2
    uv run --group learn python bench/selfplay_budget.py speed --size xs --rows 30 --plan shape --memo 4
    uv run python bench/selfplay_budget.py cost
    uv run python bench/selfplay_budget.py search

Kingdoms are drawn from the training pool of ``dominion.selfplay.kingdoms``.
"""

from __future__ import annotations

import argparse
import dataclasses
import itertools
import time

import numpy as np

import dominion
from dominion import layout
from dominion.bots import BigMoneyGreening, BigSmithy
from dominion.policies import Uniform
from dominion.selfplay import kingdoms
from dominion.selfplay.tokens import CARD_NUMBERS, CARDS, GLOBALS, PLAYER_NUMBERS, tokenize

CAPS = (40, 60, 80, 100, 150, 200, 300)
LIMIT = 1000


def drawn(count: int, seed: int, card: str | None = None) -> list[kingdoms.Kingdom]:
    split, rng = kingdoms.split(), np.random.default_rng(seed)
    out = []
    while len(out) < count:
        k = split.draw(rng)
        if card is None or card in k:
            out.append(k)
    return out


def network(size: str, seed: int, device: str, **switches):
    """An untrained network of ``net.SIZES``."""
    import torch

    from dominion.selfplay import effects, net

    torch.manual_seed(seed)
    cards = np.array([dominion.card_number(c) for c in (*kingdoms.BASE, *kingdoms.BASICS)])
    config = dataclasses.replace(net.SIZES[size], **switches)
    return net.EntityTransformer(config, cards, effects.rows(cards)).to(device)


def untrained(seed: int, device: str, size: str):
    import torch

    from dominion.selfplay import net

    model = network(size, seed, device).eval()

    def policy(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        t = tokenize(obs, mask, LIMIT)
        with torch.no_grad():
            p = model(net.to_torch(t, device)).policy.exp().cpu()
        return t.action[np.arange(len(obs)), torch.multinomial(p, 1)[:, 0].numpy()]

    return policy


def ends(args: argparse.Namespace) -> None:
    """The first game of each row, uncut to turn 1,000, and what a cut at each cap would have said."""
    policy = {
        "uniform": lambda: Uniform(args.seed),
        "untrained": lambda: untrained(args.seed, args.device, args.size),
        "money": lambda: BigMoneyGreening(args.seed),
        "smithy": lambda: BigSmithy(args.seed),
    }[args.player]()
    names = drawn(args.kingdoms, args.seed, "Smithy" if args.player == "smithy" else None)
    rows = args.games // args.kingdoms
    envs = [dominion.VecEnv(rows, args.seed + i, kingdom=k, turn_limit=LIMIT) for i, k in enumerate(names)]
    batches = [e.reset() for e in envs]
    n = rows * len(envs)
    open_, turns, decisions = np.ones(n, bool), np.zeros(n, int), np.zeros(n, int)
    result, score, provinces = np.zeros(n, int), np.zeros((n, 2), int), np.zeros(n, int)
    lead = {c: np.full(n, -99) for c in CAPS}
    points, known_top, seen, legal = PLAYER_NUMBERS.index("points"), CARD_NUMBERS.index("me_deck_0"), 0, 0
    before, same_row = None, 0
    in_turn, most, last = np.zeros(n, int), np.zeros(n, int), np.zeros(n, int)
    start = time.perf_counter()
    while open_.any():
        obs, mask = np.concatenate([b.obs for b in batches]), np.concatenate([b.mask for b in batches])
        t = tokenize(obs, mask, LIMIT)
        if before is not None:
            same_row += int((before == obs).all(1)[open_].sum())
        before = obs
        turn = layout.get(obs, "turn_number").astype(int)
        margin = np.rint((t.player_numbers[:, 0, points] - t.player_numbers[:, 1, points]) * 10).astype(int)
        margin = np.where(layout.get(obs, "viewer") == 0, margin, -margin)
        for c, at in lead.items():
            now = open_ & (turn > c) & (at == -99)
            at[now] = margin[now]
        turns[open_] = turn[open_]
        in_turn = np.where(turn == last, in_turn + 1, 1)
        most[open_] = np.maximum(most, in_turn)[open_]
        last = turn
        decisions += open_
        seen += int(t.card_numbers[open_][:, :, known_top].sum())
        legal += int(mask[open_].sum())
        actions = policy(obs, mask)
        batches = [e.step(actions[i * rows : (i + 1) * rows]) for i, e in enumerate(envs)]
        done = np.concatenate([b.done for b in batches]) & open_
        limited = np.concatenate([b.ended_limit for b in batches])
        result[done] = np.where(limited, 9, np.concatenate([b.outcome[:, 0] for b in batches]))[done]
        score[done] = np.concatenate([b.score for b in batches])[done]
        left = np.concatenate([(b.ended_supply * (b.ended_card == dominion.card_number("Province"))).sum(1) for b in batches])
        provinces[done] = 8 - left[done]
        open_ &= ~done
    print(f"{args.player}: {n} games on {len(envs)} kingdoms, seed {args.seed}, {time.perf_counter() - start:.0f} s")
    ended = result != 9
    q = np.percentile(turns, (10, 50, 90)).astype(int)
    print(f"ended by the rules {ended.mean():.3f}; turns (both seats) p10 p50 p90 {q}; decisions a game {decisions.mean():.1f}")
    print(f"legal actions a decision {legal / decisions.sum():.2f}; own top card known {seen / decisions.sum():.4f}; "
          f"row equal to the one before it {same_row / decisions.sum():.4f}")  # fmt: skip
    print(f"most decisions in one turn, of a game: median {np.median(most):.0f}, "
          f"p99 {np.percentile(most, 99):.0f}, of all {most.max()}")  # fmt: skip
    gap = np.abs(score[ended, 0] - score[ended, 1])
    print(f"seat 0 won {(result[ended] == 1).mean():.3f}, tie {(result[ended] == 0).mean():.3f}; "
          f"margin mean {gap.mean():.1f}; Provinces bought {provinces.mean():.2f}, none {(provinces == 0).mean():.3f}; "
          f"ended with a Province pile left {(provinces[ended] < 8).mean():.3f}")  # fmt: skip
    for c, at in lead.items():
        cut = at != -99
        if cut.any():
            both = cut & ended
            same = (np.sign(at[both]) == result[both]).mean() if both.any() else float("nan")
            print(f"cap {c}: cut {cut.mean():.3f}; of the cut: level {(at[cut] == 0).mean():.3f}, "
                  f"margin sd {at[cut].std():.1f}, leader is the later winner {same:.3f}")  # fmt: skip


def laps(args: argparse.Namespace) -> None:
    """How far each decision is from the end of the next laps through the deck and from the end of the
    game, in the player's own decisions and turns. A shuffle is read off the sizes of deck and discard
    pile at the player's own decisions, which misses one where a lone card is shuffled."""
    policy = {"uniform": Uniform, "money": BigMoneyGreening, "smithy": BigSmithy}[args.player](args.seed)
    names = drawn(args.kingdoms, args.seed, "Smithy" if args.player == "smithy" else None)
    rows = args.games // args.kingdoms
    far: dict[str, list[tuple[float, float]]] = {f"lap {j}": [] for j in (1, 2, 3)} | {"the end": []}
    asked = 0
    for i, k in enumerate(names):
        env = dominion.VecEnv(rows, args.seed + i, kingdom=k, turn_limit=LIMIT)
        b, open_ = env.reset(), np.ones(rows, bool)
        seen: dict[tuple[int, int], list[tuple[int, int, int, int]]] = {}
        while open_.any():
            size = layout.get(b.obs, "size").astype(int)
            turn = layout.get(b.obs, "turn_number").astype(int)
            for r in np.flatnonzero(open_):
                p = int(b.seat[r])
                own = [int(size[r, layout.ZONES.index(f"{z}{p}")]) for z in ("deck", "discard")]
                seen.setdefault((r, p), []).append((int(turn[r]), *own, int(layout.get(b.obs, "turn_player")[r]) == p))
            b = env.step(policy(b.obs, b.mask))
            open_ &= ~b.done
        for record in seen.values():
            turn, deck, discard, mine = np.array(record).T
            within = turn[1:] == turn[:-1]
            shuffled = np.where(within, (np.diff(deck) > 1) | (np.diff(discard) < -1), deck[:-1] < 5)
            lap = np.concatenate([[0], np.cumsum(shuffled)])
            own_turn = np.concatenate([[0], np.cumsum(~within & (mine[1:] == 1))])
            n = len(lap)
            asked += n
            for j in (1, 2, 3):
                end = np.searchsorted(lap, lap + j, "right")
                ok = end < n
                far[f"lap {j}"] += [*zip((end - np.arange(n))[ok], own_turn[end[ok]] - own_turn[ok])]
            far["the end"] += [*zip(n - np.arange(n), own_turn[-1] - own_turn)]
    print(f"{args.player}: {args.games} games on {args.kingdoms} kingdoms, seed {args.seed}")
    for name, all_ in far.items():
        d, t = np.percentile(np.array(all_), (50, 90), 0).T
        print(f"until {name} is over: {d[0]:.0f} own decisions (p90 {d[1]:.0f}), {t[0]:.0f} own turns (p90 {t[1]:.0f}); "
              f"known for {len(all_) / asked:.2f} of the decisions")  # fmt: skip


def opening(args: argparse.Namespace) -> None:
    """The exact chances of the second lap, turns 3 and 4, when two cards were bought in the first: the 66
    places of the two among the 12 cards, and for each every split of 7 Coppers over the rest."""
    from math import comb

    pairs_ = [*itertools.combinations(range(12), 2)]
    same = sum(a // 5 == b // 5 < 2 for a, b in pairs_)
    low = sum(b >= 10 for _, b in pairs_)
    print(f"both in one hand {same}/66, in two hands {66 - same - low}/66, one or both in the bottom two {low}/66")
    for name, coins in {"Silver and Silver": (2, 2), "Silver and a card without coins": (2, 0)}.items():
        best = np.zeros(14)
        for a, b in pairs_:
            for values in (coins, coins[::-1]):
                room, extra = [5, 5, 2], [0, 0, 0]
                for at, value in zip((a, b), values):
                    room[at // 5] -= 1
                    extra[at // 5] += value
                for x in range(room[0] + 1):
                    for y in range(room[1] + 1):
                        if 0 <= 7 - x - y <= room[2]:
                            ways = comb(room[0], x) * comb(room[1], y) * comb(room[2], 7 - x - y)
                            best[max(x + extra[0], y + extra[1])] += ways / comb(10, 7) / 132
        print(f"{name}: best coins of the two turns " + ", ".join(f"{c}: {p:.3f}" for c, p in enumerate(best) if p)
              + f"; mean {best @ np.arange(14):.2f}, 5 or more {best[5:].sum():.3f}")  # fmt: skip


def pairs(args: argparse.Namespace) -> None:
    """BigSmithy against BigMoneyGreening, each seed played twice with the seats swapped: how much a
    pair tells beside two games of their own, and how much the kingdom moves the win rate."""
    names, rows = drawn(args.kingdoms, args.seed, "Smithy"), args.games // args.kingdoms
    wins = np.zeros((args.kingdoms, rows, 2))
    for i, k in enumerate(names):
        for smithy in (0, 1):
            bots = (BigSmithy(args.seed), BigMoneyGreening(args.seed + 1))
            env = dominion.VecEnv(rows, args.seed + i, kingdom=k, turn_limit=LIMIT)
            b, open_ = env.reset(), np.ones(rows, bool)
            while open_.any():
                answers = [bot(b.obs, b.mask) for bot in bots]
                b = env.step(np.where(b.seat == smithy, *answers))
                now = b.done & open_
                wins[i, now, smithy] = (b.outcome[now, smithy] + 1) / 2
                open_ &= ~now
    rate, each, pair = wins.mean(), wins.var(ddof=1), wins.mean(2).var(ddof=1)
    between = wins.mean((1, 2)).var(ddof=1) - wins.mean(2).var(1, ddof=1).mean() / rows
    print(f"{wins.size} games, {args.kingdoms} kingdoms: Smithy wins {rate:.3f}; variance of a game {each:.4f}, "
          f"of a pair's mean {pair:.4f} (two independent games {each / 2:.4f}); "
          f"sd of the win rate between kingdoms {max(between, 0) ** 0.5:.3f}")  # fmt: skip


MOVING = {"xxs": 63_877, "xs": 240_389, "s": 931_333, "m": 4_454_661, "l": 15_298_565}  # from ``sizes``
PLAY = np.log10([1, 2, 4, 8, 16])
FLOOR = 50.0  # Elo per tenfold: below this a slope counts as flat
STUDENT = {6: 2.447, 7: 2.365, 8: 2.306, 10: 2.228, 11: 2.201, 13: 2.160, 14: 2.145, 15: 2.131, 18: 2.101, 19: 2.093, 23: 2.069, 24: 2.064}


def ratings(won: np.ndarray, played: np.ndarray) -> np.ndarray:
    """Bradley-Terry ratings in Elo, mean 0, from ``won[i, j]`` of ``played[i, j]`` games; a prior of
    one tied game, shared among all opponents, keeps an unbeaten player finite."""
    n = len(won)
    won, played = won + 0.5 / n, played + 1.0 / n
    np.fill_diagonal(won, 0)
    np.fill_diagonal(played, 0)
    r = np.zeros(n)
    for _ in range(50):
        p = 1 / (1 + np.exp(r[None] - r[:, None]))
        weight = played * p * (1 - p)
        hessian = np.diag(weight.sum(1)) - weight + 1 / n
        step = np.linalg.solve(hessian, (won - played * p).sum(1))
        r += np.clip(step, -2, 2)
        if np.abs(step).max() < 1e-6:
            break
    return r * 400 / np.log(10)


def verdict(mean: float, half: float) -> str:
    return "holds" if mean - half > FLOOR else "flat" if mean + half < FLOOR else "open"


def ladder(args: argparse.Namespace) -> None:
    """What the ladder can tell, by simulation: runs of the sizes ``--sizes`` and ``--seeds`` seeds, each read at
    five amounts of play a factor 2 apart, rated by ``--games`` games a checkpoint, half
    against its four nearest and half against four spread over the whole range: with the nearest
    alone the ratings form a chain whose ends are hardly tied together. ``--noise`` is the spread between seeds of one
    size in Elo, and half of it between the checkpoints of one run (both assumed, not measured)."""
    rng = np.random.default_rng(args.seed)
    size = np.repeat(np.log10([MOVING[z] for z in args.sizes.split(",")]), args.seeds)
    runs = len(size)
    x = size - size.mean()
    y = PLAY - PLAY.mean()
    print(f"sizes {args.sizes}: {runs} runs, {runs * len(PLAY)} checkpoints, {args.games} games each, seed spread {args.noise} Elo")
    for truth in (0, 50, 100, 200):
        said = {k: {"holds": 0, "flat": 0, "open": 0} for k in ("size", "play")}
        error, halves = [], []
        for _ in range(args.trials):
            run = truth * x + args.noise * rng.normal(size=runs)
            true = (run[:, None] + truth * y + args.noise / 2 * rng.normal(size=(runs, len(PLAY)))).ravel()
            near = np.abs(true[:, None] - true[None]) + 1e9 * np.eye(len(true))
            played = np.zeros((len(true), len(true)))
            each = args.games / 8
            spread = np.argsort(true)[np.linspace(0, len(true) - 1, 4).astype(int)]
            for i, order in enumerate(np.argsort(near, 1)[:, :4]):
                for j in (*order, *spread[spread != i]):
                    played[i, j] += each / 2
                    played[j, i] += each / 2
            p = 1 / (1 + 10 ** ((true[None] - true[:, None]) / 400))
            upper = np.triu(rng.binomial(np.rint(played).astype(int), p))
            played = np.triu(np.rint(played))
            r = ratings(upper + (played - upper).T, played + played.T)
            error.append((r - true - (r - true).mean()).std())
            by_run = r.reshape(runs, -1)
            level = by_run.mean(1)
            slope = (level @ x) / (x @ x)
            rest = level - level.mean() - slope * x
            half = STUDENT[runs - 2] * (rest @ rest / (runs - 2) / (x @ x)) ** 0.5
            said["size"][verdict(slope, half)] += 1
            slopes = by_run @ y / (y @ y)
            half_play = STUDENT[runs - 1] * slopes.std(ddof=1) / runs**0.5
            said["play"][verdict(slopes.mean(), half_play)] += 1
            halves.append((half, half_play))
        half, half_play = np.median(halves, 0)
        words = "; ".join(f"{k} " + " ".join(f"{w} {v / args.trials:.2f}" for w, v in said[k].items()) for k in said)
        print(f"true slope {truth}: rating error sd {np.mean(error):.1f}; half-width size {half:.0f}, "
              f"play {half_play:.0f}; {words}")  # fmt: skip


def engine(args: argparse.Namespace) -> None:
    """Microseconds a decision of each step of the loop with no network, one thread."""
    names = drawn(8, args.seed)
    envs = [dominion.VecEnv(32, i, kingdom=k) for i, k in enumerate(names)]
    policy = Uniform(args.seed)
    batches = [e.reset() for e in envs]
    spent = {"step": 0.0, "tokens": 0.0, "policy": 0.0}
    rows = 0
    begin = time.perf_counter()
    while time.perf_counter() - begin < args.seconds:
        obs, mask = np.concatenate([b.obs for b in batches]), np.concatenate([b.mask for b in batches])
        a = time.perf_counter()
        actions = policy(obs, mask)
        b = time.perf_counter()
        tokenize(obs, mask, LIMIT)
        c = time.perf_counter()
        batches = [e.step(actions[i * 32 : (i + 1) * 32]) for i, e in enumerate(envs)]
        d = time.perf_counter()
        spent["policy"] += b - a
        spent["tokens"] += c - b
        spent["step"] += d - c
        rows += len(obs)
    print("batch of 256, us a decision: " + ", ".join(f"{k} {1e6 * v / rows:.2f}" for k, v in spent.items()))

    game = envs[0].sample_game(0, 1)
    calls = {
        "sample_game": lambda: envs[0].sample_game(0, 1),
        "clone": lambda: game.clone(1),
        "determinize": lambda: game.determinize(0, 1),
        "observe": lambda: game.observe(0),
        "decision": lambda: game.decision,
    }
    for name, call in calls.items():
        begin = time.perf_counter()
        for _ in range(5000):
            call()
        print(f"{name}: {1e6 * (time.perf_counter() - begin) / 5000:.2f} us")


def sizes(args: argparse.Namespace) -> None:
    """Weights of each size, and those of them that a base set game can move."""
    from dominion.selfplay import net

    for name, config in net.SIZES.items():
        count = sum(p.numel() for p in network(name, 1, "cpu").parameters())
        unseen = CARDS + 1 - len(kingdoms.BASE) - len(kingdoms.BASICS)
        print(f"{name}: {count:,} weights, {count - unseen * config.width:,} move")


def speed(args: argparse.Namespace) -> None:
    """Rows a second of one size on real rows, the move to the device and back included: the answer to
    a batch, and one learner's step (forward, backward, AdamW). Median of the repeats after the third."""
    import torch

    from dominion.selfplay import net

    policy = Uniform(args.seed)
    kept = []
    for i, k in enumerate(drawn(16, args.seed)):
        env = dominion.VecEnv(16, i, kingdom=k)
        b = env.reset()
        for _ in range(16):
            b = env.step(policy(b.obs, b.mask))
            kept.append((b.obs, b.mask))
    all_rows = tokenize(np.concatenate([o for o, _ in kept]), np.concatenate([m for _, m in kept]), LIMIT)
    if args.rows:
        more = np.arange(args.rows - GLOBALS - args.memo) % all_rows.card.shape[1]
        all_rows = all_rows._replace(**{f: getattr(all_rows, f)[:, more] for f in ("card", "card_numbers", "present")})
        all_rows = all_rows._replace(target=np.minimum(all_rows.target, GLOBALS + len(more) - 1))
    model = network(args.size, args.seed, args.device, plan=args.plan, memo=args.memo)
    optimizer = torch.optim.AdamW(model.parameters(), 1e-4)
    print(f"size {args.size}, {args.device}, plan {args.plan}, memo {args.memo}, "
          f"{GLOBALS + all_rows.card.shape[1] + args.memo} rows, {all_rows.action.shape[1]} actions")  # fmt: skip
    for n in (64, 256, 1024, 4096):
        t = type(all_rows)(*(np.ascontiguousarray(a[:n]) for a in all_rows))

        def memo(tokens):
            """The memo of each of the games, of which there are ``args.memo_share`` a decision."""
            if not args.memo:
                return None
            games = max(1, round(n * args.memo_share))
            few = type(tokens)(*(a[:games] for a in tokens))
            return model.think(few)[torch.arange(n, device=args.device) % games]

        def answer() -> None:
            with torch.no_grad():
                tokens = net.to_torch(t, args.device)
                out = model(tokens, memo(tokens))
                torch.cat([out.policy.flatten(), out.value()]).cpu()

        def learn() -> None:
            tokens = net.to_torch(t, args.device)
            out = model(tokens, memo(tokens))
            loss = -out.policy[:, 0].mean() + out.value().square().mean() + out.margin.square().mean()
            loss = loss + sum(x.square().mean() for p in (out.plan, out.memo_plan) if p for part in p for x in part.values())
            optimizer.zero_grad()
            loss.backward()
            optimizer.step()
            loss.item()

        line = f"batch {n}:"
        for name, call in (("answer", answer), ("learn", learn)):
            if name == "learn" and n < 1024:
                continue
            times = []
            begin = time.perf_counter()
            while len(times) < 6 or time.perf_counter() - begin < args.seconds:
                a = time.perf_counter()
                call()
                times.append(time.perf_counter() - a)
            line += f" {name} {n / np.median(times[3:]):,.0f}/s"
        print(line, flush=True)


# Microseconds, from ``engine``, ``search`` and ``speed --device mps`` (M4 Max, 2026-12-23, shared).
ENGINE_US, TOKENS_US, DEAL_US, DEPTH, PYTHON_TREE_US = 4.42, 3.91, 2.20, 1.84, 33.8
ANSWER = {"xxs": 177_131, "xs": 122_431, "s": 85_878, "m": 24_305, "l": 6_551}  # rows a second, the best batch up to 1,024
LEARN = {"xxs": 81_586, "xs": 63_226, "s": 23_096, "m": 7_913, "l": 2_319}  # rows a second, batch of 1,024
TREE_THREADS = 8  # assumed, of a tree in Rust


def cost(args: argparse.Namespace) -> None:
    """Hours of each way on this machine, estimated by adding the measured parts one after another."""
    rust = (DEAL_US + (DEPTH + 1) * ENGINE_US) / TREE_THREADS
    print(f"tree a simulation: Python {PYTHON_TREE_US:.1f} us, Rust estimated {rust:.1f} us")
    for way in ("A", "B", "B, tree in Python"):
        for size in ANSWER:
            learn = 2e6 / LEARN[size]
            leaf = 1e6 / ANSWER[size] + TOKENS_US
            tree = PYTHON_TREE_US if "Python" in way else rust
            us = ENGINE_US + learn + (leaf if way == "A" else args.simulations * (leaf + tree))
            hours = " ".join(f"{d}M {us * d / 3600:.2f} h" for d in (10, 64, 100, 1000))
            print(f"{way}, {size}: {us:.0f} us a decision, {hours}")


def regret(args: argparse.Namespace) -> None:
    """What playouts say of the win rate an act loses against the best legal one. A simulation: ``--acts``
    legal acts, a playout won or lost at even odds, one act better than the chosen one by ``loss``, the
    others equal to it. ``naive`` is the best mean of the screening less the chosen act's; ``fresh``
    screens, then plays the act that came first and the chosen act out again and reads those alone. Then
    the cost, with the measured speeds, of ``--positions`` positions with ``--again`` fresh pairs each."""
    rng, positions = np.random.default_rng(args.seed), 100_000
    pairs_needed = (1.960 + 0.842) ** 2 * 0.5 / 0.01**2
    print(f"a loss of 0.01 in one position, 95% interval clear of 0 in 80% of the tries: {pairs_needed:,.0f} playouts an act")
    for loss in (0.0, 0.01, 0.05, 0.1):
        rates = np.full(args.acts, 0.5 - loss / 2)
        rates[1] += loss
        for screen in (64, 256, 1024):
            means = rng.binomial(screen, rates, (positions, args.acts)) / screen
            first = means.argmax(1)
            again = rng.binomial(args.again, rates[first]) - rng.binomial(args.again, rates[0], positions)
            fresh = np.where(first == 0, 0, again / args.again)
            print(f"loss {loss:.2f}, screening {screen}: naive {(means.max(1) - means[:, 0]).mean():.4f}, fresh {fresh.mean():.4f}, "
                  f"half-width of a class {1.96 * fresh.std() / args.positions**0.5:.4f}")  # fmt: skip
    for size in ("xs", "m"):
        us = ENGINE_US + TOKENS_US + 1e6 / ANSWER[size]
        for left in (40, 200):
            one = pairs_needed * 2 * left * us / 1e6
            group = args.positions * (args.acts * 64 + 2 * args.again) * left * us / 1e6
            print(f"{size}, {left} decisions a playout: {us:.1f} us a decision; the one position, two acts {one:,.0f} s; a class {group:,.0f} s")


class Node:
    __slots__ = ("actions", "actor", "prior", "total", "visits")

    def __init__(self, actor: int, actions: np.ndarray):
        self.actor, self.actions = actor, actions
        self.prior = np.full(len(actions), 1 / len(actions))
        self.visits, self.total = np.zeros(len(actions)), np.zeros(len(actions))


def search(args: argparse.Namespace) -> None:
    """A tree in Python over real positions with uniform priors and values of 0: what the tree costs
    when the network costs nothing. A node is the acting player's own row."""
    names = drawn(16, args.seed)
    policy, rng = Uniform(args.seed), np.random.default_rng(args.seed)
    simulations = depths = reached = roots = nodes = 0
    spent = 0.0
    begin = time.perf_counter()
    while time.perf_counter() - begin < args.seconds:
        env = dominion.VecEnv(1, int(rng.integers(1 << 32)), kingdom=names[roots % 16])
        b = env.reset()
        for _ in range(int(rng.integers(10, 80))):
            b = env.step(policy(b.obs, b.mask))
        tree: dict[bytes, Node] = {}
        a = time.perf_counter()
        for s in range(args.simulations):
            game = env.sample_game(0, s)
            path = []
            while not game.over:
                actor = game.decision[0]
                obs, mask = game.observe(actor)
                key = obs.tobytes()
                node = tree.get(key)
                if node is None:
                    tree[key] = Node(actor, np.flatnonzero(mask))
                    break
                q = np.divide(node.total, node.visits, out=np.zeros_like(node.total), where=node.visits > 0)
                i = int(np.argmax(q + 1.25 * node.prior * np.sqrt(node.visits.sum() + 1) / (1 + node.visits)))
                path.append((node, i))
                game.step(int(node.actions[i]))
            for node, i in path:
                node.visits[i] += 1
            depths += len(path)
        spent += time.perf_counter() - a
        first = tree[b.obs[0].tobytes()]
        reached += (first.visits > 0).sum() / len(first.actions)
        simulations += args.simulations
        nodes += len(tree)
        roots += 1
    print(f"{roots} roots, {args.simulations} simulations each: {1e6 * spent / simulations:.1f} us a simulation, "
          f"mean depth {depths / simulations:.2f}, nodes a root {nodes / roots:.1f}, "
          f"root actions tried {reached / roots:.2f}")  # fmt: skip


COMMANDS = {f.__name__: f for f in (ends, laps, opening, pairs, ladder, sizes, engine, speed, cost, regret, search)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("what", choices=tuple(COMMANDS))
    parser.add_argument("--player", choices=("uniform", "untrained", "money", "smithy"), default="uniform")
    parser.add_argument("--games", type=int, default=512)
    parser.add_argument("--kingdoms", type=int, default=64)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--seeds", type=int, default=3)
    parser.add_argument("--sizes", default="xxs,xs,s,m,l")
    parser.add_argument("--noise", type=float, default=40)
    parser.add_argument("--trials", type=int, default=200)
    parser.add_argument("--seconds", type=float, default=10)
    parser.add_argument("--simulations", type=int, default=32)
    parser.add_argument("--device", default="cpu")
    parser.add_argument("--size", default="xs")
    parser.add_argument("--rows", type=int, default=0, help="rows of the network in all, for speed; 0 for those of the game")
    parser.add_argument("--plan", default="none")
    parser.add_argument("--memo", type=int, default=0)
    parser.add_argument("--memo-share", type=float, default=0.25, help="games and players a decision, for speed")
    parser.add_argument("--acts", type=int, default=6)
    parser.add_argument("--positions", type=int, default=200)
    parser.add_argument("--again", type=int, default=200)
    args = parser.parse_args()
    COMMANDS[args.what](args)


if __name__ == "__main__":
    main()
