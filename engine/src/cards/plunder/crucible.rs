use crate::card::prelude::*;

pub(crate) struct Crucible;

/// It trashes, so "play all" leaves it.
impl Behavior for Crucible {
    const ID: CardId = id::CRUCIBLE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Crucible>, me: Me) {
    h.plan().ask(TrashOne { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Crucible> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    /// The coins are the cost's coins at the time; Potion and Debt give nothing.
    fn resume(self, h: Hook<'_, Crucible>, card: Slot) {
        let coins = h.state().cost_of(card).coins;
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.add_coins(coins);
    }
}

frames!(Crucible => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 2] = ["Crucible", "Possession"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 12], &[], &[]);
        g.until(P0, Phase::Treasure);
        g
    }

    /// PL p.4: the trash is required, and gives the card's cost in coins.
    #[test]
    fn trashes_for_its_cost_in_coins() {
        let mut g = ready(&[id::CRUCIBLE, id::PROVINCE, id::COPPER]);
        let before = g.count(Loc::Trash, id::PROVINCE);
        g.play(id::CRUCIBLE);
        g.refused(Choice::Stop);
        g.step(card(id::PROVINCE));
        assert_eq!((g.coins(), g.count(Loc::Trash, id::PROVINCE) - before), (8, 1));

        let mut g = ready(&[id::CRUCIBLE]);
        let trash = g.size(Loc::Trash);
        g.play(id::CRUCIBLE);
        assert_eq!((g.coins(), g.size(Loc::Trash)), (0, trash));
    }

    /// The possessor chooses, and the card comes back at the end of the turn.
    #[test]
    fn in_a_possessed_turn_the_card_comes_back() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::CRUCIBLE, id::GOLD], &[id::COPPER; 12], &[], &[]);
        g.until(P1, Phase::Treasure);
        g.play(id::CRUCIBLE);
        assert_eq!((g.actor(), g.coins()), (Some(P0), 6));
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P1), id::GOLD), 1);
    }
}
