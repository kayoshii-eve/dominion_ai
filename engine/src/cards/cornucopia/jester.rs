//! Two coins. Every other player discards the top card of their deck: a Victory card brings
//! them a Curse; otherwise the player of Jester chooses who of the two gains a copy from the
//! Supply (CornucopiaGuilds-2024 p.6). With no copy to gain, nobody is asked.

use crate::card::prelude::*;

pub(crate) struct Jester;

impl Behavior for Jester {
    const ID: CardId = id::JESTER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Jester>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Jester> for Hit {
    fn hit(self, h: Hook<'_, Jester>, attacker: Me, victim: Player) {
        h.plan().discard_from_deck(victim, 0).after(Flipped { owner: attacker.owner(), victim });
    }
}

/// Receives the discarded card; nothing when the deck and discard pile were both empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Flipped {
    owner: Player,
    victim: Player,
}

impl After<Jester> for Flipped {
    fn resume(self, h: Hook<'_, Jester>, did: Outcome) {
        let Flipped { owner, victim } = self;
        let Some(card) = did.card else { return };
        let s = h.state();
        if s.types_of(card).has(Types::VICTORY) {
            if let Some(curse) = s.slot_of(id::CURSE) {
                h.plan().gain(victim, curse, GainTo::Discard);
            }
        } else if s.in_supply(card) && s.count(Loc::Supply, card) > 0 {
            h.plan().ask(Who { owner, victim, card });
        }
    }
}

modes!(
    pub(crate) enum Side {
        Theirs,
        Mine,
    }
);

/// `card` is the discarded card, public.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Who {
    owner: Player,
    victim: Player,
    card: Slot,
}

impl Decide<Jester> for Who {
    type Answer = Side;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Jester>, a: Side) {
        let to = match a {
            Side::Theirs => self.victim,
            Side::Mine => self.owner,
        };
        h.plan().gain(to, self.card, GainTo::Discard);
    }
}

frames!(Jester => enum Frame {
    then Each(EachOther<Hit>),
    after Flipped(Flipped),
    ask Who(Who),
});
holds!(Hit {});
holds!(Flipped { owner, victim });
holds!(Who { owner, victim } cards { card });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Jester", "Throne Room", "Royal Carriage", "Overlord", "Moat", "Village"];

    const THEIRS: Choice = Choice::Mode(0);
    const MINE: Choice = Choice::Mode(1);

    fn ready(theirs: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::JESTER], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, &[id::COPPER; 5], theirs, &[], discard);
        g.action_phase();
        g
    }

    fn gained(g: &Game, c: CardId) -> (u8, u8) {
        (g.count(Loc::Discard(P0), c), g.count(Loc::Discard(P1), c))
    }

    /// CornucopiaGuilds-2024 p.6: two coins; a Victory card brings a Curse.
    #[test]
    fn a_victory_card_brings_a_curse() {
        let mut g = ready(&[id::ESTATE], &[]);
        g.play(id::JESTER);
        assert_eq!((g.coins(), gained(&g, id::CURSE), gained(&g, id::ESTATE)), (2, (0, 1), (0, 1)));

        let mut g = ready(&[id::ESTATE], &[]);
        g.drain(id::CURSE, 10);
        g.play(id::JESTER);
        assert_eq!((gained(&g, id::CURSE), g.past_actions()), ((0, 0), true));
    }

    #[test]
    fn otherwise_its_player_picks_who_gains_a_copy() {
        for (pick, want) in [(MINE, (1, 1)), (THEIRS, (0, 2))] {
            let mut g = ready(&[id::SILVER], &[]);
            g.play(id::JESTER);
            assert_eq!(g.asks(), Some((P0, Asker::Card(id::JESTER), 2)));
            g.step(pick);
            assert_eq!(gained(&g, id::SILVER), want, "{pick:?}");
        }
    }

    #[test]
    fn with_no_copy_in_the_supply_nobody_gains() {
        let mut g = ready(&[id::VILLAGE], &[]);
        g.drain(id::VILLAGE, 9);
        g.play(id::JESTER);
        assert_eq!((gained(&g, id::VILLAGE), g.past_actions()), ((0, 1), true));
    }

    #[test]
    fn a_shuffle_and_no_cards() {
        let mut g = ready(&[], &[]);
        g.arrange(P1, &[], &[], &[], &[id::GOLD]);
        g.play(id::JESTER);
        g.step(MINE);
        assert_eq!((gained(&g, id::GOLD), g.coins()), ((1, 1), 2));

        let mut g = ready(&[], &[]);
        g.arrange(P1, &[], &[], &[], &[]);
        g.play(id::JESTER);
        assert_eq!((g.size(Loc::Discard(P1)), g.coins()), (0, 2));
    }

    #[test]
    fn moat_stops_it() {
        let mut g = ready(&[id::ESTATE], &[]);
        g.arrange(P1, &[id::MOAT], &[id::ESTATE], &[], &[]);
        g.play(id::JESTER);
        g.step(card(id::MOAT));
        if g.asks().map(|a| a.0) == Some(P1) {
            g.step(Choice::Stop);
        }
        assert_eq!((g.size(Loc::Discard(P1)), g.coins()), (0, 2));
    }

    #[test]
    fn under_throne_room_overlord_and_royal_carriage() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::THRONE_ROOM, id::JESTER], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, &[], &[id::ESTATE, id::SILVER], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::JESTER));
        g.step(MINE);
        assert_eq!((g.coins(), gained(&g, id::CURSE), gained(&g, id::SILVER)), (4, (0, 1), (1, 1)));

        for (by, mut g) in commanded(id::JESTER, &[], &[]) {
            assert_eq!(g.coins(), 2, "{}", by.name());
            if g.asks().map(|a| a.1) == Some(Asker::Card(id::JESTER)) {
                g.step(MINE);
            }
        }

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::JESTER], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, &[], &[id::ESTATE, id::ESTATE], &[], &[]);
        g.action_phase();
        g.play(id::JESTER);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.coins(), gained(&g, id::CURSE)), (4, (0, 2)));
    }

    /// The possessor picks, and what the Jester's player would gain goes to the possessor too.
    #[test]
    fn in_a_possessed_turn_both_picks_reach_the_possessor() {
        for pick in [MINE, THEIRS] {
            let mut g = possessed(&PILES, &[id::JESTER], &[id::COPPER; 6]);
            g.arrange(P0, &[], &[id::SILVER], &[], &[]);
            g.play(id::JESTER);
            assert_eq!(g.actor(), Some(P0));
            g.step(pick);
            assert_eq!(gained(&g, id::SILVER), (2, 0), "{pick:?}");
        }
    }

    #[test]
    fn the_other_cards_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::VILLAGE, |g, x, y| {
            g.arrange(P0, &[id::JESTER], &[id::COPPER; 6], &[], &[]);
            g.arrange(P1, &[], &[id::SILVER, x, y, id::COPPER, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
        });
        alike(P0, w, 1, playing(&[id::JESTER]));
    }

    #[test]
    fn the_victims_hand_is_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = [id::COPPER; 16];
            top[12] = y;
            g.arrange(P0, &[id::JESTER], &[id::COPPER; 16], &[], &[]);
            g.arrange(P1, &[x, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &top, &[], &[]);
            g.action_phase();
        });
        alike(P0, w, 0, playing(&[id::JESTER]));
    }
}
