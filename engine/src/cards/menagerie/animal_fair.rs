//! Played: four coins, and one Buy for each empty Supply pile. When it is bought, an Action trashed
//! from the hand can stand for its cost (`docs/rules/cards/menagerie.md`, Animal Fair).

use crate::card::prelude::*;

pub(crate) struct AnimalFair;

impl Behavior for AnimalFair {
    const ID: CardId = id::ANIMAL_FAIR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const PRICE: Option<Price<Self>> = Some(Price { can: |s, p| s.hand_has(p, Types::ACTION), pay });
}

fn play(h: Hook<'_, AnimalFair>, _me: Me) {
    let empty = h.state().empty_supply_piles();
    let mut p = h.plan();
    p.add_coins(4);
    p.add_buys(empty);
}

/// With coins for the cost, how to pay is a choice; without them the trash is the one way.
fn pay(h: Hook<'_, AnimalFair>, buyer: Player) {
    let s = h.state();
    let both = s.slot_of(id::ANIMAL_FAIR).is_some_and(|k| s.affords(s.cost_of(k)));
    let mut p = h.plan();
    if both {
        p.ask(How { buyer });
    } else {
        p.ask(TrashOne { buyer });
    }
}

modes!(
    pub(crate) enum Way {
        Cost,
        Trash,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct How {
    buyer: Player,
}

impl Decide<AnimalFair> for How {
    type Answer = Way;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, AnimalFair>, a: Way) {
        let fair = h.state().slot_of(id::ANIMAL_FAIR);
        let mut p = h.plan();
        match (a, fair) {
            (Way::Cost, Some(fair)) => {
                p.pay_cost(fair);
            }
            _ => p.ask(TrashOne { buyer: self.buyer }),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    buyer: Player,
}

impl Decide<AnimalFair> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.buyer)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::ACTION)
    }

    fn resume(self, h: Hook<'_, AnimalFair>, card: Slot) {
        h.plan().trash(self.buyer, card, Loc::Hand(self.buyer));
    }
}

