//! Three coins and a Buy; from hand a Moat's answer to another player's Attack (DomPlunder p.10).

use crate::card::prelude::*;

pub(crate) struct Shield;

impl Behavior for Shield {
    const ID: CardId = id::SHIELD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::AttackPlayed, live: Live::Hand, optional: true, fire: react }];
}

fn play(h: Hook<'_, Shield>, _me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.add_buys(1);
}

/// It stays in hand and answers each play of an Attack anew, as Moat does (Q-0013).
fn react(h: Hook<'_, Shield>, f: Fired) {
    let Some(shield) = f.card() else { return };
    let mut p = h.plan();
    p.reveal(f.player, shield);
    if let Some(attack) = f.attack {
        p.unaffected(f.player, attack);
    }
}

frames!(Shield => enum Frame {});
