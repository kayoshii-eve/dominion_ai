"""The landscape fields of a row from Python: Debt, Way of the Mouse and the card it sets aside, and the Event
Inheritance with the card under each player's token. A game with all of them runs to its end, the
rows have the documented length, and the new fields hold the engine's values at scripted positions
(the position is reached by a policy that prefers one card, and the value is known from the cards)."""

import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.policies import PAY_DEBT, Uniform, choice_of

KINGDOM = ["Overlord", "Village", "Smithy", "Militia", "Moat", "Market", "Cellar", "Chapel", "Library", "Witch"]
WAY, EVENT = "Way of the Mouse", "Inheritance"
MOUSE = "Harbinger"
"""A kingdom Action card that is not one of the ten piles: the Way sets it aside."""
OVERLORD_DEBT = 8
NO_CARD = -1
WAY_CHOICE_STEP = 2
"""`DecisionKind::step` of the turn structure's Way choice; Stop answers with the card's own text."""


def build(seed: int, **kw) -> dm.Game:
    return dm.Game(KINGDOM, seed, landscapes=[EVENT, WAY], mouse=MOUSE, **kw)


def field(obs: np.ndarray, name: str):
    return layout.get(obs, name)


def prefer(g: dm.Game, policy: Uniform, cards: tuple[str, ...]) -> int:
    """The first of `cards` the decision offers, else a uniform legal answer."""
    mask = g.legal_mask()
    for c in cards:
        if mask[choice_of(c)]:
            return choice_of(c)
    return int(policy(None, mask[None])[0])


def reach(cards: tuple[str, ...], reached, limit: int = 20000) -> tuple[dm.Game, int]:
    """The first of seeds 0 to 59 whose game, answered by `prefer`, makes `reached(game)` true."""
    for seed in range(60):
        g = build(seed, auto_single=False)
        policy = Uniform(seed)
        for _ in range(limit):
            if g.over:
                break
            if reached(g):
                return g, seed
            g.step(prefer(g, policy, cards))
    raise AssertionError("no game of seeds 0 to 59 reached the position")


def rows(g: dm.Game):
    return [g.observe(v)[0] for v in (0, 1)]


def test_the_encoding_names_the_landscape_fields():
    assert dm.ENCODING_VERSION == 6
    names = list(layout.FIELDS)
    for name in ("debt", "landscapes", "mouse", "inherited_bought", "inherited_card"):
        assert name in names
    assert layout.FIELDS["debt"].shape == (2,)
    assert layout.FIELDS["landscapes"].shape == (6,)
    assert layout.FIELDS["mouse"].shape == ()
    assert layout.FIELDS["known"].shape == (16, dm.KINDS)
    assert layout.ZONES[-2:] == ["possessed_trash0", "possessed_trash1"]
    assert sum(f.length for f in layout.FIELDS.values()) == dm.OBS_LEN
    first = rows(build(1))[0]
    assert first.shape == (dm.OBS_LEN,) and field(first, "version") == 6


def test_a_game_with_overlord_the_way_and_the_event_runs_to_its_end_from_python():
    ways, debts, bought = 0, 0, 0
    for seed in range(8):
        g = build(seed)
        policy = Uniform(seed)
        for _ in range(20000):
            if g.over:
                break
            actor = g.decision[0]
            obs, mask = g.observe(actor)
            assert obs.shape == (dm.OBS_LEN,) and field(obs, "version") == 6
            assert list(field(obs, "landscapes")) == sorted(dm.card_number(c) for c in (WAY, EVENT)) + [-1] * 4
            assert field(obs, "mouse") == dm.card_number(MOUSE)
            debts += int(field(obs, "debt").any())
            bought += int(field(obs, "inherited_bought").any())
            kind, asker, step = g.decision[2:]
            if kind == 0 and step == WAY_CHOICE_STEP:
                ways += 1
                assert set(np.flatnonzero(mask)) - {PAY_DEBT} == {dm.STOP, choice_of(WAY)}, "the card's own text, or the Way"
            # Random legal answers, except that the Event is taken whenever it is offered.
            g.step(prefer(g, policy, (EVENT,)))
        assert g.over, f"game {seed} did not end"
    assert ways > 0 and debts > 0 and bought > 0, (ways, debts, bought)


def test_debt_is_each_players_own_in_both_rows():
    def owes(g):
        return any(field(r, "debt").any() for r in rows(g))

    g, _ = reach(("Overlord",), owes)
    mine, theirs = rows(g)
    assert list(field(mine, "debt")) == list(field(theirs, "debt")), "Debt is public"
    debt = list(field(mine, "debt"))
    assert sorted(debt) == [0, OVERLORD_DEBT]
    assert field(mine, "viewer") == 0 and field(theirs, "viewer") == 1


