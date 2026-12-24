"""What a search adds to a saved network of way A (docs/design/selfplay-base.md, section 5), without training.

    uv run --group learn python bench/way_b.py match A.pt+32 A.pt --games 2000 --device mps
    uv run --group learn python bench/way_b.py regret A.pt+32 A.pt --device mps
    uv run --group learn python bench/way_b.py endings A.pt+32 A.pt --device mps
    uv run --group learn python bench/way_b.py cost A.pt+32 --device mps

A player is a file of weights, or one and the simulations of its search after a ``+``, with a ``b``
at the end when the other player's nodes choose by priors and visits alone, or the name of a fixed
bot of ``run.RIVALS``.
"""

from __future__ import annotations

import argparse
import os
import time
from dataclasses import asdict, replace
from pathlib import Path

import numpy as np
import torch

import dominion
from dominion import FIRST_CARD, STOP, card_name, card_number
from dominion.bots import BigMilitia
from dominion.selfplay import regret
from dominion.selfplay.evaluation import versus
from dominion.selfplay.kingdoms import split
from dominion.selfplay.net import SIZES, EntityTransformer
from dominion.selfplay.ppo import Sampler
from dominion.selfplay.run import RIVALS
from dominion.selfplay.search import Leaves, SearchConfig
from dominion.selfplay.tokens import CARD_NUMBERS, tokenize
from dominion.selfplay.zero import Searcher


def network(path: Path, device: str) -> EntityTransformer:
    """The network of ``path``, made as its weights say."""
    weights = torch.load(path, map_location="cpu")
    width = len(weights["norm.weight"])
    size = next(c for c in SIZES.values() if c.width == width)
    facts = weights["card_numbers.weight"].shape[1] == len(CARD_NUMBERS)
    net = EntityTransformer(replace(size, facts=facts, foresee="last_turn.weight" in weights)).to(device)
    net.load_state_dict(weights)
    return net.eval()


def player(name: str, args: argparse.Namespace):
    if name in RIVALS:
        return RIVALS[name](7)
    path, _, search = name.partition("+")
    net, rng = network(Path(path), args.device), np.random.default_rng(args.seed)
    if not search:
        return Sampler(net, rng)
    import re

    said = dict(re.findall(r"([ncetbp])([0-9.]*)", "n" + search))
    config = SearchConfig(int(said["n"]), float(said.get("c", 1.25)), blind="b" in said, paired="p" in said,
                          noise_share=float(said.get("e", 0)), noise_total=1e7)  # fmt: skip
    who, heat = Searcher(net, config, rng, args.threads), float(said.get("t", 1))
    if heat != 1:
        ask = who._evaluate

        def warmer(obs, mask):
            policy, value = ask(obs, mask)
            policy = policy ** (1 / heat)
            return Leaves(policy / policy.sum(1, keepdims=True), value)

        who._evaluate = warmer
    return who


