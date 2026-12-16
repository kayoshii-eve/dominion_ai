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

/// Shown from hand in reply to another player's Attack, ahead of that Attack's effects
/// (Dominion2nd p.13). Each play of an Attack is answered on its own, so an Attack played twice
/// by Throne Room can be answered twice: inferred from p.13 and p.14, which do not name that case
/// (assumption, Q-0013). One window offers each Reaction kind once (assumption, Q-0005).
fn react(h: Hook<'_, Moat>, f: Fired) {
    let Some(moat) = f.card() else { return };
    let mut p = h.plan();
    p.reveal(f.player, moat);
    if let Some(attack) = f.attack {
        p.unaffected(f.player, attack);
    }
}

frames!(Moat => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const ATTACKS: [&str; 5] = ["Moat", "Militia", "Witch", "Bureaucrat", "Bandit"];
    const P1_HAND: [CardId; 5] = [id::MOAT, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];

    /// P0 holds `hand`, P1 holds `p1_hand` over a deck of Silver and Copper; P0 is at its Action
    /// decision.
    fn attack_ready(hand: &[CardId], p1_hand: &[CardId]) -> Game {
        let mut g = Game::new(&ATTACKS);
        g.arrange(P0, hand, &[id::GOLD, id::GOLD, id::GOLD], &[], &[]);
        g.arrange(P1, p1_hand, &[id::SILVER, id::COPPER], &[], &[]);
        g.action_phase();
        g
    }

    /// The other player's reaction window on an Attack: P1 decides, in P0's Action phase.
    const WINDOW: Option<(Player, Asker, u8)> = Some((P1, Asker::Turn(Phase::Action), 1));

    /// Dominion2nd p.13: played on its owner's turn, two cards.
    #[test]
    fn moat_played_draws_two_cards() {
        let mut g = attack_ready(&[id::MOAT], &[id::COPPER]);
        g.play(id::MOAT);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.actions()), (2, 0));
    }

    /// Dominion2nd p.13, p.6: shown ahead of the Attack's effects, it keeps its holder out of
    /// the Attack; it stays in hand; both players have seen it; the attacker still gets what the
    /// Attack gives it.
    #[test]
    fn moat_shown_makes_its_holder_unaffected_and_stays_in_hand() {
        let mut g = attack_ready(&[id::MILITIA], &P1_HAND);
        g.play(id::MILITIA);
        assert_eq!(g.asks(), WINDOW);
        assert_eq!(g.coins(), 0, "the window opens before the Attack's effects");
        assert_eq!(offered(&g.legal()), [None, Some("Moat")]);
        for c in [card(id::COPPER), card(id::ESTATE), Choice::Mode(0)] {
            g.refused(c);
        }
        assert_eq!(g.seen(P0, Loc::Hand(P1), id::MOAT), 0);
        g.step(card(id::MOAT));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Hand(P1), id::MOAT)), (5, 1), "no discard; Moat stays");
        assert_eq!(g.seen(P0, Loc::Hand(P1), id::MOAT), 1, "shown to both");
        assert_eq!(g.coins(), 2, "the attacker's own part is not stopped");
    }

    /// Dominion2nd p.13: Moat against each of the four Attacks of the set, shown and not shown.
    /// Shown, P1's cards do not move; not shown, the Attack reaches P1.
    #[test]
    fn moat_against_each_attack_shown_and_not_shown() {
        for attack in [id::MILITIA, id::WITCH, id::BUREAUCRAT, id::BANDIT] {
            let mut g = attack_ready(&[attack], &P1_HAND);
            let before = [Loc::Hand(P1), Loc::Deck(P1), Loc::Discard(P1)].map(|at| g.size(at));
            g.play(attack);
            assert_eq!(g.asks(), WINDOW, "{}", attack.name());
            let mut shown = g;
            shown.step(card(id::MOAT));
            let after = [Loc::Hand(P1), Loc::Deck(P1), Loc::Discard(P1)].map(|at| shown.size(at));
            assert_eq!(after, before, "{} with Moat shown", attack.name());
            assert_eq!(shown.count(Loc::Discard(P1), id::CURSE), 0);
            g.step(Choice::Stop);
            match attack {
                a if a == id::MILITIA => assert_eq!(g.asks(), Some((P1, Asker::Card(id::MILITIA), 1))),
                a if a == id::WITCH => assert_eq!(g.count(Loc::Discard(P1), id::CURSE), 1),
                a if a == id::BUREAUCRAT => {
                    assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Deck(P1), id::ESTATE)), (4, 1));
                }
                _ => assert_eq!((g.size(Loc::Deck(P1)), g.count(Loc::Discard(P1), id::COPPER)), (0, 1)),
            }
        }
    }

    /// Assumption (Q-0005): one Attack offers each Reaction kind once, so a second Moat in the
    /// same hand is not offered again; Stop is the only other choice.
    #[test]
    fn two_moats_are_offered_once_to_one_attack() {
        let mut g = attack_ready(&[id::WITCH], &[id::MOAT, id::MOAT, id::COPPER]);
        g.play(id::WITCH);
        assert_eq!(offered(&g.legal()), [None, Some("Moat")]);
        g.step(card(id::MOAT));
        assert_ne!(g.asks(), WINDOW, "the window closed after one Moat");
        assert_eq!(g.count(Loc::Discard(P1), id::CURSE), 0);
    }

    /// Dominion2nd p.13: against several Attacks in a turn, Moat can be shown each time.
    #[test]
    fn moat_answers_each_of_two_attacks_in_a_turn() {
        let mut g = Game::new(&["Moat", "Witch", "Village"]);
        g.arrange(P0, &[id::VILLAGE, id::WITCH, id::WITCH], &[id::GOLD; 5], &[], &[]);
        g.arrange(P1, &P1_HAND, &[], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.play(id::WITCH);
        g.step(card(id::MOAT));
        g.play(id::WITCH);
        assert_eq!(g.asks(), WINDOW, "offered again for the second Attack");
        g.step(card(id::MOAT));
        assert_eq!(g.count(Loc::Discard(P1), id::CURSE), 0);
    }

    /// A non-Attack opens no reaction window.
    #[test]
    fn moat_is_not_offered_against_a_non_attack() {
        let mut g = attack_ready(&[id::MOAT], &P1_HAND);
        g.play(id::MOAT);
        assert_ne!(g.asks().map(|a| a.0), Some(P1));
    }

    /// Dominion2nd p.8, p.13: the cards Moat draws are seen by P0 alone. The worlds swap each
    /// card drawn, at every position, with a card in P0's hand; P1 cannot tell them apart
    /// through P1's next decision.
    #[test]
    fn the_cards_moat_draws_are_hidden_from_the_other_player() {
        alike(P1, drawing(&["Moat"], id::MOAT, 2), 1, playing(&[id::MOAT]));
    }
}
