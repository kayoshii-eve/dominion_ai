"""The evolved buy rules (dominion.evolved), the fixed card answers of bots.FixedBot, and the
search of examples/evolve_rules.py."""

import sys
from pathlib import Path

import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.bots import BigMilitia, FixedBot, OwnAtMost, Rule
from dominion._core import STOP, card_number
from dominion.evaluate import GOALS, evaluate_goals
from dominion.evolved import Genome, bot_of, genome_of
from dominion.policies import Uniform, choice_of
from dominion.solitaire import SETS

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "examples"))
from evolve_rules import MAX_RULES, Variation, hand_written, search  # noqa: E402

KINGDOMS = tuple(SETS)
# Remodel's gain of a Curse takes the third pile, and no decision with a choice is left in the game.
ENDS_ON_A_GAIN = Genome((Rule("Copper"), Rule("Remodel", OwnAtMost("Remodel", 3)), Rule("Curse")), ("Remodel",))


def card_heavy(kingdom: str) -> FixedBot:
    """Buys every card of the kingdom once, so that its decisions are reached."""
    cards = SETS[kingdom]
    rules = (Rule("Province"), Rule("Gold"), *(Rule(c, OwnAtMost(c, 0)) for c in cards), Rule("Silver"))
    return FixedBot(rules, tuple(c for c in cards if c != "Gardens"))


class Recorded:
    def __init__(self, policy):
        self.policy, self.batches = policy, []

    def __call__(self, obs, mask):
        actions = self.policy(obs, mask)
        assert mask[np.arange(len(mask)), actions].all(), "an illegal action"
        self.batches.append((obs.copy(), mask.copy(), actions.copy()))
        return actions


@pytest.mark.parametrize("kingdom", KINGDOMS)
def test_the_bot_answers_each_row_by_that_row_alone(kingdom):
    seen = Recorded(card_heavy(kingdom))
    evaluate_goals(seen, SETS[kingdom], 3, 12, rows=12)
    obs, mask, actions = (np.concatenate(part) for part in zip(*seen.batches))
    in_card = obs[:, layout.FIELDS["asker_kind"].offset] == 1
    assert in_card.any(), "no decision inside a card was reached"
    order = np.random.default_rng(0).permutation(len(obs))
    assert np.array_equal(card_heavy(kingdom)(obs[order], mask[order]), actions[order])


def test_a_discard_or_trash_gives_up_dead_cards_and_spare_copper_only():
    dead = {choice_of(c) for c in ("Curse", "Estate", "Duchy", "Province", "Gardens")}
    trashable = dead - {choice_of("Province")}
    allowed = {"Cellar": dead, "Chapel": trashable | {choice_of("Copper")}}
    checked = dict.fromkeys(allowed, 0)
    for card, kingdom in (("Cellar", "First Game"), ("Chapel", "Silver & Gold")):
        rules = (Rule("Gold"), Rule(card, OwnAtMost(card, 0)), Rule("Silver"))
        seen = Recorded(FixedBot(rules, (card,)))
        evaluate_goals(seen, SETS[kingdom], 4, 16)
        for obs, mask, actions in seen.batches:
            here = obs[:, layout.FIELDS["asker_kind"].offset] == 1
            for row, answer in zip(mask[here], actions[here]):
                if any(row[c] for c in (dead if card == "Cellar" else trashable)):
                    assert answer in allowed[card], "a dead card was offered and the answer gave up none"
                    checked[card] += 1
                else:
                    assert answer == STOP or answer in allowed[card]
    assert all(checked.values()), checked


@pytest.mark.parametrize("kingdom", ["Size Distortion", "Deck Top", "Silver & Gold"])
def test_the_bot_never_trashes_a_province(kingdom):
    seen = Recorded(card_heavy(kingdom))
    evaluate_goals(seen, SETS[kingdom], 1, 24)
    obs = np.concatenate([o for o, _, _ in seen.batches])
    province = (layout.get(obs, "card") == card_number("Province"))
    known = layout.get(obs, "known")
    assert (known[:, layout.ZONES.index("hand0")] * province).any() or (known[:, layout.ZONES.index("hand1")] * province).any()
    assert not (known[:, layout.ZONES.index("trash")] * province).any()


