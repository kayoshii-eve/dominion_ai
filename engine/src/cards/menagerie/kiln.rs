//! Two coins; the next time its player plays a card this turn, they may first gain a copy of it from
//! the Supply (Dominion-Menagerie-Rules p.9). That play uses it up, a copy gained or not.

use crate::card::prelude::*;

pub(crate) struct Kiln;

impl Behavior for Kiln {
    const ID: CardId = id::KILN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Kiln>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.next_time_this_turn(me.owner(), When::Played, NextPlay);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextPlay;

impl Later<Kiln> for NextPlay {
    fn resume(self, h: Hook<'_, Kiln>, f: Fired) {
        if let Some(play) = f.play.filter(|play| h.state().in_supply(play.card())) {
            h.plan().ask(GainCopy { owner: f.player, copy: play.card() });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainCopy {
    owner: Player,
    /// The kind of the card being played.
    copy: Slot,
}

impl Decide<Kiln> for GainCopy {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, _s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| c == self.copy)
    }

    fn resume(self, h: Hook<'_, Kiln>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().gain(self.owner, card, GainTo::Discard);
        }
    }
}

frames!(Kiln => enum Frame {
    each NextPlay(NextPlay),
    ask GainCopy(GainCopy),
});
holds!(NextPlay {});
holds!(GainCopy { owner } cards { copy });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const KILN: Asker = Asker::Card(id::KILN);
    const PILES: [&str; 7] = ["Kiln", "Throne Room", "Village", "Militia", "Moat", "Merchant", "Smithy"];

    fn at_the_action_phase(mut g: Game, hand: &[CardId]) -> Game {
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.arrange(P1, &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.set_actions(5);
        g
    }

    fn ready(hand: &[CardId]) -> Game {
        at_the_action_phase(Game::new(&PILES), hand)
    }

    fn asked(g: &Game) -> Option<Asker> {
        g.asks().map(|a| a.1)
    }

    /// Dominion-Menagerie-Rules p.9: the copy comes before the card's own instructions, once.
    #[test]
    fn the_next_play_may_bring_a_copy_first() {
        let mut g = ready(&[id::KILN, id::VILLAGE, id::VILLAGE]);
        g.step(card(id::KILN));
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (2, 2));
        g.step(card(id::VILLAGE));
        assert_eq!((asked(&g), g.size(Loc::Hand(P0))), (Some(KILN), 1), "before the draw");
        assert_eq!(g.legal(), vec![Choice::Stop, card(id::VILLAGE)]);
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.size(Loc::Hand(P0))), (1, 2));
        g.step(card(id::VILLAGE));
        assert_ne!(asked(&g), Some(KILN), "the play after it brings none");
    }

    /// Dominion-Menagerie-Rules p.9: that play uses it up, a copy taken or not or none there; a
    /// Treasure is a card too.
    #[test]
    fn the_next_play_uses_it_up() {
        let mut g = ready(&[id::KILN, id::VILLAGE, id::VILLAGE]);
        g.step(card(id::KILN));
        g.step(card(id::VILLAGE));
        g.step(Choice::Stop);
        g.step(card(id::VILLAGE));
        assert_ne!(asked(&g), Some(KILN));
        assert_eq!(g.size(Loc::Discard(P0)), 0);

        let mut g = ready(&[id::KILN, id::SMITHY, id::VILLAGE]);
        g.drain(id::SMITHY, 9);
        g.step(card(id::KILN));
        g.step(card(id::SMITHY));
        assert_eq!(asked(&g), Some(Asker::Turn(Phase::Action)), "no copy, no question");
        g.step(card(id::VILLAGE));
        assert_ne!(asked(&g), Some(KILN));

        let mut g = ready(&[id::KILN, id::GOLD]);
        g.step(card(id::KILN));
        g.until(P0, Phase::Treasure);
        g.step(card(id::GOLD));
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.coins()), (1, 5));
    }

    /// Dominion-Menagerie-Rules p.9: the copy of an Attack comes before the other player decides
    /// about a Moat.
    #[test]
    fn the_copy_of_an_attack_comes_before_a_moat() {
        let mut g = ready(&[id::KILN, id::MILITIA]);
        g.step(card(id::KILN));
        g.step(card(id::MILITIA));
        assert_eq!((g.asks().map(|a| a.0), asked(&g)), (Some(P0), Some(KILN)));
        g.step(card(id::MILITIA));
        assert_eq!(g.count(Loc::Discard(P0), id::MILITIA), 1);
        assert_eq!((g.asks().map(|a| a.0), g.legal()), (Some(P1), vec![Choice::Stop, card(id::MOAT)]));
        g.step(card(id::MOAT));
        assert_eq!((g.size(Loc::Hand(P1)), g.coins()), (5, 4), "it left the other player unaffected");
    }

    /// Dominion-Menagerie-Rules p.9: under a Throne Room its second play is the next play, and may
    /// bring a Kiln; then the play after that brings a copy too.
    #[test]
    fn under_a_throne_room_its_second_play_is_the_next() {
        let mut g = ready(&[id::THRONE_ROOM, id::KILN, id::VILLAGE]);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::KILN));
        assert_eq!((asked(&g), g.coins()), (Some(KILN), 2));
        g.step(card(id::KILN));
        assert_eq!((g.count(Loc::Discard(P0), id::KILN), g.coins()), (1, 4));
        g.step(card(id::VILLAGE));
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.size(Loc::Hand(P0))), (1, 1));
    }

    /// Dominion-Menagerie-Rules p.3, p.9: it comes before the choice of a Way, which does not change
    /// it.
    #[test]
    fn it_comes_before_the_way() {
        let g = Game::traits(&PILES, &["Way of the Ox"], &[]);
        let mut g = at_the_action_phase(g, &[id::KILN, id::VILLAGE]);
        g.step(card(id::KILN));
        g.step(Choice::Stop);
        g.step(card(id::VILLAGE));
        assert_eq!(asked(&g), Some(KILN));
        g.step(card(id::VILLAGE));
        assert!(g.legal().contains(&card(id::WAY_OF_THE_OX)), "{:?}", g.asks());
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1);
    }

    /// Beside a Merchant on the first Silver, in either order, both act.
    #[test]
    fn it_stands_beside_a_merchant() {
        for first in [card(id::KILN), card(id::MERCHANT)] {
            let mut g = ready(&[id::MERCHANT, id::KILN, id::SILVER]);
            g.step(card(id::MERCHANT));
            g.step(card(id::KILN));
            g.until(P0, Phase::Treasure);
            g.step(card(id::SILVER));
            assert!(g.legal().contains(&first), "{:?}", g.legal());
            g.step(first);
            if g.legal().contains(&card(id::KILN)) {
                g.step(card(id::KILN));
            }
            g.step(card(id::SILVER));
            assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.coins()), (1, 5));
        }
    }
}
