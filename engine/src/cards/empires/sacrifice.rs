//! Trash a card from the hand. For each type it has, its gift: an Action two cards and two
//! Actions, a Treasure two coins, a Victory card two victory tokens
//! (`docs/rules/cards/empires.md`, Sacrifice).

use crate::card::prelude::*;

pub(crate) struct Sacrifice;

impl Behavior for Sacrifice {
    const ID: CardId = id::SACRIFICE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Sacrifice>, me: Me) {
    h.plan().ask(TrashOne { owner: me.owner() });
}

/// Required while the hand holds a card; with none, nothing happens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Sacrifice> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    /// The types as the card has them in hand (an Estate is an Action under Inheritance).
    /// What the trash sets off comes first: it is the step before the gifts.
    fn resume(self, h: Hook<'_, Sacrifice>, card: Slot) {
        let types = h.state().types_of(card);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        if types.has(Types::ACTION) {
            p.draw(self.owner, 2);
            p.add_actions(2);
        }
        if types.has(Types::TREASURE) {
            p.add_coins(2);
        }
        if types.has(Types::VICTORY) {
            p.add_vp(self.owner, 2);
        }
    }
}

frames!(Sacrifice => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const PILES: [&str; 7] =
        ["Sacrifice", "Throne Room", "Royal Carriage", "Overlord", "Band of Misfits", "Possession", "Village"];
    const SAC: CardId = id::SACRIFICE;
    const TOP: [CardId; 4] = [id::GOLD; 4];

    /// Every trash is asked, the only card left included.
    const ASKED: Rules = Rules { auto_single: false };

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, ASKED, 17);
        g.arrange(P0, hand, &TOP, &[], &[]);
        g.action_phase();
        g
    }

    /// Cards in hand, Actions, coins and P0's tokens.
    fn seen(g: &Game) -> (u16, u8, u16, i16) {
        (g.size(Loc::Hand(P0)), g.actions(), g.coins(), g.vp_tokens()[0])
    }

    #[test]
    fn each_type_gives_its_gift() {
        for (trashed, gift) in [
            (id::VILLAGE, (2, 2, 0, 0)),
            (id::COPPER, (0, 0, 2, 0)),
            (id::ESTATE, (0, 0, 0, 2)),
            (id::CURSE, (0, 0, 0, 0)),
        ] {
            let mut g = ready(&[SAC, trashed]);
            let before = g.count(Loc::Trash, trashed);
            g.play(SAC);
            g.step(card(trashed));
            assert_eq!(seen(&g), gift, "{trashed:?}");
            assert_eq!(g.count(Loc::Trash, trashed), before + 1);
        }
        let mut g = ready(&[SAC]);
        g.play(SAC);
        assert_eq!(seen(&g), (0, 0, 0, 0));
    }

    /// The two cards after a shuffle in the middle, and with none to draw.
    #[test]
    fn the_draw_shuffles_or_gives_what_there_is() {
        let mut g = Game::with(&PILES, ASKED, 17);
        g.arrange(P0, &[SAC, id::VILLAGE], &[id::GOLD], &[], &[id::SILVER]);
        g.action_phase();
        g.play(SAC);
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Hand(P0), id::SILVER)), (1, 1));

        let mut g = Game::with(&PILES, ASKED, 17);
        g.arrange(P0, &[SAC, id::VILLAGE], &[], &[], &[]);
        g.action_phase();
        g.play(SAC);
        g.step(card(id::VILLAGE));
        assert_eq!(seen(&g), (0, 2, 0, 0));
    }

    #[test]
    fn under_throne_room_royal_carriage_and_the_commands() {
        let mut g = ready(&[id::THRONE_ROOM, SAC, id::ESTATE, id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(SAC));
        g.step(card(id::ESTATE));
        g.step(card(id::COPPER));
        assert_eq!(seen(&g), (0, 0, 2, 2));

        let mut g = ready(&[SAC, id::ESTATE, id::ESTATE]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(SAC);
        g.step(card(id::ESTATE));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::ESTATE));
        assert_eq!(seen(&g), (0, 0, 0, 4));

        for command in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[command, id::COPPER]);
            g.play(command);
            g.step(card(SAC));
            g.step(card(id::COPPER));
            assert_eq!(seen(&g), (0, 0, 2, 0), "{command:?}");
        }
    }

    /// Under Inheritance an Estate is both a Victory card and an Action, and gives both gifts.
    #[test]
    fn an_estate_that_is_an_action_gives_both_gifts() {
        let k = Kingdom::from_names(&["Sacrifice"], &["Inheritance"]).expect("a kingdom");
        let mut g = Game::of(k, ASKED, 17);
        g.buy_phase(P0, &[id::GOLD, id::GOLD, id::GOLD]);
        g.step(card(id::INHERITANCE));
        g.step(card(SAC));
        g.next_turn();
        g.next_turn();
        g.arrange(P0, &[id::ESTATE, id::ESTATE], &TOP, &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        g.step(card(id::ESTATE));
        assert_eq!(seen(&g), (2, 2, 0, 2));
    }

    /// In a possessed turn the card comes back at its end, and its gift stays.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::with(&PILES, ASKED, 17);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[SAC, id::ESTATE], &[id::SILVER; 6], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(SAC);
        g.step(card(id::ESTATE));
        assert_eq!((g.turn().1, g.vp_tokens()), (TurnKind::Possessed, [0, 2]));
        assert_eq!(g.size(Loc::PossessedTrash(P1)), 1);
    }

    /// The trashed card is public and the two cards drawn are not.
    #[test]
    fn the_cards_drawn_are_hidden_from_the_other_player() {
        let [mut a, mut b] = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[SAC, id::VILLAGE, id::ESTATE], &[x, x, y, y], &[], &[]);
            g.action_phase();
        });
        for g in [&mut a, &mut b] {
            g.play(SAC);
            g.step(card(id::VILLAGE));
        }
        assert!(a.s.observe(P1) == b.s.observe(P1), "the draw told the worlds apart");
    }
}
