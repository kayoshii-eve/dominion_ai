//! Until its player's next turn, the first Action each other player plays in each of their turns
//! gives a card and an Action in place of its instructions; at the start of that turn, two cards
//! (`docs/rules/cards/empires.md`, Enchantress).

use crate::card::prelude::*;

pub(crate) struct Enchantress;

impl Behavior for Enchantress {
    const ID: CardId = id::ENCHANTRESS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Enchantress>, me: Me) {
    let lasts = h.lasts();
    let mut p = h.plan();
    if lasts {
        p.attack_others(me, Hit);
    }
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Enchantress> for Hit {
    fn hit(self, h: Hook<'_, Enchantress>, attacker: Me, _victim: Player) {
        h.plan().instead_for_others(attacker, FirstAction);
    }
}

/// Whoever plays it and from wherever: a card another card plays, an Estate under Inheritance, an
/// Action in the Buy phase.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FirstAction;

impl Later<Enchantress> for FirstAction {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        s.first_action(f.subject) && f.play.is_some_and(|p| s.types_of(p.card()).has(Types::ACTION))
    }

    fn resume(self, h: Hook<'_, Enchantress>, f: Fired) {
        let mut p = h.plan();
        p.draw(f.subject, 1);
        p.add_actions(1);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Enchantress> for NextTurn {
    fn resume(self, h: Hook<'_, Enchantress>, f: Fired) {
        h.plan().draw(f.player, 2);
    }
}

frames!(Enchantress => enum Frame {
    then Each(EachOther<Hit>),
    later FirstAction(FirstAction),
    later NextTurn(NextTurn),
});
holds!(Hit {});
holds!(FirstAction {});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// P0 plays `mine`, and P1 is at its next Action decision with `theirs` over ten Coppers.
    fn charmed(mut g: Game, mine: &[CardId], theirs: &[CardId]) -> Game {
        g.arrange(P0, mine, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.set_actions(mine.len() as u8);
        for &c in mine {
            g.step(card(c));
        }
        g.next_turn();
        g.arrange(P1, theirs, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g
    }

    fn has(g: &Game) -> (u8, u16, u16) {
        (g.actions(), g.coins(), g.size(Loc::Hand(P1)))
    }

    /// Dominion-Empires-Rules p.9: the first Action of the turn gives a card and an Action and nothing
    /// of its own, the second follows its instructions; two cards for the owner, and it is over.
    #[test]
    fn the_first_action_of_each_turn_gives_a_card_and_an_action_instead() {
        for mine in [&[id::ENCHANTRESS][..], &[id::ENCHANTRESS, id::ENCHANTRESS], &[id::THRONE_ROOM, id::ENCHANTRESS]] {
            let g = Game::new(&["Enchantress", "Festival", "Throne Room"]);
            let mut g = charmed(g, mine, &[id::FESTIVAL, id::FESTIVAL]);
            g.play(id::FESTIVAL);
            assert_eq!(has(&g), (1, 0, 2), "{mine:?}");
            g.play(id::FESTIVAL);
            assert_eq!(has(&g), (2, 2, 1), "{mine:?}");
            let drawn = 5 + 2 * if mine.len() > 1 { 2 } else { 1 };
            g.next_turn();
            assert_eq!((g.turn().0, g.size(Loc::Hand(P0)), g.pending()), (P0, drawn, 0), "{mine:?}");
            g.next_turn();
            g.arrange(P1, &[id::FESTIVAL], &[id::COPPER; 10], &[], &[]);
            g.action_phase();
            g.play(id::FESTIVAL);
            assert_eq!(has(&g), (2, 2, 0), "{mine:?}");
        }
    }

    /// Its owner's own first Action is not touched.
    #[test]
    fn its_owner_s_actions_are_their_own() {
        let mut g = Game::new(&["Enchantress", "Outpost", "Festival"]);
        g.arrange(P0, &[id::ENCHANTRESS, id::OUTPOST], &[id::FESTIVAL; 8], &[], &[]);
        g.action_phase();
        g.set_actions(2);
        g.play(id::ENCHANTRESS);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Hand(P0))), (P0, 5));
        g.play(id::FESTIVAL);
        assert_eq!((g.actions(), g.coins()), (2, 2));
    }

    /// Each turn has a first Action, an extra turn of the same player too.
    #[test]
    fn an_extra_turn_has_a_first_action_of_its_own() {
        let g = Game::new(&["Enchantress", "Outpost", "Village"]);
        let mut g = charmed(g, &[id::ENCHANTRESS], &[id::VILLAGE, id::OUTPOST]);
        g.play(id::VILLAGE);
        assert_eq!(has(&g), (1, 0, 2));
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Outpost));
        g.arrange(P1, &[id::VILLAGE, id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        assert_eq!(has(&g), (1, 0, 2));
        g.play(id::VILLAGE);
        assert_eq!(has(&g), (2, 0, 2));
    }

    /// A replaced Throne Room plays nothing, a replaced Attack attacks nobody though its window opens,
    /// a replaced Duration does not stay, a replaced Band of Misfits plays no card of the Supply.
    #[test]
    fn nothing_of_the_replaced_card_happens() {
        let piles = ["Enchantress", "Throne Room", "Witch", "Caravan", "Band of Misfits", "Village", "Moat"];
        for first in [id::THRONE_ROOM, id::WITCH, id::CARAVAN, id::BAND_OF_MISFITS] {
            let mut g = charmed(Game::new(&piles), &[id::ENCHANTRESS], &[first, id::VILLAGE]);
            g.arrange(P0, &[id::MOAT], &[id::COPPER; 5], &[], &[]);
            g.play(first);
            if first == id::WITCH {
                assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 1)));
                g.step(Choice::Stop);
            }
            assert_eq!((g.asks(), has(&g)), (Some((P1, Asker::Turn(Phase::Action), 0)), (1, 0, 2)), "{}", first.name());
            assert_eq!(g.count(Loc::Discard(P0), id::CURSE), 0);
            g.play(id::VILLAGE);
            assert_eq!(has(&g), (2, 0, 2), "{}: the second Action", first.name());
            g.next_turn();
            assert_eq!(g.count(Loc::InPlay(P1), first), 0, "{}", first.name());
        }
    }

    /// Dominion-Menagerie-Rules: with a Way the player uses the Way or what Enchantress says, and
    /// never the card's own instructions; the second Action offers those and the Way.
    #[test]
    fn with_a_way_the_player_uses_one_of_the_two() {
        let way = id::WAY_OF_THE_SHEEP;
        for choice in [id::ENCHANTRESS, way] {
            let mut g = Game::traits(&["Enchantress", "Festival"], &["Way of the Sheep"], &[]);
            g.arrange(P0, &[id::ENCHANTRESS], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            g.play(id::ENCHANTRESS);
            g.step(Choice::Stop);
            g.next_turn();
            g.arrange(P1, &[id::FESTIVAL, id::FESTIVAL], &[id::COPPER; 10], &[], &[]);
            g.action_phase();
            g.play(id::FESTIVAL);
            assert_eq!(g.asks(), Some((P1, Asker::Turn(Phase::Action), 2)));
            g.accepted(&[id::ENCHANTRESS, way].map(card));
            g.refused(Choice::Stop);
            g.step(card(choice));
            if choice == way {
                assert_eq!(has(&g), (0, 2, 1));
                continue;
            }
            assert_eq!(has(&g), (1, 0, 2));
            g.play(id::FESTIVAL);
            g.accepted(&[Choice::Stop, card(way)]);
            g.refused(card(id::ENCHANTRESS));
        }
    }

    /// A Moat shown to it, and a Lighthouse, leave the next turn alone.
    #[test]
    fn a_player_it_does_not_affect_plays_as_ever() {
        for guard in [id::MOAT, id::LIGHTHOUSE] {
            let mut g = Game::new(&["Enchantress", "Moat", "Lighthouse", "Festival"]);
            g.action_phase();
            g.next_turn();
            g.arrange(P1, &[guard], &[id::MOAT; 8], &[], &[]);
            g.action_phase();
            if guard == id::LIGHTHOUSE {
                g.play(guard);
            }
            g.next_turn();
            g.arrange(P0, &[id::ENCHANTRESS], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            g.play(id::ENCHANTRESS);
            g.step(if guard == id::MOAT { card(guard) } else { Choice::Stop });
            g.close(id::MOAT);
            g.next_turn();
            g.arrange(P1, &[id::FESTIVAL], &[id::COPPER; 10], &[], &[]);
            g.action_phase();
            let coins = g.coins();
            g.play(id::FESTIVAL);
            assert_eq!((g.actions(), g.coins() - coins), (2, 2), "{}", guard.name());
        }
    }

    /// In a possessed turn the first Action is the possessed player's, and theirs the card drawn.
    #[test]
    fn in_a_possessed_turn_the_possessed_player_s_first_action_is_replaced() {
        let mut g = Game::new(&["Enchantress", "Possession", "Festival"]);
        g.arrange(P0, &[id::ENCHANTRESS, id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::FESTIVAL, id::FESTIVAL], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.set_actions(2);
        g.play(id::ENCHANTRESS);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Possessed));
        g.play(id::FESTIVAL);
        assert_eq!(has(&g), (1, 0, 2));
        g.play(id::FESTIVAL);
        assert_eq!(has(&g), (2, 2, 1));
    }

    /// The Estate under Inheritance is an Action too: replaced, it does not play the card set aside.
    #[test]
    fn a_replaced_estate_plays_no_inherited_card() {
        let mut g = Game::traits(&["Enchantress", "Village"], &["Inheritance"], &[]);
        g.buy_phase(P1, &[id::GOLD, id::GOLD, id::SILVER]);
        g.set_buys(2);
        // The Village is the only card it may set aside.
        g.step(card(id::INHERITANCE));
        g.next_turn();
        g.arrange(P0, &[id::ENCHANTRESS], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::ENCHANTRESS);
        g.next_turn();
        g.arrange(P1, &[id::ESTATE, id::ESTATE], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        assert_eq!((has(&g), g.played(id::VILLAGE)), ((1, 0, 2), 0));
        g.play(id::ESTATE);
        assert_eq!((has(&g), g.played(id::VILLAGE)), ((2, 0, 2), 1));
    }
}
