"""What way B's tree costs and how far it reaches (dominion.selfplay.tree).

    uv run python bench/search_tree.py tree --simulations 32 --threads 4 --seed 1
    uv run --group learn python bench/search_tree.py tree --net xs --device mps
    uv run python bench/search_tree.py reach --simulations 128 --player money

The roots are 256 games at a time on training kingdoms, sixteen by sixteen at a random decision of the
player's games. Without ``--net`` the priors are uniform and the values 0.
"""

from __future__ import annotations

import argparse
import os
import time

import numpy as np

import dominion
from dominion import layout
from dominion.bots import BigMoneyGreening
from dominion.policies import Uniform
from dominion.selfplay import kingdoms
from dominion.selfplay.collect import TURN_CAP
from dominion.selfplay.search import Leaves, SearchConfig
from dominion.selfplay.tree import Tree

EACH = 16
DECISIONS = {"uniform": 200, "money": 70}  # of a game, about the number a whole game has or half of it
OWN_TURNS = ((1, 5), (6, 10), (11, 20), (21, 100))


def uniform(obs: np.ndarray, mask: np.ndarray) -> Leaves:
    count = mask.sum(1)
    legal = np.arange(int(count.max())) < count[:, None]
    return Leaves((legal / count[:, None]).astype(np.float32), np.zeros(len(obs), np.float32))


def network(size: str, device: str, seed: int):
    import torch

    from dominion.selfplay import effects, net
    from dominion.selfplay.tokens import tokenize

    torch.manual_seed(seed)
    cards = np.array([dominion.card_number(c) for c in (*kingdoms.BASE, *kingdoms.BASICS)])
    model = net.EntityTransformer(net.SIZES[size], cards, effects.rows(cards)).to(device).eval()

    def evaluate(obs: np.ndarray, mask: np.ndarray) -> Leaves:
        t = tokenize(obs, mask, TURN_CAP)
        with torch.no_grad():
            out = model(net.to_torch(t, device))
            both = torch.cat([out.policy.exp(), out.value()[:, None]], 1).cpu().numpy()
        return Leaves(both[:, :-1], both[:, -1])

    return evaluate


def positions(args: argparse.Namespace):
    """Batches of ``--roots`` positions for ``--seconds``: their ``sample_game``, rows, masks and seats."""
    split, rng = kingdoms.split(), np.random.default_rng(args.seed)
    begin = time.perf_counter()
    while time.perf_counter() - begin < args.seconds:
        envs, batches = [], []
        for _ in range(args.roots // EACH):
            seed = int(rng.integers(1 << 32))
            env = dominion.VecEnv(EACH, seed, kingdoms=[split.draw(rng) for _ in range(EACH)], turn_limit=TURN_CAP)
            policy = {"uniform": Uniform, "money": BigMoneyGreening}[args.player](seed)
            b = env.reset()
            for _ in range(int(rng.integers(DECISIONS[args.player]))):
                b = env.step(policy(b.obs, b.mask), out=b)
            envs.append(env)
            batches.append(b)
        yield (lambda i, seed: envs[i // EACH].sample_game(i % EACH, seed)), *(
            np.concatenate([getattr(b, name) for b in batches]) for name in ("obs", "mask", "seat")
        )


def run(args: argparse.Namespace) -> None:
    ask = network(args.net, args.device, args.seed) if args.net else uniform
    tree = Tree(SearchConfig(simulations=args.simulations, noise_share=0), threads=args.threads)
    asked = {"s": 0.0, "calls": 0, "rows": 0}

    def evaluate(obs: np.ndarray, mask: np.ndarray) -> Leaves:
        a = time.perf_counter()
        answer = ask(obs, mask)
        asked["s"] += time.perf_counter() - a
        asked["calls"] += 1
        asked["rows"] += len(obs)
        return answer

    spent, counts, reached, own_turn, roots = 0.0, np.zeros(7), [], [], 0
    for sample, obs, mask, seat in positions(args):
        a = time.perf_counter()
        tree.run(sample, np.arange(args.roots), evaluate, args.seed)
        spent += time.perf_counter() - a
        counts += tree.counts()
        roots += args.roots
        turn = layout.get(obs, "turn_number").astype(int)
        mine = layout.get(obs, "turn_player") == seat
        one = mask.sum(1) == 1
        for i in np.flatnonzero(~one):
            r = tree.reach(int(i))
            # The opponent's next turn is over two turns after an own one, three after one of theirs.
            reached.append((r.depth, r.shuffled, r.ended or r.turns >= (2 if mine[i] else 3), r.turns >= 1 or r.ended, r.ended))
            own_turn.append((turn[i] + 1 - seat[i]) // 2)
    simulations, chosen, nodes, stopped, *ns = counts
    print(f"{args.player}, seed {args.seed}, {args.simulations} simulations, {args.threads} threads, load {os.getloadavg()[0]:.1f}: "
          f"{roots} roots, {len(reached)} searched")  # fmt: skip
    print(f"  tree {1e6 * (spent - asked['s']) / simulations:.2f} us a simulation; in the walks {sum(ns) / 1e3 / simulations:.2f} us of one core: "
          + ", ".join(f"{k} {v / 1e3 / simulations:.2f} ({v / sum(ns):.0%})" for k, v in zip(("deal", "step", "rows"), ns)))  # fmt: skip
    print(f"  mean depth {chosen / simulations:.2f}, nodes a root {nodes / len(reached):.1f}, stopped {stopped:.0f}; "
          f"network {asked['calls']} calls, {asked['rows'] / asked['calls']:.0f} rows a call, {1e6 * asked['s'] / asked['rows']:.2f} us a row; "
          f"all {1e6 * spent / simulations:.2f} us a simulation")  # fmt: skip
    if args.what == "reach":
        r, at = np.array(reached, float), np.array(own_turn)
        names = ("deepest walk", "next shuffle", "end of the opponent's next turn", "end of this turn", "end of the game")
        for low, high in ((1, 100), *OWN_TURNS):
            of = (at >= low) & (at <= high)
            if of.any():
                print(f"  own turns {low} to {high}, {of.sum()} roots: "
                      + ", ".join(f"{n} {v:.3f}" for n, v in zip(names, r[of].mean(0))))  # fmt: skip


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("what", choices=("tree", "reach"))
    parser.add_argument("--simulations", type=int, default=32)
    parser.add_argument("--roots", type=int, default=256)
    parser.add_argument("--threads", type=int, default=1)
    parser.add_argument("--player", choices=("uniform", "money"), default="uniform")
    parser.add_argument("--net")
    parser.add_argument("--device", default="cpu")
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--seconds", type=float, default=10)
    run(parser.parse_args())


if __name__ == "__main__":
    main()
