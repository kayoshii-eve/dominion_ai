"""The numbers of docs/design/selfplay-base.md: how games of the shared base end, and what they cost.

    uv run --group learn python bench/selfplay_budget.py ends --player uniform|untrained|money|smithy
    uv run python bench/selfplay_budget.py pairs
    uv run python bench/selfplay_budget.py sizes
    uv run python bench/selfplay_budget.py ladder --sizes xxs,xs,s,m,l --seeds 3 --games 1000
    uv run python bench/selfplay_budget.py coverage --games 1000
    uv run python bench/selfplay_budget.py engine
    uv run --group learn python bench/selfplay_budget.py speed --size s --device mps --seconds 2
    uv run --group learn python bench/selfplay_budget.py split --size xs --device mps --updates 12
    uv run python bench/selfplay_budget.py cost
    uv run python bench/selfplay_budget.py search

Kingdoms are drawn from the training pool of ``dominion.selfplay.kingdoms``.
"""

from __future__ import annotations

import argparse
import os
import time
from collections import Counter

import numpy as np

import dominion
from dominion import layout
from dominion.bots import BigMoneyGreening, BigSmithy
from dominion.policies import Uniform
from dominion.selfplay import evaluation, kingdoms, rating
from dominion.selfplay.tokens import CARD_NUMBERS, CARDS, SCENE_NUMBERS, tokenize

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


def network(size: str, seed: int, device: str):
    """An untrained network of ``net.SIZES``."""
    import torch

    from dominion.selfplay import net

    torch.manual_seed(seed)
    return net.EntityTransformer(net.SIZES[size]).to(device)


