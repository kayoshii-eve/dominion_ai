//! An Event: before anything else of its buyer's next turn, that player takes the deck and the discard
//! pile into the hand, trashes any number of cards, shuffles the hand into the deck and draws five
//! (`docs/rules/cards/empires.md`, Donate).

use crate::card::prelude::*;

pub(crate) struct Donate;

impl Behavior for Donate {
    const ID: CardId = id::DONATE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Donate>, buyer: Player) {
    h.plan().before_next_turn(buyer, Rebuild);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Rebuild;

impl Later<Donate> for Rebuild {
    fn resume(self, h: Hook<'_, Donate>, f: Fired) {
        let mut p = h.plan();
        p.piles_to_hand(f.player);
        p.pick(Trash { owner: f.player });
        p.then(Redraw { owner: f.player });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trash {
    owner: Player,
}

impl Selects<Donate> for Trash {
    fn subject(&self) -> Player {
        self.owner
    }

    /// Any number: a set is counted in a byte, and no deck of a game comes near it.
    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: u8::MAX }
    }

    fn take(self, h: Hook<'_, Donate>, sel: Selection) -> Spent {
        h.plan().trash_selected(sel)
    }
}

/// After all that the trash set off. What it gained into the discard pile stays there; what came to
/// the hand or onto the deck is shuffled with the rest.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Redraw {
    owner: Player,
}

impl Then<Donate> for Redraw {
    fn resume(self, h: Hook<'_, Donate>) {
        let mut p = h.plan();
        p.shuffle_hand_into_deck(self.owner);
        p.draw(self.owner, 5);
    }
}

