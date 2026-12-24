//! Two points. Played, it trashes itself or a Castle of the hand, and a trash gains the Castle on
//! top of the pile (Dominion-Empires-Rules p.5, p.7).

use crate::card::prelude::*;

pub(crate) struct SmallCastle;

impl Behavior for SmallCastle {
    const ID: CardId = id::SMALL_CASTLE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    2
}

fn play(h: Hook<'_, SmallCastle>, me: Me) {
    h.plan().ask(Which { me });
}

modes!(
    pub(crate) enum From {
        This,
        Hand,
    }
);

/// Required. This card only while it is where the play put it: not after a first play trashed it,
/// nor when it is played where it lies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Which {
    me: Me,
}

impl Decide<SmallCastle> for Which {
    type Answer = From;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: From) -> bool {
        match a {
            From::This => s.still_in_play(self.me),
            From::Hand => s.hand_has(self.me.owner(), Types::CASTLE),
        }
    }

    fn resume(self, h: Hook<'_, SmallCastle>, a: From) {
        let owner = self.me.owner();
        let mut p = h.plan();
        match a {
            From::This => p.trash_this(self.me).after(Trashed { owner }),
            From::Hand => p.ask(TrashOne { owner }),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<SmallCastle> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::CASTLE)
    }

    fn resume(self, h: Hook<'_, SmallCastle>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner)).after(Trashed { owner: self.owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trashed {
    owner: Player,
}

impl After<SmallCastle> for Trashed {
    fn resume(self, h: Hook<'_, SmallCastle>, did: Outcome) {
        let mut p = h.plan();
        if did.moved > 0 {
            p.ask(GainTop { owner: self.owner });
        }
    }
}

/// The one Castle the Supply offers. With none left the effect ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainTop {
    owner: Player,
}

impl Decide<SmallCastle> for GainTop {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::CASTLE)
    }

    fn resume(self, h: Hook<'_, SmallCastle>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(SmallCastle => enum Frame {
    ask Which(Which),
    ask TrashOne(TrashOne),
    after Trashed(Trashed),
    ask GainTop(GainTop),
});
holds!(Which { me });
holds!(TrashOne { owner });
holds!(Trashed { owner });
holds!(GainTop { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WHICH: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::SMALL_CASTLE), 0));
    const THIS: Choice = Choice::Mode(0);
    const HAND: Choice = Choice::Mode(1);

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Humble Castle", "Throne Room", "Overlord"]);
        g.arrange(P0, hand, &[], &[], &[]);
        g.action_phase();
        g
    }

    /// Empires p.7: this card or a Castle of the hand is trashed, and the top Castle gained.
    #[test]
    fn trashes_itself_or_a_castle_of_the_hand_for_the_top_castle() {
        for (answer, trashed) in [(THIS, id::SMALL_CASTLE), (HAND, id::OPULENT_CASTLE)] {
            let mut g = ready(&[id::SMALL_CASTLE, id::OPULENT_CASTLE, id::COPPER]);
            g.play(id::SMALL_CASTLE);
            assert_eq!(g.asks(), WHICH);
            g.step(answer);
            assert_eq!((g.count(Loc::Trash, trashed), g.count(Loc::Discard(P0), id::HUMBLE_CASTLE)), (1, 1));
        }
    }

    /// Alone it must trash itself; with the pile empty nothing comes.
    #[test]
    fn with_no_other_castle_it_goes_itself() {
        let mut g = ready(&[id::SMALL_CASTLE, id::COPPER]);
        for c in [
            id::HUMBLE_CASTLE,
            id::CRUMBLING_CASTLE,
            id::HAUNTED_CASTLE,
            id::OPULENT_CASTLE,
            id::SPRAWLING_CASTLE,
            id::GRAND_CASTLE,
            id::KINGS_CASTLE,
        ] {
            g.drain(c, 1);
        }
        g.play(id::SMALL_CASTLE);
        assert_eq!((g.count(Loc::Trash, id::SMALL_CASTLE), g.size(Loc::Discard(P0))), (1, 0));
    }

    /// Under Throne Room the second play finds this card gone: only a Castle of the hand is left to
    /// trash. Overlord's play of it where it lies trashes no "this" either.
    #[test]
    fn a_second_play_and_one_from_the_pile_have_no_this() {
        let mut g = ready(&[id::THRONE_ROOM, id::SMALL_CASTLE, id::OPULENT_CASTLE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SMALL_CASTLE));
        g.step(THIS);
        assert_eq!((g.count(Loc::Trash, id::SMALL_CASTLE), g.count(Loc::Trash, id::OPULENT_CASTLE)), (1, 1));
        assert_eq!(g.count(Loc::Discard(P0), id::CRUMBLING_CASTLE), 1);

        let mut g = ready(&[id::OVERLORD, id::COPPER]);
        g.drain(id::HUMBLE_CASTLE, 1);
        g.drain(id::CRUMBLING_CASTLE, 1);
        g.play(id::OVERLORD);
        g.step(card(id::SMALL_CASTLE));
        assert_eq!((g.count(Loc::Trash, id::OVERLORD), g.count(Loc::Supply, id::SMALL_CASTLE)), (0, 1));
    }

    /// A first play that trashes another Castle keeps this one in play, and Royal Carriage's play
    /// of it can trash it.
    #[test]
    fn royal_carriage_s_play_finds_the_castle_the_first_play_kept() {
        let mut g = Game::new(&["Humble Castle", "Royal Carriage"]);
        g.arrange(P0, &[id::SMALL_CASTLE, id::OPULENT_CASTLE], &[], &[], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.action_phase();
        g.play(id::SMALL_CASTLE);
        g.step(HAND);
        // With no other Castle left in hand the second play asks nothing: this one goes.
        g.step(card(id::ROYAL_CARRIAGE));
        let trashed = [id::OPULENT_CASTLE, id::SMALL_CASTLE].map(|c| g.count(Loc::Trash, c));
        assert_eq!((trashed, g.count(Loc::Discard(P0), id::CRUMBLING_CASTLE)), ([1, 1], 1));
    }

    /// The other player reads the same of two worlds that differ in the cards of the hand that are
    /// not trashed.
    #[test]
    fn the_other_player_learns_only_the_card_trashed() {
        let world = |kept: CardId, deck: CardId| {
            let mut g = Game::new(&["Humble Castle", "Village"]);
            g.arrange(P0, &[id::SMALL_CASTLE, id::OPULENT_CASTLE, kept], &[deck, id::COPPER], &[], &[]);
            g.action_phase();
            g.play(id::SMALL_CASTLE);
            g
        };
        let (a, b) = (world(id::COPPER, id::SILVER), world(id::SILVER, id::COPPER));
        assert_eq!(a.s.observe(P1), b.s.observe(P1));
        let after = |mut g: Game| {
            g.step(HAND);
            g
        };
        assert_eq!(after(a).s.observe(P1), after(b).s.observe(P1));
    }
}
