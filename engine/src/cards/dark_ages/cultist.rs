//! Two cards; the opponent gains a Ruins; then the player may play a Cultist from hand, which uses
//! no Action. Trashed, it draws its owner three cards (Dominion-Rules-DarkAges p.6).

use crate::card::prelude::*;

pub(crate) struct Cultist;

impl Behavior for Cultist {
    const ID: CardId = id::CULTIST;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

/// Its hooks play a card.
impl PlaysCards for Cultist {}

fn play(h: Hook<'_, Cultist>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.attack_others(me, Hit);
    p.ask(Another { owner: me.owner() });
}

fn trashed(h: Hook<'_, Cultist>, f: Fired) {
    h.plan().draw(f.player, 3);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Cultist> for Hit {
    fn hit(self, h: Hook<'_, Cultist>, _attacker: Me, victim: Player) {
        if let Some(ruins) = h.state().top_ruins() {
            h.plan().gain(victim, ruins, GainTo::Discard);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Another {
    owner: Player,
}

impl Decide<Cultist> for Another {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.id(card) == id::CULTIST && !s.barred(self.owner, card))
    }

    /// Cultist does not stay for the one it plays, as Vassal does not.
    fn resume(self, h: Hook<'_, Cultist>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().play(self.owner, card, Loc::Hand(self.owner), None, 1);
        }
    }
}

frames!(Cultist => enum Frame {
    then Each(EachOther<Hit>),
    ask Another(Another),
});
holds!(Hit {});
holds!(Another { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const PILES: [&str; 8] =
        ["Cultist", "Moat", "Throne Room", "Chapel", "Royal Carriage", "Overlord", "Possession", "Watchtower"];
    const RUINS: [CardId; 5] =
        [id::ABANDONED_MINE, id::RUINED_LIBRARY, id::RUINED_MARKET, id::RUINED_VILLAGE, id::SURVIVORS];
    const AGAIN: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::CULTIST), 1));

