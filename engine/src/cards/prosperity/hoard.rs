//! Two coins; for the rest of the turn its player gains a Gold for each Victory card they bought,
//! when they gain it (Prosperity-2022 p.5).

use crate::card::prelude::*;

pub(crate) struct Hoard;

impl Behavior for Hoard {
    const ID: CardId = id::HOARD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Hoard>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.each_time(me.owner(), When::Gain, VictoryBought);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct VictoryBought;

impl Later<Hoard> for VictoryBought {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.bought && f.moved.is_some_and(|card| s.types_of(card).has(Types::VICTORY))
    }

    fn resume(self, h: Hook<'_, Hoard>, f: Fired) {
        if let Some(gold) = h.state().slot_of(id::GOLD) {
            h.plan().gain(f.player, gold, GainTo::Discard);
        }
    }
}

frames!(Hoard => enum Frame {
    each VictoryBought(VictoryBought),
});
holds!(VictoryBought {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn hoards(n: usize) -> Game {
        let mut g = Game::new(&["Hoard", "Mill", "Village", "Haggler"]);
        g.arrange(P0, &[vec![id::HOARD; n], vec![id::GOLD]].concat(), &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g.set_buys(4);
        g
    }

    fn golds(g: &Game) -> u8 {
        g.count(Loc::Discard(P0), id::GOLD)
    }

    /// Prosperity-2022 p.5: a Gold for each Hoard and each Victory card bought, one with another
    /// type too; none for another card.
    #[test]
    fn each_hoard_brings_a_gold_for_each_victory_card_bought() {
        let mut g = hoards(2);
        assert_eq!(g.coins(), 7);
        g.step(card(id::ESTATE));
        assert_eq!(golds(&g), 2);
        g.step(card(id::SILVER));
        assert_eq!(golds(&g), 2);
        g.step(card(id::ESTATE));
        assert_eq!(golds(&g), 4);
        let mut g = hoards(1);
        g.step(card(id::MILL));
        assert_eq!(golds(&g), 1);
    }

    /// King's Cache plays one Hoard three times: three effects.
    #[test]
    fn each_play_of_a_king_s_cache_counts() {
        let mut g = Game::new(&["Hoard", "King's Cache"]);
        g.arrange(P0, &[id::KINGS_CACHE, id::HOARD], &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(card(id::KINGS_CACHE));
        g.step(card(id::HOARD));
        g.until(P0, Phase::Buy);
        g.set_buys(2);
        assert_eq!(g.coins(), 6);
        g.step(card(id::ESTATE));
        assert_eq!(golds(&g), 3);
    }

    /// A Victory card gained and not bought brings none, and an empty Gold pile gives none.
    #[test]
    fn a_gain_without_a_purchase_and_an_empty_pile_bring_none() {
        let mut g = hoards(1);
        let (card_, to) = (g.slot(id::ESTATE), crate::turn::GainTo::Discard);
        g.run_steps(&[crate::turn::Step::Gain { player: P0, card: card_, to, own: true, bought: false }]);
        assert_eq!((g.count(Loc::Discard(P0), id::ESTATE), golds(&g)), (1, 0));
        g.drain(id::GOLD, g.count(Loc::Supply, id::GOLD) - 1);
        g.step(card(id::ESTATE));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Discard(P0), id::ESTATE), golds(&g)), (3, 1));
    }
}
