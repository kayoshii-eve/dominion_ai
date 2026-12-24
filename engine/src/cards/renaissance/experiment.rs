//! Two cards and an Action, and the card goes back to its pile from play. A gained one brings
//! another, which brings none (`docs/rules/cards/renaissance.md`, Experiment).

use crate::card::prelude::*;

pub(crate) struct Experiment;

impl Behavior for Experiment {
    const ID: CardId = id::EXPERIMENT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Experiment>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.add_actions(1);
    p.to_pile(me);
}

fn gained(h: Hook<'_, Experiment>, f: Fired) {
    if let Some(experiment) = f.moved {
        h.plan().gain_plain(f.player, experiment, GainTo::Discard);
    }
}

frames!(Experiment => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Experiment", "Workshop", "Artisan", "Throne Room"];

    fn working(hand: &[CardId], left: u8) -> Game {
        let mut g = Game::new(&PILES);
        g.drain(id::EXPERIMENT, g.count(Loc::Supply, id::EXPERIMENT) - left);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g
    }

    /// It goes back under each way of playing it that leaves it in play, and only from there.
    #[test]
    fn it_returns_from_play_only() {
        for &host in Host::of(id::EXPERIMENT) {
            let g = hosted(host, id::EXPERIMENT, &[], &[id::COPPER; 6]);
            // A Royal Carriage cannot be called for a card that has left play.
            let n = if host == Host::Carriage { 1 } else { host.plays() as u16 };
            assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2 * n, n as u8), "{host:?}");
            let kept = g.count(Loc::InPlay(P0), id::EXPERIMENT);
            assert_eq!(kept, 0, "{host:?}: none is left in play");
        }
    }

    #[test]
    fn a_throne_room_returns_it_once() {
        let mut g = working(&[id::THRONE_ROOM, id::EXPERIMENT], 5);
        g.play(id::THRONE_ROOM);
        g.step(card(id::EXPERIMENT));
        assert_eq!((g.count(Loc::Supply, id::EXPERIMENT), g.size(Loc::Hand(P0))), (5, 4));
    }

    /// One gain brings the second to the discard pile, wherever the first went; a pile of one
    /// gives one, and an empty pile none.
    #[test]
    fn a_gained_one_brings_one_more() {
        for (left, got) in [(3, 2), (2, 2), (1, 1)] {
            let mut g = working(&[id::WORKSHOP], left);
            g.play(id::WORKSHOP);
            g.step(card(id::EXPERIMENT));
            assert_eq!(g.count(Loc::Discard(P0), id::EXPERIMENT), got, "{left}");
            assert_eq!(g.count(Loc::Supply, id::EXPERIMENT), left - got, "{left}");
        }
        let mut g = working(&[id::ARTISAN], 3);
        g.play(id::ARTISAN);
        g.step(card(id::EXPERIMENT));
        assert_eq!(g.count(Loc::Discard(P0), id::EXPERIMENT), 1, "the second is not the Artisan's");
    }
}
