"""Kingdoms with a Trait from Python: ``traits`` maps each Trait to its pile. Each Trait is played to
the end, its effect shows (Cheap lowers its pile's cost, Reckless follows its pile's card twice),
the row names the pile, and a wrong mapping is refused with a message that says why."""

import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.policies import Uniform, choice_of

KINGDOM = ["Village", "Smithy", "Militia", "Moat", "Market", "Cellar", "Chapel", "Library", "Witch", "Gardens"]
PILE = {"Cheap": "Village", "Reckless": "Smithy"}
"""A pile for each Trait the engine runs."""


def traits_of(obs: np.ndarray) -> dict[str, str]:
    """``{Trait: pile}`` as one row says it."""
    cards, on = layout.get(obs, "card"), layout.get(obs, "pile_trait")
    return {dm.card_name(int(t)): dm.card_name(int(c)) for c, t in zip(cards, on) if t >= 0}


def play(game: dm.Game, seed: int, cards: tuple[str, ...], watch=lambda game, action: None) -> None:
    """Answers with the first of ``cards`` offered, else at random, until the game ends."""
    policy = Uniform(seed)
    while not game.over:
        mask = game.legal_mask()
        offered = [choice_of(c) for c in cards if mask[choice_of(c)]]
        action = offered[0] if offered else int(policy(None, mask[None])[0])
        watch(game, action)
        game.step(action)


def decider(game: dm.Game) -> np.ndarray:
    return game.observe(game.decision[0])[0]


@pytest.mark.parametrize("trait", sorted(PILE))
def test_a_game_with_each_trait_is_played_to_its_end(trait):
    pile = PILE[trait]
    game = dm.Game(KINGDOM, 3, traits={trait: pile})
    assert traits_of(game.observe(0)[0]) == {trait: pile} == traits_of(game.observe(1)[0])
    bought = []
    play(game, 3, ("Province", pile, "Gold", "Silver"), lambda g, a: bought.append(a == choice_of(pile)))
    assert any(bought) and not game.result[3], "the pile was used and the game ended by its rules"
    assert traits_of(game.observe(0)[0]) == {trait: pile}
    assert traits_of(game.determinize(0, 1).observe(0)[0]) == {trait: pile}


def test_cheap_lowers_the_cost_of_its_pile():
    """Smithy costs 4: with Cheap on it, a buy with 3 coins offers it."""
    seen = []

    def watch(game, action):
        row = decider(game)
        if layout.get(row, "phase") == layout.PHASES.index("buy") and layout.get(row, "turn_coins") == 3:
            seen.append(bool(game.legal_mask()[choice_of("Smithy")]))

    for traits, offered in (({"Cheap": "Smithy"}, True), ({}, False)):
        seen.clear()
        play(dm.Game(KINGDOM, 5, traits=traits), 5, ("Province", "Gold", "Silver"), watch)
        assert seen and set(seen) == {offered}, traits


def test_reckless_follows_its_pile_s_card_twice():
    """Smithy draws three: with Reckless, playing it takes the hand up by five (itself gone, six drawn)."""

    def hand(game, player):
        return int(layout.get(game.observe(player)[0], "size")[layout.ZONES.index(f"hand{player}")])

    for traits, grown in (({"Reckless": "Smithy"}, 5), ({}, 2)):
        game = dm.Game(KINGDOM, 11, traits=traits)
        policy = Uniform(11)
        while True:
            actor, mask = game.decision[0], game.legal_mask()
            if mask[choice_of("Smithy")] and layout.get(decider(game), "phase") == layout.PHASES.index("action"):
                before = hand(game, actor)
                game.step(choice_of("Smithy"))
                assert hand(game, actor) - before == grown, traits
                break
            offered = [choice_of(c) for c in ("Smithy", "Silver") if mask[choice_of(c)]]
            game.step(offered[0] if offered else int(policy(None, mask[None])[0]))


