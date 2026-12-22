use crate::card::prelude::*;

pub(crate) struct Tools;

/// A choice of pile, so "play all" leaves it (`docs/rules/cards/plunder.md`, Tools).
impl Behavior for Tools {
    const ID: CardId = id::TOOLS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Tools>, me: Me) {
    h.plan().ask(Gain { owner: me.owner() });
}

/// Required: a copy of a card either player has in play, from its Supply pile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gain {
    owner: Player,
}

impl Decide<Tools> for Gain {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        [Player::P0, Player::P1].iter().any(|&p| s.count(Loc::InPlay(p), card) > 0)
    }

    fn resume(self, h: Hook<'_, Tools>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Tools => enum Frame {
    ask Gain(Gain),
});
holds!(Gain { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Tools", "Village", "Caravan", "Possession"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g
    }

    /// PL p.7: a copy of a card in play, this Tools included; nothing that is not in play.
    #[test]
    fn gains_a_copy_of_a_card_in_play() {
        let mut g = ready(&[id::VILLAGE, id::TOOLS]);
        g.play(id::VILLAGE);
        g.until(P0, Phase::Treasure);
        g.play(id::TOOLS);
        assert_eq!(offered(&g.legal()), [Some("Tools"), Some("Village")]);
        g.refused(card(id::SILVER));
        g.refused(Choice::Stop);
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1);
    }

    /// The other player's Duration in play counts; an empty pile does not.
    #[test]
    fn the_other_player_s_duration_counts_and_an_empty_pile_does_not() {
        let mut g = ready(&[id::CARAVAN]);
        g.play(id::CARAVAN);
        g.next_turn();
        g.arrange(P1, &[id::TOOLS], &[id::COPPER; 12], &[], &[]);
        g.until(P1, Phase::Treasure);
        let mut taken = g;
        g.play(id::TOOLS);
        assert_eq!(offered(&g.legal()), [Some("Tools"), Some("Caravan")]);
        g.step(card(id::CARAVAN));
        assert_eq!(g.count(Loc::Discard(P1), id::CARAVAN), 1);
        taken.drain(id::CARAVAN, 9);
        taken.drain(id::TOOLS, 10);
        taken.play(id::TOOLS);
        assert_eq!(taken.size(Loc::Discard(P1)), 0, "no pile of a card in play is left");
    }

    /// The possessor chooses and gains (Dominion-Alchemy-Rules p.5).
    #[test]
    fn in_a_possessed_turn_the_possessor_gains() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::TOOLS], &[id::COPPER; 12], &[], &[]);
        g.until(P1, Phase::Treasure);
        assert_eq!(g.actor(), Some(P0));
        g.play(id::TOOLS);
        if g.asks().map(|a| a.1) == Some(Asker::Card(id::TOOLS)) {
            g.step(card(id::TOOLS));
        }
        assert_eq!((g.count(Loc::Discard(P0), id::TOOLS), g.count(Loc::Discard(P1), id::TOOLS)), (1, 0));
    }
}
