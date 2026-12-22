//! Playable in the Action phase or at Night. In the Action phase, three cards. At Night, one
//! Hex is turned over and every other player it is not blocked for follows that same Hex
//! (Dominion-Nocturne-Rules p.3, p.8). It is an Attack in either phase, so the reaction window
//! opens when it is played.

use crate::card::prelude::*;

pub(crate) struct Werewolf;

impl Behavior for Werewolf {
    const ID: CardId = id::WEREWOLF;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Werewolf>, me: Me) {
    let night = h.state().phase() == Phase::Night;
    let mut p = h.plan();
    if night {
        p.hex_others(me);
    } else {
        p.draw(me.owner(), 3);
    }
}

frames!(Werewolf => enum Frame {});

/// Werewolf's own tests, and those of the Hexes and the States, which every game reaches through it.
#[cfg(test)]
mod tests {
    use crate::ids::{StateCard, HEXES};
    use crate::observe::{Position, Zone};
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::turn::Step;
    use crate::view::Entry;

    const WOLF: [CardId; 1] = [id::WEREWOLF];
    const COPPERS: [CardId; 9] = [id::COPPER; 9];
    /// Five cards of which none is an Action or a Treasure.
    const GREEN: [CardId; 5] = [id::ESTATE, id::ESTATE, id::ESTATE, id::DUCHY, id::CURSE];

    fn hex(c: CardId) -> Asker {
        Asker::Card(c)
    }

    /// P0 at the Night decision with `mine`, the Hex deck `hexes`, and P1's zones.
    fn at_night(g: Game, hexes: &[CardId], mine: &[CardId], theirs: [&[CardId]; 3]) -> Game {
        let mut g = g;
        g.arrange(P0, mine, &COPPERS, &[], &[]);
        g.arrange(P1, theirs[0], theirs[1], &[], theirs[2]);
        g.set_hexes(hexes);
        g.action_phase();
        g.until(P0, Phase::Night);
        g
    }

    /// P1 has followed `hexed` as far as it asks nothing, P1's hand, deck top and discard pile
    /// being `theirs`.
    fn follows(hexed: CardId, theirs: [&[CardId]; 3]) -> Game {
        follows_in(Game::new(&["Werewolf"]), hexed, theirs)
    }

    fn follows_in(g: Game, hexed: CardId, theirs: [&[CardId]; 3]) -> Game {
        let mut g = at_night(g, &[hexed], &[id::WEREWOLF, id::WEREWOLF], theirs);
        g.play(id::WEREWOLF);
        g
    }

