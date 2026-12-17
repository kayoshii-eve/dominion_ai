//! The player gains a Silver onto the deck. Every other player who holds a Victory card shows
//! one and puts it on top of their deck; one who holds none shows the whole hand. With only one
//! deck card, the put-back card becomes the whole deck (Dominion2nd p.12).

use crate::card::prelude::*;

pub(crate) struct Bureaucrat;

impl Behavior for Bureaucrat {
    const ID: CardId = id::BUREAUCRAT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Bureaucrat>, me: Me) {
    let silver = h.state().slot_of(id::SILVER);
    let mut p = h.plan();
    if let Some(silver) = silver {
        p.gain(me.owner(), silver, GainTo::DeckTop);
    }
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Bureaucrat> for Hit {
    fn hit(self, h: Hook<'_, Bureaucrat>, _attacker: Me, victim: Player) {
        let s = h.state();
        let holds_victory = s.any(Loc::Hand(victim), &|c| s.types_of(c, Whose::Player(victim)).has(Types::VICTORY));
        let mut p = h.plan();
        if holds_victory {
            p.ask(PutBack { victim });
        } else {
            p.reveal_hand(victim);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutBack {
    victim: Player,
}

impl Decide<Bureaucrat> for PutBack {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.victim)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card, Whose::Player(self.victim)).has(Types::VICTORY)
    }

    /// Shown on the way, so the deck position it lands on is seen by both players.
    fn resume(self, h: Hook<'_, Bureaucrat>, card: Slot) {
        h.plan().reveal_topdeck(self.victim, card);
    }
}

frames!(Bureaucrat => enum Frame {
    then Each(EachOther<Hit>),
    ask PutBack(PutBack),
});
holds!(Hit {});
holds!(PutBack { victim });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn bureaucrat_played(p1_hand: &[CardId], p1_top: &[CardId]) -> Game {
        let mut g = Game::new(&["Bureaucrat"]);
        g.arrange(P0, &[id::BUREAUCRAT], &[id::COPPER], &[], &[]);
        g.arrange(P1, p1_hand, p1_top, &[], &[]);
        g.action_phase();
        g.play(id::BUREAUCRAT);
        g
    }

    /// Dominion2nd p.12: a Silver onto the player's deck first; then the other player shows a
    /// Victory card from hand, which goes on top of the deck, both seen by both.
    #[test]
    fn bureaucrat_gains_a_silver_onto_the_deck_and_the_other_player_puts_back_a_victory_card() {
        let mut g = bureaucrat_played(&[id::COPPER, id::ESTATE, id::DUCHY], &[id::GOLD]);
        assert_eq!(g.s.known_top(P0, 0), g.s.slot_of(id::SILVER), "the Silver is on top");
        assert_eq!(g.seen(P1, Loc::Deck(P0), id::SILVER), 1, "a gain is public");
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::BUREAUCRAT), 1)));
        g.step(card(id::DUCHY));
        assert_eq!(g.s.known_top(P1, 0), g.s.slot_of(id::DUCHY));
        assert_eq!((g.seen(P0, Loc::Deck(P1), id::DUCHY), g.size(Loc::Hand(P1))), (1, 2));
    }

    /// The put-back is required and only a Victory card: no Stop, no Copper.
    #[test]
    fn bureaucrat_offers_the_victory_cards_in_hand_only() {
        let g = bureaucrat_played(&[id::COPPER, id::ESTATE, id::DUCHY], &[]);
        assert_eq!(offered(&g.legal()), [Some("Estate"), Some("Duchy")]);
        for c in [Choice::Stop, card(id::COPPER), card(id::PROVINCE), Choice::Mode(0)] {
            g.refused(c);
        }
        g.accepted(&g.legal());
    }

    /// Dominion2nd p.12: a hand without a Victory card is shown whole, and nothing moves; an
    /// empty hand the same, with no decision.
    #[test]
    fn bureaucrat_against_a_hand_lacking_victory_cards_shows_it_whole() {
        let g = bureaucrat_played(&[id::COPPER, id::SILVER, id::SILVER], &[id::GOLD]);
        assert!(g.past_actions(), "no decision");
        assert_eq!((g.seen(P0, Loc::Hand(P1), id::COPPER), g.seen(P0, Loc::Hand(P1), id::SILVER)), (1, 2));
        assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Deck(P1))), (3, 1));
        let g = bureaucrat_played(&[], &[id::GOLD]);
        assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Deck(P1))), (0, 1));
    }

    /// Dominion2nd p.12, p.8: with an empty deck the card put back becomes the whole deck; one
    /// Victory kind is the only choice, which the engine takes.
    #[test]
    fn bureaucrat_onto_an_empty_deck_makes_the_deck() {
        let g = bureaucrat_played(&[id::ESTATE, id::COPPER], &[]);
        assert_eq!((g.size(Loc::Deck(P1)), g.count(Loc::Deck(P1), id::ESTATE)), (1, 1));
    }

    /// An empty Silver pile: no Silver, and the Attack goes on.
    #[test]
    fn bureaucrat_with_no_silver_left_still_attacks() {
        let mut g = Game::new(&["Bureaucrat"]);
        g.drain(id::SILVER, 40);
        g.arrange(P0, &[id::BUREAUCRAT], &[], &[], &[]);
        g.arrange(P1, &[id::ESTATE], &[], &[], &[]);
        g.action_phase();
        g.play(id::BUREAUCRAT);
        assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Deck(P1))), (0, 1));
    }
}
