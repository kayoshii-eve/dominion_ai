//! A Gold. Every other player gains a Curse, and draws a card when one was gained
//! (CornucopiaGuilds-2024 p.7).

use crate::card::prelude::*;

pub(crate) struct Soothsayer;

impl Behavior for Soothsayer {
    const ID: CardId = id::SOOTHSAYER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Soothsayer>, me: Me) {
    let gold = h.state().slot_of(id::GOLD);
    let mut p = h.plan();
    if let Some(gold) = gold {
        p.gain(me.owner(), gold, GainTo::Discard);
    }
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Soothsayer> for Hit {
    fn hit(self, h: Hook<'_, Soothsayer>, _attacker: Me, victim: Player) {
        if let Some(curse) = h.state().slot_of(id::CURSE) {
            h.plan().gain(victim, curse, GainTo::Discard).after(Cursed { victim });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Cursed {
    victim: Player,
}

impl After<Soothsayer> for Cursed {
    fn resume(self, h: Hook<'_, Soothsayer>, did: Outcome) {
        if did.moved > 0 {
            h.plan().draw(self.victim, 1);
        }
    }
}

frames!(Soothsayer => enum Frame {
    then Each(EachOther<Hit>),
    after Cursed(Cursed),
});
holds!(Hit {});
holds!(Cursed { victim });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Soothsayer", "Throne Room", "Royal Carriage", "Overlord", "Moat"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, &[id::COPPER; 3], &[id::GOLD, id::SILVER, id::ESTATE], &[], &[]);
        g.action_phase();
        g
    }

    /// Player 1's Curses and hand size.
    fn hit(g: &Game) -> (u8, u16) {
        (g.count(Loc::Discard(P1), id::CURSE), g.size(Loc::Hand(P1)))
    }

    /// CornucopiaGuilds-2024 p.7: a Gold; a Curse and a card for the other player.
    #[test]
    fn gains_a_gold_and_curses() {
        let mut g = ready(&[id::SOOTHSAYER]);
        g.play(id::SOOTHSAYER);
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), hit(&g)), (1, (1, 4)));
        assert_eq!(g.seen(P0, Loc::Hand(P1), id::GOLD), 0);
    }

    #[test]
    fn with_no_curse_nobody_draws_and_with_no_gold_it_still_attacks() {
        let mut g = ready(&[id::SOOTHSAYER]);
        g.drain(id::CURSE, 10);
        g.play(id::SOOTHSAYER);
        assert_eq!(hit(&g), (0, 3));

        let mut g = ready(&[id::SOOTHSAYER]);
        g.drain(id::GOLD, 29);
        g.play(id::SOOTHSAYER);
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), hit(&g)), (0, (1, 4)));
    }

    /// The Curse just gained is shuffled into the deck the draw comes from.
    #[test]
    fn the_draw_may_shuffle() {
        let mut g = ready(&[id::SOOTHSAYER]);
        g.arrange(P1, &[], &[], &[], &[]);
        g.play(id::SOOTHSAYER);
        assert_eq!((g.count(Loc::Hand(P1), id::CURSE), g.size(Loc::Discard(P1))), (1, 0));
    }

    #[test]
    fn moat_stops_it() {
        let mut g = ready(&[id::SOOTHSAYER]);
        g.arrange(P1, &[id::MOAT], &[id::ESTATE], &[], &[]);
        g.play(id::SOOTHSAYER);
        g.step(card(id::MOAT));
        if g.asks().map(|a| a.0) == Some(P1) {
            g.step(Choice::Stop);
        }
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), hit(&g)), (1, (0, 1)));
    }

    #[test]
    fn under_throne_room_overlord_and_royal_carriage() {
        let mut g = ready(&[id::THRONE_ROOM, id::SOOTHSAYER]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SOOTHSAYER));
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), hit(&g)), (2, (2, 5)));

        for (by, g) in commanded(id::SOOTHSAYER, &[], &[]) {
            assert_eq!(
                (g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Discard(P1), id::CURSE)),
                (1, 1),
                "{}",
                by.name()
            );
        }

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::SOOTHSAYER], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::SOOTHSAYER);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Discard(P1), id::CURSE)), (2, 2));
    }

    /// The possessor gains the Gold, and is the other player: the Curse and the draw are theirs.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = possessed(&PILES, &[id::SOOTHSAYER], &[id::COPPER; 6]);
        let held = (g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Discard(P0), id::CURSE), g.size(Loc::Hand(P0)));
        g.play(id::SOOTHSAYER);
        let now = (g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Discard(P0), id::CURSE), g.size(Loc::Hand(P0)));
        assert_eq!(now, (held.0 + 1, held.1 + 1, held.2 + 1));
    }
}
