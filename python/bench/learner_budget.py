"""What a first learner faces in solitaire, and how fast it can be fed: docs/design/stage1-learner.md.

Two parts, both on candidate (a) of docs/design/one-player-form.md (the learner beside an idle
seat that answers Stop, else its lowest legal entry):

``problem`` plays complete games with a fixed bot as the learner and prints, over the learner's
rows only, the decisions per game and per own turn, how many have one legal entry (forced), the
legal entries per decision by kind of decision, and how many entries of each field of the row
ever change (a field that never changes over the run is dead for that run).

``speed`` feeds a NumPy policy (a two-layer perceptron over the row, random weights, sampling from
the masked softmax) through VecEnv at several batch sizes and times each part: the policy, the idle
seat's answers, the step call and, inside it, the engine's own counters. Then one forward and
backward pass of the same network over a batch, in NumPy, as the cost of a training step on the
CPU. ``rollout`` plays whole games one decision at a time through the single-game handle, as a
search would from a sampled position.

    uv run --locked python bench/learner_budget.py problem --games 2000
    uv run --locked python bench/learner_budget.py speed --sizes 64,256,1024 --seconds 20
    uv run --locked python bench/learner_budget.py rollout --games 200
    uv run --locked python bench/learner_budget.py goal2 --learner smithy-plain --seed 10001
    uv run --locked python bench/learner_budget.py search

``goal2`` plays a fixed rule as the learner and prints the own turn of its 8th Province (goal 2 of
docs/design/one-player-form.md) over 2,000 games, read the way examples/solitaire.py reads it.
``search`` tries a small grid of Smithy rules without end-game buying on one seed and prints the
mean turn of each, to pick the "pure-goal" rule of docs/design/stage1-learner.md.
"""

import os

for _var in ("VECLIB_MAXIMUM_THREADS", "OPENBLAS_NUM_THREADS", "OMP_NUM_THREADS"):
    os.environ.setdefault(_var, "4")

import argparse  # noqa: E402
import sys  # noqa: E402
import time  # noqa: E402
from collections import defaultdict  # noqa: E402
from dataclasses import dataclass  # noqa: E402
from pathlib import Path  # noqa: E402

import numpy as np  # noqa: E402

import dominion as dm  # noqa: E402
from dominion import bots  # noqa: E402
from dominion.layout import FIELDS, PHASES  # noqa: E402
from dominion.policies import BigMoney, Uniform  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "examples"))
from solitaire import SETS, decline, own_turn_of, run  # noqa: E402

ENDGAME = ("Duchy", "Estate")


def plain(bot: type[bots.RuleBot]) -> type[bots.RuleBot]:
    """The same bot with its end-game buying (Duchy and Estate) removed."""
    return type(f"{bot.__name__}Plain", (bot,), {"RULES": tuple(r for r in bot.RULES if r.card not in ENDGAME)})


@dataclass(frozen=True)
class OwnAtLeast:
    """The viewer owns at least ``n`` copies of ``card``."""

    card: str
    n: int

    def holds(self, view: bots.View) -> np.ndarray:
        return view.own_count(self.card) >= self.n


def pure_goal(gold: int, second: int) -> type[bots.RuleBot]:
    """A Smithy rule for goal 2 alone: no end-game buying; a Province only once the deck holds
    ``gold`` Golds; the second Smithy once the deck holds ``second`` cards."""

    class PureGoal(bots.RuleBot):
        RULES = (
            bots.Rule("Province", OwnAtLeast("Gold", gold)),
            bots.Rule("Gold"),
            bots.Rule("Smithy", bots.OwnAtMost("Smithy", 0)),
            bots.Rule("Smithy", bots.OwnAtMost("Smithy", 1), bots.OwnTotalAtLeast(second)),
            bots.Rule("Silver"),
        )
        PLAYS = ("Smithy",)

    return PureGoal


