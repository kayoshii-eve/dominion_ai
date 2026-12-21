"""One learner beside an idle seat: candidate (a) of docs/design/one-player-form.md.

The engine has two seats. One seat is the learner; the other, the idle seat, answers every
decision with Stop where Stop is offered and with its lowest legal entry where it is not, so it
plays no card and gains nothing. The run prints, over complete games, the learner's own turn on
which it gained its 4th and its 8th Province and on which the game ended on three empty piles,
the games cut by the turn limit, and the wall time.

    uv run --locked python examples/solitaire.py --games 2000 --rows 256 --seed 1
    uv run --locked python examples/solitaire.py --games 2000 --rows 256 --seed 1 --learner piles

``--kingdom`` names a recommended set of the base-set rulebook (``SETS``). ``--learner`` picks
the buy rule: ``money`` (``dominion.policies.BigMoney``), ``witch`` or ``militia`` (BigMoney
that also buys that Attack when it cannot afford a Gold, and plays it), or ``piles`` (buys an
Estate, else the cheapest kingdom card it can, else a Curse, to end the game on three empty
piles).
"""

from __future__ import annotations

import argparse
import time
from collections.abc import Callable
from dataclasses import dataclass, field

import numpy as np

import dominion as dm
from dominion.layout import FIELDS, PHASES, ZONES, get
from dominion.policies import BigMoney, choice_of

SETS = {
    "First Game": ("Cellar", "Market", "Merchant", "Militia", "Mine", "Moat", "Remodel", "Smithy", "Village", "Workshop"),
    "Size Distortion": ("Artisan", "Bandit", "Bureaucrat", "Chapel", "Festival", "Gardens", "Sentry", "Throne Room", "Witch", "Workshop"),
    "Deck Top": ("Artisan", "Bureaucrat", "Council Room", "Festival", "Harbinger", "Laboratory", "Moneylender", "Sentry", "Vassal", "Village"),
    "Sleight of Hand": ("Cellar", "Council Room", "Festival", "Gardens", "Library", "Harbinger", "Militia", "Poacher", "Smithy", "Throne Room"),
    "Improvements": ("Artisan", "Cellar", "Market", "Merchant", "Mine", "Moat", "Moneylender", "Poacher", "Remodel", "Witch"),
    "Silver & Gold": ("Bandit", "Bureaucrat", "Chapel", "Harbinger", "Laboratory", "Merchant", "Mine", "Moneylender", "Throne Room", "Vassal"),
}
CHEAP_CARDS = ("Cellar", "Chapel", "Moat", "Harbinger", "Merchant", "Vassal", "Village", "Workshop")
"""The base set's kingdom cards that cost 2, then those that cost 3: with the Estates and the
Curses, the cheapest piles."""
PROVINCE_GOALS = (4, 8)
PROVINCES = 8
STARTING_ESTATES = 3
PROVINCE_VP = 6

_ASKER_KIND = FIELDS["asker_kind"].offset
_ASKER = FIELDS["asker"].offset
_STEP = FIELDS["step"].offset
_TURN_NUMBER = FIELDS["turn_number"].offset
_SUPPLY = ZONES.index("supply")
_PROVINCE = dm.card_number("Province")


