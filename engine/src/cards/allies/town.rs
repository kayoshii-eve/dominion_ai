//! The player picks one of two: a card and two more Actions, or a Buy and two coins.

use crate::card::prelude::*;

pub(crate) struct Town;

impl Behavior for Town {
    const ID: CardId = id::TOWN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Town>, me: Me) {
    h.plan().ask(Choose { owner: me.owner() });
}

modes!(
    pub(crate) enum TownMode {
        Cards,
        Coins,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Town> for Choose {
    type Answer = TownMode;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Town>, mode: TownMode) {
        let mut p = h.plan();
        match mode {
            TownMode::Cards => {
                p.draw(self.owner, 1);
                p.add_actions(2);
            }
            TownMode::Coins => {
                p.add_buys(1);
                p.add_coins(2);
            }
        }
    }
}

frames!(Town => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const CARDS: Choice = Choice::Mode(0);
    const COINS: Choice = Choice::Mode(1);
    const PILES: [&str; 4] = ["Town", "Throne Room", "Overlord", "Band of Misfits"];

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    /// Nothing happens before the choice; each choice gives its two bonuses.
    #[test]
    fn one_of_two_chosen_first() {
        let mut g = ready(&[id::TOWN], &[id::GOLD, id::COPPER], &[]);
        g.play(id::TOWN);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.buys(), g.coins()), (0, 0, 1, 0));
        g.refused(Choice::Stop);
        g.step(CARDS);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.buys(), g.coins()), (1, 2, 1, 0));

        let mut g = ready(&[id::TOWN], &[id::GOLD], &[]);
        g.play(id::TOWN);
        g.step(COINS);
        assert_eq!((g.size(Loc::Hand(P0)), g.buys(), g.coins()), (0, 2, 2));
    }

    /// An empty deck is shuffled for the card; with no card at all the Actions still come.
    #[test]
    fn with_an_empty_deck() {
        let mut g = ready(&[id::TOWN], &[], &[id::GOLD]);
        g.play(id::TOWN);
        g.step(CARDS);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.actions()), (1, 2));
        let mut g = ready(&[id::TOWN], &[], &[]);
        g.play(id::TOWN);
        g.step(CARDS);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (0, 2));
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::TOWN], &[id::GOLD], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::TOWN));
        g.step(COINS);
        g.step(CARDS);
        assert_eq!((g.buys(), g.coins(), g.actions(), g.size(Loc::Hand(P0))), (2, 2, 2, 1));
        for host in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[host], &[id::GOLD], &[]);
            g.play(host);
            g.step(card(id::TOWN));
            g.step(COINS);
            assert_eq!((g.buys(), g.coins()), (2, 2), "{}", host.name());
        }
    }

    /// The card drawn is its player's alone.
    #[test]
    fn the_card_drawn_is_hidden() {
        alike(P1, drawing(&PILES, id::TOWN, 1), 0, playing(&[id::TOWN]));
    }
}
