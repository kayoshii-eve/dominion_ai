"""What each kind of decision costs (dominion.selfplay.regret)."""

import numpy as np

from dominion import FIRST_CARD, STOP, Game, card_number
from dominion.bots import BigMoneyGreening
from dominion.policies import Uniform, choice_of
from dominion.selfplay import regret
from dominion.selfplay.collect import Answer
from dominion.selfplay.kingdoms import split

SETS = split().new_sets[:3]


class Bot:
    """A fixed bot of ``dominion.bots`` as a ``Player``: its answers follow from the rows the loop gives."""

    def answer(self, tokens, rows, roots):
        obs = [roots.sample_game(int(i), 1) for i in rows]
        seen = [g.observe(g.decision[0]) for g in obs]
        actions = BigMoneyGreening(1)(np.stack([o for o, _ in seen]), np.stack([m for _, m in seen]))
        policy = (tokens.action == actions[:, None]).astype(np.float32)
        return Answer(policy.argmax(1), policy, np.zeros(len(rows), np.float32))


def test_the_decisions_kept_are_the_player_s_own_and_are_told_by_kind():
    found = regret.asked(Uniform(1), Uniform(2), SETS, 2, 5, 0.3)
    assert len(found) > 100
    for a in found:
        obs, mask = a.game.observe(a.game.decision[0])
        np.testing.assert_array_equal(obs, a.obs)
        np.testing.assert_array_equal(mask, a.mask)
        assert mask.sum() > 1
        _, _, asker_kind, asker, _ = a.game.decision
        if asker_kind == 1:
            assert card_number(a.kind) == asker
        else:
            assert a.kind == "action" or a.kind.startswith("buy") and (mask[STOP] or mask[FIRST_CARD:].any())
    assert {"action", "buy, turns 1-4", "buy, later", "buy, end"} <= {a.kind for a in found}


def last_province():
    """The first decision of a game between two bots at which buying the last Province wins."""
    for seed in range(200):
        game, bots = Game(list(SETS[0]), seed), (BigMoneyGreening(1), BigMoneyGreening(2))
        while not game.over:
            obs, mask = game.observe(game.decision[0])
            if mask[choice_of("Province")]:
                after = game.clone(1)
                after.step(choice_of("Province"))
                if after.over and after.result[1][game.decision[0]] == 1:
                    return regret.Asked("buy, end", game, obs, mask)
            game.step(int(bots[game.decision[0]](obs[None], mask[None])[0]))


def test_the_last_province_that_wins_costs_nothing_and_a_curse_costs_the_game():
    p = last_province()
    said = regret.playouts(Bot(), [(p.game, choice_of("Province")), (p.game, choice_of("Curse"))], 40, 3, rows=16)
    assert said.shape == (2, 40) and (said[0] == 1).all() and said[1].mean() < 1
    two = np.zeros_like(p.mask)
    two[[choice_of("Province"), choice_of("Curse")]] = True
    c = regret.cost(Bot(), [p._replace(mask=two)], np.array([[choice_of("Province")], [choice_of("Curse")]]), 1, tried=60, again=40)
    assert c.many == 1 and c.best[0] == 1 and c.chosen[0, 0] == 1 and c.chosen[1, 0] < 1


def test_the_same_deal_is_the_same_for_every_action_and_the_rows_do_not_change_it():
    p = last_province()
    twice = [(p.game, choice_of("Curse"))] * 2
    a, b = (regret.playouts(Bot(), twice, 30, 3, rows=n) for n in (7, 60))
    np.testing.assert_array_equal(a, b)
    np.testing.assert_array_equal(a[0], a[1])
    assert 0 < a.mean() < 1
