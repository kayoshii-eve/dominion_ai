//! Three coins. A Gold may be shown from the hand; when one is, the other player discards down
//! to two cards and then draws one (`docs/rules/cards/empires.md`, Legionary).

use crate::card::prelude::*;

pub(crate) struct Legionary;

impl Behavior for Legionary {
    const ID: CardId = id::LEGIONARY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Legionary>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.ask(ShowGold { me });
}

/// Optional. The Gold stays in the hand. Reactions to the Attack were decided before this.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ShowGold {
    me: Me,
}

impl Decide<Legionary> for ShowGold {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.id(c) == id::GOLD)
    }

    fn resume(self, h: Hook<'_, Legionary>, a: Option<Slot>) {
        let Some(gold) = a else { return };
        let mut p = h.plan();
        p.reveal(self.me.owner(), gold);
        p.attack_others(self.me, Hit);
    }
}

/// Per victim: the hand is cut back to two cards, then one card is drawn, which a hand of two
/// or fewer does without discarding (assumption, `docs/rules/cards/empires.md`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Legionary> for Hit {
    fn hit(self, h: Hook<'_, Legionary>, _attacker: Me, victim: Player) {
        let excess = h.hand_size(victim).saturating_sub(2).min(u16::from(u8::MAX)) as u8;
        let mut p = h.plan();
        if excess > 0 {
            p.pick(DiscardDown { victim, excess });
        }
        p.draw(victim, 1);
    }
}

/// The victim picks the cards, which go together: the number and the top card are public, the
/// rest hidden (assumption, Q-0009).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardDown {
    victim: Player,
    excess: u8,
}

