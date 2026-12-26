"""Trains one-player games with practice from midgame decks (``dominion.selfplay.solo_practice``).

    python examples/train_practice.py --out DIR [--width 256 --layers 5 --hours 4]
    python examples/train_practice.py --exam WEIGHTS.pt --old WIDTH LAYERS     (a network of ``net``)
"""

import argparse
import collections
import copy
import json
import math
import time
from pathlib import Path

import numpy as np
import torch
from train_solo import Pause, append, evaluation, save

from dominion import card_number
from dominion.selfplay import effects
from dominion.selfplay.net import EntityTransformer, NetConfig
from dominion.selfplay.solo import Games, evaluate, held_out, summary
from dominion.selfplay.solo_learn import policy_of
from dominion.selfplay import effects_more, solo_power
from dominion.selfplay.kingdoms import BASE
from dominion.selfplay.solo import Spec
from dominion.selfplay.solo_practice import ACTIONS, INTRIGUE, Collector, GoalNet, Learner, Net, Settings, exam_decks, goal_games, lessons, mimic, source, mixed, trash_rule, village_first, without


def exam(net, each: int = 32, wait=lambda: None, names=ACTIONS) -> dict:
    """Of every Action: the turns that playing it saves in random decks that hold two of it."""
    policy, cards, turns = policy_of(net), {}, []
    for name, specs in exam_decks(each, names).items():
        may, may_not = evaluate(policy, specs, wait=wait), evaluate(without(policy, name), specs, wait=wait)
        gap = np.array([b.turns - a.turns for a, b in zip(may, may_not)])
        cards[name] = [round(float(gap.mean()), 2), round(float(gap.std(ddof=1) / each**0.5), 2)]
        turns += [e.turns for e in may]
    helped = [c for c, (m, se) in cards.items() if m > 2 * se and m > 0]
    return {"turns": float(np.mean(turns)), "helped": len(helped), "saved": float(np.mean([m for m, _ in cards.values()])), "cards": cards}


def by_goal(net, wait=lambda: None) -> dict:
    """The held-out kingdoms under each goal, and what was bought for it."""
    bought = ("Province", "Duchy", "Estate", "Gardens", "Gold", "Workshop", "Market", "Festival")
    out = {}
    for name, specs in goal_games().items():
        ended = evaluate(policy_of(net), specs, wait=wait)
        out[name] = {k: round(v, 3) for k, v in summary(ended).items()}
        out[name]["gained_a_turn"] = round(float(np.mean([sum(e.gained.values()) / e.turns for e in ended])), 3)
        for c in bought:
            out[name][c] = round(float(np.mean([e.gained.get(card_number(c), 0) for e in ended])), 3)
    return out


