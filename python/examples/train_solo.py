"""Trains one large network on one-player games (``dominion.selfplay.solo``) and watches itself.

    uv run --locked --group learn python examples/train_solo.py --out DIR [--hours 24]
    uv run --locked --group learn python examples/train_solo.py --out DIR --baselines
    uv run --locked --group learn python examples/train_solo.py --out DIR --report

``DIR`` holds ``updates.jsonl`` (a line per update), ``evals.jsonl`` (a line per evaluation),
``last.pt`` (everything needed to go on), ``best.pt`` and ``at-*.pt`` (weights), ``status.txt`` (the
latest state in a line) and, once the run is over, ``done.json`` with the reason. The same command goes
on from ``last.pt``; games in progress are dealt anew then.

The stop rule, fixed before the run: at an evaluation, end when a loss is not finite; or when the turns
of the held-out kingdoms (mean of greedy and drawn play) have not come down by ``BETTER`` for ``PATIENCE``
decisions, at least ``LEAST`` were made and the entropy is under ``LOW``.

``--pause HHMM-HHMM,...`` and ``--battery FILE`` say when to stand still.
"""

from __future__ import annotations

import argparse
import collections
import dataclasses
import json
import math
import os
import time
from pathlib import Path

import numpy as np
import torch

from dominion import FIRST_CARD, STOP, card_name, layout
from dominion.bots import BigMilitia, BigMoneyRule, BigSmithy
from dominion.evolved import bot_of
from dominion.selfplay import effects
from dominion.selfplay.net import EntityTransformer, NetConfig
from dominion.selfplay.opponents import ChapelMoney, DoubleWitch, VillageSmithy
from dominion.selfplay.solo import FIRST_GAME, Ended, Games, Spec, evaluate, held_out, summary, training
from dominion.selfplay.solo_learn import Collector, Learner, Settings, policy_of

BETTER, PATIENCE, LEAST, LOW = 0.1, 15_000_000, 20_000_000, 0.35
EVAL_EVERY = 1_000_000  # decisions
KEEP_EVERY = 10_000_000


class Pause:
    def __init__(self, windows: str, battery: Path | None, say):
        self.windows = [tuple(int(x[:2]) * 60 + int(x[2:]) for x in w.split("-")) for w in windows.split(",") if w]
        self.battery, self.say, self.next, self.seconds = battery, say, 0.0, 0.0

    def reason(self) -> str:
        now = time.localtime()
        minute = now.tm_hour * 60 + now.tm_min
        if any(a <= minute < b for a, b in self.windows):
            return "hours of the stock system"
        if self.battery and self.battery.exists():
            words = self.battery.read_text().split()
            if len(words) < 2 or words[1] != "normal" or int(words[0]) < 30:
                return "battery: " + " ".join(words)
        return ""

    def __call__(self) -> None:
        if time.time() < self.next:
            return
        while why := self.reason():
            self.say(f"paused, {why}")
            time.sleep(20)
            self.seconds += 20
        self.next = time.time() + 10


def specs(games: int = 2, first: int = 100) -> tuple[list[Spec], list[Spec]]:
    return (
        [Spec(k, 1_000_000 + 1000 * i + g) for i, k in enumerate(held_out()) for g in range(games)],
        [Spec(FIRST_GAME, 2_000_000 + g) for g in range(first)],
    )


def cards(ended: list[Ended]) -> dict:
    """By card: copies gained and plays a game, over the games whose kingdom has it (basic cards: all)."""
    out = {}
    names = sorted({c for e in ended for c in e.spec.kingdom})
    for name in ("Copper", "Silver", "Gold", "Estate", "Duchy", *names):
        n = [e for e in ended if name in e.spec.kingdom or name not in names]
        gained = sum(m for e in n for c, m in e.gained.items() if card_name(c) == name)
        played = sum(m for e in n for c, m in e.played.items() if card_name(c) == name)
        out[name] = [len(n), round(gained / len(n), 3), round(played / len(n), 3)]
    return out


def evaluation(net, wait) -> dict:
    out = {}
    for name, games in zip(("held", "first"), specs()):
        for how in ("greedy", "drawn"):
            policy = policy_of(net, np.random.default_rng(5) if how == "drawn" else None)
            ended = evaluate(policy, games, wait=wait)
            out[f"{name}_{how}"] = {**summary(ended), "cards": cards(ended)}
    return out


def describe(action: int) -> str:
    return "Stop" if action == STOP else card_name(action - FIRST_CARD) if action >= FIRST_CARD else f"mode {action}"


