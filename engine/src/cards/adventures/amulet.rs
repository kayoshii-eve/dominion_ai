//! Now, and again at the start of the owner's next turn, one of: a coin, trash a card from
//! hand, or gain a Silver. The second choice always remains, so it stays in play until that
//! turn's Clean-up (Dominion-Adventures-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Amulet;

impl Behavior for Amulet {
    const ID: CardId = id::AMULET;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Amulet>, me: Me) {
    let mut p = h.plan();
    p.ask(Choose { owner: me.owner() });
    p.at_next_turn(me, NextTurn);
}

/// `f.player` is the Amulet's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Amulet> for NextTurn {
    fn resume(self, h: Hook<'_, Amulet>, f: Fired) {
        h.plan().ask(Choose { owner: f.player });
    }
}

modes!(
    pub(crate) enum Gift {
        Coin,
        Trash,
        Silver,
    }
);

/// All three are offered whatever the hand and the Silver pile hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Amulet> for Choose {
    type Answer = Gift;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Amulet>, gift: Gift) {
        let silver = h.state().slot_of(id::SILVER);
        let mut p = h.plan();
        match gift {
            Gift::Coin => {
                p.add_coins(1);
            }
            Gift::Trash => p.ask(TrashOne { owner: self.owner }),
            Gift::Silver => {
                if let Some(silver) = silver {
                    p.gain(self.owner, silver, GainTo::Discard);
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Amulet> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Amulet>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(Amulet => enum Frame {
    ask Choose(Choose),
    later NextTurn(NextTurn),
    ask TrashOne(TrashOne),
});
holds!(Choose { owner });
holds!(NextTurn {});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Amulet", "Throne Room", "Outpost", "Possession"];
    const ASK: Asker = Asker::Card(id::AMULET);
    const COIN: Choice = Choice::Mode(0);
    const TRASH: Choice = Choice::Mode(1);
    const SILVER: Choice = Choice::Mode(2);

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, Rules::default(), 17);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g
    }

    /// Coins, Estates trashed since `before`, Silvers gained.
    fn got(g: &Game, before: u8) -> (u16, u8, u8) {
        (g.coins(), g.count(Loc::Trash, id::ESTATE) - before, g.count(Loc::Discard(P0), id::SILVER))
    }

    /// Takes `gift`, trashing an Estate when it asks for a card.
    fn take(g: &mut Game, gift: Choice) {
        g.step(gift);
        if g.asks().is_some_and(|a| (a.1, a.2) == (ASK, 2)) {
            g.step(card(id::ESTATE));
        }
    }

    /// Dominion-Adventures-Rules p.10: each of the three, now; and one again next turn, after
    /// which the card is discarded.
    #[test]
    fn each_gift_now_and_one_next_turn() {
        for (gift, now) in [(COIN, (1, 0, 0)), (TRASH, (0, 1, 0)), (SILVER, (0, 0, 1))] {
            let mut g = ready(&[id::AMULET, id::ESTATE, id::ESTATE]);
            g.play(id::AMULET);
            assert_eq!(g.legal(), vec![COIN, TRASH, SILVER]);
            let before = g.count(Loc::Trash, id::ESTATE);
            take(&mut g, gift);
            assert_eq!((got(&g, before), g.pending()), (now, 1));
            g.next_turn();
            g.next_turn();
            assert_eq!((g.turn().0, g.asks().map(|a| a.1)), (P0, Some(ASK)));
            take(&mut g, COIN);
            assert_eq!((g.coins(), g.count(Loc::InPlay(P0), id::AMULET)), (1, 1));
            g.next_turn();
            assert_eq!(g.count(Loc::InPlay(P0), id::AMULET), 0);
        }
    }

    /// Under Throne Room two now and two next turn. An empty hand and an empty Silver pile can
    /// still be chosen, and give nothing.
    #[test]
    fn under_throne_room_and_with_nothing_to_take() {
        let mut g = ready(&[id::THRONE_ROOM, id::AMULET]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::AMULET));
        take(&mut g, COIN);
        take(&mut g, COIN);
        assert_eq!((g.coins(), g.pending()), (2, 1));
        g.next_turn();
        g.next_turn();
        if g.asks().map(|a| a.1) == Some(Asker::Turn(Phase::Start)) {
            g.step(card(id::AMULET));
        }
        take(&mut g, COIN);
        take(&mut g, SILVER);
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::SILVER), g.pending()), (1, 1, 0));

        let mut g = ready(&[id::AMULET]);
        g.drain(id::SILVER, 40);
        g.play(id::AMULET);
        take(&mut g, SILVER);
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::SILVER), g.pending()), (0, 0, 1));
        g.next_turn();
        g.arrange(P0, &[], &[], &[], &[]);
        g.next_turn();
        let trashed = g.size(Loc::Trash);
        g.step(TRASH);
        assert_eq!((g.size(Loc::Trash), g.asks().map(|a| a.1) == Some(ASK)), (trashed, false));
    }

    /// In a possessed turn the possessor chooses and gains the Silver; the second choice is the
    /// possessed player's, at the start of that player's next turn.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::AMULET], &[id::COPPER; 20], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::AMULET);
        assert_eq!(g.actor(), Some(P0));
        take(&mut g, SILVER);
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Discard(P1), id::SILVER)), (1, 0));
        g.next_turn();
        assert_eq!((g.turn().0, g.actor(), g.asks().map(|a| a.1)), (P1, Some(P1), Some(ASK)));
    }

    /// The hand stays its owner's to know through a coin, and a trashed card is everybody's.
    #[test]
    fn the_other_player_does_not_learn_the_hand() {
        for gift in [0, 1] {
            let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
                g.arrange(P0, &[id::AMULET, id::ESTATE, x], &[y, id::COPPER, id::COPPER], &[], &[]);
                g.action_phase();
            });
            let mut answers = 0;
            let mut play = playing(&[id::AMULET, id::ESTATE]);
            alike(P1, w, 1, move |g| match g.asks() {
                Some((_, ASK, 0)) => {
                    answers += 1;
                    Choice::Mode(if answers == 1 { gift } else { 0 })
                }
                _ => play(g),
            });
        }
    }

    /// A called Royal Carriage gives a second gift now and one more next turn
    /// (Dominion-Adventures-Rules p.14); an Estate inherits the Amulet and gives its gift on both
    /// turns (p.17).
    #[test]
    fn under_royal_carriage_and_inheritance() {
        let mut g = Game::with_carriage("Amulet", &[id::AMULET], &[id::COPPER; 20]);
        g.play(id::AMULET);
        g.step(Choice::Mode(0));
        g.call_carriage();
        g.step(Choice::Mode(0));
        assert_eq!(g.coins(), 2);
        g.next_turn();
        g.next_turn();
        g.step(Choice::Mode(0));
        g.step(Choice::Mode(0));
        assert_eq!(g.coins(), 2);

        let mut g = Game::inheriting(id::AMULET, &[id::ESTATE], &[id::COPPER; 20]);
        g.play(id::ESTATE);
        g.step(Choice::Mode(0));
        assert_eq!(g.coins(), 1);
        g.next_turn();
        g.next_turn();
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.count(Loc::InPlay(P0), id::ESTATE)), (1, 1));
    }
}
