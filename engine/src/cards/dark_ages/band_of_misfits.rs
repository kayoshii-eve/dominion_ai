//! Current wording (Dominion-Rules-DarkAges p.5, with the supplied page on the February 2025
//! errata), in our words: the player names an Action pile in the Supply whose top card is
//! neither a Command nor a Duration card and costs less than this one, and plays that card
//! without moving it. That card is not in play, and an instruction to move it does nothing. This
//! card stays in play for as long as the card it played would have.

use crate::card::prelude::*;

pub(crate) struct BandOfMisfits;

impl Behavior for BandOfMisfits {
    const ID: CardId = id::BAND_OF_MISFITS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for BandOfMisfits {}

fn play(h: Hook<'_, BandOfMisfits>, me: Me) {
    h.plan().ask(Choose { me });
}

/// Required: with no eligible pile the decision has no legal choice and the effect ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<BandOfMisfits> for Choose {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    /// Types and cost as Supply cards have them: an Inheritance on the owner's Estates does not
    /// make the Estate pile eligible (G6).
    fn allows(&self, s: &State, card: Slot) -> bool {
        eligible(s.types_of(card, Whose::Nobody), s.cost_of(card), s.cost_of(self.me.card()))
    }

    fn resume(self, h: Hook<'_, BandOfMisfits>, card: Slot) {
        h.plan().play_supply(card, self.me);
    }
}

/// An Action that is neither a Command nor a Duration card (the February 2025 errata) and costs
/// less than `this` in every part, so a cost with a Potion or Debt never does (Q-0008).
fn eligible(types: Types, cost: Cost, this: Cost) -> bool {
    types.has(Types::ACTION) && !types.has(Types::COMMAND) && !types.has(Types::DURATION) && cost.lt(this)
}

frames!(BandOfMisfits => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { me });

#[cfg(test)]
mod tests {
    use super::eligible;
    use crate::chance::Rng;
    use crate::ids::{info, Cost, Types};
    use crate::selfcheck::kit::*;

    const PILES: [&str; 10] = [
        "Band of Misfits",
        "Throne Room",
        "Village",
        "Caravan",
        "Workshop",
        "Ratcatcher",
        "Possession",
        "Laboratory",
        "Gardens",
        "Smithy",
    ];
    const CHOOSE: Asker = Asker::Card(id::BAND_OF_MISFITS);
    const BASE: [CardId; 8] =
        [id::COPPER, id::SILVER, id::GOLD, id::ESTATE, id::DUCHY, id::PROVINCE, id::CURSE, id::POTION];

    fn played(g: &Game, c: CardId) -> u8 {
        g.s.played_this_turn(g.slot(c))
    }

    fn supply(g: &Game, c: CardId) -> u8 {
        g.count(Loc::Supply, c)
    }

    /// The legal answers by the rule written out (Dominion-Rules-DarkAges p.5 with the February
    /// 2025 errata): a pile with cards left whose card is an Action, not a Command, not a
    /// Duration, and costs less than 5 coins with no Potion and no Debt, in the game's pile order.
    fn by_the_rule(g: &Game) -> Vec<Choice> {
        rule_over(g, &PILES)
    }

    fn rule_over(g: &Game, piles: &[&str]) -> Vec<Choice> {
        let piles = piles.iter().map(|n| CardId::by_name(n).expect("a card"));
        let all: Vec<CardId> = BASE.into_iter().filter(|&c| g.s.slot_of(c).is_some()).chain(piles).collect();
        let mut out: Vec<CardId> = all
            .into_iter()
            .filter(|&c| {
                let (t, cost) = (info(c).types, info(c).cost.expect("a Supply card costs"));
                let types = t.has(Types::ACTION) && !t.has(Types::COMMAND) && !t.has(Types::DURATION);
                types && cost.coins < 5 && !cost.potion && cost.debt == 0 && supply(g, c) > 0
            })
            .collect();
        out.sort_by_key(|&c| g.slot(c));
        out.into_iter().map(card).collect()
    }

