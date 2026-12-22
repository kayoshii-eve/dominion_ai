//! A Treasure may be trashed; if one is, either two cards and an Action, or a Buy and two coins
//! (Hinterlands-2022 p.6).

use crate::card::prelude::*;

pub(crate) struct SpiceMerchant;

impl Behavior for SpiceMerchant {
    const ID: CardId = id::SPICE_MERCHANT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, SpiceMerchant>, me: Me) {
    h.plan().ask(TrashTreasure { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashTreasure {
    owner: Player,
}

impl Decide<SpiceMerchant> for TrashTreasure {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.types_of(card).has(Types::TREASURE))
    }

    /// What the trash triggers resolves before the choice.
    fn resume(self, h: Hook<'_, SpiceMerchant>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(Reward { owner: self.owner });
    }
}

modes!(
    pub(crate) enum Gain {
        Cards,
        Money,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Reward {
    owner: Player,
}

impl Decide<SpiceMerchant> for Reward {
    type Answer = Gain;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, SpiceMerchant>, a: Gain) {
        let mut p = h.plan();
        match a {
            Gain::Cards => {
                p.draw(self.owner, 2);
                p.add_actions(1);
            }
            Gain::Money => {
                p.add_buys(1);
                p.add_coins(2);
            }
        }
    }
}

frames!(SpiceMerchant => enum Frame {
    ask TrashTreasure(TrashTreasure),
    ask Reward(Reward),
});
holds!(TrashTreasure { owner });
holds!(Reward { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 6] =
        ["Spice Merchant", "Throne Room", "Village", "Overlord", "Royal Carriage", "Band of Misfits"];
    const DECK: [CardId; 8] = [id::DUCHY; 8];
    const CARDS: Choice = Choice::Mode(0);
    const MONEY: Choice = Choice::Mode(1);

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn after(g: &Game) -> (u16, u8, u8, u16) {
        (g.size(Loc::Hand(P0)), g.actions(), g.buys(), g.coins())
    }

    fn use_on(g: &mut Game, c: CardId, reward: Choice) {
        g.step(card(c));
        g.step(reward);
    }

    #[test]
    fn a_treasure_trashed_gives_one_of_two_rewards() {
        for (reward, want) in [(CARDS, (2, 1, 1, 0)), (MONEY, (0, 0, 2, 2))] {
            let mut g = ready(&[id::SPICE_MERCHANT, id::COPPER]);
            g.play(id::SPICE_MERCHANT);
            use_on(&mut g, id::COPPER, reward);
            assert_eq!((after(&g), g.count(Loc::Trash, id::COPPER) > 0), (want, true));
        }
        let mut g = ready(&[id::SPICE_MERCHANT, id::COPPER, id::ESTATE]);
        g.play(id::SPICE_MERCHANT);
        g.refused(card(id::ESTATE));
        g.step(Choice::Stop);
        assert_eq!(after(&g), (2, 0, 1, 0));

        let mut g = ready(&[id::SPICE_MERCHANT]);
        g.play(id::SPICE_MERCHANT);
        assert_eq!(g.legal(), [Choice::Stop]);
        g.step(Choice::Stop);
        assert_eq!(after(&g), (0, 0, 1, 0));
    }

    #[test]
    fn with_nothing_to_draw() {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, &[id::SPICE_MERCHANT, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::SPICE_MERCHANT);
        use_on(&mut g, id::COPPER, CARDS);
        assert_eq!(after(&g), (0, 1, 1, 0));
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::SPICE_MERCHANT, id::COPPER, id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SPICE_MERCHANT));
        use_on(&mut g, id::COPPER, MONEY);
        use_on(&mut g, id::COPPER, CARDS);
        assert_eq!(after(&g), (2, 1, 2, 2));

        for command in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[command, id::COPPER]);
            g.play(command);
            g.step(card(id::SPICE_MERCHANT));
            use_on(&mut g, id::COPPER, MONEY);
            assert_eq!(after(&g), (0, 0, 2, 2), "{}", command.name());
        }

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::SPICE_MERCHANT, id::COPPER, id::COPPER], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::SPICE_MERCHANT);
        use_on(&mut g, id::COPPER, MONEY);
        g.step(card(id::ROYAL_CARRIAGE));
        use_on(&mut g, id::COPPER, MONEY);
        assert_eq!(after(&g), (0, 0, 3, 4));
    }

    #[test]
    fn by_an_estate_and_by_the_way_of_the_mouse() {
        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        g.ask_everything();
        let k = g.slot(id::SPICE_MERCHANT);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ESTATE, id::COPPER], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        use_on(&mut g, id::COPPER, MONEY);
        assert_eq!(after(&g), (0, 0, 2, 2));
    }

    /// Tomb gives the token as the Treasure is trashed, before the reward is chosen. In a
    /// possessed turn the trashed card is set aside.
    #[test]
    fn with_tomb_and_in_a_possessed_turn() {
        let mut g = Game::traits(&PILES, &["Tomb"], &[]);
        g.ask_everything();
        g.arrange(P0, &[id::SPICE_MERCHANT, id::COPPER], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::SPICE_MERCHANT);
        g.step(card(id::COPPER));
        g.step(card(id::TOMB));
        assert_eq!((g.vp_tokens(), g.asks()), ([1, 0], Some((P0, Asker::Card(id::SPICE_MERCHANT), 1))));

        let mut g = Game::new(&["Spice Merchant", "Possession"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::SPICE_MERCHANT, id::COPPER], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::SPICE_MERCHANT);
        use_on(&mut g, id::COPPER, MONEY);
        assert_eq!((g.count(Loc::PossessedTrash(P1), id::COPPER), g.coins()), (1, 2));
    }

    #[test]
    fn the_cards_drawn_are_hidden_from_the_other_player() {
        alike(P1, drawing(&PILES, id::SPICE_MERCHANT, 2), 1, playing(&[id::SPICE_MERCHANT, id::COPPER]));
    }
}
