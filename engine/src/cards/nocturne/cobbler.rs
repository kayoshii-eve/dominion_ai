//! At the start of the next turn, a card costing up to four coins is gained to the hand
//! (Dominion-Nocturne-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct Cobbler;

impl Behavior for Cobbler {
    const ID: CardId = id::COBBLER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Cobbler>, me: Me) {
    h.plan().at_next_turn(me, NextTurn);
}

/// `f.player` is the Cobbler's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Cobbler> for NextTurn {
    fn resume(self, h: Hook<'_, Cobbler>, f: Fired) {
        h.plan().ask(Gain { owner: f.player });
    }
}

/// Required: with no such card the decision has no legal choice and ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gain {
    owner: Player,
}

impl Decide<Cobbler> for Gain {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Cobbler>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Hand);
    }
}

frames!(Cobbler => enum Frame {
    later NextTurn(NextTurn),
    ask Gain(Gain),
});
holds!(NextTurn {});
holds!(Gain { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    const COPPERS: [CardId; 16] = [id::COPPER; 16];

    const COBBLER: CardId = id::COBBLER;
    const GAIN: Asker = Asker::Card(id::COBBLER);
    const STEP: u8 = 1;

    /// P0 has played Cobblers from `hand` in its Night, and the game is at its next turn's gain.
    fn at_its_next_turn(mut g: Game, hand: &[CardId]) -> Game {
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Night);
        for _ in 0..g.count(Loc::Hand(P0), COBBLER) {
            g.play(COBBLER);
        }
        for _ in 0..40 {
            if g.asks() == Some((P0, GAIN, STEP)) {
                return g;
            }
            let legal = g.legal();
            g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
        panic!("no gain");
    }

    /// Dominion-Nocturne-Rules p.5: at the start of the next turn, a card costing up to four coins
    /// to the hand, required. A Potion in the cost rules a card out.
    #[test]
    fn next_turn_a_card_of_four_or_less_to_the_hand() {
        let mut g = at_its_next_turn(Game::new(&["Cobbler", "Smithy", "Transmute"]), &[COBBLER]);
        assert_eq!(g.count(Loc::InPlay(P0), COBBLER), 1);
        let offered = g.legal();
        assert!(!offered.contains(&Choice::Stop) && !offered.contains(&card(id::TRANSMUTE)));
        assert!(!offered.contains(&card(id::GOLD)) && !offered.contains(&card(COBBLER)));
        g.step(card(id::SMITHY));
        assert_eq!(g.count(Loc::Hand(P0), id::SMITHY), 1);
    }

    #[test]
    fn two_cobblers_gain_twice() {
        let mut g = at_its_next_turn(Game::new(&["Cobbler", "Smithy"]), &[COBBLER, COBBLER]);
        g.step(card(id::SILVER));
        assert_eq!(g.asks(), Some((P0, GAIN, STEP)));
        g.step(card(id::SILVER));
        assert_eq!(g.count(Loc::Hand(P0), id::SILVER), 2);
    }

    #[test]
    fn under_possession_the_possessor_gains() {
        let mut g = possessed(&["Cobbler"], &[COBBLER], &[id::COPPER; 16]);
        g.until(P1, Phase::Night);
        g.play(COBBLER);
        for _ in 0..80 {
            if g.asks() == Some((P1, GAIN, STEP)) {
                break;
            }
            let legal = g.legal();
            g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
        g.step(card(id::SILVER));
        assert_eq!(g.count(Loc::Hand(P1), id::SILVER), 1, "its own turn by then");
    }
}