def told(net, spec: Spec) -> list[str]:
    """One greedy game, a line a turn."""
    games, policy, lines, turn = Games(iter([spec]), 1), policy_of(net), [], 0
    while True:
        end = None
        if len(games.rows):
            obs = games.obs
            now = (int(layout.get(obs, "turn_number")[0]) + 1) // 2
            if now != turn:
                turn = now
                hand = layout.get(obs, "known")[0, layout.ZONES.index("hand0")]
                held = ", ".join(f"{n} {card_name(int(c))}" for c, n in zip(layout.get(obs, "card")[0], hand) if n)
                lines.append(f"T{turn} [{held}]")
            action = policy(obs, games.mask)
            kind, asker = int(layout.get(obs, "asker_kind")[0]), int(layout.get(obs, "asker")[0])
            who = layout.PHASES[asker] if kind == 0 else card_name(asker) if kind == 1 else "?"
            coins = f" ${int(layout.get(obs, 'turn_coins')[0])}" if who == "buy" else ""
            lines[-1] += f" | {who}{coins}: {describe(int(action[0]))}"
            end = games.step(action)
        else:
            end = games.step(np.zeros(0, np.int64))
        if end:
            e = end[0][1]
            deck = ", ".join(f"{n} {card_name(c)}" for c, n in e.owned.items())
            return [*lines, f"end: turns {e.turns}, reached {e.reached}, deck {e.deck} ({deck}), trashed {e.trashed}, bonus {e.bonus.total():.2f}"]


def baselines(out: Path) -> None:
    held, first = specs()
    bots = {b.__name__: b(1) for b in (BigMoneyRule, BigSmithy, BigMilitia, DoubleWitch, ChapelMoney, VillageSmithy)}
    result = {}
    for name, bot in bots.items():
        result[name] = {"held": [e.turns for e in evaluate(bot, held)], "first": [e.turns for e in evaluate(bot, first)]}
    result["evolved"] = {"first": [e.turns for e in evaluate(bot_of("First Game", 1), first)]}
    (out / "baselines.json").write_text(json.dumps(result))
    for name, sets in result.items():
        print(name, {k: (round(float(np.mean(v)), 2), round(float(np.std(v)), 2), len(v)) for k, v in sets.items()})
    best = np.min([np.array(r["held"]).reshape(-1, 2).mean(1) for r in result.values() if "held" in r], 0)
    print("best fixed bot of each held-out kingdom (chosen on these games)", round(float(best.mean()), 2))


def append(path: Path, entry: dict) -> None:
    clean = {k: None if isinstance(v, float) and not math.isfinite(v) else v for k, v in entry.items()}
    with path.open("a") as f:
        f.write(json.dumps(clean) + "\n")


def save(path: Path, data: dict) -> None:
    torch.save(data, path.with_suffix(".tmp"))
    os.replace(path.with_suffix(".tmp"), path)


def flat(prefix: str, ended) -> dict:
    return {f"{prefix}_{k}": round(v, 4) for k, v in summary(list(ended)).items()} if ended else {}


