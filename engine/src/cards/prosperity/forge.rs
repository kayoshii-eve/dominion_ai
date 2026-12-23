//! Trash any number of cards from hand at once, then gain a card costing exactly the sum of
//! their costs in coins (Prosperity-2022 p.5). Potion and Debt are left out of the sum, and a
//! card with either in its cost cannot be gained. Trashing nothing sums to zero.

use crate::card::prelude::*;

pub(crate) struct Forge;

impl Behavior for Forge {
    const ID: CardId = id::FORGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Forge>, me: Me) {
    h.plan().pick(TrashAny { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashAny {
    owner: Player,
}

impl Selects<Forge> for TrashAny {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let held = s.size(Loc::Hand(self.owner)).min(u8::MAX.into()) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: held }
    }

    /// No card this engine runs changes a cost when a card leaves a hand, so the costs summed
    /// here are those at the gain.
    fn take(self, h: Hook<'_, Forge>, sel: Selection) -> Spent {
        let coins = h.state().selected_coins(self.owner);
        let mut p = h.plan();
        let spent = p.trash_selected(sel);
        p.ask(GainExactly { owner: self.owner, coins });
        spent
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainExactly {
    owner: Player,
    coins: u8,
}

impl Decide<Forge> for GainExactly {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card) == Cost::coins(self.coins)
    }

    fn resume(self, h: Hook<'_, Forge>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Forge => enum Frame {
    pick TrashAny(TrashAny),
    ask GainExactly(GainExactly),
});
holds!(TrashAny { owner });
holds!(GainExactly { owner } cards { coins });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::state::Rules;

    const PILES: [&str; 5] = ["Forge", "Village", "Throne Room", "Possession", "Transmute"];

    /// Every forced choice is a decision, so each trash and gain shows.
    fn game() -> Game {
        Game::with(&PILES, Rules { auto_single: false }, 17)
    }

    fn ready(hand: &[CardId]) -> Game {
        let mut g = game();
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::FORGE);
        g
    }

    /// Picks `cards` for the set in the order the engine offers them.
    fn pick_in_order(g: &mut Game, cards: &[CardId]) {
        let mut left = cards.to_vec();
        while !left.is_empty() {
            let legal = g.legal();
            let next = legal.iter().find_map(|&x| left.iter().position(|&c| x == card(c)));
            g.step(card(left.remove(next.expect("a card of the set is offered"))));
        }
    }

    fn gained(g: &Game) -> Vec<Option<&'static str>> {
        offered(&g.legal())
    }

    /// Prosperity-2022 p.5: the set goes to the trash at once; the gain costs exactly the sum
    /// and is required.
    #[test]
    fn gains_a_card_costing_exactly_the_sum() {
        let mut g = ready(&[id::FORGE, id::ESTATE, id::SILVER, id::COPPER]);
        let held = g.size(Loc::Trash);
        g.step(card(id::COPPER));
        g.step(card(id::SILVER));
        g.step(card(id::ESTATE));
        assert_eq!(g.size(Loc::Trash) - held, 3);
        assert_eq!(gained(&g), [Some("Duchy")]);
    }

    /// Nothing trashed gains a card costing nothing; Potion is left out of the sum, and a card
    /// with a Potion in its cost is not offered at the same coins.
    #[test]
    fn nothing_trashed_and_a_potion_cost_left_out() {
        let mut g = ready(&[id::FORGE, id::ESTATE]);
        g.step(Choice::Stop);
        let legal = g.legal();
        assert!(legal.contains(&card(id::COPPER)) && legal.contains(&card(id::CURSE)), "{legal:?}");
        assert_eq!(legal.len(), 2);
        let mut g = ready(&[id::FORGE, id::TRANSMUTE, id::ESTATE]);
        g.step(card(id::ESTATE));
        g.step(card(id::TRANSMUTE));
        assert_eq!(gained(&g), [Some("Estate")], "the one card costing two coins and no Potion");
        g.step(card(id::ESTATE));
        assert_eq!(g.count(Loc::Discard(P0), id::ESTATE), 1);
    }

    /// With no card at the sum the cards are still trashed; an empty hand gains a cost of zero.
    #[test]
    fn no_card_at_the_sum() {
        let mut g = ready(&[id::FORGE, id::PROVINCE, id::PROVINCE]);
        let held = g.size(Loc::Trash);
        g.step(card(id::PROVINCE));
        g.step(card(id::PROVINCE));
        assert_eq!((g.size(Loc::Trash) - held, g.size(Loc::Discard(P0))), (2, 0));
        let mut g = ready(&[id::FORGE]);
        if g.legal() == [Choice::Stop] {
            g.step(Choice::Stop);
        }
        assert_eq!(g.legal().len(), 2);
    }

    /// Under Throne Room twice; in a possessed turn the trashed cards are set aside and the
    /// possessor gains.
    #[test]
    fn under_throne_room_and_in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::THRONE_ROOM, id::FORGE, id::ESTATE, id::ESTATE], &[], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::FORGE));
        let held = g.count(Loc::Trash, id::ESTATE);
        for _ in 0..2 {
            g.step(card(id::ESTATE));
            if g.asks().is_some_and(|a| a.2 == 0) {
                g.step(Choice::Stop);
            }
            g.step(card(id::ESTATE));
        }
        assert_eq!(g.count(Loc::Trash, id::ESTATE) - held, 2);

        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::FORGE, id::ESTATE], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::FORGE);
        g.step(card(id::ESTATE));
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::ESTATE), 1);
    }

    /// With Tomb a set of any size gives a token a card, and its windows stay within the bound.
    #[test]
    fn a_large_set_with_tomb_gives_a_token_each() {
        let k = Kingdom::from_names(&PILES, &["Tomb"]).expect("Forge and Tomb run together");
        let mut g = Game::of(k, Rules { auto_single: false }, 17);
        g.action_phase();
        g.arrange(
            P0,
            &[id::FORGE, id::ESTATE, id::ESTATE, id::ESTATE, id::COPPER, id::COPPER, id::COPPER],
            &[],
            &[],
            &[],
        );
        g.play(id::FORGE);
        for c in [id::COPPER, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE, id::ESTATE] {
            g.step(card(c));
        }
        while g.asks().is_some_and(|a| a.1 != Asker::Card(id::FORGE)) {
            let legal = g.legal();
            g.step(legal[0]);
        }
        assert_eq!(g.vp_tokens(), [6, 0]);
    }

    /// A set of more than four holds the windows of its cards as one step a kind: each card
    /// still has its own, and Tomb gives a token for every one.
    #[test]
    fn each_card_of_a_large_set_has_its_window() {
        let mut g = Game::traits(&["Forge"], &["Tomb"], &[]);
        let (e, c) = (id::ESTATE, id::COPPER);
        g.arrange(P0, &[id::FORGE, e, e, e, c, c], &[], &[], &[]);
        g.action_phase();
        g.play(id::FORGE);
        pick_in_order(&mut g, &[e, e, e, c, c]);
        for _ in 0..20 {
            if g.asks().is_some_and(|a| a.1 == Asker::Card(id::FORGE)) {
                break;
            }
            let first = g.legal()[0];
            g.step(first);
        }
        assert_eq!(g.vp_tokens(), [5, 0]);
    }

    /// In a large set the cards with a trigger of their own keep a window each, so that each
    /// acts, and the stack bound counts them.
    #[test]
    fn a_large_set_of_cards_with_their_own_trigger() {
        let piles = ["Forge", "Rats"];
        let mut g = Game::new(&piles);
        let (r, e) = (id::RATS, id::ESTATE);
        g.arrange(P0, &[id::FORGE, r, r, r, e, e], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::FORGE);
        pick_in_order(&mut g, &[r, r, r, e, e]);
        assert_eq!(g.count(Loc::Hand(P0), id::COPPER), 3);
        assert!(g.max.stack <= g.bounds(&piles).0, "{:?}", g.max);
    }
}
