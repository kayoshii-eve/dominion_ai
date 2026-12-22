"""A seeded evolutionary search for the best buy rule of each solitaire task: candidate (d) of
docs/design/stage1-learner.md, and the table of docs/research/evolved-rules.md.

    uv run --locked python examples/evolve_rules.py search --processes 4 --out found.json --log search.log
    uv run --locked python examples/evolve_rules.py report found.json
    uv run --locked python examples/evolve_rules.py provinces

A held goal's search also starts from the kingdom's stored rules of goals 1 and 2, each as it is
and keeping its Provinces, and may set whether a genome gives up Provinces. The other goals'
searches leave that field alone.

``search`` writes each task's rules to ``--out`` (the package's data file is such a file). It
reads two seeds: fitness is the mean of min(T, C) over the same 200 games of seed 1 for every
genome, and the choice among the finalists is made on 2,000 games of seed 2. ``report`` alone
reads seed 10001. ``provinces`` prints, on the 2,000 games of seed 2, what the stored goal 2 rules
owe to trashing Provinces. ``--random`` is the control: the same seed rules and the same number of
evaluations, every other genome drawn at random instead of bred.

The result depends on ``--seed`` and the budget, not on ``--processes`` or ``--rows``.
"""

from __future__ import annotations

import argparse
import json
import multiprocessing
import time
from dataclasses import replace
from pathlib import Path

import numpy as np

from solitaire import CHEAP_CARDS

from dominion import layout
from dominion._core import card_number
from dominion.batch import VecEnv
from dominion.bots import BIG_MONEY, GREENING, OwnAtMost, OwnTotalAtLeast, PileAtMost, Rule, with_terminal
from dominion.evaluate import CAP, GOALS, ROWS, Evaluation, compare, evaluate
from dominion.evolved import BASIC, DATA, Genome, OwnAtLeast, load
from dominion.policies import choice_of
from dominion.solitaire import SETS, Driver

SEEDS = {"search": 1, "choice": 2, "report": 10001}
"""The seed whose games each stage reads. No stage may read another's."""
MAX_RULES = 16
# The kingdoms whose stored goal 2 rules trash Provinces.
TRASH_PROVINCES = ("First Game", "Size Distortion", "Deck Top", "Silver & Gold")


def refuse_shared_seeds(seeds: dict[str, int]) -> None:
    if len(set(seeds.values())) < len(seeds):
        raise ValueError(f"two stages share a seed: {seeds}")


refuse_shared_seeds(SEEDS)


def hand_written(kingdom: tuple[str, ...]) -> dict[str, Genome]:
    """The fixed rules of docs/research/solitaire-baselines.md that ``kingdom`` can run."""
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
            rules = (Rule("Province"), Rule("Gold"), Rule(card), Rule("Silver"))
            found[f"{card.lower()}-every"] = Genome(rules, (card,))
    cheap = ("Estate", *(c for c in CHEAP_CARDS if c in kingdom), "Curse")
    found["piles"] = Genome(tuple(Rule(c) for c in cheap))
    return found


def first_candidates(kingdom: str, goal: int) -> dict[str, Genome]:
    """The rules a task's search starts from and its choice always considers."""
    found = hand_written(SETS[kingdom])
    if GOALS[goal].held:
        stored = load()[kingdom]
        for taken in (1, 2):
            found[f"goal-{taken}"] = stored[taken]
            found[f"goal-{taken}-keeping"] = replace(stored[taken], gives_up_provinces=False)
    return found


class Variation:
    """Random genomes, mutation and crossover over one kingdom's cards. Every result is a valid
    genome: any list of rules and any list of distinct Actions is a bot."""

    def __init__(self, kingdom: tuple[str, ...], rng: np.random.Generator, held: bool = False):
        self.rng, self.held = rng, held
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
        plays = self._with_bought(rules, tuple(map(str, plays)))
        # No draw outside the held goals, so their searches repeat as documented.
        return Genome(rules, plays, not self.held or bool(self.rng.random() < 0.5))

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
        plays = self._with_bought(rules, tuple(plays))
        flip = self.held and self.rng.random() < 0.1
        return Genome(rules, plays, g.gives_up_provinces != flip)

    def cross(self, a: Genome, b: Genome) -> Genome:
        i = int(self.rng.integers(len(a.rules) + 1))
        j = int(self.rng.integers(len(b.rules) + 1))
        rules = (a.rules[:i] + b.rules[j:])[:MAX_RULES]
        first, second = (a, b) if self.rng.random() < 0.5 else (b, a)
        plays = first.plays + tuple(c for c in second.plays if c not in first.plays)
        return Genome(rules, plays, first.gives_up_provinces)