def test_the_event_is_bought_and_its_card_sits_under_the_buyers_token():
    def placed(g):
        return any(field(r, "inherited_card").max() >= 0 for r in rows(g))

    g, _ = reach((EVENT,), placed)
    for r in rows(g):
        bought = list(field(r, "inherited_bought"))
        card = list(field(r, "inherited_card"))
        assert sorted(bought) == [0, 1], "one player bought it"
        buyer = bought.index(1)
        assert card[1 - buyer] == NO_CARD
        assert dm.card_name(card[buyer]) in KINGDOM, "a card of the kingdom lies under the token"
    assert list(field(rows(g)[0], "inherited_card")) == list(field(rows(g)[1], "inherited_card"))


def test_the_event_is_a_legal_buy_before_it_is_bought():
    def offered(g):
        return bool(g.legal_mask()[choice_of(EVENT)])

    g, _ = reach((), offered)
    actor = g.decision[0]
    obs, mask = g.observe(actor)
    assert mask[choice_of(EVENT)]
    legal = field(obs, "legal")[: field(obs, "legal_len")]
    assert choice_of(EVENT) in legal
    assert dm.card_number(EVENT) in field(obs, "landscapes")
    assert not field(obs, "inherited_bought").any()


def test_a_game_without_landscapes_has_none_in_its_rows():
    g = dm.Game(KINGDOM, 3)
    obs = g.observe(0)[0]
    assert list(field(obs, "landscapes")) == [-1] * 6
    assert field(obs, "mouse") == -1
    assert list(field(obs, "debt")) == [0, 0]
    assert list(field(obs, "inherited_card")) == [-1, -1]


def test_the_batch_environment_names_landscapes_and_steps_them():
    env = dm.VecEnv(8, 5, KINGDOM, turn_limit=30, landscapes=[WAY, EVENT], mouse=MOUSE)
    batch = env.reset()
    policy = Uniform(5)
    done = 0
    for _ in range(600):
        assert batch.obs.shape == (8, dm.OBS_LEN)
        assert (field(batch.obs, "version") == 6).all()
        assert (field(batch.obs, "mouse") == dm.card_number(MOUSE)).all()
        assert (field(batch.obs, "landscapes")[:, 0] == dm.card_number(EVENT)).all()
        batch = env.step(policy(batch.obs, batch.mask))
        done += int(batch.done.sum())
    assert done > 0


def test_setup_errors_come_back_as_value_errors_with_the_engines_message():
    with pytest.raises(ValueError, match="Way of the Mouse: the Way has no card named"):
        dm.VecEnv(2, 1, KINGDOM, landscapes=[WAY])
    with pytest.raises(ValueError, match="Way of the Mouse: the Way has no card named"):
        dm.Game(KINGDOM, 1, landscapes=[WAY])
    with pytest.raises(ValueError, match="Harbinger cannot be Way of the Mouse's card"):
        dm.Game(KINGDOM, 1, landscapes=[EVENT], mouse=MOUSE)
    with pytest.raises(ValueError, match="Village is not a landscape"):
        dm.VecEnv(2, 1, KINGDOM, landscapes=["Village"])
    with pytest.raises(ValueError, match="no card named 'Nothing'"):
        dm.Game(KINGDOM, 1, landscapes=["Nothing"])
    with pytest.raises(ValueError, match="need a named kingdom"):
        dm.VecEnv(2, 1, landscapes=[EVENT])
    with pytest.raises(ValueError, match="is named twice"):
        dm.Game(KINGDOM, 1, landscapes=[EVENT, EVENT])


def test_no_setup_message_states_a_maximum_of_zero():
    """A Way or an Event was once refused with a maximum of 0 (a row could not hold it). Both are
    accepted now, and no error of this package says that something fits 0 times."""
    for landscapes, mouse in (([WAY], MOUSE), ([EVENT], None), ([WAY, EVENT], MOUSE)):
        dm.VecEnv(2, 1, KINGDOM, landscapes=landscapes, mouse=mouse).reset()
        dm.Game(KINGDOM, 1, landscapes=landscapes, mouse=mouse)


def test_each_plain_way_is_offered_and_its_game_runs_to_the_end_from_python():
    ways = ("Way of the Butterfly", "Way of the Goat", "Way of the Horse", "Way of the Mole", "Way of the Monkey",
            "Way of the Mule", "Way of the Otter", "Way of the Owl", "Way of the Ox", "Way of the Pig",
            "Way of the Rat", "Way of the Sheep", "Way of the Squirrel")
    for way in ways:
        g = dm.Game(KINGDOM, 7, landscapes=[way], auto_single=False)
        policy = Uniform(7)
        used = 0
        for _ in range(20000):
            if g.over:
                break
            actor = g.decision[0]
            kind, asker, step = g.decision[2:]
            _, mask = g.observe(actor)
            choice = int(policy(None, mask[None])[0])
            used += int(kind == 0 and step == WAY_CHOICE_STEP and choice != dm.STOP)
            g.step(choice)
        assert used > 0, way