def test_a_batch_with_two_traits_is_played_to_the_end_of_every_game():
    traits = {"Cheap": "Village", "Reckless": "Smithy"}
    env = dm.VecEnv(8, 2, KINGDOM, traits=traits)
    policy = dm.policies.BigMoney(seed=2)
    batch = env.reset()
    ended = np.zeros(env.n, bool)
    for _ in range(20_000):
        assert all(traits_of(row) == traits for row in batch.obs)
        batch = env.step(policy(batch.obs, batch.mask), out=batch)
        assert not batch.ended_limit.any()
        ended |= batch.done
        if ended.all():
            break
    assert ended.all()
    assert traits_of(env.sample_game(0, 1).observe(int(batch.seat[0]))[0]) == traits


@pytest.mark.parametrize(("trait", "pile"), sorted(PILE.items()))
def test_a_trait_named_in_the_landscapes_too_is_the_same_game(trait, pile):
    one = dm.Game(KINGDOM, 4, traits={trait: pile}).observe(0)[0]
    both = dm.Game(KINGDOM, 4, landscapes=[trait], traits={trait: pile}).observe(0)[0]
    assert np.array_equal(one, both)


@pytest.mark.parametrize(
    ("given", "message"),
    [
        ({"traits": {"Cheap": "Gardens"}}, "Trait: Gardens: not an Action or Treasure pile"),
        ({"traits": {"Cheap": "Festival"}}, "Trait: Festival: not a pile of this kingdom"),
        ({"traits": {"Cheap": "Silver"}}, "Trait: Silver: not a pile of this kingdom"),
        ({"traits": {"Cheap": "Village", "Reckless": "Village"}}, "Trait: Village: has a Trait already"),
        ({"landscapes": ["Cheap"]}, "Trait: Cheap: no pile is named for it"),
        ({"traits": {"": "Village"}}, "no card named ''"),
        ({"traits": {"Smithy": "Village"}}, "Smithy is not a landscape"),
        ({"traits": {"Inheritance": "Village"}}, "Trait: Inheritance: not a Trait"),
        ({"traits": {"Cheap": "Vilage"}}, "no card named 'Vilage'"),
    ],
)
def test_a_wrong_mapping_is_refused_with_its_reason(given, message):
    with pytest.raises(ValueError, match=f"^kingdom: {message}$"):
        dm.Game(KINGDOM, 1, **given)
    with pytest.raises(ValueError, match=f"^kingdom: {message}$"):
        dm.VecEnv(2, 1, KINGDOM, **given)


def test_a_mapping_that_is_not_two_names_and_a_trait_without_a_kingdom_are_refused():
    for pile in (None, 3):
        with pytest.raises(TypeError, match=f"traits maps each Trait's name to its pile's name.*Cheap: {pile}"):
            dm.Game(KINGDOM, 1, traits={"Cheap": pile})
    needs = "landscapes, Traits, a Way's card, an added pile, Colony and Shelters need a named kingdom"
    with pytest.raises(ValueError, match=needs):
        dm.VecEnv(2, 1, traits={"Cheap": "Village"})
    for given in ({"added": {"Young Witch": "Moat"}}, {"colony": True}, {"shelters": True}):
        with pytest.raises(ValueError, match=needs):
            dm.VecEnv(2, 1, **given)


def test_get_refuses_a_row_of_another_version_and_names_both():
    old = np.zeros((2, 2090), np.int16)
    old[:, 0] = 3
    with pytest.raises(ValueError, match="2090 entries and says encoding version 3; this dominion reads version 8"):
        layout.get(old, "turn_coins")


@pytest.mark.parametrize("traits", [[("Cheap", "Village"), ("Cheap", "Smithy")], [("Cheap", "Village")], "Cheap"])
def test_both_environments_refuse_traits_that_are_no_dict_with_one_message(traits):
    with pytest.raises(TypeError) as batch:
        dm.VecEnv(1, 1, kingdom=KINGDOM, traits=traits)
    with pytest.raises(TypeError) as single:
        dm.Game(KINGDOM, 1, traits=traits)
    assert str(batch.value) == str(single.value)