PURE_GOAL = (3, 16)
"""(Golds before the first Province, deck size for the second Smithy) of the ``smithy-pure`` learner,
picked by ``search``."""

LEARNERS = {
    "money": BigMoney,
    "money-greening": bots.BigMoneyGreening,
    "smithy": bots.BigSmithy,
    "smithy-plain": plain(bots.BigSmithy),
    "militia": bots.BigMilitia,
    "militia-plain": plain(bots.BigMilitia),
    "smithy-pure": pure_goal(*PURE_GOAL),
    "uniform": Uniform,
}

_ASKER_KIND = FIELDS["asker_kind"].offset
_ASKER = FIELDS["asker"].offset
_STEP = FIELDS["step"].offset
_TURN = FIELDS["turn_number"].offset


def kind_of(obs: np.ndarray) -> list[str]:
    """A name per row for the kind of decision: a phase of the turn at its first step, another
    step of the turn's structure, or the card that asks."""
    out = []
    for kind, asker, step in zip(obs[:, _ASKER_KIND], obs[:, _ASKER], obs[:, _STEP], strict=True):
        if kind == 0:
            out.append(PHASES[asker] if step == 0 else f"{PHASES[asker]} step {step}")
        else:
            out.append(f"card {dm.card_name(int(asker))}")
    return out


def problem(learner_name: str, kingdom: str | None, games: int, rows: int, seed: int, auto_single: bool, limit: int) -> None:
    names = SETS[kingdom] if kingdom else None
    env = dm.VecEnv(rows, seed, kingdom=names, auto_single=auto_single, turn_limit=limit)
    learner = LEARNERS[learner_name](seed + 1000)
    batch = env.reset()
    per_game = np.zeros(rows, np.int64)
    forced_game = np.zeros(rows, np.int64)
    last_turn = np.zeros(rows, np.int64)
    decisions, forced, turns, limited, done = [], [], [], 0, 0
    legal = defaultdict(list)
    lo = np.full(dm.OBS_LEN, np.iinfo(np.int16).max, np.int64)
    hi = np.full(dm.OBS_LEN, np.iinfo(np.int16).min, np.int64)
    while done < games:
        mine = batch.seat == batch.seat_a
        rows_a = np.flatnonzero(mine)
        actions, _ = decline(batch.mask)
        if len(rows_a):
            obs, mask = batch.obs[rows_a].copy(), batch.mask[rows_a].copy()
            actions[rows_a] = learner(obs, mask)
            count = mask.sum(axis=1)
            for k, c in zip(kind_of(obs), count, strict=True):
                legal[k].append(int(c))
            per_game[rows_a] += 1
            forced_game[rows_a] += count == 1
            last_turn[rows_a] = own_turn_of(obs[:, _TURN], batch.seat[rows_a])
            lo = np.minimum(lo, obs.min(axis=0))
            hi = np.maximum(hi, obs.max(axis=0))
        batch = env.step(actions, out=batch)
        for i in np.flatnonzero(batch.done):
            if done < games:
                done += 1
                if batch.ended_limit[i]:
                    limited += 1
                else:
                    decisions.append(per_game[i])
                    forced.append(forced_game[i])
                    turns.append(last_turn[i])
            per_game[i] = forced_game[i] = last_turn[i] = 0
    d, f, t = np.array(decisions), np.array(forced), np.array(turns)
    print(f"problem: learner {learner_name}, kingdom {kingdom or 'random'}, auto_single {auto_single}, seed {seed}, rows {rows}")
    print(f"games {done}, ended at the turn limit {limited}, ended by the rules {len(d)}")
    if len(d):
        print(
            f"per game ended by the rules: learner decisions mean {d.mean():.1f} (10th to 90th {np.percentile(d, 10):.0f} to {np.percentile(d, 90):.0f}),"
            f" own turns mean {t.mean():.2f}, decisions per own turn {d.sum() / t.sum():.2f},"
            f" forced (one legal entry) {f.sum()} of {d.sum()} ({f.sum() / d.sum():.3f})"
        )
    total = sum(len(v) for v in legal.values())
    entries = np.concatenate([np.array(v) for v in legal.values()])
    print(f"legal entries per learner decision over all {total}: mean {entries.mean():.2f}")
    print(f"learner decisions by kind ({total} in all): kind, share, mean legal entries, max, forced share")
    for k, v in sorted(legal.items(), key=lambda kv: -len(kv[1])):
        a = np.array(v)
        print(f"  {k:28s} {len(a) / total:.3f} {a.mean():6.2f} {a.max():4d} {(a == 1).mean():.3f}")
    live = hi != lo
    print(f"row entries that changed over the learner's rows: {int(live.sum())} of {dm.OBS_LEN}")
    for name, field in FIELDS.items():
        n = int(live[field.offset : field.offset + field.length].sum())
        print(f"  {name:18s} {n:5d} of {field.length}")


