//! The player trashes a card from their hand, and picks as many different benefits as it costs
//! coins, six at most: a card, an Action, a Buy, a coin, a Silver, a Horse. They are all picked
//! first and then happen in that order (Dominion-Menagerie-Rules p.9). The cost is read when the
//! card is trashed; a Potion or Debt in it counts for nothing.
//!
//! The picks come in that order too, so a set of benefits has one path.

use crate::card::prelude::*;
use crate::decision::Modes;

use super::horse;

pub(crate) struct Scrap;

impl Behavior for Scrap {
    const ID: CardId = id::SCRAP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COMPANIONS: &'static [Companion] = horse::BRINGS;
}

fn play(h: Hook<'_, Scrap>, me: Me) {
    h.plan().ask(TrashOne { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Scrap> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Scrap>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner)).after(Trashed { owner: self.owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trashed {
    owner: Player,
}

impl After<Scrap> for Trashed {
    fn resume(self, h: Hook<'_, Scrap>, did: Outcome) {
        let Some(card) = did.card else { return };
        let coins = h.state().cost_of(card).coins.min(Benefit::ALL.len() as u8);
        if coins as usize == Benefit::ALL.len() {
            take(h, self.owner, (1 << Benefit::ALL.len()) - 1);
        } else if coins > 0 {
            h.plan().ask(Pick { owner: self.owner, picked: 0, left: coins });
        }
    }
}

modes!(
    pub(crate) enum Benefit {
        Card,
        Action,
        Buy,
        Coin,
        Silver,
        Horse,
    }
);

/// `picked`: a bit per benefit, in the order of `Benefit`. `left` picks to go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Pick {
    owner: Player,
    picked: u8,
    left: u8,
}

impl Decide<Scrap> for Pick {
    type Answer = Benefit;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    /// Above the last one picked, and leaving enough above it for the picks to go.
    fn allows(&self, _s: &State, a: Benefit) -> bool {
        let i = a as u8;
        self.picked >> i == 0 && Benefit::ALL.len() as u8 - i >= self.left
    }

    fn resume(self, h: Hook<'_, Scrap>, a: Benefit) {
        let picked = self.picked | 1 << a as u8;
        if self.left > 1 {
            h.plan().ask(Pick { picked, left: self.left - 1, ..self });
        } else {
            take(h, self.owner, picked);
        }
    }
}

fn take(h: Hook<'_, Scrap>, owner: Player, picked: u8) {
    let silver = h.state().slot_of(id::SILVER).expect("a base pile");
    let horse = horse::pile(h.state());
    let mut p = h.plan();
    for &b in Benefit::ALL.iter().filter(|&&b| picked >> b as u8 & 1 == 1) {
        match b {
            Benefit::Card => p.draw(owner, 1),
            Benefit::Action => p.add_actions(1),
            Benefit::Buy => p.add_buys(1),
            Benefit::Coin => p.add_coins(1),
            Benefit::Silver => p.gain(owner, silver, GainTo::Discard),
            Benefit::Horse => p.gain(owner, horse, GainTo::Discard),
        };
    }
}

frames!(Scrap => enum Frame {
    ask TrashOne(TrashOne),
    after Trashed(Trashed),
    ask Pick(Pick),
});
holds!(TrashOne { owner });
holds!(Trashed { owner });
holds!(Pick { owner, picked, left });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    use super::Benefit;

    const PILES: [&str; 8] =
        ["Scrap", "Throne Room", "Royal Carriage", "Overlord", "Band of Misfits", "Possession", "Smithy", "Village"];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    fn pick(b: Benefit) -> Choice {
        Choice::Mode(b as u8)
    }

    /// Actions, Buys, coins, hand size, and the Silvers and Horses in P0's discard pile.
    fn got(g: &Game) -> (u8, u8, u16, u16, u8, u8) {
        let discard = |c| g.count(Loc::Discard(P0), c);
        (g.actions(), g.buys(), g.coins(), g.size(Loc::Hand(P0)), discard(id::SILVER), discard(id::HORSE))
    }

    /// `trash` is scrapped out of a hand that also holds a Curse, which stays.
    fn scrap(trash: CardId) -> Game {
        let mut g = ready(&[id::SCRAP, trash, id::CURSE], &[id::GOLD; 4]);
        g.play(id::SCRAP);
        g.step(card(trash));
        g
    }

    /// Menagerie p.9: a card of no cost gives nothing; the hand must give one up.
    #[test]
    fn a_card_that_costs_nothing_gives_nothing() {
        let mut g = ready(&[id::SCRAP, id::COPPER, id::CURSE], &[]);
        g.play(id::SCRAP);
        let trash = g.count(Loc::Trash, id::COPPER);
        g.step(card(id::COPPER));
        assert_eq!(got(&g), (0, 1, 0, 1, 0, 0));
        assert_eq!(g.count(Loc::Trash, id::COPPER), trash + 1);
    }

    /// One benefit per coin of cost, all different, picked in the listed order.
    #[test]
    fn one_benefit_per_coin() {
        let mut g = scrap(id::ESTATE);
        assert_eq!(g.legal(), [0, 1, 2, 3, 4].map(Choice::Mode), "two to pick: the sixth cannot be the first");
        g.step(pick(Benefit::Action));
        assert_eq!(g.legal(), [2, 3, 4, 5].map(Choice::Mode));
        g.step(pick(Benefit::Horse));
        assert_eq!(got(&g), (1, 1, 0, 1, 0, 1));
    }

    /// Every set of five of the six, each reached once, and each benefit given once.
    #[test]
    fn five_coins_pick_five_of_six() {
        let g = scrap(id::DUCHY);
        let ends = g.every_end(Asker::Card(id::SCRAP));
        let mut got: Vec<_> = ends.iter().map(got).collect();
        got.sort();
        got.dedup();
        assert_eq!((ends.len(), got.len()), (6, 6));
        for (actions, buys, coins, hand, silver, horse) in got {
            let n = u16::from(actions) + u16::from(buys - 1) + coins + (hand - 1) + u16::from(silver + horse);
            assert_eq!(n, 5);
        }
    }

    /// Six coins or more: all six, with no decision. The draw comes before the gains.
    #[test]
    fn six_coins_give_all_six() {
        let g = scrap(id::GOLD);
        assert_eq!(got(&g), (1, 2, 1, 2, 1, 1));
        let g = scrap(id::PROVINCE);
        assert_eq!(got(&g), (1, 2, 1, 2, 1, 1));
    }

    /// With the Horse and Silver piles empty those benefits can still be picked and give nothing;
    /// with an empty hand the card does nothing.
    #[test]
    fn with_empty_piles_or_an_empty_hand() {
        let mut g = ready(&[id::SCRAP, id::GOLD], &[]);
        g.drain(id::HORSE, 30);
        g.play(id::SCRAP);
        assert_eq!(got(&g), (1, 2, 1, 0, 1, 0));

        let mut g = ready(&[id::SCRAP], &[id::GOLD]);
        g.play(id::SCRAP);
        assert_eq!(got(&g), (0, 1, 0, 0, 0, 0));
    }

    /// Dominion2nd p.8: the card drawn can come from the shuffled discard pile.
    #[test]
    fn the_draw_can_shuffle() {
        let mut g = ready(&[id::SCRAP, id::GOLD], &[]);
        g.arrange(P0, &[id::SCRAP, id::GOLD], &[], &[], &[id::ESTATE]);
        g.play(id::SCRAP);
        assert_eq!(g.count(Loc::Hand(P0), id::ESTATE), 1);
    }

    #[test]
    fn under_throne_room_and_royal_carriage() {
        let mut g = ready(&[id::THRONE_ROOM, id::SCRAP, id::GOLD, id::PROVINCE], &[id::COPPER; 6]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SCRAP));
        g.step(card(id::GOLD));
        g.step(card(id::PROVINCE));
        assert_eq!((g.buys(), g.coins()), (3, 2));
        assert_eq!(g.count(Loc::Discard(P0), id::HORSE), 2);

        let mut g = ready(&[id::SCRAP, id::GOLD, id::PROVINCE], &[id::COPPER; 6]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::SCRAP);
        g.step(card(id::GOLD));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::PROVINCE));
        assert_eq!((g.buys(), g.coins(), g.count(Loc::Discard(P0), id::HORSE)), (3, 2, 2));
    }

    /// Overlord and Band of Misfits play it where it lies.
    #[test]
    fn where_it_lies_in_the_supply() {
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[by, id::GOLD], &[id::COPPER]);
            g.play(by);
            g.step(card(id::SCRAP));
            assert_eq!(g.count(Loc::Discard(P0), id::HORSE), 1, "{}", by.name());
        }
    }

    /// The Estate under the token (Dominion-Adventures-Rules p.14) and Way of the Mouse's card
    /// (Dominion-Menagerie-Rules p.14, with its Horse pile).
    #[test]
    fn under_inheritance_and_the_mouse() {
        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        g.arrange(P0, &[id::ESTATE, id::GOLD], &[id::COPPER], &[], &[]);
        g.set_heir(P0, id::SCRAP);
        g.action_phase();
        g.play(id::ESTATE);
        assert_eq!((g.buys(), g.count(Loc::Discard(P0), id::HORSE)), (2, 1));

        let mut g = Game::mouse(&["Smithy", "Village"], "Scrap", Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE, id::GOLD], &[id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.buys(), g.count(Loc::Discard(P0), id::HORSE)), (2, 1));
    }

    /// Cheap takes a coin off the cost read (DomPlunder p.7).
    #[test]
    fn the_cost_is_the_cost_now() {
        let mut g = Game::traits(&PILES, &["Cheap"], &[("Cheap", "Smithy")]);
        g.arrange(P0, &[id::SCRAP, id::SMITHY], &[id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::SCRAP);
        g.step(pick(Benefit::Card));
        assert_eq!(g.legal(), [1, 2, 3, 4].map(Choice::Mode), "three coins: two more picks");
    }

    /// Cellar costs one coin under Cheap: one pick, any of the six.
    #[test]
    fn one_coin_gives_one_benefit() {
        let mut g = Game::traits(&["Scrap", "Cellar"], &["Cheap"], &[("Cheap", "Cellar")]);
        g.arrange(P0, &[id::SCRAP, id::CELLAR], &[], &[], &[]);
        g.action_phase();
        g.play(id::SCRAP);
        assert_eq!(g.legal(), [0, 1, 2, 3, 4, 5].map(Choice::Mode));
        g.step(pick(Benefit::Buy));
        assert_eq!(got(&g), (0, 2, 0, 0, 0, 0));
    }

    /// Dominion-Alchemy-Rules p.5: the possessor picks; the gains go to the possessor, and the
    /// trashed card comes back.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION], &[id::COPPER; 6]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::SCRAP, id::GOLD], &[id::COPPER; 6], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::SCRAP);
        assert_eq!((g.actions(), g.buys(), g.coins(), g.size(Loc::Hand(P1))), (1, 2, 1, 1));
        assert_eq!((g.count(Loc::Discard(P0), id::HORSE), g.count(Loc::Discard(P0), id::SILVER)), (1, 1));
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::GOLD), 1);
    }

    /// The trashed card waits under Tomb's window for the decision there. It went to the trash face
    /// up, so the observation keeps it and counts nothing as left in place.
    #[test]
    fn a_decision_over_the_trashed_card_is_observed() {
        let kingdom = Kingdom::from_names(&["Scrap"], &["Tomb"]).expect("cards the loop runs");
        let mut g = Game::of(kingdom, Rules { auto_single: false, ..Rules::default() }, 17);
        g.arrange(P0, &[id::SCRAP, id::ESTATE], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::SCRAP);
        g.step(card(id::ESTATE));
        assert_eq!(g.vp_tokens(), [0, 0], "Tomb is asked about before it gives its token");
        assert_eq!([g.s.observe(P0).unreached(), g.s.observe(P1).unreached()], [0, 0]);
    }

    /// The card drawn is its owner's alone.
    #[test]
    fn the_draw_is_hidden() {
        let worlds = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(
                P0,
                &[id::SCRAP, id::PROVINCE, x],
                &[y, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
                &[],
                &[],
            );
            g.action_phase();
        });
        alike(P1, worlds, 1, playing(&[id::SCRAP, id::PROVINCE]));
    }
}
