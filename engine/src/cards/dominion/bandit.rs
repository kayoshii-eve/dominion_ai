//! The player gains a Gold. Every other player turns the top two deck cards face up, trashes
//! one of them that is a Treasure but not a Copper if there is one, and discards the rest
//! (Dominion2nd p.12).

use crate::card::prelude::*;

pub(crate) struct Bandit;

impl Behavior for Bandit {
    const ID: CardId = id::BANDIT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Bandit>, me: Me) {
    let gold = h.state().slot_of(id::GOLD);
    let mut p = h.plan();
    if let Some(gold) = gold {
        p.gain(me.owner(), gold, GainTo::Discard);
    }
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Bandit> for Hit {
    /// The discard is written after the ask, so it runs whether or not the ask had a choice.
    fn hit(self, h: Hook<'_, Bandit>, _attacker: Me, victim: Player) {
        let mut p = h.plan();
        p.reveal_top(victim, 2);
        p.ask(TrashOne { victim });
        p.discard_aside(victim);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    victim: Player,
}

impl Decide<Bandit> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Aside(self.victim))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card, Whose::Player(self.victim)).has(Types::TREASURE) && s.id(card) != id::COPPER
    }

    fn resume(self, h: Hook<'_, Bandit>, card: Slot) {
        h.plan().trash(self.victim, card, Loc::Aside(self.victim));
    }
}

frames!(Bandit => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
});
holds!(Hit {});
holds!(TrashOne { victim });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn bandit_played(p1_top: &[CardId], p1_discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Bandit"]);
        g.arrange(P0, &[id::BANDIT], &[], &[], &[]);
        g.arrange(P1, &[id::COPPER], p1_top, &[], p1_discard);
        g.action_phase();
        g.play(id::BANDIT);
        g
    }

    /// Dominion2nd p.12: a Gold to the discard pile first; the opponent reveals
    /// the top two, trashes one Treasure that is not a Copper, choosing when there are two, and
    /// discards the rest.
    #[test]
    fn bandit_with_two_treasures_revealed_trashes_the_one_chosen() {
        let mut g = bandit_played(&[id::SILVER, id::GOLD, id::ESTATE], &[]);
        assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1, "the Gold comes first");
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::BANDIT), 1)));
        assert_eq!(offered(&g.legal()), [Some("Silver"), Some("Gold")]);
        for c in [Choice::Stop, card(id::COPPER), card(id::ESTATE)] {
            g.refused(c);
        }
        let trash = g.count(Loc::Trash, id::GOLD);
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Trash, id::GOLD), g.count(Loc::Discard(P1), id::SILVER)), (trash + 1, 1));
        assert_eq!((g.size(Loc::Deck(P1)), g.size(Loc::Aside(P1))), (1, 0));
    }

    /// One Treasure other than Copper: it is trashed without a decision; the other card is
    /// discarded.
    #[test]
    fn bandit_with_one_treasure_revealed_trashes_it() {
        let g = bandit_played(&[id::SILVER, id::ESTATE], &[]);
        assert!(g.past_actions(), "one choice, which the engine takes");
        assert_eq!((g.count(Loc::Discard(P1), id::ESTATE), g.count(Loc::Discard(P1), id::SILVER)), (1, 0));
    }

    /// Dominion2nd p.12: no Treasure other than Copper: both are discarded; a Copper is never
    /// trashed.
    #[test]
    fn bandit_with_no_treasure_but_copper_revealed_discards_both() {
        let g = bandit_played(&[id::COPPER, id::ESTATE], &[]);
        assert_eq!((g.count(Loc::Discard(P1), id::COPPER), g.count(Loc::Discard(P1), id::ESTATE)), (1, 1));
        assert!(g.past_actions());
    }

    /// Dominion2nd p.8: revealed cards are seen by both, and so are the cards discarded and
    /// trashed after them.
    #[test]
    fn bandit_reveals_to_both_players() {
        let g = bandit_played(&[id::SILVER, id::ESTATE], &[]);
        assert_eq!(
            (g.seen(P0, Loc::Discard(P1), id::ESTATE), g.seen(P0, Loc::Trash, id::SILVER)),
            (1, g.count(Loc::Trash, id::SILVER))
        );
    }

    /// Dominion2nd p.8: one card in the deck and a discard pile: the pile is shuffled under it
    /// first; with nothing at all, nothing is revealed.
    #[test]
    fn bandit_against_a_short_or_empty_deck() {
        let g = bandit_played(&[id::SILVER], &[id::ESTATE]);
        assert_eq!(g.size(Loc::Discard(P1)), 1, "Silver trashed, the shuffled Estate discarded");
        assert_eq!(g.count(Loc::Discard(P1), id::ESTATE), 1);
        let g = bandit_played(&[], &[]);
        assert_eq!((g.size(Loc::Discard(P1)), g.size(Loc::Aside(P1)), g.size(Loc::Hand(P1))), (0, 0, 1));
    }

    /// An empty Gold pile: no Gold, and the Attack goes on.
    #[test]
    fn bandit_with_no_gold_left_still_attacks() {
        let mut g = Game::new(&["Bandit"]);
        g.drain(id::GOLD, 30);
        g.arrange(P0, &[id::BANDIT], &[], &[], &[]);
        g.arrange(P1, &[], &[id::SILVER, id::ESTATE], &[], &[]);
        g.action_phase();
        g.play(id::BANDIT);
        assert_eq!((g.size(Loc::Discard(P0)), g.count(Loc::Discard(P1), id::ESTATE)), (0, 1));
    }
}
