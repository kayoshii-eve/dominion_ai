//! Three cards and a Buy; the other player draws one card and then discards down to three
//! (Hinterlands-2022 p.5). The draw is not optional, and a Moat stops both.

use crate::card::prelude::*;

pub(crate) struct Margrave;

impl Behavior for Margrave {
    const ID: CardId = id::MARGRAVE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Margrave>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.add_buys(1);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Margrave> for Hit {
    fn hit(self, h: Hook<'_, Margrave>, _attacker: Me, victim: Player) {
        let mut p = h.plan();
        p.draw(victim, 1);
        p.then(Cut { victim });
    }
}

/// The hand after the draw decides how many go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Cut {
    victim: Player,
}

impl Then<Margrave> for Cut {
    fn resume(self, h: Hook<'_, Margrave>) {
        let n = h.hand_size(self.victim);
        if n > 3 {
            let excess = (n - 3).min(u8::MAX as u16) as u8;
            h.plan().pick(DiscardDown { victim: self.victim, excess });
        }
    }
}

/// The cards go together: the number and the top card are public (Q-0009).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardDown {
    victim: Player,
    excess: u8,
}

impl Selects<Margrave> for DiscardDown {
    fn subject(&self) -> Player {
        self.victim
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.victim), min: self.excess, max: self.excess }
    }

    fn take(self, h: Hook<'_, Margrave>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Margrave => enum Frame {
    then Each(EachOther<Hit>),
    then Cut(Cut),
    pick Discard(DiscardDown),
});
holds!(Hit {});
holds!(Cut { victim });
holds!(DiscardDown { victim, excess });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 7] =
        ["Margrave", "Throne Room", "Village", "Overlord", "Royal Carriage", "Moat", "Band of Misfits"];
    const DECK: [CardId; 14] = [id::COPPER; 14];

    fn ready(hand: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.arrange(P1, theirs, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    /// Declines what is offered and discards Copper until no discard is asked.
    fn settle(g: &mut Game) {
        while g.asks().is_some_and(|(p, a, _)| p == P1 && a == Asker::Card(id::MARGRAVE)) {
            g.step(card(id::COPPER));
        }
    }

    fn sizes(g: &Game) -> (u16, u16) {
        (g.size(Loc::Hand(P0)), g.size(Loc::Hand(P1)))
    }

    #[test]
    fn draws_three_and_cuts_the_other_hand_after_a_draw() {
        let mut g = ready(&[id::MARGRAVE], &[id::COPPER; 5]);
        g.play(id::MARGRAVE);
        assert_eq!((sizes(&g), g.buys()), ((3, 6), 2));
        settle(&mut g);
        assert_eq!((sizes(&g), g.size(Loc::Discard(P1))), ((3, 3), 3));

        let mut g = ready(&[id::MARGRAVE], &[id::COPPER; 2]);
        g.play(id::MARGRAVE);
        assert_eq!((sizes(&g), g.size(Loc::Discard(P1))), ((3, 3), 0));
    }

    /// The other player's draw takes the discard pile when the deck is empty.
    #[test]
    fn with_the_other_deck_empty() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::MARGRAVE], &[], &[], &[]);
        g.arrange(P1, &[id::COPPER], &[], &[], &[id::GOLD]);
        g.action_phase();
        g.play(id::MARGRAVE);
        assert_eq!((sizes(&g), g.count(Loc::Hand(P1), id::GOLD)), ((0, 2), 1));
    }

    #[test]
    fn a_moat_stops_the_draw_and_the_discard() {
        let mut g = ready(&[id::MARGRAVE], &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER]);
        g.play(id::MARGRAVE);
        g.step(card(id::MOAT));
        if g.asks().is_some_and(|(p, _, _)| p == P1) {
            g.step(Choice::Stop);
        }
        assert_eq!((sizes(&g), g.size(Loc::Discard(P1))), ((3, 5), 0));
    }

    /// Each of two plays draws a card for the other player, who is cut back both times.
    #[test]
    fn under_throne_room_royal_carriage_and_overlord() {
        let mut g = ready(&[id::THRONE_ROOM, id::MARGRAVE], &[id::COPPER; 5]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::MARGRAVE));
        settle(&mut g);
        settle(&mut g);
        assert_eq!((sizes(&g), g.size(Loc::Discard(P1)), g.buys()), ((6, 3), 4, 3));

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::MARGRAVE], &DECK, &[], &[]);
        g.arrange(P1, &[id::COPPER; 5], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::MARGRAVE);
        settle(&mut g);
        g.step(card(id::ROYAL_CARRIAGE));
        settle(&mut g);
        assert_eq!((sizes(&g), g.buys()), ((6, 3), 3));

        let mut g = ready(&[id::OVERLORD], &[id::COPPER; 5]);
        g.play(id::OVERLORD);
        g.step(card(id::MARGRAVE));
        settle(&mut g);
        assert_eq!((sizes(&g), g.buys()), ((3, 3), 2));
    }

    /// Cheap puts it within Band of Misfits' 4 coins and Inheritance's.
    #[test]
    fn with_cheap_under_band_of_misfits_and_an_estate() {
        let mut g = Game::traits(&PILES, &["Inheritance", "Cheap"], &[("Cheap", "Margrave")]);
        g.ask_everything();
        let k = g.slot(id::MARGRAVE);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::BAND_OF_MISFITS, id::ESTATE], &DECK, &[], &[]);
        g.arrange(P1, &[id::COPPER; 5], &DECK, &[], &[]);
        g.action_phase();
        g.set_actions(2);
        g.play(id::ESTATE);
        settle(&mut g);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::MARGRAVE));
        settle(&mut g);
        assert_eq!((sizes(&g), g.buys()), ((6, 3), 3));
    }

    /// The possessed player's Margrave attacks the possessor.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Margrave", "Possession"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::MARGRAVE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        let held = g.size(Loc::Hand(P0));
        g.play(id::MARGRAVE);
        assert_eq!(g.size(Loc::Hand(P0)), held + 1);
        while g.asks().is_some_and(|(_, a, _)| a == Asker::Card(id::MARGRAVE)) {
            let c = g.legal()[0];
            g.step(c);
        }
        assert_eq!(g.size(Loc::Hand(P0)), 3);
    }

    #[test]
    fn the_cards_drawn_are_hidden() {
        alike(P1, drawing(&PILES, id::MARGRAVE, 3), 1, playing(&[id::MARGRAVE, id::COPPER]));
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![x];
            top.extend([id::COPPER; 10]);
            top.push(y);
            g.arrange(P0, &[id::MARGRAVE], &DECK, &[], &[]);
            g.arrange(P1, &[id::COPPER; 5], &top, &[], &[]);
            g.action_phase();
        });
        alike(P0, w, 1, playing(&[id::MARGRAVE, id::COPPER]));
    }
}
