//! Two coins; the other player trashes the top card of their deck. A card costing three or more
//! gives them a cheaper card that shares a type with it, if there is one; a cheaper card, or no
//! card to trash (Q-0212), a Curse.

use crate::card::prelude::*;

pub(crate) struct Barbarian;

impl Behavior for Barbarian {
    const ID: CardId = id::BARBARIAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Barbarian>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Barbarian> for Hit {
    fn hit(self, h: Hook<'_, Barbarian>, _attacker: Me, victim: Player) {
        h.plan().trash_from_deck(victim, 0).after(Trashed { victim });
    }
}

/// Receives the trashed card, or none when the victim had no card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trashed {
    victim: Player,
}

impl After<Barbarian> for Trashed {
    fn resume(self, h: Hook<'_, Barbarian>, did: Outcome) {
        let victim = self.victim;
        let three = did.card.filter(|&c| did.moved > 0 && Cost::coins(3).le(h.state().cost_of(c)));
        let curse = h.state().slot_of(id::CURSE);
        let mut p = h.plan();
        if let Some(trashed) = three {
            p.ask(Cheaper { victim, trashed });
        } else if let Some(curse) = curse {
            p.gain(victim, curse, GainTo::Discard);
        }
    }
}

/// The victim's gain: a Supply card that costs less than the trashed one and has one of its types.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Cheaper {
    victim: Player,
    trashed: Slot,
}

impl Decide<Barbarian> for Cheaper {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).lt(s.cost_of(self.trashed)) && s.types_of(card).has(s.types_of(self.trashed))
    }

    fn resume(self, h: Hook<'_, Barbarian>, card: Slot) {
        h.plan().gain(self.victim, card, GainTo::Discard);
    }
}

frames!(Barbarian => enum Frame {
    then Each(EachOther<Hit>),
    after Trashed(Trashed),
    ask Cheaper(Cheaper),
});
holds!(Hit {});
holds!(Trashed { victim });
holds!(Cheaper { victim } cards { trashed });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn played(top: &[CardId]) -> Game {
        let mut g = Game::new(&["Barbarian", "Moat", "Throne Room", "Village", "Nobles", "Overlord"]);
        g.ask_everything();
        g.arrange(P0, &[id::BARBARIAN], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, &[], top, &[], &[]);
        g.action_phase();
        g
    }

    /// A card costing three or more gives a cheaper card sharing a type, chosen by its owner.
    #[test]
    fn a_cheaper_card_of_a_shared_type() {
        let mut g = played(&[id::GOLD, id::COPPER]);
        g.play(id::BARBARIAN);
        assert_eq!((g.coins(), g.asks().map(|a| a.0)), (2, Some(P1)));
        g.refused(card(id::GOLD));
        g.refused(card(id::ESTATE));
        g.step(card(id::SILVER));
        assert_eq!(g.count(Loc::Discard(P1), id::SILVER), 1);
    }

    /// Three coins are enough: a Silver gives a cheaper Treasure.
    #[test]
    fn a_card_costing_three() {
        let mut g = played(&[id::SILVER]);
        g.play(id::BARBARIAN);
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Discard(P1), id::COPPER), g.count(Loc::Discard(P1), id::CURSE)), (1, 0));
    }

    /// A card of two types shares either: Nobles gives an Estate or a Village.
    #[test]
    fn any_shared_type_counts() {
        let mut g = played(&[id::NOBLES]);
        g.play(id::BARBARIAN);
        g.refused(card(id::SILVER));
        assert!(g.legal().contains(&card(id::ESTATE)) && g.legal().contains(&card(id::VILLAGE)));
    }

    /// Cheaper than three, or no card at all: a Curse.
    #[test]
    fn a_curse_for_a_cheap_card_or_none() {
        let mut g = played(&[id::ESTATE]);
        g.play(id::BARBARIAN);
        assert_eq!(g.count(Loc::Discard(P1), id::CURSE), 1);
        let mut g = played(&[]);
        g.play(id::BARBARIAN);
        assert_eq!(g.count(Loc::Discard(P1), id::CURSE), 1);
    }

    /// Three or more with nothing to gain: no Curse either.
    #[test]
    fn nothing_cheaper_to_share() {
        let mut g = played(&[id::DUCHY]);
        g.drain(id::ESTATE, 8);
        g.play(id::BARBARIAN);
        assert_eq!(g.size(Loc::Discard(P1)), 0);
    }

    /// Moat stops it.
    #[test]
    fn moat_stops_it() {
        let mut g = played(&[id::GOLD]);
        g.arrange(P1, &[id::MOAT], &[id::GOLD], &[], &[]);
        g.play(id::BARBARIAN);
        g.step(card(id::MOAT));
        assert_eq!((g.coins(), g.size(Loc::Deck(P1))), (2, 1));
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = played(&[id::ESTATE, id::ESTATE]);
        g.arrange(P0, &[id::THRONE_ROOM, id::BARBARIAN], &[id::COPPER; 3], &[], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::BARBARIAN));
        assert_eq!((g.coins(), g.count(Loc::Discard(P1), id::CURSE)), (4, 2));
        let mut g = played(&[id::ESTATE]);
        g.arrange(P0, &[id::OVERLORD], &[id::COPPER; 3], &[], &[]);
        g.play(id::OVERLORD);
        g.step(card(id::BARBARIAN));
        assert_eq!((g.coins(), g.count(Loc::Discard(P1), id::CURSE)), (2, 1));
    }

    /// In a possessed turn the victim is the possessor.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Barbarian", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::ESTATE; 6], &[], &[]);
        g.arrange(P1, &[id::BARBARIAN], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::BARBARIAN);
        assert_eq!(g.count(Loc::Discard(P0), id::CURSE), 1);
    }

    /// The victim's deck below the trashed card stays unseen.
    #[test]
    fn the_cards_below_are_hidden() {
        let w = worlds(&["Barbarian"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::BARBARIAN], &[id::COPPER; 6], &[], &[]);
            g.arrange(P1, &[x], &[id::ESTATE, y], &[], &[]);
            g.action_phase();
        });
        alike(P0, w, 1, playing(&[id::BARBARIAN]));
    }
}
