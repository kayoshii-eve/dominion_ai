//! One card, two more Actions, one more Buy (Prosperity-2022 p.7).

use crate::card::prelude::*;

pub(crate) struct WorkersVillage;

impl Behavior for WorkersVillage {
    const ID: CardId = id::WORKERS_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, WorkersVillage>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
    p.add_buys(1);
}

frames!(WorkersVillage => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] =
        ["Worker's Village", "Throne Room", "Royal Carriage", "Overlord", "Band of Misfits", "Possession"];

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    fn counts(g: &Game) -> (u8, u8, u16) {
        (g.actions(), g.buys(), g.size(Loc::Hand(P0)))
    }

    /// Prosperity-2022 p.7: one card, two Actions, a Buy; under Throne Room twice.
    #[test]
    fn draws_one_and_gives_two_actions_and_a_buy() {
        let mut g = ready(&[id::WORKERS_VILLAGE], &[id::COPPER], &[]);
        g.play(id::WORKERS_VILLAGE);
        assert_eq!(counts(&g), (2, 2, 1));
        let mut g = ready(&[id::THRONE_ROOM, id::WORKERS_VILLAGE], &[id::COPPER; 2], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::WORKERS_VILLAGE));
        assert_eq!(counts(&g), (4, 3, 2));
    }

    /// An empty deck is shuffled for the card; with nothing to draw the rest still happens.
    #[test]
    fn shuffles_for_the_card_and_goes_on_without_one() {
        let mut g = ready(&[id::WORKERS_VILLAGE], &[], &[id::ESTATE]);
        g.play(id::WORKERS_VILLAGE);
        assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.actions()), (1, 2));
        let mut g = ready(&[id::WORKERS_VILLAGE], &[], &[]);
        g.play(id::WORKERS_VILLAGE);
        assert_eq!(counts(&g), (2, 2, 0));
    }

    /// It costs four, so Band of Misfits and Overlord play it from the Supply, and Royal
    /// Carriage plays it again.
    #[test]
    fn under_command_cards_and_royal_carriage() {
        for command in [id::BAND_OF_MISFITS, id::OVERLORD] {
            let mut g = ready(&[command], &[id::COPPER], &[]);
            g.play(command);
            g.step(card(id::WORKERS_VILLAGE));
            assert_eq!(counts(&g), (2, 2, 1), "{}", command.name());
        }
        let mut g = ready(&[id::WORKERS_VILLAGE], &[id::COPPER; 2], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::WORKERS_VILLAGE);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(counts(&g), (4, 3, 2));
    }

    /// In a possessed turn the possessed player draws and has the Actions.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::WORKERS_VILLAGE], &[id::SILVER; 4], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::WORKERS_VILLAGE);
        assert_eq!((g.actions(), g.buys(), g.count(Loc::Hand(P1), id::SILVER)), (2, 2, 1));
    }
}
