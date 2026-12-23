"""Plays ahead on a solitaire task (``dominion.learn.search``) and teaches a network what the
search chose.

    uv run --locked --group learn python examples/search_solitaire.py play \\
        --checkpoint runs/base-fg/checkpoint.pt --form all --games 200 --out runs/search-fg
    uv run --locked --group learn python examples/search_solitaire.py learn \\
        --checkpoint runs/base-fg/checkpoint.pt --out runs/taught-fg-1 runs/data-fg-1

``play`` writes ``log.npz`` (every searched decision) and ``result.json`` into ``--out``. The same
command goes on from the log of a run that stopped, whether ``--minutes`` or a kill stopped it.
``--form none`` is the base player alone. ``report`` prints runs side by side, each beside the
first of its kingdom, seed and goal, game by game. ``show`` prints searched decisions that had a given card among the choices.
``learn`` fits the checkpoint's network to the decisions of runs: cross-entropy against the
search's choices and the value head against the returns of those games, and writes
``checkpoint.pt``, which ``play`` and ``train_solitaire.py --init-from`` read.
"""

from __future__ import annotations

import argparse
import collections
import dataclasses
import json
import os
import time
from pathlib import Path

import numpy as np
import torch

from dominion import STOP, card_name
from dominion.learn.imitate import Examples, Imitation, fit
from dominion.learn.net import NetConfig, PolicyValueNet
from dominion.learn.ppo import Config, Trainer
from dominion.learn.search import FORMS, PLAYERS, Log, Settings, Verdict, net_player, play
from dominion.policies import choice_of
from dominion.solitaire import SETS

_SAVE_SECONDS = 120


def arguments() -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--threads", type=int, default=1, help="torch threads")
    commands = p.add_subparsers(dest="command", required=True)

    c = commands.add_parser("play")
    c.add_argument("--checkpoint", type=Path, required=True)
    c.add_argument("--kingdom", choices=tuple(SETS), default="First Game")
    c.add_argument("--goal", type=int, default=1)
    c.add_argument("--player", choices=PLAYERS, default="greedy", help="the base player")
    c.add_argument("--form", choices=FORMS, required=True, help="which decisions are searched")
    c.add_argument("--seed", type=int, default=10002, help="of the games")
    c.add_argument("--search-seed", type=int, default=0, help="of the samples and the base player's draws")
    c.add_argument("--games", type=int, default=200)
    c.add_argument("--first", type=int, default=Settings.first, help="samples per choice in the first round")
    c.add_argument("--most", type=int, default=Settings.most, help="samples of the choices that stay")
    c.add_argument("--rows", type=int, default=32, help="games searched side by side")
    c.add_argument("--minutes", type=float, default=600.0, help="stops after these, to be resumed")
    c.add_argument("--out", type=Path, required=True)

    c = commands.add_parser("report")
    c.add_argument("runs", type=Path, nargs="+")

    c = commands.add_parser("show")
    c.add_argument("run", type=Path)
    c.add_argument("--card", required=True)
    c.add_argument("--n", type=int, default=10)

    c = commands.add_parser("learn")
    c.add_argument("runs", type=Path, nargs="+", help="play outputs whose decisions are learned")
    c.add_argument("--checkpoint", type=Path, required=True, help="the network the fit starts from")
    c.add_argument("--epochs", type=int, default=Imitation.epochs)
    c.add_argument("--minibatch", type=int, default=Imitation.minibatch)
    c.add_argument("--lr", type=float, default=Imitation.lr)
    c.add_argument("--seed", type=int, default=1)
    c.add_argument("--out", type=Path, required=True)
    return p.parse_args()


def load(path: Path) -> tuple[Config, PolicyValueNet]:
    data = torch.load(path, weights_only=True)
    saved = json.loads(data["config"])
    # A run's settings that this version of the learner does not have do not change what its
    # network computes, its value's unit or its bonus, which is all that is read here.
    known = {f.name for f in dataclasses.fields(Config)}
    config = Config(
        **{k: v for k, v in saved.items() if k in known}
        | {"kingdom": tuple(saved["kingdom"]), "net": NetConfig(**saved["net"])}
    )
    model = PolicyValueNet(config.net)
    model.load_state_dict(data["model"])
    return config, model


