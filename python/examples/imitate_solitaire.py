"""Starts a run of the stage-1 learner by imitating the task's evolved rule
(``dominion.learn.imitate``), goes on with PPO as examples/train_solitaire.py does, and measures
the result against the rule.

    uv run --locked --group learn python examples/imitate_solitaire.py --out runs/fg-imitate \\
        --seed 1 --decisions 3900000 --compare-seed 10004

The arguments below are this command's; every other one is train_solitaire.py's and means what it
means there. The rule is the one ``dominion.evolved`` stores for the task (``--kingdom``,
``--goal``); ``compare.json`` names the goal in words and writes the rule out.

A new output directory is first imitated into: ``--imitate GAMES`` games of the rule, then
``--imitate-rounds`` rounds of the network's own games answered by the rule, one line per round in
``imitation.jsonl``. The fitted weights are kept in ``imitation.pt`` and saved as
train_solitaire.py's checkpoint of update 0, from which PPO goes on. Of imitation only the weights
are carried over: PPO's Adam starts empty, at train_solitaire.py's ``--lr``. The same command
resumes: PPO from its checkpoint; a run stopped during imitation does it again from the start, to
the same weights. ``--decisions 0`` stops after imitation. ``--imitate 0`` imitates nothing, which
leaves train_solitaire.py's run.

``--compare-seed`` evaluates the trained policy on ``--compare-games`` games of that seed against
the rule and the hand-written ``--rival`` of bench/learner_budget.py, game by game, and writes
``compare.json``. Give it a seed that chose nothing: an output directory holds one comparison.

``--agreement N`` prints, over N games of ``--compare-seed`` (of ``--eval-seed`` without it), in
games of the rule's own and in games of the network's: how often the most probable legal action is
the rule's, per kind of decision, and what each game buys.
"""

from __future__ import annotations

import argparse
import collections
import dataclasses
import json
import math
import os
import sys
from pathlib import Path

import numpy as np
import torch

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bench"))

import train_solitaire as train  # noqa: E402
from dominion import STOP, card_number, evolved  # noqa: E402
from dominion.bots import View  # noqa: E402
from dominion.evaluate import Difference, Evaluation  # noqa: E402
from dominion.layout import FIELDS, PHASES  # noqa: E402
from dominion.learn.features import featurize  # noqa: E402
from dominion.learn.imitate import Imitation, collect, imitate  # noqa: E402
from dominion.learn.net import to_torch  # noqa: E402
from dominion.learn.ppo import Trainer, greedy  # noqa: E402
from dominion.policies import choice_of  # noqa: E402
from dominion.solitaire import SETS  # noqa: E402
from learner_budget import LEARNERS  # noqa: E402


def arguments(argv: list[str]) -> tuple[argparse.Namespace, list[str]]:
    """This command's arguments and the ones left for train_solitaire.py."""
    d = Imitation()
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter, allow_abbrev=False)
    p.add_argument("--imitate", type=int, default=d.games, metavar="GAMES", help="games of the rule; 0 imitates nothing")
    p.add_argument("--imitate-rounds", type=int, default=d.rounds, help="rounds of the network's games after them")
    p.add_argument("--imitate-round-games", type=int, default=d.round_games)
    p.add_argument("--imitate-epochs", type=int, default=d.epochs, help="passes over the decisions so far, each round")
    p.add_argument("--imitate-minibatch", type=int, default=d.minibatch)
    p.add_argument("--imitate-lr", type=float, default=d.lr)
    p.add_argument("--compare-seed", type=int)
    p.add_argument("--compare-games", type=int, default=2000)
    p.add_argument("--rival", default="smithy-pure")
    p.add_argument("--agreement", type=int, metavar="N")
    return p.parse_known_args(argv)


