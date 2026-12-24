use crate::card::prelude::*;

pub(crate) struct Moat;

impl Behavior for Moat {
    const ID: CardId = id::MOAT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::AttackPlayed, live: Live::Hand, optional: true, fire: react }];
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

    /// Goes on in P0's turn until all that is played is done: P1 shows a Moat to each Attack but the
    /// first `unshown`, and P0 does the first choice of `does` whenever it is legal, once each.
    /// How many Attacks opened a window, P1's hand, and the cards of P1's deck trashed.
    fn attacked(g: &mut Game, mut unshown: u8, mut does: Vec<Choice>) -> (u8, u16, u8) {
        let mut windows = 0;
        while !matches!(g.asks(), Some((P0, Asker::Turn(_), 0))) {
            let c = if g.asks() == WINDOW {
                windows += 1;
                if unshown > 0 {
                    Choice::Stop
                } else {
                    card(id::MOAT)
                }
            } else if does.first().is_some_and(|&c| g.legal().contains(&c)) {
                does.remove(0)
            } else if g.legal().contains(&Choice::Stop) {
                Choice::Stop
            } else {
                g.legal()[0]
            };
            unshown -= u8::from(g.asks() == WINDOW && unshown > 0);
            g.step(c);
        }
        assert_eq!(does, [], "each was done");
        (windows, g.size(Loc::Hand(P1)), g.count(Loc::Trash, id::SILVER))
    }

    /// A Moat is shown to a play and holds for it (Dominion2nd p.13), wherever the card played is by
    /// then: sent back to its pile by a Way in its first play under a Throne Room, before the second
    /// play attacks by itself, by the Supply card a Band of Misfits plays, or by the card of the
    /// Mouse. A Militia no Moat was shown to takes two cards, a Swindler one from the deck.
    #[test]
    fn a_moat_holds_for_a_play_whose_card_has_left_play() {
        let horse = Choice::Card(id::WAY_OF_THE_HORSE);
        let mouse = Choice::Card(id::WAY_OF_THE_MOUSE);
        let piles = ["Moat", "Throne Room", "King's Court", "Militia", "Band of Misfits", "Mining Village"];
        let hit = (3, 0);
        let wrong: Vec<_> = [
            (id::THRONE_ROOM, id::MILITIA, "", vec![card(id::MILITIA), horse], 2, hit),
            (id::KINGS_COURT, id::MILITIA, "", vec![card(id::MILITIA), horse], 3, hit),
            (
                id::THRONE_ROOM,
                id::BAND_OF_MISFITS,
                "",
                vec![card(id::BAND_OF_MISFITS), horse, card(id::MILITIA)],
                1,
                hit,
            ),
            (
                id::THRONE_ROOM,
                id::MINING_VILLAGE,
                "Swindler",
                vec![card(id::MINING_VILLAGE), Choice::Mode(1), mouse],
                1,
                (5, 1),
            ),
        ]
        .into_iter()
        .filter_map(|(by, played, aside, does, attacks, (hand, trashed))| {
            let mut g = if aside.is_empty() {
                Game::traits(&piles, &["Way of the Horse"], &[])
            } else {
                Game::mouse(&piles, aside, Rules::default(), 17)
            };
            g.arrange(P0, &[by, played], &[id::GOLD; 9], &[], &[]);
            g.arrange(P1, &P1_HAND, &[id::SILVER, id::COPPER], &[], &[]);
            g.action_phase();
            g.set_actions(2);
            let mut bare = g;
            g.play(by);
            let shown = attacked(&mut g, 0, does.clone());
            bare.play(by);
            let last = attacked(&mut bare, attacks, does);
            let differs = (shown, last) != ((attacks, 5, 0), (attacks, hand, trashed));
            differs.then(|| format!("{} on {}: {shown:?} shown, {last:?} not", by.name(), played.name()))
        })
        .collect();
        assert_eq!(wrong, [""; 0]);
    }

    /// Q-0013: each play is answered by itself. Of an Attack played twice, by any of the cards that do
    /// so, the play a Moat was shown to spares its player and the other one does not.
    #[test]
    fn a_moat_shown_to_one_of_two_plays_answers_that_one() {
        for by in [id::THRONE_ROOM, id::CROWN, id::PROCESSION, id::SPECIALIST] {
            for shown in [0, 1] {
                let mut g = Game::new(&["Moat", "Witch", by.name()]);
                g.arrange(P0, &[by, id::WITCH], &[id::GOLD; 9], &[], &[]);
                g.arrange(P1, &P1_HAND, &[], &[], &[]);
                g.action_phase();
                g.play(by);
                g.step(card(id::WITCH));
                for play in [0, 1] {
                    if (by, play) == (id::SPECIALIST, 1) {
                        g.step(Choice::Mode(0));
                    }
                    assert_eq!(g.asks(), WINDOW, "{} play {play}", by.name());
                    let before = g.count(Loc::Discard(P1), id::CURSE);
                    g.step(if play == shown { card(id::MOAT) } else { Choice::Stop });
                    let cursed = g.count(Loc::Discard(P1), id::CURSE) - before;
                    assert_eq!(cursed, u8::from(play != shown), "{} play {play}, shown to {shown}", by.name());
                }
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
