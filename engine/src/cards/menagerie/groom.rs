//! The player gains a Supply card costing at most 4 coins; then, for each of its types in this
//! order: an Action, a Horse; a Treasure, a Silver; a Victory card, one card and one Action
//! (Dominion-Menagerie-Rules p.8). No card gained, nothing more: in a possessed turn the player
//! gains none (docs/rules/cards/alchemy.md, Possession).

use crate::card::prelude::*;

use super::horse;

pub(crate) struct Groom;

impl Behavior for Groom {
    const ID: CardId = id::GROOM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COMPANIONS: &'static [Companion] = horse::BRINGS;
}

fn play(h: Hook<'_, Groom>, me: Me) {
    h.plan().ask(GainUpTo { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
}

impl Decide<Groom> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Groom>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard).after(Gained { owner: self.owner });
    }
}

/// Reads the types of the card gained as they are now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained {
    owner: Player,
}

impl After<Groom> for Gained {
    fn resume(self, h: Hook<'_, Groom>, did: Outcome) {
        let Some(card) = did.card else { return };
        let types = h.state().types_of(card);
        let horse = horse::pile(h.state());
        let silver = h.state().slot_of(id::SILVER).expect("a base pile");
        let mut p = h.plan();
        if types.has(Types::ACTION) {
            p.gain(self.owner, horse, GainTo::Discard);
        }
        if types.has(Types::TREASURE) {
            p.gain(self.owner, silver, GainTo::Discard);
        }
        if types.has(Types::VICTORY) {
            p.draw(self.owner, 1);
            p.add_actions(1);
        }
    }
}

frames!(Groom => enum Frame {
    ask GainUpTo(GainUpTo),
    after Gained(Gained),
});
holds!(GainUpTo { owner });
holds!(Gained { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 8] =
        ["Groom", "Village", "Gardens", "Throne Room", "Royal Carriage", "Overlord", "Band of Misfits", "Possession"];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// P0's Actions, hand size, and the Horses and Silvers in its discard pile.
    fn got(g: &Game) -> (u8, u16, u8, u8) {
        let discard = |c| g.count(Loc::Discard(P0), c);
        (g.actions(), g.size(Loc::Hand(P0)), discard(id::HORSE), discard(id::SILVER))
    }

    fn groomed(gain: CardId) -> Game {
        let mut g = ready(&[id::GROOM], &[id::GOLD, id::GOLD]);
        g.play(id::GROOM);
        g.step(card(gain));
        g
    }

    /// Menagerie p.8: what each type of the gained card brings; a Curse brings nothing.
    #[test]
    fn each_type_brings_its_own() {
        for (gain, want) in [
            (id::VILLAGE, (0, 0, 1, 0)),
            (id::SILVER, (0, 0, 0, 2)),
            (id::ESTATE, (1, 1, 0, 0)),
            (id::GARDENS, (1, 1, 0, 0)),
            (id::CURSE, (0, 0, 0, 0)),
        ] {
            assert_eq!(got(&groomed(gain)), want, "{}", gain.name());
        }
    }

    /// Up to 4 coins, and a card is required while one is there.
    #[test]
    fn offers_the_supply_up_to_four_coins() {
        let mut g = ready(&[id::GROOM], &[]);
        g.play(id::GROOM);
        let legal = g.legal();
        assert!(!legal.contains(&Choice::Stop) && !legal.contains(&card(id::HORSE)));
        assert!(legal.contains(&card(id::VILLAGE)) && legal.contains(&card(id::GARDENS)));
        assert!(!legal.contains(&card(id::DUCHY)) && !legal.contains(&card(id::OVERLORD)), "five coins and Debt");
    }

    /// An empty Horse pile and an empty Silver pile give nothing.
    #[test]
    fn with_an_empty_pile() {
        let mut g = ready(&[id::GROOM], &[]);
        g.drain(id::HORSE, 30);
        g.play(id::GROOM);
        g.step(card(id::VILLAGE));
        assert_eq!(got(&g), (0, 0, 0, 0));
    }

    /// Menagerie p.3: with Inheritance, the Estate gained in the buyer's turn is an Action and a
    /// Victory card: a Horse, a card and an Action.
    #[test]
    fn an_inherited_estate_is_action_and_victory() {
        let mut g = ready(&[id::GROOM], &[id::GOLD]);
        g.set_inherited(P0);
        g.play(id::GROOM);
        g.step(card(id::ESTATE));
        assert_eq!(got(&g), (1, 1, 1, 0));
    }

    /// Dominion2nd p.8: the Victory card's draw shuffles the gained card back in.
    #[test]
    fn the_draw_can_shuffle() {
        let mut g = ready(&[id::GROOM], &[]);
        g.play(id::GROOM);
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.size(Loc::Discard(P0))), (1, 0));
    }

    /// Two gains under Throne Room, and again when Royal Carriage replays it.
    #[test]
    fn under_throne_room_and_royal_carriage() {
        let mut g = ready(&[id::THRONE_ROOM, id::GROOM], &[id::GOLD; 4]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::GROOM));
        g.step(card(id::VILLAGE));
        g.step(card(id::ESTATE));
        assert_eq!(got(&g), (1, 1, 1, 0));

        let mut g = ready(&[id::GROOM], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::GROOM);
        g.step(card(id::VILLAGE));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Discard(P0), id::HORSE), g.count(Loc::Discard(P0), id::SILVER)), (1, 2));
    }

    /// Overlord and Band of Misfits play it where it lies (Q-0007, Dominion-Rules-DarkAges p.5),
    /// and it asks as usual.
    #[test]
    fn where_it_lies_in_the_supply() {
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[by], &[]);
            g.play(by);
            g.step(card(id::GROOM));
            g.step(card(id::VILLAGE));
            assert_eq!(g.count(Loc::Discard(P0), id::HORSE), 1, "{}", by.name());
        }
    }

    /// The Estate under the token plays it (Dominion-Adventures-Rules p.14).
    #[test]
    fn under_inheritance() {
        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        g.arrange(P0, &[id::ESTATE], &[], &[], &[]);
        g.set_heir(P0, id::GROOM);
        g.action_phase();
        g.play(id::ESTATE);
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::Discard(P0), id::HORSE), 1);
    }

    /// Dominion-Alchemy-Rules p.5: the possessor gains the card, and the possessed player, who
    /// gained nothing, gets nothing more.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION], &[id::COPPER; 6]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::GROOM], &[id::COPPER; 6], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::GROOM);
        assert_eq!(g.actor(), Some(P0));
        let before = g.count(Loc::Discard(P0), id::ESTATE);
        g.step(card(id::ESTATE));
        assert_eq!(g.count(Loc::Discard(P0), id::ESTATE), before + 1);
        assert_eq!((g.actions(), g.size(Loc::Hand(P1))), (0, 0));
    }
}