impl Selects<Legionary> for DiscardDown {
    fn subject(&self) -> Player {
        self.victim
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.victim), min: self.excess, max: self.excess }
    }

    fn take(self, h: Hook<'_, Legionary>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Legionary => enum Frame {
    ask ShowGold(ShowGold),
    then Each(EachOther<Hit>),
    pick Discard(DiscardDown),
});
holds!(ShowGold { me });
holds!(Hit {});
holds!(DiscardDown { victim, excess });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 7] =
        ["Legionary", "Throne Room", "Royal Carriage", "Overlord", "Moat", "Possession", "Village"];
    const LEG: CardId = id::LEGIONARY;
    const ASKS: Asker = Asker::Card(id::LEGIONARY);
    /// Every decision with one answer is still asked.
    const ASKED: Rules = Rules { auto_single: false };

    /// `P0` in the Action phase with `mine`; the other player holds five cards over four Silvers.
    fn ready(mine: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, ASKED, 17);
        g.arrange(P0, mine, &[], &[], &[]);
        g.arrange(P1, theirs, &[id::SILVER; 4], &[], &[]);
        g.action_phase();
        g
    }

    const FIVE: [CardId; 5] = [id::COPPER, id::COPPER, id::ESTATE, id::ESTATE, id::VILLAGE];

    #[test]
    fn a_gold_shown_cuts_the_other_hand_to_two_and_it_draws_one() {
        let mut g = ready(&[LEG, id::GOLD], &FIVE);
        g.play(LEG);
        assert_eq!((g.coins(), g.asks()), (3, Some((P0, ASKS, 0))));
        assert_eq!(g.legal(), [Choice::Stop, card(id::GOLD)]);
        g.step(card(id::GOLD));
        assert_eq!(g.asks(), Some((P1, ASKS, 2)));
        for c in [id::COPPER, id::COPPER, id::ESTATE] {
            g.step(card(c));
        }
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Hand(P1), id::SILVER)), (3, 1));
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.seen(P1, Loc::Hand(P0), id::GOLD)), (1, 1));
    }

    #[test]
    fn nothing_without_a_gold_shown() {
        for mine in [&[LEG, id::GOLD][..], &[LEG, id::COPPER]] {
            let mut g = ready(mine, &FIVE);
            g.play(LEG);
            g.step(Choice::Stop);
            assert_eq!((g.coins(), g.size(Loc::Hand(P1))), (3, 5), "{mine:?}");
        }
    }

    /// A hand of two or fewer discards nothing and draws; with no card to draw it stays.
    #[test]
    fn a_small_hand_draws_and_an_empty_deck_shuffles() {
        for held in [0, 2] {
            let mut g = ready(&[LEG, id::GOLD], &FIVE[..held]);
            g.play(LEG);
            g.step(card(id::GOLD));
            assert_eq!(g.size(Loc::Hand(P1)) as usize, held + 1);
        }
        let mut g = ready(&[LEG, id::GOLD], &[]);
        g.arrange(P1, &[id::ESTATE, id::ESTATE, id::ESTATE], &[], &[], &[]);
        g.play(LEG);
        g.step(card(id::GOLD));
        g.step(card(id::ESTATE));
        assert_eq!(g.size(Loc::Hand(P1)), 3, "the discarded Estate is shuffled and drawn");
        let mut g = ready(&[LEG, id::GOLD], &[]);
        g.arrange(P1, &[], &[], &[], &[]);
        g.play(LEG);
        g.step(card(id::GOLD));
        assert_eq!(g.size(Loc::Hand(P1)), 0);
    }

    #[test]
    fn moat_stops_it() {
        let mut g = ready(&[LEG, id::GOLD], &[id::MOAT, id::COPPER, id::COPPER, id::ESTATE]);
        g.play(LEG);
        g.step(card(id::MOAT));
        while g.asks().is_some_and(|(p, ..)| p == P1) {
            g.step(Choice::Stop);
        }
        g.step(card(id::GOLD));
        assert_eq!(g.size(Loc::Hand(P1)), 4);
    }

    /// Each play asks for the Gold again: down to two and one more, twice.
    #[test]
    fn under_throne_room_royal_carriage_and_overlord() {
        let mut g = ready(&[id::THRONE_ROOM, LEG, id::GOLD], &FIVE);
        g.play(id::THRONE_ROOM);
        g.step(card(LEG));
        g.step(card(id::GOLD));
        for c in [id::COPPER, id::COPPER, id::ESTATE] {
            g.step(card(c));
        }
        g.step(card(id::GOLD));
        let shown = g.legal()[1];
        g.step(shown);
        assert_eq!((g.coins(), g.size(Loc::Hand(P1))), (6, 3));

        let mut g = ready(&[LEG, id::GOLD], &FIVE[..2]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(LEG);
        g.step(card(id::GOLD));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.size(Loc::Hand(P1))), (6, 3));

        let mut g = ready(&[id::OVERLORD, id::GOLD], &FIVE[..2]);
        g.play(id::OVERLORD);
        g.step(card(LEG));
        g.step(card(id::GOLD));
        assert_eq!((g.coins(), g.size(Loc::Hand(P1))), (3, 3));
    }

    /// The possessor shows the Gold and, attacked, picks the discards of their own hand.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::with(&PILES, ASKED, 17);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[LEG, id::GOLD], &[id::SILVER; 6], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(LEG);
        assert_eq!((g.turn().1, g.asks()), (TurnKind::Possessed, Some((P1, ASKS, 0))));
        g.step(card(id::GOLD));
        while g.asks().is_some_and(|(_, by, step)| (by, step) == (ASKS, 2)) {
            let first = g.legal()[0];
            g.step(first);
        }
        assert_eq!(g.size(Loc::Hand(P0)), 3);
    }

    /// With other cards in the hand, the Gold alone is shown: the worlds swap one of them.
    #[test]
    fn only_the_gold_is_shown() {
        let w = worlds(&PILES, id::PROVINCE, id::SILVER, |g, x, y| {
            g.arrange(P0, &[LEG, id::GOLD, x, id::ESTATE], &[y, id::COPPER], &[], &[]);
            g.action_phase();
        });
        let [a, b] = w.map(|mut g| {
            g.play(LEG);
            g.step(card(id::GOLD));
            g
        });
        assert_eq!((a.known(P1, Loc::Hand(P0)), a.seen(P1, Loc::Hand(P0), id::GOLD)), (1, 1));
        assert!(a.s != b.s && a.s.observe(P1) == b.s.observe(P1));
    }

    /// The other player sees the Gold, the number discarded and the top card; the attacker does
    /// not see which card the victim drew.
    #[test]
    fn the_victims_draw_and_the_cards_under_the_top_discard_are_hidden() {
        let [mut a, mut b] = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[LEG, id::GOLD], &[], &[], &[]);
            g.arrange(P1, &[id::ESTATE, id::ESTATE, id::VILLAGE, id::VILLAGE], &[x, y], &[], &[]);
            g.action_phase();
        });
        for g in [&mut a, &mut b] {
            g.play(LEG);
            g.step(card(id::GOLD));
            while g.asks().is_some_and(|(_, by, step)| (by, step) == (ASKS, 2)) {
                let first = g.legal()[0];
                g.step(first);
            }
        }
        assert!(a.s.observe(P0) == b.s.observe(P0), "P0 told the worlds apart");
        assert!(a.s.observe(P1) != b.s.observe(P1), "the victim drew a different card");
    }
}
