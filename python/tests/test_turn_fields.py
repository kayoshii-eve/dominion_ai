"""The turn's counters in a row, from Python: after every answer of a whole game, both players'
rows hold the Actions, Buys, coins and plays that the cards answered add up to. The expected
values come from the table below, not from the engine."""

from collections import Counter

import dominion as dm
from dominion import layout
from dominion.policies import Uniform, choice_of

KINGDOM = ["Festival", "Market", "Village", "Laboratory", "Smithy", "Cellar", "Chapel", "Moat", "Gardens", "Harbinger"]
GIVES = {
    "Festival": (2, 1, 2),
    "Market": (1, 1, 1),
    "Village": (2, 0, 0),
    "Laboratory": (1, 0, 0),
    "Smithy": (0, 0, 0),
    "Cellar": (1, 0, 0),
    "Chapel": (0, 0, 0),
    "Moat": (0, 0, 0),
    "Harbinger": (1, 0, 0),
}
"""Actions, Buys and coins each Action card adds when played."""
TREASURES = {"Copper": 1, "Silver": 2, "Gold": 3}
COSTS = {"Copper": 0, "Silver": 3, "Gold": 6, "Estate": 2, "Duchy": 5, "Province": 8, "Curse": 0}
COSTS |= {"Festival": 5, "Market": 5, "Village": 3, "Laboratory": 5, "Smithy": 4}
COSTS |= {"Cellar": 2, "Chapel": 2, "Moat": 2, "Gardens": 4, "Harbinger": 3}
PREFERRED = ("Festival", "Market", "Village", "Gold", "Silver")
PLAY_ALL = 0
NAMES = {choice_of(c): c for c in COSTS}


class Turn:
    def __init__(self, number: int):
        self.number, self.actions, self.buys, self.coins, self.bought = number, 1, 1, 0, 0
        self.played: Counter[str] = Counter()

    def answer(self, obs, action: int) -> None:
        """What `action` changes, when it answers a decision of the turn structure."""
        if layout.get(obs, "asker_kind") != 0:
            return
        phase = layout.PHASES[layout.get(obs, "asker")]
        card = NAMES.get(action)
        if phase == "action" and card:
            actions, buys, coins = GIVES[card]
            self.actions += actions - 1
            self.buys += buys
            self.coins += coins
            self.played[card] += 1
        elif phase == "treasure" and card:
            self.coins += TREASURES[card]
            self.played[card] += 1
        elif phase == "treasure" and action == PLAY_ALL:
            kinds = list(layout.get(obs, "card"))
            hand = layout.get(obs, "known")[layout.ZONES.index(f"hand{layout.get(obs, 'viewer')}")]
            for name, value in TREASURES.items():
                n = int(hand[kinds.index(dm.card_number(name))])
                self.coins += value * n
                self.played[name] += n
        elif phase == "buy" and card:
            self.coins -= COSTS[card]
            self.buys -= 1
            self.bought = 1


def check(g: dm.Game, turn: Turn) -> None:
    for viewer in (0, 1):
        obs = g.observe(viewer)[0]
        row = {n: int(layout.get(obs, n)) for n in ("turn_actions", "turn_buys", "turn_coins", "turn_bought")}
        assert row == {
            "turn_actions": turn.actions,
            "turn_buys": turn.buys,
            "turn_coins": turn.coins,
            "turn_bought": turn.bought,
        }, (turn.number, viewer)
        played = {
            dm.card_name(int(c)): int(n)
            for c, n in zip(layout.get(obs, "card"), layout.get(obs, "turn_played"))
            if n
        }
        assert played == dict(+turn.played), (turn.number, viewer)
        assert int(layout.get(obs, "turn_potions")) == 0
        assert int(layout.get(obs, "turn_kind")) == 0
        assert (layout.get(obs, "pile_trait") == -1).all()


def test_the_counters_follow_every_answer_of_a_game_with_market_and_festival():
    played: Counter[str] = Counter()
    most_coins = 0
    for seed in range(5):
        g, policy = dm.Game(KINGDOM, seed), Uniform(seed)
        turn = Turn(1)
        while not g.over:
            check(g, turn)
            actor = g.decision[0]
            obs, mask = g.observe(actor)
            action = next((choice_of(c) for c in PREFERRED if mask[choice_of(c)]), None)
            if action is None:
                action = int(policy(None, mask[None])[0])
            turn.answer(obs, action)
            most_coins = max(most_coins, turn.coins)
            g.step(action)
            number = int(layout.get(g.observe(0)[0], "turn_number"))
            if number != turn.number:
                played += turn.played
                turn = Turn(number)
    assert played["Festival"] > 0 and played["Market"] > 0
    assert most_coins >= 8, "a turn that adds Action coins and Treasures"