def settings_of(own: argparse.Namespace) -> Imitation | None:
    if not own.imitate:
        return None
    return Imitation(
        games=own.imitate,
        rounds=own.imitate_rounds,
        round_games=own.imitate_round_games,
        epochs=own.imitate_epochs,
        minibatch=own.imitate_minibatch,
        lr=own.imitate_lr,
    )


def rule_of(args: argparse.Namespace):
    return evolved.bot_of(args.kingdom, args.goal)


def task_of(args: argparse.Namespace) -> dict:
    """The task and the rule in words, for the records: a goal's number alone names nothing."""
    goals = {1: "4 Provinces held", 2: "8 Provinces held", 3: "three or more empty piles"}
    rule = evolved.genome_of(args.kingdom, args.goal).describe()
    return {"kingdom": args.kingdom, "goal": args.goal, "goal_means": goals[args.goal], "rule": rule}


def start_by_imitation(args: argparse.Namespace, settings: Imitation | None) -> None:
    """Leaves a new output directory with the checkpoint of an imitated network, and refuses one
    that did not start by ``settings``."""
    checkpoint, fitted = args.out / "checkpoint.pt", args.out / "imitation.pt"
    given = json.dumps(settings and dataclasses.asdict(settings))
    if checkpoint.exists():
        saved = torch.load(fitted, weights_only=True)["settings"] if fitted.exists() else "null"
        if saved != given:
            raise SystemExit(f"{args.out} imitated with other arguments (saved, given): {saved} {given}")
        return
    if settings is None:
        return
    args.out.mkdir(parents=True, exist_ok=True)
    log = args.out / "imitation.jsonl"
    log.unlink(missing_ok=True)

    def note(entry: dict) -> None:
        train.record(log, {**entry, "load": os.getloadavg()[0]})
        print(
            f"imitation round {entry['round']}: rows {entry['rows']}, of {entry['rows_fitted']} fitted: "
            f"cross entropy {entry['cross_entropy']:.4f} agreement {entry['agreement']:.4f} "
            f"value loss {entry['value_loss']:.4f} collect {entry['seconds_collect']:.1f}s "
            f"fit {entry['seconds_fit']:.1f}s",
            flush=True,
        )

    torch.set_num_threads(args.threads)
    torch.use_deterministic_algorithms(True)
    print("imitating: {rule} ({kingdom}, goal {goal}: {goal_means})".format(**task_of(args)), flush=True)
    trainer = Trainer(train.configuration(args), args.row_seed)
    imitate(trainer.model, rule_of(args), trainer.config, settings, trainer.potential, note)
    torch.save({"model": trainer.model.state_dict(), "settings": given}, fitted)
    train.save(checkpoint, trainer)


