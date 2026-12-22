"""A seeded evolutionary search for the best buy rule of each solitaire task: candidate (d) of
docs/design/stage1-learner.md, and the table of docs/research/evolved-rules.md.

    uv run --locked python examples/evolve_rules.py search --processes 4 --out found.json --log search.log
    uv run --locked python examples/evolve_rules.py report found.json

``search`` writes each task's rules to ``--out`` (the package's data file is such a file). It
reads two seeds: fitness is the mean of min(T, C) over the same 200 games of seed 1 for every
genome, and the choice among the finalists is made on 2,000 games of seed 2. ``report`` alone
reads seed 10001. ``--random`` is the control: the same seed rules and the same number of
evaluations, every other genome drawn at random instead of bred.

The result depends on ``--seed`` and the budget, not on ``--processes`` or ``--rows``.
"""

from __future__ import annotations

import argparse
import json
import multiprocessing
import time
from collections import Counter
from pathlib import Path

import numpy as np

from dominion.bots import GREENING, BIG_MONEY, OwnAtMost, OwnTotalAtLeast, PileAtMost, Rule, with_terminal
from dominion.batch import VecEnv
from dominion.evaluate import CAP, GOALS, ROWS, Evaluation, compare, evaluate
from dominion.evolved import DATA, Genome, OwnAtLeast
from dominion.solitaire import SETS, Driver, after_answer

TRAIN_SEED, CHOICE_SEED, REPORT_SEED = 1, 2, 10001
BASIC = ("Province", "Gold", "Silver", "Duchy", "Estate", "Copper", "Curse")
MAX_RULES = 16
CHEAP = ("Cellar", "Chapel", "Moat", "Harbinger", "Merchant", "Vassal", "Village", "Workshop")


def hand_written(kingdom: tuple[str, ...]) -> dict[str, Genome]:
    """The fixed rules of docs/research/solitaire-baselines.md that ``kingdom`` can run."""
    plain = ("Province", "Gold", "Silver")
    found = {"money": Genome(BIG_MONEY), "money-greening": Genome(GREENING)}
    for card in ("Smithy", "Militia"):
        if card in kingdom:
            rules = with_terminal(card)
            name = card.lower()
            found[name] = Genome(rules, (card,))
            found[f"{name}-plain"] = Genome(tuple(r for r in rules if r.card not in ("Duchy", "Estate")), (card,))
    if "Smithy" in kingdom:
        found["smithy-pure"] = Genome(
            (
                Rule("Province", OwnAtLeast("Gold", 3)),
                Rule("Gold"),
                Rule("Smithy", OwnAtMost("Smithy", 0)),
                Rule("Smithy", OwnAtMost("Smithy", 1), OwnTotalAtLeast(16)),
                Rule("Silver"),
            ),
            ("Smithy",),
        )
    for card in ("Militia", "Witch"):
        if card in kingdom:
            rules = (Rule(plain[0]), Rule(plain[1]), Rule(card), Rule(plain[2]))
            found[f"{card.lower()}-every"] = Genome(rules, (card,))
    cheap = ("Estate", *(c for c in CHEAP if c in kingdom), "Curse")
    found["piles"] = Genome(tuple(Rule(c) for c in cheap))
    return found


