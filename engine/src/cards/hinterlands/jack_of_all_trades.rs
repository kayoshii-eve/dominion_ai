//! Four things in order, each done whether or not the one before could be: a Silver is gained;
//! the top card of the deck is looked at, to be discarded or put back; cards are drawn up to
//! five in hand; a card that is not a Treasure may be trashed (Hinterlands-2022 p.5).

use crate::card::prelude::*;

pub(crate) struct JackOfAllTrades;

impl Behavior for JackOfAllTrades {
    const ID: CardId = id::JACK_OF_ALL_TRADES;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, JackOfAllTrades>, me: Me) {
    let owner = me.owner();
    let silver = h.state().slot_of(id::SILVER);
    let mut p = h.plan();
    if let Some(silver) = silver {
        p.gain(owner, silver, GainTo::Discard);
    }
    p.look_top(owner, 1);
    p.ask(Top { owner });
    p.put_back(owner);
    p.then(Fill { owner });
    p.ask(TrashOne { owner });
}

modes!(
    pub(crate) enum Fate {
        Discard,
        Back,
    }
);

/// Asked only while there is a looked-at card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Top {
    owner: Player,
}

impl Decide<JackOfAllTrades> for Top {
    type Answer = Fate;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, _a: Fate) -> bool {
        s.looked(self.owner) > 0
    }

    fn resume(self, h: Hook<'_, JackOfAllTrades>, a: Fate) {
        let Some(card) = h.state().known_top(self.owner, 0) else { return };
        if a == Fate::Discard {
            h.plan().discard(self.owner, card, Loc::DeckTop(self.owner, 1));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Fill {
    owner: Player,
}

impl Then<JackOfAllTrades> for Fill {
    fn resume(self, h: Hook<'_, JackOfAllTrades>) {
        let short = 5u16.saturating_sub(h.hand_size(self.owner)) as u8;
        if short > 0 {
            h.plan().draw_up(self.owner, short);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<JackOfAllTrades> for TrashOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| !s.types_of(card).has(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, JackOfAllTrades>, a: Option<Slot>) {
        let Some(card) = a else { return };
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(JackOfAllTrades => enum Frame {
    ask Top(Top),
    then Fill(Fill),
    ask TrashOne(TrashOne),
});
holds!(Top { owner });
holds!(Fill { owner });
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 6] =
        ["Jack of All Trades", "Throne Room", "Village", "Overlord", "Royal Carriage", "Band of Misfits"];
    const DISCARD: Choice = Choice::Mode(0);
    const BACK: Choice = Choice::Mode(1);

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// Plays the card on the table: the top card's fate, then the trash.
    fn finish(g: &mut Game, fate: Choice, trash: Choice) {
        g.step(fate);
        g.step(trash);
    }

    fn silvers(g: &Game) -> u8 {
        g.count(Loc::Discard(P0), id::SILVER)
    }

    #[test]
    fn does_the_four_things_in_order() {
        let top = [id::ESTATE, id::DUCHY, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::GOLD];
        let mut g = ready(&[id::JACK_OF_ALL_TRADES, id::CURSE], &top);
        g.play(id::JACK_OF_ALL_TRADES);
        assert_eq!(silvers(&g), 1);
        g.step(DISCARD);
        assert_eq!((g.count(Loc::Discard(P0), id::ESTATE), g.size(Loc::Hand(P0))), (1, 5));
        g.refused(card(id::COPPER));
        g.step(card(id::CURSE));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Trash, id::CURSE) > 0), (4, true));

        let mut g = ready(&[id::JACK_OF_ALL_TRADES], &top);
        g.play(id::JACK_OF_ALL_TRADES);
        finish(&mut g, BACK, Choice::Stop);
        assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.size(Loc::Hand(P0))), (1, 5));
    }

    /// Five in hand already draws nothing; an empty deck and discard pile but for the gained
    /// Silver shuffles it in for the look; an empty Silver pile gains nothing and goes on.
    #[test]
    fn with_a_full_hand_an_empty_deck_or_no_silver() {
        let mut g =
            ready(&[id::JACK_OF_ALL_TRADES, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::GOLD]);
        g.play(id::JACK_OF_ALL_TRADES);
        finish(&mut g, BACK, Choice::Stop);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (5, 1));

        let mut g = ready(&[id::JACK_OF_ALL_TRADES], &[]);
        g.play(id::JACK_OF_ALL_TRADES);
        finish(&mut g, BACK, Choice::Stop);
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), silvers(&g)), (1, 0));

        let mut g = ready(&[id::JACK_OF_ALL_TRADES], &[]);
        g.drain(id::SILVER, 40);
        g.play(id::JACK_OF_ALL_TRADES);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Hand(P0)), silvers(&g)), (0, 0));
    }

    #[test]
    fn under_cards_that_play_it() {
        let deck = [id::COPPER; 7];
        let mut g = ready(&[id::THRONE_ROOM, id::JACK_OF_ALL_TRADES], &deck);
        g.play(id::THRONE_ROOM);
        g.step(card(id::JACK_OF_ALL_TRADES));
        finish(&mut g, BACK, Choice::Stop);
        finish(&mut g, BACK, Choice::Stop);
        assert_eq!((silvers(&g), g.size(Loc::Hand(P0))), (2, 5));

        for command in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[command], &deck);
            g.play(command);
            g.step(card(id::JACK_OF_ALL_TRADES));
            finish(&mut g, BACK, Choice::Stop);
            assert_eq!((silvers(&g), g.size(Loc::Hand(P0))), (1, 5), "{}", command.name());
        }

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::JACK_OF_ALL_TRADES], &deck, &[], &[]);
        g.action_phase();
        g.play(id::JACK_OF_ALL_TRADES);
        finish(&mut g, BACK, Choice::Stop);
        g.step(card(id::ROYAL_CARRIAGE));
        finish(&mut g, DISCARD, Choice::Stop);
        assert_eq!((silvers(&g), g.size(Loc::Hand(P0))), (2, 5));
    }

    #[test]
    fn by_an_inherited_estate() {
        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        g.ask_everything();
        let k = g.slot(id::JACK_OF_ALL_TRADES);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ESTATE], &[id::COPPER; 7], &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        finish(&mut g, BACK, Choice::Stop);
        assert_eq!((silvers(&g), g.size(Loc::Hand(P0))), (1, 5));
    }

    /// The possessor gains the Silver; the trashed card is set aside.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Jack of All Trades", "Possession"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::JACK_OF_ALL_TRADES, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::JACK_OF_ALL_TRADES);
        finish(&mut g, BACK, card(id::ESTATE));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::PossessedTrash(P1), id::ESTATE)), (1, 1));
    }

    /// The card looked at and the cards drawn are P0's alone.
    #[test]
    fn the_looked_at_and_drawn_cards_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![x];
            top.extend([id::COPPER; 10]);
            top.push(y);
            g.arrange(P0, &[id::JACK_OF_ALL_TRADES], &top, &[], &[]);
            g.action_phase();
        });
        let mut play = playing(&[id::JACK_OF_ALL_TRADES, id::COPPER]);
        alike(P1, w, 1, |g| match g.asks() {
            Some((_, Asker::Card(id::JACK_OF_ALL_TRADES), 0)) => BACK,
            _ => play(g),
        });
    }

    #[test]
    fn a_card_put_back_is_drawn_first() {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(
            P0,
            &[id::JACK_OF_ALL_TRADES],
            &[id::GOLD, id::DUCHY, id::ESTATE, id::CURSE, id::COPPER, id::COPPER],
            &[],
            &[],
        );
        g.action_phase();
        g.play(id::JACK_OF_ALL_TRADES);
        g.step(BACK);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (1, 5, 1));
    }
}
