//! An Omen: a Sun, a card and an Action, then the deck's top card is shown, which goes to the hand
//! when it costs up to three coins and stays otherwise (RisingSun-2024 p.6).

use crate::card::prelude::*;

pub(crate) struct Poet;

impl Behavior for Poet {
    const ID: CardId = id::POET;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Poet>, me: Me) {
    let mut p = h.plan();
    p.take_sun(me.owner());
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.reveal_in_place(me.owner(), 1).after(Shown { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<Poet> for Shown {
    fn resume(self, h: Hook<'_, Poet>, did: Outcome) {
        let Some(card) = did.card else { return };
        if h.state().cost_of(card).le(Cost::coins(3)) {
            h.plan().top_to_hand(self.owner);
        }
    }
}

frames!(Poet => enum Frame {
    after Shown(Shown),
});
holds!(Shown { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Each play takes a Sun, draws the Copper and takes the Silver shown after it.
    #[test]
    fn each_play_takes_a_sun_a_card_and_a_cheap_card_shown() {
        for &host in Host::of(id::POET) {
            let mut g = hosted(host, id::POET, &[], &[id::COPPER, id::SILVER, id::COPPER, id::SILVER, id::GOLD]);
            host.again(&mut g);
            let n = host.plays();
            let held = [id::COPPER, id::SILVER].map(|c| u16::from(g.count(Loc::Hand(P0), c)));
            assert_eq!((held, u16::from(5 - g.sun())), ([n, n], n), "{host:?}");
        }
    }

    /// The cost as it is then, with a Highway in play; one with a Potion or Debt is not up to three.
    #[test]
    fn a_card_goes_to_the_hand_when_it_costs_up_to_three_coins_and_nothing_else() {
        for (top, highway, taken) in [
            (id::SILVER, false, true),
            (id::SMITHY, false, false),
            (id::SMITHY, true, true),
            (id::FAMILIAR, false, false),
            (id::ENGINEER, false, false),
        ] {
            let mut g = Game::new(&["Poet", "Highway", "Smithy", "Familiar", "Engineer"]);
            g.arrange(P0, &[id::POET, id::HIGHWAY], &[], &[], &[]);
            if highway {
                g.action_phase();
                g.play(id::HIGHWAY);
            }
            g.arrange(P0, &[id::POET], &[id::COPPER, top, id::GOLD], &[], &[]);
            g.action_phase();
            g.play(id::POET);
            let at = if taken { Loc::Hand(P0) } else { Loc::Deck(P0) };
            assert_eq!((g.count(at, top), g.size(Loc::Hand(P0))), (1, 1 + u16::from(taken)), "{top:?} {highway}");
            assert_eq!([P0, P1].map(|p| g.seen(p, at, top)), [1, 1], "{top:?}: shown to both");
        }
    }

    #[test]
    fn an_empty_deck_is_shuffled_and_with_no_card_left_nothing_is_shown() {
        let mut g = Game::new(&["Poet"]);
        g.arrange(P0, &[id::POET], &[id::COPPER], &[], &[id::ESTATE]);
        g.action_phase();
        g.play(id::POET);
        assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.size(Loc::Discard(P0))), (1, 0));
        g.arrange(P0, &[id::POET], &[], &[], &[]);
        g.action_phase();
        g.play(id::POET);
        assert_eq!((g.size(Loc::Hand(P0)), g.sun(), g.actions()), (0, 3, 1));
    }

    /// The card drawn is P0's alone, also once the next one was shown.
    #[test]
    fn the_other_player_does_not_learn_what_was_drawn() {
        unseen(P1, holding(&["Poet"], id::POET, 1), &[card(id::POET)]);
    }

    /// Followed twice in one play, the instructions take two Suns; a Way in their place takes none.
    #[test]
    fn a_sun_is_taken_each_time_the_instructions_are_followed() {
        let mut g = Game::traits(&["Poet"], &[], &[("Reckless", "Poet")]);
        g.arrange(P0, &[id::POET], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POET);
        assert_eq!((g.sun(), g.size(Loc::Hand(P0))), (3, 4));

        let mut g = Game::traits(&["Poet"], &["Way of the Ox"], &[]);
        g.arrange(P0, &[id::POET], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POET);
        g.step(card(id::WAY_OF_THE_OX));
        assert_eq!((g.sun(), g.actions()), (5, 2));
    }

    #[test]
    fn in_a_possessed_turn_the_possessed_player_draws() {
        let mut g = possessed(&["Poet"], &[id::POET], &[id::COPPER; 8]);
        g.play(id::POET);
        assert_eq!((g.sun(), g.size(Loc::Hand(P1))), (4, 2));
    }
}
