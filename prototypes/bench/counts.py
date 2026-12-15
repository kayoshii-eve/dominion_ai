"""Counts what the uniform random agent does in the benchmark games.

Modes:
  python GAMES SEED        replays the Python bench-games loop (same seeds, same chooser)
  rust-selfcheck FILE      reads the action counts that the Rust selfcheck prints to stderr;
                           its first pass plays the same games as Rust bench-games
  rust-binding GAMES SEED  drives the Rust binding with the bench-pystep chooser
"""

import json
import random
import sys


def args_of(argv):
    games = int(argv[argv.index("--games") + 1])
    seed = int(argv[argv.index("--seed") + 1])
    return games, seed


def python(games, seed):
    from dominion_proto import cli, engine as e

    decisions = turns = capped = legal_total = possessed = 0
    possession_buys = possession_plays = bom_buys = bom_plays = 0
    for i in range(games):
        gs = cli.game_seed(seed, i)
        rnd = random.Random(gs).random
        g = e.Game(gs)
        while not g.done:
            legal = g.legal
            a = legal[int(rnd() * len(legal))]
            legal_total += len(legal)
            possessed += g.possessor >= 0
            plays_card = g.kind in (e.K_ACTION, e.K_THRONE)
            possession_plays += plays_card and a == e.POSSESSION
            bom_plays += plays_card and a == e.BAND_OF_MISFITS
            possession_buys += a == e.BUY + e.POSSESSION
            bom_buys += a == e.BUY + e.BAND_OF_MISFITS
            g.step(a)
            decisions += 1
        turns += g.total_turns
        capped += g.capped
    return {
        "games": games,
        "decisions": decisions,
        "mean_normal_turns_per_game": turns / games,
        "mean_decisions_per_game": decisions / games,
        "mean_legal_actions": legal_total / decisions,
        "capped_games": capped,
        "possession_buys": possession_buys,
        "possession_plays": possession_plays,
        "decisions_in_possessed_turns": possessed,
        "band_of_misfits_buys": bom_buys,
        "band_of_misfits_plays": bom_plays,
    }


def rust_selfcheck(path):
    with open(path) as f:
        line = next(ln for ln in f if ln.startswith("actions taken: "))
    taken = json.loads(line[len("actions taken: "):])
    return {
        "decisions": sum(taken.values()),
        "possession_buys": taken.get("buy Possession", 0),
        "possession_plays_from_hand": taken.get("play Possession", 0),
        "band_of_misfits_buys": taken.get("buy Band of Misfits", 0),
        "band_of_misfits_plays_from_hand": taken.get("play Band of Misfits", 0),
        "moat_reveals": taken.get("Reveal", 0),
    }


def rust_binding(games, seed):
    import dominion_proto as dp

    randrange = random.Random(seed).randrange
    decisions = legal_total = 0
    for i in range(games):
        g = dp.Game(dp.game_seed(seed, i))
        legal = g.legal_actions()
        while legal:
            legal_total += len(legal)
            legal = g.step(legal[randrange(len(legal))])
            decisions += 1
    return {"games": games, "decisions": decisions, "mean_legal_actions": legal_total / decisions}


def main():
    mode, rest = sys.argv[1], sys.argv[2:]
    if mode == "python":
        out = python(*args_of(rest))
    elif mode == "rust-selfcheck":
        out = rust_selfcheck(rest[0])
    elif mode == "rust-binding":
        out = rust_binding(*args_of(rest))
    else:
        sys.exit(f"unknown mode {mode}")
    print(json.dumps(out))


if __name__ == "__main__":
    main()
