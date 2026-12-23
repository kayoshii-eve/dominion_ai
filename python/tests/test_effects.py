"""``dominion.selfplay.effects`` against the engine: random two-player games on random kingdoms of
the base set, every direct play of a card measured from the decision that plays it to the next
phase decision."""

from collections import defaultdict
from random import Random

import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.selfplay import effects

BASE = [n for n in effects.NAMES if n not in ("Copper", "Silver", "Gold", "Estate", "Duchy", "Province", "Curse")]
ZONE = {name: i for i, name in enumerate(layout.ZONES)}
ROW = {n: dict(zip(effects.COLUMNS, effects.rows(dm.card_number(n)).tolist())) for n in effects.NAMES}
PLAYABLE = [n for n in effects.NAMES if ROW[n]["action"] or ROW[n]["treasure"]]


class Seen:
    """What one viewer sees: sizes of the zones and, by card name, what is known in each."""

    def __init__(self, game: dm.Game, viewer: int):
        obs, _ = game.observe(viewer)
        slots = [dm.card_name(int(c)) for c in layout.get(obs, "card")[: int(layout.get(obs, "kinds"))]]
        self.size = layout.get(obs, "size").astype(int)
        self.known = {zone: dict(zip(slots, row.tolist())) for zone, row in zip(layout.ZONES, layout.get(obs, "known"))}
        self.played = dict(zip(slots, layout.get(obs, "turn_played").tolist()))
        self.actions, self.buys, self.coins = (int(layout.get(obs, f"turn_{x}")) for x in ("actions", "buys", "coins"))

    def of(self, zone: str, seat: int) -> int:
        return int(self.size[ZONE[f"{zone}{seat}"]])


def gone(before: dict[str, int], after: dict[str, int]) -> list[str]:
    return [name for name in before for _ in range(before[name] - after[name])]


