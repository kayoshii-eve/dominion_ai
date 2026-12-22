"""Trains the stage-1 learner (``dominion.learn.ppo``) on one solitaire task and records its curve.

    uv run --locked --group learn python examples/train_solitaire.py --out runs/first-game-goal2

The output directory holds ``checkpoint.pt`` (weights, optimiser, counters, configuration),
``updates.jsonl`` (one line per update) and ``curve.jsonl`` (one line per evaluation of the most
probable legal action, with the turn measures of ``dominion.solitaire_env.TurnMeter``). The same command resumes from the checkpoint; a training argument that
differs from the checkpoint's is refused. A run that was given ``--row-seed`` is resumed only with
``--row-seed``: the same number, or another to deal other games. ``--decisions`` and ``--minutes`` say when to stop,
which happens only where the environment restarts (``--minutes 0`` trains nothing).

``--buys N`` prints what the most probable legal action buys per game, over games 0 to N-1 of
``--eval-seed``.

Goals 6 and 7 are a turn with 16 coins to spend and a turn that draws the whole deck.
``--init-from`` starts a new run from the weights of another run's checkpoint, of any task; the
checkpoint records which file, by its hash. ``--money-potential``, ``--action-bonus`` and
``--action-bonus-decisions`` are the extra training rewards of ``dominion.learn.ppo``.

``--final-seed`` evaluates the trained policy once on 2,000 games of that seed against the
``smithy-pure`` rule of bench/learner_budget.py on the same seed and writes ``final.json``. Give
it a seed that chose nothing.
"""

from __future__ import annotations

import argparse
import collections
import dataclasses
import hashlib
import json
import math
import os
import sys
import time
from pathlib import Path

import torch

from dominion import STOP
from dominion.evaluate import Evaluation, compare, evaluate
from dominion.layout import FIELDS, PHASES
from dominion.learn.net import NetConfig
from dominion.learn.ppo import Config, Trainer, greedy
from dominion.policies import choice_of
from dominion.solitaire import GOALS, SETS
from dominion.solitaire_env import STRENGTH_GOALS, SolitaireEnv, TurnMeter

EVAL_ROWS = 256


def arguments() -> argparse.Namespace:
    d = Config(kingdom=(), goal=2, seed=1)
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--kingdom", choices=tuple(SETS), default="First Game")
    p.add_argument("--goal", type=int, choices=(*GOALS, *STRENGTH_GOALS), default=2)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--row-seed", type=int, help="deals other games from here on, after a run stopped on one")
    p.add_argument("--decisions", type=int, default=20_000_000)
    p.add_argument("--minutes", type=float, default=60.0, help="wall time of this invocation")
    p.add_argument("--threads", type=int, default=1, help="torch threads; 1 gives the same weights every run")
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--cap", type=int, default=d.cap)
    p.add_argument("--rows", type=int, default=d.rows)
    p.add_argument("--steps", type=int, default=d.steps)
    p.add_argument("--restart-every", type=int, default=d.restart_every, help="updates")
    p.add_argument("--minibatch", type=int, default=d.minibatch)
    p.add_argument("--lr", type=float, default=d.lr)
    p.add_argument("--entropy", type=float, default=d.entropy)
    p.add_argument("--entropy-end", type=float, help="the entropy weight falls from --entropy to this over --decisions")
    p.add_argument("--random-openings", type=float, default=0.0, help="share of training games whose first turns' buys and trashes are drawn uniformly")
    p.add_argument("--opening-turns", type=int, default=d.opening_turns, help="such a game's number of random turns is drawn from 1 to this")
    p.add_argument("--own-output", action="store_true", help="the policy's card vectors are its own, 0 at first: for training from scratch")
    p.add_argument("--lam", type=float, default=d.lam, help="the lambda of the advantage estimate")
    p.add_argument("--value-scale", type=float, default=d.value_scale)
    p.add_argument("--province-bonus", type=float, default=2.0, help="turns of potential per Province owned, in training")
    p.add_argument("--treasure-bonus", type=float, default=0.25, help="turns of potential per coin of owned Silver and Gold")
    p.add_argument("--bonus-decisions", type=int, default=0, help="the bonus weight shrinks to 0 over these; 0 keeps it")
    p.add_argument("--money-potential", type=float, default=0.0, help="turns of potential per coin an average turn yields")
    p.add_argument("--action-bonus", type=float, default=0.0, help="turns paid per Action card played, in training")
    p.add_argument("--action-bonus-decisions", type=int, default=0, help="the action bonus falls to 0 at these")
    p.add_argument("--init-from", type=Path, help="checkpoint.pt whose weights a new run starts from")
    p.add_argument("--eval-seed", type=int, default=10002)
    p.add_argument("--eval-games", type=int, default=500)
    p.add_argument("--eval-every", type=int, help="decisions between evaluations (default: a tenth)")
    p.add_argument("--buys", type=int, metavar="N")
    p.add_argument("--final-seed", type=int)
    p.add_argument("--final-games", type=int, default=2000)
    return p.parse_args()


