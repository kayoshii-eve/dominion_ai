//! Fool's Heirloom: a coin and a Silver (Dominion-Nocturne-Rules p.9).

use crate::card::prelude::*;

pub(crate) struct LuckyCoin;

impl Behavior for LuckyCoin {
    const ID: CardId = id::LUCKY_COIN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, LuckyCoin>, me: Me) {
    let silver = h.state().slot_of(id::SILVER);
    let mut p = h.plan();
    p.add_coins(1);
    if let Some(silver) = silver {
        p.gain(me.owner(), silver, GainTo::Discard);
    }
}

frames!(LuckyCoin => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Takes every card of the pile.
    fn empty(g: &mut Game, c: CardId) {
        let n = g.count(Loc::Supply, c);
        g.drain(c, n);
    }
    const COPPERS: [CardId; 16] = [id::COPPER; 16];

    /// P0 holds `hand` over Coppers, at its Action decision.
    fn with(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    /// Dominion-Nocturne-Rules p.9: a coin and a Silver; with no Silver left, the coin.
    #[test]
    fn a_coin_and_a_silver() {
        for left in [1, 0] {
            let mut g = with(&["Fool"], &[id::LUCKY_COIN]);
            if left == 0 {
                empty(&mut g, id::SILVER);
            }
            g.until(P0, Phase::Treasure);
            g.play(id::LUCKY_COIN);
            assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::SILVER)), (1, left));
        }
    }
}
