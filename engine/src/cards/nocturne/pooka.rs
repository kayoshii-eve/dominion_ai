//! Optionally the player puts a Treasure in hand, not a Cursed Gold, into the trash; if so, four
//! cards. Each player starts with a Cursed Gold in place of a Copper
//! (Dominion-Nocturne-Rules p.2, p.7).

use crate::card::prelude::*;

pub(crate) struct Pooka;

impl Behavior for Pooka {
    const ID: CardId = id::POOKA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COMPANIONS: &'static [Companion] = &[Companion::Heirloom(id::CURSED_GOLD)];
}

fn play(h: Hook<'_, Pooka>, me: Me) {
    h.plan().ask(TrashTreasure { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashTreasure {
    owner: Player,
}

impl Decide<Pooka> for TrashTreasure {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::TREASURE) && s.id(c) != id::CURSED_GOLD)
    }

    fn resume(self, h: Hook<'_, Pooka>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.draw(self.owner, 4);
    }
}

frames!(Pooka => enum Frame {
    ask TrashTreasure(TrashTreasure),
});
holds!(TrashTreasure { owner });

#[cfg(test)]
mod tests {
    use crate::observe::Zone;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const TRASH: Asker = Asker::Card(id::POOKA);
    const TOP: [CardId; 10] = [id::CURSE; 10];

    /// P0 holds `hand` over Curses, at its Action decision.
    fn with(piles: &[&str], hand: &[CardId]) -> Game {
        at(Game::new(piles), hand)
    }

    fn at(mut g: Game, hand: &[CardId]) -> Game {
        g.arrange(P0, hand, &TOP, &[], &[]);
        g.action_phase();
        g
    }

    fn hand(g: &Game) -> u16 {
        g.size(Loc::Hand(P0))
    }

    /// Dominion-Nocturne-Rules p.2, p.7: each player starts with a Cursed Gold in place of a
    /// Copper. The deck holds ten cards, the pile the other 48 Coppers, the Supply no Cursed
    /// Gold; both players know both starting decks. Without Pooka the deck is the usual one.
    #[test]
    fn each_player_starts_with_the_heirloom_in_place_of_a_copper() {
        let zones = |p| [Loc::Hand(p), Loc::Deck(p)];
        for (piles, cursed) in [(&["Pooka", "Village"][..], 1), (&["Village"], 0)] {
            let g = Game::new(piles);
            let has = |p, c| -> u8 { zones(p).map(|at| g.count(at, c)).iter().sum() };
            for p in [P0, P1] {
                assert_eq!((has(p, id::COPPER), has(p, id::ESTATE)), (7 - cursed, 3), "{piles:?}");
                assert_eq!(zones(p).map(|at| g.size(at)), [5, 5]);
            }
            assert_eq!(g.count(Loc::Supply, id::COPPER), 46 + 2 * cursed);
            assert_eq!(g.s.slot_of(id::CURSED_GOLD).is_some(), cursed == 1);
            if cursed == 1 {
                assert_eq!([P0, P1].map(|p| has(p, id::CURSED_GOLD)), [1, 1]);
                let k = g.slot(id::CURSED_GOLD);
                assert!(!g.s.in_supply(k) && g.count(Loc::Supply, id::CURSED_GOLD) == 0);
                let o = g.s.observe(P0);
                let (coppers, golds) = (o.unknown(id::COPPER), o.unknown(id::CURSED_GOLD));
                assert_eq!((coppers, golds, o.unknown(id::ESTATE)), (6, 1, 3), "P1's deck and hand, by kind");
                assert_eq!(o.known(Zone::Supply, id::CURSED_GOLD), 0);
            }
            assert_eq!(g.s.empty_supply_piles(), 0, "the Heirloom is no empty pile");
        }
    }

