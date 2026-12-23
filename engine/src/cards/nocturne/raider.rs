//! The other player, holding five cards or more, discards a copy of a card the Raider's player has
//! in play, or else reveals the hand; three coins at the start of the next turn
//! (Dominion-Nocturne-Rules p.7).

use crate::card::prelude::*;

pub(crate) struct Raider;

impl Behavior for Raider {
    const ID: CardId = id::RAIDER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Raider>, me: Me) {
    let mut p = h.plan();
    p.attack_others(me, Hit);
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Raider> for Hit {
    fn hit(self, h: Hook<'_, Raider>, attacker: Me, victim: Player) {
        if h.hand_size(victim) < 5 {
            return;
        }
        let owner = attacker.owner();
        let s = h.state();
        let holds_one = s.any(Loc::Hand(victim), &|c| s.count(Loc::InPlay(owner), c) > 0);
        let mut p = h.plan();
        if holds_one {
            p.ask(Discard { victim, owner });
        } else {
            p.reveal_hand(victim);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    victim: Player,
    owner: Player,
}

impl Decide<Raider> for Discard {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.victim)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.count(Loc::InPlay(self.owner), card) > 0
    }

    fn resume(self, h: Hook<'_, Raider>, card: Slot) {
        h.plan().discard(self.victim, card, Loc::Hand(self.victim));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Raider> for NextTurn {
    fn resume(self, h: Hook<'_, Raider>, _f: Fired) {
        h.plan().add_coins(3);
    }
}

frames!(Raider => enum Frame {
    then Each(EachOther<Hit>),
    ask Discard(Discard),
    later NextTurn(NextTurn),
});
holds!(Hit {});
holds!(Discard { victim, owner });
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    const COPPERS: [CardId; 16] = [id::COPPER; 16];

    const RAIDER: CardId = id::RAIDER;
    const HIT: Asker = Asker::Card(id::RAIDER);

    /// P0 has played Raider at Night after `treasures`, against P1's `theirs`.
    fn raided(treasures: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = Game::new(&["Raider", "Moat"]);
        g.arrange(P0, &[treasures, &[RAIDER]].concat(), &COPPERS, &[], &[]);
        g.arrange(P1, theirs, &COPPERS, &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        for &t in treasures {
            g.play(t);
        }
        g.until(P0, Phase::Night);
        g.play(RAIDER);
        g
    }

    /// Dominion-Nocturne-Rules p.7: with five cards, one of a name in play is discarded, the
    /// victim's choice; the Treasures of the turn and the Raider are in play.
    #[test]
    fn five_cards_discard_a_copy_of_a_card_in_play() {
        let mut g = raided(&[id::SILVER], &[id::SILVER, id::COPPER, RAIDER, id::ESTATE, id::ESTATE]);
        assert_eq!(g.asks(), Some((P1, HIT, 1)));
        assert_eq!(g.legal(), [id::SILVER, RAIDER].map(card), "the Copper is not in play");
        g.step(card(id::SILVER));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Discard(P1), id::SILVER)), (4, 1));
    }

    #[test]
    fn with_no_such_card_the_hand_is_shown_and_four_cards_are_safe() {
        let g = raided(&[], &[id::ESTATE, id::ESTATE, id::COPPER, id::COPPER, id::DUCHY]);
        assert_eq!((g.size(Loc::Hand(P1)), g.known(P0, Loc::Hand(P1))), (5, 5));
        let g = raided(&[id::SILVER], &[id::SILVER; 4]);
        assert_eq!((g.size(Loc::Hand(P1)), g.known(P0, Loc::Hand(P1))), (4, 0));
    }

    #[test]
    fn moat_blocks_it() {
        let mut g = raided(&[id::SILVER], &[id::MOAT, id::SILVER, id::SILVER, id::SILVER, id::SILVER]);
        g.play(id::MOAT);
        g.close(id::MOAT);
        assert_eq!(g.size(Loc::Hand(P1)), 5);
    }

    /// Three coins at the start of the next turn, and the Raider stays until then.
    #[test]
    fn three_coins_next_turn() {
        let mut g = raided(&[], &[id::COPPER; 4]);
        assert_eq!(g.count(Loc::InPlay(P0), RAIDER), 1);
        g.next_turn();
        assert_eq!((g.turn().0, g.coins()), (P0, 3), "the other player's turn passed with the play");
    }

    /// What the victim keeps stays hidden: the worlds differ in a card it keeps.
    #[test]
    fn the_discard_shows_one_card_only() {
        let w = worlds(&["Raider"], id::ESTATE, id::DUCHY, |g, x, y| {
            g.arrange(P0, &[id::RAIDER], &COPPERS, &[], &[]);
            g.arrange(P1, &[x, id::RAIDER, id::COPPER, id::COPPER, id::CURSE], &[y, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
            g.until(P0, Phase::Night);
        });
        alike(P0, w, 1, playing(&[id::RAIDER]));
    }
}