def play(game: dm.Game, card: str, me: int, random: Random, seen: dict) -> None:
    """Plays ``card`` and answers at random until the next phase decision, then holds what
    happened against the card's row."""
    row, them = ROW[card], 1 - me
    before, their = Seen(game, me), Seen(game, them)
    empty = sum(n == 0 for n in before.known["supply"].values())
    last, picks, trashed, gained, theirs_trashed, inner, fate_steps, blocked = before, [], [], [], [], None, [], False
    action = dm.FIRST_CARD + dm.card_number(card)
    while True:
        game.step(action)
        now = Seen(game, me)
        lost = [n for n in now.known["trash"] for _ in range(now.known["trash"][n] - last.known["trash"][n])]
        for name in gone(last.known["supply"], now.known["supply"]):
            to = them if card == "Witch" else me
            owner, earlier = (Seen(game, to), their) if to == them else (now, last)
            where = [z for z in ("hand", "deck", "discard") if owner.of(z, to) > earlier.of(z, to)]
            gained.append((name, to, where, trashed[-1] if trashed else None))
        (theirs_trashed if card == "Bandit" else trashed).extend(lost)
        last = now
        decision = game.decision
        # A phase decision has no asker and step 0; a window of reactions or triggers has step 1 up.
        if decision is None or (decision[2] == 0 and decision[4] == 0):
            break
        actor, asker = decision[0], dm.card_name(decision[3]) if decision[2] == 1 else None
        mask = game.legal_mask()
        legal = np.flatnonzero(mask).tolist()
        action = random.choice(legal)
        chosen = dm.card_name(action - dm.FIRST_CARD) if action >= dm.FIRST_CARD else None
        blocked |= asker is None and actor == them and chosen == "Moat"
        if asker == card and actor == me:
            if row["trash_hand"] and not trashed and not picks:
                seen[card, "refusable"].add(bool(mask[dm.STOP]))
            fate_steps.append(decision[4])
            if chosen is not None:
                picks.append(chosen)
                if card in ("Throne Room", "Vassal") and inner is None:
                    inner = chosen
    end, their_end = now, Seen(game, them)
    seen[card, "plays seen"].add(True)

    if card in ("Throne Room", "Vassal"):
        if inner not in (None, "Throne Room", "Vassal"):
            seen[card, "plays"].add(end.played[inner] - before.played[inner])
        if card == "Vassal" and inner is None and before.of("deck", me):
            assert end.of("deck", me) == before.of("deck", me) - 1
            seen[card, "look_top"].add(1)
        if card == "Throne Room" or inner is not None:
            return
    assert end.actions - before.actions + row["action"] == row["actions"], card
    assert end.buys - before.buys == row["buys"], card
    later = end.coins - before.coins - row["coins"]
    if card == "Silver" and before.played["Silver"] == 0:
        assert later == before.played.get("Merchant", 0) * ROW["Merchant"]["coins_later"], card
        seen["Merchant", "coins_later"].add(later / max(1, before.played.get("Merchant", 0)))
    elif row["coins_later"] and card != "Merchant":
        seen[card, "coins_later"].add(later)
    else:
        assert later == 0, card

    enough = before.of("deck", me) + before.of("discard", me) >= 7
    seen[card, "trash_top" if card == "Sentry" else "trash_hand"].add(len(trashed))
    for name, to, where, paid in gained:
        if to == them:
            seen[card, "opp_curse"].add(sum(g[1] == them for g in gained))
            assert name == "Curse" and where == ["discard"]
            continue
        over = ROW[paid]["cost_coins"] if row["gain_relative"] else 0
        seen[card, "gain_cost"].add(ROW[name]["cost_coins"] - over)
        seen[card, "gain_treasure"].add(bool(ROW[name]["treasure"]))
        seen[card, "gain_to"].add({"hand": 1, "deck": -1, "discard": 0}[where[0]])
        assert ROW[name]["cost_potions"] == ROW[name]["cost_debt"] == 0
    assert sum(g[1] == me for g in gained) <= 1, card

    to_hand = sum(to == me and "hand" in where for _, to, where, _ in gained)
    left = {"Cellar": len(picks), "Poacher": len(picks), "Artisan": 1 if len(picks) == 2 else 0}.get(card, 0)
    drawn = len(picks) if card == "Cellar" else row["cards"]
    in_hand = before.of("hand", me) - row["action"] - row["treasure"]
    if card == "Library":
        if enough:
            assert end.of("hand", me) == max(in_hand, row["draw_to"]), card
            seen[card, "draw_to"].add(end.of("hand", me) if in_hand < row["draw_to"] else 0)
    elif enough:
        assert end.of("hand", me) == in_hand + drawn - (0 if card == "Sentry" else len(trashed)) + to_hand - left, card
        seen[card, "cards"].add(drawn if card != "Cellar" else 0)
    if card == "Cellar":
        seen[card, "hand_out"].add(1 if picks else 0)
    if card == "Poacher":
        assert len(picks) == min(empty, in_hand + row["cards"]), card
        seen[card, "hand_out"].add(-1 if picks else 0)
    if card == "Artisan":
        seen[card, "hand_out"].add(-left)
    if card == "Harbinger":
        seen[card, "look_discard"].add(len(picks))
    if card == "Sentry" and fate_steps:
        # One decision a card looked at, all at one step; the order of two kept ones comes later.
        fates = fate_steps.count(fate_steps[0])
        seen[card, "look_top"].add(fates)
        assert len(trashed) <= fates

    if blocked:
        assert their_end.of("hand", them) == their.of("hand", them) and not theirs_trashed
        assert not any(to == them for _, to, _, _ in gained)
        return
    held = their.of("hand", them)
    down = max(0, held - int(row["opp_hand_to"])) if row["opp_hand_to"] else 0
    topdecked = held - their_end.of("hand", them) if row["opp_topdeck"] else 0
    assert topdecked <= row["opp_topdeck"], card
    assert their_end.of("hand", them) == held + row["opp_draw"] - down - topdecked, card
    seen[card, "opp_draw"].add(their_end.of("hand", them) - held if row["opp_draw"] else 0)
    seen[card, "opp_hand_to"].add(their_end.of("hand", them) if down else 0)
    seen[card, "opp_topdeck"].add(topdecked)
    seen[card, "opp_deck_trash"].add(len(theirs_trashed))


@pytest.fixture(scope="module")
def measured():
    random, seen, scores = Random(1), defaultdict(set), []
    for number in range(GAMES):
        game = dm.Game(random.sample(BASE, 10), number, auto_single=False)
        while game.decision is not None:
            actor, _, asker_kind, _, step = game.decision
            legal = np.flatnonzero(game.legal_mask()).tolist()
            cards = [a for a in legal if a >= dm.FIRST_CARD]
            # Cards are played more often than passed over, so long turns occur.
            action = random.choice(cards if cards and random.random() < 0.8 else legal)
            name = dm.card_name(action - dm.FIRST_CARD) if action >= dm.FIRST_CARD else None
            phase = layout.PHASES[int(layout.get(game.observe(actor)[0], "phase"))]
            if asker_kind == 0 and step == 0 and name is not None and phase in ("action", "treasure"):
                play(game, name, actor, random, seen)
            else:
                game.step(action)
        score, _, _, limited = game.result
        if not limited:
            scores.append((game, score))
    return seen, scores