    /// Dominion-Nocturne-Rules p.7: any Treasure in hand but a Cursed Gold, or none. Trashed, the
    /// player draws four; declined, nothing is trashed and nothing drawn.
    #[test]
    fn a_treasure_is_trashed_for_four_cards_or_nothing_happens() {
        let mut g = with(&["Pooka"], &[id::POOKA, id::COPPER, id::GOLD, id::CURSED_GOLD, id::ESTATE]);
        g.play(id::POOKA);
        assert_eq!(g.asks(), Some((P0, TRASH, 0)));
        assert_eq!(g.legal(), [Choice::Stop, card(id::COPPER), card(id::GOLD)]);
        g.refused(card(id::CURSED_GOLD));
        g.refused(card(id::ESTATE));
        let (trash, mut declined) = (g.size(Loc::Trash), g);
        declined.step(Choice::Stop);
        assert_eq!((hand(&declined), declined.size(Loc::Trash)), (4, trash));
        g.step(card(id::GOLD));
        assert_eq!((hand(&g), g.size(Loc::Trash), g.actions()), (4 - 1 + 4, trash + 1, 0));
    }

    /// With Cursed Gold the only Treasure in hand there is nothing to trash; with Coppers beside
    /// it only they are offered.
    #[test]
    fn cursed_gold_alone_cannot_be_trashed() {
        let mut g = with(&["Pooka"], &[id::POOKA, id::CURSED_GOLD, id::ESTATE, id::ESTATE, id::ESTATE]);
        g.play(id::POOKA);
        assert_eq!((g.asks().map(|a| a.1), hand(&g)), (Some(Asker::Turn(Phase::Treasure)), 4));
        let mut g = with(&["Pooka"], &[id::POOKA, id::CURSED_GOLD, id::COPPER, id::COPPER, id::COPPER]);
        g.play(id::POOKA);
        assert_eq!(g.legal(), [Choice::Stop, card(id::COPPER)]);
    }

    /// Tomb's token comes with the trash, before the draw (the wiki's page for Pooka).
    #[test]
    fn the_trash_resolves_before_the_draw() {
        let k = Kingdom::from_names(&["Pooka"], &["Tomb"]).expect("runs");
        let hand_cards = [id::POOKA, id::COPPER, id::ESTATE, id::ESTATE, id::ESTATE];
        let mut g = at(Game::of(k, Rules { auto_single: false }, 17), &hand_cards);
        g.play(id::POOKA);
        g.step(card(id::COPPER));
        assert_eq!((g.legal(), hand(&g)), (vec![card(id::TOMB)], 3), "trashed, not drawn yet");
        g.step(card(id::TOMB));
        assert_eq!((g.vp_tokens(), hand(&g)), ([1, 0], 3 + 4));
    }

    /// Throne Room: the choice is made at each play.
    #[test]
    fn throne_room_on_pooka_asks_twice() {
        let mut g =
            with(&["Pooka", "Throne Room"], &[id::THRONE_ROOM, id::POOKA, id::COPPER, id::SILVER, id::ESTATE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::POOKA));
        g.step(card(id::SILVER));
        assert_eq!((g.asks(), hand(&g)), (Some((P0, TRASH, 0)), 2 + 4));
        assert_eq!(g.legal(), [Choice::Stop, card(id::COPPER)]);
        let mut declined = g;
        declined.step(Choice::Stop);
        assert_eq!((declined.played(id::POOKA), hand(&declined)), (2, 6));
        g.step(card(id::COPPER));
        assert_eq!((g.played(id::POOKA), hand(&g)), (2, 5 + 4));
    }

    /// Reckless: one play, the trash and the draw twice; the card goes back to its pile.
    #[test]
    fn a_reckless_pooka_asks_twice_in_one_play() {
        let g = Game::traits(&["Pooka"], &[], &[("Reckless", "Pooka")]);
        let mut g = at(g, &[id::POOKA, id::COPPER, id::SILVER, id::ESTATE, id::ESTATE]);
        g.play(id::POOKA);
        g.step(card(id::COPPER));
        assert_eq!((g.asks(), hand(&g)), (Some((P0, TRASH, 0)), 3 + 4));
        g.step(card(id::SILVER));
        assert_eq!((g.played(id::POOKA), hand(&g)), (1, 6 + 4));
        let pile = g.count(Loc::Supply, id::POOKA);
        g.next_turn();
        assert_eq!(g.count(Loc::Supply, id::POOKA), pile + 1);
    }