frames!(AnimalFair => enum Frame {
    ask How(How),
    ask TrashOne(TrashOne),
});
holds!(How { buyer });
holds!(TrashOne { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const FAIR: Choice = Choice::Card(id::ANIMAL_FAIR);
    const COST: Choice = Choice::Mode(0);
    const TRASH: Choice = Choice::Mode(1);
    const HOW: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::ANIMAL_FAIR), 0));
    const WHICH: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::ANIMAL_FAIR), 1));
    const BUY: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Buy), 0));

    /// P0's Buy decision with `coins`, `hand` and two Buys.
    fn ready(piles: &[&str], landscapes: &[&str], hand: &[CardId], coins: u16) -> Game {
        let mut g = Game::traits(&[&["Animal Fair"], piles].concat(), landscapes, &[]);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.add_coins(coins);
        g.set_buys(2);
        g.ask_everything();
        g
    }

    fn gained(g: &Game) -> u8 {
        g.count(Loc::Discard(P0), id::ANIMAL_FAIR)
    }

    /// The empty Supply piles are counted as it is played; the Horse pile is none of them.
    #[test]
    fn played_it_gives_four_coins_and_a_buy_for_each_empty_pile() {
        for empty in [0, 1, 2] {
            let mut g = Game::new(&["Animal Fair", "Supplies"]);
            g.arrange(P0, &[id::ANIMAL_FAIR, id::ANIMAL_FAIR], &[id::COPPER; 5], &[], &[]);
            g.set_actions(2);
            g.action_phase();
            for c in [id::CURSE, id::DUCHY].into_iter().take(empty) {
                g.drain(c, g.count(Loc::Supply, c));
            }
            g.play(id::ANIMAL_FAIR);
            assert_eq!((g.coins(), usize::from(g.buys())), (4, 1 + empty));
            if empty == 1 {
                g.drain(id::DUCHY, g.count(Loc::Supply, id::DUCHY));
                assert_eq!(g.buys(), 2, "a pile that runs out later gives none");
            }
        }
        for &host in Host::of(id::ANIMAL_FAIR) {
            let mut g = hosted(host, id::ANIMAL_FAIR, &[], &[]);
            host.again(&mut g);
            assert_eq!(g.coins(), 4 * host.plays(), "{host:?}");
        }
    }

    /// Asked only when both ways are open: the coins and an Action in hand.
    #[test]
    fn how_to_pay_is_asked_when_both_ways_are_open() {
        let mut g = ready(&["Village"], &[], &[id::VILLAGE, id::ESTATE], 8);
        g.step(FAIR);
        assert_eq!((g.asks(), g.legal()), (HOW, vec![COST, TRASH]));
        let mut coins = g;
        coins.step(COST);
        assert_eq!((coins.asks(), coins.coins(), coins.buys(), gained(&coins)), (BUY, 1, 1, 1));
        assert_eq!(coins.count(Loc::Hand(P0), id::VILLAGE), 1);
        g.step(TRASH);
        assert_eq!((g.asks(), offered(&g.legal())), (WHICH, vec![Some("Village")]));
        g.step(card(id::VILLAGE));
        assert_eq!((g.asks(), g.coins(), g.buys(), gained(&g)), (BUY, 8, 1, 1));
        assert_eq!((g.count(Loc::Trash, id::VILLAGE), g.count(Loc::Hand(P0), id::VILLAGE)), (1, 0));

        let mut g = ready(&["Village"], &[], &[id::ESTATE], 7);
        g.step(FAIR);
        assert_eq!((g.asks(), g.coins(), gained(&g)), (BUY, 0, 1));
        let mut g = ready(&["Village"], &[], &[id::VILLAGE, id::ESTATE], 6);
        g.step(FAIR);
        assert_eq!(g.asks(), WHICH);
        g.step(card(id::VILLAGE));
        assert_eq!((g.asks(), g.coins(), g.buys(), gained(&g)), (BUY, 6, 1, 1));
    }

    /// Offered without the coins while an Action is in the hand, a Buy is left, there is no Debt, and
    /// nothing keeps Actions from being bought. It is a purchase: no Treasure after it.
    #[test]
    fn it_is_offered_as_any_purchase_is() {
        let g = ready(&["Village"], &[], &[id::VILLAGE], 0);
        assert!(g.legal().contains(&FAIR));
        let no = |g: &Game| assert!(!g.legal().contains(&FAIR));
        no(&ready(&["Village"], &[], &[id::ESTATE], 6));
        let mut debt = g;
        debt.set_debt(P0, 1);
        no(&debt);
        let mut spent = g;
        spent.set_buys(0);
        no(&spent);
        let mut deluded = g;
        deluded.no_action_buys();
        no(&deluded);
        let mut gone = g;
        gone.drain(id::ANIMAL_FAIR, gone.count(Loc::Supply, id::ANIMAL_FAIR));
        no(&gone);

        let mut g = Game::new(&["Animal Fair", "Village"]);
        g.arrange(P0, &[id::VILLAGE, id::COPPER], &[id::COPPER; 6], &[], &[]);
        g.set_buys(2);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.step(FAIR);
        assert_eq!((g.asks(), gained(&g), g.count(Loc::Hand(P0), id::COPPER)), (BUY, 1, 1));
    }

    /// What the trash sets off comes before the gain. The last copy gone by then, nothing is gained,
    /// and the Action and the Buy are spent.
    #[test]
    fn the_trash_is_over_before_the_gain() {
        let mut g = ready(&["Market Square"], &["Tomb"], &[id::MARKET_SQUARE, id::MARKET_SQUARE], 0);
        g.step(FAIR);
        g.step(card(id::MARKET_SQUARE));
        assert_eq!((g.asks(), gained(&g)), (Some((P0, Asker::Turn(Phase::Buy), 1)), 0));
        for c in [id::TOMB, id::MARKET_SQUARE] {
            g.step(card(c));
        }
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), gained(&g), g.vp_tokens()), (1, 1, [1, 0]));

        let mut g = ready(&["Market Square"], &[], &[id::MARKET_SQUARE, id::MARKET_SQUARE], 0);
        g.step(FAIR);
        g.step(card(id::MARKET_SQUARE));
        g.drain(id::ANIMAL_FAIR, g.count(Loc::Supply, id::ANIMAL_FAIR));
        g.step(Choice::Stop);
        assert_eq!((g.asks(), g.buys(), gained(&g)), (BUY, 1, 0));
    }

    /// The Fortress that pays comes back to the hand, and can pay for the next one.
    #[test]
    fn a_fortress_pays_and_comes_back() {
        let mut g = ready(&["Fortress"], &[], &[id::FORTRESS], 0);
        for n in [1, 2] {
            g.step(FAIR);
            for _ in 0..2 {
                g.step(card(id::FORTRESS));
            }
            assert_eq!(g.asks(), BUY);
            assert_eq!((gained(&g), g.count(Loc::Hand(P0), id::FORTRESS)), (n, 1));
        }
    }

    /// A Villa that comes of the trash ends the Buy phase; the card bought is still gained, after it.
    #[test]
    fn a_villa_gained_at_the_trash_leaves_the_purchase_to_end() {
        let mut g = ready(&["Catacombs", "Villa"], &[], &[id::CATACOMBS], 0);
        g.step(FAIR);
        g.step(card(id::CATACOMBS));
        g.step(card(id::CATACOMBS));
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::CATACOMBS), 1)));
        for _ in 0..2 {
            g.step(card(id::VILLA));
        }
        assert_eq!((g.asks(), gained(&g)), (Some((P0, Asker::Turn(Phase::Action), 0)), 1));
        assert_eq!(g.count(Loc::Hand(P0), id::VILLA), 1);
    }

    /// An Estate is an Action for the player who set a card under its token.
    #[test]
    fn an_inherited_estate_pays() {
        let mut g = Game::traits(&["Animal Fair", "Village"], &["Inheritance"], &[]);
        g.arrange(P0, &[id::ESTATE], &[id::COPPER; 6], &[], &[]);
        g.set_heir(P0, id::VILLAGE);
        g.action_phase();
        g.until(P0, Phase::Buy);
        let trash = g.count(Loc::Trash, id::ESTATE);
        g.step(FAIR);
        assert_eq!((gained(&g), g.count(Loc::Trash, id::ESTATE)), (1, trash + 1));
    }

    /// In a possessed turn the possessor decides, the possessed player's Action is set aside, and the
    /// possessor has the card.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains_it() {
        let mut g = possessed(&["Animal Fair", "Village"], &[id::VILLAGE, id::VILLAGE], &[id::COPPER; 5]);
        g.until(P1, Phase::Buy);
        g.set_buys(2);
        g.step(FAIR);
        assert_eq!((g.count(Loc::PossessedTrash(P1), id::VILLAGE), gained(&g)), (1, 1));
        assert_eq!(g.count(Loc::Discard(P1), id::ANIMAL_FAIR), 0);
    }
}