def further(net, wait=lambda: None) -> dict:
    """Held-out kingdoms with five cards of Intrigue, and the exam of its Actions."""
    ended = evaluate(policy_of(net), [Spec(k, 4_000_000 + i) for i, k in enumerate(mixed())], wait=wait)
    return {"kingdoms": summary(ended), "exam": exam(net, wait=wait, names=effects_more.PLAYED), "village_first": village_first(net, mixed())}


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--out", type=Path)
    p.add_argument("--exam", type=Path)
    p.add_argument("--old", type=int, nargs=2)
    p.add_argument("--width", type=int, default=256)
    p.add_argument("--layers", type=int, default=5)
    p.add_argument("--hours", type=float, default=4.0)
    p.add_argument("--eval-every", type=int, default=2_000_000)
    p.add_argument("--trash-rule", type=float, nargs=2, help="Settings.ruled, for the beginning of a run")
    p.add_argument("--always-rule", action="store_true", help="the trash rule from beginning to end, and in the exams")
    p.add_argument("--until", type=float, default=math.inf, help="stop at so many decisions")
    p.add_argument("--intrigue", action="store_true", help="kingdoms of the base set and Intrigue")
    p.add_argument("--goals", action="store_true", help="another goal every game, told to the network")
    p.add_argument("--goal-rows", action="store_true", help="the goal as a row of its own (GoalNet); with --goals")
    p.add_argument("--openings", type=float, default=0.0, help="share of games begun after two drawn purchases")
    p.add_argument("--fade", type=float, nargs=2, default=(1e15, 2e15), help="decisions between which the openings fade out")
    p.add_argument("--power", type=Path, help="weights of solo_power.Power: a better deck is praised at the beginning")
    p.add_argument("--power-weight", type=float, default=0.5)
    p.add_argument("--lessons", type=Path, help="a player's decisions to begin from (solo_practice.lessons)")
    p.add_argument("--start", type=Path, help="begin from these weights, learnt on the base set")
    p.add_argument("--rate", type=float, default=Settings.rate, help="learning rate")
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--pause", default="")
    p.add_argument("--battery", type=Path)
    a = p.parse_args()
    device = "mps" if torch.backends.mps.is_available() else "cpu"
    if a.exam:
        config = NetConfig(*(a.old or (a.width, a.layers)), facts=True)
        net = (EntityTransformer(config, effects.table()) if a.old else Net(config)).to(device)
        net.load_state_dict(torch.load(a.exam, weights_only=True, map_location=device)["net"])
        print(json.dumps(exam(net)))
        return
    out = a.out
    out.mkdir(parents=True, exist_ok=True)
    torch.manual_seed(a.seed)
    power = solo_power.load(a.power) if a.power else None
    settings = Settings(power=a.power_weight if a.power else 0.0, rate=a.rate, piece=2048 if a.width * a.layers < 1000 else 512, ruled=(1e15, 2e15) if a.always_rule else tuple(a.trash_rule) if a.trash_rule else None)
    config, table = NetConfig(a.width, a.layers, facts=True), effects_more.table() if a.intrigue else None
    net = (GoalNet(config, table) if a.goal_rows else Net(config, table, a.goals)).to(device)
    if a.start:
        old = torch.load(a.start, weights_only=True, map_location=device)["net"]
        net.load_state_dict(effects_more.grown(old) if a.intrigue else old)
    taught = lessons(a.lessons) if a.lessons else None
    if taught and not (out / "last.pt").exists():
        print("alike after the lessons: %.2f" % mimic(net, taught), flush=True)
    if a.always_rule:
        net.always = trash_rule
    learner, state = Learner(net, settings, taught), {"update": 0, "decisions": 0, "games": 0, "begun": time.time(), "resumed": 0, "at": 0}
    if (out / "last.pt").exists():
        d = torch.load(out / "last.pt", weights_only=True, map_location=device)
        net.load_state_dict(d["net_now"])
        learner.optimizer.load_state_dict(d["optimizer"])
        learner.mean, learner.steps, state = d["net"], d["steps"], json.loads(d["state"])
        state["resumed"] += 1

    def say(text: str) -> None:
        (out / "status.txt").write_text(f"{time.strftime('%m-%d %H:%M')} {text}\n")

    more = [a.seed] if a.seed > 1 else []
    wait, progress = Pause(a.pause, a.battery, say), [float(state["decisions"])]
    rng = np.random.default_rng([5, state["resumed"], *more])
    collector = Collector(Games(source(rng, progress, pool=(*BASE, *INTRIGUE) if a.intrigue else BASE, goals=a.goals, openings=a.openings, fade=tuple(a.fade)), settings.rows), net, settings, np.random.default_rng([6, state["resumed"], *more]), power)
    whole, practice, averaged = collections.deque(maxlen=200), collections.deque(maxlen=200), copy.deepcopy(net)

    def judged() -> None:
        averaged.load_state_dict(learner.mean)
        said, use = evaluation(averaged, wait), exam(averaged, wait=wait)
        said["village_first"] = village_first(averaged, held_out())
        if a.goals:
            said["goals"] = by_goal(averaged, wait)
        if a.intrigue:
            said["more"] = further(averaged, wait)
        append(out / "evals.jsonl", {**state, "hours": round((time.time() - state["begun"]) / 3600, 3), "exam": use, **said})
        state["at"] = state["decisions"]
        save(out / f"at-{round(state['decisions'] / 1e6)}M.pt", {"net": learner.mean})
        save(out / "last.pt", {"net": learner.mean, "net_now": net.state_dict(), "optimizer": learner.optimizer.state_dict(),
                               "steps": learner.steps, "state": json.dumps(state)})  # fmt: skip

    why = ""
    while not why:
        t0 = time.time()
        collector.seen = learner.seen = state["decisions"]
        data, ended = collector.collect(wait)
        t1 = time.time()
        said = learner.learn(data)
        state["update"] += 1
        state["decisions"] += said["learned"]
        state["games"] += len(ended)
        progress[0] = state["decisions"]
        for e in ended:
            (practice if e.spec.start else whole).append(e)
        lines = {k: {x: round(y, 3) for x, y in summary(list(v)).items()} for k, v in (("whole", whole), ("practice", practice)) if v}
        append(out / "updates.jsonl", {**state, "collect_s": round(t1 - t0, 1), "learn_s": round(time.time() - t1, 1), **said, **lines})
        w = lines.get("whole", {})
        say(f"update {state['update']} games {state['games']} decisions {state['decisions'] / 1e6:.1f}M | whole games {w.get('turns')} turns"
            f" reached {w.get('reached')} actions/turn {w.get('actions_per_turn')} trashed {w.get('trashed')} | practice reached"
            f" {lines.get('practice', {}).get('reached')} | entropy {said['entropy']:.2f} kl {said['kl']:.4f} explained {said['explained']:.2f}")  # fmt: skip
        if not all(math.isfinite(v) for v in said.values()):
            why = "a loss is not finite"
        elif time.time() - state["begun"] > a.hours * 3600:
            why = "time"
        elif state["decisions"] >= a.until:
            why = "decisions"
        if why or state["decisions"] - state["at"] >= a.eval_every:
            judged()
    (out / "done.json").write_text(json.dumps({"why": why, **state}))


if __name__ == "__main__":
    main()
