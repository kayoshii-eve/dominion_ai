//! Current rule (Q-0007: the 2019 errata replaced Dominion-Empires-Rules p.10, and the February
//! 2025 errata added the Duration limit), in our words: each time it is played, the player names
//! an Action pile in the Supply whose top card is neither a Command nor a Duration card and costs
//! at most five coins, with no Potion and no Debt, and plays that card without moving it. That
//! card is not in play, and an instruction to move it does nothing. A second play of the same
//! Overlord (Throne Room, Royal Carriage) names a pile again. This card stays in play for as
//! long as the card it played would have.

use crate::card::prelude::*;

pub(crate) struct Overlord;

impl Behavior for Overlord {
    const ID: CardId = id::OVERLORD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for Overlord {}

fn play(h: Hook<'_, Overlord>, me: Me) {
    h.plan().ask(Choose { me });
}

/// Required: with no eligible pile the decision has no legal choice and the effect ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Overlord> for Choose {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    /// Types and cost as Supply cards have them (G6), as for Band of Misfits.
    fn allows(&self, s: &State, card: Slot) -> bool {
        eligible(s.types_of(card, Whose::Nobody), s.cost_of(card))
    }

    fn resume(self, h: Hook<'_, Overlord>, card: Slot) {
        h.plan().play_supply(card, self.me);
    }
}

/// An Action that is neither a Command nor a Duration card (the February 2025 errata) and costs
/// at most five coins in every part, so a cost with a Potion or Debt never does (Q-0008).
fn eligible(types: Types, cost: Cost) -> bool {
    types.has(Types::ACTION) && !types.has(Types::COMMAND) && !types.has(Types::DURATION) && cost.le(Cost::coins(5))
}

