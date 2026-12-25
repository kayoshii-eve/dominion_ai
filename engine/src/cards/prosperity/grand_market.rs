//! A card, an Action, a Buy and two coins. Nobody buys it with a Copper in play (Prosperity-2022 p.5).

use crate::card::prelude::*;

pub(crate) struct GrandMarket;

impl Behavior for GrandMarket {
    const ID: CardId = id::GRAND_MARKET;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const MAY_BUY: Option<MayBuyFn> = Some(may_buy);
}

fn play(h: Hook<'_, GrandMarket>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_buys(1);
    p.add_coins(2);
}

fn may_buy(s: &State, buyer: Player) -> bool {
    s.slot_of(id::COPPER).is_none_or(|copper| s.count(Loc::InPlay(buyer), copper) == 0)
}

frames!(GrandMarket => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Grand Market", "Quarry", "Anvil", "Village"];

    /// P0 at its Treasure decision with `hand`, and coins for any card.
    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.add_coins(8);
        g.until(P0, Phase::Treasure);
        g
    }

    #[test]
    fn plain_effect() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::GRAND_MARKET], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::GRAND_MARKET);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.buys(), g.coins()), (1, 1, 2, 2));
    }

    /// Prosperity-2022 p.5: one Copper in play bars the purchase; one left in hand does not, nor does
    /// another Treasure in play.
    #[test]
    fn a_copper_in_play_bars_the_purchase() {
        let mut g = ready(&[id::COPPER, id::COPPER, id::SILVER, id::QUARRY]);
        g.step(card(id::SILVER));
        g.step(card(id::QUARRY));
        let mut barred = g.clone();
        g.until(P0, Phase::Buy);
        assert_eq!(g.count(Loc::Hand(P0), id::COPPER), 2);
        g.step(card(id::GRAND_MARKET));
        assert_eq!(g.count(Loc::Discard(P0), id::GRAND_MARKET), 1);

        barred.step(card(id::COPPER));
        barred.until(P0, Phase::Buy);
        barred.refused(card(id::GRAND_MARKET));
        assert!(barred.legal().contains(&card(id::VILLAGE)), "no other card is barred");
    }

    /// "All Treasures" plays the Coppers and so gives the purchase up.
    #[test]
    fn playing_all_treasures_bars_it() {
        let mut g = ready(&[id::COPPER, id::GOLD]);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g.refused(card(id::GRAND_MARKET));
    }

    /// Only the purchase is barred: Anvil gains one with a Copper in play, once a Quarry has brought
    /// it to four coins.
    #[test]
    fn a_gain_is_not_barred() {
        let mut g = ready(&[id::COPPER, id::QUARRY, id::ANVIL, id::SILVER]);
        for c in [id::COPPER, id::QUARRY, id::ANVIL, id::SILVER, id::GRAND_MARKET] {
            g.step(card(c));
        }
        assert_eq!(g.count(Loc::Discard(P0), id::GRAND_MARKET), 1);
    }

    /// In a possessed turn the Coppers in play are the possessed player's.
    #[test]
    fn a_copper_of_the_possessed_player_bars_the_possessor() {
        for (play, offered) in [(id::SILVER, true), (id::COPPER, false)] {
            let mut g = possessed(&PILES, &[id::COPPER, id::SILVER], &[id::COPPER; 5]);
            g.add_coins(8);
            g.until(P1, Phase::Treasure);
            g.step(card(play));
            g.until(P1, Phase::Buy);
            assert_eq!(g.legal().contains(&card(id::GRAND_MARKET)), offered, "{} in play", play.name());
        }
    }

    /// Each play gives everything again.
    #[test]
    fn each_play_counts() {
        for &host in Host::of(id::GRAND_MARKET) {
            let mut g = hosted(host, id::GRAND_MARKET, &[id::GRAND_MARKET], &[]);
            host.again(&mut g);
            let plays = host.plays();
            let got = (g.size(Loc::Hand(P0)), u16::from(g.buys()), g.coins());
            assert_eq!(got, (1 + plays, 1 + plays, 2 * plays), "{host:?}");
        }
    }
}