    fn ready(hand: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::SILVER; 8], &[], &[]);
        g.arrange(P1, theirs, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g
    }

    fn ruins_of(g: &Game, p: Player) -> u8 {
        RUINS.iter().map(|&c| g.count(Loc::Discard(p), c)).sum()
    }

    /// Dominion-Rules-DarkAges p.6: two cards, a Ruins for the other player, and a Cultist from hand
    /// that uses no Action, as often as the hand has one. Each Ruins gained is the one that lay on
    /// top, and the next is turned up before the next Cultist gives it.
    #[test]
    fn each_cultist_of_a_chain_gives_the_ruins_on_top() {
        let mut g = ready(&[id::CULTIST, id::CULTIST, id::CULTIST], &[id::ESTATE]);
        g.show_on_pile(id::SURVIVORS);
        g.play(id::CULTIST);
        assert_eq!((g.asks(), g.actions(), g.size(Loc::Hand(P0))), (AGAIN, 0, 4));
        assert_eq!((g.top_of_discard(P1), ruins_of(&g, P1)), (Some(id::SURVIVORS), 1));
        for played in 1..3 {
            let top = g.s.observe(P0).pile(id::SURVIVORS)[0];
            g.accepted(&[Choice::Stop, card(id::CULTIST)]);
            g.step(card(id::CULTIST));
            assert_eq!((g.top_of_discard(P1), ruins_of(&g, P1)), (Some(top), played + 1));
        }
        assert!(g.past_actions(), "no Cultist is left");
        assert_eq!((g.count(Loc::InPlay(P0), id::CULTIST), g.size(Loc::Hand(P0))), (3, 6));
        let (hidden, _) = g.s.observe(P1).face_down(id::SURVIVORS);
        assert_eq!((hidden, g.s.observe(P1).pile(id::SURVIVORS).len()), (6, 1));
    }

    /// Declined, or with no Cultist in hand, the play is over.
    #[test]
    fn the_second_cultist_may_be_kept() {
        let mut g = ready(&[id::CULTIST, id::CULTIST], &[]);
        g.play(id::CULTIST);
        g.step(Choice::Stop);
        assert!(g.past_actions());
        assert_eq!((g.count(Loc::Hand(P0), id::CULTIST), ruins_of(&g, P1)), (1, 1));
        let mut g = ready(&[id::CULTIST], &[]);
        g.play(id::CULTIST);
        assert!(g.past_actions(), "nothing is asked");
    }

    /// Moat keeps the Ruins away; the cards are drawn and the next Cultist is played all the same,
    /// an Attack of its own.
    #[test]
    fn moat_stops_the_ruins_alone() {
        let mut g = ready(&[id::CULTIST, id::CULTIST], &[id::MOAT]);
        g.play(id::CULTIST);
        g.step(card(id::MOAT));
        g.close(id::MOAT);
        assert_eq!((g.asks(), g.size(Loc::Hand(P0)), ruins_of(&g, P1)), (AGAIN, 3, 0));
        g.step(card(id::CULTIST));
        g.step(Choice::Stop);
        assert_eq!(ruins_of(&g, P1), 1);
    }

    /// With the pile empty nobody gains; the pile counts for the end of the game, once.
    #[test]
    fn an_empty_pile_gives_none_and_counts_as_one() {
        let mut g = ready(&[id::CULTIST], &[]);
        while let Some(k) = g.s.top_ruins() {
            assert_eq!(g.s.empty_supply_piles(), 0);
            g.drain(g.s.id(k), 1);
        }
        assert_eq!(RUINS.iter().map(|&c| g.count(Loc::Trash, c)).sum::<u8>(), 10);
        assert_eq!(g.s.empty_supply_piles(), 1);
        g.play(id::CULTIST);
        assert_eq!((g.size(Loc::Hand(P0)), ruins_of(&g, P1)), (2, 0));
    }

    /// The same page: trashed, it draws three. Two trashed at once draw six.
    #[test]
    fn trashed_it_draws_three() {
        for n in [1, 2] {
            let mut g = ready(&[&[id::CHAPEL][..], &[id::CULTIST; 2][..n]].concat(), &[]);
            g.play(id::CHAPEL);
            for _ in 0..n {
                g.step(card(id::CULTIST));
            }
            g.close(id::CHAPEL);
            assert!(g.past_actions(), "{:?}", g.asks());
            assert_eq!(usize::from(g.count(Loc::Hand(P0), id::SILVER)), 3 * n);
        }
    }

    /// Dominion-Rules-DarkAges p.4, p.9: the chain that the first play starts is over before Throne
    /// Room's second play.
    #[test]
    fn under_throne_room_the_chain_ends_before_the_second_play() {
        let mut g = ready(&[id::THRONE_ROOM, id::CULTIST, id::CULTIST], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::CULTIST));
        assert_eq!((g.asks(), ruins_of(&g, P1)), (AGAIN, 1));
        g.step(card(id::CULTIST));
        assert!(g.past_actions(), "no Cultist is left in hand to ask about");
        assert_eq!((ruins_of(&g, P1), g.size(Loc::Hand(P0))), (3, 6));
    }

    /// Royal Carriage plays the last Cultist again; Overlord plays one where it lies, which may play
    /// one from hand.
    #[test]
    fn played_again_or_from_the_supply_it_attacks_and_offers_the_next() {
        let mut g = ready(&[id::CULTIST], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::CULTIST);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((ruins_of(&g, P1), g.size(Loc::Hand(P0))), (2, 4));

        let mut g = ready(&[id::OVERLORD, id::CULTIST], &[]);
        let left = g.count(Loc::Supply, id::CULTIST);
        g.play(id::OVERLORD);
        g.step(card(id::CULTIST));
        assert_eq!((g.asks(), ruins_of(&g, P1)), (AGAIN, 1));
        g.step(card(id::CULTIST));
        assert_eq!((ruins_of(&g, P1), g.count(Loc::Supply, id::CULTIST)), (2, left));
    }

    /// In a possessed turn the possessor decides, and is the other player who gains the Ruins.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains_the_ruins() {
        let mut g = ready(&[id::POSSESSION], &[id::CULTIST, id::CULTIST]);
        g.play(id::POSSESSION);
        while g.turn().1 != TurnKind::Possessed {
            g.step(Choice::Stop);
        }
        g.play(id::CULTIST);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Card(id::CULTIST), 1)), Some(P0)));
        assert_eq!((ruins_of(&g, P0), ruins_of(&g, P1)), (1, 0));
    }

    /// A Watchtower trashes the Ruins as it is gained: the next one was turned up by the gain and
    /// stays where it is.
    #[test]
    fn a_ruins_trashed_as_it_is_gained_leaves_the_next_on_the_pile() {
        let mut g = ready(&[id::CULTIST], &[id::WATCHTOWER]);
        g.show_on_pile(id::RUINED_MARKET);
        g.play(id::CULTIST);
        let pile = g.s.observe(P1).pile(id::RUINED_MARKET);
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(0));
        assert_eq!((g.count(Loc::Trash, id::RUINED_MARKET), ruins_of(&g, P1)), (1, 0));
        assert_eq!((pile.len(), g.s.observe(P1).pile(id::RUINED_MARKET)), (1, pile));
    }

    /// The cards Cultist draws are its player's alone.
    #[test]
    fn the_cards_drawn_are_hidden_from_the_other_player() {
        alike(P1, drawing(&["Cultist"], id::CULTIST, 2), 1, playing(&[id::CULTIST]));
    }

    /// The Ruins are in the Supply only with a Looter, and are no pile a kingdom can name.
    #[test]
    fn only_a_looter_brings_the_ruins() {
        assert!(Game::new(&["Village"]).s.slot_of(id::SURVIVORS).is_none());
        for c in RUINS {
            assert!(Game::new(&["Cultist"]).s.slot_of(c).is_some());
            assert!(Kingdom::from_names(&["Cultist", c.name()], &[]).is_err());
        }
    }
}