    fn zones(g: &Game, p: Player) -> [u16; 3] {
        [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p)].map(|at| g.size(at))
    }

    /// Dominion-Nocturne-Rules p.3: a Doom card brings the twelve Hexes, shuffled, and nobody
    /// holds a State; a game without one has none.
    #[test]
    fn setup_brings_the_twelve_hexes_for_a_doom_card_only() {
        let g = Game::new(&["Werewolf"]);
        assert_eq!((g.hex_deck().len(), g.hex_discard().len()), (12, 0));
        assert!([P0, P1].iter().all(|&p| g.states(p).is_empty()));
        assert!(Game::new(&["Druid"]).hex_deck().is_empty());
    }

    /// Dominion-Nocturne-Rules p.8: three cards and an Action used in the Action phase; at Night
    /// one Hex for the other player and no Action. What it does follows the phase.
    #[test]
    fn werewolf_draws_by_day_and_hexes_by_night() {
        let mut g = Game::new(&["Werewolf"]);
        g.arrange(P0, &WOLF, &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::WEREWOLF);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.hex_deck().len()), (3, 0, 12));
        let g = follows(id::PLAGUE, [&GREEN, &COPPERS, &[]]);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 1));
        assert_eq!((g.count(Loc::Hand(P1), id::CURSE), g.hex_discard().len()), (2, 12));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Night), 0)), "as many as the player likes");
    }

    /// Dominion-Nocturne-Rules p.3: at Night only Night cards from the hand; no Treasure and no
    /// purchase, and Debt can still be paid (Q-0021). A game without a Night card has no Night.
    #[test]
    fn nothing_is_bought_and_no_treasure_played_at_night() {
        let mut g = Game::new(&["Werewolf", "Village"]);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::WEREWOLF, id::VILLAGE], &COPPERS, &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::GOLD);
        g.until(P0, Phase::Night);
        assert_eq!((g.legal(), g.coins(), g.buys()), (vec![Choice::Stop, card(id::WEREWOLF)], 3, 1));
        for c in [id::GOLD, id::VILLAGE, id::SILVER] {
            g.refused(card(c));
        }
        g.set_debt(P0, 2);
        assert!(g.legal().contains(&Choice::PAY_DEBT));
        g.step(Choice::PAY_DEBT);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Night), 0)));
    }

    /// One Hex a play, and the deck used up is the discard pile shuffled, without the Hex being
    /// followed (Dominion-Nocturne-Rules p.3). Two Werewolves in one Night turn over two.
    #[test]
    fn two_werewolves_in_one_night_and_the_deck_shuffled_again() {
        let mut g =
            at_night(Game::new(&["Werewolf"]), &[id::POVERTY], &[id::WEREWOLF, id::WEREWOLF], [&GREEN, &COPPERS, &[]]);
        g.play(id::WEREWOLF);
        assert_eq!(g.asks(), Some((P1, hex(id::POVERTY), 0)));
        assert_eq!((g.hex_deck().len(), g.hex_discard().len()), (0, 11), "followed: in neither pile");
        g.step(card(id::ESTATE));
        g.step(card(id::ESTATE));
        assert_eq!(g.hex_discard().len(), 12);
        assert_eq!(g.s.observe(P1).hex_discard().count(), 12);
        g.play(id::WEREWOLF);
        let turned = 12 - g.hex_deck().len();
        assert_eq!(turned, 1, "the second Hex comes from the pile shuffled");
    }

    /// The Hex step for one receiver, which no accepted card uses yet: the next Hex, followed by
    /// that player alone, then discarded; public in both logs.
    #[test]
    fn one_player_receives_the_next_hex_and_it_is_discarded() {
        const NEXT: Step = Step::ReceiveHex { player: P0, hex: None };
        let mut g = Game::new(&["Werewolf"]);
        g.arrange(P0, &GREEN, &COPPERS, &[], &[]);
        g.set_hexes(&[id::GREED]);
        for viewer in [P0, P1] {
            let log = g.log_of(NEXT, viewer);
            assert!(log.contains(&Entry::Received { player: P0, fate: id::GREED }), "{log:?}");
        }
        g.run_steps(&[NEXT]);
        assert_eq!((g.size(Loc::Deck(P0)), g.hex_deck().len(), g.hex_discard().len()), (10, 0, 12));
        g.run_steps(&[NEXT]);
        assert_eq!(g.hex_deck().len(), 11, "the discard pile shuffled");
    }

    /// Moat is shown before the Hex is turned over, which it is all the same, for nobody
    /// (the Japanese Dominion wiki's pages for Hexes and Werewolf). By day it can be shown too.
    #[test]
    fn moat_comes_before_the_hex_which_is_turned_over_for_nobody() {
        let theirs = [id::MOAT, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE];
        let g = Game::new(&["Werewolf", "Moat"]);
        let mut g = at_night(g, &[id::PLAGUE, id::GREED], &WOLF, [&theirs, &COPPERS, &[]]);
        g.play(id::WEREWOLF);
        assert_eq!((g.asks(), g.hex_deck().len()), (Some((P1, Asker::Turn(Phase::Night), 1)), 2));
        let mut shown = g;
        shown.step(card(id::MOAT));
        assert_eq!((shown.hex_deck().len(), shown.hex_discard().len()), (1, 11));
        assert_eq!(zones(&shown, P1), [5, 9, 0]);
        g.step(Choice::Stop);
        assert_eq!(zones(&g, P1).iter().sum::<u16>(), 15, "Plague or Greed: one card more");

        let mut g = Game::new(&["Werewolf", "Moat"]);
        g.arrange(P0, &WOLF, &COPPERS, &[], &[]);
        g.arrange(P1, &theirs, &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::WEREWOLF);
        assert_eq!((g.asks(), g.size(Loc::Hand(P0))), (Some((P1, Asker::Turn(Phase::Action), 1)), 0));
        g.step(card(id::MOAT));
        assert_eq!(g.size(Loc::Hand(P0)), 3, "the draw is not stopped");
    }

    /// P0's observation holds `hand` and `discard`, each card with its number, and nothing else of
    /// P1's hand and discard pile; of P1's deck it holds `top`, from the top down, and no other
    /// position.
    fn assert_knows(g: &Game, hand: &[(CardId, u8)], top: &[CardId], discard: &[(CardId, u8)], of: &str) {
        let seen = g.s.observe(P0);
        for (zone, at, want) in [(Zone::Hand(P1), Loc::Hand(P1), hand), (Zone::Discard(P1), Loc::Discard(P1), discard)]
        {
            for &(c, n) in want {
                assert_eq!(seen.known(zone, c), n, "{of}: {} in {at:?}", c.name());
            }
            let all: u16 = want.iter().map(|&(_, n)| u16::from(n)).sum();
            assert_eq!(g.known(P0, at), all, "{of}: known in {at:?}");
        }
        let positions: Vec<_> = (0..g.size(Loc::Deck(P1)))
            .filter_map(|i| match seen.deck_position(P1, i) {
                Some(Position::Known(c)) => Some((i, c)),
                _ => None,
            })
            .collect();
        assert_eq!(positions, (0..).zip(top.iter().copied()).collect::<Vec<_>>(), "{of}: the deck");
        assert_eq!(g.known(P0, Loc::Deck(P1)), top.len() as u16, "{of}: known in the deck");
    }

    /// What P0 knows of P1's cards once P1 has followed each Hex, nothing of them known before:
    /// what the Hex moves or shows in the open, and no other card. Where P1 decides, every answer.
    #[test]
    fn each_hex_shows_the_other_player_only_what_it_moves_in_the_open() {
        // Three Silvers: a hand shown before one or two cards leave it would still be known after.
        let hand = [id::SILVER, id::SILVER, id::SILVER, id::VILLAGE, id::ESTATE];
        let deck = [id::GOLD, id::COPPER, id::VILLAGE, id::COPPER, id::ESTATE, id::DUCHY];
        for hexed in HEXES {
            let g = Game::new(&["Werewolf", "Village"]);
            let before = at_night(g, &[hexed], &WOLF, [&hand, &deck, &[]]);
            assert_knows(&before, &[], &[], &[], "before");
            let mut after = before;
            after.play(id::WEREWOLF);
            for g in after.every_end(Asker::Card(hexed)) {
                let top = || [(g.top_of_discard(P1).expect("a card on the discard pile"), 1)];
                let of = hexed.name();
                match hexed {
                    // Two Coppers back on the deck, and of the pile the deck made its top card before
                    // they left and the one after, no card that lay on top between them.
                    id::BAD_OMENS => {
                        let tops = [id::GOLD, id::VILLAGE, id::ESTATE, id::DUCHY];
                        let known = |c| g.s.observe(P0).known(Zone::Discard(P1), c);
                        let seen: Vec<_> = tops.into_iter().map(|c| (c, known(c))).filter(|x| x.1 > 0).collect();
                        assert!(seen.contains(&top()[0]) && seen.len() <= 2, "{of}: {seen:?}");
                        assert_knows(&g, &[], &[id::COPPER; 2], &seen, of);
                    }
                    id::DELUSION | id::ENVY | id::MISERY => assert_knows(&g, &[], &[], &[], of),
                    // The Action of the three revealed; the two others are shuffled back.
                    id::FAMINE => assert_knows(&g, &[], &[], &[(id::VILLAGE, 1)], of),
                    // The one card discarded, or the one gained.
                    id::FEAR | id::LOCUSTS | id::POVERTY => assert_knows(&g, &[], &[], &top(), of),
                    id::GREED => assert_knows(&g, &[], &[id::COPPER], &[], of),
                    // The card put back was not shown.
                    id::HAUNTING => assert_knows(&g, &[], &[], &[], of),
                    id::PLAGUE => assert_knows(&g, &[(id::CURSE, 1)], &[], &[], of),
                    // The two revealed before the Village, which is trashed, and not the next.
                    id::WAR => assert_knows(&g, &[], &[], &[(id::GOLD, 1), (id::COPPER, 1)], of),
                    _ => panic!("no expectation for {of}"),
                }
            }
        }
    }

    /// The branches of a Hex that show other cards: the whole pile with fewer than two Coppers,
    /// the whole hand with no Action or Treasure, the Curse for a Copper, and every card revealed
    /// when War finds none to trash.
    #[test]
    fn a_hex_that_finds_nothing_shows_what_it_looked_through() {
        let g = follows(id::BAD_OMENS, [&GREEN, &[id::GOLD, id::COPPER, id::GOLD, id::DUCHY], &[]]);
        assert_knows(&g, &[], &[id::COPPER], &[(id::GOLD, 2), (id::DUCHY, 1)], "Bad Omens");
        let g = follows(id::FEAR, [&GREEN, &COPPERS, &[]]);
        assert_knows(&g, &[(id::ESTATE, 3), (id::DUCHY, 1), (id::CURSE, 1)], &[], &[], "Fear");
        let g = follows(id::LOCUSTS, [&GREEN, &[id::COPPER, id::GOLD], &[]]);
        assert_knows(&g, &[], &[], &[(id::CURSE, 1)], "Locusts");
        let g = follows(id::WAR, [&GREEN, &[id::GOLD, id::COPPER, id::DUCHY], &[]]);
        assert_knows(&g, &[], &[], &[(id::GOLD, 1), (id::COPPER, 1), (id::DUCHY, 1)], "War");
    }

    /// Bad Omens (Dominion-Nocturne-Rules p.10): the deck into the discard pile, two Coppers of it
    /// onto the deck; with fewer, those there are, and the pile shown.
    #[test]
    fn bad_omens_leaves_two_coppers_on_the_deck_or_shows_the_pile() {
        for (coppers, extra) in [(3, &[][..]), (2, &[]), (1, &[]), (0, &[]), (1, &[id::COPPER])] {
            let deck: Vec<CardId> =
                [id::GOLD, id::SILVER, id::DUCHY, id::ESTATE].into_iter().chain(vec![id::COPPER; coppers]).collect();
            let mut g = Game::new(&["Werewolf"]);
            g.arrange(P0, &WOLF, &COPPERS, &[], &[]);
            g.arrange(P1, &GREEN, &deck, &[], extra);
            g.hide_discard(P1);
            g.set_hexes(&[id::BAD_OMENS]);
            g.action_phase();
            g.until(P0, Phase::Night);
            g.play(id::WEREWOLF);
            let (all, on_top) = (coppers + extra.len(), (coppers + extra.len()).min(2));
            assert_eq!(zones(&g, P1), [5, on_top as u16, (4 + all - on_top) as u16], "{all} Coppers");
            assert_eq!(g.known(P0, Loc::Deck(P1)), on_top as u16);
            let shown = g.known(P0, Loc::Discard(P1)) == g.size(Loc::Discard(P1));
            assert_eq!(shown, all < 2, "the pile is shown with fewer than two of {all}");
        }
    }

    /// Delusion and Envy (Dominion-Nocturne-Rules p.10): the State, unless its holder has either
    /// side of it. Both players can hold one.
    #[test]
    fn delusion_and_envy_give_one_state_between_them() {
        let pairs = [(id::DELUSION, StateCard::Deluded), (id::ENVY, StateCard::Envious)];
        for (hexed, state) in pairs {
            let mut g = follows(hexed, [&GREEN, &COPPERS, &[]]);
            assert_eq!((g.states(P0), g.states(P1)), (vec![], vec![state]));
            assert_eq!(g.s.observe(P0).states(P1).collect::<Vec<_>>(), [state]);
            for (other, _) in pairs {
                g.set_hexes(&[other]);
                g.run_steps(&[Step::ReceiveHex { player: P1, hex: None }]);
                assert_eq!(g.states(P1), [state]);
            }
            g.set_hexes(&[hexed]);
            g.run_steps(&[Step::ReceiveHex { player: P0, hex: None }]);
            assert_eq!((g.states(P0), g.states(P1)), (vec![state], vec![state]));
        }
    }

    /// Famine (Dominion-Nocturne-Rules p.10): the Actions of the top three go to the discard pile,
    /// the others into the deck, which is shuffled also when none is left (the Japanese Dominion
    /// wiki's page for Hexes): the place of a card known before is lost.
    #[test]
    fn famine_discards_the_actions_of_three_and_shuffles_the_rest() {
        let top = [id::VILLAGE, id::GOLD, id::VILLAGE, id::SILVER, id::SILVER];
        let g = follows_in(Game::new(&["Werewolf", "Village"]), id::FAMINE, [&GREEN, &top, &[]]);
        assert_eq!((zones(&g, P1), g.count(Loc::Discard(P1), id::VILLAGE)), ([5, 3, 2], 2));
        assert_eq!([P0, P1].map(|p| g.known(p, Loc::Deck(P1))), [0, 0]);
        for (third, left) in [(id::VILLAGE, 2), (id::DUCHY, 3)] {
            let top = [id::VILLAGE, id::VILLAGE, third, id::GOLD, id::SILVER];
            let mut g = Game::new(&["Werewolf", "Village"]);
            g.arrange(P0, &WOLF, &COPPERS, &[], &[]);
            g.arrange(P1, &GREEN, &top, &[], &[]);
            g.show_top(P1, 5);
            g.set_hexes(&[id::FAMINE]);
            g.action_phase();
            g.until(P0, Phase::Night);
            assert_eq!(g.known(P0, Loc::Deck(P1)), 5);
            g.play(id::WEREWOLF);
            assert_eq!(zones(&g, P1), [5, left, 5 - left]);
            assert_eq!([P0, P1].map(|p| g.known(p, Loc::Deck(P1))), [0, 0], "shuffled with {} put back", left - 2);
        }
        let g = follows(id::FAMINE, [&GREEN, &[id::GOLD], &[]]);
        assert_eq!(zones(&g, P1), [5, 1, 0], "a short deck");
    }

    /// Fear (Dominion-Nocturne-Rules p.10): with five cards or more, an Action or a Treasure, or
    /// the hand shown when it has neither; with four, nothing.
    #[test]
    fn fear_takes_an_action_or_a_treasure_from_five_cards() {
        let five = [id::VILLAGE, id::COPPER, id::ESTATE, id::ESTATE, id::ESTATE];
        let kingdom = ["Werewolf", "Village"];
        let mut g = follows_in(Game::new(&kingdom), id::FEAR, [&five, &COPPERS, &[]]);
        assert_eq!((g.asks(), g.legal()), (Some((P1, hex(id::FEAR), 0)), vec![card(id::COPPER), card(id::VILLAGE)]));
        g.step(card(id::VILLAGE));
        assert_eq!((g.size(Loc::Hand(P1)), g.top_of_discard(P1)), (4, Some(id::VILLAGE)));
        let g = follows(id::FEAR, [&GREEN, &COPPERS, &[]]);
        assert_eq!((g.size(Loc::Hand(P1)), g.known(P0, Loc::Hand(P1))), (5, 5));
        let g = follows_in(Game::new(&kingdom), id::FEAR, [&five[..4], &COPPERS, &[]]);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Night), 0)), "nothing is asked of four cards");
        assert_eq!((g.size(Loc::Hand(P1)), g.known(P0, Loc::Hand(P1))), (4, 0));
    }

    /// In the turns of a player who bought Inheritance an Estate is an Action, so Fear asks a
    /// receiver whose hand has no other Action or Treasure for one.
    #[test]
    fn fear_asks_for_an_inherited_estate() {
        for buyer in [P0, P1] {
            let k = Kingdom::from_names(&["Werewolf"], &["Inheritance"]).expect("runs");
            let mut g = Game::of(k, Rules { auto_single: false }, 17);
            g.set_inherited(buyer);
            let g = follows_in(g, id::FEAR, [&GREEN, &COPPERS, &[]]);
            let asked = g.asks() == Some((P1, hex(id::FEAR), 0));
            assert_eq!(asked, buyer == P0, "bought by {buyer:?}");
        }
    }

    /// Greed onto the deck and Plague into the hand, neither through the discard pile, and nothing
    /// from an empty pile.
    #[test]
    fn greed_and_plague_gain_past_the_discard_pile() {
        for (hexed, gained, after) in [(id::GREED, id::COPPER, [5, 10, 0]), (id::PLAGUE, id::CURSE, [6, 9, 0])] {
            let g = follows(hexed, [&GREEN, &[id::GOLD; 9], &[]]);
            assert_eq!((zones(&g, P1), g.top_of_discard(P1)), (after, None));
            let mut g = at_night(Game::new(&["Werewolf"]), &[hexed], &WOLF, [&GREEN, &[id::GOLD; 9], &[]]);
            let left = g.count(Loc::Supply, gained);
            g.drain(gained, left);
            g.play(id::WEREWOLF);
            assert_eq!(zones(&g, P1), [5, 9, 0], "{}", hexed.name());
        }
        let g = follows(id::GREED, [&GREEN, &[id::GOLD; 9], &[]]);
        assert_eq!(g.s.known_top(P1, 0), g.s.slot_of(id::COPPER));
        assert_eq!(g.known(P0, Loc::Deck(P1)), 1, "both know it");
    }

    /// Haunting: with four cards or more, one onto the deck, which only its owner knows; with
    /// three, nothing.
    #[test]
    fn haunting_puts_a_card_back_unseen_from_four_cards() {
        let four = [id::GOLD, id::ESTATE, id::COPPER, id::COPPER];
        let mut g = follows(id::HAUNTING, [&four, &COPPERS, &[]]);
        assert_eq!((g.asks(), g.legal().len()), (Some((P1, hex(id::HAUNTING), 0)), 3), "and no Stop");
        g.step(card(id::GOLD));
        assert_eq!(zones(&g, P1), [3, 10, 0]);
        assert_eq!([P0, P1].map(|p| g.known(p, Loc::Deck(P1))), [0, 10], "its deck was known to P1");
        assert_eq!(g.s.known_top(P1, 0), g.s.slot_of(id::GOLD));
        let g = follows(id::HAUNTING, [&four[..3], &COPPERS, &[]]);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Night), 0)), "nothing is asked of three cards");
        assert_eq!(zones(&g, P1), [3, 9, 0]);
    }

    /// Locusts (Dominion-Nocturne-Rules p.10): a Curse for a Copper or an Estate; for another card
    /// a cheaper Supply card that shares a type, which must be gained, or nothing. Costs are those
    /// of the moment (Cheap), and an empty deck is shuffled first.
    #[test]
    fn locusts_trashes_the_top_card_for_a_cheaper_one_of_its_types() {
        for plain in [id::COPPER, id::ESTATE] {
            let g = follows(id::LOCUSTS, [&GREEN, &[plain, id::GOLD], &[]]);
            assert_eq!((g.top_of_discard(P1), zones(&g, P1)), (Some(id::CURSE), [5, 1, 1]));
        }
        let piles = ["Werewolf", "Village", "Moat", "Smithy"];
        let mut g = follows_in(Game::new(&piles), id::LOCUSTS, [&GREEN, &[], &[id::SMITHY]]);
        assert_eq!(
            (g.asks(), g.legal()),
            (Some((P1, hex(id::LOCUSTS), 1)), [id::VILLAGE, id::MOAT].map(card).to_vec())
        );
        g.step(card(id::MOAT));
        assert_eq!((g.top_of_discard(P1), zones(&g, P1)), (Some(id::MOAT), [5, 0, 1]));
        let g = follows_in(Game::new(&piles), id::LOCUSTS, [&GREEN, &[id::MOAT], &[]]);
        assert_eq!(zones(&g, P1), [5, 0, 0], "no cheaper Action");
        let cheap = Game::traits(&piles, &[], &[("Cheap", "Moat")]);
        let mut g = follows_in(cheap, id::LOCUSTS, [&GREEN, &[id::VILLAGE], &[]]);
        assert_eq!(g.top_of_discard(P1), Some(id::MOAT), "the one choice");
        g.next_turn();
        assert_eq!(zones(&follows(id::LOCUSTS, [&GREEN, &[], &[]]), P1), [5, 0, 0], "no card at all");
    }

    /// Locusts with a Potion or Debt in the cost (Q-0008): Possession is no cheaper than a card
    /// without a Potion, and a card without one is cheaper than Possession at the same coins or
    /// fewer. Overlord costs Debt alone, so no card of some coins is cheaper.
    #[test]
    fn locusts_compares_potion_and_debt() {
        let piles = ["Werewolf", "Possession", "Overlord", "Village"];
        let g = follows_in(Game::new(&piles), id::LOCUSTS, [&GREEN, &[id::POSSESSION], &[]]);
        let mut offered: Vec<_> = offered(&g.legal()).into_iter().flatten().collect();
        offered.sort();
        assert_eq!(offered, ["Village", "Werewolf"]);
        let g = follows_in(Game::new(&piles), id::LOCUSTS, [&GREEN, &[id::OVERLORD], &[]]);
        assert_eq!(zones(&g, P1), [5, 0, 0]);
    }

    /// Misery (Dominion-Nocturne-Rules p.11): Miserable, then Twice Miserable, then nothing more.
    /// Two points less, then four, not six.
    #[test]
    fn misery_costs_two_points_then_four() {
        let mut g = follows(id::MISERY, [&GREEN, &COPPERS, &[]]);
        let base = g.vp()[1] + 2;
        let sides = [StateCard::Miserable, StateCard::TwiceMiserable, StateCard::TwiceMiserable];
        for (side, lost) in sides.into_iter().zip([2, 4, 4]) {
            assert_eq!((g.states(P1), g.vp()[1]), (vec![side], base - lost));
            g.set_hexes(&[id::MISERY]);
            g.run_steps(&[Step::ReceiveHex { player: P1, hex: None }]);
        }
        assert_eq!(g.states(P0), []);
    }

    /// Poverty: down to three cards; the other player sees how many went and one on top.
    #[test]
    fn poverty_leaves_three_cards() {
        let hand = [id::GOLD, id::SILVER, id::ESTATE, id::COPPER, id::DUCHY];
        for n in 0..=5 {
            let g = follows(id::POVERTY, [&hand[..n], &COPPERS, &[]]);
            let ends = if n > 3 { g.every_end(hex(id::POVERTY)) } else { vec![g] };
            for g in ends {
                assert_eq!(zones(&g, P1), [n.min(3) as u16, 9, n.saturating_sub(3) as u16]);
                assert_eq!(g.known(P0, Loc::Discard(P1)), u16::from(n > 3));
            }
        }
    }

    /// War (Dominion-Nocturne-Rules p.11): the first card of three or four coins is trashed, the
    /// others revealed are discarded, all of them seen. The deck used up is the discard pile
    /// shuffled, without the cards revealed; with no such card in either, all are discarded. A
    /// Potion or Debt in the cost is no three or four.
    #[test]
    fn war_trashes_the_first_card_of_three_or_four() {
        let piles = ["Werewolf", "Village", "Smithy", "Possession", "Overlord"];
        for hit in [id::VILLAGE, id::SMITHY, id::SILVER] {
            let top = [id::COPPER, id::GOLD, hit, id::SMITHY];
            let g = follows_in(Game::new(&piles), id::WAR, [&GREEN, &top, &[]]);
            assert_eq!((zones(&g, P1), g.size(Loc::Aside(P1))), ([5, 1, 2], 0));
            assert_eq!(g.known(P0, Loc::Discard(P1)), 2);
        }
        let g = follows_in(Game::new(&piles), id::WAR, [&GREEN, &[id::GOLD], &[id::VILLAGE]]);
        assert_eq!(zones(&g, P1), [5, 0, 1], "found after the shuffle, which left the Gold out");
        let none = [id::GOLD, id::POSSESSION, id::OVERLORD, id::COPPER];
        let g = follows_in(Game::new(&piles), id::WAR, [&GREEN, &none, &[id::DUCHY]]);
        assert_eq!(zones(&g, P1), [5, 0, 5]);
        let g = follows(id::WAR, [&GREEN, &[], &[]]);
        assert_eq!(zones(&g, P1), [5, 0, 0]);
        let cheap = Game::traits(&piles, &[], &[("Cheap", "Werewolf")]);
        let g = follows_in(cheap, id::WAR, [&GREEN, &[id::WEREWOLF, id::COPPER], &[]]);
        assert_eq!(zones(&g, P1), [5, 1, 0], "a Cheap Werewolf costs four");
    }

    /// Tomb (Dominion-Empires-Rules p.14): the token is the receiver's, who trashes. For War it is
    /// taken while the other revealed cards are still set aside. The window over the trashed card
    /// is a decision here, and both observations name what they should.
    #[test]
    fn tomb_gives_the_receiver_of_locusts_and_war_the_token() {
        for (hexed, aside) in [(id::LOCUSTS, 0), (id::WAR, 2)] {
            let k = Kingdom::from_names(&["Werewolf"], &["Tomb"]).expect("runs");
            let g = Game::of(k, Rules { auto_single: false }, 17);
            let top: &[CardId] = if aside > 0 { &[id::COPPER, id::GOLD, id::SILVER] } else { &[id::COPPER] };
            let mut g = follows_in(g, hexed, [&GREEN, top, &[]]);
            assert_eq!((g.asks(), g.legal()), (Some((P1, Asker::Turn(Phase::Night), 1)), vec![card(id::TOMB)]));
            assert_eq!((g.size(Loc::Aside(P1)), g.size(Loc::Discard(P1))), (aside, 0));
            assert!([P0, P1].iter().all(|&p| g.s.observe(p).unreached() == 0));
            g.step(card(id::TOMB));
            assert_eq!(g.vp_tokens(), [0, 1]);
            assert_eq!((g.size(Loc::Aside(P1)), g.size(Loc::Discard(P1))), (0, aside.max(1)));
        }
    }

    /// P1's next turn after a Night in which P1 took `state`, at P1's Action decision, with `hand`.
    fn holder_s_turn(g: Game, state: StateCard, hand: &[CardId]) -> Game {
        let mut g = g;
        g.hold(P1, state);
        g.arrange(P1, &WOLF, &COPPERS, &[], &[]);
        g.next_turn();
        assert_eq!((g.turn().0, g.states(P1)), (P1, vec![state]), "held until the Buy phase");
        g.arrange(P1, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    /// Deluded (Dominion-Nocturne-Rules p.10): returned as the Buy phase begins, before the first
    /// Treasure; no Action is bought in that turn, other cards are; the next turn is free again,
    /// and the same State can be taken anew.
    #[test]
    fn deluded_keeps_actions_out_of_one_buy_phase() {
        let hand = [id::GOLD, id::GOLD, id::ESTATE, id::ESTATE, id::ESTATE];
        let mut g = holder_s_turn(Game::new(&["Werewolf", "Village"]), StateCard::Deluded, &hand);
        g.until(P1, Phase::Treasure);
        assert_eq!((g.states(P1), g.coins()), (vec![], 0), "returned before a Treasure");
        assert!(g.s.observe(P0).no_action_buys());
        g.play(id::GOLD);
        g.play(id::GOLD);
        g.until(P1, Phase::Buy);
        for (c, may) in [(id::VILLAGE, false), (id::WEREWOLF, false), (id::GOLD, true), (id::DUCHY, true)] {
            assert_eq!(g.legal().contains(&card(c)), may, "{}", c.name());
        }
        g.next_turn();
        assert!(!g.s.observe(P0).no_action_buys());
        g.next_turn();
        g.arrange(P1, &hand, &COPPERS, &[], &[]);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P1, Phase::Buy);
        assert!(g.legal().contains(&card(id::VILLAGE)));
    }

    /// Envious (Dominion-Nocturne-Rules p.10): Silver and Gold give one coin each for the turn,
    /// other Treasures and Merchant's coin what they always do.
    #[test]
    fn envious_makes_silver_and_gold_one_coin_for_a_turn() {
        let hand = [id::GOLD, id::SILVER, id::CURSED_GOLD, id::COPPER, id::MERCHANT];
        let g = Game::new(&["Werewolf", "Pooka", "Merchant"]);
        let mut g = holder_s_turn(g, StateCard::Envious, &hand);
        g.play(id::MERCHANT);
        g.until(P1, Phase::Treasure);
        assert_eq!(g.states(P1), []);
        assert!(g.s.observe(P0).envious_treasure());
        for (c, coins) in [(id::GOLD, 1), (id::SILVER, 3), (id::COPPER, 4), (id::CURSED_GOLD, 7)] {
            g.play(c);
            assert_eq!(g.coins(), coins, "{}", c.name());
        }
        g.next_turn();
        g.next_turn();
        g.arrange(P1, &[id::GOLD], &COPPERS, &[], &[]);
        g.until(P1, Phase::Treasure);
        g.play(id::GOLD);
        assert_eq!(g.coins(), 3);
    }

    /// Taken in one's own turn after the Buy phase began, a State waits for the next Buy phase
    /// (Dominion-Nocturne-Rules p.10): an Outpost turn's, when that comes first.
    #[test]
    fn a_state_waits_for_the_next_buy_phase_an_outpost_turn_s_included() {
        let mut g = Game::new(&["Werewolf", "Outpost"]);
        g.arrange(P0, &[id::OUTPOST, id::WEREWOLF], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::OUTPOST);
        g.until(P0, Phase::Night);
        g.hold(P0, StateCard::Deluded);
        g.arrange(P0, &[], &[id::WEREWOLF, id::COPPER, id::COPPER], &[], &[]);
        g.next_turn();
        assert_eq!((g.turn().1, g.states(P0)), (TurnKind::Outpost, vec![StateCard::Deluded]));
        g.until(P0, Phase::Treasure);
        assert_eq!(g.states(P0), []);
        assert!(g.s.observe(P1).no_action_buys());
        g.until(P0, Phase::Night);
        g.next_turn();
        assert!(!g.s.observe(P1).no_action_buys());
    }

    /// In the turns of a player who bought Inheritance an Estate is an Action, so Deluded keeps it
    /// out too (`docs/rules/cards/nocturne.md`, State).
    #[test]
    fn deluded_keeps_an_inherited_estate_out() {
        for buyer in [P1, P0] {
            let k = Kingdom::from_names(&["Werewolf"], &["Inheritance"]).expect("runs");
            let mut g = Game::of(k, Rules::default(), 17);
            g.set_inherited(buyer);
            let mut g = holder_s_turn(g, StateCard::Deluded, &[id::GOLD, id::GOLD]);
            g.until(P1, Phase::Treasure);
            g.step(Choice::Mode(0));
            g.until(P1, Phase::Buy);
            assert_eq!(g.legal().contains(&card(id::ESTATE)), buyer == P0);
        }
    }

    /// P1's turn under Possession by P0, with P1's `hand`, and P0's `mine` arranged in it.
    fn possessed(piles: &[&str], theirs: &[CardId], mine: &[CardId], state: Option<StateCard>) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, &[id::POSSESSION], &COPPERS, &[], &[]);
        g.arrange(P1, theirs, &COPPERS, &[], &[]);
        if let Some(state) = state {
            g.hold(P1, state);
        }
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Possessed);
        g.arrange(P0, mine, &[id::SILVER; 3], &[], &[]);
        g
    }

    /// Dominion-Alchemy-Rules p.5: a Werewolf the possessed player plays at Night hexes the
    /// possessor, who follows it with their own cards and keeps what they gain; their trashed card
    /// is gone for good. A State the possessed player holds is returned in that turn's Buy phase.
    #[test]
    fn under_possession_the_possessor_is_hexed_and_the_possessed_player_s_state_returned() {
        let piles = ["Werewolf", "Possession", "Moat"];
        for hexed in [id::PLAGUE, id::LOCUSTS, id::DELUSION, id::HAUNTING] {
            let mut g = possessed(&piles, &[id::WEREWOLF, id::COPPER], &GREEN, Some(StateCard::Envious));
            g.until(P1, Phase::Treasure);
            assert_eq!((g.states(P1), g.actor()), (vec![], Some(P0)));
            assert!(g.s.observe(P0).envious_treasure());
            g.until(P1, Phase::Night);
            g.set_hexes(&[hexed]);
            let trash = g.size(Loc::Trash);
            g.play(id::WEREWOLF);
            match hexed {
                id::PLAGUE => assert_eq!(g.count(Loc::Hand(P0), id::CURSE), 2),
                id::LOCUSTS => {
                    assert_eq!((g.size(Loc::Trash), g.size(Loc::PossessedTrash(P0))), (trash + 1, 0));
                    assert_eq!(g.top_of_discard(P0), Some(id::COPPER), "the cheaper Treasure");
                }
                id::DELUSION => assert_eq!((g.states(P0), g.states(P1)), (vec![StateCard::Deluded], vec![])),
                _ => {
                    assert_eq!((g.asks(), g.actor()), (Some((P0, hex(id::HAUNTING), 0)), Some(P0)));
                    g.step(card(id::DUCHY));
                    assert_eq!([P0, P1].map(|p| g.known(p, Loc::Deck(P0))), [4, 0], "three were known to P0");
                }
            }
        }
        let mut g = possessed(&piles, &[id::WEREWOLF, id::COPPER], &[id::MOAT], None);
        g.until(P1, Phase::Night);
        g.play(id::WEREWOLF);
        assert_eq!((g.asks(), g.actor()), (Some((P0, Asker::Turn(Phase::Night), 1)), Some(P0)));
    }

    /// Throne Room by day: six cards, and Moat can answer each play (Q-0013). A Reckless Werewolf
    /// follows its instructions twice in one play: six cards, or two Hexes that one Moat stops.
    #[test]
    fn throne_room_and_reckless_do_it_twice() {
        let mut g = Game::new(&["Werewolf", "Throne Room"]);
        g.arrange(P0, &[id::THRONE_ROOM, id::WEREWOLF], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        if g.asks().is_some_and(|a| a.1 == Asker::Card(id::THRONE_ROOM)) {
            g.step(card(id::WEREWOLF));
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.played(id::WEREWOLF)), (6, 2));

        let reckless = || Game::traits(&["Werewolf", "Moat"], &[], &[("Reckless", "Werewolf")]);
        let mut g = reckless();
        g.arrange(P0, &WOLF, &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::WEREWOLF);
        assert_eq!((g.size(Loc::Hand(P0)), g.played(id::WEREWOLF)), (6, 1));

        let two = [id::PLAGUE, id::GREED];
        let theirs = [id::MOAT, id::ESTATE, id::ESTATE];
        let mut g = at_night(reckless(), &two, &WOLF, [&theirs, &[id::GOLD; 4], &[]]);
        g.play(id::WEREWOLF);
        let mut shown = g;
        shown.step(card(id::MOAT));
        assert_eq!((zones(&shown, P1), shown.hex_discard().len()), ([3, 4, 0], 12), "one Moat for both");
        g.step(Choice::Stop);
        assert_eq!((zones(&g, P1), g.hex_discard().len()), ([4, 5, 0], 12));
        g.next_turn();
        assert_eq!(g.count(Loc::Supply, id::WEREWOLF), 10, "back in its pile");
    }

    /// Royal Carriage called for a Werewolf played at Night turns over another Hex; called by day,
    /// three more cards.
    #[test]
    fn royal_carriage_repeats_the_hex_at_night() {
        let g = Game::new(&["Werewolf", "Royal Carriage"]);
        let mut g = at_night(g, &[id::PLAGUE, id::GREED], &WOLF, [&GREEN, &[id::GOLD; 4], &[]]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::WEREWOLF);
        assert_eq!((g.asks(), g.hex_deck().len()), (Some((P0, Asker::Turn(Phase::Night), 1)), 1));
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.hex_deck().len(), zones(&g, P1)), (0, [6, 5, 0]));

        let mut g = Game::new(&["Werewolf", "Royal Carriage"]);
        g.arrange(P0, &WOLF, &COPPERS, &[], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.action_phase();
        g.play(id::WEREWOLF);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(g.size(Loc::Hand(P0)), 6);
    }

    /// A Werewolf played at Night is an Action too, so Coin of the Realm may be called after it
    /// (Dominion-Adventures-Rules p.11).
    #[test]
    fn coin_of_the_realm_is_called_after_a_werewolf_at_night() {
        let g = Game::new(&["Werewolf", "Coin of the Realm"]);
        let mut g = at_night(g, &[id::PLAGUE], &[id::WEREWOLF; 2], [&GREEN, &COPPERS, &[]]);
        g.to_mat(P0, id::COIN_OF_THE_REALM);
        let actions = g.actions();
        g.play(id::WEREWOLF);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Night), 1)));
        g.step(card(id::COIN_OF_THE_REALM));
        assert_eq!((g.actions(), g.count(Loc::Tavern(P0), id::COIN_OF_THE_REALM)), (actions + 2, 0));
    }

    /// Way of the Mouse at Night (Dominion-Menagerie-Rules p.3): the Reaction comes first, no Hex is
    /// turned over, and the set-aside card is played. Werewolf costs 5, so the Way cannot set it
    /// aside. A Vassal set aside plays the Action it turns up in the Night phase: a Werewolf turns
    /// over a Hex, a Throne Room plays a Werewolf twice for two.
    #[test]
    fn way_of_the_mouse_at_night() {
        let way = card(id::WAY_OF_THE_MOUSE);
        let g = Game::mouse(&["Werewolf", "Moat"], "Village", Rules::default(), 17);
        let theirs = [id::MOAT, id::ESTATE];
        let mut g = at_night(g, &[id::PLAGUE], &[id::WEREWOLF; 2], [&theirs, &COPPERS, &[]]);
        g.play(id::WEREWOLF);
        assert_eq!(g.asks(), Some((P1, Asker::Turn(Phase::Night), 1)));
        g.step(Choice::Stop);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Night), 2)));
        g.step(way);
        assert_eq!((g.hex_deck().len(), g.size(Loc::Hand(P0)), g.actions()), (1, 2, 3));

        let named = Kingdom::from_names(&["Village"], &["Way of the Mouse"]).and_then(|k| k.with_mouse("Werewolf"));
        assert!(named.is_err(), "Werewolf costs too much for the Way");

        for found in [id::WEREWOLF, id::THRONE_ROOM] {
            let g = Game::mouse(&["Werewolf", "Throne Room"], "Vassal", Rules::default(), 17);
            let mine = [id::WEREWOLF; 3];
            let mut g = at_night(g, &[id::PLAGUE, id::GREED], &mine, [&GREEN, &[id::GOLD; 4], &[]]);
            g.arrange(P0, &mine, &[found, id::COPPER], &[], &[]);
            g.play(id::WEREWOLF);
            g.step(way);
            assert_eq!(g.asks(), Some((P0, Asker::Card(id::VASSAL), 1)));
            g.step(card(found));
            let mut hexes = 1;
            if found == id::THRONE_ROOM {
                g.step(Choice::Stop);
                g.step(card(id::WEREWOLF));
                g.step(Choice::Stop);
                hexes = 2;
            }
            g.step(Choice::Stop);
            assert_eq!(2 - g.hex_deck().len(), hexes, "{}", found.name());
            assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Night), 0)));
        }
    }

    /// Overlord plays a Werewolf where it lies, and with Cheap so do Band of Misfits and an Estate
    /// with a Werewolf under its token: three cards, since none of them is a Night card and can be
    /// played from the hand at Night. The play is an Attack, which Moat can answer.
    #[test]
    fn cards_that_borrow_werewolf_draw_and_are_no_night_cards() {
        let piles = ["Werewolf", "Overlord", "Band of Misfits", "Moat"];
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = Game::traits(&piles, &[], &[("Cheap", "Werewolf")]);
            g.arrange(P0, &[by, by], &COPPERS, &[], &[]);
            g.arrange(P1, &[id::MOAT], &COPPERS, &[], &[]);
            g.action_phase();
            g.play(by);
            g.step(card(id::WEREWOLF));
            assert_eq!(g.asks(), Some((P1, Asker::Turn(Phase::Action), 1)), "{}", by.name());
            g.step(Choice::Stop);
            assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Supply, id::WEREWOLF)), (4, 10));
            g.until(P0, Phase::Buy);
            g.step(Choice::Stop);
            assert_eq!(g.turn().0, P1, "Night offers nothing of {}", by.name());
        }
        let mut g = Game::new(&piles);
        g.arrange(P0, &[id::BAND_OF_MISFITS], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::BAND_OF_MISFITS);
        assert!(!g.legal().contains(&card(id::WEREWOLF)), "not cheaper than five");

        let piles = ["Werewolf", "Village", "Smithy"];
        let mut g = Game::traits(&piles, &["Inheritance"], &[("Cheap", "Werewolf")]);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::COPPER], &COPPERS, &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g.step(card(id::INHERITANCE));
        g.step(card(id::WEREWOLF));
        g.next_turn();
        g.arrange(P0, &[id::ESTATE, id::ESTATE], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        assert_eq!(g.size(Loc::Hand(P0)), 4);
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert_eq!(g.turn().0, P1, "an Estate is no Night card");
    }

    /// Druid and Werewolf in one kingdom: the Boons and the Hexes are two decks.
    #[test]
    fn boons_and_hexes_are_apart() {
        let g = Game::new(&["Werewolf", "Druid"]);
        let boons = g.boon_deck();
        let g = follows_in(g, id::WAR, [&GREEN, &COPPERS, &[]]);
        assert_eq!((g.boon_deck(), g.boon_discard().len(), g.hex_discard().len()), (boons, 0, 12));
    }
}
