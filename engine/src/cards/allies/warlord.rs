//! An Action; until its player's next turn no other player may play from the hand an Action they have
//! two copies of in play; at the start of that turn, two cards (`docs/rules/cards/allies.md`,
//! Warlord).

use crate::card::prelude::*;

pub(crate) struct Warlord;

impl Behavior for Warlord {
    const ID: CardId = id::WARLORD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Warlord>, me: Me) {
    let lasts = h.lasts();
    let mut p = h.plan();
    p.add_actions(1);
    if lasts {
        p.attack_others(me, Hit);
    }
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Warlord> for Hit {
    fn hit(self, h: Hook<'_, Warlord>, attacker: Me, _victim: Player) {
        h.plan().bar_third_copies(attacker);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Warlord> for NextTurn {
    fn resume(self, h: Hook<'_, Warlord>, f: Fired) {
        h.plan().draw(f.player, 2);
    }
}

frames!(Warlord => enum Frame {
    then Each(EachOther<Hit>),
    later NextTurn(NextTurn),
});
holds!(Hit {});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const W: CardId = id::WARLORD;

    /// P0 played `mine`; it is P1's turn, with `theirs` in hand.
    fn barred(piles: &[&str], mine: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, mine, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.set_actions(mine.len() as u8);
        for &c in mine {
            g.step(card(c));
        }
        g.next_turn();
        g.arrange(P1, theirs, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g
    }

    /// Allies-2023 p.9: the third Village cannot be played, another card can; one Warlord or two; it
    /// ends when its player's turn starts, which brings two cards each.
    #[test]
    fn a_third_copy_is_barred_until_its_player_s_turn() {
        for mine in [&[W][..], &[W, W], &[id::THRONE_ROOM, W]] {
            let hand = [id::VILLAGE, id::VILLAGE, id::VILLAGE, id::SMITHY];
            let mut g = barred(&["Battle Plan", "Village", "Smithy", "Throne Room"], mine, &hand);
            g.play(id::VILLAGE);
            g.play(id::VILLAGE);
            g.accepted(&[Choice::Stop, card(id::SMITHY)]);
            g.refused(card(id::VILLAGE));
            g.next_turn();
            let drawn = 5 + 2 * if mine.len() > 1 { 2 } else { 1 };
            assert_eq!((g.turn().0, g.size(Loc::Hand(P0)), g.pending()), (P0, drawn, 0), "{mine:?}");
            g.next_turn();
            g.arrange(P1, &[id::VILLAGE; 3], &[id::COPPER; 9], &[], &[]);
            g.action_phase();
            (0..3).for_each(|_| g.play(id::VILLAGE));
        }
    }

    /// It does not touch its own player.
    #[test]
    fn its_player_plays_as_many_as_they_like() {
        let mut g = Game::new(&["Battle Plan", "Village"]);
        g.arrange(P0, &[W, id::VILLAGE, id::VILLAGE, id::VILLAGE], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        g.play(W);
        (0..3).for_each(|_| g.play(id::VILLAGE));
    }

    /// The same page: with one in play a Throne Room may take the next from the hand and play it twice;
    /// with two it may not.
    #[test]
    fn throne_room_plays_the_second_twice_and_not_the_third() {
        let hand = [id::THRONE_ROOM, id::THRONE_ROOM, id::VILLAGE, id::VILLAGE, id::VILLAGE];
        let mut g = barred(&["Battle Plan", "Village", "Throne Room"], &[W], &hand);
        g.play(id::VILLAGE);
        g.play(id::THRONE_ROOM);
        g.step(card(id::VILLAGE));
        assert_eq!(g.actions(), 1 - 1 + 2 - 1 + 4);
        g.play(id::THRONE_ROOM);
        assert_eq!(g.count(Loc::InPlay(P1), id::VILLAGE), 2);
        assert!(!g.legal().contains(&card(id::VILLAGE)));
    }

    /// Caravans of the turn before count among the copies in play.
    #[test]
    fn a_duration_of_an_earlier_turn_counts() {
        let mut g = Game::new(&["Battle Plan", "Caravan"]);
        g.action_phase();
        g.next_turn();
        g.arrange(P1, &[id::CARAVAN, id::CARAVAN], &[id::CARAVAN, id::COPPER, id::COPPER], &[id::COPPER; 9], &[]);
        g.action_phase();
        g.play(id::CARAVAN);
        g.play(id::CARAVAN);
        g.next_turn();
        g.arrange(P0, &[W], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        g.play(W);
        g.next_turn();
        g.to_hand(P1, id::CARAVAN);
        g.action_phase();
        assert_eq!(g.count(Loc::InPlay(P1), id::CARAVAN), 2);
        g.refused(card(id::CARAVAN));
    }

    /// Every other place where a card of the hand is played: King's Court, First Mate's next of the
    /// name, Cultist's Cultist. A card played from the Supply where it lies is not barred.
    #[test]
    fn cards_that_play_from_the_hand_ask_it_too() {
        let v = id::VILLAGE;
        let piles = ["Battle Plan", "Village", "King's Court", "First Mate", "Band of Misfits"];
        let mut g = barred(&piles, &[W], &[v, v, v, id::KINGS_COURT, id::BAND_OF_MISFITS]);
        g.play(v);
        g.play(v);
        let mut misfits = g.clone();
        misfits.play(id::BAND_OF_MISFITS);
        assert!(misfits.legal().contains(&card(v)), "played where it lies");
        g.play(id::KINGS_COURT);
        assert!(!g.legal().contains(&card(v)));
        let mut mate = barred(&piles, &[W], &[id::FIRST_MATE, v, v, v]);
        mate.play(id::FIRST_MATE);
        mate.step(card(v));
        mate.step(card(v));
        assert_eq!((mate.count(Loc::InPlay(P1), v), mate.count(Loc::Hand(P1), v)), (2, 1));
        assert!(!mate.legal().contains(&card(v)));
    }

    /// A Night card that is an Action too is barred in the Night phase.
    #[test]
    fn a_werewolf_is_barred_at_night() {
        for (mine, next) in [(W, P0), (id::VILLAGE, P1)] {
            let mut g = barred(&["Battle Plan", "Werewolf", "Village"], &[mine], &[id::WEREWOLF; 3]);
            g.until(P1, Phase::Night);
            g.play(id::WEREWOLF);
            g.play(id::WEREWOLF);
            assert_eq!(g.actor(), Some(next), "with the third barred the night is over");
        }
    }

    /// Settled at the play: a Moat then keeps the next turn free.
    #[test]
    fn a_moat_shown_at_the_play_keeps_the_turn_free() {
        let mut g = Game::new(&["Battle Plan", "Moat", "Village"]);
        g.arrange(P0, &[W], &[id::COPPER; 9], &[], &[]);
        g.arrange(P1, &[id::MOAT], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        g.play(W);
        g.step(card(id::MOAT));
        g.close(id::MOAT);
        g.next_turn();
        g.arrange(P1, &[id::VILLAGE; 3], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        (0..3).for_each(|_| g.play(id::VILLAGE));
    }

    /// An Estate under Inheritance is an Action in its player's turn, and its name counts.
    #[test]
    fn inherited_estates_are_barred_by_their_own_name() {
        let mut g = Game::traits(&["Battle Plan", "Village"], &["Inheritance"], &[]);
        g.arrange(P0, &[W], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        g.play(W);
        g.next_turn();
        let village = g.slot(id::VILLAGE);
        g.run_steps(&[crate::turn::Step::Inherit { player: P1, card: Some(village) }]);
        g.arrange(P1, &[id::ESTATE, id::ESTATE, id::ESTATE, id::VILLAGE], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        g.play(id::ESTATE);
        g.refused(card(id::ESTATE));
        assert!(g.legal().contains(&card(id::VILLAGE)));
    }
}
