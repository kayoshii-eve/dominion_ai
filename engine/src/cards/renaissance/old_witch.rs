//! Three cards. Each other player gains a Curse and then may trash a Curse from their hand
//! (`docs/rules/cards/renaissance.md`, Old Witch).

use crate::card::prelude::*;

pub(crate) struct OldWitch;

impl Behavior for OldWitch {
    const ID: CardId = id::OLD_WITCH;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, OldWitch>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<OldWitch> for Hit {
    /// The trash is offered with the Curse pile empty too.
    fn hit(self, h: Hook<'_, OldWitch>, _attacker: Me, victim: Player) {
        let curse = h.state().slot_of(id::CURSE);
        let mut p = h.plan();
        if let Some(curse) = curse {
            p.gain(victim, curse, GainTo::Discard);
        }
        p.ask(TrashCurse { victim });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashCurse {
    victim: Player,
}

impl Decide<OldWitch> for TrashCurse {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.victim)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.id(c) == id::CURSE)
    }

    fn resume(self, h: Hook<'_, OldWitch>, a: Option<Slot>) {
        let Some(curse) = a else { return };
        h.plan().trash(self.victim, curse, Loc::Hand(self.victim));
    }
}

frames!(OldWitch => enum Frame {
    ask TrashCurse(TrashCurse),
    then Each(EachOther<Hit>),
});
holds!(TrashCurse { victim });
holds!(Hit {});

#[cfg(test)]
mod tests {
    use crate::decision::Asker;
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Old Witch", "Throne Room", "Moat", "Overlord", "Royal Carriage"];
    const DECK: [CardId; 12] = [id::COPPER; 12];

    fn ready(mine: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, mine, &DECK, &[], &[]);
        g.arrange(P1, theirs, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn victim(g: &Game) -> (u8, u8) {
        (g.count(Loc::Discard(P1), id::CURSE), g.count(Loc::Hand(P1), id::CURSE))
    }

    #[test]
    fn draws_three_curses_and_offers_the_trash_of_a_curse_in_hand() {
        let mut g = ready(&[id::OLD_WITCH], &[id::CURSE, id::COPPER, id::ESTATE]);
        g.play(id::OLD_WITCH);
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::OLD_WITCH), 0)));
        assert_eq!(g.legal(), [Choice::Stop, card(id::CURSE)]);
        assert_eq!(victim(&g), (1, 1), "the gain comes before the question");
        g.step(card(id::CURSE));
        assert_eq!((g.size(Loc::Hand(P0)), victim(&g)), (3, (1, 0)));

        let mut g = ready(&[id::OLD_WITCH], &[id::CURSE, id::COPPER]);
        g.play(id::OLD_WITCH);
        g.step(Choice::Stop);
        assert_eq!(victim(&g), (1, 1));
    }

    #[test]
    fn without_a_curse_in_hand_nothing_is_asked_and_the_gained_one_stays() {
        let mut g = ready(&[id::OLD_WITCH], &[id::COPPER; 5]);
        g.play(id::OLD_WITCH);
        assert!(g.asks().is_none_or(|(p, ..)| p == P0));
        assert_eq!(victim(&g), (1, 0));
    }

    #[test]
    fn an_empty_curse_pile_still_offers_the_trash() {
        let mut g = Game::new(&PILES);
        g.drain(id::CURSE, 9);
        g.arrange(P0, &[id::OLD_WITCH], &DECK, &[], &[]);
        g.arrange(P1, &[id::CURSE, id::COPPER], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::OLD_WITCH);
        g.step(card(id::CURSE));
        assert_eq!((victim(&g), g.count(Loc::Supply, id::CURSE)), ((0, 0), 0));
    }

    #[test]
    fn a_moat_stops_the_gain_and_the_trash() {
        let mut g = ready(&[id::OLD_WITCH], &[id::MOAT, id::CURSE]);
        g.play(id::OLD_WITCH);
        g.step(card(id::MOAT));
        g.step(Choice::Stop);
        assert!(g.asks().is_none_or(|(p, ..)| p == P0));
        assert_eq!(victim(&g), (0, 1));
    }

    #[test]
    fn under_throne_room_overlord_and_royal_carriage() {
        let mut g = ready(&[id::THRONE_ROOM, id::OLD_WITCH], &[id::CURSE, id::CURSE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::OLD_WITCH));
        g.step(card(id::CURSE));
        g.step(card(id::CURSE));
        assert_eq!((g.size(Loc::Hand(P0)), victim(&g)), (6, (2, 0)));

        let mut g = ready(&[id::OVERLORD], &[id::CURSE]);
        g.play(id::OVERLORD);
        g.step(card(id::OLD_WITCH));
        g.step(card(id::CURSE));
        assert_eq!((g.size(Loc::Hand(P0)), victim(&g)), (3, (1, 0)));

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::OLD_WITCH], &DECK, &[], &[]);
        g.arrange(P1, &[id::CURSE, id::CURSE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::OLD_WITCH);
        g.step(card(id::CURSE));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::CURSE));
        assert_eq!((g.size(Loc::Hand(P0)), victim(&g)), (6, (2, 0)));
    }

    /// The possessor is the victim: the Curse and the trash are their own.
    #[test]
    fn in_a_possessed_turn_the_possessor_is_attacked() {
        let mut g = Game::new(&["Old Witch", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::OLD_WITCH], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P0, &[id::CURSE], &DECK, &[], &[]);
        let trash = g.size(Loc::Trash);
        g.play(id::OLD_WITCH);
        g.step(card(id::CURSE));
        assert_eq!((g.count(Loc::Discard(P0), id::CURSE), g.size(Loc::Trash)), (1, trash + 1));
    }

    /// The attacker's draw is hidden from the victim, and the victim's hand from the attacker.
    #[test]
    fn the_draw_and_the_victims_hand_are_hidden() {
        alike(P1, drawing(&PILES, id::OLD_WITCH, 3), 1, playing(&[id::OLD_WITCH]));
        unseen(P1, holding(&PILES, id::OLD_WITCH, 3), &[card(id::OLD_WITCH)]);
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![y];
            top.extend([id::COPPER; 8]);
            g.arrange(P0, &[id::OLD_WITCH], &DECK, &[], &[]);
            g.arrange(P1, &[x, id::CURSE, id::COPPER], &top, &[], &[]);
            g.action_phase();
        });
        alike(P0, w, 0, |g| match g.asks() {
            Some((_, Asker::Card(id::OLD_WITCH), _)) => card(id::CURSE),
            _ => playing(&[id::OLD_WITCH])(g),
        });
    }
}