class Variation:
    """Random genomes, mutation and crossover over one kingdom's cards. Every result is a valid
    genome: any list of rules and any list of distinct Actions is a bot."""

    def __init__(self, kingdom: tuple[str, ...], rng: np.random.Generator):
        self.rng = rng
        self.cards = (*BASIC, *kingdom)
        self.actions = tuple(c for c in kingdom if c != "Gardens")

    def one(self, items):
        return items[self.rng.integers(len(items))]

    def condition(self, card: str):
        kind = self.rng.integers(4)
        if kind == 0:
            pile = self.one(("Province", card, self.one(self.cards)))
            return PileAtMost(pile, int(self.rng.integers(0, 9)))
        if kind == 1:
            return OwnAtMost(card, int(self.rng.integers(0, 6)))
        if kind == 2:
            return OwnAtLeast(self.one(self.cards), int(self.rng.integers(1, 5)))
        return OwnTotalAtLeast(int(self.rng.integers(11, 31)))

    def rule(self) -> Rule:
        card = self.one(self.cards)
        return Rule(card, *(self.condition(card) for _ in range(self.one((0, 0, 1, 1, 2)))))

    def random(self) -> Genome:
        rules = tuple(self.rule() for _ in range(self.rng.integers(2, 10)))
        plays = self.rng.permutation(self.actions)[: self.rng.integers(0, len(self.actions) + 1)]
        return Genome(rules, self._with_bought(rules, tuple(map(str, plays))))

    def _with_bought(self, rules, plays: tuple[str, ...]) -> tuple[str, ...]:
        """``plays`` plus any Action the rules buy that it misses, at a random place."""
        out = list(plays)
        for r in rules:
            if r.card in self.actions and r.card not in out and self.rng.random() < 0.9:
                out.insert(int(self.rng.integers(len(out) + 1)), r.card)
        return tuple(out)

    def _nudge(self, c):
        step = int(self.one((-2, -1, 1, 2)))
        n = max(0, c.n + step)
        return OwnTotalAtLeast(n) if isinstance(c, OwnTotalAtLeast) else type(c)(c.card, n)

    def mutate(self, g: Genome) -> Genome:
        rules, plays = list(g.rules), list(g.plays)
        for _ in range(self.one((1, 1, 1, 2, 2, 3))):
            kind = self.rng.integers(8)
            at = int(self.rng.integers(len(rules))) if rules else 0
            if kind == 0 or not rules:
                rules.insert(int(self.rng.integers(len(rules) + 1)), self.rule())
            elif kind == 1:
                del rules[at]
            elif kind == 2:
                rules.insert(int(self.rng.integers(len(rules))), rules.pop(at))
            elif kind == 3:
                rules[at] = Rule(self.one(self.cards), *rules[at].when)
            elif kind == 4:
                rules[at] = Rule(rules[at].card, *rules[at].when, self.condition(rules[at].card))
            elif kind in (5, 6) and rules[at].when:
                when = list(rules[at].when)
                i = int(self.rng.integers(len(when)))
                when[i : i + 1] = [] if kind == 5 else [self._nudge(when[i])]
                rules[at] = Rule(rules[at].card, *when)
            else:
                card = self.one(self.actions)
                if card in plays:
                    plays.remove(card)
                if self.rng.random() < 0.8:
                    plays.insert(int(self.rng.integers(len(plays) + 1)), card)
        rules = tuple(rules[:MAX_RULES])
        return Genome(rules, self._with_bought(rules, tuple(plays)))

    def cross(self, a: Genome, b: Genome) -> Genome:
        i = int(self.rng.integers(len(a.rules) + 1))
        j = int(self.rng.integers(len(b.rules) + 1))
        rules = (a.rules[:i] + b.rules[j:])[:MAX_RULES]
        first, second = (a, b) if self.rng.random() < 0.5 else (b, a)
        plays = first.plays + tuple(c for c in second.plays if c not in first.plays)
        return Genome(rules, plays)


TALLY: Counter = Counter()
"""Of this process: ``evaluations`` made by ``run``, how many of them ``remeasured`` for a game
``dominion.solitaire`` cannot read, and the ``unread`` games in those."""


def evaluate_past_unread_end(genome: Genome, kingdom: str, goal: int, seed: int, games: int, rows: int) -> Evaluation:
    """The games of ``dominion.evaluate`` with the forced decisions asked too (``auto_single``
    off). The answers are the same, so the games are.

    Workaround, to delete when ``VecEnv`` returns the final Supply of an ended game:
    ``dominion.solitaire`` reads a game's end from the last decision it was asked about, so it
    misses a gain that takes the third pile when the buy decision after it is forced."""
    env = VecEnv(min(rows, games), seed, kingdom=SETS[kingdom], turn_limit=2 * CAP, auto_single=False)
    driver, bot = Driver(env), genome.bot()
    turns: dict[int, int | None] = {}
    # Per game, the end as read from its last decision with a choice and from its last decision.
    asked: dict[int, tuple] = {}
    last: dict[int, tuple] = {}
    while len(turns) < games:
        actions = np.zeros(0, np.int64)
        if len(driver.rows):
            actions = bot(driver.obs, driver.mask)
            readings = zip(*after_answer(driver.obs, actions))
            for game, chosen, reading in zip(driver.game, driver.mask.sum(axis=1) > 1, readings):
                last[game] = reading
                if chosen:
                    asked[game] = reading
        for ended in driver.step(actions):
            if ended.game < games:
                turns[ended.game] = GOALS[goal](ended)
                TALLY["unread"] += not ended.limited and asked.get(ended.game) != last.get(ended.game)
    reached = np.array([turns[k] is not None and turns[k] <= CAP for k in range(games)])
    values = np.array([turns[k] if reached[k] else CAP for k in range(games)], np.int64)
    return Evaluation(values, reached)


