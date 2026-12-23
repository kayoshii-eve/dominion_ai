//! A card and an Action; the next Boon is turned over, and the player may trash Pixie to receive
//! it twice. Otherwise it is discarded unreceived (Dominion-Nocturne-Rules p.7).

use crate::card::prelude::*;

pub(crate) struct Pixie;

impl Behavior for Pixie {
    const ID: CardId = id::PIXIE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COMPANIONS: &'static [Companion] = &[Companion::Heirloom(id::GOAT), Companion::Pile(id::WILL_O_WISP)];
}

fn play(h: Hook<'_, Pixie>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.turn_boon();
    p.ask(Offer { me });
}

/// Choosing the Boon turned over trashes Pixie for it; Stop leaves it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Offer {
    me: Me,
}

impl Decide<Pixie> for Offer {
    type Answer = Option<Turned>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Pixie>, a: Option<Turned>) {
        let owner = self.me.owner();
        let left = h.state().turned_boon();
        let mut p = h.plan();
        match (a, left) {
            (Some(Turned(boon)), _) => p.trash_this(self.me).after(Trashed { owner, boon }),
            (None, Some(boon)) => {
                p.spend_boon(owner, boon, false);
            }
            (None, None) => {}
        }
    }
}

/// A Pixie that could not be trashed (a second play) receives nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trashed {
    owner: Player,
    boon: Boon,
}

impl After<Pixie> for Trashed {
    fn resume(self, h: Hook<'_, Pixie>, did: Outcome) {
        let gone = did.moved > 0;
        let mut p = h.plan();
        if gone {
            p.receive_turned(self.owner, self.boon);
            p.receive_turned(self.owner, self.boon);
        }
        p.spend_boon(self.owner, self.boon, gone);
    }
}

frames!(Pixie => enum Frame {
    ask Offer(Offer),
    after Trashed(Trashed),
});
holds!(Offer { me });
holds!(Trashed { owner, boon });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    const COPPERS: [CardId; 16] = [id::COPPER; 16];

    /// P0 holds `hand` over Coppers, at its Action decision.
    fn with(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    const PIXIE: CardId = id::PIXIE;
    const OFFER: Asker = Asker::Card(id::PIXIE);

    fn played(boon: CardId) -> Game {
        let mut g = with(&["Pixie"], &[PIXIE]);
        g.set_boons(&[boon], &[]);
        g.play(PIXIE);
        g
    }

    /// Dominion-Nocturne-Rules p.7: a card, an Action, and the next Boon turned over; kept, Pixie
    /// discards it unreceived.
    #[test]
    fn a_boon_passed_over_is_discarded_unreceived() {
        let mut g = played(id::THE_FIELDS_GIFT);
        assert_eq!((g.asks(), g.legal()), (Some((P0, OFFER, 0)), vec![Choice::Stop, card(id::THE_FIELDS_GIFT)]));
        g.step(Choice::Stop);
        assert_eq!((g.actions(), g.coins(), g.size(Loc::Hand(P0))), (1, 0, 1));
        assert_eq!((g.boon_discard(), g.boons_kept(P0)), (vec![id::THE_FIELDS_GIFT], vec![]));
    }

    #[test]
    fn trashed_it_receives_the_boon_twice() {
        let mut g = played(id::THE_FIELDS_GIFT);
        g.step(card(id::THE_FIELDS_GIFT));
        assert_eq!((g.actions(), g.coins(), g.count(Loc::Trash, PIXIE)), (3, 2, 1));
        assert_eq!((g.boon_discard(), g.boons_kept(P0)), (vec![], vec![id::THE_FIELDS_GIFT]));
        let mut g = played(id::THE_SEAS_GIFT);
        g.step(card(id::THE_SEAS_GIFT));
        assert_eq!((g.size(Loc::Hand(P0)), g.boon_discard()), (3, vec![id::THE_SEAS_GIFT]));
    }

    /// The second play of a Throne Room finds no Pixie to trash and receives nothing.
    #[test]
    fn a_pixie_already_trashed_receives_nothing() {
        let mut g = with(&["Pixie", "Throne Room"], &[id::THRONE_ROOM, PIXIE]);
        g.set_boons(&[id::THE_FIELDS_GIFT, id::THE_MOUNTAINS_GIFT], &[]);
        g.play(id::THRONE_ROOM);
        g.play(PIXIE);
        let first = g.legal()[1];
        g.step(first);
        let second = g.legal()[1];
        let (coins, discards) = (g.coins(), g.size(Loc::Discard(P0)));
        g.step(second);
        assert_eq!((g.coins(), g.size(Loc::Discard(P0)), g.boon_deck().len()), (coins, discards, 0));
    }

    #[test]
    fn every_play_turns_a_boon() {
        for &host in Host::of(PIXIE) {
            let g = hosted(host, PIXIE, &[], &[]);
            assert_eq!(g.asks(), Some((P0, OFFER, 0)), "{host:?}");
        }
    }

    #[test]
    fn a_possessed_turn_decides_for_the_possessed_player() {
        let mut g = possessed(&["Pixie"], &[PIXIE], &[id::COPPER; 8]);
        g.set_boons(&[id::THE_SEAS_GIFT], &[]);
        g.play(PIXIE);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::THE_SEAS_GIFT));
        assert_eq!(g.size(Loc::Hand(P1)), 3);
    }
}
