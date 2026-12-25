//! A look through the discard pile, then an Action or a Treasure played from there, or a Buy and three
//! coins (DomPlunder p.9). The play uses no Action. The look is a step: in a possessed turn the
//! possessor sees the pile it chooses from (Dominion-Alchemy-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct Orb;

impl Behavior for Orb {
    const ID: CardId = id::ORB;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

/// Its hooks play a card.
impl PlaysCards for Orb {}

fn play(h: Hook<'_, Orb>, me: Me) {
    let mut p = h.plan();
    p.look_discard(me.owner());
    p.ask(Choose { owner: me.owner() });
}

modes!(
    pub(crate) enum Use {
        Play,
        Coins,
    }
);

/// Both are offered whatever the pile holds: the play does nothing with no card for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Orb> for Choose {
    type Answer = Use;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Orb>, a: Use) {
        let mut p = h.plan();
        match a {
            Use::Play => p.ask(PlayOne { owner: self.owner }),
            Use::Coins => {
                p.add_buys(1);
                p.add_coins(3);
            }
        }
    }
}

/// Required while the discard pile holds one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayOne {
    owner: Player,
}

impl Decide<Orb> for PlayOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        let types = s.types_of(card);
        types.has(Types::ACTION) || types.has(Types::TREASURE)
    }

    fn resume(self, h: Hook<'_, Orb>, card: Slot) {
        h.plan().play(self.owner, card, Loc::Discard(self.owner), None, 1);
    }
}

frames!(Orb => enum Frame {
    ask Choose(Choose),
    ask PlayOne(PlayOne),
});
holds!(Choose { owner });
holds!(PlayOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn game(discard: &[CardId]) -> Game {
        let mut g = Game::loots(&["Village"], &[]);
        g.arrange(P0, &[id::ORB], &[id::COPPER; 5], &[], discard);
        g.hide_discard(P0);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g
    }

    /// DomPlunder p.9: the pile is seen by its owner, then an Action or a Treasure of it is played, or a
    /// Buy and three coins.
    #[test]
    fn a_card_of_the_discard_pile_or_the_coins() {
        let mut g = game(&[id::VILLAGE, id::GOLD, id::ESTATE]);
        g.play(id::ORB);
        assert_eq!((g.known(P0, Loc::Discard(P0)), g.known(P1, Loc::Discard(P0))), (3, 1));
        let mut coins = g;
        coins.step(Choice::Mode(1));
        assert_eq!((coins.coins(), coins.buys()), (3, 2));
        g.step(Choice::Mode(0));
        assert_eq!(g.legal(), [card(id::GOLD), card(id::VILLAGE)]);
        let mut gold = g;
        gold.play(id::GOLD);
        assert_eq!((gold.coins(), gold.count(Loc::InPlay(P0), id::GOLD)), (3, 1));
        let actions = g.actions();
        g.play(id::VILLAGE);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (actions + 2, 1), "the play uses no Action");
    }

    /// Both are offered with nothing to play; the play is then nothing.
    #[test]
    fn with_nothing_to_play_the_coins_are_there() {
        let mut g = game(&[id::ESTATE]);
        g.play(id::ORB);
        assert_eq!(g.legal(), [Choice::Mode(0), Choice::Mode(1)]);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.buys(), g.count(Loc::Discard(P0), id::ESTATE)), (0, 1, 1));
    }

    /// In a possessed turn the possessor sees the pile it chooses from.
    #[test]
    fn a_possessor_sees_the_pile() {
        let mut g = possessed(&["Jewelled Egg", "Village"], &[id::ORB], &[id::COPPER; 6]);
        g.arrange(P1, &[id::ORB], &[id::COPPER; 6], &[], &[id::VILLAGE, id::GOLD, id::ESTATE]);
        g.hide_discard(P1);
        g.until(P1, Phase::Treasure);
        g.play(id::ORB);
        assert_eq!((g.actor(), g.known(P0, Loc::Discard(P1))), (Some(P0), 3));
        g.step(Choice::Mode(0));
        g.play(id::GOLD);
        assert_eq!((g.coins(), g.count(Loc::InPlay(P1), id::GOLD)), (3, 1));
    }
}
