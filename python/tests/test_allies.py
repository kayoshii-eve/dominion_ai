"""The Allies cards through ``Game``: a policy buys them, plays what it holds and reaches a
decision of each that asks one. Marquis asks only for a hand over ten, which these games rarely
reach. An Ally is offered, paid from the row's ``favors`` and asks its own question."""

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, STOP, Uniform, choice_of

KINGDOM = [
    "Town",
    "Innkeeper",
    "Marquis",
    "Hunter",
    "Sentinel",
    "Modify",
    "Carpenter",
    "Courier",
    "Barbarian",
    "Village",
]
ASKING = [c for c in KINGDOM if c not in ("Marquis", "Village")]
PLAYS = [choice_of(c) for c in KINGDOM]
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")


def test_the_allies_cards_from_python():
    asked = {dm.card_number(c): 0 for c in ASKING}
    played = {c: 0 for c in PLAYS}
    for seed in range(60):
        g = dm.Game(KINGDOM, seed, auto_single=False)
        policy = Uniform(seed)
        for _ in range(3000):
            if g.over:
                break
            mask = g.legal_mask()
            _, _, kind, asker, step = g.decision
            action = int(policy(None, mask[None])[0])
            if kind == CARD and asker in asked:
                asked[asker] += 1
            if kind == TURN and step == 0:
                prefer = PLAYS if asker == BUY else PLAYS + [PLAY_ALL]
                action = next((c for c in prefer if mask[c]), action) if seed % 2 else action
            if kind == TURN and action in played and asker != BUY:
                played[action] += 1
            g.step(action)
        if all(asked.values()) and all(played.values()):
            break
    print(f"asked={asked} played={played}")
    assert all(asked.values()) and all(played.values())


def test_an_ally_is_paid_with_the_favors_of_the_row_and_asks_its_question():
    ally, card = choice_of("Cave Dwellers"), dm.card_number("Cave Dwellers")
    g = dm.Game(["Underling", *KINGDOM[:9]], 3, landscapes=["Cave Dwellers"], auto_single=False)

    def favors():
        return layout.get(g.observe(0)[0], "favors").tolist()

    # Each player starts with one Favor, so the first question of the game is the Ally's window.
    assert g.decision == (0, 0, TURN, layout.PHASES.index("start"), 1)
    assert favors() == [1, 1]
    assert g.legal_mask().nonzero()[0].tolist() == sorted([ally, STOP])
    g.step(ally)
    assert favors() == [0, 1]
    assert g.decision == (0, 0, CARD, card, 0)
    g.step(int(g.legal_mask().nonzero()[0][0]))
    assert g.decision[2] == TURN, "with no Favor left the Ally asks no more"
    assert favors() == [0, 1]