GAMES = 300


def test_every_playable_card_was_played(measured):
    seen, _ = measured
    assert sorted(card for card, what in seen if what == "plays seen") == sorted(PLAYABLE)


def test_the_largest_number_seen_is_the_row(measured):
    seen, _ = measured
    wanted = {
        "trash_hand": [n for n in PLAYABLE if n not in ("Throne Room", "Sentry")],
        "trash_top": ["Sentry"],
        "gain_cost": [n for n in BASE if ROW[n]["gain_cost"]],
        "coins_later": ["Merchant", "Moneylender"],
        "cards": [n for n in PLAYABLE if n not in ("Throne Room", "Library", "Cellar")],
        "draw_to": ["Library"],
        "plays": ["Throne Room", "Vassal"],
        "look_top": ["Sentry", "Vassal"],
        "look_discard": ["Harbinger"],
        "opp_curse": ["Witch"],
        "opp_draw": ["Council Room"],
        "opp_hand_to": ["Militia"],
        "opp_topdeck": ["Bureaucrat"],
        "opp_deck_trash": ["Bandit"],
    }
    for column, cards in wanted.items():
        assert cards
        for card in cards:
            assert max(seen[card, column]) == ROW[card][column], (card, column, seen[card, column])


def test_only_the_cards_measured_for_a_column_have_a_number_there():
    for column, card in (("trash_top", "Sentry"), ("look_discard", "Harbinger"), ("draw_to", "Library")):
        assert [n for n in effects.NAMES if ROW[n][column]] == [card]


def test_flags_and_destinations_are_the_engines(measured):
    seen, _ = measured
    for card in BASE:
        row = ROW[card]
        if row["trash_hand"]:
            assert (True in seen[card, "refusable"]) == bool(row["trash_optional"]), card
        if row["gain_cost"]:
            assert seen[card, "gain_to"] == {row["gain_to"]}, card
            if row["gain_treasure"]:
                assert seen[card, "gain_treasure"] == {True}, card
            else:
                assert False in seen[card, "gain_treasure"], card
    assert 1 in seen["Cellar", "hand_out"] and ROW["Cellar"]["hand_out"] == 1
    for card in ("Poacher", "Artisan"):
        assert -1 in seen[card, "hand_out"] and ROW[card]["hand_out"] == -1
    assert {n for n in BASE if ROW[n]["hand_out"]} == {"Cellar", "Poacher", "Artisan"}


def test_points_are_what_the_engine_scores(measured):
    _, scores = measured
    assert len(scores) > GAMES // 2
    gardens_counted = 0
    for game, score in scores:
        for seat in (0, 1):
            view = Seen(game, seat)
            owned: dict[str, int] = defaultdict(int)
            for zone, cards in view.known.items():
                if zone.endswith(str(seat)) and not zone.startswith("possessed"):
                    for name, n in cards.items():
                        owned[name] += n
            total = sum(owned.values())
            points = sum(
                n * (ROW[name]["points"] + ROW[name]["points_by_deck"] * (total // 10))
                for name, n in owned.items()
                if n
            )
            assert points == score[seat]
            gardens_counted += owned.get("Gardens", 0)
    assert gardens_counted


def test_no_two_cards_share_a_row():
    table = effects.rows([dm.card_number(n) for n in effects.NAMES])
    assert table.shape == (33, effects.WIDTH) and table.dtype == np.float32
    assert len(np.unique(table, axis=0)) == 33


def test_the_table_of_vector_starts_holds_every_card_s_row_at_a_mean_length_of_1():
    table = effects.table()
    numbers = [dm.card_number(n) for n in effects.NAMES]
    assert table.shape == (dm.ACTIONS - dm.FIRST_CARD + 1, effects.WIDTH) and table.dtype == np.float32
    assert len(np.unique(table[numbers], axis=0)) == len(numbers)
    np.testing.assert_allclose(np.square(table[numbers]).sum(1).mean(), 1, rtol=1e-6)
    assert not np.delete(table, numbers, 0).any()
    cards = effects.COLUMNS.index("cards")
    np.testing.assert_allclose(table[dm.card_number("Smithy"), cards] / table[dm.card_number("Moat"), cards], 3 / 2, rtol=1e-6)


def test_a_card_without_a_row_raises():
    for number in (dm.card_number("Courtyard"), -1, dm.ACTIONS):
        with pytest.raises(KeyError):
            effects.rows([dm.card_number("Copper"), number])
