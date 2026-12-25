//! A card and an Action; its player may show an Attack in hand, which stays there, for a card; then
//! they may turn a pile of the Supply (`docs/rules/cards/allies.md`, Battle Plan).

use crate::card::prelude::*;

pub(crate) struct BattlePlan;

impl Behavior for BattlePlan {
    const ID: CardId = id::BATTLE_PLAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, BattlePlan>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.ask(ShowAttack { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ShowAttack {
    owner: Player,
}

impl Decide<BattlePlan> for ShowAttack {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::ATTACK))
    }

    fn resume(self, h: Hook<'_, BattlePlan>, a: Option<Slot>) {
        let mut p = h.plan();
        if let Some(card) = a {
            p.reveal(self.owner, card);
            p.draw(self.owner, 1);
        }
        p.ask(Turn { owner: self.owner });
    }
}

/// Any pile may be turned. Only those a turn changes are offered: a turn of any other is the same as
/// none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Turn {
    owner: Player,
}

impl Decide<BattlePlan> for Turn {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|top| s.rotates(top))
    }

    fn resume(self, h: Hook<'_, BattlePlan>, a: Option<Slot>) {
        if let Some(top) = a {
            h.plan().rotate(top);
        }
    }
}

frames!(BattlePlan => enum Frame {
    ask ShowAttack(ShowAttack),
    ask Turn(Turn),
});
holds!(ShowAttack { owner });
holds!(Turn { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::{Kingdom, SetupError};
    use crate::view::{Entry, Verb};

    const BP: CardId = id::BATTLE_PLAN;
    const CLASHES: [CardId; 4] = [BP, id::ARCHER, id::WARLORD, id::TERRITORY];

    fn ready(piles: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g
    }

    /// The pile of `c` from the top down, as the other player sees it.
    fn pile(g: &Game, c: CardId) -> Vec<CardId> {
        g.s.observe(P1).pile(c)
    }

    fn runs(cards: &[(CardId, usize)]) -> Vec<CardId> {
        cards.iter().flat_map(|&(c, n)| vec![c; n]).collect()
    }

    /// Allies-2023 p.6: the card first, then the Attack shown, which stays in hand and both know, its
    /// card, and last the turn of a pile.
    #[test]
    fn a_card_then_an_attack_shown_for_another_then_a_pile_turned() {
        let mut g = ready(&["Battle Plan", "Militia", "Village"], &[BP, id::COPPER], &[id::MILITIA, id::VILLAGE]);
        g.play(BP);
        assert_eq!((g.asks(), g.actions()), (Some((P0, Asker::Card(BP), 0)), 1));
        g.accepted(&[Choice::Stop, card(id::MILITIA)]);
        let log = g.log_of_choice(card(id::MILITIA), P1);
        assert!(log
            .iter()
            .any(|e| matches!(e, Entry::Moved { verb: Verb::Reveal, cards, .. } if cards == &[id::MILITIA])));
        g.step(card(id::MILITIA));
        let hand = Loc::Hand(P0);
        assert_eq!((g.size(hand), g.count(hand, id::MILITIA), g.count(hand, id::VILLAGE)), (3, 1, 1));
        assert_eq!((g.seen(P1, hand, id::MILITIA), g.known(P1, hand)), (1, 1));
        assert_eq!(g.asks(), Some((P0, Asker::Card(BP), 1)));
        g.accepted(&[Choice::Stop, card(BP)]);
    }

    /// Without an Attack, or with none shown, there is no second card; the pile can be turned still.
    #[test]
    fn nothing_shown_gives_no_second_card() {
        for attack in [false, true] {
            let more = if attack { id::MILITIA } else { id::COPPER };
            let mut g = ready(&["Battle Plan", "Militia"], &[BP, BP, more], &[id::COPPER; 3]);
            g.drain(BP, 1);
            g.play(BP);
            if attack {
                g.step(Choice::Stop);
            }
            assert_eq!((g.size(Loc::Hand(P0)), g.known(P1, Loc::Hand(P0))), (3, 0));
            assert_eq!(g.asks(), Some((P0, Asker::Card(BP), 1)));
        }
    }

    /// Allies-2023 p.3: the cards of one name on top go under together, so four turns bring the pile
    /// round; the log says how many went, and the next one is what can be gained.
    #[test]
    fn a_turn_takes_the_whole_run_on_top_under_the_pile() {
        let mut g = Game::new(&["Battle Plan", "Village"]);
        let [bp, archer, warlord, territory] = CLASHES;
        let start = runs(&[(bp, 4), (archer, 4), (warlord, 4), (territory, 4)]);
        assert_eq!(pile(&g, BP), start);
        let turn = crate::turn::Step::Rotate { pile: g.slot(id::TERRITORY) };
        let log = g.log_of(turn, P1);
        assert_eq!(log, [Entry::Rotated { card: bp, cards: 4 }]);
        g.run_steps(&[turn]);
        assert_eq!(pile(&g, BP), runs(&[(archer, 4), (warlord, 4), (territory, 4), (bp, 4)]));
        assert_eq!(g.s.pile_of(g.slot(archer)), g.slot(bp), "the pile keeps its name");
        g.run_steps(&[turn; 3]);
        assert_eq!(pile(&g, BP), start);
    }

    /// The same page: a card put back lies apart from its kind, and only the run on top moves.
    #[test]
    fn a_card_that_lies_apart_from_its_kind_stays() {
        let mut g = Game::traits(&["Battle Plan", "Festival"], &["Way of the Horse"], &[]);
        let [bp, archer, warlord, territory] = CLASHES;
        g.run_steps(&[crate::turn::Step::Rotate { pile: g.slot(bp) }]);
        g.arrange(P0, &[archer], &[id::COPPER; 5], &[], &[]);
        g.run_steps(&[crate::turn::Step::Rotate { pile: g.slot(bp) }]);
        g.action_phase();
        g.play(archer);
        g.step(card(id::WAY_OF_THE_HORSE));
        assert_eq!(pile(&g, bp), runs(&[(archer, 1), (warlord, 4), (territory, 4), (bp, 4), (archer, 3)]));
        g.run_steps(&[crate::turn::Step::Rotate { pile: g.slot(bp) }]);
        assert_eq!(pile(&g, bp), runs(&[(warlord, 4), (territory, 4), (bp, 4), (archer, 4)]));
    }

    /// Any pile of the Supply, by its top card; one a turn would leave as it is is not offered: a pile
    /// of one kind, an empty one, one with one kind left.
    #[test]
    fn the_piles_a_turn_changes_are_offered() {
        let mut g = ready(&["Battle Plan", "Settlers", "Humble Castle", "Patrician", "Village"], &[BP], &[id::COPPER]);
        g.drain(id::PATRICIAN, 5);
        g.drain(id::HUMBLE_CASTLE, 1);
        g.play(BP);
        g.accepted(&[Choice::Stop, card(BP), card(id::SETTLERS), card(id::CRUMBLING_CASTLE)]);
        let mut castles = g.clone();
        castles.step(card(id::CRUMBLING_CASTLE));
        let order = pile(&castles, id::HUMBLE_CASTLE);
        assert_eq!((order[0], order[order.len() - 1], order.len()), (id::SMALL_CASTLE, id::CRUMBLING_CASTLE, 7));
        g.step(card(id::SETTLERS));
        assert_eq!(pile(&g, id::SETTLERS), runs(&[(id::BUSTLING_VILLAGE, 5), (id::SETTLERS, 5)]));
        g.buy_phase(P0, &[]);
        g.add_coins(20);
        assert!(g.legal().contains(&card(id::BUSTLING_VILLAGE)));
        assert!(!g.legal().contains(&card(id::SETTLERS)));
    }

    /// Under Throne Room the pile can be turned twice; a Clash pile is empty only without a card.
    #[test]
    fn played_twice_it_turns_twice() {
        let mut g = ready(&["Battle Plan", "Throne Room"], &[id::THRONE_ROOM, BP], &[id::COPPER; 2]);
        g.play(id::THRONE_ROOM);
        g.step(card(BP));
        for top in [BP, id::ARCHER] {
            assert_eq!(pile(&g, BP)[0], top);
            g.step(card(top));
        }
        assert_eq!((pile(&g, BP)[0], g.actions(), g.size(Loc::Hand(P0))), (id::WARLORD, 2, 2));
        assert_eq!(g.s.empty_supply_piles(), 0);
    }

    /// In a possessed turn the possessor decides, and sees the cards drawn.
    #[test]
    fn a_possessor_shows_and_turns_for_the_other_player() {
        let mut g = Game::new(&["Battle Plan", "Possession", "Militia"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[BP, id::MILITIA], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(BP);
        assert_eq!((g.actor(), g.asks().map(|a| a.2)), (Some(P0), Some(0)));
        g.step(card(id::MILITIA));
        g.step(card(BP));
        assert_eq!((g.size(Loc::Hand(P1)), pile(&g, BP)[0]), (3, id::ARCHER));
    }

    /// Played where it lies, under the Estate token, as Way of the Mouse's card and again by a Royal
    /// Carriage it does the same.
    #[test]
    fn every_other_way_to_play_it_turns_a_pile_too() {
        let mut lies = ready(&["Battle Plan", "Band of Misfits", "Settlers"], &[id::BAND_OF_MISFITS], &[id::COPPER]);
        lies.play(id::BAND_OF_MISFITS);
        lies.step(card(BP));
        let k = Kingdom::from_names(&["Battle Plan", "Settlers"], &["Inheritance"]).expect("a kingdom");
        let mut heir = Game::of(k, Rules::default(), 3);
        let plan = heir.slot(BP);
        heir.run_steps(&[crate::turn::Step::Inherit { player: P0, card: Some(plan) }]);
        heir.arrange(P0, &[id::ESTATE], &[id::COPPER; 5], &[], &[]);
        heir.action_phase();
        heir.play(id::ESTATE);
        let mut mouse = Game::mouse(&["Village", "Settlers"], "Battle Plan", Rules::default(), 17);
        mouse.arrange(P0, &[id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        mouse.action_phase();
        mouse.play(id::VILLAGE);
        mouse.step(card(id::WAY_OF_THE_MOUSE));
        for mut g in [lies, heir, mouse] {
            assert_eq!((g.asks(), g.actions(), g.size(Loc::Hand(P0))), (Some((P0, Asker::Card(BP), 1)), 1, 1));
            g.step(card(id::SETTLERS));
            assert_eq!(pile(&g, id::SETTLERS)[0], id::BUSTLING_VILLAGE);
        }
        let mut g = Game::with_carriage("Battle Plan", &[BP], &[id::COPPER; 5]);
        g.play(BP);
        g.step(card(BP));
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.asks(), g.actions()), (Some((P0, Asker::Card(BP), 1)), 2));
        g.accepted(&[Choice::Stop, card(id::ARCHER)]);
    }

    /// The engine forgets no card both players saw: beside the Ruins or the Knights the card is refused.
    #[test]
    fn setup_refuses_it_beside_a_shuffled_pile() {
        for (other, name) in [(id::CULTIST, "Cultist"), (id::DAME_ANNA, "Dame Anna")] {
            let got = Kingdom::from_names(&["Battle Plan", name], &[])
                .and_then(|k| k.start(Rules::default(), &mut crate::chance::Rng::new(1)));
            let refused = matches!(got, Err(SetupError::Beside { card: BP, beside, .. }) if beside == other);
            assert!(refused, "{name}: {got:?}");
            let k = Kingdom::from_names(&["Village", name], &["Way of the Mouse"]).expect("a kingdom");
            assert!(k.mouse_refusal(BP).is_some(), "{name}");
        }
        assert!(Kingdom::from_names(&["Village", "Settlers"], &[]).expect("a kingdom").mouse_refusal(BP).is_none());
    }
}
