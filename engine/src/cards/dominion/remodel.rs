//! The player trashes a card from hand and gains a card costing at most two coins more. With
//! an empty hand nothing happens (Dominion2nd p.14).

use crate::card::prelude::*;

pub(crate) struct Remodel;

impl Behavior for Remodel {
    const ID: CardId = id::REMODEL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Remodel>, me: Me) {
    h.plan().ask(TrashOne { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Remodel> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Remodel>, card: Slot) {
        let cap = h.state().cost_of(card).plus(2);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainUpTo { owner: self.owner, cap });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
    cap: Cost,
}

impl Decide<Remodel> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, Remodel>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Remodel => enum Frame {
    ask TrashOne(TrashOne),
    ask GainUpTo(GainUpTo),
});
holds!(TrashOne { owner });
holds!(GainUpTo { owner } cards { cap });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn remodel_in_hand(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Remodel", "Market", "Smithy"]);
        g.arrange(P0, hand, &[], &[], &[]);
        g.action_phase();
        g
    }

    /// Dominion2nd p.14: a card from hand to the trash first, then a gain costing up to two more
    /// into the discard pile.
    #[test]
    fn remodel_trashes_then_gains_one_at_most_two_dearer() {
        let mut g = remodel_in_hand(&[id::REMODEL, id::SILVER, id::ESTATE]);
        let trash = g.count(Loc::Trash, id::SILVER);
        g.play(id::REMODEL);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::REMODEL), 0)));
        g.step(card(id::SILVER));
        assert_eq!(g.count(Loc::Trash, id::SILVER), trash + 1, "trashed before the gain is asked");
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::REMODEL), 1)));
        g.step(card(id::MARKET));
        assert_eq!((g.count(Loc::Discard(P0), id::MARKET), g.count(Loc::Hand(P0), id::ESTATE)), (1, 1));
    }

    /// Dominion2nd p.14: the trash is required and offers each kind in hand, not the Remodel
    /// itself and no Stop; the gain offers any Supply card at most two dearer, the trashed kind
    /// included, and refuses dearer ones.
    #[test]
    fn remodel_offers_each_card_in_hand_then_each_card_at_most_two_dearer() {
        let mut g = remodel_in_hand(&[id::REMODEL, id::SILVER, id::ESTATE]);
        g.play(id::REMODEL);
        assert_eq!(offered(&g.legal()), [Some("Silver"), Some("Estate")]);
        for c in [Choice::Stop, card(id::REMODEL), card(id::GOLD)] {
            g.refused(c);
        }
        g.step(card(id::SILVER));
        let five = ["Copper", "Silver", "Estate", "Duchy", "Curse", "Remodel", "Market", "Smithy"].map(Some);
        assert_eq!(offered(&g.legal()), five);
        for c in [card(id::GOLD), card(id::PROVINCE), Choice::Stop] {
            g.refused(c);
        }
        g.accepted(&g.legal());
    }

    /// Dominion2nd p.14: with no card to trash, nothing is gained.
    #[test]
    fn remodel_with_an_empty_hand_gains_nothing() {
        let mut g = remodel_in_hand(&[id::REMODEL]);
        let discard = g.size(Loc::Discard(P0));
        g.play(id::REMODEL);
        assert!(g.past_actions());
        assert_eq!(g.size(Loc::Discard(P0)), discard);
    }

    /// The cap holds a Potion only when the trashed card's cost does (Dominion-Alchemy-Rules p.2).
    #[test]
    fn the_cap_admits_a_potion_cost_only_after_one() {
        for (trashed, admitted) in [(id::PROVINCE, false), (id::FAMILIAR, true)] {
            let mut g = Game::new(&["Remodel", "Familiar", "Transmute", "Vineyard"]);
            g.ask_everything();
            g.arrange(P0, &[id::REMODEL, trashed], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            g.play(id::REMODEL);
            g.step(card(trashed));
            for dear in [id::TRANSMUTE, id::VINEYARD] {
                assert_eq!(g.legal().contains(&card(dear)), admitted, "{} after {}", dear.name(), trashed.name());
            }
        }
    }
}
