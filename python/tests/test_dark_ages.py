"""The Dark Ages cards through ``Game``, in kingdoms named here: a policy buys them and plays what
it holds until every card has been played and every one that asks has asked."""

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

CARDS = [
    "Altar",
    "Armory",
    "Count",
    "Forager",
    "Ironmonger",
    "Junk Dealer",
    "Poor House",
    "Sage",
    "Scavenger",
    "Storeroom",
    "Vagrant",
    "Wandering Minstrel",
]
FILL = ["Village", "Market", "Smithy", "Throne Room"]
KINGDOMS = [CARDS[:6] + FILL, CARDS[6:] + FILL]
ASKS = {
    "Altar", "Armory", "Count", "Forager", "Ironmonger", "Junk Dealer",
    "Scavenger", "Storeroom", "Wandering Minstrel",
}
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")


def test_the_dark_ages_cards_from_python():
    numbers = {dm.card_number(c): c for c in CARDS}
    asked, played = set(), set()
    for kingdom in KINGDOMS:
        mine = [c for c in kingdom if c in CARDS]
        buys = [choice_of(c) for c in mine + ["Gold", "Silver"]]
        plays = {choice_of(c): c for c in mine + ["Village", "Market"]}
        for seed in range(60):
            g = dm.Game(kingdom, seed, auto_single=False)
            policy = Uniform(seed)
            for _ in range(3000):
                if g.over:
                    break
                mask = g.legal_mask()
                _, _, kind, asker, step = g.decision
                action = int(policy(None, mask[None])[0])
                if kind == CARD and asker in numbers:
                    asked.add(numbers[asker])
                if kind == TURN and step == 0:
                    offered = [c for c in (buys if asker == BUY else [*plays, PLAY_ALL]) if mask[c]]
                    if offered:
                        action = offered[seed % len(offered)] if asker == BUY else offered[0]
                    if asker != BUY and action in plays:
                        played.add(plays[action])
                g.step(action)
            g.observe(0)
            g.determinize(0, seed)
            if set(mine) <= played and ASKS & set(mine) <= asked:
                break
    assert set(CARDS) <= played, sorted(set(CARDS) - played)
    assert asked >= ASKS, sorted(ASKS - asked)
