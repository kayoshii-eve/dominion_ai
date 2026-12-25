//! A card, an Action and a coin. In a Buy phase each copy, wherever it is, costs two coins less for each
//! Action the turn's player has in play, never below 0 (Prosperity-2022 p.6).

use crate::card::prelude::*;

pub(crate) struct Peddler;

impl Behavior for Peddler {
    const ID: CardId = id::PEDDLER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COST: Option<CostFn> = Some(cost);
}

fn play(h: Hook<'_, Peddler>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coins(1);
}

fn cost(s: &State, printed: Cost) -> Cost {
    if !s.in_buy_phase() {
        return printed;
    }
    let actions = s.count_of(Loc::InPlay(s.turn_player()), Types::ACTION);
    Cost { coins: printed.coins.saturating_sub(actions.saturating_mul(2)), ..printed }
}

frames!(Peddler => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 9] =
        ["Peddler", "Village", "Throne Room", "Highway", "Quarry", "Anvil", "Workshop", "Caravan", "Salvager"];

    fn cost(g: &Game) -> u8 {
        g.s.cost_of(g.slot(id::PEDDLER)).coins
    }

    /// P0 at its Action decision with `hand`, and the Actions of `in_play` in play.
    fn ready(piles: &[&str], hand: &[CardId], in_play: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        for &c in in_play {
            g.to_play(P0, c);
        }
        g
    }

    #[test]
    fn plain_effect() {
        let mut g = ready(&PILES, &[id::PEDDLER], &[]);
        g.play(id::PEDDLER);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.coins()), (1, 1, 1));
    }

    /// Prosperity-2022 p.6: eight outside the Buy phase, two less in it for each Action in play, from
    /// the first Treasure decision to the last purchase, and never below 0.
    #[test]
    fn it_costs_less_in_the_buy_phase_alone() {
        let night = [&PILES[..], &["Crypt"]].concat();
        for (n, want) in [(0, 8), (1, 6), (3, 2), (4, 0), (5, 0)] {
            let mut g = ready(&night, &[id::VILLAGE, id::SILVER, id::CRYPT], &vec![id::VILLAGE; n]);
            g.set_buys(2);
            assert_eq!(cost(&g), 8, "the Action phase");
            g.until(P0, Phase::Treasure);
            assert_eq!(cost(&g), want, "the Treasures, {n} Actions in play");
            g.step(card(id::SILVER));
            assert_eq!(cost(&g), want, "a Treasure in play does not count");
            g.until(P0, Phase::Buy);
            assert_eq!(cost(&g), want, "the purchases");
            if want <= 2 {
                g.step(card(id::PEDDLER));
                assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::PEDDLER)), (2 - u16::from(want), 1));
            } else {
                g.refused(card(id::PEDDLER));
            }
            g.until(P0, Phase::Night);
            assert_eq!(cost(&g), 8, "the Night phase");
        }
    }

    /// Cards in play, not plays: a Throne Room and the Village it plays twice are two.
    #[test]
    fn a_card_played_twice_counts_once() {
        let mut g = ready(&PILES, &[id::THRONE_ROOM, id::VILLAGE], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::VILLAGE));
        g.until(P0, Phase::Treasure);
        assert_eq!(cost(&g), 4);
    }

    /// Its own rule first, then the reductions: a Highway in play counts as a card and takes a coin
    /// off, a Quarry two coins more.
    #[test]
    fn the_reductions_come_after_its_own_rule() {
        let mut g = ready(&PILES, &[id::HIGHWAY, id::VILLAGE, id::QUARRY], &[]);
        g.play(id::HIGHWAY);
        assert_eq!(cost(&g), 7);
        g.until(P0, Phase::Treasure);
        assert_eq!(cost(&g), 5);
        g.step(card(id::QUARRY));
        assert_eq!(cost(&g), 3);
    }

    /// A Duration card of an earlier turn counts in its player's Buy phase, and in the other player's
    /// only the cards of that player do.
    #[test]
    fn it_counts_the_cards_of_the_turn_s_player() {
        let mut g = ready(&PILES, &[id::CARAVAN], &[]);
        g.play(id::CARAVAN);
        g.next_turn();
        g.until(P1, Phase::Treasure);
        assert_eq!((g.count(Loc::InPlay(P0), id::CARAVAN), cost(&g)), (1, 8), "the other player's Buy phase");
        g.next_turn();
        g.until(P0, Phase::Treasure);
        assert_eq!((g.count(Loc::InPlay(P0), id::CARAVAN), cost(&g)), (1, 6));
    }

    /// An Estate in play under Inheritance is an Action of its owner's turn.
    #[test]
    fn an_inherited_estate_in_play_counts() {
        let mut g = Game::new(&PILES);
        g.set_heir(P0, id::VILLAGE);
        g.arrange(P0, &[id::ESTATE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        g.until(P0, Phase::Treasure);
        assert_eq!((g.count(Loc::InPlay(P0), id::ESTATE), cost(&g)), (1, 6));
    }

    /// A card played where it lies in the Supply is not in play: the Overlord that plays it is.
    #[test]
    fn a_card_played_in_the_supply_does_not_count() {
        let mut g = ready(&["Peddler", "Overlord", "Village", "Smithy"], &[id::OVERLORD], &[]);
        g.play(id::OVERLORD);
        g.step(card(id::VILLAGE));
        g.until(P0, Phase::Treasure);
        assert_eq!(cost(&g), 6);
    }

    /// A limit reads the cost when it asks: Workshop in the Action phase offers no Peddler, Anvil in
    /// the Buy phase does with the same two Actions in play.
    #[test]
    fn a_gain_reads_the_cost_of_its_moment() {
        let mut g = ready(&PILES, &[id::WORKSHOP, id::ANVIL, id::COPPER], &[id::VILLAGE]);
        g.play(id::WORKSHOP);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::WORKSHOP)));
        assert!(!g.legal().contains(&card(id::PEDDLER)));
        g.step(card(id::VILLAGE));
        g.until(P0, Phase::Treasure);
        g.step(card(id::ANVIL));
        g.step(card(id::COPPER));
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::ANVIL)));
        g.step(card(id::PEDDLER));
        assert_eq!(g.count(Loc::Discard(P0), id::PEDDLER), 1);
    }

    /// Trashed in the Action phase it is worth eight, whatever is in play.
    #[test]
    fn a_trashed_peddler_is_worth_the_cost_of_the_phase() {
        let mut g = ready(&PILES, &[id::SALVAGER, id::PEDDLER, id::ESTATE], &[id::VILLAGE; 3]);
        g.play(id::SALVAGER);
        g.step(card(id::PEDDLER));
        assert_eq!(g.coins(), 8);
    }

    /// In a possessed turn the cards of the possessed player count.
    #[test]
    fn it_counts_the_possessed_player_s_cards() {
        let mut g = possessed(&["Peddler", "Village"], &[id::VILLAGE, id::ESTATE], &[id::COPPER; 5]);
        g.play(id::VILLAGE);
        g.until(P1, Phase::Treasure);
        assert_eq!(cost(&g), 6);
    }

    /// Each play draws, gives the Action and the coin.
    #[test]
    fn each_play_counts() {
        for &host in Host::of(id::PEDDLER) {
            let mut g = hosted(host, id::PEDDLER, &[id::PEDDLER], &[]);
            host.again(&mut g);
            assert_eq!((g.size(Loc::Hand(P0)), g.coins()), (1 + host.plays(), host.plays()), "{host:?}");
        }
    }
}
