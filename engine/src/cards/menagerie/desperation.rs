//! An Event, once a turn: a Curse may be gained; gaining it gives one more Buy and two coins
//! (`docs/rules/cards/menagerie.md`, Desperation). In a possessed turn the player gains nothing,
//! so there is no Buy and no coin (`docs/rules/cards/alchemy.md`, Possession).

use crate::card::prelude::*;

pub(crate) struct Desperation;

impl Behavior for Desperation {
    const ID: CardId = id::DESPERATION;
    const BUY: Option<BuyFn<Self>> = Some(buy);
    const ONCE_PER_TURN: bool = true;
}

/// With the Curse pile empty only Stop is offered.
fn buy(h: Hook<'_, Desperation>, buyer: Player) {
    h.plan().ask(Take { buyer });
}

/// The Curse, or Stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Take {
    buyer: Player,
}

impl Decide<Desperation> for Take {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.id(c) == id::CURSE)
    }

    fn resume(self, h: Hook<'_, Desperation>, a: Option<Slot>) {
        if let Some(curse) = a {
            h.plan().gain(self.buyer, curse, GainTo::Discard).after(Gained);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained;

impl After<Desperation> for Gained {
    fn resume(self, h: Hook<'_, Desperation>, did: Outcome) {
        if did.card.is_some() {
            let mut p = h.plan();
            p.add_buys(1);
            p.add_coins(2);
        }
    }
}

frames!(Desperation => enum Frame {
    ask Take(Take),
    after Gained(Gained),
});
holds!(Take { buyer });
holds!(Gained {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::DESPERATION);
    const ASKS: Asker = Asker::Card(id::DESPERATION);

    fn game() -> Game {
        let mut g = Game::traits(&["Possession"], &["Desperation"], &[]);
        g.ask_everything();
        g
    }

    fn at() -> Game {
        let mut g = game();
        g.buy_phase(P0, &[id::COPPER]);
        g
    }

    #[test]
    fn a_curse_for_a_buy_and_two_coins() {
        let mut g = at();
        g.step(EVENT);
        assert_eq!((g.asks(), g.legal()), (Some((P0, ASKS, 0)), vec![Choice::Stop, card(id::CURSE)]));
        g.step(card(id::CURSE));
        assert_eq!((g.count(Loc::Discard(P0), id::CURSE), g.buys(), g.coins()), (1, 1, 3));
    }

    #[test]
    fn once_in_a_turn_and_again_in_the_next() {
        let mut g = at();
        g.step(EVENT);
        g.step(card(id::CURSE));
        assert!(!g.legal().contains(&EVENT), "bought this turn");
        g.next_turn();
        g.buy_phase(P1, &[id::COPPER]);
        assert!(g.legal().contains(&EVENT), "the other player");
        g.next_turn();
        g.buy_phase(P0, &[id::COPPER]);
        assert!(g.legal().contains(&EVENT), "a new turn");
    }

    #[test]
    fn without_the_curse_the_buy_is_used() {
        let mut g = at();
        g.step(EVENT);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Discard(P0)), g.buys(), g.coins()), (0, 0, 1));

        let mut g = at();
        g.drain(id::CURSE, 10);
        g.step(EVENT);
        assert_eq!(g.legal(), [Choice::Stop]);
        g.step(Choice::Stop);
        assert_eq!((g.asks(), g.buys(), g.coins()), (Some((P0, Asker::Turn(Phase::Buy), 0)), 0, 1));
    }

    #[test]
    fn in_a_possessed_turn_no_buy_and_no_coin() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.buy_phase(P1, &[id::COPPER]);
        g.step(EVENT);
        g.step(card(id::CURSE));
        assert_eq!((g.count(Loc::Discard(P0), id::CURSE), g.buys(), g.coins()), (1, 0, 1));
    }
}
