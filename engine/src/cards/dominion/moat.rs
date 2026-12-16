use crate::card::prelude::*;

pub(crate) struct Moat;

impl Behavior for Moat {
    const ID: CardId = id::MOAT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] = &[Trigger {
        when: When::AttackPlayed,
        live: Live::Hand,
        optional: true,
        fire: react,
    }];
}

fn play(h: Hook<'_, Moat>, me: Me) {
    h.plan().draw(me.owner(), 2);
}

/// Shown from hand in reply to another player's Attack, ahead of that Attack's effects.
fn react(h: Hook<'_, Moat>, f: Fired) {
    let Some(moat) = f.card() else { return };
    let mut p = h.plan();
    p.reveal(f.player, moat);
    if let Some(attack) = f.attack {
        p.unaffected(f.player, attack);
    }
}

frames!(Moat => enum Frame {});
