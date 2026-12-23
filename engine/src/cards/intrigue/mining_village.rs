//! A card and two Actions; then it may be trashed for two coins, which only a trash gives
//! (`docs/rules/cards/intrigue.md`). It is offered only while the card is in play: not after a
//! play from where it lies, nor at the second play of a copy already trashed.

use crate::card::prelude::*;

pub(crate) struct MiningVillage;

impl Behavior for MiningVillage {
    const ID: CardId = id::MINING_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, MiningVillage>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
    p.ask(Choose { me });
}

modes!(
    pub(crate) enum Fate {
        Keep,
        Trash,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<MiningVillage> for Choose {
    type Answer = Fate;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Fate) -> bool {
        a == Fate::Keep || s.still_in_play(self.me)
    }

    fn resume(self, h: Hook<'_, MiningVillage>, a: Fate) {
        if a == Fate::Trash {
            h.plan().trash_this(self.me).after(Trashed);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trashed;

impl After<MiningVillage> for Trashed {
    fn resume(self, h: Hook<'_, MiningVillage>, did: Outcome) {
        if did.moved > 0 {
            h.plan().add_coins(2);
        }
    }
}

frames!(MiningVillage => enum Frame {
    ask Choose(Choose),
    after Trashed(Trashed),
});
holds!(Choose { me });
holds!(Trashed {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    #[test]
    fn it_is_trashed_at_most_once_and_only_from_play() {
        for &host in Host::of(id::MINING_VILLAGE) {
            let mut g = hosted(host, id::MINING_VILLAGE, &[], &[]);
            let trashes = matches!(host, Host::Hand | Host::Throne | Host::Carriage);
            if host == Host::Carriage {
                // Kept at the first play, so the Carriage can be called; trashed at the second.
                g.step(Choice::Mode(0));
                host.again(&mut g);
            }
            if trashes {
                g.step(Choice::Mode(1));
            }
            let trashed = g.count(Loc::Trash, id::MINING_VILLAGE);
            assert_eq!((g.coins(), trashed), (if trashes { 2 } else { 0 }, u8::from(trashes)), "{host:?}");
            // Under a Throne Room the second play draws and adds, and offers no trash.
            let plays = host.plays() as u8;
            let drawn = g.count(Loc::Hand(P0), id::COPPER);
            assert_eq!(drawn, plays, "{host:?}");
            assert!(matches!(g.asks(), Some((_, Asker::Turn(_), 0))), "{host:?}");
        }
    }

    #[test]
    fn kept_it_gives_no_coins_and_it_draws_through_a_shuffle() {
        let mut g = Game::new(&["Mining Village"]);
        g.arrange(P0, &[id::MINING_VILLAGE], &[], &[], &[id::SILVER]);
        g.action_phase();
        g.play(id::MINING_VILLAGE);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.actions(), g.count(Loc::Hand(P0), id::SILVER)), (0, 2, 1));
        assert_eq!(g.count(Loc::InPlay(P0), id::MINING_VILLAGE), 1);
    }

    #[test]
    fn in_a_possessed_turn_the_trashed_card_goes_back_to_its_owner() {
        let mut g = possessed(&["Mining Village"], &[id::MINING_VILLAGE], &[id::COPPER; 8]);
        g.play(id::MINING_VILLAGE);
        g.step(Choice::Mode(1));
        assert_eq!(g.coins(), 2);
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P1), id::MINING_VILLAGE), 1);
    }

    #[test]
    fn the_card_drawn_is_hidden_from_the_other_player() {
        alike(P1, drawing(&["Mining Village"], id::MINING_VILLAGE, 1), 1, playing(&[id::MINING_VILLAGE]));
    }

    /// Under a Throne Room a copy kept the first time may be trashed the second time.
    #[test]
    fn under_a_throne_room_either_play_may_trash_it() {
        for (answers, coins) in [([0, 0], 0), ([0, 1], 2)] {
            let mut g = hosted(Host::Throne, id::MINING_VILLAGE, &[], &[]);
            answers.iter().for_each(|&m| g.step(Choice::Mode(m)));
            let trashed = g.count(Loc::Trash, id::MINING_VILLAGE);
            assert_eq!((g.coins(), u16::from(trashed), g.actions()), (coins, coins / 2, 4), "{answers:?}");
        }
    }

    #[test]
    fn with_no_card_to_draw_it_gives_the_rest() {
        let mut g = Game::new(&["Mining Village"]);
        g.arrange(P0, &[id::MINING_VILLAGE], &[], &[], &[]);
        g.action_phase();
        g.play(id::MINING_VILLAGE);
        g.step(Choice::Mode(1));
        assert_eq!((g.size(Loc::Hand(P0)), g.coins()), (0, 2));
    }
}
