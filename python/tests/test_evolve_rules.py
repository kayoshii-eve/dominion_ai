"""The evolved buy rules (dominion.evolved), the fixed card answers of bots.FixedBot, and the
search of examples/evolve_rules.py."""

import itertools
import json
import sys
from argparse import Namespace
from dataclasses import replace
from pathlib import Path

import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.bots import BigMilitia, FixedBot, OwnAtMost, Rule
from dominion._core import STOP, card_number
from dominion.evaluate import GOALS, Evaluation, evaluate_goals
from dominion.evolved import BASIC, Genome, bot_of, genome_of, load
from dominion.policies import Uniform, choice_of
from dominion.solitaire import SETS

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "examples"))
import evolve_rules  # noqa: E402
from evolve_rules import MAX_RULES, SEEDS, Variation, hand_written, search  # noqa: E402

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
    allowed = {"Cellar": dead, "Chapel": dead | {choice_of("Copper")}}
    checked = dict.fromkeys(allowed, 0)
    for card, kingdom in (("Cellar", "First Game"), ("Chapel", "Silver & Gold")):
        rules = (Rule("Gold"), Rule(card, OwnAtMost(card, 0)), Rule("Silver"))
        seen = Recorded(FixedBot(rules, (card,)))
        evaluate_goals(seen, SETS[kingdom], 4, 16)
        for obs, mask, actions in seen.batches:
            here = obs[:, layout.FIELDS["asker_kind"].offset] == 1
            for row, answer in zip(mask[here], actions[here]):
                if any(row[c] for c in dead):
                    assert answer in allowed[card], "a dead card was offered and the answer gave up none"
                    checked[card] += 1
                else:
                    assert answer == STOP or answer in allowed[card]
    assert all(checked.values()), checked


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
        seen = search("First Game", 2, seed, population=12, evaluations=120, games=20,
                      seeds={"nothing": Genome(())}, log=lambda line: None)
        assert seen[Genome(())] == 100.0
        return min(seen.items(), key=lambda item: (item[1], len(item[0].rules)))

    first, again = best(1), best(1)
    assert first == again
    assert first[1] < 60.0


@pytest.mark.parametrize("kingdom", KINGDOMS)
def test_every_task_has_a_bot_that_reaches_its_goal(kingdom):
    stored = load()[kingdom]
    assert {1, 2, 3} <= set(stored) <= set(GOALS)
    for goal, genome in stored.items():
        assert genome.cards() <= {*SETS[kingdom], *BASIC}
        result = evaluate_goals(bot_of(kingdom, goal), SETS[kingdom], 1, 20)[goal]
        assert result.reached.any()


def test_search_choice_and_table_each_read_their_own_seed(monkeypatch, tmp_path, capsys):
    asked = []

    def run(genome, kingdom, goal, seed, games, rows=None):
        asked.append(seed)
        return Evaluation(np.full(games, len(genome.rules)), np.ones(games, np.bool_))

    def stages() -> list[int]:
        return [seed for seed, _ in itertools.groupby(asked)]

    monkeypatch.setattr(evolve_rules, "run", run)
    args = Namespace(seed=SEEDS["search"], population=12, evaluations=20, random=False, log=None)
    evolve_rules.task(("First Game", 2, args))
    # search, choice, then the two values the log line states
    assert stages() == [SEEDS[s] for s in ("search", "choice", "search", "choice")]

    path = tmp_path / "rules.json"
    path.write_text(json.dumps({"First Game": {"2": Genome((Rule("Silver"),)).to_json()}}))
    asked.clear()
    evolve_rules.report(path, 64)
    # the hand-written rules are ranked on the search seed, both columns read the report seed
    assert stages() == [SEEDS["search"], SEEDS["report"]] and asked.count(SEEDS["report"]) == 2


@pytest.mark.parametrize("stage", ["choice", "report"])
def test_a_search_on_another_stages_seed_is_refused(monkeypatch, tmp_path, stage):
    argv = ["evolve_rules.py", "search", "--seed", str(SEEDS[stage]), "--out", str(tmp_path / "found.json")]
    monkeypatch.setattr(sys, "argv", argv)
    monkeypatch.setattr(evolve_rules.multiprocessing, "Pool", None)
    with pytest.raises(ValueError, match="share a seed"):
        evolve_rules.main()


def rule_file(path: Path, buy=(("Silver", []),), play=(), goal="2", kingdom="First Game", **more) -> Path:
    path.write_text(json.dumps({kingdom: {goal: {"buy": list(buy), "play": list(play), **more}}}))
    return path


