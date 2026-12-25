"""``effects_more`` against the engine: what a play of each card draws and gives at once, and what it may give."""

from random import Random

import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.selfplay import effects, effects_more
from dominion.selfplay.kingdoms import BASE

ROW = {n: dict(zip(effects_more.COLUMNS, r.tolist())) for n, r in effects_more.ROWS.items()}


def state(game, me):
    obs, _ = game.observe(me)
    return {k: int(layout.get(obs, f"turn_{k}")) for k in ("actions", "buys", "coins")}, obs


@pytest.mark.parametrize("name", [*effects_more.PLAYED, "Harem"])
def test_the_most_a_play_gives_is_the_row(name):
    row, random, most = ROW[name], Random(name), dict(actions=0, buys=0, coins=0, trashed=0)
    least = dict(actions=9, buys=9, coins=9)
    for seed in range(120):
        others = random.sample([c for c in BASE if c not in ("Moat", "Gardens", "Merchant")], 9)
        deck = [("Copper", 3), ("Estate", 2), (name, 8), ("Village", 1), ("Militia", 1), ("Gold", 1)]
        kingdom = list(dict.fromkeys([name, "Village", "Militia", *others]))[:10]
        game = dm.Game.later(kingdom, seed, 9, (deck, [("Copper", 7), ("Estate", 3)]), [])
        me, action = game.decision[0], dm.FIRST_CARD + dm.card_number(name)
        for _ in range(40):
            if game.decision is None or game.legal_mask()[action] and game.decision[2] == 0:
                break
            legal = np.flatnonzero(game.legal_mask())
            game.step(dm.STOP if dm.STOP in legal else int(legal[0]))
        if game.decision is None or game.decision[0] != me or not game.legal_mask()[action]:
            continue
        before, obs = state(game, me)
        thrown = int(layout.get(obs, "known")[layout.ZONES.index("trash")].sum())
        game.step(action)
        while game.decision is not None and game.decision[2] == 1 or game.decision is not None and game.decision[0] != me:
            game.step(int(random.choice(np.flatnonzero(game.legal_mask()).tolist())))
        if game.decision is None:
            continue
        after, obs = state(game, me)
        now = {k: after[k] - before[k] + (k == "actions" and row["action"]) for k in after}
        now["trashed"] = int(layout.get(obs, "known")[layout.ZONES.index("trash")].sum()) - thrown
        for k, v in now.items():
            most[k] = max(most[k], v)
            least[k] = min(least.get(k, 9), v)
    for k, more in (("actions", "actions_more"), ("buys", "buys_more"), ("coins", "coins_later")):
        assert least[k] == row[k], (name, k)
        assert most[k] == row[k] + row[more], (name, k)
    assert most["trashed"] == max(row["trash_hand"], row["trash_self"], row["opp_deck_trash"]), name


def test_base_rows_keep_their_numbers_and_a_grown_network_its_play():
    torch = pytest.importorskip("torch")
    from dominion.selfplay.net import NetConfig
    from dominion.selfplay.solo import Games
    from dominion.selfplay.solo_learn import answer
    from dominion.selfplay.solo_practice import NEVER, LEARNT, Net, mixed, source
    from dominion.selfplay.tokens import tokenize

    n = len(effects.COLUMNS)
    names = [dm.card_number(c) for c in effects.NAMES]
    assert np.array_equal(effects_more.table()[names, :n], effects.table()[names])
    assert not effects_more.table()[names, n:].any()
    torch.manual_seed(0)
    old, new = Net(NetConfig(16, 1, facts=True)), Net(NetConfig(16, 1, facts=True), effects_more.table())
    with torch.no_grad():
        for p in old.parameters():
            p.add_(torch.randn_like(p) * 0.1)
    new.load_state_dict(effects_more.grown(old.state_dict()))
    games = Games(source(np.random.default_rng(1), [0.0]), 64)
    t = tokenize(games.obs, games.mask)
    assert all(np.allclose(a, b, atol=1e-5) for a, b in zip(answer(old, t), answer(new, t)))
    assert len(NEVER) + len(LEARNT) == 19 and all(set(k) & set(NEVER) for k in mixed(20, NEVER))
    pool = (*BASE, *LEARNT)
    games = source(np.random.default_rng(2), [1e9], pool=pool)
    seen = {c for _ in range(300) for c in next(games).kingdom}
    assert seen == set(pool)
