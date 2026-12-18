use crate::card::prelude::*;

pub(crate) struct Militia;

impl Behavior for Militia {
    const ID: CardId = id::MILITIA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Militia>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.attack_others(me, Hit);
}

/// Per victim: a hand above three cards is cut back to three by discarding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Militia> for Hit {
    fn hit(self, h: Hook<'_, Militia>, _attacker: Me, victim: Player) {
        let n = h.hand_size(victim);
        if n > 3 {
            let excess = (n - 3).min(u8::MAX as u16) as u8;
            h.plan().pick(DiscardDown { victim, excess });
        }
    }
}

/// The victim picks the cards to discard: one kind per decision, then the engine hands the
/// whole set over once. They go together: the number and the top card are public, the rest
/// hidden (assumption, Q-0009).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardDown {
    victim: Player,
    excess: u8,
}

impl Selects<Militia> for DiscardDown {
    fn subject(&self) -> Player {
        self.victim
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.victim), min: self.excess, max: self.excess }
    }

    fn take(self, h: Hook<'_, Militia>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Militia => enum Frame {
    then Each(EachOther<Hit>),
    pick Discard(DiscardDown),
});
holds!(Hit {});
holds!(DiscardDown { victim, excess });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn militia_played(p1_hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Militia"]);
        g.arrange(P0, &[id::MILITIA], &[], &[], &[]);
        g.arrange(P1, p1_hand, &[], &[], &[]);
        g.action_phase();
        g.play(id::MILITIA);
        g
    }

    /// Dominion2nd p.13: two coins for the player, then the opponent cuts the hand to three cards,
    /// picking the cards; the set goes to the discard pile at once.
    #[test]
    fn militia_gives_two_coins_then_the_opponent_keeps_three_cards() {
        let mut g = militia_played(&[id::COPPER, id::COPPER, id::COPPER, id::ESTATE, id::DUCHY]);
        assert_eq!(g.coins(), 2, "the coins come first");
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::MILITIA), 1)));
        assert_eq!(g.s.decision().map(|d| d.actor), Some(P1), "the other player chooses");
        g.step(card(id::COPPER));
        assert_eq!(g.size(Loc::Hand(P1)), 5, "nothing moves until the set is complete");
        g.step(card(id::ESTATE));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Hand(P1), id::COPPER)), (3, 2));
        assert_eq!((g.count(Loc::Discard(P1), id::COPPER), g.count(Loc::Discard(P1), id::ESTATE)), (1, 1));
        let mut last = militia_played(&[id::COPPER, id::COPPER, id::COPPER, id::ESTATE, id::DUCHY]);
        last.step(card(id::ESTATE));
        assert_eq!(last.count(Loc::Hand(P1), id::DUCHY), 0, "after Estate only Duchy is left: the engine took it");
    }

    /// The pick is required: no Stop until it is complete; each kind in hand from the last pick
    /// up that still leaves enough cards at or above it, so Duchy, the highest kind, is not a
    /// first pick when two cards must go; a card not in hand is refused.
    #[test]
    fn militia_offers_the_hand_and_no_stop() {
        let mut g = militia_played(&[id::COPPER, id::COPPER, id::SILVER, id::ESTATE, id::DUCHY]);
        assert_eq!(offered(&g.legal()), [Some("Copper"), Some("Silver"), Some("Estate")]);
        for c in [Choice::Stop, card(id::DUCHY), card(id::GOLD), card(id::MILITIA), Choice::Mode(0)] {
            g.refused(c);
        }
        g.accepted(&g.legal());
        g.step(card(id::SILVER));
        assert_eq!(offered(&g.legal()), [Some("Estate"), Some("Duchy")], "Copper is below the last pick");
        g.refused(Choice::Stop);
    }

    /// Dominion2nd p.13: whichever cards the victim picks, in whatever order the picks allow,
    /// the hand ends at three. Five cards of four kinds give seven sets of two, one way each.
    #[test]
    fn every_way_the_victim_picks_ends_with_three_cards() {
        let g = militia_played(&[id::COPPER, id::COPPER, id::SILVER, id::ESTATE, id::DUCHY]);
        let ends = g.every_end(Asker::Card(id::MILITIA));
        for e in &ends {
            assert_eq!((e.size(Loc::Hand(P1)), e.size(Loc::Discard(P1))), (3, 2));
        }
        assert_eq!(ends.len(), 7);
    }

    /// Dominion2nd p.13: a hand of exactly four loses one card, which the victim picks; no Stop
    /// before it.
    #[test]
    fn militia_cuts_a_hand_of_four_to_three() {
        let mut g = militia_played(&[id::COPPER, id::COPPER, id::SILVER, id::ESTATE]);
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::MILITIA), 1)));
        assert_eq!(offered(&g.legal()), [Some("Copper"), Some("Silver"), Some("Estate")]);
        g.refused(Choice::Stop);
        g.step(card(id::ESTATE));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Discard(P1), id::ESTATE)), (3, 1));
        assert!(g.past_actions());
    }

    /// Dominion2nd p.13: three or fewer cards, nothing to discard and no decision; an empty hand
    /// the same.
    #[test]
    fn militia_leaves_a_hand_of_three_or_fewer_alone() {
        for hand in [&[id::COPPER, id::COPPER, id::ESTATE][..], &[]] {
            let g = militia_played(hand);
            assert!(g.past_actions(), "{hand:?}");
            assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Discard(P1)), g.coins()), (hand.len() as u16, 0, 2));
        }
    }

    /// Dominion2nd p.7, assumption (Q-0009): the attacker learns how many were discarded and
    /// the top card, not the other one.
    #[test]
    fn militia_shows_the_number_discarded_and_the_top_card_only() {
        let mut g = militia_played(&[id::COPPER, id::COPPER, id::COPPER, id::ESTATE, id::DUCHY]);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        let top = g.top_of_discard(P1).expect("a top card");
        let other = if top == id::ESTATE { id::COPPER } else { id::ESTATE };
        assert_eq!((g.seen(P0, Loc::Discard(P1), top), g.seen(P0, Loc::Discard(P1), other)), (1, 0));
    }

    /// Dominion2nd p.13, p.7: the cards the victim keeps stay hidden from the attacker. Three
    /// Estates keep a mark when a private move takes one card from the hand, so showing the hand
    /// before the discard would fail this test.
    #[test]
    fn militia_leaves_the_cards_kept_in_hand_hidden_from_the_attacker() {
        let mut g = militia_played(&[id::COPPER, id::COPPER, id::ESTATE, id::ESTATE, id::ESTATE]);
        g.step(card(id::COPPER));
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Hand(P1), id::ESTATE), g.size(Loc::Hand(P1))), (3, 3));
        assert_eq!(g.known(P0, Loc::Hand(P1)), 0, "P0 knows none of the cards kept");
    }
}
