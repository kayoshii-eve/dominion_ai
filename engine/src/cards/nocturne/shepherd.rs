//! An Action; the player discards any number of Victory cards, shown, and draws two for each
//! (Dominion-Nocturne-Rules p.8).

use crate::card::prelude::*;

pub(crate) struct Shepherd;

impl Behavior for Shepherd {
    const ID: CardId = id::SHEPHERD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COMPANIONS: &'static [Companion] = &[Companion::Heirloom(id::PASTURE)];
}

fn play(h: Hook<'_, Shepherd>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.pick(Discard { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<Shepherd> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let held = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: held }
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::VICTORY)
    }

    fn take(self, h: Hook<'_, Shepherd>, sel: Selection) -> Spent {
        let n = sel.len();
        let mut p = h.plan();
        let spent = p.discard_selected_shown(sel);
        p.draw(self.owner, n.saturating_mul(2));
        spent
    }
}

frames!(Shepherd => enum Frame {
    pick Discard(Discard),
});
holds!(Discard { owner });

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

    const SHEPHERD: CardId = id::SHEPHERD;
    const PICK: Asker = Asker::Card(id::SHEPHERD);

    /// Dominion-Nocturne-Rules p.8: an Action; two cards for each Victory card discarded, shown.
    #[test]
    fn two_cards_for_each_victory_card_shown_and_discarded() {
        let mut g = with(&["Shepherd"], &[SHEPHERD, id::ESTATE, id::ESTATE, id::PASTURE, id::COPPER]);
        g.play(SHEPHERD);
        assert_eq!(g.legal(), [Choice::Stop, card(id::ESTATE), card(id::PASTURE)], "Victory cards only");
        g.play(id::ESTATE);
        g.play(id::ESTATE);
        g.play(id::PASTURE);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.actions()), (7, 3, 1));
        assert_eq!((g.seen(P1, Loc::Discard(P0), id::ESTATE), g.seen(P1, Loc::Discard(P0), id::PASTURE)), (2, 1));
        assert_eq!(g.known(P1, Loc::Hand(P0)), 0);
    }

    #[test]
    fn none_is_a_choice_and_a_short_deck_gives_what_there_is() {
        let mut g = with(&["Shepherd"], &[SHEPHERD, id::ESTATE]);
        g.play(SHEPHERD);
        g.step(Choice::Stop);
        assert_eq!(g.size(Loc::Hand(P0)), 1);
        let mut g = Game::new(&["Shepherd"]);
        g.arrange(P0, &[SHEPHERD, id::ESTATE], &[id::COPPER], &[], &[]);
        g.action_phase();
        g.play(SHEPHERD);
        g.play(id::ESTATE);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (2, 0), "the Estate shuffled back and drawn");
    }

    #[test]
    fn every_play_asks_again() {
        for &host in Host::of(SHEPHERD) {
            let g = hosted(host, SHEPHERD, &[id::ESTATE, id::ESTATE], &[]);
            assert_eq!(g.asks(), Some((P0, PICK, 0)), "{host:?}");
        }
    }

    #[test]
    fn a_possessed_turn_draws_for_the_possessed_player() {
        let mut g = possessed(&["Shepherd"], &[SHEPHERD, id::ESTATE], &[id::COPPER; 8]);
        g.play(SHEPHERD);
        assert_eq!(g.actor(), Some(P0));
        g.play(id::ESTATE);
        assert_eq!(g.size(Loc::Hand(P1)), 2);
    }

    /// The other player sees what is discarded and none of what is drawn.
    #[test]
    fn what_is_drawn_stays_hidden() {
        for (x, y) in [(id::COPPER, id::SILVER), (id::SILVER, id::COPPER)] {
            let w = worlds(&["Shepherd"], x, y, |g, x, y| {
                g.arrange(P0, &[id::SHEPHERD, id::ESTATE, x], &[y, id::COPPER, id::COPPER], &[], &[]);
                g.action_phase();
            });
            alike(P1, w, 1, playing(&[id::SHEPHERD, id::ESTATE]));
        }
    }
}