def configuration(args: argparse.Namespace) -> Config:
    return Config(
        kingdom=SETS[args.kingdom],
        goal=args.goal,
        seed=args.seed,
        cap=args.cap,
        rows=args.rows,
        steps=args.steps,
        restart_every=args.restart_every,
        minibatch=args.minibatch,
        lr=args.lr,
        entropy=args.entropy,
        net=NetConfig(own_output=args.own_output),
        entropy_end=0.0 if args.entropy_end is None else args.entropy_end,
        entropy_decisions=0 if args.entropy_end is None else args.decisions,
        random_openings=args.random_openings,
        opening_turns=args.opening_turns,
        lam=args.lam,
        value_scale=args.value_scale,
        province_bonus=args.province_bonus,
        treasure_bonus=args.treasure_bonus,
        bonus_decisions=args.bonus_decisions,
        money_potential=args.money_potential,
        action_bonus=args.action_bonus,
        action_bonus_decisions=args.action_bonus_decisions,
        init_from=hashlib.sha256(args.init_from.read_bytes()).hexdigest() if args.init_from else "",
    )


def save(path: Path, trainer: Trainer) -> None:
    # The configuration as a plain dict, so that loading needs no unpickling of our classes.
    data = {"config": json.dumps(dataclasses.asdict(trainer.config)), **trainer.state_dict()}
    temporary = path.with_suffix(".tmp")
    torch.save(data, temporary)
    os.replace(temporary, path)


def resume(path: Path, trainer: Trainer) -> None:
    data = torch.load(path, weights_only=True)
    given = json.loads(json.dumps(dataclasses.asdict(trainer.config)))
    # A checkpoint older than a setting was trained with that setting's default.
    defaults = json.loads(json.dumps(dataclasses.asdict(Config(kingdom=(), goal=2, seed=1))))
    added = ("money_potential", "action_bonus", "action_bonus_decisions", "init_from")
    added += ("entropy_end", "entropy_decisions", "random_openings", "opening_turns")
    saved = {**{name: defaults[name] for name in added}, **json.loads(data["config"])}
    saved["net"] = {**defaults["net"], **saved["net"]}
    if differ := {name: (saved.get(name), given[name]) for name in given if saved.get(name) != given[name]}:
        raise SystemExit(f"{path} was trained with other arguments (saved, given): {differ}")
    saved_rows, given_rows = data.get("row_seed", 0), trainer.row_seed
    try:
        trainer.load_state_dict(data)
    except ValueError as error:
        raise SystemExit(f"{path}: {error} (--row-seed)") from None
    if given_rows is not None and given_rows != saved_rows:
        print(f"row seed {saved_rows} -> {given_rows}: other games from here on", flush=True)


def keep_up_to(path: Path, updates: int) -> None:
    """Drops the lines an interrupted invocation logged after its last checkpoint."""
    if path.exists():
        lines = [line for line in path.read_text().splitlines() if json.loads(line)["update"] <= updates]
        path.write_text("".join(line + "\n" for line in lines))


def record(path: Path, entry: dict) -> None:
    # A mean over nothing is NaN, which JSON does not have.
    entry = {k: None if isinstance(v, float) and math.isnan(v) else v for k, v in entry.items()}
    with path.open("a") as f:
        f.write(json.dumps(entry, allow_nan=False) + "\n")


def measure(
    policy, args: argparse.Namespace, seed: int, games: int, meter: TurnMeter | None = None
) -> Evaluation:
    return evaluate(policy, SETS[args.kingdom], args.goal, seed, games, cap=args.cap, rows=EVAL_ROWS, meter=meter)


def described(evaluation: Evaluation) -> dict:
    s = evaluation.summary()
    return {"games": s.games, "reached": s.reached, "mean": s.mean, "stderr": s.stderr, "p10": s.p10, "p90": s.p90}


def point(trainer: Trainer, args: argparse.Namespace) -> None:
    start = time.perf_counter()
    meter = TurnMeter(args.eval_games, args.cap)
    evaluation = measure(greedy(trainer.model), args, args.eval_seed, args.eval_games, meter)
    result = described(evaluation)
    entry = {"update": trainer.updates, "decisions": trainer.decisions, "episodes": trainer.episodes, **result}
    entry.update(meter.means(evaluation.values))
    entry["seconds"] = time.perf_counter() - start
    record(args.out / "curve.jsonl", entry)
    print(
        f"eval seed {args.eval_seed}: decisions {trainer.decisions} mean min(T,C) {result['mean']:.2f} "
        f"(stderr {result['stderr']:.2f}), reached {result['reached']}/{result['games']}",
        flush=True,
    )


