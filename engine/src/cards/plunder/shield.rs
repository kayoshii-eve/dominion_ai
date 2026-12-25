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

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const C: CardId = id::COPPER;

    /// DomPlunder p.10: shown from hand it answers each play of an Attack, a Sword's too, and stays.
    #[test]
    fn it_answers_an_attack_from_the_hand() {
        for attack in [id::MILITIA, id::SWORD] {
            let mut g = Game::loots(&["Militia"], &[]);
            g.arrange(P0, &[attack], &[C; 6], &[], &[]);
            g.arrange(P1, &[id::SHIELD, C, C, C, C], &[C; 6], &[], &[]);
            g.action_phase();
            if attack == id::SWORD {
                g.until(P0, Phase::Treasure);
            }
            g.play(attack);
            assert_eq!(g.legal(), [Choice::Stop, card(id::SHIELD)]);
            let mut declined = g;
            g.step(card(id::SHIELD));
            assert_eq!((g.size(Loc::Hand(P1)), g.seen(P0, Loc::Hand(P1), id::SHIELD)), (5, 1));
            assert_eq!(g.actor(), Some(P0), "the Attack did nothing to P1");
            declined.step(Choice::Stop);
            assert_eq!(declined.actor(), Some(P1), "{}: P1 discards", attack.name());
        }
    }

    /// Three coins and a Buy.
    #[test]
    fn it_pays() {
        let mut g = Game::at_treasures(&[], &[id::SHIELD], &[C; 5]);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.buys()), (3, 2));
    }
}
