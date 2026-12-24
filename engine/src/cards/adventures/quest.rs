//! An Event: discard an Attack, two Curses or six cards for a Gold. Two Curses and six cards may
//! be chosen with fewer, and then all there are go and no Gold comes. The Attack or the Curses
//! paid with are shown (`docs/rules/cards/adventures.md`, Quest).

use crate::card::prelude::*;
use crate::card::Plan;

pub(crate) struct Quest;

impl Behavior for Quest {
    const ID: CardId = id::QUEST;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Quest>, buyer: Player) {
    h.plan().ask(Choose { buyer });
}

modes!(
    pub(crate) enum Price {
        Attack,
        Curses,
        Six,
    }
);

fn curses(s: &State, p: Player) -> u8 {
    s.slot_of(id::CURSE).map_or(0, |c| s.count(Loc::Hand(p), c))
}

fn holds_attack(s: &State, p: Player) -> bool {
    let mut found = false;
    s.each_kind(Loc::Hand(p), &mut |k| found |= s.types_of(k).has(Types::ATTACK));
    found
}

/// A price of which nothing can be discarded is not offered: it would be the same as none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    buyer: Player,
}

impl Decide<Quest> for Choose {
    type Answer = Option<Price>;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Option<Price>) -> bool {
        match a {
            Some(Price::Attack) => holds_attack(s, self.buyer),
            Some(Price::Curses) => curses(s, self.buyer) > 0,
            Some(Price::Six) => s.size(Loc::Hand(self.buyer)) > 0,
            None => true,
        }
    }

    fn resume(self, h: Hook<'_, Quest>, a: Option<Price>) {
        let buyer = self.buyer;
        match a {
            Some(Price::Attack) => h.plan().ask(AnAttack { buyer }),
            Some(Price::Curses) => h.plan().pick(TwoCurses { buyer }),
            Some(Price::Six) => h.plan().pick(SixCards { buyer }),
            None => {}
        }
    }
}

