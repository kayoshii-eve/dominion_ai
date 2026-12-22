//! Played: one card, one more Action, a Rats gained, then a card that is not a Rats trashed from
//! hand, or the hand shown when it has none. Trashed itself, it draws its trasher a card
//! (Dominion-Rules-DarkAges p.9).

use crate::card::prelude::*;

pub(crate) struct Rats;

impl Behavior for Rats {
    const ID: CardId = id::RATS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

fn play(h: Hook<'_, Rats>, me: Me) {
    let owner = me.owner();
    let rats = h.state().slot_of(id::RATS);
    let mut p = h.plan();
    p.draw(owner, 1);
    p.add_actions(1);
    if let Some(rats) = rats {
        p.gain(owner, rats, GainTo::Discard);
    }
    p.then(Gained { owner });
}

fn trashed(h: Hook<'_, Rats>, f: Fired) {
    h.plan().draw(f.player, 1);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained {
    owner: Player,
}

impl Then<Rats> for Gained {
    fn resume(self, h: Hook<'_, Rats>) {
        let s = h.state();
        let rats = s.slot_of(id::RATS).map_or(0, |k| s.count(Loc::Hand(self.owner), k));
        let other = h.hand_size(self.owner) > u16::from(rats);
        let mut p = h.plan();
        if other {
            p.ask(TrashOne { owner: self.owner });
        } else {
            p.reveal_hand(self.owner);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Rats> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.id(card) != id::RATS
    }

    fn resume(self, h: Hook<'_, Rats>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(Rats => enum Frame {
    then Gained(Gained),
    ask TrashOne(TrashOne),
});
holds!(Gained { owner });
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const PILES: [&str; 8] =
        ["Rats", "Chapel", "Market Square", "Squire", "Throne Room", "Royal Carriage", "Possession", "Lookout"];
    /// The question of a window in P0's Action phase.
    const WINDOW: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Action), 1));
    const TRASH: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::RATS), 1));

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g
    }

    /// Dominion-Rules-DarkAges p.9: the card is drawn and the Rats gained before the choice, which
    /// a drawn card can answer and a Rats cannot; the choice is required.
    #[test]
    fn rats_brings_a_rats_and_trashes_a_card_that_is_not_one() {
        let mut g = ready(&[id::RATS, id::RATS, id::ESTATE], &[id::GOLD]);
        let left = g.count(Loc::Supply, id::RATS);
        g.play(id::RATS);
        assert_eq!((g.asks(), offered(&g.legal())), (TRASH, vec![Some("Gold"), Some("Estate")]));
        assert_eq!((g.count(Loc::Supply, id::RATS), g.count(Loc::Discard(P0), id::RATS)), (left - 1, 1));
        g.refused(card(id::RATS));
        g.refused(Choice::Stop);
        g.step(card(id::ESTATE));
        assert_eq!((g.actions(), g.count(Loc::Trash, id::GOLD), g.count(Loc::Hand(P0), id::ESTATE)), (1, 0, 0));
    }

    /// The same page: with nothing but Rats in hand the hand is shown and nothing is trashed. The
    /// other player then knows every card of it.
    #[test]
    fn a_hand_of_rats_is_shown() {
        let mut g = ready(&[id::RATS, id::RATS], &[id::RATS]);
        let trash = g.size(Loc::Trash);
        g.play(id::RATS);
        assert_ne!(g.asks(), TRASH);
        assert_eq!((g.size(Loc::Trash), g.seen(P1, Loc::Hand(P0), id::RATS)), (trash, 2));
    }

    /// Dominion-Rules-DarkAges p.4: under Throne Room it is played twice, gains twice and trashes
    /// twice; with an empty Rats pile it still draws and trashes.
    #[test]
    fn throne_room_plays_it_twice_and_an_empty_pile_gives_none() {
        let mut g = ready(&[id::THRONE_ROOM, id::RATS, id::COPPER, id::ESTATE], &[id::COPPER, id::ESTATE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::RATS));
        g.step(card(id::ESTATE));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Discard(P0), id::RATS), g.actions(), g.size(Loc::Hand(P0))), (2, 2, 2));
        let mut g = ready(&[id::RATS, id::COPPER], &[id::ESTATE]);
        g.drain(id::RATS, g.count(Loc::Supply, id::RATS));
        g.play(id::RATS);
        assert_eq!((g.asks(), g.count(Loc::Discard(P0), id::RATS)), (TRASH, 0));
    }

    /// Trashed with nothing else waiting, it draws unasked. Two trashed at once draw two cards
    /// (Dominion-Rules-DarkAges p.6: each card's effect).
    #[test]
    fn each_rats_trashed_draws_one_card() {
        for n in [1, 2] {
            let mut hand = vec![id::CHAPEL];
            hand.extend(vec![id::RATS; n]);
            let mut g = ready(&hand, &[id::GOLD, id::GOLD]);
            g.play(id::CHAPEL);
            for _ in 0..n {
                g.step(card(id::RATS));
            }
            g.close(id::CHAPEL);
            assert!(g.past_actions(), "{:?}", g.asks());
            assert_eq!(usize::from(g.count(Loc::Hand(P0), id::GOLD)), n);
        }
    }

    /// `docs/rules/turn-structure.md` W3, W9: a Rats and a Squire trashed at once wait together,
    /// and their player says which goes first. Both orders do both, each once.
    #[test]
    fn a_rats_and_a_squire_trashed_at_once_act_in_either_order() {
        for first in [id::RATS, id::SQUIRE] {
            let mut g = Game::new(&["Rats", "Chapel", "Squire", "Witch", "Militia"]);
            g.arrange(P0, &[id::CHAPEL, id::RATS, id::SQUIRE], &[id::GOLD, id::GOLD], &[], &[]);
            g.action_phase();
            g.play(id::CHAPEL);
            g.step(card(id::RATS));
            g.step(card(id::SQUIRE));
            assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![Some("Rats"), Some("Squire")]));
            g.step(card(first));
            let drawn = g.count(Loc::Hand(P0), id::GOLD);
            assert_eq!(drawn, u8::from(first == id::RATS), "the other waits");
            assert_eq!(g.asks(), Some((P0, Asker::Card(id::SQUIRE), 1)));
            g.step(card(id::WITCH));
            assert!(g.past_actions());
            assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Discard(P0), id::WITCH)), (1, 1));
        }
    }

    /// A Market Square drawn by the first Rats answers the trash of the second one and that of the
    /// first, whose window is still open (Q-0081).
    #[test]
    fn a_market_square_the_rats_draws_answers_both_trashes() {
        for squares in [1, 2] {
            let mut g = ready(&[id::CHAPEL, id::RATS, id::RATS], &[id::MARKET_SQUARE; 2][..squares]);
            g.play(id::CHAPEL);
            g.step(card(id::RATS));
            g.step(card(id::RATS));
            g.close(id::CHAPEL);
            let mut golds = 0;
            for _ in 0..8 {
                if g.asks() != WINDOW {
                    break;
                }
                let square = card(id::MARKET_SQUARE);
                let c = if g.legal().contains(&square) { square } else { g.legal()[0] };
                golds += usize::from(c == square);
                g.step(c);
            }
            assert!(g.past_actions(), "{:?}", g.asks());
            assert_eq!((golds, usize::from(g.count(Loc::Discard(P0), id::GOLD))), (squares, squares));
        }
    }

    /// Q-0141: the cards Sentry and Lookout look at lie apart, so a Rats trashed from among them draws
    /// the card under them, and the two cards go on with the ones they looked at. With none under
    /// them the discard pile is shuffled, without them.
    #[test]
    fn a_rats_trashed_while_cards_are_looked_at_draws_the_card_under_them() {
        let game = |host, top: &[CardId], discard: &[CardId]| {
            let mut g = Game::new(&["Rats", "Lookout", "Sentry"]);
            g.arrange(P0, &[host], top, &[], discard);
            g.action_phase();
            g.play(host);
            g
        };
        let mut g = game(id::LOOKOUT, &[id::RATS, id::CURSE, id::SILVER, id::GOLD, id::ESTATE], &[]);
        g.step(card(id::RATS));
        assert_eq!([id::GOLD, id::CURSE, id::SILVER].map(|c| g.count(Loc::Hand(P0), c)), [1, 0, 0]);
        assert_eq!(g.legal(), [card(id::SILVER), card(id::CURSE)], "the two still looked at");
        g.step(card(id::CURSE));
        assert_eq!((g.size(Loc::Deck(P0)), g.count(Loc::DeckTop(P0, 1), id::SILVER)), (2, 1));

        let mut g = game(id::LOOKOUT, &[id::RATS, id::CURSE, id::SILVER], &[id::GOLD]);
        g.step(card(id::RATS));
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Discard(P0))), (1, 0));
        g.step(card(id::CURSE));
        assert_eq!((g.size(Loc::Deck(P0)), g.count(Loc::DeckTop(P0, 1), id::SILVER)), (1, 1));

        for (second, curses) in [(Choice::Mode(1), [0, 1, 0]), (Choice::Mode(2), [0, 0, 1])] {
            let mut g = game(id::SENTRY, &[id::COPPER, id::RATS, id::CURSE, id::GOLD, id::ESTATE], &[]);
            g.step(Choice::Mode(0));
            g.step(second);
            assert!(g.past_actions(), "{:?}", g.asks());
            assert_eq!(g.count(Loc::Hand(P0), id::GOLD), 1);
            let at = [Loc::Hand(P0), Loc::Discard(P0), Loc::DeckTop(P0, 1)].map(|at| g.count(at, id::CURSE));
            assert_eq!(at, curses, "{second:?}");
        }
    }

    /// The cards War turned over before the Rats it trashes lie apart too, and are discarded after
    /// the Rats draws the card under it.
    #[test]
    fn a_rats_trashed_by_war_draws_the_card_under_it() {
        let mut g = Game::new(&["Rats", "Werewolf"]);
        g.arrange(P0, &[], &[id::CURSE, id::RATS, id::GOLD, id::ESTATE], &[], &[]);
        g.action_phase();
        let war = crate::ids::Hex::of(id::WAR);
        g.run_steps(&[crate::turn::Step::ReceiveHex { player: P0, hex: Some(war) }]);
        assert_eq!([id::GOLD, id::CURSE].map(|c| g.count(Loc::Hand(P0), c)), [1, 0]);
        assert_eq!((g.top_of_discard(P0), g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (Some(id::CURSE), 1, 1));
    }

    /// In a possessed turn the possessed player's Rats, trashed, draws the possessed player the
    /// card (Dominion-Alchemy-Rules p.5: their cards, their draws), and it comes back at its end.
    #[test]
    fn a_possessed_player_draws_for_their_rats() {
        let mut g = ready(&[id::POSSESSION, id::COPPER], &[id::COPPER; 4]);
        g.arrange(P1, &[id::CHAPEL, id::RATS], &[id::GOLD; 7], &[], &[]);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        let hands = [P0, P1].map(|p| g.size(Loc::Hand(p)));
        g.play(id::CHAPEL);
        g.step(card(id::RATS));
        g.close(id::CHAPEL);
        assert_eq!([P0, P1].map(|p| g.size(Loc::Hand(p))), [hands[0], hands[1] - 2 + 1]);
        assert_eq!((g.count(Loc::Hand(P1), id::GOLD), g.count(Loc::PossessedTrash(P1), id::RATS)), (1, 1));
    }

    /// Band of Misfits and Overlord play the Supply's Rats where it lies: it gains, trashes and
    /// stays in its pile.
    #[test]
    fn a_rats_played_from_the_supply_gains_and_trashes() {
        for host in [id::BAND_OF_MISFITS, id::OVERLORD] {
            let mut g = Game::new(&["Rats", "Band of Misfits", "Overlord", "Village"]);
            g.arrange(P0, &[host, id::COPPER, id::ESTATE], &[id::COPPER; 3], &[], &[]);
            g.action_phase();
            let left = g.count(Loc::Supply, id::RATS);
            g.play(host);
            g.step(card(id::RATS));
            assert_eq!(g.asks(), TRASH);
            g.step(card(id::ESTATE));
            assert_eq!((g.count(Loc::Supply, id::RATS), g.count(Loc::Discard(P0), id::RATS)), (left - 1, 1));
        }
    }

    /// Dominion-Adventures-Rules p.14-15: called after a Rats, a Royal Carriage plays it again.
    #[test]
    fn a_royal_carriage_plays_it_again() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::RATS, id::COPPER, id::ESTATE], &[id::COPPER; 3], &[], &[]);
        g.action_phase();
        g.play(id::RATS);
        g.step(card(id::ESTATE));
        assert_eq!((g.asks(), g.legal().len()), (WINDOW, 2));
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::RATS), g.actions()), (2, 2));
    }

    /// Dominion-Empires-Rules p.14: Tomb's token comes with the Rats' card; the order is asked and
    /// both come.
    #[test]
    fn tomb_and_the_rats_both_act() {
        let k = Kingdom::from_names(&["Rats", "Chapel"], &["Tomb"]).expect("runs");
        for first in 0..2 {
            let mut g = Game::of(k, Rules::default(), 17);
            g.arrange(P0, &[id::CHAPEL, id::RATS], &[id::GOLD, id::COPPER], &[], &[]);
            g.action_phase();
            g.play(id::CHAPEL);
            g.step(card(id::RATS));
            g.close(id::CHAPEL);
            assert_eq!((g.asks(), offered(&g.legal()).len()), (WINDOW, 2));
            g.step(g.legal()[first]);
            assert!(g.past_actions(), "{:?}", g.asks());
            assert_eq!((g.vp_tokens(), g.count(Loc::Hand(P0), id::GOLD)), ([1, 0], 1));
        }
    }

    /// The other player sees that a card was drawn, not which, when the Rats is played and when it
    /// is trashed. World A draws a Gold and holds a Silver, world B the reverse.
    #[test]
    fn the_cards_rats_draws_stay_hidden() {
        let played = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::RATS, x, id::COPPER], &[y, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
        });
        alike(P1, played, 1, playing(&[id::RATS, id::COPPER]));
        let trashed = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::CHAPEL, id::RATS, x], &[y, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
        });
        let mut once = playing(&[id::CHAPEL, id::RATS]);
        alike(P1, trashed, 1, move |g| once(g));
    }
}