def run(args: argparse.Namespace, net: EntityTransformer, config: dict) -> None:
    out, settings = args.out, Settings(**config["settings"])

    def say(words: str) -> None:
        (out / "status.txt").write_text(f"{time.strftime('%m-%d %H:%M')} {words}\n")

    learner, state = Learner(net, settings), {
        "update": 0, "decisions": 0, "games": 0, "begun": time.time(), "paused": 0.0, "resumed": 0,
        "best": 1e9, "best_at": 0, "eval_at": 0, "kept_at": 0,
    }  # fmt: skip
    if (out / "last.pt").exists():
        data = torch.load(out / "last.pt", weights_only=True, map_location=args.device)
        if json.loads(data["config"]) != config:
            raise SystemExit(f"{out}/last.pt was trained with {data['config']}")
        net.load_state_dict(data["net"])
        learner.optimizer.load_state_dict(data["optimizer"])
        state = json.loads(data["state"])
        learner.steps = data["steps"]
        state["resumed"] += 1
        for name in ("updates.jsonl", "evals.jsonl"):  # lines logged after the state now taken up
            if (out / name).exists():
                lines = [x for x in (out / name).read_text().splitlines() if json.loads(x)["update"] <= state["update"]]
                (out / name).write_text("".join(x + "\n" for x in lines))
    seed = [args.seed, state["resumed"]]
    torch.manual_seed(args.seed * 1000 + state["resumed"])
    wait = Pause(args.pause, args.battery, say)
    wait.seconds = state["paused"]
    only = FIRST_GAME if args.only == "First Game" else tuple(sorted(args.only.split(","))) if args.only else None
    source = training(np.random.default_rng([*seed, 1]), settings.exploring, only)
    collector = Collector(Games(source, settings.rows), net, settings, np.random.default_rng([*seed, 2]))
    recent = {"policy": collections.deque(maxlen=100), "plan": collections.deque(maxlen=100)}
    since: dict[str, list[Ended]] = {"policy": [], "plan": []}

    def evaluated(entropy: float, finite: bool) -> str:
        """Logs an evaluation, saves, and says why to stop, if so."""
        said = evaluation(net, wait)
        turns = (said["held_greedy"]["turns"] + said["held_drawn"]["turns"]) / 2
        if turns < state["best"] - BETTER:
            state["best"], state["best_at"] = turns, state["decisions"]
            save(out / "best.pt", {"net": net.state_dict(), "config": json.dumps(config)})
        trained = {k: cards(v) for k, v in since.items() if v}
        append(out / "evals.jsonl", {
            "update": state["update"], "decisions": state["decisions"], "games": state["games"],
            "hours": round((time.time() - state["begun"]) / 3600, 3), "paused_hours": round(wait.seconds / 3600, 3),
            "entropy": entropy, "best": state["best"], "best_at": state["best_at"], **said, "trained": trained,
        })  # fmt: skip
        for games in since.values():
            games.clear()
        state["paused"] = wait.seconds
        if state["decisions"] - state["kept_at"] >= KEEP_EVERY:
            state["kept_at"] = state["decisions"]
            save(out / f"at-{state['decisions'] // 1_000_000}M.pt", {"net": net.state_dict(), "config": json.dumps(config)})
        state["eval_at"] = state["decisions"]
        if not finite:
            return "a loss is not finite"  # and last.pt stays the state before
        save(out / "last.pt", {
            "net": net.state_dict(), "optimizer": learner.optimizer.state_dict(), "steps": learner.steps,
            "state": json.dumps(state), "config": json.dumps(config),
        })  # fmt: skip
        stale = state["decisions"] - state["best_at"]
        if stale >= PATIENCE and state["decisions"] >= LEAST and entropy < LOW:
            return f"no better by {BETTER} turns for {stale} decisions at entropy {entropy:.3f}"
        if time.time() - state["begun"] >= args.hours * 3600:
            return "time"
        return ""

    why = "" if state["update"] else evaluated(9.0, True)
    entropies = collections.deque(maxlen=60)
    while not why:
        start = time.time()
        data, ended = collector.collect(wait)
        middle = time.time()
        losses = learner.learn(data)
        state["update"] += 1
        state["decisions"] += losses["learned"]
        state["games"] += len(ended)
        for e in ended:
            for kept in (recent, since):
                kept["policy" if e.spec.plan is None else "plan"].append(e)
        entropies.append(losses["entropy"])
        finite = all(math.isfinite(v) for v in losses.values())
        append(out / "updates.jsonl", {
            "update": state["update"], "steps": learner.steps, "decisions": state["decisions"], "games": state["games"],
            "time": round(time.time()), "collect_s": round(middle - start, 2), "learn_s": round(time.time() - middle, 2),
            **losses, **flat("policy", recent["policy"]), **flat("plan", recent["plan"]),
        })  # fmt: skip
        if recent["policy"]:
            p = summary(list(recent["policy"]))
            say(f"update {state['update']} games {state['games']} decisions {state['decisions']} | last 100 policy games:"
                f" turns {p['turns']:.2f} reached {p['reached']:.2f} actions/turn {p['actions_per_turn']:.2f} deck {p['deck']:.1f}"
                f" trashed {p['trashed']:.1f} | loss {losses['loss']:.3f} entropy {losses['entropy']:.3f} | best eval {state['best']:.2f}")  # fmt: skip
        late = time.time() - state["begun"] >= args.hours * 3600
        if not finite or late or state["decisions"] - state["eval_at"] >= args.eval_every:
            why = evaluated(float(np.mean(entropies)), finite)
    (out / "done.json").write_text(json.dumps({"why": why, **state}))
    say(f"done: {why}")


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--hours", type=float, default=24.0, help="of wall time since the run began, pauses included")
    p.add_argument("--width", type=int, default=384)
    p.add_argument("--layers", type=int, default=8)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--only", help="one kingdom for every training game: 'First Game', or ten names with commas")
    p.add_argument("--eval-every", type=int, default=EVAL_EVERY)
    p.add_argument("--device", default="mps" if torch.backends.mps.is_available() else "cpu")
    p.add_argument("--pause", default="0455-0700,1150-1210,1505-1532")
    p.add_argument("--battery", type=Path)
    p.add_argument("--baselines", action="store_true")
    p.add_argument("--report", action="store_true", help="greedy games of best.pt, told turn by turn")
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    if args.baselines:
        return baselines(args.out)
    torch.manual_seed(args.seed)
    net = EntityTransformer(NetConfig(args.width, args.layers, facts=True), effects.table()).to(args.device)
    if args.report:
        net.load_state_dict(torch.load(args.out / "best.pt", weights_only=True, map_location=args.device)["net"])
        held, first = specs()
        for spec in (first[0], *(held[2 * i] for i in (0, 1, 2))):
            print(", ".join(spec.kingdom), *told(net, spec), "", sep="\n")
        return None
    return run(args, net, {
        "width": args.width, "layers": args.layers, "seed": args.seed, "only": args.only,
        "settings": dataclasses.asdict(Settings()),
    })  # fmt: skip


if __name__ == "__main__":
    main()