def save(out: Path, log: Log) -> None:
    meta = {"turns": log.turns, "buys": log.buys, "stats": log.stats}
    temporary = out / "log.tmp.npz"
    np.savez_compressed(temporary, meta=np.array(json.dumps(meta)), **log.arrays())
    os.replace(temporary, out / "log.npz")


def read(run: Path) -> tuple[dict, dict]:
    with np.load(run / "log.npz") as data:
        arrays = {name: data[name] for name in data.files}
    return arrays, json.loads(str(arrays.pop("meta")))


def resumed(run: Path) -> Log:
    log = Log()
    if (run / "log.npz").exists():
        a, meta = read(run)
        for i, (game, number) in enumerate(zip(a["game"].tolist(), a["number"].tolist())):
            actions = np.flatnonzero(a["mask"][i])
            verdict = Verdict(int(a["action"][i]), actions, a["mean"][i, actions], a["samples"][i, actions])
            log.decisions[game, number] = (a["obs"][i], a["mask"][i], verdict.choice, int(a["turn"][i]), verdict)
        log.stats = meta["stats"]
    return log


def named(action: int, kingdom: str) -> str:
    cards = (*SETS[kingdom], "Copper", "Silver", "Gold", "Estate", "Duchy", "Province", "Curse")
    names = {choice_of(n): n for n in cards}
    return "stop" if action == STOP else names.get(action, f"action {action}")


def run_play(args: argparse.Namespace) -> None:
    args.out.mkdir(parents=True, exist_ok=True)
    settings = Settings(args.goal, args.first, args.most)
    given = {name: str(value) if isinstance(value, Path) else value for name, value in vars(args).items()}
    del given["minutes"], given["command"], given["threads"], given["out"]
    recorded = args.out / "arguments.json"
    if recorded.exists() and json.loads(recorded.read_text()) != given:
        raise SystemExit(f"{args.out} is of a run with other arguments: {recorded.read_text()}")
    recorded.write_text(json.dumps(given))
    _, model = load(args.checkpoint)
    log = resumed(args.out)
    seconds: dict = {}
    player = net_player(model, args.player, seconds)
    before = log.stats.get("seconds", 0.0)
    start = saved = time.perf_counter()

    def step_done(log: Log) -> bool:
        nonlocal saved
        now = time.perf_counter()
        log.stats["seconds"] = before + now - start
        stop = now - start > 60 * args.minutes
        if now - saved > _SAVE_SECONDS or stop:
            save(args.out, log)
            saved = now
            print(
                f"{now - start:.0f} s: {len(log.turns)}/{args.games} games, {len(log.decisions)} searched "
                f"decisions, {log.stats.get('playouts', 0)} playouts",
                flush=True,
            )
        return stop

    held = dict(log.stats)
    play(
        player, SETS[args.kingdom], args.seed, args.games, args.form, settings,
        log, args.rows, args.search_seed, step_done,
    )  # fmt: skip
    for name, value in seconds.items():
        log.stats[name] = held.get(name, 0) + value
    log.stats["seconds"] = before + time.perf_counter() - start
    save(args.out, log)
    if len(log.turns) < args.games:
        print(f"stopped at {len(log.turns)}/{args.games} games; the same command goes on")
        return
    turns = np.array([log.turns[g] for g in range(args.games)], float)
    bought = collections.Counter(named(a, args.kingdom) for g in log.turns for a in log.buys[g])
    m = len(log.decisions)
    result = {
        **given,
        "mean": turns.mean(),
        "stderr": turns.std(ddof=1) / np.sqrt(len(turns)),
        "turns": [int(t) for t in turns],
        "buys": {name: round(count / args.games, 3) for name, count in bought.most_common()},
        "decisions": m,
        "playouts": log.stats.get("playouts", 0),
        "seconds_a_game": log.stats["seconds"] / args.games,
        "stats": log.stats,
    }
    (args.out / "result.json").write_text(json.dumps(result))
    shown = {k: v for k, v in result.items() if k not in ("turns", "stats")}
    print(json.dumps(shown))
    print("stats", {k: round(v, 1) for k, v in log.stats.items()})


