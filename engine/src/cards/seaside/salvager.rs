use crate::card::prelude::*;

pub(crate) struct Salvager;

impl Behavior for Salvager {
    const ID: CardId = id::SALVAGER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Salvager>, me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.ask(TrashOne { owner: me.owner() });
}

/// Required while the hand holds a card (Seaside2nd p.5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Salvager> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    /// The coins are the cost's coins at the time; Potion and Debt give nothing.
    fn resume(self, h: Hook<'_, Salvager>, card: Slot) {
        let coins = h.state().cost_of(card).coins;
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.add_coins(coins);
    }
}

frames!(Salvager => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 2] = ["Salvager", "Throne Room"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g
    }

    /// Seaside2nd p.5: a Buy, and the trashed card's cost in coins.
    #[test]
    fn trashes_for_its_cost_in_coins() {
        let mut g = ready(&[id::SALVAGER, id::PROVINCE, id::ESTATE]);
        g.play(id::SALVAGER);
        g.step(card(id::PROVINCE));
        assert_eq!((g.coins(), g.buys(), g.count(Loc::Trash, id::PROVINCE)), (8, 2, 1));
    }

    /// Under Throne Room twice; an empty hand gets the Buy alone.
    #[test]
    fn under_throne_room_and_with_an_empty_hand() {
        let mut g = ready(&[id::THRONE_ROOM, id::SALVAGER, id::DUCHY, id::ESTATE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SALVAGER));
        g.step(card(id::DUCHY));
        assert_eq!((g.coins(), g.buys(), g.size(Loc::Hand(P0))), (7, 3, 0));

        let mut g = ready(&[id::SALVAGER]);
        g.play(id::SALVAGER);
        assert_eq!((g.coins(), g.buys()), (0, 2));
    }
}