    /// Pooka costs 5: Overlord plays it where it lies, and Band of Misfits only when Cheap makes
    /// it cost 4. It stays in its pile, and its instructions run whole.
    #[test]
    fn a_card_that_plays_supply_cards_plays_pooka_by_its_cost() {
        let piles = ["Pooka", "Overlord", "Band of Misfits", "Village"];
        for (by, cheap, offered) in [
            (id::OVERLORD, false, true),
            (id::OVERLORD, true, true),
            (id::BAND_OF_MISFITS, false, false),
            (id::BAND_OF_MISFITS, true, true),
        ] {
            let on: &[(&str, &str)] = if cheap { &[("Cheap", "Pooka")] } else { &[] };
            let hand_cards = [by, id::COPPER, id::ESTATE, id::ESTATE, id::ESTATE];
            let mut g = at(Game::traits(&piles, &[], on), &hand_cards);
            let pile = g.count(Loc::Supply, id::POOKA);
            g.play(by);
            assert_eq!(g.legal().contains(&card(id::POOKA)), offered, "{} cheap {cheap}", by.name());
            if offered {
                g.step(card(id::POOKA));
                g.step(card(id::COPPER));
                assert_eq!((hand(&g), g.count(Loc::Supply, id::POOKA)), (3 + 4, pile));
                assert_eq!(g.count(Loc::InPlay(P0), id::POOKA), 0);
            }
        }
    }

    /// Inheritance sets aside a card of at most 4 coins: Pooka only when Cheap lowers it, and
    /// then P0's Estates play it.
    #[test]
    fn a_cheap_pooka_is_played_through_an_estate() {
        for cheap in [false, true] {
            let on: &[(&str, &str)] = if cheap { &[("Cheap", "Pooka")] } else { &[] };
            let mut g = Game::traits(&["Pooka", "Village", "Smithy"], &["Inheritance"], on);
            let seven = [id::GOLD, id::GOLD, id::COPPER, id::ESTATE, id::ESTATE];
            g.arrange(P0, &seven, &TOP[..5], &[], &[]);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.step(Choice::Mode(0));
            g.until(P0, Phase::Buy);
            g.step(card(id::INHERITANCE));
            assert_eq!(g.legal().contains(&card(id::POOKA)), cheap);
            if !cheap {
                continue;
            }
            g.step(card(id::POOKA));
            assert_eq!(g.turn().0, P1, "no Buy is left, so the turn ended");
            g.next_turn();
            g.arrange(P0, &[id::ESTATE, id::COPPER, id::DUCHY, id::DUCHY, id::DUCHY], &[id::DUCHY; 4], &[], &[]);
            g.action_phase();
            g.play(id::ESTATE);
            assert_eq!(g.asks(), Some((P0, TRASH, 0)));
            g.step(card(id::COPPER));
            assert_eq!((g.played(id::ESTATE), g.played(id::POOKA), hand(&g)), (1, 1, 3 + 4));
        }
    }

    /// The Way in place of Pooka's instructions: nothing is trashed and nothing drawn by Pooka.
    #[test]
    fn pooka_used_for_the_way_trashes_nothing() {
        let g = Game::mouse(&["Pooka"], "Village", Rules::default(), 17);
        let mut g = at(g, &[id::POOKA, id::COPPER, id::ESTATE, id::ESTATE, id::ESTATE]);
        let trash = g.size(Loc::Trash);
        g.play(id::POOKA);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((hand(&g), g.size(Loc::Trash), g.actions()), (4 + 1, trash, 2), "the Village's card and Actions");
    }

    /// Way of the Mouse's card costs 2 or 3, so Pooka is never set aside, Cheap or not.
    #[test]
    fn pooka_cannot_be_the_way_s_card() {
        let k = Kingdom::from_names(&["Smithy"], &["Way of the Mouse"]).expect("runs");
        assert_eq!(k.mouse_refusal(id::POOKA), Some("does not cost 2 or 3 coins"));
    }

    /// The four cards drawn are P0's to see; the card trashed is public.
    #[test]
    fn the_cards_drawn_are_hidden_and_the_card_trashed_is_public() {
        let picks = playing(&[id::POOKA, id::COPPER]);
        let asked = alike(P1, drawing(&["Pooka"], id::POOKA, 4), 1, picks);
        assert!(asked.contains(&TRASH), "{asked:?}");
        let mut g = with(&["Pooka"], &[id::POOKA, id::COPPER, id::SILVER, id::ESTATE, id::ESTATE]);
        g.play(id::POOKA);
        let mut other = g;
        g.step(card(id::COPPER));
        other.step(card(id::SILVER));
        assert!(g.s.observe(P1) != other.s.observe(P1));
    }
}