def run(genome: Genome, kingdom: str, goal: int, seed: int, games: int, rows: int = ROWS) -> Evaluation:
    """``dominion.evaluate`` of ``genome`` on a task."""
    return evaluate(genome.bot(), SETS[kingdom], goal, seed, games, rows=rows)


def search(
    kingdom: str,
    goal: int,
    seed: int = SEEDS["search"],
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
    ``first_candidates`` by default) filled up with random genomes; each later one keeps the best
    quarter and fills up with mutated crossovers of two tournament winners."""
    rng = np.random.default_rng([seed, goal, list(SETS).index(kingdom)])
    v = Variation(SETS[kingdom], rng, GOALS[goal].held)
    seen: dict[Genome, float] = {}

    def fitness(g: Genome) -> float:
        if g not in seen:
            seen[g] = float(run(g, kingdom, goal, seed, games, rows).values.mean())
        return seen[g]

    def rank(g: Genome):
        return fitness(g), len(g.rules)

    now = list((first_candidates(kingdom, goal) if seeds is None else seeds).values())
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
    """The best on the choice seed among the ``finalists`` fittest and the first candidates,
    without the rules and plays whose removal changes no game of that seed."""
    fittest = sorted(seen, key=lambda g: (seen[g], len(g.rules)))[:finalists]
    final = dict.fromkeys([*fittest, *first_candidates(kingdom, goal).values()])
    results = {g: run(g, kingdom, goal, SEEDS["choice"], games).values for g in final}
    best = min(results, key=lambda g: (results[g].mean(), len(g.rules)))
    values = results[best]

    def same(g: Genome) -> bool:
        return np.array_equal(run(g, kingdom, goal, SEEDS["choice"], games).values, values)

    for field in ("rules", "plays"):
        i = len(getattr(best, field)) - 1
        while i >= 0:
            items = getattr(best, field)
            without = items[:i] + items[i + 1 :]
            shorter = replace(best, **{field: without})
            if same(shorter):
                best = shorter
            i -= 1
    if not best.gives_up_provinces and same(replace(best, gives_up_provinces=True)):
        best = replace(best, gives_up_provinces=True)
    return best


def task(job: tuple) -> tuple[str, int, dict, list[str]]:
    kingdom, goal, args = job
    lines: list[str] = []

    def log(line: str) -> None:
        lines.append(line)
        if args.log:
            with open(args.log, "a") as f:
                f.write(line + "\n")

    start = time.perf_counter()
    seen = search(kingdom, goal, args.seed, population=args.population, evaluations=args.evaluations,
                  at_random=args.random, log=log)
    searched = time.perf_counter() - start
    best = choose(seen, kingdom, goal)
    train = float(run(best, kingdom, goal, args.seed, 200).values.mean())
    choice = float(run(best, kingdom, goal, SEEDS["choice"], 2000).values.mean())
    log(f"{kingdom}, goal {goal}: done, evaluations {len(seen)}, search seconds {searched:.0f},"
        f" total seconds {time.perf_counter() - start:.0f}, seed {args.seed} {train:.3f},"
        f" seed {SEEDS['choice']} {choice:.3f}: {best.describe()}")
    return kingdom, goal, best.to_json(), lines


def write(path: Path, found: dict) -> None:
    ordered = {k: {g: found[k][g] for g in sorted(found[k])} for k in SETS if k in found}
    path.write_text(json.dumps(ordered, indent=1) + "\n")


def report(path: Path, rows: int, chosen: list[int] | None = None) -> None:
    """For each task of ``path``: the hand-written rule that ranks first at the training seed
    and the rules of ``path``, both on 2,000 games of the report seed."""
    found = load(path)
    print("| kingdom | goal | best hand-written | mean | evolved | difference, 95% interval | kingdom cards bought |")
    print("|---|---:|---|---:|---:|---|---|")
    genomes = []
    for kingdom, goals in found.items():
        hand = hand_written(SETS[kingdom])
        for goal in chosen or GOALS:
            if goal not in goals:
                continue
            genome = goals[goal]
            first = min(hand, key=lambda n: run(hand[n], kingdom, goal, SEEDS["search"], 2000, rows).values.mean())
            theirs = run(hand[first], kingdom, goal, SEEDS["report"], 2000, rows)
            ours = run(genome, kingdom, goal, SEEDS["report"], 2000, rows)
            d = compare(ours, theirs)
            used = ", ".join(c for c in SETS[kingdom] if c in genome.cards()) or "none"
            print(f"| {kingdom} | {goal} ({GOALS[goal].name}) | `{first}` | {theirs.values.mean():.2f} | {ours.values.mean():.2f} |"
                  f" {d.mean:+.2f} [{d.low:+.2f}, {d.high:+.2f}] | {used} |", flush=True)
            genomes.append(f"| {kingdom} | {goal} ({GOALS[goal].name}) | {genome.describe().replace('|', '/')} |")
    print("\n| kingdom | goal | rules (buy, top down) / play |\n|---|---:|---|")
    print("\n".join(genomes))


def keeping_province(bot):
    """``bot`` with a Chapel, Sentry or Remodel that trashes no Province while it can do else."""
    province = choice_of("Province")

    def policy(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        card = layout.get(obs, "asker_kind") == 1
        asker, first = layout.get(obs, "asker"), layout.get(obs, "step") == 0
        trashes = card & ((asker == card_number("Chapel")) | (asker == card_number("Remodel")) & first)
        kept = mask.copy()
        kept[trashes & (mask.sum(axis=1) > 1), province] = False
        actions = bot(obs, kept)
        top = layout.get(obs, "deck_position")[np.arange(len(obs)), layout.get(obs, "viewer"), 0]
        # Sentry's first decision: action 2 puts the card back.
        actions[card & first & (asker == card_number("Sentry")) & (top == card_number("Province"))] = 2
        return actions

    return policy


def provinces(path: Path) -> None:
    """The goal 2 rules of ``path`` with and without trashing Provinces, and what First Game's
    Remodel trashes, on 2,000 games of the choice seed."""
    found, seed, games = load(path), SEEDS["choice"], 2000
    print("| kingdom | goal | as is | no Province trashed |\n|---|---:|---:|---:|")
    for kingdom in TRASH_PROVINCES:
        bot = found[kingdom][2].bot()
        as_is, kept = (evaluate(p, SETS[kingdom], 2, seed, games).values.mean() for p in (bot, keeping_province(bot)))
        print(f"| {kingdom} | 2 | {as_is:.2f} | {kept:.2f} |", flush=True)
    # Without auto_single a Remodel with one card to trash asks too.
    driver = Driver(VecEnv(ROWS, seed, kingdom=SETS["First Game"], turn_limit=2 * CAP, auto_single=False))
    bot = found["First Game"][2].bot()
    ended = trashed = of_them = 0
    while ended < games:
        obs = driver.obs
        actions = bot(obs, driver.mask) if len(driver.rows) else np.zeros(0, np.int64)
        remodel = (layout.get(obs, "asker_kind") == 1) & (layout.get(obs, "asker") == card_number("Remodel"))
        remodel &= (layout.get(obs, "step") == 0) & (driver.game < games)
        trashed += int(remodel.sum())
        of_them += int((actions[remodel] == choice_of("Province")).sum())
        ended += sum(e.game < games for e in driver.step(actions))
    print(f"\nFirst Game, goal 2: Remodel trashed {trashed} cards, {of_them} of them Provinces.")


def main() -> None:
    p = argparse.ArgumentParser()
    sub = p.add_subparsers(dest="command", required=True)
    s = sub.add_parser("search")
    s.add_argument("--kingdom", action="append", choices=tuple(SETS))
    s.add_argument("--goal", type=int, action="append", choices=tuple(GOALS))
    s.add_argument("--seed", type=int, default=SEEDS["search"])
    s.add_argument("--population", type=int, default=40)
    s.add_argument("--evaluations", type=int, default=1000)
    s.add_argument("--processes", type=int, default=4)
    s.add_argument("--random", action="store_true")
    s.add_argument("--out", type=Path, default=DATA)
    s.add_argument("--log", type=Path)
    r = sub.add_parser("report")
    r.add_argument("path", type=Path, nargs="?", default=DATA)
    r.add_argument("--rows", type=int, default=ROWS)
    r.add_argument("--goal", type=int, action="append", choices=tuple(GOALS))
    t = sub.add_parser("provinces")
    t.add_argument("path", type=Path, nargs="?", default=DATA)
    args = p.parse_args()
    if args.command == "report":
        report(args.path, args.rows, args.goal)
        return
    if args.command == "provinces":
        provinces(args.path)
        return
    refuse_shared_seeds(SEEDS | {"search": args.seed})
    jobs = [(k, g, args) for g in (args.goal or GOALS) for k in (args.kingdom or SETS)]
    found = json.loads(args.out.read_text()) if args.out.exists() else {}
    with multiprocessing.Pool(args.processes) as pool:
        for kingdom, goal, genome, lines in pool.imap_unordered(task, jobs):
            found.setdefault(kingdom, {})[str(goal)] = genome
            write(args.out, found)
            print("\n".join(lines), flush=True)


if __name__ == "__main__":
    main()
