//! A Treasure of no coins: one Coffers and one Buy. Gained, at any time, its owner may trash a
//! Copper from their hand (Dominion-Renaissance-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct Ducat;

impl Behavior for Ducat {
    const ID: CardId = id::DUCAT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Ducat>, me: Me) {
    let mut p = h.plan();
    p.add_coffers(me.owner(), 1);
    p.add_buys(1);
}

/// With no Copper in hand nothing is asked.
fn gained(h: Hook<'_, Ducat>, f: Fired) {
    let s = h.state();
    if s.slot_of(id::COPPER).is_some_and(|c| s.count(Loc::Hand(f.player), c) > 0) {
        h.plan().ask(MayTrash { owner: f.player });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct MayTrash {
    owner: Player,
}

impl Decide<Ducat> for MayTrash {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.id(c) == id::COPPER)
    }

    fn resume(self, h: Hook<'_, Ducat>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().trash(self.owner, card, Loc::Hand(self.owner));
        }
    }
}

frames!(Ducat => enum Frame {
    ask MayTrash(MayTrash),
});
holds!(MayTrash { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::state::Tokens;

    const PILES: [&str; 3] = ["Ducat", "Workshop", "Smithy"];

    fn workshop(hand: &[CardId], coffers: u16) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[&[id::WORKSHOP], hand].concat(), &[id::COPPER; 5], &[], &[]);
        g.set_tokens(P0, coffers, 0, 0);
        g.action_phase();
        g.play(id::WORKSHOP);
        g.step(card(id::DUCAT));
        g
    }

    #[test]
    fn ducat_gives_a_coffers_and_a_buy_and_no_coin() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::DUCAT], &[id::COPPER; 5], &[], &[]);
        g.set_tokens(P0, 0, 0, Tokens::MINUS_COIN);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.buys(), g.tokens(P0)), (0, 2, (1, 0, Tokens::MINUS_COIN)));
    }

    #[test]
    fn gained_it_may_trash_a_copper_from_hand() {
        for (answer, trashed) in [(card(id::COPPER), 1), (Choice::Stop, 0)] {
            let mut g = workshop(&[id::COPPER, id::ESTATE], 0);
            assert_eq!(g.asks(), Some((P0, Asker::Card(id::DUCAT), 0)));
            assert_eq!(g.legal(), vec![Choice::Stop, card(id::COPPER)]);
            let before = g.count(Loc::Trash, id::COPPER);
            g.step(answer);
            assert_eq!(g.count(Loc::Trash, id::COPPER) - before, trashed);
        }
    }

    /// With no Copper in hand nothing is asked, also while a Coffers could be spent.
    #[test]
    fn gained_with_no_copper_in_hand_nothing_is_asked() {
        for coffers in [0, 2] {
            let g = workshop(&[id::ESTATE], coffers);
            assert!(g.asks().is_none_or(|a| a.1 != Asker::Card(id::DUCAT)));
        }
    }

    /// A possessed player's gain is the possessor's, and so is the choice of a Copper.
    #[test]
    fn gained_in_a_possessed_turn_the_possessor_trashes_their_own_copper() {
        let mut g = possessed(&PILES, &[id::WORKSHOP, id::COPPER], &[id::COPPER; 6]);
        g.arrange(P0, &[id::COPPER, id::ESTATE], &[], &[], &[]);
        g.play(id::WORKSHOP);
        g.step(card(id::DUCAT));
        assert_eq!((g.asks().map(|a| a.0), g.actor()), (Some(P0), Some(P0)));
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.count(Loc::Hand(P1), id::COPPER)), (0, 1));
    }
}