def goal2_turns(learner_name: str, games: int, rows: int, seed: int, kingdom: str, limit: int, learner=None) -> tuple[np.ndarray, int]:
    """The own turn of the 8th Province in each game that reached it, and the games cut by the limit."""
    env = dm.VecEnv(rows, seed, kingdom=SETS[kingdom], turn_limit=limit)
    result = run(env, learner or LEARNERS[learner_name](seed + 1000), games)
    return np.array(result.provinces[8]), result.limited


def goal2(learner_name: str, games: int, rows: int, seed: int, kingdom: str, limit: int) -> None:
    t, cut = goal2_turns(learner_name, games, rows, seed, kingdom, limit)
    print(
        f"goal2: learner {learner_name}, kingdom {kingdom}, seed {seed}, games {games}, cut by the limit {cut}, reached in {len(t)},"
        f" mean own turn {t.mean():.2f} (standard error {t.std(ddof=1) / np.sqrt(len(t)):.2f}), median {np.median(t):.0f},"
        f" 10th to 90th {np.percentile(t, 10):.0f} to {np.percentile(t, 90):.0f}"
    )


def search(games: int, rows: int, seed: int, kingdom: str, limit: int) -> None:
    print(f"search: Smithy rules without end-game buying, kingdom {kingdom}, seed {seed}, games {games}: golds_before_province second_smithy_at_deck mean_turn")
    out = []
    for gold in (0, 1, 2, 3):
        for second in (12, 16, 20, 24):
            t, cut = goal2_turns("", games, rows, seed, kingdom, limit, learner=pure_goal(gold, second)(seed + 1000))
            assert not cut and len(t) == games
            out.append((float(t.mean()), gold, second))
    for mean, gold, second in sorted(out):
        print(f"  {gold} {second} {mean:.2f}")


class Perceptron:
    """Row to logits over the 792 actions: the known counts and five scalars, two hidden layers."""

    def __init__(self, hidden: int, seed: int):
        rng = np.random.default_rng(seed)
        self.inputs = FIELDS["known"].length + 5
        sizes = [self.inputs, hidden, hidden, dm.ACTIONS]
        self.w = [(rng.standard_normal((a, b)) / np.sqrt(a)).astype(np.float32) for a, b in zip(sizes, sizes[1:], strict=False)]
        self.rng = rng

    def features(self, obs: np.ndarray) -> np.ndarray:
        k = FIELDS["known"]
        x = np.empty((len(obs), self.inputs), np.float32)
        x[:, : k.length] = obs[:, k.offset : k.offset + k.length] / 10.0
        x[:, k.length :] = obs[:, [_ASKER_KIND, _ASKER, _STEP, _TURN, FIELDS["phase"].offset]] / 10.0
        return x

    def forward(self, x: np.ndarray) -> tuple[np.ndarray, list[np.ndarray]]:
        hs = [x]
        for w in self.w[:-1]:
            hs.append(np.maximum(hs[-1] @ w, 0.0))
        return hs[-1] @ self.w[-1], hs

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        logits, _ = self.forward(self.features(obs))
        logits[~mask] = -np.inf
        uniform = np.clip(self.rng.random(logits.shape, dtype=np.float32), 1e-7, 1.0 - 1e-7)
        gumbel = -np.log(-np.log(uniform))
        return (logits + gumbel).argmax(axis=1)

    def train_step(self, x: np.ndarray, mask: np.ndarray, actions: np.ndarray, advantage: np.ndarray, lr: float = 1e-4) -> None:
        """One policy-gradient step by hand: forward, masked softmax, backward, plain SGD."""
        logits, hs = self.forward(x)
        logits[~mask] = -np.inf
        p = np.exp(logits - logits.max(axis=1, keepdims=True))
        p /= p.sum(axis=1, keepdims=True)
        g = p
        g[np.arange(len(x)), actions] -= 1.0
        g *= advantage[:, None] / len(x)
        for j in range(len(self.w) - 1, -1, -1):
            grad = hs[j].T @ g
            if j:
                g = (g @ self.w[j].T) * (hs[j] > 0)
            self.w[j] -= lr * grad