    /// P0 holds `hand` over `top` (then Coppers) and is at its Action decision.
    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        let mut deck = top.to_vec();
        deck.extend([id::COPPER; 12]);
        g.arrange(P0, hand, &deck, &[], &[]);
        g.action_phase();
        g
    }

    const HAND: [CardId; 5] = [id::BAND_OF_MISFITS, id::COPPER, id::COPPER, id::COPPER, id::COPPER];

    /// The choice offers exactly the piles the rule allows: an Action, not a Command (its own
    /// pile), not a Duration (Caravan), strictly cheaper (not Laboratory at 5), with no Potion in
    /// its cost (not Possession), not empty (Smithy, drained); never a Victory pile (Estate,
    /// Gardens). Playing is compulsory: no Stop.
    #[test]
    fn the_choice_offers_the_piles_the_rule_allows_and_nothing_else() {
        let mut g = ready(&HAND, &[]);
        g.drain(id::SMITHY, 10);
        g.play(id::BAND_OF_MISFITS);
        assert_eq!(g.asks(), Some((P0, CHOOSE, 0)));
        let legal = g.legal();
        assert_eq!(legal, by_the_rule(&g));
        let names = [id::THRONE_ROOM, id::VILLAGE, id::WORKSHOP, id::RATCATCHER].map(card);
        assert_eq!(legal, names.to_vec());
        g.accepted(&legal);
        for c in [id::ESTATE, id::GARDENS, id::BAND_OF_MISFITS, id::CARAVAN, id::LABORATORY, id::POSSESSION, id::SMITHY]
        {
            g.refused(card(c));
        }
        g.refused(Choice::Stop);
    }

    /// The February 2025 errata and "costs less" (Q-0008), with costs no accepted card has: a
    /// Potion or Debt in the cost is never cheaper than 5 coins, an equal cost is not cheaper, and
    /// a Duration or Command Action is never allowed.
    #[test]
    fn debt_and_potion_costs_are_never_cheap_enough() {
        let five = Cost::coins(5);
        let action = Types::ACTION;
        assert!(eligible(action, Cost::coins(4), five));
        assert!(eligible(action, Cost::coins(0), five));
        assert!(!eligible(action, Cost::coins(5), five), "equal is not less");
        assert!(!eligible(action, Cost { coins: 2, potion: true, debt: 0 }, five), "a Potion");
        assert!(!eligible(action, Cost { coins: 0, potion: false, debt: 4 }, five), "Debt");
        assert!(!eligible(action, Cost { coins: 3, potion: false, debt: 1 }, five), "coins and Debt");
        assert!(eligible(action, Cost { coins: 0, potion: true, debt: 0 }, Cost { coins: 1, potion: true, debt: 0 }));
        assert!(!eligible(action.with(Types::DURATION), Cost::coins(4), five), "a Duration");
        assert!(!eligible(action.with(Types::COMMAND), Cost::coins(4), five), "a Command");
        assert!(!eligible(Types::TREASURE, Cost::coins(3), five), "not an Action");
    }

    /// Dominion-Rules-DarkAges p.5: the Village is played where it lies (its pile keeps its
    /// cards) and gives two Actions; Band of Misfits is the only card in play and is discarded
    /// at that turn's Clean-up, since a Village would have been.
    #[test]
    fn band_of_misfits_on_a_supply_village_leaves_play_at_clean_up() {
        let mut g = ready(&HAND, &[]);
        let villages = supply(&g, id::VILLAGE);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::VILLAGE));
        assert_eq!((supply(&g, id::VILLAGE), g.actions()), (villages, 2));
        assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::InPlay(P0), id::BAND_OF_MISFITS)), (1, 1));
        g.next_turn();
        assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::Discard(P0), id::BAND_OF_MISFITS)), (0, 1));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), supply(&g, id::VILLAGE)), (0, villages));
    }

    /// The supplied Band of Misfits page, the first example: playing Band of Misfits and playing
    /// the card it chose are both plays, one of each kind.
    #[test]
    fn a_play_in_place_counts_as_a_play_of_its_card() {
        let mut g = ready(&HAND, &[]);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::VILLAGE));
        assert_eq!([id::BAND_OF_MISFITS, id::VILLAGE].map(|c| played(&g, c)), [1, 1]);
    }

    /// Dominion2nd p.14 with the supplied page's detailed rules: Throne Room plays Band of
    /// Misfits twice, and each play asks again with every pile the rule allows then. Village the
    /// first time, Workshop the second.
    #[test]
    fn throne_room_on_band_of_misfits_asks_for_each_play() {
        let hand = [id::THRONE_ROOM, id::BAND_OF_MISFITS, id::COPPER, id::COPPER, id::COPPER];
        let mut g = ready(&hand, &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::BAND_OF_MISFITS));
        assert_eq!((g.asks(), g.legal()), (Some((P0, CHOOSE, 0)), by_the_rule(&g)));
        g.step(card(id::VILLAGE));
        assert_eq!((g.asks(), g.legal()), (Some((P0, CHOOSE, 0)), by_the_rule(&g)), "asked again");
        g.step(card(id::WORKSHOP));
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::WORKSHOP)));
        g.step(card(id::SILVER));
        let plays = [id::BAND_OF_MISFITS, id::VILLAGE, id::WORKSHOP].map(|c| played(&g, c));
        assert_eq!((plays, g.actions(), g.count(Loc::Discard(P0), id::SILVER)), ([2, 1, 1], 2, 1));
    }

    /// The second play happens after the first emptied a pile, and that pile is not offered: the
    /// first play chooses Workshop, which gains the last Workshop.
    #[test]
    fn second_band_of_misfits_play_happens_after_a_pile_empties() {
        let hand = [id::THRONE_ROOM, id::BAND_OF_MISFITS, id::COPPER, id::COPPER, id::COPPER];
        let mut g = ready(&hand, &[]);
        g.drain(id::WORKSHOP, 9);
        g.play(id::THRONE_ROOM);
        g.step(card(id::BAND_OF_MISFITS));
        g.step(card(id::WORKSHOP));
        g.step(card(id::WORKSHOP));
        assert_eq!(supply(&g, id::WORKSHOP), 0);
        assert_eq!((g.asks(), g.legal()), (Some((P0, CHOOSE, 0)), by_the_rule(&g)));
        assert!(!g.legal().contains(&card(id::WORKSHOP)));
    }

    /// Seaside2nd p.3 and the 2019 rule for a card that played a Duration: the Throne Room from
    /// hand played Caravan, so it stays with it; the Supply Throne Room is not in play, and Band
    /// of Misfits, which did not play the Caravan, is discarded at that turn's Clean-up.
    #[test]
    fn outer_band_of_misfits_leaves_when_its_throne_room_played_no_duration() {
        let hand = [id::BAND_OF_MISFITS, id::THRONE_ROOM, id::CARAVAN, id::COPPER, id::COPPER];
        let mut g = ready(&hand, &[id::SILVER, id::SILVER]);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::CARAVAN));
        assert_eq!((played(&g, id::CARAVAN), g.size(Loc::Hand(P0))), (2, 4));
        g.next_turn();
        let stay = [id::THRONE_ROOM, id::CARAVAN, id::BAND_OF_MISFITS].map(|c| g.count(Loc::InPlay(P0), c));
        assert_eq!((stay, g.count(Loc::Discard(P0), id::BAND_OF_MISFITS)), ([1, 1, 0], 1));
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 7, "the Caravan's two plays each draw at the start");
        g.next_turn();
        assert_eq!(g.size(Loc::InPlay(P0)), 0);
    }

    /// Q-0020, answered B by the user: Band of Misfits plays a Supply Throne Room, which plays a
    /// Caravan twice: two cards and two Actions now. The Throne Room is not in play at the end of
    /// the turn, so the second play's draw is lost (the supplied page on the February 2025
    /// errata; a reading), and Band of Misfits is discarded at Clean-up. The Caravan stays and
    /// draws one card at the next turn's start, then is discarded at that turn's Clean-up.
    #[test]
    fn a_supply_throne_room_s_second_caravan_play_is_lost_and_band_of_misfits_leaves() {
        let hand = [id::BAND_OF_MISFITS, id::CARAVAN, id::COPPER, id::COPPER, id::COPPER];
        let mut g = ready(&hand, &[id::SILVER, id::GOLD]);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::CARAVAN));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), played(&g, id::CARAVAN)), (5, 2, 2));
        g.next_turn();
        let stay = [id::CARAVAN, id::BAND_OF_MISFITS].map(|c| g.count(Loc::InPlay(P0), c));
        assert_eq!((stay, g.count(Loc::Discard(P0), id::BAND_OF_MISFITS)), ([1, 0], 1));
        g.next_turn();
        assert_eq!(g.turn().0, P0);
        assert_eq!(g.size(Loc::Hand(P0)), 6, "one card: the first play's");
        g.next_turn();
        assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::Discard(P0), id::CARAVAN)), (0, 1));
    }

    /// Q-0020 B drops only what a repeated play sets up for a later turn. What it sets up for this
    /// turn stays, from the second play too: Band of Misfits plays a Supply Throne Room, which
    /// plays a Merchant from hand twice, and each play adds a coin to the first Silver this turn
    /// (Dominion2nd p.13), so the Silver is worth 2 + 1 + 1 coins. A first play alone, or the
    /// second play's entry dropped, gives 3.
    #[test]
    fn a_supply_throne_room_s_second_merchant_play_keeps_its_bonus_for_this_turn() {
        let mut g = Game::new(&["Band of Misfits", "Throne Room", "Merchant"]);
        let hand = [id::BAND_OF_MISFITS, id::MERCHANT, id::SILVER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::MERCHANT));
        assert_eq!(played(&g, id::MERCHANT), 2);
        g.until(P0, Phase::Treasure);
        g.step(card(id::SILVER));
        assert_eq!(g.coins(), 4);
    }

    /// Dominion-Rules-DarkAges p.5: with no pile allowed, nothing more happens and nothing is
    /// asked; Band of Misfits is discarded at Clean-up. Caravan is cheaper but a Duration.
    #[test]
    fn with_no_pile_allowed_band_of_misfits_does_nothing_more() {
        let mut g = Game::new(&["Band of Misfits", "Caravan", "Laboratory", "Market", "Festival"]);
        g.arrange(P0, &HAND, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::BAND_OF_MISFITS);
        assert_ne!(g.asks().map(|a| a.1), Some(CHOOSE));
        assert_eq!((played(&g, id::BAND_OF_MISFITS), g.count(Loc::InPlay(P0), id::BAND_OF_MISFITS)), (1, 1));
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P0), id::BAND_OF_MISFITS), 1);
    }

    /// Dominion-Rules-DarkAges p.5 and Dominion-Adventures-Rules p.14: a Ratcatcher played where
    /// it lies draws and gives its Action, but its move to the Tavern mat fails: its pile keeps
    /// its cards, the mat stays empty, and Band of Misfits is discarded at Clean-up.
    #[test]
    fn band_of_misfits_plays_a_supply_ratcatcher_without_moving_it() {
        let mut g = ready(&HAND, &[id::SILVER]);
        let (ratcatchers, owned) = (supply(&g, id::RATCATCHER), g.s.owned(P0));
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::RATCATCHER));
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.actions(), played(&g, id::RATCATCHER)), (1, 1, 1));
        assert_eq!((supply(&g, id::RATCATCHER), g.count(Loc::Tavern(P0), id::RATCATCHER)), (ratcatchers, 0));
        assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::InPlay(P0), id::BAND_OF_MISFITS)), (1, 1));
        g.next_turn();
        assert_eq!((g.count(Loc::Discard(P0), id::BAND_OF_MISFITS), g.s.owned(P0)), (1, owned), "no card gained");
        assert_eq!(g.count(Loc::Tavern(P0), id::RATCATCHER), 0);
    }

    /// The same with a called Ratcatcher in play: the failed move does not take that other copy
    /// to the mat (Dominion-Rules-DarkAges p.4, p.5).
    #[test]
    fn a_ratcatcher_played_where_it_lies_leaves_a_called_copy_in_play() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::RATCATCHER);
        let top = [id::BAND_OF_MISFITS, id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::SILVER];
        g.arrange(P0, &[id::COPPER; 5], &top, &[id::COPPER; 6], &[]);
        g.next_turn();
        g.next_turn();
        g.step(card(id::RATCATCHER));
        g.step(card(id::ESTATE));
        assert_eq!(g.count(Loc::InPlay(P0), id::RATCATCHER), 1, "the called copy");
        let ratcatchers = supply(&g, id::RATCATCHER);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::RATCATCHER));
        let at = [Loc::InPlay(P0), Loc::Tavern(P0)].map(|l| g.count(l, id::RATCATCHER));
        assert_eq!((at, supply(&g, id::RATCATCHER), g.count(Loc::Hand(P0), id::SILVER)), ([1, 0], ratcatchers, 1));
    }

    /// Dominion-Alchemy-Rules p.5: in P1's possessed turn P0 makes P1's choices, the choice of
    /// pile among them, and the card the inner Workshop gains goes to P0.
    #[test]
    fn in_a_possessed_turn_the_possessor_chooses_the_pile_and_gains_what_it_gains() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &HAND, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g.play(id::BAND_OF_MISFITS);
        assert_eq!((g.asks(), g.actor(), g.legal()), (Some((P1, CHOOSE, 0)), Some(P0), by_the_rule(&g)));
        let workshops = supply(&g, id::WORKSHOP);
        g.step(card(id::WORKSHOP));
        assert_eq!((g.asks().map(|a| a.1), g.actor()), (Some(Asker::Card(id::WORKSHOP)), Some(P0)));
        g.step(card(id::SILVER));
        let silvers = [P0, P1].map(|p| g.count(Loc::Discard(p), id::SILVER));
        assert_eq!((silvers, supply(&g, id::WORKSHOP), played(&g, id::WORKSHOP)), ([1, 0], workshops, 1));
    }

    /// Dominion2nd p.8: the cards drawn are their owner's to see. The worlds swap three cards of
    /// P0's hand with the three Smithy draws; P0's Band of Misfits plays the Supply Smithy, and
    /// P1 cannot tell the worlds apart.
    #[test]
    fn the_cards_a_supply_smithy_draws_are_hidden_from_the_other_player() {
        let picks = playing(&[id::BAND_OF_MISFITS, id::SMITHY]);
        let asked = alike(P1, drawing(&PILES, id::BAND_OF_MISFITS, 3), 1, picks);
        assert!(asked.contains(&CHOOSE), "{asked:?}");
    }

    /// The owner as viewer: the worlds swap a card of P1's hand with one deep in P1's deck; P0
    /// plays Band of Misfits on the Supply Smithy and sees nothing of either.
    #[test]
    fn the_play_in_place_shows_its_owner_nothing_of_the_other_player_s_cards() {
        let [mut a, mut b] = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &HAND, &[id::COPPER; 8], &[], &[]);
            g.arrange(
                P1,
                &[x, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
                &[id::COPPER, y],
                &[id::COPPER; 6],
                &[],
            );
            g.action_phase();
        });
        let mut pick = playing(&[id::BAND_OF_MISFITS, id::SMITHY]);
        let mut asked = Vec::new();
        while !a.past_actions() {
            assert!(a.s.observe(P0) == b.s.observe(P0), "P0 told the worlds apart at {:?}", a.asks());
            asked.extend(a.asks().map(|d| d.1));
            let c = pick(&a);
            a.step(c);
            b.step(c);
        }
        assert!(a.s.observe(P0) == b.s.observe(P0));
        assert!(asked.contains(&CHOOSE) && played(&a, id::SMITHY) == 1, "{asked:?}");
    }

    /// The supplied Band of Misfits page: the card is played face up from the Supply, so the
    /// pile chosen is public. The same game with Village or Workshop chosen looks different to P1,
    /// and the sample of P1's observation keeps the choice.
    #[test]
    fn the_pile_chosen_is_shown_to_the_other_player() {
        let mut g = ready(&HAND, &[]);
        g.play(id::BAND_OF_MISFITS);
        let (mut v, mut w) = (g, g);
        v.step(card(id::VILLAGE));
        w.step(card(id::WORKSHOP));
        let (ov, ow) = (v.s.observe(P1), w.s.observe(P1));
        assert!(ov != ow, "P1 tells the choices apart");
        assert!(ov.determinize(&mut Rng::new(3)).observe(P1) == ov);
    }

    const SMALL: [&str; 6] = ["Band of Misfits", "Throne Room", "Village", "Caravan", "Workshop", "Ratcatcher"];

    /// P1, P5 and P6 of docs/design/play-in-place.md in a small scope, on real states: two
    /// players; the kingdom `SMALL`; P0 holds each hand of three of its cards (56), with two
    /// Actions and one card left in each kingdom pile; every answer at every decision of P0's
    /// Action phase and of the cards it plays, Stop in the Treasure and Buy phases, through
    /// Clean-up to P1's first decision or the end of the game. No state is merged with another: each node is one path.
    /// At every node: a decision is asked, the stack, pending entries and pinned records stay
    /// within setup's bounds, each kingdom pile holds its count at the start less the cards
    /// Workshop gained from it on the path, and every choice of Band of Misfits offers exactly
    /// the piles the rule written out allows. `cargo test --locked --lib explore_the_play_in_place
    /// -- --nocapture` prints the counts.
    #[test]
    fn explore_the_play_in_place() {
        let kinds: Vec<CardId> = SMALL.iter().map(|n| CardId::by_name(n).expect("a card")).collect();
        let (mut nodes, mut choices, mut leaves, mut ends) = (0u64, 0u64, 0u64, 0u64);
        for a in 0..6 {
            for b in a..6 {
                for c in b..6 {
                    let mut g = Game::new(&SMALL);
                    let (stack, pending, pinned) = g.bounds(&SMALL);
                    g.arrange(P0, &[kinds[a], kinds[b], kinds[c]], &[id::COPPER; 12], &[], &[]);
                    for &k in &kinds {
                        g.drain(k, supply(&g, k) - 1);
                    }
                    g.action_phase();
                    g.set_actions(2);
                    let start: Vec<u8> = kinds.iter().map(|&k| supply(&g, k)).collect();
                    let mut open = vec![(g, vec![0u8; kinds.len()])];
                    while let Some((g, gained)) = open.pop() {
                        nodes += 1;
                        let m = g.max;
                        assert!(m.stack <= stack && m.pending <= pending && m.pinned <= pinned, "{m:?}");
                        let left: Vec<u8> = kinds.iter().map(|&k| supply(&g, k)).collect();
                        let expect: Vec<u8> = start.iter().zip(&gained).map(|(s, n)| s - n).collect();
                        assert_eq!(left, expect, "the piles less the gains");
                        let Some((p, asker, _)) = g.asks() else {
                            assert!(g.s.status().over().is_some(), "a decision or the end");
                            ends += 1;
                            continue;
                        };
                        if g.turn().2 > 1 {
                            leaves += 1;
                            continue;
                        }
                        assert_eq!(p, P0);
                        let legal = g.legal();
                        if asker == CHOOSE {
                            choices += 1;
                            assert_eq!(legal, rule_over(&g, &SMALL));
                        }
                        let tried = match asker {
                            Asker::Turn(Phase::Treasure | Phase::Buy) if legal.contains(&Choice::Stop) => {
                                vec![Choice::Stop]
                            }
                            _ => legal,
                        };
                        for ch in tried {
                            let mut next = g;
                            next.step(ch);
                            let mut gained = gained.clone();
                            if let (Asker::Card(id::WORKSHOP), Choice::Card(c)) = (asker, ch) {
                                if let Some(i) = kinds.iter().position(|&k| k == c) {
                                    gained[i] += 1;
                                }
                            }
                            open.push((next, gained));
                        }
                    }
                }
            }
        }
        println!(
            "explore_the_play_in_place hands=56 nodes={nodes} band_of_misfits_choices={choices} \
             next_turns={leaves} game_ends={ends}"
        );
        assert!(choices > 0 && leaves > 0);
    }
}
