//! One of: a Copper from hand onto the Tavern mat, or one coin for each Copper on the mat
//! (Dominion-Adventures-Rules p.13).

use crate::card::prelude::*;

pub(crate) struct Miser;

impl Behavior for Miser {
    const ID: CardId = id::MISER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Miser>, me: Me) {
    h.plan().ask(Choose { owner: me.owner() });
}

modes!(
    pub(crate) enum Save {
        Put,
        Coins,
    }
);

/// Both are offered whatever the hand and the mat hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Miser> for Choose {
    type Answer = Save;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Miser>, save: Save) {
        let s = h.state();
        let copper = s.slot_of(id::COPPER);
        match save {
            Save::Put => {
                if let Some(copper) = copper.filter(|&c| s.count(Loc::Hand(self.owner), c) > 0) {
                    h.plan().hand_to_tavern(self.owner, copper);
                }
            }
            Save::Coins => {
                let coins = copper.map_or(0, |c| s.count(Loc::Tavern(self.owner), c));
                h.plan().add_coins(coins);
            }
        }
    }
}

frames!(Miser => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 3] = ["Miser", "Throne Room", "Possession"];
    const PUT: Choice = Choice::Mode(0);
    const COINS: Choice = Choice::Mode(1);

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::ESTATE; 4], &[], &[]);
        g.action_phase();
        g
    }

    fn mat(g: &Game, p: Player) -> u8 {
        g.count(Loc::Tavern(p), id::COPPER)
    }

    /// Dominion-Adventures-Rules p.13: a Copper goes onto the mat, in public and still its
    /// owner's card; each one there is a coin.
    #[test]
    fn saves_a_copper_and_pays_a_coin_for_each() {
        let mut g = ready(&[id::MISER, id::COPPER, id::COPPER]);
        let owned = g.s.owned(P0);
        g.play(id::MISER);
        g.step(PUT);
        assert_eq!((mat(&g, P0), g.coins(), g.s.owned(P0)), (1, 0, owned));
        assert_eq!(g.seen(P1, Loc::Tavern(P0), id::COPPER), 1);

        let mut g = ready(&[id::MISER]);
        g.to_mat(P0, id::COPPER);
        g.to_mat(P0, id::COPPER);
        g.play(id::MISER);
        g.step(COINS);
        assert_eq!((mat(&g, P0), g.coins()), (2, 2));
    }

    /// Both can be chosen when they give nothing.
    #[test]
    fn with_no_copper_in_hand_or_on_the_mat() {
        for (choice, want) in [(PUT, (0, 0, 1)), (COINS, (0, 0, 1))] {
            let mut g = ready(&[id::MISER, id::ESTATE]);
            g.play(id::MISER);
            assert_eq!(g.legal(), vec![PUT, COINS]);
            g.step(choice);
            assert_eq!((mat(&g, P0), g.coins(), g.size(Loc::Hand(P0))), want);
        }
    }

    /// Under Throne Room it chooses twice: put, then count the one just put.
    #[test]
    fn under_throne_room() {
        let mut g = ready(&[id::THRONE_ROOM, id::MISER, id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::MISER));
        g.step(PUT);
        g.step(COINS);
        assert_eq!((mat(&g, P0), g.coins()), (1, 1));
    }

    /// In a possessed turn the possessor chooses, and the Copper goes to the possessed player's
    /// mat.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::MISER, id::COPPER], &[id::ESTATE; 2], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::MISER);
        assert_eq!(g.actor(), Some(P0));
        g.step(PUT);
        assert_eq!((mat(&g, P0), mat(&g, P1)), (0, 1));
    }

    /// The rest of the hand stays its owner's to know.
    #[test]
    fn the_other_player_does_not_learn_the_hand() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::MISER, id::COPPER, x], &[y, id::ESTATE, id::ESTATE], &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 0, playing(&[id::MISER]));
    }

    /// A called Royal Carriage chooses again (Dominion-Adventures-Rules p.14); Band of Misfits
    /// plays the one in the pile and an Estate the one under its token (p.17), and either Copper
    /// goes to the player's own mat.
    #[test]
    fn under_royal_carriage_band_of_misfits_and_inheritance() {
        let mut g = Game::with_carriage("Miser", &[id::MISER, id::COPPER], &[]);
        g.play(id::MISER);
        g.step(Choice::Mode(0));
        g.call_carriage();
        g.step(Choice::Mode(1));
        assert_eq!((mat(&g, P0), g.coins()), (1, 1));

        let mut g = Game::new(&["Miser", "Band of Misfits"]);
        g.arrange(P0, &[id::BAND_OF_MISFITS, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::BAND_OF_MISFITS);
        g.step(Choice::Mode(0));
        assert_eq!(mat(&g, P0), 1);

        let mut g = Game::inheriting(id::MISER, &[id::ESTATE, id::COPPER], &[]);
        g.play(id::ESTATE);
        g.step(Choice::Mode(0));
        assert_eq!(mat(&g, P0), 1);
    }
}