def agreement(trainer: Trainer, args: argparse.Namespace, seed: int, games: int) -> None:
    """The rows of ``collect`` with what the network answers to them: by kind of decision, and at
    the Buy decisions where Province is offered, apart by whether the rule takes it."""
    cards = {card_number(name): name for name in SETS[args.kingdom]}
    bought = {choice_of(n): n for n in (*SETS[args.kingdom], *evolved.BASIC)}
    bought[STOP] = "nothing"
    province = choice_of("Province")
    for who, actor in (("the rule's", None), ("the network's", greedy(trainer.model))):
        examples = collect(trainer.config, rule_of(args), actor, seed, games, trainer.potential)
        log_policy = []
        for rows in np.array_split(np.arange(len(examples)), max(1, len(examples) // 4096)):
            with torch.no_grad():
                log_policy.append(trainer.model(to_torch(featurize(examples.obs[rows], examples.mask[rows])))[0])
        p = torch.cat(log_policy).exp().numpy()
        answer = p.argmax(1)
        same = answer == examples.target
        asker_kind, asker = (examples.obs[:, FIELDS[name].offset] for name in ("asker_kind", "asker"))
        kind = np.array([cards[a] if k else PHASES[a] for k, a in zip(asker_kind.tolist(), asker.tolist())])
        print(f"agreement in {who} games, {games} of seed {seed}: all {same.mean():.4f} of {len(same)}")
        for name in np.unique(kind):
            at = kind == name
            print(f"  {name}: {same[at].mean():.4f} of {at.sum()}")
        buying = kind == "buy"
        offered = buying & examples.mask[:, province]
        takes = examples.target == province
        for title, at in (("Province offered, the rule buys another", offered & ~takes),
                          ("Province offered, the rule buys it", offered & takes)):  # fmt: skip
            if not at.any():
                print(f"  {title}: no decision")
                continue
            print(
                f"  {title}: {same[at].mean():.4f} of {at.sum()}, mean probability of the rule's answer "
                f"{p[at, examples.target[at]].mean():.4f}, of Province {p[at, province].mean():.4f}, "
                f"most probable is Province in {(answer[at] == province).mean():.4f}; own Gold at most "
                f"{View(examples.obs[at]).own_count('Gold').max()}"
            )
        instead = offered & takes & ~same
        if instead.any():
            what = collections.Counter(bought[a] for a in answer[instead].tolist()).most_common()
            gold = collections.Counter(View(examples.obs[instead]).own_count("Gold").tolist())
            print(f"  instead of the rule's Province it buys: {dict(what)}, with own Gold: {dict(sorted(gold.items()))}")
        # In the rule's games its own answers are played, in the network's the network's.
        played = examples.target if actor is None else answer
        counts = collections.Counter(bought[a] for a in played[buying].tolist())
        print(f"  buys per game: { {name: round(n / games, 2) for name, n in counts.most_common()} }")


def paired(first: Evaluation, second: Evaluation) -> Difference:
    """The difference game by game on one seed: the mean and 95% normal interval of ``first``'s
    value of game k minus ``second``'s."""
    difference = first.values - second.values
    mean = float(difference.mean())
    half = 1.96 * float(difference.std(ddof=1) / math.sqrt(len(difference)))
    return Difference(mean, mean - half, mean + half)


def comparison(trainer: Trainer, args: argparse.Namespace, seed: int, games: int, rival: str) -> None:
    path = args.out / "compare.json"
    if path.exists():
        raise SystemExit(f"{path} exists: an output directory holds one comparison.\n{path.read_text()}")

    def measured(policy) -> Evaluation:
        return train.measure(policy, args, seed, games)

    def described(evaluation: Evaluation) -> dict:
        # The figures over the games that reached the goal are NaN, which JSON does not have, when none did.
        entry = train.described(evaluation)
        return {k: None if isinstance(v, float) and math.isnan(v) else v for k, v in entry.items()}

    ours = measured(greedy(trainer.model))
    result = {**task_of(args), "seed": seed, "decisions": trainer.decisions, "learner": described(ours)}
    differences = {}
    for name, policy in (("rule", rule_of(args)), (rival, LEARNERS[rival](seed))):
        theirs = measured(policy)
        result[name] = described(theirs)
        differences[name] = dataclasses.asdict(paired(ours, theirs))
    result["learner minus, paired"] = differences
    path.write_text(json.dumps(result, indent=2, allow_nan=False) + "\n")
    print(json.dumps(result, indent=2))


def main() -> None:
    own, rest = arguments(sys.argv[1:])
    command = sys.argv
    sys.argv = [command[0], *rest]
    try:
        args = train.arguments()
        start_by_imitation(args, settings_of(own))
        train.main()
    finally:
        sys.argv = command
    if own.agreement is None and own.compare_seed is None:
        return
    trainer = Trainer(train.configuration(args), args.row_seed)
    train.resume(args.out / "checkpoint.pt", trainer)
    seed = args.eval_seed if own.compare_seed is None else own.compare_seed
    if own.agreement:
        agreement(trainer, args, seed, own.agreement)
    if own.compare_seed is not None:
        comparison(trainer, args, seed, own.compare_games, own.rival)


if __name__ == "__main__":
    main()
