//! Two coins, and one card at the start of its player's next turn. Until then the first Silver or Gold
//! the other player plays in a turn is trashed; its coins still come (`docs/rules/cards/seaside.md`,
//! Corsair).

use crate::card::prelude::*;

pub(crate) struct Corsair;

impl Behavior for Corsair {
    const ID: CardId = id::CORSAIR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Corsair>, me: Me) {
    let lasts = h.lasts();
    let mut p = h.plan();
    p.add_coins(2);
    if lasts {
        p.attack_others(me, Hit);
    }
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Corsair> for Hit {
    fn hit(self, h: Hook<'_, Corsair>, attacker: Me, _victim: Player) {
        h.plan().each_time_for_others(attacker, When::Played, Silvers);
    }
}

/// In the window before the play's instructions, which run whether the card is still there or not: a
/// Treasure has no window after them, and nothing tells the two orders apart for a Silver or a Gold.
/// Once for any number of Corsairs: the second finds the card gone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Silvers;

impl Later<Corsair> for Silvers {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        let first = [id::SILVER, id::GOLD].map(|c| s.slot_of(c));
        f.play.is_some_and(|p| {
            let k = p.card();
            first.contains(&Some(k))
                && s.count(Loc::InPlay(f.subject), k) > 0
                && first.into_iter().flatten().map(|c| s.played_this_turn(c)).sum::<u8>() == 1
        })
    }

    fn resume(self, h: Hook<'_, Corsair>, f: Fired) {
        if let Some(play) = f.play {
            h.plan().trash(f.subject, play.card(), Loc::InPlay(f.subject));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Corsair> for NextTurn {
    fn resume(self, h: Hook<'_, Corsair>, f: Fired) {
        h.plan().draw(f.player, 1);
    }
}

frames!(Corsair => enum Frame {
    then Each(EachOther<Hit>),
    each Silvers(Silvers),
    later NextTurn(NextTurn),
});
holds!(Hit {});
holds!(Silvers {});
holds!(NextTurn {});
