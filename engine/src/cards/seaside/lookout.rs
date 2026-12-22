use crate::card::prelude::*;

pub(crate) struct Lookout;

impl Behavior for Lookout {
    const ID: CardId = id::LOOKOUT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// One trashed, then one discarded, the last left on top; with fewer than three cards it stops
/// where they run out (Seaside2nd p.4).
fn play(h: Hook<'_, Lookout>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.look_top(me.owner(), 3);
    p.ask(TrashOne { owner: me.owner() });
}

/// Where a card of kind `card` lies among those still looked at.
fn position(s: &State, owner: Player, card: Slot) -> Option<u8> {
    (0..s.looked(owner)).find(|&i| s.known_top(owner, i) == Some(card))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Lookout> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::zone(Loc::DeckTop(self.owner, s.looked(self.owner)))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        position(s, self.owner, card).is_some()
    }

    fn resume(self, h: Hook<'_, Lookout>, card: Slot) {
        let Some(i) = position(h.state(), self.owner, card) else { return };
        let mut p = h.plan();
        p.trash_from_deck(self.owner, i);
        p.ask(DiscardOne { owner: self.owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardOne {
    owner: Player,
}

impl Decide<Lookout> for DiscardOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::zone(Loc::DeckTop(self.owner, s.looked(self.owner)))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        position(s, self.owner, card).is_some()
    }

    fn resume(self, h: Hook<'_, Lookout>, card: Slot) {
        if let Some(i) = position(h.state(), self.owner, card) {
            h.plan().discard_from_deck(self.owner, i);
        }
    }
}

frames!(Lookout => enum Frame {
    ask TrashOne(TrashOne),
    ask DiscardOne(DiscardOne),
});
holds!(TrashOne { owner });
holds!(DiscardOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 2] = ["Lookout", "Throne Room"];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// Seaside2nd p.4: an Action; of the top three, one trashed, one discarded, one kept.
    #[test]
    fn trashes_one_discards_one_and_keeps_one() {
        let mut g = ready(&[id::LOOKOUT], &[id::ESTATE, id::GOLD, id::DUCHY, id::COPPER]);
        let trashed = g.count(Loc::Trash, id::ESTATE);
        g.play(id::LOOKOUT);
        g.step(card(id::ESTATE));
        g.step(card(id::DUCHY));
        assert_eq!((g.actions(), g.top_of_discard(P0)), (1, Some(id::DUCHY)));
        assert_eq!(g.count(Loc::Trash, id::ESTATE), trashed + 1);
        assert_eq!((g.count(Loc::DeckTop(P0, 1), id::GOLD), g.size(Loc::Deck(P0))), (1, 2));
    }

    /// Seaside2nd p.4: two cards are trashed and discarded, one is trashed, none does nothing.
    #[test]
    fn with_fewer_than_three_cards_it_stops_where_they_run_out() {
        let mut g = ready(&[id::LOOKOUT], &[id::ESTATE, id::GOLD]);
        g.play(id::LOOKOUT);
        g.step(card(id::ESTATE));
        assert_eq!((g.size(Loc::Deck(P0)), g.count(Loc::Discard(P0), id::GOLD)), (0, 1));

        let mut g = ready(&[id::LOOKOUT], &[id::ESTATE]);
        let trashed = g.count(Loc::Trash, id::ESTATE);
        g.play(id::LOOKOUT);
        assert_eq!((g.size(Loc::Deck(P0)), g.count(Loc::Trash, id::ESTATE)), (0, trashed + 1));

        let mut g = ready(&[id::LOOKOUT], &[]);
        g.play(id::LOOKOUT);
        assert_eq!((g.size(Loc::Deck(P0)), g.actions()), (0, 1));
    }

    /// Under Throne Room the second play looks at what is under the card the first kept.
    #[test]
    fn under_throne_room() {
        let top = [id::ESTATE, id::ESTATE, id::GOLD, id::DUCHY, id::PROVINCE];
        let mut g = ready(&[id::THRONE_ROOM, id::LOOKOUT], &top);
        g.play(id::THRONE_ROOM);
        g.step(card(id::LOOKOUT));
        g.step(card(id::ESTATE));
        g.step(card(id::ESTATE));
        g.step(card(id::DUCHY));
        g.step(card(id::PROVINCE));
        assert_eq!((g.actions(), g.count(Loc::DeckTop(P0, 1), id::GOLD), g.size(Loc::Deck(P0))), (2, 1, 1));
    }

    #[test]
    fn as_the_way_of_the_mouse_card() {
        let mut g = Game::mouse(&["Throne Room", "Village"], "Lookout", Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE], &[id::ESTATE, id::DUCHY, id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        g.step(card(id::ESTATE));
        g.step(card(id::DUCHY));
        assert_eq!((g.actions(), g.count(Loc::DeckTop(P0, 1), id::GOLD)), (1, 1));
    }

    /// Seaside2nd p.4: the trashed and discarded cards are public; the card put back is its
    /// owner's to know. The worlds swap it with the card under it.
    #[test]
    fn the_card_kept_is_hidden_from_the_other_player() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![id::ESTATE, id::DUCHY, x, y];
            top.extend([id::COPPER; 8]);
            g.arrange(P0, &[id::LOOKOUT], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::LOOKOUT, id::ESTATE, id::DUCHY]));
    }
}