def speed(sizes: list[int], seconds: float, hidden: int, seed: int, kingdom: str) -> None:
    print(f"speed: kingdom {kingdom}, perceptron hidden {hidden}, threads {os.environ['VECLIB_MAXIMUM_THREADS']}, load {os.getloadavg()[0]:.2f}")
    print("rows learner_decisions/s all_decisions/s games/s | share of wall: policy idle engine new_games write_rows rest_of_step python_loop")
    for n in sizes:
        env = dm.VecEnv(n, seed, kingdom=SETS[kingdom])
        policy = Perceptron(hidden, seed)
        batch = env.reset()
        before = env.timing()
        t_policy = t_idle = t_step = 0.0
        learner = idle = games = 0
        start = time.perf_counter()
        while time.perf_counter() - start < seconds:
            mine = batch.seat == batch.seat_a
            rows_a, rows_b = np.flatnonzero(mine), np.flatnonzero(~mine)
            actions = np.zeros(n, np.int64)
            t1 = time.perf_counter()
            if len(rows_a):
                actions[rows_a] = policy(batch.obs[rows_a], batch.mask[rows_a])
            t2 = time.perf_counter()
            if len(rows_b):
                actions[rows_b], _ = decline(batch.mask[rows_b])
            t3 = time.perf_counter()
            env.step(actions, out=batch)
            t4 = time.perf_counter()
            t_policy += t2 - t1
            t_idle += t3 - t2
            t_step += t4 - t3
            learner += len(rows_a)
            idle += len(rows_b)
            games += int(batch.done.sum())
        wall = time.perf_counter() - start
        after = env.timing()
        engine, new, write = ((after[k] - before[k]) / 1e9 for k in ("engine_ns", "start_ns", "write_ns"))
        rest = t_step - engine - new - write
        loop = wall - t_policy - t_idle - t_step
        print(
            f"{n} {learner / wall:,.0f} {(learner + idle) / wall:,.0f} {games / wall:.1f} |"
            f" {t_policy / wall:.3f} {t_idle / wall:.3f} {engine / wall:.3f} {new / wall:.3f} {write / wall:.3f} {rest / wall:.3f} {loop / wall:.3f}"
        )
    policy = Perceptron(hidden, seed)
    rng = np.random.default_rng(seed)
    for b in (1024, 4096):
        x = rng.random((b, policy.inputs), dtype=np.float32)
        mask = rng.random((b, dm.ACTIONS)) < 0.02
        mask[:, dm.STOP] = True
        actions = np.full(b, dm.STOP)
        advantage = rng.standard_normal(b).astype(np.float32)
        policy.train_step(x, mask, actions, advantage)
        reps = 20
        t0 = time.perf_counter()
        for _ in range(reps):
            policy.train_step(x, mask, actions, advantage)
        per = (time.perf_counter() - t0) / reps
        print(f"train step (forward and backward) on {b} rows: {per * 1e3:.1f} ms, {b / per:,.0f} rows/s")