fn reward(p: &mut Plan<'_, Quest>, gold: Option<Slot>, buyer: Player) {
    if let Some(gold) = gold {
        p.gain(buyer, gold, GainTo::Discard);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct AnAttack {
    buyer: Player,
}

impl Decide<Quest> for AnAttack {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.buyer)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::ATTACK)
    }

    fn resume(self, h: Hook<'_, Quest>, card: Slot) {
        let gold = h.state().slot_of(id::GOLD);
        let mut p = h.plan();
        p.discard(self.buyer, card, Loc::Hand(self.buyer));
        reward(&mut p, gold, self.buyer);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TwoCurses {
    buyer: Player,
}

impl Selects<Quest> for TwoCurses {
    fn subject(&self) -> Player {
        self.buyer
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = curses(s, self.buyer).min(2);
        SetSpec { from: Loc::Hand(self.buyer), min: n, max: n }
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.slot_of(id::CURSE) == Some(card)
    }

    fn take(self, h: Hook<'_, Quest>, sel: Selection) -> Spent {
        let gold = h.state().slot_of(id::GOLD);
        let paid = sel.len() == 2;
        let mut p = h.plan();
        let spent = p.discard_selected_shown(sel);
        if paid {
            reward(&mut p, gold, self.buyer);
        }
        spent
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SixCards {
    buyer: Player,
}

impl Selects<Quest> for SixCards {
    fn subject(&self) -> Player {
        self.buyer
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.buyer)).min(6) as u8;
        SetSpec { from: Loc::Hand(self.buyer), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Quest>, sel: Selection) -> Spent {
        let gold = h.state().slot_of(id::GOLD);
        let paid = sel.len() == 6;
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        if paid {
            reward(&mut p, gold, self.buyer);
        }
        spent
    }
}

frames!(Quest => enum Frame {
    ask Choose(Choose),
    ask AnAttack(AnAttack),
    pick TwoCurses(TwoCurses),
    pick SixCards(SixCards),
});
holds!(Choose { buyer });
holds!(AnAttack { buyer });
holds!(TwoCurses { buyer });
holds!(SixCards { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const EVENT: Choice = Choice::Card(id::QUEST);
    const ATTACK: Choice = Choice::Mode(0);
    const CURSES: Choice = Choice::Mode(1);
    const SIX: Choice = Choice::Mode(2);

    /// P0 at its Buy decision with no Treasure played, holding `hand`; it buys the Quest.
    fn bought(hand: &[CardId]) -> Game {
        let kingdom = Kingdom::from_names(&["Militia"], &["Quest"]).expect("a kingdom");
        let mut g = Game::of(kingdom, Rules::default(), 17);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Buy);
        // A second Buy keeps the turn going, so the hand stays to be read.
        g.set_buys(2);
        g.step(EVENT);
        g
    }

    /// Picks `cards` in the order the engine offers them; a pick with one choice is its own.
    fn pick(g: &mut Game, cards: &[CardId]) {
        let mut left = cards.to_vec();
        while g.asks().is_some_and(|a| a.1 == Asker::Card(id::QUEST)) {
            let wanted = g.legal().into_iter().find_map(|c| match c {
                Choice::Card(x) => left.iter().position(|&y| y == x).map(|i| (c, i)),
                _ => None,
            });
            let Some((c, i)) = wanted else { break };
            g.step(c);
            left.remove(i);
        }
    }

    fn gold(g: &Game) -> u8 {
        g.count(Loc::Discard(P0), id::GOLD)
    }

    #[test]
    fn each_price_paid_in_full_gains_a_gold() {
        let mut g = bought(&[id::MILITIA, id::ESTATE]);
        g.step(ATTACK);
        pick(&mut g, &[id::MILITIA]);
        assert_eq!(gold(&g), 1);
        let mut g = bought(&[id::CURSE, id::CURSE, id::ESTATE]);
        g.step(CURSES);
        pick(&mut g, &[id::CURSE, id::CURSE]);
        assert_eq!(gold(&g), 1);
        let mut g = bought(&[id::ESTATE, id::ESTATE, id::ESTATE, id::DUCHY, id::DUCHY, id::DUCHY, id::CURSE]);
        g.step(SIX);
        pick(&mut g, &[id::CURSE, id::ESTATE, id::ESTATE, id::ESTATE, id::DUCHY, id::DUCHY]);
        assert_eq!((gold(&g), g.size(Loc::Hand(P0))), (1, 1));
    }

    /// The Attack price takes the Attack and no other card: with one Attack nothing is asked.
    #[test]
    fn the_attack_price_takes_an_attack_only() {
        let mut g = bought(&[id::ESTATE, id::MILITIA, id::COPPER]);
        g.step(ATTACK);
        assert!(g.asks().is_none_or(|a| a.1 != Asker::Card(id::QUEST)), "{:?}", g.legal());
        assert_eq!((gold(&g), g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::MILITIA)), (1, 2, 0));
    }

    #[test]
    fn a_price_paid_in_part_gains_nothing() {
        let mut g = bought(&[id::CURSE, id::ESTATE]);
        g.step(CURSES);
        pick(&mut g, &[id::CURSE]);
        assert_eq!((gold(&g), g.size(Loc::Hand(P0))), (0, 1));
        let mut g = bought(&[id::ESTATE; 5]);
        g.step(SIX);
        pick(&mut g, &[id::ESTATE; 5]);
        assert_eq!((gold(&g), g.size(Loc::Hand(P0))), (0, 0));
    }

    #[test]
    fn with_nothing_to_discard_it_asks_nothing() {
        let g = bought(&[]);
        assert!(g.asks().is_none_or(|a| a.1 != Asker::Card(id::QUEST)));
    }

    /// The other player sees the number discarded and the pile's top; which six cards they were,
    /// under the top one, is hidden.
    #[test]
    fn the_other_player_does_not_see_the_six_cards() {
        let [a, b] = [(id::DUCHY, id::PROVINCE), (id::PROVINCE, id::DUCHY)].map(|(x, y)| {
            let mut g = bought(&[x, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE, id::CURSE, y]);
            g.step(SIX);
            pick(&mut g, &[id::CURSE, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE, x]);
            g
        });
        assert_eq!(a.top_of_discard(P0), b.top_of_discard(P0), "the public card is the same");
        assert!(a.s.observe(P0) != b.s.observe(P0) && a.s.observe(P1) == b.s.observe(P1));
        assert_eq!(gold(&a), gold(&b));
    }

    /// The price paid for the Gold is shown: both Curses, not the top one alone.
    #[test]
    fn the_price_is_shown_to_the_other_player() {
        let mut g = bought(&[id::CURSE, id::CURSE, id::ESTATE]);
        g.step(CURSES);
        pick(&mut g, &[id::CURSE, id::CURSE]);
        assert_eq!(g.seen(P1, Loc::Discard(P0), id::CURSE), 2);
        let mut g = bought(&[id::MILITIA, id::ESTATE]);
        g.step(ATTACK);
        pick(&mut g, &[id::MILITIA]);
        assert_eq!(g.seen(P1, Loc::Discard(P0), id::MILITIA), 1);
    }

    /// Of the cards kept the other player learns nothing from an Attack or from two Curses.
    #[test]
    fn the_other_player_does_not_see_the_cards_kept() {
        for (mode, paid) in [(ATTACK, vec![id::MILITIA]), (CURSES, vec![id::CURSE; 2])] {
            let [a, b] = [(id::DUCHY, id::PROVINCE), (id::PROVINCE, id::DUCHY)].map(|(x, y)| {
                let kingdom = Kingdom::from_names(&["Militia"], &["Quest"]).expect("a kingdom");
                let mut g = Game::of(kingdom, Rules::default(), 17);
                g.arrange(P0, &[&paid[..], &[x]].concat(), &[y, id::COPPER, id::COPPER], &[], &[]);
                g.action_phase();
                g.until(P0, Phase::Buy);
                g.set_buys(2);
                g.step(EVENT);
                g.step(mode);
                pick(&mut g, &paid);
                g
            });
            assert!(a.s.observe(P0) != b.s.observe(P0) && a.s.observe(P1) == b.s.observe(P1), "{mode:?}");
        }
    }

    #[test]
    fn bought_twice_it_pays_twice() {
        let mut g = bought(&[id::MILITIA, id::CURSE, id::CURSE, id::ESTATE]);
        g.set_buys(3);
        g.step(ATTACK);
        pick(&mut g, &[id::MILITIA]);
        g.step(EVENT);
        g.step(CURSES);
        pick(&mut g, &[id::CURSE, id::CURSE]);
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.size(Loc::Hand(P0))), (2, 1));
    }

    #[test]
    fn with_no_gold_left_it_gains_nothing() {
        let kingdom = Kingdom::from_names(&["Militia"], &["Quest"]).expect("a kingdom");
        let mut g = Game::of(kingdom, Rules::default(), 17);
        g.drain(id::GOLD, g.count(Loc::Supply, id::GOLD));
        g.arrange(P0, &[id::MILITIA], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.set_buys(2);
        g.step(EVENT);
        g.step(ATTACK);
        pick(&mut g, &[id::MILITIA]);
        assert_eq!((gold(&g), g.size(Loc::Hand(P0))), (0, 0));
    }

    /// In a possessed turn the possessed player pays and the possessor gains the Gold.
    #[test]
    fn in_a_possessed_turn() {
        let kingdom = Kingdom::from_names(&["Militia", "Possession"], &["Quest"]).expect("a kingdom");
        let mut g = Game::of(kingdom, Rules::default(), 17);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::MILITIA], &[id::COPPER; 6], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.until(P1, Phase::Buy);
        g.set_buys(2);
        g.step(EVENT);
        g.step(ATTACK);
        pick(&mut g, &[id::MILITIA]);
        let [a, b] = [P0, P1].map(|p| g.count(Loc::Discard(p), id::GOLD));
        assert_eq!((a, b, g.size(Loc::Hand(P1))), (1, 0, 0));
    }
}
