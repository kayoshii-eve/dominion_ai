//! A Treasure worth three coins whose play also gains its owner a Curse. Not playing it avoids
//! the Curse (Dominion-Nocturne-Rules p.9), so "play all Treasures" leaves it in hand.

use crate::card::prelude::*;

pub(crate) struct CursedGold;

impl Behavior for CursedGold {
    const ID: CardId = id::CURSED_GOLD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, CursedGold>, me: Me) {
    let curse = h.state().slot_of(id::CURSE);
    let mut p = h.plan();
    p.add_coins(3);
    if let Some(curse) = curse {
        p.gain(me.owner(), curse, GainTo::Discard);
    }
}

frames!(CursedGold => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const HAND: [CardId; 5] = [id::CURSED_GOLD, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE];

    /// P0 holds `HAND` at its Treasure decision.
    fn at_treasures(piles: &[&str]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, &HAND, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g
    }

    fn curses(g: &Game, p: Player) -> u8 {
        g.count(Loc::Discard(p), id::CURSE)
    }

    /// Dominion-Nocturne-Rules p.9: three coins and a Curse from the pile. "Play all" leaves the
    /// card in hand, and leaving it unplayed gains nothing.
    #[test]
    fn played_it_gives_three_coins_and_a_curse_and_play_all_never_plays_it() {
        let mut g = at_treasures(&["Pooka"]);
        let pile = g.count(Loc::Supply, id::CURSE);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), curses(&g, P0), g.count(Loc::Hand(P0), id::CURSED_GOLD)), (2, 0, 1));
        assert_eq!(g.legal(), [Choice::Stop, card(id::CURSED_GOLD)], "still offered by name, never by play all");
        g.play(id::CURSED_GOLD);
        assert_eq!((g.coins(), curses(&g, P0), g.count(Loc::Supply, id::CURSE)), (5, 1, pile - 1));
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P0), id::CURSED_GOLD), 1, "an ordinary card of its owner's deck");
    }

    /// With the Curse pile empty it gives the coins and nothing else.
    #[test]
    fn with_no_curse_left_it_gives_the_coins_alone() {
        let mut g = at_treasures(&["Pooka"]);
        g.drain(id::CURSE, 10);
        g.play(id::CURSED_GOLD);
        assert_eq!((g.coins(), curses(&g, P0), g.size(Loc::Discard(P0))), (3, 0, 0));
    }

    /// Dominion-Alchemy-Rules p.5: in a possessed turn the possessor decides to play it, the
    /// coins are the turn's, and the possessor gains the Curse.
    #[test]
    fn under_possession_the_possessor_gains_the_curse() {
        let mut g = Game::new(&["Pooka", "Possession"]);
        let hand = [id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &HAND, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g.until(P1, Phase::Treasure);
        assert_eq!(g.actor(), Some(P0));
        g.play(id::CURSED_GOLD);
        assert_eq!((g.coins(), curses(&g, P0), curses(&g, P1)), (3, 1, 0));
    }

    /// It is outside the Supply: no buy and no gain offers it, whatever the coins.
    #[test]
    fn no_buy_and_no_gain_offers_it() {
        let mut g = Game::new(&["Pooka", "Remodel", "Mine", "Workshop"]);
        for by in [id::REMODEL, id::MINE, id::WORKSHOP] {
            g.arrange(P0, &[by, id::GOLD, id::GOLD, id::GOLD, id::COPPER], &[id::COPPER; 5], &[], &[]);
            g.set_actions(1);
            g.action_phase();
            let mut h = g;
            h.play(by);
            if by != id::WORKSHOP {
                h.step(card(id::GOLD));
            }
            assert!(!h.legal().contains(&card(id::CURSED_GOLD)), "{}", by.name());
            assert!(h.legal().contains(&card(id::SILVER)), "{}", by.name());
        }
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        assert_eq!(g.coins(), 10);
        assert!(g.legal().contains(&card(id::PROVINCE)) && !g.legal().contains(&card(id::CURSED_GOLD)));
    }

    /// The 48 Coppers of the pile are one of three empty piles; the Heirloom, which has none in
    /// the Supply all game, is not.
    #[test]
    fn an_empty_copper_pile_counts_and_the_heirloom_does_not() {
        let mut g = Game::new(&["Pooka"]);
        g.drain(id::CURSE, 10);
        g.drain(id::COPPER, 48);
        assert_eq!((g.count(Loc::Supply, id::COPPER), g.s.empty_supply_piles()), (0, 2));
        g.next_turn();
        assert!(g.s.decision().is_some(), "two empty piles: the game goes on");
        g.drain(id::ESTATE, 8);
        assert_eq!(g.s.empty_supply_piles(), 3);
        g.next_turn();
        assert!(g.s.decision().is_none(), "three empty piles end the game");
    }
}
