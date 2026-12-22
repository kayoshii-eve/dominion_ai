use crate::card::prelude::*;

pub(crate) struct Cutpurse;

impl Behavior for Cutpurse {
    const ID: CardId = id::CUTPURSE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Cutpurse>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.attack_others(me, Hit);
}

/// A Copper discarded, or the whole hand shown to prove there is none (Seaside2nd p.4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Cutpurse> for Hit {
    fn hit(self, h: Hook<'_, Cutpurse>, _attacker: Me, victim: Player) {
        let s = h.state();
        let copper = s.slot_of(id::COPPER).filter(|&k| s.count(Loc::Hand(victim), k) > 0);
        let mut p = h.plan();
        match copper {
            Some(copper) => p.discard(victim, copper, Loc::Hand(victim)),
            None => p.reveal_hand(victim),
        };
    }
}

frames!(Cutpurse => enum Frame {
    then Each(EachOther<Hit>),
});
holds!(Hit {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 3] = ["Cutpurse", "Throne Room", "Moat"];

    fn ready(hand: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, theirs, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g
    }

    /// Seaside2nd p.4: two coins, then one Copper of the other hand is discarded.
    #[test]
    fn the_other_player_discards_one_copper() {
        let mut g = ready(&[id::CUTPURSE], &[id::COPPER, id::COPPER, id::ESTATE]);
        g.play(id::CUTPURSE);
        assert_eq!((g.coins(), g.size(Loc::Hand(P1)), g.count(Loc::Discard(P1), id::COPPER)), (2, 2, 1));
    }

    /// Seaside2nd p.4: with no Copper the hand is shown; Throne Room attacks twice and a small
    /// hand gives what it has.
    #[test]
    fn a_hand_with_no_copper_is_revealed() {
        let mut g = ready(&[id::CUTPURSE], &[id::ESTATE, id::DUCHY]);
        g.play(id::CUTPURSE);
        assert_eq!((g.size(Loc::Hand(P1)), g.seen(P0, Loc::Hand(P1), id::DUCHY)), (2, 1));

        let mut g = ready(&[id::THRONE_ROOM, id::CUTPURSE], &[id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::CUTPURSE));
        assert_eq!((g.coins(), g.size(Loc::Hand(P1)), g.count(Loc::Discard(P1), id::COPPER)), (4, 0, 1));
    }

    /// Dominion2nd p.13: a Moat shown keeps the Copper.
    #[test]
    fn a_moat_stops_it() {
        let mut g = ready(&[id::CUTPURSE], &[id::MOAT, id::COPPER]);
        g.play(id::CUTPURSE);
        g.step(card(id::MOAT));
        assert_eq!((g.coins(), g.size(Loc::Hand(P1))), (2, 2));
    }
}
