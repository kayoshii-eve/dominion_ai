//! Two coins; with an odd number of Idols in play the next Boon, with an even one a Curse for the
//! other player. An Attack on either side (Dominion-Nocturne-Rules p.7).

use crate::card::prelude::*;

pub(crate) struct Idol;

impl Behavior for Idol {
    const ID: CardId = id::IDOL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
    /// The Swamp's Gift gains from this pile.
    const COMPANIONS: &'static [Companion] = &[Companion::Pile(id::WILL_O_WISP)];
}

fn play(h: Hook<'_, Idol>, me: Me) {
    let odd = h.state().count(Loc::InPlay(me.owner()), me.card()) % 2 == 1;
    let mut p = h.plan();
    p.add_coins(2);
    if odd {
        p.receive_boon(me.owner());
    } else {
        p.attack_others(me, Hit);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Idol> for Hit {
    fn hit(self, h: Hook<'_, Idol>, _attacker: Me, victim: Player) {
        let Some(curse) = h.state().slot_of(id::CURSE) else { return };
        h.plan().gain(victim, curse, GainTo::Discard);
    }
}

frames!(Idol => enum Frame {
    then Each(EachOther<Hit>),
});
holds!(Hit {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Takes every card of the pile.
    fn empty(g: &mut Game, c: CardId) {
        let n = g.count(Loc::Supply, c);
        g.drain(c, n);
    }
    const COPPERS: [CardId; 16] = [id::COPPER; 16];

    /// P0 holds `hand` over Coppers, at its Action decision.
    fn with(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    const IDOL: CardId = id::IDOL;

    /// P0 at its Treasure decision with `n` Idols.
    fn treasures(n: usize) -> Game {
        let mut g = with(&["Idol", "Moat"], &[vec![IDOL; n], vec![id::COPPER]].concat());
        g.until(P0, Phase::Treasure);
        g.set_boons(&[id::THE_SEAS_GIFT], &[]);
        g
    }

    /// Dominion-Nocturne-Rules p.7: two coins; the first Idol in play brings a Boon, the second a
    /// Curse for the other player.
    #[test]
    fn a_boon_and_then_a_curse() {
        let mut g = treasures(2);
        assert!(!g.legal().contains(&Choice::Mode(0)) || g.legal().contains(&card(IDOL)));
        g.play(IDOL);
        assert_eq!(
            (g.coins(), g.boon_discard(), g.count(Loc::Discard(P1), id::CURSE)),
            (2, vec![id::THE_SEAS_GIFT], 0)
        );
        g.play(IDOL);
        assert_eq!((g.coins(), g.boon_discard().len(), g.count(Loc::Discard(P1), id::CURSE)), (4, 1, 1));
    }

    #[test]
    fn play_all_leaves_the_idol() {
        let mut g = treasures(1);
        g.step(Choice::Mode(0));
        assert_eq!((g.count(Loc::Hand(P0), IDOL), g.coins()), (1, 1));
    }

    #[test]
    fn moat_and_an_empty_curse_pile_stop_the_curse() {
        let mut g = Game::new(&["Idol", "Moat"]);
        g.arrange(P0, &[IDOL, IDOL], &COPPERS, &[], &[]);
        g.arrange(P1, &[id::MOAT], &COPPERS, &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.set_boons(&[id::THE_SEAS_GIFT], &[]);
        for _ in 0..2 {
            g.play(IDOL);
            g.play(id::MOAT);
            g.close(id::MOAT);
        }
        assert_eq!((g.size(Loc::Discard(P1)), g.coins()), (0, 4));
        let mut g = treasures(2);
        empty(&mut g, id::CURSE);
        g.play(IDOL);
        g.play(IDOL);
        assert_eq!(g.size(Loc::Discard(P1)), 0);
    }

    #[test]
    fn a_possessed_turn_curses_the_other_player() {
        let mut g = possessed(&["Idol"], &[IDOL, IDOL], &[id::COPPER; 8]);
        g.until(P1, Phase::Treasure);
        g.set_boons(&[id::THE_SEAS_GIFT], &[]);
        g.play(IDOL);
        g.play(IDOL);
        assert_eq!(g.count(Loc::Discard(P0), id::CURSE), 1);
    }
}