@pytest.mark.parametrize(
    "entry",
    [
        {"buy": [["Witch", []]]},
        {"buy": [["Silver", [["own_at_most", "Witch", 0]]]]},
        {"play": ["Witch"]},
    ],
)
def test_a_rule_file_with_a_card_outside_the_kingdom_is_refused(tmp_path, entry):
    with pytest.raises(ValueError, match="First Game, goal 2: .*Witch"):
        load(rule_file(tmp_path / "rules.json", **entry))


@pytest.mark.parametrize(
    "entry, named",
    [
        ({"note": 1}, "First Game, goal 2: .*note"),
        ({"goal": "6"}, "First Game, goal 6: unknown key"),
        ({"kingdom": "Frist Game"}, "unknown key 'Frist Game'"),
    ],
)
def test_a_rule_file_with_an_unknown_key_is_refused(tmp_path, entry, named):
    with pytest.raises(ValueError, match=named):
        load(rule_file(tmp_path / "rules.json", **entry))


def test_evaluate_reads_a_game_that_ends_on_a_gain():
    result = evaluate_goals(ENDS_ON_A_GAIN.bot(), SETS["First Game"], 1, 25, rows=25)[3]
    assert result.reached[24]


@pytest.mark.parametrize("gives_up", [True, False])
def test_only_a_bot_that_gives_up_provinces_trashes_one_while_it_can_do_else(gives_up):
    """Remodel takes a Province first, or a Gold first and a Province only when nothing else is
    offered; Chapel and Sentry trash one or leave it."""
    province, gold, met = choice_of("Province"), choice_of("Gold"), dict.fromkeys(("Remodel", "Chapel", "Sentry"), 0)
    for kingdom in ("First Game", "Size Distortion", "Silver & Gold"):
        bot = card_heavy(kingdom)
        seen = Recorded(FixedBot(bot.RULES, bot.PLAYS, gives_up))
        evaluate_goals(seen, SETS[kingdom], 1, 24)
        for obs, mask, actions in seen.batches:
            asker = np.where(obs[:, layout.FIELDS["asker_kind"].offset] == 1, obs[:, layout.FIELDS["asker"].offset], -1)
            step = obs[:, layout.FIELDS["step"].offset]
            known = layout.get(obs, "known")[:, layout.ZONES.index("supply")]
            left = (known * (layout.get(obs, "card") == card_number("Province"))).sum(axis=1)
            remodel = (asker == card_number("Remodel")) & (step == 0) & mask[:, province] & (left > 0)
            if gives_up:
                assert (actions[remodel] == province).all()
            else:
                assert (actions[remodel & mask[:, gold]] == gold).all()
                assert not (actions[remodel & (mask.sum(axis=1) > 1)] == province).any()
            if remodel.any():
                # The same rows with a Province and a Silver alone to trash.
                two = np.zeros_like(mask[remodel])
                two[:, [province, choice_of("Silver")]] = True
                answers = FixedBot(bot.RULES, bot.PLAYS, gives_up).other(obs[remodel], two)
                assert (answers == (province if gives_up else choice_of("Silver"))).all()
            met["Remodel"] += int(remodel.sum())
            chapel = (asker == card_number("Chapel")) & mask[:, province]
            top = layout.get(obs, "deck_position")[np.arange(len(obs)), layout.get(obs, "viewer"), 0]
            sentry = (asker == card_number("Sentry")) & (step == 0) & (top == card_number("Province"))
            if gives_up:
                assert (actions[chapel] != STOP).all()
                assert (actions[sentry] == 0).all()
            else:
                assert not (actions[chapel] == province).any() and not (actions[sentry] == 0).any()
            met["Chapel"] += int(chapel.sum())
            met["Sentry"] += int(sentry.sum())
    assert all(met.values()), met


def test_the_field_is_written_only_when_a_rule_keeps_its_provinces(tmp_path):
    kept = Genome((Rule("Silver"),), (), False)
    assert "gives_up_provinces" not in Genome(kept.rules).to_json()
    path = tmp_path / "rules.json"
    path.write_text(json.dumps({"First Game": {"4": kept.to_json()}}))
    assert load(path)["First Game"][4] == kept and kept.bot().other.gives_up_provinces is False


def test_only_a_held_goals_search_sets_whether_provinces_are_given_up():
    for held in (False, True):
        v = Variation(SETS["First Game"], np.random.default_rng(0), held)
        g, found = v.random(), set()
        for _ in range(200):
            g = v.mutate(v.cross(g, v.random()))
            found.add(g.gives_up_provinces)
        assert found == ({True, False} if held else {True})


def test_a_held_goals_search_starts_from_the_stored_rules_of_goals_1_and_2():
    stored, found = load()["Improvements"], evolve_rules.first_candidates("Improvements", 4).values()
    for goal in (1, 2):
        assert stored[goal] in found and replace(stored[goal], gives_up_provinces=False) in found
    assert evolve_rules.first_candidates("Improvements", 2) == hand_written(SETS["Improvements"])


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