def buys(policy, args: argparse.Namespace) -> None:
    kingdom = SETS[args.kingdom]
    names = {choice_of(n): n for n in (*kingdom, "Copper", "Silver", "Gold", "Estate", "Duchy", "Province", "Curse")}
    names[STOP] = "nothing"
    env = SolitaireEnv(EVAL_ROWS, args.eval_seed, kingdom, args.goal, args.cap)
    counts, done = collections.Counter(), set()
    while not done.issuperset(range(args.buys)):
        actions = policy(env.obs, env.mask)
        buying = (env.obs[:, FIELDS["asker_kind"].offset] == 0) & (
            env.obs[:, FIELDS["asker"].offset] == PHASES.index("buy")
        )
        counts.update(names[a] for a in actions[buying & (env.game < args.buys)].tolist())
        resolved = env.step(actions)
        done.update(resolved.game[resolved.next < 0].tolist())
    per_game = {name: round(count / args.buys, 2) for name, count in counts.most_common()}
    print(f"buys per game over {args.buys} games of seed {args.eval_seed}: {per_game}")


def final(trainer: Trainer, args: argparse.Namespace) -> None:
    path = args.out / "final.json"
    if path.exists():
        raise SystemExit(
            f"{path} exists: an output directory holds one final evaluation. To evaluate the present "
            "weights, move it to another name, keep it as the record, and give a --final-seed that "
            f"chose nothing and that it does not name.\n{path.read_text()}"
        )
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bench"))
    from learner_budget import LEARNERS

    ours = measure(greedy(trainer.model), args, args.final_seed, args.final_games)
    rule = measure(LEARNERS["smithy-pure"](args.final_seed), args, args.final_seed, args.final_games)
    difference = compare(ours, rule)
    result = {
        "seed": args.final_seed,
        "decisions": trainer.decisions,
        "learner": described(ours),
        "smithy-pure": described(rule),
        "difference": dataclasses.asdict(difference),
    }
    path.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2))


def main() -> None:
    args = arguments()
    torch.set_num_threads(args.threads)
    torch.use_deterministic_algorithms(True)
    args.out.mkdir(parents=True, exist_ok=True)
    trainer = Trainer(configuration(args), args.row_seed)
    checkpoint, updates, curve = (args.out / name for name in ("checkpoint.pt", "updates.jsonl", "curve.jsonl"))
    if checkpoint.exists():
        resume(checkpoint, trainer)
        print(f"resumed at update {trainer.updates}, decisions {trainer.decisions}", flush=True)
    elif args.init_from:
        trainer.model.load_state_dict(torch.load(args.init_from, weights_only=True)["model"])
    keep_up_to(updates, trainer.updates)
    keep_up_to(curve, trainer.updates)
    every = args.eval_every or max(1, args.decisions // 10)
    if not curve.exists() or not curve.read_text():
        point(trainer, args)
    measured = json.loads(curve.read_text().splitlines()[-1])["decisions"]

    start = time.perf_counter()
    def done() -> bool:
        return trainer.decisions >= args.decisions or time.perf_counter() - start >= 60 * args.minutes

    while not (trainer.at_restart and done()):
        log = trainer.step()
        log["load"] = os.getloadavg()[0]
        record(updates, log)
        if trainer.updates % 10 == 0 or trainer.updates == 1:
            print(
                f"update {log['update']} decisions {log['decisions']} turns {log['turns']:.2f} "
                f"reached {log['reached']:.3f} entropy {log['entropy']:.3f} kl {log['kl']:.4f} "
                f"clip {log['clip_fraction']:.3f} ev {log['explained_variance']:.3f} rmse {log['value_rmse']:.2f} "
                f"grad {log['grad_norm']:.2f} collect {log['seconds_collect']:.2f}s "
                f"(policy {log['seconds_policy']:.2f}s) learn {log['seconds_learn']:.2f}s load {log['load']:.0f}",
                flush=True,
            )
        if trainer.at_restart:
            save(checkpoint, trainer)
            # Evaluated here, so a multiple of ``every`` passed since the last point counts.
            crossed = trainer.decisions // every > measured // every
            if crossed or done():
                point(trainer, args)
                measured = trainer.decisions
    print(
        f"stopped at update {trainer.updates}, decisions {trainer.decisions}, "
        f"{time.perf_counter() - start:.0f} s in this invocation",
        flush=True,
    )
    if args.buys:
        buys(greedy(trainer.model), args)
    if args.final_seed is not None:
        final(trainer, args)


if __name__ == "__main__":
    main()
