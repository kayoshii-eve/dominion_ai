//! A coin and a victory token; trash a card from hand for one more token per two coins of its
//! cost; then the other player may trash a card from hand (Prosperity-2022 p.4). Not an Attack.
//! In a possessed turn the tokens stay with the possessed player.

use crate::card::prelude::*;

pub(crate) struct Bishop;

impl Behavior for Bishop {
    const ID: CardId = id::BISHOP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Bishop>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.add_coins(1);
    p.add_vp(owner, 1);
    p.ask(TrashOne { owner });
    p.ask(MayTrash { other: owner.other() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Bishop> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    /// Potion and Debt count for nothing.
    fn resume(self, h: Hook<'_, Bishop>, card: Slot) {
        let tokens = h.state().cost_of(card).coins / 2;
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.add_vp(self.owner, tokens.min(i8::MAX as u8) as i8);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct MayTrash {
    other: Player,
}

impl Decide<Bishop> for MayTrash {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.other
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.other)
    }

    fn resume(self, h: Hook<'_, Bishop>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().trash(self.other, card, Loc::Hand(self.other));
        }
    }
}

frames!(Bishop => enum Frame {
    ask TrashOne(TrashOne),
    ask MayTrash(MayTrash),
});
holds!(TrashOne { owner });
holds!(MayTrash { other });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::state::Rules;

    const PILES: [&str; 8] =
        ["Bishop", "Throne Room", "Royal Carriage", "Overlord", "Band of Misfits", "Possession", "Moat", "Transmute"];

    /// Every forced choice is a decision, so each trash and gain shows.
    fn game() -> Game {
        Game::with(&PILES, Rules { auto_single: false }, 17)
    }

    fn ready(hand: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = game();
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, theirs, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g
    }

    /// Prosperity-2022 p.4: a Province gives five tokens in all; the other player may trash,
    /// gets no token, and Moat does not answer.
    #[test]
    fn trashes_for_tokens_then_the_other_player_may_trash() {
        let mut g = ready(&[id::BISHOP, id::PROVINCE], &[id::ESTATE, id::MOAT]);
        g.play(id::BISHOP);
        g.step(card(id::PROVINCE));
        assert_eq!((g.coins(), g.vp_tokens()), (1, [5, 0]));
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::BISHOP), 1)));
        assert_eq!(offered(&g.legal()), [None, Some("Estate"), Some("Moat")]);
        let held = g.count(Loc::Trash, id::ESTATE);
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Trash, id::ESTATE) - held, g.vp_tokens()), (1, [5, 0]));
    }

    /// Odd coins round down and a Potion counts for nothing; with no card the first token
    /// still comes and the other player may still trash.
    #[test]
    fn rounds_down_and_works_with_an_empty_hand() {
        let mut g = ready(&[id::BISHOP, id::TRANSMUTE], &[]);
        g.play(id::BISHOP);
        g.step(card(id::TRANSMUTE));
        assert_eq!(g.vp_tokens(), [1, 0], "Transmute costs a Potion and no coin");
        let mut g = ready(&[id::BISHOP, id::DUCHY], &[]);
        g.play(id::BISHOP);
        g.step(card(id::DUCHY));
        assert_eq!(g.vp_tokens(), [3, 0]);
        let mut g = ready(&[id::BISHOP], &[id::ESTATE]);
        let held = g.size(Loc::Trash);
        g.play(id::BISHOP);
        assert_eq!((g.vp_tokens(), g.asks()), ([1, 0], Some((P1, Asker::Card(id::BISHOP), 1))));
        g.step(Choice::Stop);
        assert_eq!(g.size(Loc::Trash), held);
    }

    /// Each play offers the other player a trash: under Throne Room and Royal Carriage; once
    /// under Band of Misfits and Overlord.
    #[test]
    fn under_the_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::BISHOP, id::COPPER, id::COPPER], &[id::ESTATE, id::ESTATE]);
        let held = g.size(Loc::Trash);
        g.play(id::THRONE_ROOM);
        g.step(card(id::BISHOP));
        for _ in 0..2 {
            g.step(card(id::COPPER));
            g.step(card(id::ESTATE));
        }
        assert_eq!((g.vp_tokens(), g.size(Loc::Trash) - held, g.coins()), ([2, 0], 4, 2));
        let mut g = ready(&[id::BISHOP], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::BISHOP);
        g.step(Choice::Stop);
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(Choice::Stop);
        assert_eq!((g.vp_tokens(), g.coins()), ([2, 0], 2));
        for command in [id::BAND_OF_MISFITS, id::OVERLORD] {
            let mut g = ready(&[command, id::DUCHY], &[]);
            g.play(command);
            g.step(card(id::BISHOP));
            g.step(card(id::DUCHY));
            assert_eq!((g.vp_tokens(), g.coins()), ([3, 0], 1), "{}", command.name());
        }
    }

    /// In a possessed turn the possessed player has the tokens and the trashed card comes back;
    /// the possessor chooses for both.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION, id::ESTATE], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::BISHOP, id::PROVINCE], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::BISHOP);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::PROVINCE));
        assert_eq!((g.vp_tokens(), g.count(Loc::PossessedTrash(P1), id::PROVINCE)), ([0, 5], 1));
    }

    /// Declining the trash shows nothing of the hand.
    #[test]
    fn a_declined_trash_shows_nothing() {
        // The other card lies unseen in the deck: the Supply is the same in both worlds.
        let seen = |held: CardId, under: CardId| {
            let mut g = game();
            g.arrange(P0, &[id::BISHOP, id::COPPER], &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, &[id::ESTATE, held], &[id::COPPER, under], &[], &[]);
            g.action_phase();
            g.play(id::BISHOP);
            g.step(card(id::COPPER));
            g.step(Choice::Stop);
            g.s.observe(P0)
        };
        assert_eq!(seen(id::DUCHY, id::MOAT), seen(id::MOAT, id::DUCHY));
    }
}