def untrained(seed: int, device: str, size: str):
    import torch

    from dominion.selfplay import net

    model = network(size, seed, device).eval()

    def policy(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        t = tokenize(obs, mask)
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
    mine, theirs = SCENE_NUMBERS.index("my_points"), SCENE_NUMBERS.index("other_points")
    known_top, seen, legal = CARD_NUMBERS.index("me_deck_0"), 0, 0
    before, same_row = None, 0
    start = time.perf_counter()
    while open_.any():
        obs, mask = np.concatenate([b.obs for b in batches]), np.concatenate([b.mask for b in batches])
        t = tokenize(obs, mask)
        if before is not None:
            same_row += int((before == obs).all(1)[open_].sum())
        before = obs
        turn = layout.get(obs, "turn_number").astype(int)
        margin = np.rint((t.scene_numbers[:, mine] - t.scene_numbers[:, theirs]) * 10).astype(int)
        margin = np.where(layout.get(obs, "viewer") == 0, margin, -margin)
        for c, at in lead.items():
            now = open_ & (turn > c) & (at == -99)
            at[now] = margin[now]
        turns[open_] = turn[open_]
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


MOVING = {"xxs": 55_274, "xs": 208_842, "s": 810_890, "m": 3_984_394, "l": 14_249_098}  # from ``sizes``
DECISIONS = {"A": 4e6 * 2.0 ** np.arange(5), "B": 4e5 * 2.0 ** np.arange(5)}


def simulated(true: np.ndarray, games: float, rng: np.random.Generator, rough: float = 0) -> np.ndarray:
    """Ratings from about ``games`` simulated games a player of true ratings ``true``, matched by
    ``rating.matchups`` on ratings known to within ``rough``."""
    meet = np.triu(rating.matchups(true + rough * rng.normal(size=len(true))))
    played = np.rint(meet * games / 16).astype(int)
    won = rng.binomial(played, rating.expected(true / rating.ELO))
    return rating.bradley_terry(won + (played - won).T, played + played.T)[0] * rating.ELO


def ladder(args: argparse.Namespace) -> None:
    """What the ladder can tell, by simulation: runs of the sizes ``--sizes`` and ``--seeds`` seeds, each read at
    five amounts of play a factor 2 apart, rated by ``--games`` games a checkpoint and put through
    ``rating.forecast`` and ``rating.judge``. ``--noise`` is the spread between seeds of one size in Elo,
    and half of it between the checkpoints of one run (both assumed, not measured). The planted slope is that
    of the size and of the play; the slope over compute follows from both and from what a size costs.
    ``--play-slope`` plants another slope of the play, and ``--stop-after`` ends its growth after so many doublings.
    ``--behind`` puts the largest size that many Elo under its line, checkpoint by checkpoint, and ``--low-seed``
    one of its runs at every checkpoint. After the verdicts come the reasons against "holds": the share of
    ladders that had each, and in brackets the share it alone kept from "holds"."""
    rng = np.random.default_rng(args.seed)
    names = args.sizes.split(",")
    weights, decisions = np.array([MOVING[z] for z in names], float), DECISIONS[args.way]
    seconds = np.array([decision_us(args.way, z, args.simulations) for z in names])[:, None] * decisions / 1e6
    x, y = np.log10(weights / np.exp(np.log(weights).mean())), np.log10(decisions / decisions[2])
    shape = (len(names), args.seeds, len(decisions))
    print(f"way {args.way}, sizes {args.sizes}: {shape[0] * shape[1]} runs, {np.prod(shape)} checkpoints, "
          f"{args.games} games each, seed spread {args.noise} Elo")  # fmt: skip
    for truth in args.slopes:
        grown = np.minimum(y, y[args.stop_after]) * (truth if args.play_slope is None else args.play_slope)
        plan = np.broadcast_to(truth * x[:, None, None] + grown, shape).copy()
        plan[-1] -= np.array(args.behind, float)
        plan[-1, 0] -= args.low_seed
        exact = rating.judge(rating.Ladder(weights, decisions, seconds, plan))
        planted = {k: getattr(exact, k).mean for k in ("size", "play", "recent", "compute")}
        said = {k: dict.fromkeys(("holds", "flat", "cannot tell"), 0) for k in (*planted, "verdict")}
        error, halves, means, covered = [], [], [], []
        reasons, alone = Counter(), Counter()
        for _ in range(args.trials):
            true = plan + args.noise * rng.normal(size=(*shape[:2], 1)) + args.noise / 2 * rng.normal(size=shape)
            r = simulated(true.ravel(), args.games, rng, args.rough)
            off = r - true.ravel()
            error.append((off - off.mean()).std())
            runs = rating.Ladder(weights, decisions, seconds, r.reshape(shape))
            found = rating.judge(runs, rating.forecast(runs.lower(), weights[-1], args.seeds))
            said["verdict"][found.verdict] += 1
            reasons.update(found.why)
            if len(found.why) == 1:
                alone.update(found.why)
            fits = {k: getattr(found, k) for k in planted}
            for k, fit in fits.items():
                said[k][rating.says(fit)] += 1
            means.append([f.mean for f in fits.values()])
            halves.append([(f.high - f.low) / 2 for f in fits.values()])
            covered.append([f.low <= planted[k] <= f.high for k, f in fits.items()])
        print(f"true slope {truth:g}: rating error sd {np.mean(error):.1f}")
        for k, mean, half, cover in zip(planted, np.mean(means, 0), np.median(halves, 0), np.mean(covered, 0)):
            words = ", ".join(f"{w} {v / args.trials:.2f}" for w, v in said[k].items())
            print(f"  {k}: planted {planted[k]:.0f}, mean found {mean:.0f}, half-width {half:.0f}, covers {cover:.2f}; {words}")
        print("  verdict: " + ", ".join(f"{w} {v / args.trials:.3f}" for w, v in said["verdict"].items()))
        for reason, count in reasons.most_common():
            print(f"  {reason}: {count / args.trials:.3f} (alone {alone[reason] / args.trials:.3f})")


def coverage(args: argparse.Namespace) -> None:
    """How often the interval of ``rating.rate`` holds the truth: 20 players between -300 and 500 Elo and
    the anchor, each kingdom moving each player by its own ``--kingdom-spread`` Elo. The truth is the rating
    over 20,000 such kingdoms, which that spread pulls together."""
    rng = np.random.default_rng(args.seed)
    true = np.append(np.linspace(-300, 500, 20), 0.0)
    names = (*(f"p{i}" for i in range(20)), rating.ANCHOR)
    for spread in (0.0, args.kingdom_spread):

        def chances(count: int) -> np.ndarray:
            r = (true + spread * rng.normal(size=(count, len(true)))) / rating.ELO
            return 1 / (1 + np.exp(r[:, None] - r[:, :, None]))

        meet = rating.matchups(true)
        many = np.mean([chances(1000) for _ in range(20)], (0, 1))
        target = rating.bradley_terry(many * meet * 1e6, meet * 1e6)[0] * rating.ELO
        hits, halves = [], []
        for _ in range(args.trials):
            table, p = rating.Results(names, "new_sets"), chances(100)
            for i, j in np.argwhere(np.triu(meet)):
                pairs = max(1, round(meet[i, j] * args.games / 32))
                at = rng.choice(100, min(pairs, 100), replace=False)
                won = rng.binomial(2, p[at, i, j]) / 2
                names_ = tuple(table.kingdoms[k] for k in at)
                table.add(names[i], names[j], evaluation.Report(len(at), won.mean(), 0, 1, 0, None, names_, tuple(won)))
            got = rating.rate(table)
            hits.append(((got.low <= target - target[-1]) & (target - target[-1] <= got.high))[:-1])
            halves.append((got.high - got.low)[:-1] / 2)
        print(f"{args.games} games a player, kingdom spread {spread:g} Elo: half-width {np.median(halves):.0f}, "
              f"covers {np.mean(hits):.3f} of {np.size(hits)}")  # fmt: skip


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
        tokenize(obs, mask)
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
        unseen = CARDS + 1 - len(kingdoms.BASE) - len(kingdoms.BASICS)  # card vectors no base game reads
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
    all_rows = tokenize(np.concatenate([o for o, _ in kept]), np.concatenate([m for _, m in kept]))
    model = network(args.size, args.seed, args.device)
    optimizer = torch.optim.AdamW(model.parameters(), 1e-4)
    print(f"size {args.size}, {args.device}, {all_rows.card.shape[1]} card rows, {all_rows.action.shape[1]} actions")
    for n in (64, 256, 1024, 4096):
        t = type(all_rows)(*(np.ascontiguousarray(a[:n]) for a in all_rows))

        def answer() -> None:
            with torch.no_grad():
                out = model(net.to_torch(t, args.device))
                torch.cat([out.policy.flatten(), out.value()]).cpu()

        def learn() -> None:
            out = model(net.to_torch(t, args.device))
            loss = -out.policy[:, 0].mean() + torch.nn.functional.binary_cross_entropy_with_logits(out.win, torch.ones_like(out.win))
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


def split(args: argparse.Namespace) -> None:
    """Where the time of one run of way A goes, by timing the parts the run itself calls. The first
    third of the updates is left out: the device sees its shapes for the first time there."""
    import torch

    from dominion.selfplay import loop, run

    spent: Counter[str] = Counter()

    def timed(name: str, call):
        def wrapped(*a, **k):
            start = time.perf_counter()
            try:
                return call(*a, **k)
            finally:
                spent[name] += time.perf_counter() - start

        return wrapped

    one = run.Run(run.Config(args.size, args.seed, rows=args.rows), args.device)
    if args.weights:
        one.net.load_state_dict(torch.load(args.weights, map_location=args.device))
    loop.tokenize = timed("tokens", loop.tokenize)
    one.player.answer = timed("answer", one.player.answer)
    one.collector._env.step = timed("engine", one.collector._env.step)
    one.collector._deal = timed("new games", one.collector._deal)
    one.learner.learn = timed("update", one.learner.learn)
    lines = []
    for i in range(args.updates):
        before, seconds, decisions = Counter(spent), one.seconds, one.decisions
        one.update()
        if i >= args.updates // 3:
            parts = {k: v - before[k] for k, v in spent.items()}
            lines.append(parts | {"all": one.seconds - seconds, "decisions": one.decisions - decisions})
    n = sum(x["decisions"] for x in lines)
    parts = {k: 1e6 * sum(x[k] for x in lines) / n for k in (*spent, "all")}
    parts["the rest"] = 2 * parts["all"] - sum(parts.values())
    each = [1e6 * x["all"] / x["decisions"] for x in lines]
    print(f"{args.size} on {args.device}, {args.rows} games side by side, load {os.getloadavg()[0]:.0f}: us a decision, {len(lines)} updates of {n / len(lines):,.0f}")
    print(", ".join(f"{k} {v:.1f}" for k, v in parts.items()), f"(by update {min(each):.1f} to {max(each):.1f})")


# Microseconds, from ``engine``, ``search`` and ``speed --device mps`` (M4 Max, shared; the tokens and the
# network 2026-12-24, the rest 2026-12-23).
ENGINE_US, TOKENS_US, DEAL_US, DEPTH, PYTHON_TREE_US = 4.42, 3.53, 2.20, 1.84, 33.8
ANSWER = {"xxs": 143_856, "xs": 146_649, "s": 141_287, "m": 38_250, "l": 15_363}  # rows a second, the best batch up to 1,024
LEARN = {"xxs": 114_344, "xs": 93_924, "s": 39_058, "m": 11_752, "l": 2_912}  # rows a second, batch of 1,024
TREE_THREADS = 8  # assumed, of a tree in Rust


RUST_TREE_US = (DEAL_US + (DEPTH + 1) * ENGINE_US) / TREE_THREADS


def decision_us(way: str, size: str, simulations: int, tree: float = RUST_TREE_US) -> float:
    """Microseconds a decision of way A or B, estimated by adding the measured parts one after another."""
    leaf = 1e6 / ANSWER[size] + TOKENS_US
    return ENGINE_US + 2e6 / LEARN[size] + (leaf if way == "A" else simulations * (leaf + tree))


def cost(args: argparse.Namespace) -> None:
    """Hours of each way on this machine."""
    print(f"tree a simulation: Python {PYTHON_TREE_US:.1f} us, Rust estimated {RUST_TREE_US:.1f} us")
    for way in ("A", "B", "B, tree in Python"):
        for size in ANSWER:
            us = decision_us(way[0], size, args.simulations, PYTHON_TREE_US if "Python" in way else RUST_TREE_US)
            hours = " ".join(f"{d}M {us * d / 3600:.2f} h" for d in (10, 64, 100, 1000))
            print(f"{way}, {size}: {us:.0f} us a decision, {hours}")


class Node:
    __slots__ = ("actions", "actor", "prior", "total", "visits")

    def __init__(self, actor: int, actions: np.ndarray):
        self.actor, self.actions = actor, actions
        self.prior = np.full(len(actions), 1 / len(actions))
        self.visits, self.total = np.zeros(len(actions)), np.zeros(len(actions))


def search(args: argparse.Namespace) -> None:
    """A tree in Python over real positions with values of 0: what the tree costs when the network
    costs nothing, and how far it sees. A node is the acting player's own row. Its priors are even, or
    ``--sharp`` of them on the act of BigMoneyGreening, as a trained network's are on its own."""
    names = drawn(16, args.seed)
    policy, rng = Uniform(args.seed), np.random.default_rng(args.seed)
    bot = BigMoneyGreening(args.seed)
    simulations = depths = reached = roots = nodes = shuffled = answered = seen_shuffle = seen_answer = 0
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
            root, deck, cards, turn = None, None, None, 0
            while not game.over:
                actor = game.decision[0]
                obs, mask = game.observe(actor)
                own = obs if root in (None, actor) else game.observe(root)[0]
                if root is None:
                    root, deck = actor, layout.ZONES.index(f"deck{actor}")
                    first_turn, own_turn = int(layout.get(obs, "turn_number")), int(layout.get(obs, "turn_player")) == actor
                turn, now = int(layout.get(obs, "turn_number")), int(layout.get(own, "size")[deck])
                cards = [*(cards or []), now]
                key = obs.tobytes()
                node = tree.get(key)
                if node is None:
                    tree[key] = node = Node(actor, np.flatnonzero(mask))
                    if args.sharp:
                        node.prior *= 1 - args.sharp
                        node.prior[node.actions == bot(obs[None], mask[None])[0]] += args.sharp
                    break
                q = np.divide(node.total, node.visits, out=np.zeros_like(node.total), where=node.visits > 0)
                i = int(np.argmax(q + 1.25 * node.prior * np.sqrt(node.visits.sum() + 1) / (1 + node.visits)))
                path.append((node, i))
                game.step(int(node.actions[i]))
            for node, i in path:
                node.visits[i] += 1
            depths += len(path)
            over = game.over or turn >= first_turn + (2 if own_turn else 3)
            again = any(b > a for a, b in zip(cards, cards[1:]))
            shuffled, answered = shuffled + again, answered + over
            any_shuffle, any_answer = (again, over) if s == 0 else (any_shuffle or again, any_answer or over)
        seen_shuffle, seen_answer = seen_shuffle + any_shuffle, seen_answer + any_answer
        spent += time.perf_counter() - a
        first = tree[b.obs[0].tobytes()]
        reached += (first.visits > 0).sum() / len(first.actions)
        simulations += args.simulations
        nodes += len(tree)
        roots += 1
    print(f"{roots} roots, {args.simulations} simulations each: {1e6 * spent / simulations:.1f} us a simulation, "
          f"mean depth {depths / simulations:.2f}, nodes a root {nodes / roots:.1f}, "
          f"root actions tried {reached / roots:.2f}; past the own next shuffle {shuffled / simulations:.3f} of the simulations, "
          f"in {seen_shuffle / roots:.2f} of the roots; past the other player's next turn {answered / simulations:.3f}, in {seen_answer / roots:.2f}")  # fmt: skip


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("what", choices=("ends", "pairs", "ladder", "coverage", "sizes", "engine", "speed", "split", "cost", "search"))
    parser.add_argument("--player", choices=("uniform", "untrained", "money", "smithy"), default="uniform")
    parser.add_argument("--games", type=int, default=512)
    parser.add_argument("--kingdoms", type=int, default=64)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--seeds", type=int, default=3)
    parser.add_argument("--sizes", default="xxs,xs,s,m,l")
    parser.add_argument("--noise", type=float, default=40)
    parser.add_argument("--rough", type=float, default=0, help="error in Elo of the ratings that ladder matches players by")
    parser.add_argument("--kingdom-spread", type=float, default=100)
    parser.add_argument("--slopes", type=float, nargs="+", default=(0, 50, 100, 200))
    parser.add_argument("--play-slope", type=float)
    parser.add_argument("--stop-after", type=int, choices=range(1, 5), default=4)
    parser.add_argument("--behind", type=float, nargs=5, default=(0,) * 5, help="Elo, by checkpoint")
    parser.add_argument("--low-seed", type=float, default=0, help="Elo")
    parser.add_argument("--way", choices=("A", "B"), default="A")
    parser.add_argument("--trials", type=int, default=200)
    parser.add_argument("--seconds", type=float, default=10)
    parser.add_argument("--simulations", type=int, default=32)
    parser.add_argument("--sharp", type=float, default=0.0, help="share of a prior on one act, for search")
    parser.add_argument("--device", default="cpu")
    parser.add_argument("--size", default="xs")
    parser.add_argument("--rows", type=int, default=1024)
    parser.add_argument("--updates", type=int, default=12)
    parser.add_argument("--weights", help="of a run, for games as it plays them")
    args = parser.parse_args()
    {"ends": ends, "pairs": pairs, "ladder": ladder, "coverage": coverage, "sizes": sizes, "engine": engine, "speed": speed, "split": split, "cost": cost, "search": search}[args.what](args)


if __name__ == "__main__":
    main()
