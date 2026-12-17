//! The player gains into hand a card costing at most five coins, then puts any card from hand
//! on top of the deck, possibly the one just gained (Dominion2nd p.12).

use crate::card::prelude::*;

pub(crate) struct Artisan;

impl Behavior for Artisan {
    const ID: CardId = id::ARTISAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Artisan>, me: Me) {
    let mut p = h.plan();
    p.ask(GainToHand { owner: me.owner() });
    p.ask(PutBack { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainToHand {
    owner: Player,
}

impl Decide<Artisan> for GainToHand {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(5))
    }

    fn resume(self, h: Hook<'_, Artisan>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Hand);
    }
}

/// Not shown: the deck position is known to the owner only.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutBack {
    owner: Player,
}

impl Decide<Artisan> for PutBack {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Artisan>, card: Slot) {
        h.plan().topdeck(self.owner, card);
    }
}

frames!(Artisan => enum Frame {
    ask GainToHand(GainToHand),
    ask PutBack(PutBack),
});
holds!(GainToHand { owner });
holds!(PutBack { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn artisan_played() -> Game {
        let mut g = Game::new(&["Artisan", "Market"]);
        g.arrange(P0, &[id::ARTISAN, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::ARTISAN);
        g
    }

    /// Dominion2nd p.12: a card whose cost is at most five into hand, then a card from hand onto the
    /// deck, which may be the one gained.
    #[test]
    fn artisan_gains_into_hand_then_puts_a_card_onto_the_deck() {
        let mut g = artisan_played();
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::ARTISAN), 0)));
        g.step(card(id::DUCHY));
        assert_eq!(g.count(Loc::Hand(P0), id::DUCHY), 1, "gained into hand before the put-back");
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::ARTISAN), 1)));
        assert_eq!(offered(&g.legal()), [Some("Copper"), Some("Duchy")]);
        g.step(card(id::DUCHY));
        assert_eq!((g.size(Loc::Deck(P0)), g.count(Loc::Deck(P0), id::DUCHY)), (1, 1));
        assert_eq!(g.s.known_top(P0, 0), g.s.slot_of(id::DUCHY), "on top");
    }

    /// Dominion2nd p.12: the gain is required and costs at most five; coins cannot raise it.
    /// The put-back is required too: no Stop.
    #[test]
    fn artisan_offers_cards_up_to_five_then_any_card_in_hand() {
        let mut g = artisan_played();
        let five = ["Copper", "Silver", "Estate", "Duchy", "Curse", "Market"].map(Some);
        assert_eq!(offered(&g.legal()), five);
        for c in [card(id::GOLD), card(id::ARTISAN), card(id::PROVINCE), Choice::Stop] {
            g.refused(c);
        }
        g.step(card(id::SILVER));
        g.refused(Choice::Stop);
        g.refused(card(id::GOLD));
        g.accepted(&g.legal());
    }

    /// The gain is public; the card put onto the deck is known to its owner only, so the other
    /// player loses track of which card left the hand.
    #[test]
    fn the_card_artisan_puts_back_is_hidden_from_the_other_player() {
        let mut g = artisan_played();
        g.step(card(id::DUCHY));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::DUCHY), 1, "the gain was seen");
        g.step(card(id::DUCHY));
        assert_eq!((g.seen(P0, Loc::Deck(P0), id::DUCHY), g.seen(P1, Loc::Deck(P0), id::DUCHY)), (1, 0));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::DUCHY), 0);
    }

    /// Dominion2nd p.12: the cards left in hand when the card goes onto the deck stay hidden
    /// from the other player. Three Coppers keep a mark when a private move takes one card from
    /// the hand, so showing the hand first would fail this test.
    #[test]
    fn artisan_leaves_the_cards_kept_in_hand_hidden_from_the_other_player() {
        let mut g = Game::new(&["Artisan", "Market"]);
        g.arrange(P0, &[id::ARTISAN, id::COPPER, id::COPPER, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::ARTISAN);
        g.step(card(id::DUCHY));
        g.step(card(id::DUCHY));
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.count(Loc::Hand(P0), id::DUCHY)), (3, 0));
        assert_eq!(g.known(P1, Loc::Hand(P0)), 0, "P1 knows none of the cards kept");
    }
}
