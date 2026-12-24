//! Four cards, then two discarded face up; two Actions give each other player a Curse
//! (Hinterlands-2022 p.7). With one card to discard, none is given (Q-0194).

use crate::card::prelude::*;

pub(crate) struct WitchsHut;

impl Behavior for WitchsHut {
    const ID: CardId = id::WITCHS_HUT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, WitchsHut>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 4);
    p.pick(DiscardTwo { me });
}

/// Two cards, or the whole hand when it holds fewer, shown and discarded at once: what one of them
/// does when discarded waits for the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTwo {
    me: Me,
}

impl Selects<WitchsHut> for DiscardTwo {
    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.me.owner())).min(2) as u8;
        SetSpec { from: Loc::Hand(self.me.owner()), min: n, max: n }
    }

    fn take(self, h: Hook<'_, WitchsHut>, sel: Selection) -> Spent {
        let both = h.state().selected_of(self.me.owner(), Types::ACTION) == 2;
        let mut p = h.plan();
        let spent = p.discard_selected_shown(sel);
        if both {
            p.attack_others(self.me, Hit);
        }
        spent
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<WitchsHut> for Hit {
    fn hit(self, h: Hook<'_, WitchsHut>, _attacker: Me, victim: Player) {
        if let Some(curse) = h.state().slot_of(id::CURSE) {
            h.plan().gain(victim, curse, GainTo::Discard);
        }
    }
}

frames!(WitchsHut => enum Frame {
    pick DiscardTwo(DiscardTwo),
    then Each(EachOther<Hit>),
});
holds!(DiscardTwo { me });
holds!(Hit {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 7] =
        ["Witch's Hut", "Throne Room", "Village", "Overlord", "Royal Carriage", "Moat", "Band of Misfits"];
    const DECK: [CardId; 8] = [id::VILLAGE; 8];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn discard(g: &mut Game, a: CardId, b: CardId) {
        g.step(card(a));
        g.step(card(b));
    }

    fn curses(g: &Game) -> u8 {
        g.count(Loc::Discard(P1), id::CURSE)
    }

    #[test]
    fn two_actions_discarded_give_a_curse() {
        let mut g = ready(&[id::WITCHS_HUT, id::COPPER]);
        g.play(id::WITCHS_HUT);
        assert_eq!(g.size(Loc::Hand(P0)), 5);
        discard(&mut g, id::VILLAGE, id::VILLAGE);
        assert_eq!((curses(&g), g.size(Loc::Hand(P0))), (1, 3));

        let mut g = ready(&[id::WITCHS_HUT, id::COPPER]);
        g.play(id::WITCHS_HUT);
        discard(&mut g, id::COPPER, id::VILLAGE);
        assert_eq!((curses(&g), g.known(P1, Loc::Discard(P0))), (0, 2), "both are shown");
    }

    /// One card in deck and discard pile and nothing else in hand: one discard, no Curse.
    #[test]
    fn with_one_card_or_no_curse_left() {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, &[id::WITCHS_HUT], &[], &[], &[id::VILLAGE]);
        g.action_phase();
        g.play(id::WITCHS_HUT);
        g.step(card(id::VILLAGE));
        assert_eq!((curses(&g), g.size(Loc::Hand(P0))), (0, 0));

        let mut g = ready(&[id::WITCHS_HUT]);
        g.drain(id::CURSE, 10);
        g.play(id::WITCHS_HUT);
        discard(&mut g, id::VILLAGE, id::VILLAGE);
        assert_eq!(curses(&g), 0);
    }

    #[test]
    fn a_moat_stops_the_curse() {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, &[id::WITCHS_HUT], &DECK, &[], &[]);
        g.arrange(P1, &[id::MOAT], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::WITCHS_HUT);
        g.step(card(id::MOAT));
        if g.asks().is_some_and(|(p, _, _)| p == P1) {
            g.step(Choice::Stop);
        }
        discard(&mut g, id::VILLAGE, id::VILLAGE);
        assert_eq!(curses(&g), 0);
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::WITCHS_HUT]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::WITCHS_HUT));
        discard(&mut g, id::VILLAGE, id::VILLAGE);
        discard(&mut g, id::VILLAGE, id::VILLAGE);
        assert_eq!(curses(&g), 2);

        let mut g = ready(&[id::OVERLORD]);
        g.play(id::OVERLORD);
        g.step(card(id::WITCHS_HUT));
        discard(&mut g, id::VILLAGE, id::VILLAGE);
        assert_eq!(curses(&g), 1);

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::WITCHS_HUT], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::WITCHS_HUT);
        discard(&mut g, id::VILLAGE, id::VILLAGE);
        g.step(card(id::ROYAL_CARRIAGE));
        discard(&mut g, id::VILLAGE, id::VILLAGE);
        assert_eq!(curses(&g), 2);
    }

    #[test]
    fn with_cheap_under_band_of_misfits_and_an_estate() {
        let mut g = Game::traits(&PILES, &["Inheritance", "Cheap"], &[("Cheap", "Witch's Hut")]);
        g.ask_everything();
        let k = g.slot(id::WITCHS_HUT);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::BAND_OF_MISFITS, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.set_actions(2);
        g.play(id::ESTATE);
        discard(&mut g, id::VILLAGE, id::VILLAGE);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::WITCHS_HUT));
        discard(&mut g, id::VILLAGE, id::VILLAGE);
        assert_eq!(curses(&g), 2);
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_is_cursed() {
        let mut g = Game::new(&["Witch's Hut", "Possession", "Village"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::WITCHS_HUT], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::WITCHS_HUT);
        discard(&mut g, id::VILLAGE, id::VILLAGE);
        assert_eq!(g.count(Loc::Discard(P0), id::CURSE), 1);
    }

    #[test]
    fn the_cards_drawn_and_kept_are_hidden_from_the_other_player() {
        alike(P1, drawing(&PILES, id::WITCHS_HUT, 4), 1, playing(&[id::WITCHS_HUT, id::COPPER]));
    }

    /// The worlds differ in a card drawn and kept, so the hands differ after the discards.
    #[test]
    fn the_hand_kept_is_hidden_from_the_other_player() {
        let [a, b] = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![x];
            top.extend([id::COPPER; 3]);
            top.extend([y]);
            g.arrange(P0, &[id::WITCHS_HUT, id::COPPER, id::COPPER], &top, &[], &[]);
            g.action_phase();
        })
        .map(|mut g| {
            g.play(id::WITCHS_HUT);
            discard(&mut g, id::COPPER, id::COPPER);
            g
        });
        assert!(a.s.observe(P1) == b.s.observe(P1), "the hand shows");
    }

    /// Both cards are discarded before a Tunnel among them is reacted to, so a Watchtower
    /// discarded with it does not answer the Gold; the attack comes after the reaction.
    #[test]
    fn both_are_discarded_before_either_is_reacted_to() {
        let mut g = Game::new(&["Witch's Hut", "Tunnel", "Watchtower"]);
        g.arrange(P0, &[id::WITCHS_HUT, id::TUNNEL, id::WATCHTOWER], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        g.play(id::WITCHS_HUT);
        // Picks go in the order of the kinds, so the Watchtower is the one card left to pick with it.
        g.step(card(id::TUNNEL));
        assert_eq!((offered(&g.legal()), g.size(Loc::Discard(P0))), (vec![None, Some("Tunnel")], 2));
        g.step(card(id::TUNNEL));
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.size(Loc::Discard(P0)), curses(&g)), (1, 3, 0));
        assert_ne!(g.asks().map(|a| a.2), Some(1), "no Watchtower in the hand answers");
    }
}