def match(args: argparse.Namespace) -> None:
    """The first player against each other one, on kingdoms kept out of training."""
    one, *others = args.players
    for other in others:
        bot = player(other, args)
        those = [k for k in getattr(split(), args.kingdoms) if set(getattr(bot, "PLAYS", ())) <= set(k)]
        begin = time.monotonic()
        r = versus(player(one, args), bot, those, max(1, args.games // (2 * len(those))), args.seed)
        habits = " ".join(f"{k} {v:.3f}" for k, v in asdict(r.habits).items())
        print(f"{one} against {other}: {r.rate:.3f} ({r.low:.3f} to {r.high:.3f}), {2 * r.pairs} games on {len(those)} kingdoms, "
              f"capped {r.capped}; {habits}; {time.monotonic() - begin:.0f} s", flush=True)  # fmt: skip


def answers(name: str, positions: list[regret.Asked], args: argparse.Namespace) -> np.ndarray:
    """``(many, ACTIONS)``: what a player gives each action, its probabilities or its shares of visits."""
    who, out = player(name, args), []
    for at in range(0, len(positions), 1024):
        part = positions[at : at + 1024]
        tokens = tokenize(np.stack([p.obs for p in part]), np.stack([p.mask for p in part]))
        roots = argparse.Namespace(sample_game=lambda i, seed: part[i].game)
        said = who.answer(tokens, np.arange(len(part)), roots).policy
        shares = np.zeros((len(part), dominion.ACTIONS), np.float32)
        r, c = np.nonzero(tokens.action >= 0)
        shares[r, tokens.action[r, c]] = said[r, c]
        out.append(shares)
    return np.concatenate(out)


def pick(shares: np.ndarray, positions: list[regret.Asked]) -> np.ndarray:
    return np.where(np.stack([p.mask for p in positions]), shares, -1).argmax(1)


def regrets(args: argparse.Namespace) -> None:
    """At decisions of the last player's games against itself (``--rival``: against that one): what the
    choice of each player loses, by kind of decision, when the last player plays on."""
    judge = player(args.players[-1], args)
    rival = BigMilitia(7) if args.rival == "militia" else player(args.rival or args.players[-1], args)
    kingdoms = getattr(split(), args.kingdoms)
    if args.rival == "militia":
        kingdoms = [k for k in kingdoms if "Militia" in k]
    found = regret.asked(judge, rival, kingdoms, args.pairs, args.seed, args.share)
    rng, by_kind = np.random.default_rng(args.seed), {}
    for i in rng.permutation(len(found)).tolist():
        by_kind.setdefault(found[i].kind, []).append(found[i])
    print(f"{len(found)} decisions on {len(kingdoms)} kingdoms, of the games of {args.players[-1]}")
    for kind, all_ in sorted(by_kind.items(), key=lambda x: -len(x[1])):
        if len(all_) < args.least or (args.kind and kind not in args.kind):
            continue
        those = all_[: args.positions]
        shares = np.stack([answers(name, those, args) for name in args.players])
        chosen = np.stack([pick(s, those) for s in shares])
        c = regret.cost(judge, those, chosen, args.seed)
        lost = [f"{name.rpartition('/')[2]} {(c.best - own).mean():+.4f}" for name, own in zip(args.players, c.chosen)]
        gain = c.chosen[:-1] - c.chosen[-1]
        won = [f"{g.mean():+.4f} ±{1.96 * g.std(ddof=1) / len(g) ** 0.5:.4f}, other choice {(own != chosen[-1]).mean():.2f}"
               for g, own in zip(gain, chosen)]  # fmt: skip
        print(f"{kind}: {len(all_) / len(found):.3f} of the decisions, {len(those)} positions; loses {'; '.join(lost)}; "
              f"wins more than the last: {'; '.join(won)}", flush=True)  # fmt: skip
        if kind.startswith("buy") or args.cards:
            for card in args.cards or ("Village", "Smithy", "Chapel", "Witch", "Gold", "Silver", "Duchy", "Province"):
                a = FIRST_CARD + card_number(card)
                offered = np.array([p.mask[a] for p in those])
                if offered.sum() >= 5:
                    print(f"    {card}, offered {offered.sum()}: " + "; ".join(
                        f"share {s[offered, a].mean():.3f} chosen {(own[offered] == a).mean():.3f}" for s, own in zip(shares, chosen)))  # fmt: skip


def endings(args: argparse.Namespace) -> None:
    """The counted purchases of ``choices.py endings``, two turns before the turn cap, which the search sees
    and the network's row does not say."""
    import choices

    found = choices.ending_positions(args.games, args.seed)
    positions, wins = [], []
    for f, p in found:
        win = choices.purchase(p).win
        best = sorted(win.values())[::-1]
        if len(best) > 1 and best[0] - best[1] >= 0.05:
            game = f.game()
            obs, mask = game.observe(game.decision[0])[0], game.legal_mask()
            positions.append(regret.Asked("ending", game, obs, mask))
            wins.append({choices._number(c): v for c, v in win.items()})
    most = np.array([max(w.values()) for w in wins])
    points = np.array([w[max(w, key=lambda a: _points(a, p))] for w, p in zip(wins, positions)])
    hard = most - points >= 0.05
    print(f"{len(found)} positions, {len(wins)} with the best purchase 0.05 ahead, {hard.sum()} where the most points now lose 0.05")
    for name in args.players:
        shares = answers(name, positions, args)
        counted = np.zeros_like(shares, bool)
        for row, w in zip(counted, wins):
            row[list(w)] = True
        chosen = np.where(counted, shares, -1).argmax(1)
        lost = most - np.array([w[a] for w, a in zip(wins, chosen.tolist())])
        for what, those in (("all", np.ones(len(wins), bool)), ("hard", hard)):
            print(f"{name}, {what}: right {(lost[those] < 1e-9).mean():.3f}, loses {lost[those].mean():.4f}", flush=True)


def _points(action: int, p: regret.Asked) -> float:
    import choices

    owned = choices.read(p.obs).owned
    return choices.points(owned + choices.Counter([] if action == STOP else [card_name(action - FIRST_CARD)]))


COMMANDS = {"match": match, "regret": regrets, "endings": endings}


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("what", choices=COMMANDS)
    p.add_argument("players", nargs="+")
    p.add_argument("--games", type=int, default=2000)
    p.add_argument("--kingdoms", choices=("new_sets", "new_cards"), default="new_sets")
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--threads", type=int, default=2)
    p.add_argument("--device", default="cpu")
    p.add_argument("--rival", help="regret: who the last player plays against; militia for the bot that plays it")
    p.add_argument("--pairs", type=int, default=4, help="regret: pairs of games on each kingdom")
    p.add_argument("--share", type=float, default=0.1, help="regret: of the decisions of those games")
    p.add_argument("--positions", type=int, default=200, help="regret: of a kind")
    p.add_argument("--least", type=int, default=40, help="regret: a kind with fewer positions is left out")
    p.add_argument("--kind", nargs="*", help="regret: these kinds alone")
    p.add_argument("--cards", nargs="*", help="regret: how often these are chosen, for every kind")
    args = p.parse_args()
    print(f"load {os.getloadavg()[0]:.1f}, {args}")
    COMMANDS[args.what](args)


if __name__ == "__main__":
    main()