frames!(Donate => enum Frame {
    later Rebuild(Rebuild),
    pick Trash(Trash),
    then Redraw(Redraw),
});
holds!(Rebuild {});
holds!(Trash { owner });
holds!(Redraw { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::state::Tokens;

    const DONATE: Choice = Choice::Card(id::DONATE);
    const TRASH: Asker = Asker::Card(id::DONATE);

    /// P1's turn, after one of P0's in which P0 bought `n` Donates.
    fn bought(piles: &[&str], landscapes: &[&str], n: u8) -> Game {
        let mut g = Game::traits(piles, &[&["Donate"], landscapes].concat(), &[]);
        g.arrange(P0, &[], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.set_buys(n);
        g.add_coins(1);
        for _ in 0..n {
            g.step(DONATE);
            assert_eq!((g.debt(P0), g.pending()), (8, 1));
            g.set_debt(P0, 0);
        }
        while g.turn().0 == P0 {
            g.step(Choice::Stop);
        }
        g
    }

    /// Stops up to the question which cards to trash.
    fn to_trash(g: &mut Game) {
        for _ in 0..40 {
            if g.asks().is_some_and(|a| a.1 == TRASH) {
                return;
            }
            g.step(Choice::Stop);
        }
        panic!("no trash was asked");
    }

    /// `cards` in the order a set is picked in.
    fn sorted(g: &Game, cards: &[CardId]) -> Vec<CardId> {
        let mut cards = cards.to_vec();
        cards.sort_by_key(|&c| g.slot(c));
        cards
    }

    fn zones(g: &Game, p: Player) -> [u16; 3] {
        [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p)].map(|at| g.size(at))
    }

    /// Everything is in the hand as the trash is asked, and five of what is left after it.
    #[test]
    fn the_next_turn_begins_with_the_whole_deck_in_hand() {
        let mut g = bought(&["Village"], &[], 1);
        g.arrange(P0, &[id::ESTATE; 5], &[id::GOLD, id::CURSE], &[id::COPPER; 3], &[id::SILVER, id::CURSE]);
        let trash = g.size(Loc::Trash);
        to_trash(&mut g);
        assert_eq!((g.turn().0, zones(&g, P0)), (P0, [12, 0, 0]));
        for c in sorted(&g, &[&[id::ESTATE; 5][..], &[id::CURSE; 2]].concat()) {
            g.step(card(c));
        }
        g.close(id::DONATE);
        assert_eq!((zones(&g, P0), g.size(Loc::Trash) - trash), ([5, 0, 0], 7));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)));
    }

    /// The other player sees the cards trashed and knows of the rest nothing, in the hand or the deck;
    /// the owner knows no place in the deck.
    #[test]
    fn nobody_knows_a_place_in_the_new_deck() {
        let mut g = bought(&["Village"], &[], 1);
        g.arrange(P0, &[id::ESTATE; 5], &[id::GOLD; 2], &[id::COPPER; 6], &[id::SILVER, id::SILVER]);
        to_trash(&mut g);
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::SILVER), 2, "the discard pile was in sight");
        assert_eq!(g.known(P0, Loc::Hand(P0)), 15);
        g.step(card(id::ESTATE));
        g.step(Choice::Stop);
        assert_eq!((zones(&g, P0), g.known(P1, Loc::Hand(P0))), ([5, 9, 0], 0));
        assert_eq!([P0, P1].map(|p| g.known(p, Loc::Deck(P0))), [0, 0]);
    }

    /// Before the other effects of the start of the turn: a Ratcatcher is called from the new hand.
    #[test]
    fn it_comes_before_the_start_of_the_turn() {
        let mut g = bought(&["Ratcatcher"], &[], 1);
        g.arrange(P0, &[id::ESTATE; 5], &[id::GOLD; 5], &[], &[]);
        g.to_mat(P0, id::RATCATCHER);
        to_trash(&mut g);
        for _ in 0..5 {
            g.step(card(id::ESTATE));
        }
        g.close(id::DONATE);
        assert_eq!((g.asks(), g.count(Loc::Hand(P0), id::GOLD)), (Some((P0, Asker::Turn(Phase::Start), 1)), 5));
    }

    /// Bought twice it runs twice; the second takes the five drawn and the rest up again.
    #[test]
    fn bought_twice_it_runs_twice() {
        let mut g = bought(&["Village"], &[], 2);
        g.arrange(P0, &[id::ESTATE; 5], &[id::GOLD; 5], &[], &[]);
        for left in [10, 9] {
            to_trash(&mut g);
            assert_eq!(zones(&g, P0), [left, 0, 0]);
            g.step(card(id::ESTATE));
            g.step(Choice::Stop);
        }
        assert_eq!((zones(&g, P0), g.pending()), ([5, 3, 0], 0));
        assert_eq!(g.turn().0, P0);
    }

    /// What the trash sets off comes before the shuffle: what it gains into the discard pile stays there,
    /// a card that comes back to the hand goes into the deck with it.
    #[test]
    fn what_the_trash_brings_comes_before_the_shuffle() {
        let mut g = bought(&["Hunting Grounds", "Fortress", "Market Square"], &["Tomb"], 1);
        g.arrange(P0, &[id::HUNTING_GROUNDS, id::FORTRESS], &[], &[], &[id::MARKET_SQUARE]);
        to_trash(&mut g);
        for c in sorted(&g, &[id::HUNTING_GROUNDS, id::FORTRESS]) {
            g.step(card(c));
        }
        g.close(id::DONATE);
        while !matches!(g.asks(), Some((P0, Asker::Turn(p), 0)) if p != Phase::Start) {
            let legal = g.legal();
            let pick = [id::FORTRESS, id::MARKET_SQUARE, id::HUNTING_GROUNDS, id::TOMB].map(card);
            g.step(pick.into_iter().find(|c| legal.contains(c)).unwrap_or(legal[0]));
        }
        assert_eq!(g.vp_tokens(), [2, 0]);
        // The discard pile of the Duchy, the Gold and the Market Square is shuffled in by the draw of
        // the five, which finds the Fortress alone in the deck.
        assert_eq!(zones(&g, P0), [4, 0, 0]);
        assert_eq!(g.count(Loc::Hand(P0), id::FORTRESS), 1);
    }

    /// The five are drawn, so the -1 Card token takes one.
    #[test]
    fn the_minus_card_token_takes_one_of_the_five() {
        let mut g = bought(&["Village"], &[], 1);
        g.arrange(P0, &[id::ESTATE; 5], &[id::GOLD; 5], &[], &[]);
        g.set_tokens(P0, 0, 0, Tokens::MINUS_CARD);
        to_trash(&mut g);
        g.step(Choice::Stop);
        assert_eq!((zones(&g, P0), g.s.has_minus_card(P0)), ([4, 6, 0], false));
    }

    /// The buyer's next turn of any kind: a possessed one, in which the possessor picks, and what is
    /// trashed comes back as the turn ends.
    #[test]
    fn it_runs_in_a_possessed_turn() {
        let mut g = Game::traits(&["Possession"], &["Donate"], &[]);
        g.arrange(P0, &[], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.step(DONATE);
        g.set_debt(P0, 0);
        while g.turn().0 == P0 {
            g.step(Choice::Stop);
        }
        g.arrange(P1, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.arrange(P0, &[id::ESTATE; 5], &[id::GOLD; 5], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        to_trash(&mut g);
        assert_eq!((g.turn().1, g.actor(), zones(&g, P0)), (TurnKind::Possessed, Some(P1), [10, 0, 0]));
        for _ in 0..5 {
            g.step(card(id::ESTATE));
        }
        g.step(Choice::Stop);
        assert_eq!((g.count(Loc::PossessedTrash(P0), id::ESTATE), zones(&g, P0)), (5, [5, 0, 0]));
        g.next_turn();
        assert_eq!((g.count(Loc::Discard(P0), id::ESTATE), g.pending()), (5, 0));
    }

    /// An empty deck and discard pile, and none trashed.
    #[test]
    fn with_a_hand_alone_it_gives_the_hand_back() {
        let mut g = bought(&["Village"], &[], 1);
        g.arrange(P0, &[id::ESTATE; 3], &[], &[], &[]);
        to_trash(&mut g);
        g.step(Choice::Stop);
        assert_eq!(zones(&g, P0), [3, 0, 0]);
    }
}