def test_remodel_turns_a_gold_into_a_province_before_a_province():
    seen = Recorded(card_heavy("First Game"))
    evaluate_goals(seen, SETS["First Game"], 1, 24)
    gold, province, both = choice_of("Gold"), choice_of("Province"), 0
    for obs, mask, actions in seen.batches:
        remodel = obs[:, layout.FIELDS["asker_kind"].offset] == 1
        remodel &= obs[:, layout.FIELDS["asker"].offset] == card_number("Remodel")
        remodel &= (obs[:, layout.FIELDS["step"].offset] == 0) & mask[:, gold] & mask[:, province]
        left = (layout.get(obs, "known")[:, layout.ZONES.index("supply")] * (layout.get(obs, "card") == card_number("Province"))).sum(axis=1)
        assert (actions[remodel & (left > 0)] == gold).all()
        both += int((remodel & (left > 0)).sum())
    assert both


@pytest.mark.parametrize("kingdom", ["Size Distortion", "Sleight of Hand"])
def test_a_result_does_not_depend_on_the_number_of_rows(kingdom):
    few, many = (evaluate_goals(card_heavy(kingdom), SETS[kingdom], 5, 300, rows=rows) for rows in (64, 256))
    for goal in GOALS:
        assert np.array_equal(few[goal].values, many[goal].values)


@pytest.mark.parametrize("kingdom", KINGDOMS)
def test_mutation_and_crossover_keep_a_genome_a_valid_bot(kingdom):
    v = Variation(SETS[kingdom], np.random.default_rng(1))
    genomes = list(hand_written(SETS[kingdom]).values()) + [v.random()]
    for _ in range(200):
        a, b = (genomes[v.rng.integers(len(genomes))] for _ in range(2))
        genomes.append(v.mutate(v.cross(a, b)))
    for g in genomes:
        assert len(g.rules) <= MAX_RULES and len(set(g.plays)) == len(g.plays)
        assert Genome.from_json(g.to_json()) == g
    for g in genomes[-5:]:
        policy = Recorded(g.bot())
        assert dm.play(dm.VecEnv(8, 3, kingdom=SETS[kingdom]), policy, Uniform(4), 8).games == 8


def test_a_tiny_search_improves_on_a_poor_start_and_repeats_from_its_seed():
    def best(seed):
        seen = search("First Game", 1, seed, population=12, evaluations=120, games=20,
                      seeds={"nothing": Genome(())}, log=lambda line: None)
        assert seen[Genome(())] == 100.0
        return min(seen.items(), key=lambda item: (item[1], len(item[0].rules)))

    first, again = best(1), best(1)
    assert first == again
    assert first[1] < 60.0


@pytest.mark.parametrize("kingdom", KINGDOMS)
def test_every_task_has_a_bot_that_reaches_its_goal(kingdom):
    for goal in GOALS:
        genome = genome_of(kingdom, goal)
        assert genome.cards() <= {*SETS[kingdom], "Province", "Gold", "Silver", "Duchy", "Estate", "Copper", "Curse"}
        result = evaluate_goals(bot_of(kingdom, goal), SETS[kingdom], 1, 20)[goal]
        assert result.reached.any()


def test_evaluate_reads_a_game_that_ends_on_a_gain():
    result = evaluate_goals(ENDS_ON_A_GAIN.bot(), SETS["First Game"], 1, 25, rows=25)[3]
    assert result.reached[24]


def test_under_a_militia_the_bot_gives_up_dead_cards_first():
    seen = Recorded(FixedBot((Rule("Silver"),), ()))
    dm.play(dm.VecEnv(16, 3, kingdom=SETS["First Game"]), seen, BigMilitia(1), 32)
    dead = [choice_of(c) for c in ("Curse", "Estate", "Duchy", "Province")]
    discarded = 0
    for obs, mask, actions in seen.batches:
        militia = obs[:, layout.FIELDS["asker_kind"].offset] == 1
        militia &= obs[:, layout.FIELDS["asker"].offset] == card_number("Militia")
        for row, answer in zip(mask[militia], actions[militia]):
            if row[dead].any():
                assert answer in dead
                discarded += 1
    assert discarded