def decline(mask: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """The idle seat's answers: Stop where it is legal, else the lowest legal entry; and which
    rows had no Stop to give (a decision the idle seat cannot decline)."""
    stop = mask[:, dm.STOP]
    actions = mask.argmax(axis=1).astype(np.int64)
    actions[stop] = dm.STOP
    return actions, ~stop


def own_turn_of(turn_number: np.ndarray, seat: np.ndarray) -> np.ndarray:
    """The learner's own turn, counted from 1, at a decision of turn number ``turn_number`` (it
    counts both seats' turns from 1) when the learner sits at ``seat``: exact in a kingdom
    without extra turns."""
    return (turn_number.astype(np.int64) + 1 - seat) // 2


def supply_left(obs: np.ndarray) -> np.ndarray:
    """The cards left in each Supply pile of each row, by the row's card slots, as int64."""
    return get(obs, "known")[:, _SUPPLY, :].astype(np.int64)


def provinces_gained(obs: np.ndarray) -> np.ndarray:
    """Provinces gone from the Supply, read from each row. The idle seat gains none, so they are
    the learner's."""
    column = get(obs, "card") == _PROVINCE
    return PROVINCES - (supply_left(obs) * column).sum(axis=1)


def empty_piles(obs: np.ndarray, left: np.ndarray) -> np.ndarray:
    """The empty Supply piles of each row, given the cards ``left`` in each slot. Every pile
    counts, the Province pile too, as the engine counts them for the end of a game; the slots
    past the game's kinds hold no card (-1) and are no pile."""
    return ((get(obs, "card") >= 0) & (left == 0)).sum(axis=1)


def after_answer(obs: np.ndarray, actions: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Each row's Provinces gained and empty Supply piles once ``actions`` answer the decisions
    of ``obs``. A game's last position is never returned, so this is how its end is read: the
    position before the last step, with that step's answer applied. The answer changes the Supply
    only when it buys (a card entry at the buy phase); a game that ends on any other answer is
    read as if the Supply did not change, which ``run`` checks against the end rule."""
    left = supply_left(obs)
    buy = (obs[:, _ASKER_KIND] == 0) & (obs[:, _STEP] == 0) & (obs[:, _ASKER] == PHASES.index("buy"))
    buy &= actions >= dm.FIRST_CARD
    bought = get(obs, "card") == (actions - dm.FIRST_CARD)[:, None]
    left = left - (bought & buy[:, None])
    column = get(obs, "card") == _PROVINCE
    return PROVINCES - (left * column).sum(axis=1), empty_piles(obs, left)


@dataclass
class Solitaire:
    """Complete games of one learner beside an idle seat. Each list holds, per game that reached
    the goal, the learner's own turn on which it did: ``provinces[k]`` the turn of the k-th
    Province gained, ``piles`` the turn the game ended with three or more empty Supply piles
    (the Province pile counts as one). A game that ends with the Provinces gone and three piles
    empty in the same turn is in both lists. A game cut by the turn limit counts in ``limited``
    and in a list only for a Province goal it reached before the cut, never in ``piles``."""

    games: int = 0
    limited: int = 0
    forced: int = 0
    decisions: list[int] = field(default_factory=lambda: [0, 0])
    idle_points: list[int] = field(default_factory=list)
    provinces: dict[int, list[int]] = field(default_factory=lambda: {k: [] for k in PROVINCE_GOALS})
    piles: list[int] = field(default_factory=list)

    def summary(self) -> str:
        lines = [
            f"games {self.games}, ended at the turn limit {self.limited}",
            f"decisions: learner {self.decisions[0]}, idle seat {self.decisions[1]},"
            f" of which the idle seat could not decline {self.forced}",
            f"idle seat's final points: mean {np.mean(self.idle_points):.2f}, lowest {min(self.idle_points)}"
            if self.idle_points
            else "idle seat's final points: no game ended by the rules",
        ]
        goals = [(f"{k}th Province", self.provinces[k]) for k in PROVINCE_GOALS] + [("three or more empty piles", self.piles)]
        for name, turns in goals:
            t = np.array(turns)
            if len(t):
                lines.append(
                    f"{name}: reached in {len(t)} games, mean turn {t.mean():.2f}, median {np.median(t):.0f},"
                    f" 10th to 90th percentile {np.percentile(t, 10):.0f} to {np.percentile(t, 90):.0f}"
                )
            else:
                lines.append(f"{name}: reached in no game")
        return "\n".join(lines)


def run(
    env: dm.VecEnv,
    learner: Callable[[np.ndarray, np.ndarray], np.ndarray],
    games: int,
    province_points: bool = False,
) -> Solitaire:
    """Plays ``games`` complete games with ``learner`` as agent A and the idle seat as agent B.

    The learner's own turn at a row is ``own_turn_of``. A Province that leaves the Supply in a
    step is dated to the learner's decision that step answered, and a game's end to the learner's
    decision its last step answered. The last position of a game is never returned, so its
    Provinces and empty piles are read by ``after_answer`` (the position before the last step
    with that step's buy applied); when ``province_points`` says the learner's points are its
    Provinces and starting Estates only, the final score must give the same Provinces.
    ``AssertionError`` when a Province leaves the Supply after a step that answered the idle
    seat, when a game ends after such a step, when a game ended by the rules is read as neither
    Provinces gone nor three empty piles (the read of its end is wrong), or when the final score
    disagrees with the Provinces read."""
    out = Solitaire()
    batch = env.reset()
    gained = np.zeros(env.n, np.int64)
    turn_at = {k: np.zeros(env.n, np.int64) for k in PROVINCE_GOALS}
    while out.games < games:
        mine = batch.seat == batch.seat_a
        actions = np.zeros(env.n, np.int64)
        rows, idle = np.flatnonzero(mine), np.flatnonzero(~mine)
        if len(rows):
            actions[rows] = learner(batch.obs[rows].copy(), batch.mask[rows].copy())
        if len(idle):
            actions[idle], forced = decline(batch.mask[idle])
            out.forced += int(forced.sum())
        out.decisions[0] += len(rows)
        out.decisions[1] += len(idle)
        own_turn = own_turn_of(batch.obs[:, _TURN_NUMBER], batch.seat)
        final_provinces, final_empty = after_answer(batch.obs, actions)
        batch = env.step(actions, out=batch)
        now = provinces_gained(batch.obs)
        going = ~batch.done
        rose = going & (now > gained)
        assert not (rose & ~mine).any(), "a Province left the Supply after the idle seat's decision"
        for k in PROVINCE_GOALS:
            hit = rose & (gained < k) & (now >= k)
            turn_at[k][hit] = own_turn[hit]
        gained[going] = now[going]
        for i in np.flatnonzero(batch.done):
            if out.games < games:
                out.games += 1
                if batch.ended_limit[i]:
                    out.limited += 1
                else:
                    assert mine[i], f"game {batch.ended_game[i]} ended after the idle seat's decision"
                    end = int(own_turn[i])
                    seat = int(batch.ended_seat_a[i])
                    score = int(batch.score[i, seat])
                    out.idle_points.append(int(batch.score[i, 1 - seat]))
                    final, empty = int(final_provinces[i]), int(final_empty[i])
                    if province_points:
                        points, rest = divmod(score - STARTING_ESTATES, PROVINCE_VP)
                        assert rest == 0 and points == final, f"game {batch.ended_game[i]}: score {score}"
                    assert final == PROVINCES or empty >= 3, f"game {batch.ended_game[i]}: end not read"
                    for k in PROVINCE_GOALS:
                        if final >= k and not turn_at[k][i]:
                            turn_at[k][i] = end
                    if empty >= 3:
                        out.piles.append(end)
                for k in PROVINCE_GOALS:
                    if turn_at[k][i]:
                        out.provinces[k].append(int(turn_at[k][i]))
            for k in PROVINCE_GOALS:
                turn_at[k][i] = 0
            gained[i] = now[i]
    return out


class Buys(BigMoney):
    """BigMoney's turn with another buy order; with ``play``, plays that card when it can."""

    def __init__(self, seed: int, buys: tuple[str, ...], play: str | None = None):
        self.BUYS = buys
        super().__init__(seed)
        self.play = choice_of(play) if play else None

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        actions = super().__call__(obs, mask)
        if self.play:
            action = (obs[:, _ASKER_KIND] == 0) & (obs[:, _ASKER] == PHASES.index("action"))
            actions[action & mask[:, self.play]] = self.play
        return actions


def learner_of(name: str, kingdom: tuple[str, ...], seed: int) -> Callable[[np.ndarray, np.ndarray], np.ndarray]:
    if name == "money":
        return BigMoney(seed)
    if name in ("witch", "militia"):
        card = name.capitalize()
        if card not in kingdom:
            raise SystemExit(f"{card} is not in the kingdom")
        return Buys(seed, ("Province", "Gold", card, "Silver"), card)
    return Buys(seed, ("Estate", *(c for c in CHEAP_CARDS if c in kingdom), "Curse"))


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--games", type=int, default=2000)
    p.add_argument("--rows", type=int, default=256)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--turn-limit", type=int, default=dm.DEFAULT_TURN_LIMIT)
    p.add_argument("--kingdom", choices=tuple(SETS), default="First Game")
    p.add_argument("--learner", choices=("money", "witch", "militia", "piles"), default="money")
    args = p.parse_args()
    kingdom = SETS[args.kingdom]
    learner = learner_of(args.learner, kingdom, args.seed)
    env = dm.VecEnv(args.rows, args.seed, kingdom=kingdom, turn_limit=args.turn_limit)
    start = time.perf_counter()
    result = run(env, learner, args.games, province_points=args.learner != "piles")
    seconds = time.perf_counter() - start
    print(f"seed {args.seed}, {args.rows} games at a time, {args.kingdom}, learner {args.learner}, turn limit {args.turn_limit}")
    print(result.summary())
    print(f"seconds {seconds:.1f}, of which in the engine {env.timing()['engine_ns'] / 1e9:.1f}")


if __name__ == "__main__":
    main()
