//! A Buy, and the other player receives the next Hex. Gained, it brings a Gold
//! (Dominion-Nocturne-Rules p.8).

use crate::card::prelude::*;

pub(crate) struct Skulk;

impl Behavior for Skulk {
    const ID: CardId = id::SKULK;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Skulk>, me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.hex_others(me);
}

fn gained(h: Hook<'_, Skulk>, f: Fired) {
    let Some(gold) = h.state().slot_of(id::GOLD) else { return };
    h.plan().gain(f.player, gold, GainTo::Discard);
}

frames!(Skulk => enum Frame {});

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

    const SKULK: CardId = id::SKULK;

    /// Dominion-Nocturne-Rules p.8: a Buy and the next Hex for the other player.
    #[test]
    fn a_buy_and_a_hex_for_the_other_player() {
        let mut g = with(&["Skulk"], &[SKULK]);
        g.set_hexes(&[id::GREED]);
        g.play(SKULK);
        assert_eq!((g.buys(), g.count(Loc::Deck(P1), id::COPPER) > 0, g.hex_discard().len()), (2, true, 12));
    }

    #[test]
    fn moat_blocks_the_hex_which_is_turned_over_all_the_same() {
        let mut g = Game::new(&["Skulk", "Moat"]);
        g.arrange(P0, &[SKULK], &COPPERS, &[], &[]);
        g.arrange(P1, &[id::MOAT], &COPPERS, &[], &[]);
        g.set_hexes(&[id::GREED]);
        g.action_phase();
        g.play(SKULK);
        g.play(id::MOAT);
        g.close(id::MOAT);
        assert_eq!((g.size(Loc::Deck(P1)), g.hex_discard().len()), (16, 12));
    }

    /// Gained, by a purchase or otherwise, it brings a Gold.
    #[test]
    fn a_gained_skulk_brings_a_gold() {
        let mut g = Game::new(&["Skulk", "Workshop"]);
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        g.play(SKULK);
        assert_eq!(
            (g.count(Loc::Discard(P0), SKULK), g.count(Loc::Discard(P0), id::GOLD)),
            (1, 3),
            "two played and one gained"
        );
        let mut g = with(&["Skulk", "Workshop"], &[id::WORKSHOP]);
        g.play(id::WORKSHOP);
        g.play(SKULK);
        assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
    }

    #[test]
    fn with_no_gold_left_nothing_comes() {
        let mut g = with(&["Skulk", "Workshop"], &[id::WORKSHOP]);
        empty(&mut g, id::GOLD);
        g.play(id::WORKSHOP);
        g.play(SKULK);
        assert_eq!(g.size(Loc::Discard(P0)), 1);
    }

    #[test]
    fn every_play_hexes_again() {
        for &host in Host::of(SKULK) {
            let mut g = hosted(host, SKULK, &[], &[]);
            for _ in 0..30 {
                let legal = g.legal();
                let again = host == Host::Carriage && legal.contains(&card(id::ROYAL_CARRIAGE));
                if !again && matches!(g.asks(), Some((P0, Asker::Turn(_), _))) {
                    break;
                }
                g.step(if again {
                    card(id::ROYAL_CARRIAGE)
                } else if legal.contains(&Choice::Stop) {
                    Choice::Stop
                } else {
                    legal[0]
                });
            }
            assert_eq!(g.buys(), 1 + host.plays() as u8, "{host:?}");
        }
    }

    #[test]
    fn under_possession_the_possessor_is_not_the_one_hexed() {
        let mut g = possessed(&["Skulk"], &[SKULK], &[id::COPPER; 8]);
        g.set_hexes(&[id::POVERTY]);
        g.play(SKULK);
        assert_eq!((g.hex_discard().len(), g.size(Loc::Hand(P0))), (12, 3), "the other player of the possessed turn");
    }
}
