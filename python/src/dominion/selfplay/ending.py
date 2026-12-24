"""How each game of a record ended, seen from each of its decisions (docs/design/selfplay-base.md,
section 2). NumPy only."""

from __future__ import annotations

from collections.abc import Sequence

import numpy as np

from dominion import card_number
from dominion.selfplay.collect import Decisions, Ending
from dominion.selfplay.loop import Played
from dominion.selfplay.tokens import CARD_NUMBERS, CARDS, OWNERS, SCENE_NUMBERS, tokenize

_PROVINCE = card_number("Province")


def endings(decisions: Decisions, played: Sequence[Played]) -> Ending:
    """What came in the games of ``decisions``, which are all in ``played`` (``loop.Collector.played``).
    The cards of a game cut at the turn cap, which nobody may look at any more, are those before its last action."""
    games = [(p._replace(acts=p.acts[:-1]) if p.capped else p).replay() for p in played]
    obs, mask = (np.stack(x) for x in zip(*(game.observe(seat) for game in games for seat in (0, 1))))
    last = tokenize(obs, mask)  # row 2i + s: the i-th game as seat s sees it when it is over
    owned = np.zeros((len(last.card), CARDS + 1, 2), np.float32)
    rows = np.arange(len(last.card))
    owned[rows[:, None], last.card, 0] = (last.card_numbers @ OWNERS)[:, :, 0]
    owned[:, :, 1] = owned[rows ^ 1, :, 0]
    sold_out = last.card_numbers[:, :, CARD_NUMBERS.index("supply")][last.card == _PROVINCE] == 0

    number = np.array([p.game for p in played])
    order = np.argsort(number)
    of = 2 * order[np.searchsorted(number, decisions.game, sorter=order)] + decisions.seat
    t = decisions.tokens
    turn = SCENE_NUMBERS.index("own_turn")
    ahead = last.scene_numbers[of, turn] - t.scene_numbers[:, turn]
    return Ending(owned[of[:, None], t.card], sold_out[of].astype(np.float32), ahead)
