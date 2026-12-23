//! Gains a card costing at most as many coins as there are differently named cards in play,
//! itself included; when that card is a Victory card, Horn of Plenty is trashed
//! (CornucopiaGuilds-2024 p.6). In a possessed turn the possessor gains it and the Horn stays.

use crate::card::prelude::*;

pub(crate) struct HornOfPlenty;

impl Behavior for HornOfPlenty {
    const ID: CardId = id::HORN_OF_PLENTY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    /// It asks which card to gain.
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

/// The names are counted as the card is played.
fn play(h: Hook<'_, HornOfPlenty>, me: Me) {
    let cap = Cost::coins(h.state().names(Loc::InPlay(me.owner())));
    h.plan().ask(Choose { me, cap });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
    cap: Cost,
}

impl Decide<HornOfPlenty> for Choose {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, HornOfPlenty>, card: Slot) {
        h.plan().gain(self.me.owner(), card, GainTo::Discard).after(Gained { me: self.me });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained {
    me: Me,
}

impl After<HornOfPlenty> for Gained {
    fn resume(self, h: Hook<'_, HornOfPlenty>, did: Outcome) {
        let victory = did.moved > 0 && did.card.is_some_and(|c| h.state().types_of(c).has(Types::VICTORY));
        if victory {
            h.plan().trash_this(self.me);
        }
    }
}

frames!(HornOfPlenty => enum Frame {
    ask Choose(Choose),
    after Gained(Gained),
});
holds!(Choose { me } cards { cap });
holds!(Gained { me });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Horn of Plenty", "Village", "Smithy", "Caravan", "Familiar"];

    const HORN: CardId = id::HORN_OF_PLENTY;

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g
    }

    /// The dearest coins among the cards offered.
    fn cap(g: &Game) -> u8 {
        let cost = |c: &Choice| match c {
            Choice::Card(c) => crate::ids::info(*c).cost.map(|c| (c.coins, c.potion)),
            _ => None,
        };
        let offered: Vec<(u8, bool)> = g.legal().iter().filter_map(cost).collect();
        assert!(offered.iter().all(|&(_, potion)| !potion), "{:?}", g.legal());
        offered.iter().map(|&(n, _)| n).max().expect("a card")
    }

    /// CornucopiaGuilds-2024 p.6: the names in play, this card's too, cap the gain.
    #[test]
    fn gains_up_to_the_names_in_play() {
        let mut g = ready(&[HORN]);
        g.play(HORN);
        assert_eq!(g.asks(), Some((P0, Asker::Card(HORN), 0)));
        assert_eq!(cap(&g), 0);
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Discard(P0), id::COPPER), g.count(Loc::InPlay(P0), HORN)), (1, 1));

        let mut g = ready(&[id::VILLAGE, id::VILLAGE, id::VILLAGE, id::COPPER, id::SILVER, HORN]);
        for c in [id::VILLAGE, id::VILLAGE, id::VILLAGE] {
            g.play(c);
        }
        for c in [id::COPPER, id::SILVER, HORN] {
            g.play(c);
        }
        assert_eq!(cap(&g), 4);
    }

    #[test]
    fn counts_a_duration_left_from_the_turn_before() {
        let mut g = ready(&[id::CARAVAN]);
        g.play(id::CARAVAN);
        g.next_turn();
        g.next_turn();
        g.arrange(P0, &[HORN], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(HORN);
        assert_eq!((g.count(Loc::InPlay(P0), id::CARAVAN), cap(&g)), (1, 2));
    }

    #[test]
    fn a_victory_card_trashes_it() {
        let mut g = ready(&[id::VILLAGE, id::COPPER, HORN]);
        g.play(id::VILLAGE);
        g.play(id::COPPER);
        g.play(HORN);
        let trashed = g.count(Loc::Trash, HORN);
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::InPlay(P0), HORN), g.count(Loc::Trash, HORN)), (0, trashed + 1));
        assert_eq!(g.count(Loc::Discard(P0), id::ESTATE), 1);
    }

    #[test]
    fn play_all_treasures_leaves_it() {
        let g = ready(&[id::COPPER, id::COPPER, HORN]);
        let mut g2 = g;
        let all = g2.legal().into_iter().find(|c| matches!(c, Choice::Mode(_))).expect("play all");
        g2.step(all);
        assert_eq!((g2.count(Loc::Hand(P0), HORN), g2.count(Loc::InPlay(P0), id::COPPER)), (1, 2));
    }

    #[test]
    fn with_no_card_at_the_cap_it_only_enters_play() {
        let mut g = ready(&[HORN]);
        g.ask_everything();
        for (c, n) in [(id::COPPER, 46), (id::CURSE, 10)] {
            g.drain(c, n);
        }
        g.play(HORN);
        assert_eq!(g.count(Loc::InPlay(P0), HORN), 1);
    }

    /// Alchemy p.5 and the wiki's page on Possession: the possessor gains, and the Horn stays.
    #[test]
    fn in_a_possessed_turn_a_victory_card_leaves_it() {
        let mut g = possessed(&PILES, &[id::VILLAGE, id::COPPER, HORN], &[id::COPPER; 8]);
        g.play(id::VILLAGE);
        g.play(id::COPPER);
        g.play(HORN);
        assert_eq!(g.actor(), Some(P0));
        let before = g.count(Loc::Discard(P0), id::ESTATE);
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::InPlay(P1), HORN), g.count(Loc::Discard(P0), id::ESTATE)), (1, before + 1));
    }

    /// The second follow of a Reckless play counts without the card the first one trashed.
    #[test]
    fn reckless_gains_a_victory_card_first() {
        let piles = ["Horn of Plenty", "Village"];
        let mut g = Game::traits(&piles, &["Reckless"], &[("Reckless", "Horn of Plenty")]);
        g.arrange(P0, &[id::VILLAGE, id::COPPER, HORN], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        for c in [id::VILLAGE, id::COPPER, HORN] {
            g.play(c);
        }
        assert_eq!(cap(&g), 3);
        let trashed = g.count(Loc::Trash, HORN);
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Trash, HORN), cap(&g)), (trashed + 1, 2));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Trash, HORN), g.count(Loc::Discard(P0), id::ESTATE)), (trashed + 1, 2));
    }
}
