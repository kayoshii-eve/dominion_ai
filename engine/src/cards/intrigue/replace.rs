//! A card of the hand is trashed and one costing up to two more is gained. An Action or a
//! Treasure gained goes on top of the deck; a Victory card gained gives the other player a
//! Curse. What a possessor gains instead does neither.

use crate::card::prelude::*;

pub(crate) struct Replace;

impl Behavior for Replace {
    const ID: CardId = id::REPLACE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Replace>, me: Me) {
    h.plan().ask(TrashOne { me });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    me: Me,
}

impl Decide<Replace> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn resume(self, h: Hook<'_, Replace>, card: Slot) {
        let owner = self.me.owner();
        let cap = h.state().cost_of(card).plus(2);
        let mut p = h.plan();
        p.trash(owner, card, Loc::Hand(owner));
        p.ask(GainUpTo { me: self.me, cap });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    me: Me,
    cap: Cost,
}

impl Decide<Replace> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, Replace>, card: Slot) {
        h.plan().gain(self.me.owner(), card, GainTo::Discard).after(Gained { me: self.me });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained {
    me: Me,
}

impl After<Replace> for Gained {
    fn resume(self, h: Hook<'_, Replace>, did: Outcome) {
        let Some(card) = did.card.filter(|_| did.moved > 0) else { return };
        let owner = self.me.owner();
        let types = h.state().types_of(card);
        let mut p = h.plan();
        if did.lies() && (types.has(Types::ACTION) || types.has(Types::TREASURE)) {
            p.discard_to_deck_shown(owner, card, 1);
        }
        if types.has(Types::VICTORY) {
            p.attack_others(self.me, Cursed);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Cursed;

impl Victim<Replace> for Cursed {
    fn hit(self, h: Hook<'_, Replace>, _attacker: Me, victim: Player) {
        if let Some(curse) = h.state().slot_of(id::CURSE) {
            h.plan().gain(victim, curse, GainTo::Discard);
        }
    }
}

frames!(Replace => enum Frame {
    ask TrashOne(TrashOne),
    ask GainUpTo(GainUpTo),
    after Gained(Gained),
    then Each(EachOther<Cursed>),
});
holds!(TrashOne { me });
holds!(GainUpTo { me } cards { cap });
holds!(Gained { me });
holds!(Cursed {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn played(hand: &[CardId], theirs: &[CardId], gain: CardId) -> Game {
        let mut g = Game::new(&["Replace", "Mill", "Moat"]);
        g.ask_everything();
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, theirs, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::REPLACE);
        if g.legal().contains(&card(id::MOAT)) {
            g.step(card(id::MOAT));
        }
        g.step(card(hand[1]));
        g.step(card(gain));
        g
    }

    fn after(g: &Game, c: CardId) -> (u8, u8, u8) {
        (g.count(Loc::Deck(P0), c), g.count(Loc::Discard(P0), c), g.count(Loc::Discard(P1), id::CURSE))
    }

    /// A Silver goes on the deck; a Duchy curses; a Mill does both, unless a Moat is shown.
    #[test]
    fn what_is_gained_decides_the_rest() {
        let g = played(&[id::REPLACE, id::ESTATE], &[], id::SILVER);
        assert_eq!(after(&g, id::SILVER), (1, 0, 0));
        let g = played(&[id::REPLACE, id::SILVER], &[], id::DUCHY);
        assert_eq!(after(&g, id::DUCHY), (0, 1, 1));
        let g = played(&[id::REPLACE, id::ESTATE], &[], id::MILL);
        assert_eq!(after(&g, id::MILL), (1, 0, 1));
        let g = played(&[id::REPLACE, id::ESTATE], &[id::MOAT], id::MILL);
        assert_eq!(after(&g, id::MILL), (1, 0, 0));
    }

    /// In a possessed turn the possessor gains, and neither the deck nor a Curse follows.
    #[test]
    fn in_a_possessed_turn_nothing_follows_the_gain() {
        let mut g = Game::new(&["Replace", "Mill", "Possession"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::REPLACE, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::REPLACE);
        g.step(card(id::ESTATE));
        g.step(card(id::MILL));
        assert_eq!((g.count(Loc::Discard(P0), id::MILL), g.count(Loc::Discard(P0), id::CURSE)), (1, 0));
        assert_eq!(g.count(Loc::Deck(P1), id::MILL), 0);
    }

    /// Up to two coins more, and no Potion the trashed card did not have.
    #[test]
    fn the_cap_is_two_coins_more_and_the_same_potions() {
        let trashed = |c: CardId| {
            let mut g = Game::new(&["Replace", "Mill", "Familiar", "University"]);
            g.ask_everything();
            g.arrange(P0, &[id::REPLACE, c], &[id::COPPER; 6], &[], &[]);
            g.action_phase();
            g.play(id::REPLACE);
            g.step(card(c));
            g
        };
        let g = trashed(id::ESTATE);
        assert!(g.legal().contains(&card(id::MILL)));
        for above in [id::DUCHY, id::UNIVERSITY, id::FAMILIAR] {
            g.refused(card(above));
        }
        let g = trashed(id::UNIVERSITY);
        assert!(g.legal().contains(&card(id::FAMILIAR)) && g.legal().contains(&card(id::SILVER)));
    }

    /// A Watchtower that moved the gained card leaves nothing for Replace to move: an older copy in
    /// the discard pile stays.
    #[test]
    fn a_watchtower_that_moves_the_gained_card_leaves_the_older_copy() {
        for (mode, at) in [(0, Loc::Trash), (1, Loc::Deck(P0))] {
            let mut g = Game::new(&["Replace", "Watchtower"]);
            let hand = [id::REPLACE, id::ESTATE, id::WATCHTOWER];
            g.arrange(P0, &hand, &[id::COPPER; 5], &[], &[id::SILVER]);
            g.action_phase();
            g.play(id::REPLACE);
            g.step(card(id::ESTATE));
            g.step(card(id::SILVER));
            let before = g.count(at, id::SILVER);
            g.step(card(id::WATCHTOWER));
            g.step(Choice::Mode(mode));
            assert_eq!((g.count(at, id::SILVER), g.count(Loc::Discard(P0), id::SILVER)), (before + 1, 1), "{at:?}");
        }
    }

    /// Inn's own trigger can shuffle it into the deck before Replace moves it: then nothing is left
    /// to move. With an older Inn in the discard pile that one counts as the card shuffled (Q-0400).
    #[test]
    fn an_inn_that_shuffled_itself_away_is_not_moved() {
        for (older, shown) in [(0, false), (1, true)] {
            let mut g = Game::new(&["Replace", "Inn"]);
            g.ask_everything();
            let discard = [id::INN; 1];
            g.arrange(P0, &[id::REPLACE, id::SILVER], &[id::COPPER; 5], &[], &discard[..older]);
            g.action_phase();
            g.play(id::REPLACE);
            g.step(card(id::SILVER));
            // The gain, its window, and the Inn picked to go back.
            for _ in 0..3 {
                g.step(card(id::INN));
            }
            g.step(Choice::Stop);
            assert_eq!((g.count(Loc::Deck(P0), id::INN), g.count(Loc::Discard(P0), id::INN)), (1 + older as u8, 0));
            let top = g.s.known_top(P0, 0);
            assert_eq!(top.is_some_and(|k| g.s.id(k) == id::INN), shown, "{older} older");
        }
    }
}