frames!(Overlord => enum Frame {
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
        "Overlord",
        "Throne Room",
        "Village",
        "Caravan",
        "Workshop",
        "Ratcatcher",
        "Possession",
        "Festival",
        "Royal Carriage",
        "Smithy",
    ];
    const CHOOSE: Asker = Asker::Card(id::OVERLORD);
    const PAY: Choice = Choice::PAY_DEBT;
    const BASE: [CardId; 8] =
        [id::COPPER, id::SILVER, id::GOLD, id::ESTATE, id::DUCHY, id::PROVINCE, id::CURSE, id::POTION];

    fn played(g: &Game, c: CardId) -> u8 {
        g.s.played_this_turn(g.slot(c))
    }

    fn supply(g: &Game, c: CardId) -> u8 {
        g.count(Loc::Supply, c)
    }

    /// The legal answers by the rule written out (Q-0007, the February 2025 errata, Q-0008): a
    /// pile with cards left whose card is an Action, not a Command, not a Duration, and costs at
    /// most 5 coins with no Potion and no Debt, in the game's pile order.
    fn by_the_rule(g: &Game) -> Vec<Choice> {
        let piles = PILES.iter().map(|n| CardId::by_name(n).expect("a card"));
        let all: Vec<CardId> = BASE.into_iter().filter(|&c| g.s.slot_of(c).is_some()).chain(piles).collect();
        let mut out: Vec<CardId> = all
            .into_iter()
            .filter(|&c| {
                let (t, cost) = (info(c).types, info(c).cost.expect("a Supply card costs"));
                let types = t.has(Types::ACTION) && !t.has(Types::COMMAND) && !t.has(Types::DURATION);
                types && cost.coins <= 5 && !cost.potion && cost.debt == 0 && supply(g, c) > 0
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

    const HAND: [CardId; 5] = [id::OVERLORD, id::COPPER, id::COPPER, id::COPPER, id::COPPER];

    /// Q-0007: an Action costing 5 is allowed (Festival, Royal Carriage, at most 5 and not less
    /// than 5 as for Band of Misfits); not a Duration (Caravan), not a Command (Overlord itself),
    /// not a Potion cost (Possession), not an empty pile (Village, drained), never a Victory pile.
    /// Playing is compulsory: no Stop.
    #[test]
    fn the_choice_offers_the_piles_the_rule_allows_and_nothing_else() {
        let mut g = ready(&HAND, &[]);
        g.drain(id::VILLAGE, 10);
        g.play(id::OVERLORD);
        assert_eq!(g.asks(), Some((P0, CHOOSE, 0)));
        let legal = g.legal();
        assert_eq!(legal, by_the_rule(&g));
        let names = [id::THRONE_ROOM, id::WORKSHOP, id::RATCATCHER, id::FESTIVAL, id::ROYAL_CARRIAGE, id::SMITHY];
        let mut names = names.map(card).to_vec();
        names.sort_by_key(|&c| match c {
            Choice::Card(id) => g.slot(id),
            _ => unreachable!(),
        });
        assert_eq!(legal, names);
        g.accepted(&legal);
        for c in [id::ESTATE, id::OVERLORD, id::CARAVAN, id::POSSESSION, id::VILLAGE] {
            g.refused(card(c));
        }
        g.refused(Choice::Stop);
    }

    /// Q-0008 with costs no accepted card has: a Debt or Potion in the cost is never "at most 5
    /// coins", and a Duration or Command Action is never allowed.
    #[test]
    fn debt_and_potion_costs_are_never_cheap_enough() {
        let action = Types::ACTION;
        assert!(eligible(action, Cost::coins(5)), "5 coins is at most 5");
        assert!(eligible(action, Cost::coins(0)));
        assert!(!eligible(action, Cost::coins(6)));
        assert!(!eligible(action, Cost { coins: 2, potion: true, debt: 0 }), "a Potion");
        assert!(!eligible(action, Cost { coins: 0, potion: false, debt: 4 }), "Debt");
        assert!(!eligible(action, Cost { coins: 3, potion: false, debt: 1 }), "coins and Debt");
        assert!(!eligible(action.with(Types::DURATION), Cost::coins(4)), "a Duration");
        assert!(!eligible(action.with(Types::COMMAND), Cost::coins(4)), "a Command");
        assert!(!eligible(Types::TREASURE, Cost::coins(3)), "not an Action");
    }

    /// Q-0007: the Village is played where it lies, and both plays count once each. Overlord is
    /// the only card in play and is discarded at Clean-up.
    #[test]
    fn overlord_on_a_supply_village_plays_it_in_place() {
        let mut g = ready(&HAND, &[]);
        let villages = supply(&g, id::VILLAGE);
        g.play(id::OVERLORD);
        g.step(card(id::VILLAGE));
        assert_eq!((supply(&g, id::VILLAGE), g.actions()), (villages, 2));
        assert_eq!([id::OVERLORD, id::VILLAGE].map(|c| played(&g, c)), [1, 1]);
        assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::InPlay(P0), id::OVERLORD)), (1, 1));
        g.next_turn();
        assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::Discard(P0), id::OVERLORD)), (0, 1));
    }

    /// Q-0007 (the choice is made again on each play): Throne Room plays Overlord twice and each
    /// play asks, Village the first time, Workshop the second.
    #[test]
    fn throne_room_on_overlord_asks_for_each_play() {
        let hand = [id::THRONE_ROOM, id::OVERLORD, id::COPPER, id::COPPER, id::COPPER];
        let mut g = ready(&hand, &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::OVERLORD));
        assert_eq!(g.asks(), Some((P0, CHOOSE, 0)));
        g.step(card(id::VILLAGE));
        assert_eq!((g.asks(), g.legal()), (Some((P0, CHOOSE, 0)), by_the_rule(&g)), "asked again");
        g.step(card(id::WORKSHOP));
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::WORKSHOP)));
        g.step(card(id::SILVER));
        let plays = [id::OVERLORD, id::VILLAGE, id::WORKSHOP].map(|c| played(&g, c));
        assert_eq!((plays, g.actions(), g.count(Loc::Discard(P0), id::SILVER)), ([2, 1, 1], 2, 1));
    }

    /// Q-0007 and Dominion-Adventures-Rules p.15: a Royal Carriage called after Overlord's play
    /// replays Overlord, which asks again; the Carriage stays in play with it.
    #[test]
    fn royal_carriage_on_overlord_asks_again() {
        let mut g = ready(&HAND, &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::OVERLORD);
        g.step(card(id::VILLAGE));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 1)), "the window after Overlord's play");
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.asks(), g.legal()), (Some((P0, CHOOSE, 0)), by_the_rule(&g)), "asked again");
        g.step(card(id::FESTIVAL));
        let plays = [id::OVERLORD, id::VILLAGE, id::FESTIVAL].map(|c| played(&g, c));
        assert_eq!((plays, g.actions(), g.coins()), ([2, 1, 1], 4, 2));
        g.next_turn();
        g.until(P0, Phase::Action);
        assert_eq!([id::OVERLORD, id::ROYAL_CARRIAGE].map(|c| g.count(Loc::InPlay(P0), c)), [0, 0]);
    }

    /// Q-0007 and play-in-place P2 and P3: a Royal Carriage played where it lies does not move
    /// to the Tavern mat (its instruction to move itself fails), its pile keeps its cards, and
    /// Overlord stays in play.
    #[test]
    fn the_inner_card_s_move_of_itself_fails() {
        let mut g = ready(&HAND, &[]);
        let carriages = supply(&g, id::ROYAL_CARRIAGE);
        g.play(id::OVERLORD);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.actions(), played(&g, id::ROYAL_CARRIAGE)), (1, 1));
        let at = [Loc::Tavern(P0), Loc::InPlay(P0)].map(|l| g.count(l, id::ROYAL_CARRIAGE));
        assert_eq!((at, supply(&g, id::ROYAL_CARRIAGE)), ([0, 0], carriages));
        assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::InPlay(P0), id::OVERLORD)), (1, 1));
    }

    /// Play-in-place P7: the same answers with Band of Misfits and with Overlord leave the same
    /// zones and counts, the host's name swapped. Workshop is cheaper than both.
    #[test]
    fn band_of_misfits_and_overlord_play_a_workshop_alike() {
        let piles = ["Overlord", "Band of Misfits", "Workshop", "Village", "Smithy"];
        let run = |host: CardId| {
            let mut g = Game::new(&piles);
            g.arrange(P0, &[host, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            g.play(host);
            g.step(card(id::WORKSHOP));
            g.step(card(id::SILVER));
            let zones = [Loc::Hand(P0), Loc::InPlay(P0), Loc::Discard(P0), Loc::Supply];
            let at = zones.map(|l| [id::WORKSHOP, id::SILVER, id::COPPER].map(|c| g.count(l, c)));
            (at, g.count(Loc::InPlay(P0), host), played(&g, id::WORKSHOP), played(&g, host), g.actions(), g.coins())
        };
        assert_eq!(run(id::BAND_OF_MISFITS), run(id::OVERLORD));
    }

    /// Dominion2nd p.8: the cards a Supply Smithy draws are P0's to see; P1 cannot tell the
    /// worlds apart.
    #[test]
    fn the_cards_a_supply_smithy_draws_are_hidden_from_the_other_player() {
        let picks = playing(&[id::OVERLORD, id::SMITHY]);
        let asked = alike(P1, drawing(&PILES, id::OVERLORD, 3), 1, picks);
        assert!(asked.contains(&CHOOSE), "{asked:?}");
    }

    /// The card is played face up from the Supply, so the pile chosen is public, and so is the
    /// Debt each player holds (Dominion-Empires-Rules p.4): P1 tells the choices apart, and two
    /// states that differ only in P0's Debt, and the sample of P1's observation keeps both.
    #[test]
    fn the_pile_chosen_and_the_debt_are_shown_to_the_other_player() {
        let mut g = ready(&[id::FESTIVAL, id::OVERLORD, id::COPPER, id::COPPER, id::COPPER], &[]);
        g.set_debt(P0, 2);
        g.play(id::FESTIVAL);
        g.play(id::OVERLORD);
        let (mut v, mut w, mut more) = (g, g, g);
        v.step(card(id::VILLAGE));
        w.step(card(id::WORKSHOP));
        more.set_debt(P0, 3);
        let [ov, ow, om, og] = [v, w, more, g].map(|x| x.s.observe(P1));
        assert!(ov != ow, "P1 tells the choices apart");
        assert!(om != og, "P1 tells 3 Debt from 2");
        for o in [ov, om] {
            assert!(o.determinize(&mut Rng::new(3)).observe(P1) == o);
        }
    }

    /// With no pile allowed the choice has no answer of its own and the effect ends; paying off
    /// Debt is not offered in its place, so nothing is paid (`Frame::legal`).
    #[test]
    fn with_no_pile_allowed_overlord_asks_nothing_even_in_debt() {
        let mut g = Game::new(&["Overlord", "Festival"]);
        g.arrange(P0, &[id::FESTIVAL, id::OVERLORD, id::ESTATE, id::ESTATE, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.drain(id::FESTIVAL, 9);
        g.set_debt(P0, 2);
        g.play(id::FESTIVAL);
        g.play(id::OVERLORD);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)));
        assert_eq!((g.debt(P0), g.coins(), g.actions()), (2, 2, 1));
    }

    // Debt (Dominion-Empires-Rules p.4; Q-0021, the user's answer B).

    /// Buying Overlord: its cost is 8 Debt and no coins, so the coins stay, a Buy is used, and P0
    /// takes 8 Debt tokens; with Debt nothing more can be bought.
    #[test]
    fn buying_a_debt_cost_gives_its_tokens() {
        let mut g = ready(&[id::COPPER; 5], &[]);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        assert_eq!((g.asks(), g.coins(), g.buys()), (Some((P0, Asker::Turn(Phase::Buy), 0)), 5, 1));
        g.step(card(id::OVERLORD));
        assert_eq!((g.debt(P0), g.debt(P1), g.coins(), g.buys()), (8, 0, 5, 0));
        assert_eq!(g.count(Loc::Discard(P0), id::OVERLORD), 1);
        assert_eq!(g.legal(), [Choice::Stop, PAY]);
    }

    /// Dominion-Empires-Rules p.4: with Debt, no card is offered however many coins and Buys are
    /// left, only paying off and Stop; once paid off, cards are offered for the coins left.
    #[test]
    fn no_card_is_bought_while_in_debt() {
        let mut g = ready(&[id::COPPER; 5], &[]);
        g.set_debt(P0, 1);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        assert_eq!(g.legal(), [Choice::Stop, PAY], "the Treasure decision, all Treasures played");
        g.step(Choice::Stop);
        assert_eq!((g.asks().map(|a| a.1), g.coins(), g.buys()), (Some(Asker::Turn(Phase::Buy)), 5, 1));
        assert_eq!(g.legal(), [Choice::Stop, PAY]);
        for c in [id::COPPER, id::SILVER, id::OVERLORD, id::FESTIVAL] {
            g.refused(card(c));
        }
        g.step(PAY);
        assert_eq!((g.debt(P0), g.coins(), g.buys()), (0, 4, 1));
        assert!(g.legal().contains(&card(id::SMITHY)) && !g.legal().contains(&card(id::FESTIVAL)));
    }

    /// A turn may end with Debt: with no coin to pay, the Buy decision has only Stop, and the
    /// tokens stay into the next turn.
    #[test]
    fn a_turn_ends_with_debt() {
        let mut g = ready(&[id::ESTATE; 5], &[]);
        g.set_debt(P0, 3);
        g.until(P0, Phase::Buy);
        assert_eq!(g.legal(), [Choice::Stop]);
        g.next_turn();
        assert_eq!((g.turn().0, g.debt(P0)), (P1, 3));
    }

    /// Q-0021 B at each phase decision kind the accepted cards reach: the Action decision once
    /// Festival has made coins, the Treasure decision, the Buy decision. Each payment takes one
    /// coin and one Debt, uses no Buy, and asks the same decision again. With no coin, paying is
    /// not offered. The Night phase has no decision without a Night card, and none is accepted.
    #[test]
    fn debt_is_paid_at_each_phase_decision() {
        let mut g = ready(&[id::FESTIVAL, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE], &[]);
        g.set_debt(P0, 5);
        let action = Some((P0, Asker::Turn(Phase::Action), 0));
        assert!(!g.legal().contains(&PAY), "no coin yet");
        g.play(id::FESTIVAL);
        assert_eq!((g.asks(), g.coins(), g.buys()), (action, 2, 2));
        assert!(g.legal().contains(&PAY));
        g.step(PAY);
        assert_eq!((g.asks(), g.coins(), g.buys(), g.debt(P0)), (action, 1, 2, 4));
        g.step(Choice::Stop);
        let treasure = Some((P0, Asker::Turn(Phase::Treasure), 0));
        assert_eq!(g.asks(), treasure);
        g.step(PAY);
        assert_eq!((g.asks(), g.coins(), g.buys(), g.debt(P0)), (treasure, 0, 2, 3));
        assert!(!g.legal().contains(&PAY), "no coin left");
        g.play(id::COPPER);
        g.step(PAY);
        assert_eq!((g.asks(), g.coins(), g.debt(P0)), (treasure, 0, 2));
        g.play(id::COPPER);
        g.step(Choice::Stop);
        let buy = Some((P0, Asker::Turn(Phase::Buy), 0));
        assert_eq!((g.asks(), g.legal()), (buy, vec![Choice::Stop, PAY]));
        g.step(PAY);
        assert_eq!((g.turn().0, g.debt(P0)), (P1, 1), "Stop was then the only answer: the turn ended");
    }

    /// Q-0021 B, at a card's own decision: Festival makes 2 coins in the Action phase, and at
    /// Workshop's choice of a card to gain P0 pays off its 1 Debt. The same choice is asked
    /// again, now without the payment, and once it is answered the Buy decision offers cards for
    /// the coin left: the payment at the card's decision used coins that were there only then.
    #[test]
    fn debt_is_paid_at_a_card_s_decision() {
        let hand = [id::FESTIVAL, id::WORKSHOP, id::ESTATE, id::ESTATE, id::ESTATE];
        let mut g = ready(&hand, &[]);
        g.set_debt(P0, 1);
        g.play(id::FESTIVAL);
        g.play(id::WORKSHOP);
        let workshop = Some((P0, Asker::Card(id::WORKSHOP), 0));
        let before = g.legal();
        assert_eq!((g.asks(), before.last()), (workshop, Some(&PAY)));
        g.step(PAY);
        assert_eq!((g.asks(), g.coins(), g.debt(P0)), (workshop, 1, 0));
        assert_eq!(g.legal(), before[..before.len() - 1]);
        g.step(card(id::SILVER));
        g.until(P0, Phase::Buy);
        assert!(g.legal().contains(&card(id::COPPER)) && !g.legal().contains(&PAY));
    }

    /// Q-0021 B: only the player whose turn it is pays, and only at that player's decisions. P0
    /// has made coins and holds Debt; P1 holds Debt too. P1's Moat and P1's discard for Militia
    /// are P1's decisions in P0's turn: no payment there. P0's own decisions offer it.
    #[test]
    fn the_other_player_does_not_pay_in_my_turn() {
        let mut g = Game::new(&["Overlord", "Militia", "Festival", "Moat", "Village"]);
        g.arrange(P0, &[id::FESTIVAL, id::MILITIA, id::ESTATE, id::ESTATE, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.set_debt(P0, 2);
        g.set_debt(P1, 2);
        g.play(id::FESTIVAL);
        assert!(g.legal().contains(&PAY), "P0's own Action decision");
        g.play(id::MILITIA);
        let mut p1_decisions = 0;
        while g.actor() == Some(P1) {
            assert!(!g.legal().contains(&PAY), "{:?}", g.asks());
            p1_decisions += 1;
            let legal = g.legal();
            g.step(*legal.iter().find(|&&c| c != Choice::Stop).unwrap_or(&legal[0]));
        }
        assert!(p1_decisions >= 1);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)));
        assert!(g.legal().contains(&PAY), "P0's own decision again");
        assert_eq!(g.debt(P1), 2);
    }

    /// Possession (the supplied Possession page and Dominion-Empires-Rules p.4): in P1's possessed
    /// turn P0 answers P1's decisions, the payment among them. P1's Debt is the turn's player's,
    /// so it refuses P1's buys and is paid off with the turn's coins; P0's own Debt is not payable
    /// in that turn. Debt from buying goes to the possessor, P0.
    #[test]
    fn in_a_possessed_turn_the_possessor_pays_the_possessed_player_s_debt_and_takes_bought_debt() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::COPPER; 5], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g.set_debt(P0, 3);
        g.set_debt(P1, 1);
        g.until(P1, Phase::Treasure);
        g.play(id::COPPER);
        assert_eq!((g.actor(), g.legal().contains(&PAY)), (Some(P0), true));
        g.step(PAY);
        assert_eq!((g.debt(P0), g.debt(P1), g.coins()), (3, 0, 0));
        assert!(!g.legal().contains(&PAY), "P0's Debt is not paid in P1's turn");
        g.step(Choice::Mode(0));
        g.step(card(id::OVERLORD));
        assert_eq!((g.debt(P0), g.debt(P1), g.count(Loc::Discard(P0), id::OVERLORD)), (11, 0, 1));
    }

    /// A reading (empires.md, the Possession item): the Debt of a card bought in a possessed turn
    /// goes to the possessor, so the possessed player, with no Debt of their own, is not in Debt
    /// and may buy again in that turn. P1, possessed by P0, plays Festival, buys Overlord with its
    /// Debt cost, and the next Buy decision still offers cards, a second Overlord among them.
    #[test]
    fn in_a_possessed_turn_the_possessed_player_buys_again_after_buying_debt() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::FESTIVAL, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g.until(P1, Phase::Action);
        g.play(id::FESTIVAL);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P1, Phase::Buy);
        assert_eq!((g.coins(), g.buys()), (6, 2));
        g.step(card(id::OVERLORD));
        assert_eq!((g.debt(P0), g.debt(P1), g.buys()), (8, 0, 1));
        assert_eq!(g.asks(), Some((P1, Asker::Turn(Phase::Buy), 0)));
        assert!(g.legal().contains(&card(id::OVERLORD)), "P1 is not in Debt and buys again");
    }

    /// As Band of Misfits' Q-0020 test: Overlord plays a Supply Throne Room, which plays a Caravan
    /// from the hand twice. The Caravan stays, Overlord is discarded at Clean-up, and the second
    /// play's draw at the next turn is lost, since the Throne Room is not in play.
    #[test]
    fn a_supply_throne_room_s_second_caravan_play_is_lost_and_overlord_leaves() {
        let hand = [id::OVERLORD, id::CARAVAN, id::COPPER, id::COPPER, id::COPPER];
        let mut g = ready(&hand, &[id::SILVER, id::GOLD]);
        g.play(id::OVERLORD);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::CARAVAN));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), played(&g, id::CARAVAN)), (5, 2, 2));
        g.next_turn();
        let stay = [id::CARAVAN, id::OVERLORD].map(|c| g.count(Loc::InPlay(P0), c));
        assert_eq!((stay, g.count(Loc::Discard(P0), id::OVERLORD)), ([1, 0], 1));
        g.next_turn();
        assert_eq!(g.turn().0, P0);
        assert_eq!(g.size(Loc::Hand(P0)), 6, "one card: the first play's");
        g.next_turn();
        assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::Discard(P0), id::CARAVAN)), (0, 1));
    }
}
