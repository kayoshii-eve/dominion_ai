//! A card and an Action; the other player gains a Curse (Dominion-Alchemy-Rules p.4).

use crate::card::prelude::*;

pub(crate) struct Familiar;

impl Behavior for Familiar {
    const ID: CardId = id::FAMILIAR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Familiar>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Familiar> for Hit {
    fn hit(self, h: Hook<'_, Familiar>, _attacker: Me, victim: Player) {
        if let Some(curse) = h.state().slot_of(id::CURSE) {
            h.plan().gain(victim, curse, GainTo::Discard);
        }
    }
}

frames!(Familiar => enum Frame {
    then Each(EachOther<Hit>),
});
holds!(Hit {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 3] = ["Familiar", "Throne Room", "Moat"];

    fn ready(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &[id::SILVER; 8], &[], &[]);
        g.action_phase();
        g
    }

    fn curses(g: &Game) -> (u8, u8) {
        (g.count(Loc::Discard(P1), id::CURSE), g.count(Loc::Supply, id::CURSE))
    }

    /// A card and an Action for P0; a Curse for P1, to the discard pile, seen by both.
    #[test]
    fn draws_gives_an_action_and_curses() {
        let mut g = ready(&PILES, &[id::FAMILIAR]);
        g.play(id::FAMILIAR);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 1));
        assert_eq!(curses(&g), (1, 9));
        assert_eq!(g.seen(P0, Loc::Discard(P1), id::CURSE), 1);
    }

    /// Q-0013: twice under Throne Room, each play with its own reaction window.
    #[test]
    fn under_throne_room_two_curses() {
        let mut g = ready(&PILES, &[id::THRONE_ROOM, id::FAMILIAR]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::FAMILIAR));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), curses(&g)), (2, 2, (2, 8)));
    }

    /// A revealed Moat keeps the Curse away; the draw and the Action are unchanged.
    #[test]
    fn moat_keeps_the_curse_away() {
        let mut g = ready(&PILES, &[id::FAMILIAR]);
        g.arrange(P1, &[id::MOAT], &[id::COPPER; 8], &[], &[]);
        g.play(id::FAMILIAR);
        g.step(card(id::MOAT));
        assert_eq!((curses(&g), g.size(Loc::Hand(P0)), g.actions()), ((0, 10), 1, 1));
    }

    /// An empty Curse pile gives no Curse; an empty deck and discard pile give no card.
    #[test]
    fn with_no_curse_and_no_card_to_draw() {
        let mut g = Game::new(&PILES);
        g.drain(id::CURSE, 10);
        g.arrange(P0, &[id::FAMILIAR], &[], &[], &[]);
        g.action_phase();
        g.play(id::FAMILIAR);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), curses(&g)), (0, 1, (0, 0)));
    }

    /// The Curse that empties its pile as the third one ends the game at the end of the turn.
    #[test]
    fn the_last_curse_can_be_the_third_empty_pile() {
        let mut g = Game::new(&PILES);
        g.drain(id::CURSE, 9);
        g.drain(id::MOAT, 10);
        g.drain(id::THRONE_ROOM, 10);
        g.arrange(P0, &[id::FAMILIAR], &[id::SILVER; 8], &[], &[]);
        g.action_phase();
        g.play(id::FAMILIAR);
        assert!(g.s.status().over().is_none(), "not before the turn ends");
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert!(g.s.status().over().is_some());
    }

    /// The Potion is part of the cost (p.2): Overlord, Band of Misfits and Inheritance, which
    /// pick cards without one, are offered neither this card nor the other two Actions that
    /// cost a Potion, also with Cheap on their pile.
    #[test]
    fn no_play_in_place_of_a_card_that_costs_a_potion() {
        for pile in ["Familiar", "University", "Transmute"] {
            let c = CardId::by_name(pile).expect("a card");
            for command in [id::OVERLORD, id::BAND_OF_MISFITS] {
                let piles = [pile, command.name()];
                let mut g = Game::traits(&piles, &["Cheap"], &[("Cheap", pile)]);
                g.arrange(P0, &[command], &[id::COPPER; 8], &[], &[]);
                g.action_phase();
                g.play(command);
                assert!(!g.legal().contains(&card(c)), "{pile} under {}", command.name());
            }
            let mut g = Game::traits(&[pile, "Village"], &["Inheritance", "Cheap"], &[("Cheap", pile)]);
            g.ask_everything();
            g.arrange(P0, &[id::GOLD, id::GOLD, id::COPPER], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.step(Choice::Mode(0));
            g.until(P0, Phase::Buy);
            g.step(card(id::INHERITANCE));
            assert_eq!(offered(&g.legal()), [Some("Village")], "{pile} under Inheritance");
        }
    }

    /// With a second Buy, the one Potion pays for one card with a Potion in its cost.
    #[test]
    fn a_purchase_spends_the_potion() {
        let mut g = Game::new(&["Familiar", "Transmute", "Market"]);
        g.ask_everything();
        g.arrange(P0, &[id::MARKET, id::GOLD, id::GOLD, id::POTION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::MARKET);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        assert_eq!(g.potions(), 1);
        assert!(g.legal().contains(&card(id::TRANSMUTE)));
        g.step(card(id::FAMILIAR));
        assert_eq!((g.potions(), g.asks()), (0, Some((P0, Asker::Turn(Phase::Buy), 0))));
        assert!(!g.legal().contains(&card(id::TRANSMUTE)), "the Potion is spent");
    }
}
