//! One more Action and a card, shown. The other player shows the top card of their deck and
//! leaves it. When the card drawn costs more, one coin and a victory token
//! (`docs/rules/cards/empires.md`, Chariot Race).

use crate::card::prelude::*;

pub(crate) struct ChariotRace;

impl Behavior for ChariotRace {
    const ID: CardId = id::CHARIOT_RACE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, ChariotRace>, me: Me) {
    let owner = me.owner();
    let owes = h.state().has_minus_card(owner);
    let mut p = h.plan();
    p.add_actions(1);
    // Under the -1 Card token nothing is drawn, so its player has no card to show.
    if owes {
        p.draw(owner, 1);
        p.reveal_in_place(owner.other(), 1).after(Shown { owner, mine: None });
        return;
    }
    // The card is drawn and shown (Empires rulebook p.8 as later changed). Shown where it lies
    // first, it keeps what each player learned of it in the hand; a reveal in the hand would
    // only say that one card of its kind is there.
    p.reveal_in_place(owner, 1).after(Drawn { owner });
}

/// The card drawn is shown; nothing is drawn with deck and discard pile both empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Drawn {
    owner: Player,
}

impl After<ChariotRace> for Drawn {
    fn resume(self, h: Hook<'_, ChariotRace>, did: Outcome) {
        let mut p = h.plan();
        // Back first: a draw passes over the cards still lying apart.
        p.put_back(self.owner);
        p.draw(self.owner, 1);
        p.reveal_in_place(self.owner.other(), 1).after(Shown { owner: self.owner, mine: did.card });
    }
}

/// Receives the other player's top card. With no card on either side mine does not cost more;
/// costs compare in coins, Potion and Debt, so two equal or uncomparable costs do not either.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
    mine: Option<Slot>,
}

impl After<ChariotRace> for Shown {
    fn resume(self, h: Hook<'_, ChariotRace>, did: Outcome) {
        let s = h.state();
        let more = self.mine.zip(did.card).is_some_and(|(mine, theirs)| s.cost_of(theirs).lt(s.cost_of(mine)));
        if more {
            let mut p = h.plan();
            p.add_coins(1);
            p.add_vp(self.owner, 1);
        }
    }
}

