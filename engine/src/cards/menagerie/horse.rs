//! Two cards and an Action, and the card goes back to the Horse pile (Dominion-Menagerie-Rules
//! p.4, p.9). It goes back once: a later play of it, or a play after it left play, still draws
//! and gives the Action. The pile holds 30 cards beside the Supply, so no effect that takes a
//! card from the Supply reaches it and it never counts as an empty pile. It is in the game
//! exactly when a card of the game declares `BRINGS`.

use crate::card::prelude::*;

pub(crate) struct Horse;

/// The `COMPANIONS` of every card that gains a Horse.
pub(crate) const BRINGS: &[Companion] = &[Companion::Pile(id::HORSE)];

/// The pile's slot, for a card that declares `BRINGS`. A gain from the emptied pile does nothing.
pub(crate) fn pile(s: &State) -> Slot {
    s.slot_of(id::HORSE).expect("a card that gains a Horse declares BRINGS")
}

impl Behavior for Horse {
    const ID: CardId = id::HORSE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Horse>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.add_actions(1);
    p.to_pile(me);
}

frames!(Horse => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const PILES: [&str; 6] = ["Supplies", "Throne Room", "Royal Carriage", "Possession", "Workshop", "Salvager"];
    const DECK: [CardId; 6] = [id::COPPER; 6];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    /// Where the Horse is: the pile, P0's in play.
    fn horses(g: &Game) -> (u8, u8) {
        (g.count(Loc::Supply, id::HORSE), g.count(Loc::InPlay(P0), id::HORSE))
    }

    /// Dominion-Menagerie-Rules p.4: two cards, an Action, and back to the pile.
    #[test]
    fn plain() {
        let mut g = ready(&[id::HORSE]);
        assert_eq!(horses(&g), (29, 0));
        g.play(id::HORSE);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), horses(&g)), (2, 1, (30, 0)));
    }

    /// Menagerie p.4, p.9: Throne Room gets both draws and Actions; the card goes back once.
    #[test]
    fn under_throne_room() {
        let mut g = ready(&[id::THRONE_ROOM, id::HORSE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::HORSE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), horses(&g)), (4, 2, (30, 0)));
        assert_eq!(g.count(Loc::InPlay(P0), id::THRONE_ROOM), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::THRONE_ROOM), 0);
    }

    /// A Horse that left play cannot be replayed: Royal Carriage is not offered.
    #[test]
    fn royal_carriage_cannot_be_called_on_a_returned_horse() {
        let mut g = ready(&[id::HORSE]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::HORSE);
        assert!(!g.legal().contains(&card(id::ROYAL_CARRIAGE)), "{:?}", g.legal());
        assert_eq!((g.count(Loc::Tavern(P0), id::ROYAL_CARRIAGE), horses(&g)), (1, (30, 0)));
    }

    /// Menagerie p.14: a Horse used by Way of the Mouse keeps its own instructions unfollowed and
    /// stays in play; Royal Carriage can then replay it, and it goes back.
    #[test]
    fn a_horse_that_used_the_way_stays_until_its_instructions_are_followed() {
        let mut g = Game::mouse(&PILES, "Village", Rules::default(), 17);
        g.arrange(P0, &[id::THRONE_ROOM, id::HORSE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(Choice::Stop);
        g.step(card(id::HORSE));
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((horses(&g), g.actions()), ((29, 1), 2));
        g.step(Choice::Stop);
        assert_eq!((horses(&g), g.actions(), g.size(Loc::Hand(P0))), ((30, 0), 3, 3));

        let mut g = Game::mouse(&PILES, "Village", Rules::default(), 17);
        g.arrange(P0, &[id::HORSE], &DECK, &[], &[]);
        g.action_phase();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::HORSE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(Choice::Stop);
        assert_eq!((horses(&g), g.actions(), g.size(Loc::Hand(P0))), ((30, 0), 3, 3));
    }

    /// Menagerie p.4: the second play of a Horse that went back moves nothing, though another
    /// Horse is in play.
    #[test]
    fn a_second_play_returns_no_other_horse_in_play() {
        let mut g = Game::mouse(&PILES, "Village", Rules::default(), 17);
        g.arrange(P0, &[id::HORSE, id::THRONE_ROOM, id::HORSE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::HORSE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        g.play(id::THRONE_ROOM);
        g.step(Choice::Stop);
        g.step(card(id::HORSE));
        g.step(Choice::Stop);
        g.step(Choice::Stop);
        assert_eq!(horses(&g), (29, 1));
    }

    /// Dominion2nd p.8: the draw shuffles in the middle, and draws what there is; with nothing to
    /// draw the Horse still gives the Action and goes back.
    #[test]
    fn with_a_reshuffle_and_with_nothing_to_draw() {
        let mut g = ready(&[id::HORSE]);
        g.arrange(P0, &[id::HORSE], &[id::GOLD], &[], &[id::ESTATE, id::ESTATE]);
        g.play(id::HORSE);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (1, 2, 1));

        let mut g = ready(&[id::HORSE]);
        g.arrange(P0, &[id::HORSE], &[], &[], &[]);
        g.play(id::HORSE);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.count(Loc::Discard(P0), id::HORSE)), (0, 1, 0));
    }

    /// Dominion-Alchemy-Rules p.5: in a possessed turn it draws for the possessed player and goes
    /// back to the pile.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::HORSE], &DECK, &[], &[]);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g.action_phase();
        let before = g.count(Loc::Supply, id::HORSE);
        g.play(id::HORSE);
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Supply, id::HORSE)), (2, before + 1));
    }

    /// Menagerie p.4, p.7: the pile is beside the Supply. No gain from the Supply offers a Horse,
    /// the emptied pile is no empty Supply pile, and its cost is 3 coins.
    #[test]
    fn the_pile_is_not_in_the_supply() {
        let mut g = ready(&[id::WORKSHOP]);
        g.play(id::WORKSHOP);
        assert!(!g.legal().contains(&card(id::HORSE)));
        g.drain(id::HORSE, 30);
        assert_eq!(g.s.empty_supply_piles(), 0);

        let mut g = ready(&[id::SALVAGER, id::HORSE]);
        g.play(id::SALVAGER);
        assert_eq!((g.coins(), g.count(Loc::Trash, id::HORSE)), (3, 1));
    }

    /// The pile is set out exactly when a card of the game brings it, and once however many do.
    #[test]
    fn the_pile_comes_with_its_cards() {
        let horses = |piles: &[&str]| {
            let g = Game::new(piles);
            g.s.slot_of(id::HORSE).map(|k| g.s.count(Loc::Supply, k))
        };
        assert_eq!(horses(&["Village", "Smithy"]), None);
        assert_eq!(horses(&["Supplies"]), Some(30));
        assert_eq!(horses(&["Supplies", "Paddock", "Groom", "Scrap"]), Some(30));
        let mouse = Game::mouse(&["Village"], "Scrap", Rules::default(), 1);
        assert_eq!(mouse.s.slot_of(id::HORSE).map(|k| mouse.s.count(Loc::Supply, k)), Some(30));
        assert!(Kingdom::from_names(&["Horse"], &[]).is_err(), "a Horse is no kingdom pile");
    }

    /// The two cards drawn are known to their owner only.
    #[test]
    fn the_draw_is_hidden() {
        alike(P1, drawing(&PILES, id::HORSE, 2), 1, playing(&[id::HORSE]));
    }
}