def rollout(games: int, seed: int, kingdom: str) -> None:
    """Whole games through the single-game handle, one decision per call, with BigMoney as the
    learner on seat 0 and the idle seat on seat 1: the cost of one rollout of a search."""
    learner = BigMoney(seed)
    steps = 0
    start = time.perf_counter()
    for g in range(games):
        game = dm.Game(list(SETS[kingdom]), seed + g)
        while not game.over:
            actor = game.decision[0]
            obs, mask = game.observe(actor)
            if actor == 0:
                action = int(learner(obs[None], mask[None])[0])
            else:
                action = int(decline(mask[None])[0][0])
            game.step(action)
            steps += 1
    wall = time.perf_counter() - start
    print(f"rollout: kingdom {kingdom}, {games} games through Game, {steps / games:.1f} decisions per game,"
          f" {wall / games * 1e3:.2f} ms per game, {wall / steps * 1e6:.1f} us per decision")


def main() -> None:
    p = argparse.ArgumentParser()
    sub = p.add_subparsers(dest="part", required=True)
    a = sub.add_parser("problem")
    a.add_argument("--learner", choices=tuple(LEARNERS), default="money")
    a.add_argument("--kingdom", choices=(*SETS, "random"), default="First Game")
    a.add_argument("--games", type=int, default=2000)
    a.add_argument("--rows", type=int, default=256)
    a.add_argument("--seed", type=int, default=1)
    a.add_argument("--turn-limit", type=int, default=dm.DEFAULT_TURN_LIMIT)
    a.add_argument("--all-decisions", action="store_true", help="auto_single off: forced decisions come back too")
    b = sub.add_parser("speed")
    b.add_argument("--sizes", default="64,256,1024")
    b.add_argument("--seconds", type=float, default=20.0)
    b.add_argument("--hidden", type=int, default=256)
    b.add_argument("--seed", type=int, default=1)
    b.add_argument("--kingdom", choices=tuple(SETS), default="First Game")
    g = sub.add_parser("goal2")
    g.add_argument("--learner", choices=tuple(LEARNERS), default="money")
    g.add_argument("--games", type=int, default=2000)
    g.add_argument("--rows", type=int, default=256)
    g.add_argument("--seed", type=int, default=1)
    g.add_argument("--kingdom", choices=tuple(SETS), default="First Game")
    g.add_argument("--turn-limit", type=int, default=dm.DEFAULT_TURN_LIMIT)
    h = sub.add_parser("search")
    h.add_argument("--games", type=int, default=2000)
    h.add_argument("--rows", type=int, default=256)
    h.add_argument("--seed", type=int, default=1)
    h.add_argument("--kingdom", choices=tuple(SETS), default="First Game")
    h.add_argument("--turn-limit", type=int, default=dm.DEFAULT_TURN_LIMIT)
    c = sub.add_parser("rollout")
    c.add_argument("--games", type=int, default=200)
    c.add_argument("--seed", type=int, default=1)
    c.add_argument("--kingdom", choices=tuple(SETS), default="First Game")
    args = p.parse_args()
    if args.part == "rollout":
        rollout(args.games, args.seed, args.kingdom)
    elif args.part == "goal2":
        goal2(args.learner, args.games, args.rows, args.seed, args.kingdom, args.turn_limit)
    elif args.part == "search":
        search(args.games, args.rows, args.seed, args.kingdom, args.turn_limit)
    elif args.part == "problem":
        kingdom = None if args.kingdom == "random" else args.kingdom
        problem(args.learner, kingdom, args.games, args.rows, args.seed, not args.all_decisions, args.turn_limit)
    else:
        speed([int(s) for s in args.sizes.split(",")], args.seconds, args.hidden, args.seed, args.kingdom)


if __name__ == "__main__":
    main()