frames!(ChariotRace => enum Frame {
    after Drawn(Drawn),
    after Shown(Shown),
});
holds!(Drawn { owner });
holds!(Shown { owner } cards { mine });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 8] = [
        "Chariot Race",
        "Throne Room",
        "Royal Carriage",
        "Overlord",
        "Band of Misfits",
        "City Quarter",
        "Possession",
        "Village",
    ];
    const RACE: CardId = id::CHARIOT_RACE;

    /// P0 at its Action decision with `hand`, `mine` on top of its deck and `theirs` on P1's.
    fn ready(hand: &[CardId], mine: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P1, &[], theirs, &[], &[]);
        g.arrange(P0, hand, mine, &[], &[]);
        g.action_phase();
        g
    }

    /// Actions, coins and P0's tokens after its play of the race.
    fn after(mine: CardId, theirs: CardId) -> (u8, u16, i16) {
        let mut g = ready(&[RACE], &[mine], &[theirs]);
        g.play(RACE);
        (g.actions(), g.coins(), g.vp_tokens()[0])
    }

    /// A dearer card wins the coin and the token; an equal or cheaper one does not.
    #[test]
    fn only_a_dearer_card_wins() {
        assert_eq!(after(id::GOLD, id::SILVER), (1, 1, 1));
        assert_eq!(after(id::SILVER, id::SILVER), (1, 0, 0));
        assert_eq!(after(id::COPPER, id::ESTATE), (1, 0, 0));
    }

    /// Debt is part of the cost: a Debt cost is more than nothing, and neither more nor less
    /// than coins alone.
    #[test]
    fn debt_counts_in_the_comparison() {
        assert_eq!(after(id::CITY_QUARTER, id::COPPER), (1, 1, 1));
        assert_eq!(after(id::CITY_QUARTER, id::GOLD), (1, 0, 0));
        assert_eq!(after(id::GOLD, id::CITY_QUARTER), (1, 0, 0));
    }

    /// The card drawn is shown, and so is the other top card, which stays. With no card on one
    /// side nothing is won.
    #[test]
    fn both_cards_are_shown_and_a_missing_one_wins_nothing() {
        let mut g = ready(&[RACE], &[id::GOLD], &[id::SILVER]);
        g.play(RACE);
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::GOLD), 1);
        assert_eq!((g.seen(P0, Loc::DeckTop(P1, 1), id::SILVER), g.count(Loc::DeckTop(P1, 1), id::SILVER)), (1, 1));

        for (mine, theirs) in [(&[][..], &[id::COPPER][..]), (&[id::GOLD], &[])] {
            let mut g = ready(&[RACE], mine, theirs);
            g.play(RACE);
            assert_eq!((g.actions(), g.coins(), g.vp_tokens()), (1, 0, [0, 0]));
        }
    }

    /// Under the -1 Card token nothing is drawn: its player shows no card and wins nothing, and
    /// the other top card is still shown (Dominion-Adventures-Rules p.7).
    #[test]
    fn under_the_minus_card_token_there_is_no_card_to_compare() {
        let mut g = ready(&[RACE], &[id::GOLD], &[id::SILVER]);
        g.set_tokens(P0, 0, 0, crate::state::Tokens::MINUS_CARD);
        g.play(RACE);
        assert_eq!((g.actions(), g.coins(), g.vp_tokens(), g.tokens(P0).2), (1, 0, [0, 0], 0));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::DeckTop(P0, 1), id::GOLD)), (0, 1));
        assert_eq!(g.seen(P0, Loc::DeckTop(P1, 1), id::SILVER), 1);
    }

    /// A deck or other deck that must be shuffled first.
    #[test]
    fn an_empty_deck_is_shuffled() {
        let mut g = Game::new(&PILES);
        g.arrange(P1, &[], &[], &[], &[id::COPPER]);
        g.arrange(P0, &[RACE], &[], &[], &[id::GOLD]);
        g.action_phase();
        g.play(RACE);
        assert_eq!((g.coins(), g.vp_tokens()), (1, [1, 0]));
        assert_eq!((g.size(Loc::Deck(P1)), g.count(Loc::Hand(P0), id::GOLD)), (1, 1));
    }

    #[test]
    fn under_throne_room_royal_carriage_and_the_commands() {
        let two = [id::GOLD, id::GOLD];
        let mut g = ready(&[id::THRONE_ROOM, RACE], &two, &[id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(RACE));
        assert_eq!((g.actions(), g.coins(), g.vp_tokens()), (2, 2, [2, 0]));

        let mut g = ready(&[RACE], &two, &[id::COPPER]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(RACE);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.coins(), g.vp_tokens()), (2, [2, 0]));

        for command in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[command], &[id::GOLD], &[id::COPPER]);
            g.play(command);
            g.step(card(RACE));
            assert_eq!((g.coins(), g.vp_tokens()), (1, [1, 0]), "{command:?}");
        }
    }

    #[test]
    fn as_the_estate_s_card_and_the_way_s() {
        let mut g = Game::traits(&["Chariot Race"], &["Inheritance"], &[]);
        g.arrange(P1, &[], &[id::COPPER], &[], &[]);
        g.buy_phase(P0, &[id::GOLD, id::GOLD, id::GOLD]);
        g.step(card(id::INHERITANCE));
        if g.asks().is_some_and(|a| a.1 == Asker::Card(id::INHERITANCE)) {
            g.step(card(RACE));
        }
        g.next_turn();
        if g.turn().0 != P0 {
            g.next_turn();
        }
        g.arrange(P1, &[], &[id::COPPER], &[], &[]);
        g.arrange(P0, &[id::ESTATE], &[id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        assert_eq!((g.coins(), g.vp_tokens()), (1, [1, 0]));

        let mut g = Game::mouse(&["Village"], "Chariot Race", Rules::default(), 17);
        g.arrange(P1, &[], &[id::COPPER], &[], &[]);
        g.arrange(P0, &[id::VILLAGE], &[id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.actions(), g.coins(), g.vp_tokens()), (1, 1, [1, 0]));
    }

    /// In a possessed turn the possessed player draws and keeps the token.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[RACE], &[id::GOLD, id::COPPER], &[id::COPPER; 6], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P0, &[], &[id::COPPER], &[], &[]);
        g.play(RACE);
        assert_eq!((g.turn().1, g.coins(), g.vp_tokens()), (TurnKind::Possessed, 1, [0, 1]));
    }

    /// Two cards of one kind drawn and shown are two the other player knows of.
    #[test]
    fn a_second_card_of_a_kind_shown_is_known_too() {
        let mut g = ready(&[id::THRONE_ROOM, RACE], &[id::GOLD, id::GOLD], &[id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(RACE));
        assert_eq!(g.s.observe(P1).known(crate::Zone::Hand(P0), id::GOLD), 2);
    }

    /// With another card in the hand, the card drawn alone is shown: the worlds swap the other.
    #[test]
    fn only_the_card_drawn_is_shown_of_the_hand() {
        let w = worlds(&PILES, id::PROVINCE, id::SILVER, |g, x, y| {
            g.arrange(P1, &[], &[id::COPPER], &[], &[]);
            g.arrange(P0, &[RACE, x], &[id::GOLD, id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        let [a, b] = w.map(|mut g| {
            g.play(RACE);
            g
        });
        assert_eq!((a.known(P1, Loc::Hand(P0)), a.seen(P1, Loc::Hand(P0), id::GOLD)), (1, 1));
        assert!(a.s != b.s && a.s.observe(P1) == b.s.observe(P1));
    }

    /// The card shown where it lies is the card drawn, with more of the deck under it.
    #[test]
    fn the_card_shown_is_the_card_drawn() {
        let mut g = ready(&[RACE], &[id::GOLD, id::COPPER], &[id::SILVER]);
        g.play(RACE);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Deck(P0), id::COPPER)), (1, 1));
    }

    /// What is under the two cards shown stays unknown: the worlds swap a card under the top of
    /// each deck.
    #[test]
    fn the_cards_under_the_tops_stay_hidden() {
        for mine_differs in [true, false] {
            let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
                let under = [id::COPPER, x, y, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
                let plain = [id::COPPER; 7];
                let (mine, theirs) = if mine_differs { (under, plain) } else { (plain, under) };
                g.arrange(P1, &[], &theirs, &[], &[]);
                g.arrange(P0, &[RACE], &mine, &[], &[]);
                g.action_phase();
            });
            alike(if mine_differs { P1 } else { P0 }, w, 0, playing(&[RACE]));
        }
    }
}