def run(genome: Genome, kingdom: str, goal: int, seed: int, games: int, rows: int = ROWS) -> Evaluation:
    """``dominion.evaluate``, or ``evaluate_past_unread_end`` when it raises "end not read"."""
    TALLY["evaluations"] += 1
    try:
        return evaluate(genome.bot(), SETS[kingdom], goal, seed, games, rows=rows)
    except AssertionError as error:
        if "end not read" not in str(error):
            raise
        TALLY["remeasured"] += 1
        return evaluate_past_unread_end(genome, kingdom, goal, seed, games, rows)

def search(
    kingdom: str,
    goal: int,
    seed: int = TRAIN_SEED,
    *,
    population: int = 40,
    evaluations: int = 1000,
    games: int = 200,
    rows: int = 200,
    seeds: dict[str, Genome] | None = None,
    at_random: bool = False,
    log=print,
) -> dict[Genome, float]:
    """The fitness (lower is better) of every genome evaluated. Generation 0 is ``seeds`` (the
    hand-written rules by default) filled up with random genomes; each later one keeps the best
    quarter and fills up with mutated crossovers of two tournament winners."""
    rng = np.random.default_rng([seed, goal, list(SETS).index(kingdom)])
    v = Variation(SETS[kingdom], rng)
    seen: dict[Genome, float] = {}

    def fitness(g: Genome) -> float:
        if g not in seen:
            seen[g] = float(run(g, kingdom, goal, seed, games, rows).values.mean())
        return seen[g]

    def rank(g: Genome):
        return fitness(g), len(g.rules)

    now = list((hand_written(SETS[kingdom]) if seeds is None else seeds).values())
    now += [v.random() for _ in range(population - len(now))]
    generation, start = 0, time.perf_counter()
    while True:
        now.sort(key=rank)
        best = fitness(now[0])
        log(f"{kingdom}, goal {goal}: generation {generation}, evaluations {len(seen)}, best {best:.3f},"
            f" seconds {time.perf_counter() - start:.0f}")
        if len(seen) >= evaluations:
            return seen
        elite = now[: population // 4]
        children: list[Genome] = []
        fresh: set[Genome] = set()
        while len(children) < min(population - len(elite), evaluations - len(seen)):
            if at_random:
                child = v.random()
            else:
                a, b = (now[min(rng.integers(len(now), size=3))] for _ in range(2))
                child = v.mutate(v.cross(a, b) if rng.random() < 0.6 else a)
            if child not in seen and child not in fresh:
                children.append(child)
                fresh.add(child)
        now = elite + children
        generation += 1


def choose(seen: dict[Genome, float], kingdom: str, goal: int, finalists: int = 10, games: int = 2000) -> Genome:
    """The best on the choice seed among the ``finalists`` fittest and the hand-written rules,
    without the rules and plays whose removal changes no game of that seed."""
    fittest = sorted(seen, key=lambda g: (seen[g], len(g.rules)))[:finalists]
    final = dict.fromkeys([*fittest, *hand_written(SETS[kingdom]).values()])
    results = {g: run(g, kingdom, goal, CHOICE_SEED, games).values for g in final}
    best = min(results, key=lambda g: (results[g].mean(), len(g.rules)))
    values = results[best]

    def same(g: Genome) -> bool:
        return np.array_equal(run(g, kingdom, goal, CHOICE_SEED, games).values, values)

    for field in ("rules", "plays"):
        i = len(getattr(best, field)) - 1
        while i >= 0:
            items = getattr(best, field)
            without = items[:i] + items[i + 1 :]
            shorter = Genome(without, best.plays) if field == "rules" else Genome(best.rules, without)
            if same(shorter):
                best = shorter
            i -= 1
    return best


def task(job: tuple) -> tuple[str, int, dict, list[str]]:
    kingdom, goal, args = job
    lines: list[str] = []

    def log(line: str) -> None:
        lines.append(line)
        if args.log:
            with open(args.log, "a") as f:
                f.write(line + "\n")

    start, before = time.perf_counter(), TALLY.copy()
    seen = search(kingdom, goal, args.seed, population=args.population, evaluations=args.evaluations,
                  at_random=args.random, log=log)
    searched = time.perf_counter() - start
    best = choose(seen, kingdom, goal)
    train = float(run(best, kingdom, goal, args.seed, 200).values.mean())
    choice = float(run(best, kingdom, goal, CHOICE_SEED, 2000).values.mean())
    log(f"{kingdom}, goal {goal}: done, evaluations {len(seen)}, search seconds {searched:.0f},"
        f" total seconds {time.perf_counter() - start:.0f}, seed {args.seed} {train:.3f},"
        f" seed {CHOICE_SEED} {choice:.3f}: {best.describe()}")
    did = TALLY - before
    log(f"{kingdom}, goal {goal}: unread ends, {did['remeasured']} of {did['evaluations']} evaluations"
        f" measured again, {did['unread']} games unread in them")
    return kingdom, goal, best.to_json(), lines


def write(path: Path, found: dict) -> None:
    ordered = {k: {g: found[k][g] for g in sorted(found[k])} for k in SETS if k in found}
    path.write_text(json.dumps(ordered, indent=1) + "\n")


def report(path: Path, rows: int) -> None:
    """For each task of ``path``: the hand-written rule that ranks first at the training seed
    and the rules of ``path``, both on 2,000 games of the report seed."""
    found = json.loads(path.read_text())
    print("| kingdom | goal | best hand-written | mean | evolved | difference, 95% interval | kingdom cards bought |")
    print("|---|---:|---|---:|---:|---|---|")
    genomes = []
    for kingdom, goals in found.items():
        hand = hand_written(SETS[kingdom])
        for goal in GOALS:
            if str(goal) not in goals:
                continue
            genome = Genome.from_json(goals[str(goal)])
            first = min(hand, key=lambda n: run(hand[n], kingdom, goal, TRAIN_SEED, 2000, rows).values.mean())
            theirs = run(hand[first], kingdom, goal, REPORT_SEED, 2000, rows)
            ours = run(genome, kingdom, goal, REPORT_SEED, 2000, rows)
            d = compare(ours, theirs)
            used = ", ".join(c for c in SETS[kingdom] if c in genome.cards()) or "none"
            print(f"| {kingdom} | {goal} | `{first}` | {theirs.values.mean():.2f} | {ours.values.mean():.2f} |"
                  f" {d.mean:+.2f} [{d.low:+.2f}, {d.high:+.2f}] | {used} |", flush=True)
            genomes.append(f"| {kingdom} | {goal} | {genome.describe().replace('|', '/')} |")
    print("\n| kingdom | goal | rules (buy, top down) / play |\n|---|---:|---|")
    print("\n".join(genomes))


def main() -> None:
    p = argparse.ArgumentParser()
    sub = p.add_subparsers(dest="command", required=True)
    s = sub.add_parser("search")
    s.add_argument("--kingdom", action="append", choices=tuple(SETS))
    s.add_argument("--goal", type=int, action="append", choices=tuple(GOALS))
    s.add_argument("--seed", type=int, default=TRAIN_SEED)
    s.add_argument("--population", type=int, default=40)
    s.add_argument("--evaluations", type=int, default=1000)
    s.add_argument("--processes", type=int, default=4)
    s.add_argument("--random", action="store_true")
    s.add_argument("--out", type=Path, default=DATA)
    s.add_argument("--log", type=Path)
    r = sub.add_parser("report")
    r.add_argument("path", type=Path, nargs="?", default=DATA)
    r.add_argument("--rows", type=int, default=ROWS)
    args = p.parse_args()
    if args.command == "report":
        report(args.path, args.rows)
        return
    jobs = [(k, g, args) for g in (args.goal or GOALS) for k in (args.kingdom or SETS)]
    found = json.loads(args.out.read_text()) if args.out.exists() else {}
    with multiprocessing.Pool(args.processes) as pool:
        for kingdom, goal, genome, lines in pool.imap_unordered(task, jobs):
            found.setdefault(kingdom, {})[str(goal)] = genome
            write(args.out, found)
            print("\n".join(lines), flush=True)


if __name__ == "__main__":
    main()
