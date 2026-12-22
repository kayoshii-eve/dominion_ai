//! One card, one Action, one coin. Then any number of cards from hand are discarded at once,
//! and the player may gain onto the deck a card that costs exactly as many coins as that number
//! (Dominion-Adventures-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Artificer;

impl Behavior for Artificer {
    const ID: CardId = id::ARTIFICER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Artificer>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coins(1);
    p.pick(Discard { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<Artificer> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: n }
    }

    fn take(self, h: Hook<'_, Artificer>, sel: Selection) -> Spent {
        let coins = sel.len();
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.ask(Gain { owner: self.owner, coins });
        spent
    }
}

/// `coins` is the number of cards discarded, which both players saw. A cost with a Potion or
/// Debt is never "exactly" that many coins. Stop gains nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gain {
    owner: Player,
    coins: u8,
}

impl Decide<Artificer> for Gain {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.cost_of(c) == Cost::coins(self.coins))
    }

    fn resume(self, h: Hook<'_, Artificer>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().gain(self.owner, card, GainTo::DeckTop);
        }
    }
}

frames!(Artificer => enum Frame {
    pick Discard(Discard),
    ask Gain(Gain),
});
holds!(Discard { owner });
holds!(Gain { owner, coins });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Artificer", "Throne Room", "Possession", "Village"];
    const ASK: Asker = Asker::Card(id::ARTIFICER);

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// Picks `discards`, stops, and takes `gain`.
    fn answer(g: &mut Game, discards: &[CardId], gain: Option<CardId>) {
        for &c in discards {
            g.step(card(c));
        }
        if g.asks().is_some_and(|a| (a.1, a.2) == (ASK, 0)) {
            g.step(Choice::Stop);
        }
        g.step(gain.map_or(Choice::Stop, card));
    }

    /// Dominion-Adventures-Rules p.10: two discards gain a card of exactly two coins, onto the
    /// deck; the card drawn may be one of them.
    #[test]
    fn discards_two_and_gains_a_two_onto_the_deck() {
        let mut g = ready(&[id::ARTIFICER, id::COPPER], &[id::GOLD]);
        g.play(id::ARTIFICER);
        assert_eq!((g.actions(), g.coins()), (1, 1));
        g.step(card(id::COPPER));
        g.step(card(id::GOLD));
        assert_eq!(g.legal(), vec![Choice::Stop, card(id::ESTATE)], "only two coins exactly");
        g.step(card(id::ESTATE));
        assert_eq!((g.size(Loc::Deck(P0)), g.count(Loc::Discard(P0), id::GOLD)), (1, 1));
        assert_eq!(g.seen(P1, Loc::Deck(P0), id::ESTATE), 1, "a gain is public");
    }

    /// No discard gains a card of no coins, or nothing; six discards never gain a card with a
    /// Potion in its cost.
    #[test]
    fn none_discarded_gains_a_zero_and_a_potion_cost_never_matches() {
        let mut g = ready(&[id::ARTIFICER], &[id::ESTATE]);
        g.play(id::ARTIFICER);
        g.step(Choice::Stop);
        assert!(g.legal().contains(&card(id::COPPER)) && !g.legal().contains(&card(id::ESTATE)));
        g.step(Choice::Stop);
        assert_eq!(g.size(Loc::Deck(P0)), 0);

        let mut g = ready(&[&[id::ARTIFICER], &[id::COPPER; 5][..]].concat(), &[id::COPPER]);
        g.play(id::ARTIFICER);
        for _ in 0..6 {
            g.step(card(id::COPPER));
        }
        assert!(g.legal().contains(&card(id::GOLD)) && !g.legal().contains(&card(id::POSSESSION)));
    }

    /// Under Throne Room it does everything twice. With nothing left to draw it still asks.
    #[test]
    fn under_throne_room_and_with_nothing_to_draw() {
        let mut g = ready(&[id::THRONE_ROOM, id::ARTIFICER, id::COPPER], &[id::COPPER, id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::ARTIFICER));
        answer(&mut g, &[id::COPPER, id::COPPER], Some(id::ESTATE));
        answer(&mut g, &[], None);
        assert_eq!((g.coins(), g.actions(), g.count(Loc::Hand(P0), id::ESTATE)), (2, 2, 1));

        let mut g = ready(&[id::ARTIFICER], &[]);
        g.play(id::ARTIFICER);
        assert_eq!((g.size(Loc::Hand(P0)), g.coins(), g.asks().map(|a| a.1)), (0, 1, Some(ASK)));
    }

    /// A shuffle in the middle: the empty deck takes the discard pile back before the draw.
    #[test]
    fn draws_through_a_shuffle() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::ARTIFICER], &[], &[], &[id::GOLD]);
        g.action_phase();
        g.play(id::ARTIFICER);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Discard(P0))), (1, 0));
    }

    /// In a possessed turn the card goes to the possessor's discard pile, not onto a deck.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains_it() {
        let mut g = ready(&[id::POSSESSION], &[id::COPPER; 8]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::ARTIFICER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::ARTIFICER);
        assert_eq!((g.turn().1, g.actor()), (TurnKind::Possessed, Some(P0)));
        answer(&mut g, &[id::COPPER, id::COPPER], Some(id::ESTATE));
        assert_eq!((g.count(Loc::Discard(P0), id::ESTATE), g.count(Loc::Deck(P1), id::ESTATE)), (1, 0));
    }

    /// The card drawn is its owner's to know.
    #[test]
    fn the_other_player_does_not_learn_the_draw() {
        alike(P1, drawing(&PILES, id::ARTIFICER, 1), 1, playing(&[id::ARTIFICER]));
    }

    /// A called Royal Carriage does all of it again (Dominion-Adventures-Rules p.14); Overlord
    /// plays the one in the pile (Dominion-Rules-DarkAges p.5 for a card played where it lies).
    #[test]
    fn under_royal_carriage_and_overlord() {
        let mut g = Game::with_carriage("Artificer", &[id::ARTIFICER], &[id::COPPER; 20]);
        g.play(id::ARTIFICER);
        answer(&mut g, &[], None);
        g.call_carriage();
        answer(&mut g, &[], None);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.coins()), (2, 2, 2));

        let mut g = Game::new(&["Artificer", "Overlord"]);
        g.arrange(P0, &[id::OVERLORD], &[id::SILVER; 5], &[], &[]);
        g.action_phase();
        g.play(id::OVERLORD);
        g.step(Choice::Stop);
        assert_eq!(g.asks().map(|a| a.2), Some(1), "its gain of a card of no coins");
        g.step(card(id::COPPER));
        assert_eq!((g.actions(), g.coins(), g.count(Loc::DeckTop(P0, 1), id::COPPER)), (1, 1, 1));
    }

    /// Four cards discarded together, the swapped one under a Copper.
    #[test]
    fn the_other_player_does_not_learn_the_discards() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::ARTIFICER, x, id::COPPER, id::COPPER], &[id::COPPER, y], &[], &[]);
            g.action_phase();
            g.play(id::ARTIFICER);
        });
        let copper = card(id::COPPER);
        let picks = [id::GOLD, id::SILVER].map(|x| [copper, copper, copper, card(x), Choice::Stop]);
        alike_discarding(w, P0, [&picks[0], &picks[1]]);
    }
}
