"""Royal Carriage through ``VecEnv``: games of a kingdom with the card run to their end, and the
legal-action mask offers its call only at a window of the Action phase, to a player whose own
Tavern mat holds a Carriage and who has a card in play."""

import numpy as np

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

KINGDOM = [
    "Royal Carriage",
    "Throne Room",
    "Caravan",
    "Village",
    "Smithy",
    "Market",
    "Cellar",
    "Festival",
    "Laboratory",
    "Moat",
]
CARRIAGE = choice_of("Royal Carriage")
PLAYS = [choice_of(c) for c in ("Royal Carriage", "Throne Room", "Caravan", "Village")]
BUYS = [choice_of(c) for c in ("Royal Carriage", "Gold", "Silver")]
ACTION = layout.PHASES.index("action")


def known(obs: np.ndarray, zone: str, card: str | None = None) -> int:
    """The cards of `zone` the row's viewer knows, of kind `card` or of every kind."""
    row = layout.get(obs, "known")[layout.ZONES.index(zone)]
    if card is None:
        return int(row.sum())
    return int(row[np.flatnonzero(layout.get(obs, "card") == dm.card_number(card))[0]])


def test_the_mask_offers_the_call_at_a_window_after_an_action_and_games_end():
    """Sixteen games to their end under a policy that plays and buys the Carriage and calls it
    whenever the mask allows. A turn decision at step 0 offers the Carriage as a card to play
    from hand; at step 1 (a window) it offers the call, which needs one on the deciding
    player's own mat and a card in play."""
    env = dm.VecEnv(16, 1, kingdom=KINGDOM)
    uniform = Uniform(1)
    batch = env.reset()
    calls, ended = 0, 0
    for _ in range(6000):
        actions = uniform(batch.obs, batch.mask)
        for i, (obs, mask) in enumerate(zip(batch.obs, batch.mask)):
            kind, asker, step = (int(layout.get(obs, f).item()) for f in ("asker_kind", "asker", "step"))
            subject = int(layout.get(obs, "subject").item())
            window = kind == 0 and step == 1
            if window and mask[CARRIAGE]:
                assert asker == ACTION, asker
                assert known(obs, f"tavern{subject}", "Royal Carriage") > 0
                assert known(obs, f"in_play{subject}") > 0
                actions[i], calls = CARRIAGE, calls + 1
                continue
            prefer = {0: PLAYS if asker == ACTION else BUYS + [PLAY_ALL]}.get(step, []) if kind == 0 else []
            for c in prefer:
                if mask[c]:
                    actions[i] = c
                    break
        batch = env.step(actions)
        ended += int(batch.done.sum())
        if ended >= 16 and calls > 0:
            break
    print(f"calls={calls} ended={ended}")
    assert calls > 0 and ended >= 16, (calls, ended)