def report(args: argparse.Namespace) -> None:
    references: dict[tuple[str, int, int], np.ndarray] = {}
    for run in args.runs:
        r = json.loads((run / "result.json").read_text())
        turns = np.array(r["turns"], float)
        line = (
            f"{run.name:24} {r['kingdom']:13} {r['player']:14} {r['form']:4} games {r['games']} "
            f"seed {r['seed']} mean {r['mean']:.2f} se {r['stderr']:.2f}"
        )
        # Game k of a kingdom, seed and goal deals the same shuffles in every run.
        first = references.setdefault((r["kingdom"], r["seed"], r["goal"]), turns)
        if first is not turns:
            n = min(len(first), len(turns))
            d = turns[:n] - first[:n]
            line += f" minus first {d.mean():+.2f} (paired se {d.std(ddof=1) / np.sqrt(n):.2f}, {n} games)"
        playouts = r["playouts"] / max(r["decisions"], 1)
        kingdom = {k: v for k, v in r["buys"].items() if k in SETS[r["kingdom"]]}
        print(f"{line} | playouts a decision {playouts:.0f}, s a game {r['seconds_a_game']:.2f} | buys {kingdom}")


def show(args: argparse.Namespace) -> None:
    given = json.loads((args.run / "arguments.json").read_text())
    a, _ = read(args.run)
    action = choice_of(args.card)
    tried = np.flatnonzero(a["samples"][:, action] > 0)
    step = max(len(tried) // args.n, 1)
    print(f"{len(tried)} searched decisions had {args.card}; chosen in {(a['action'][tried] == action).sum()}")
    best = np.nanmin(a["mean"][tried], axis=1)
    top = a["samples"][tried].max(axis=1)
    finalist = a["samples"][tried, action] == top
    gap = a["mean"][tried, action] - best
    print(f"{args.card} stayed to the last round in {finalist.sum()}; its mean minus the lowest mean: "
          f"{gap.mean():+.2f} over all, {gap[finalist].mean() if finalist.any() else float('nan'):+.2f} as a finalist")
    for i in tried[::step][: args.n]:
        legal = np.flatnonzero(a["mask"][i])
        order = legal[np.argsort(a["mean"][i, legal])]
        said = ", ".join(f"{named(int(x), given['kingdom'])} {a['mean'][i, x]:.2f}/{a['samples'][i, x]}" for x in order)
        print(f"game {a['game'][i]} turn {a['turn'][i]} chose {named(int(a['action'][i]), given['kingdom'])}: {said}")


def learn(args: argparse.Namespace) -> None:
    config, model = load(args.checkpoint)
    potential = Trainer(config).potential
    parts = []
    for run in args.runs:
        a, meta = read(run)
        turns = np.array([meta["turns"][str(g)] for g in a["game"].tolist()], np.float32)
        since = np.where(a["number"] == 0, 0, a["turn"])
        returns = -(turns - since).astype(np.float32) - potential(a["obs"])
        parts.append(Examples(a["obs"], a["mask"], a["action"], returns.astype(np.float32)))
    examples = Examples.concat(parts)
    settings = Imitation(epochs=args.epochs, minibatch=args.minibatch, lr=args.lr)
    optimizer = torch.optim.Adam(model.parameters(), lr=args.lr)
    generator = torch.Generator().manual_seed(args.seed)
    measured = fit(model, optimizer, examples, settings, config.value_scale, generator)
    args.out.mkdir(parents=True, exist_ok=True)
    data = {"config": json.dumps(dataclasses.asdict(config)), "model": model.state_dict()}
    torch.save(data, args.out / "checkpoint.pt")
    print(f"fitted {len(examples)} decisions of {len(args.runs)} runs: {measured}")


def main() -> None:
    args = arguments()
    torch.set_num_threads(args.threads)
    {"play": run_play, "report": report, "show": show, "learn": learn}[args.command](args)


if __name__ == "__main__":
    main()
