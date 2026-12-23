//! A player without Lost in the Woods takes it, from the other player if held, and three Boons,
//! received one at a time in an order chosen as they go. With it already, nothing
//! (Dominion-Nocturne-Rules p.6).

use crate::card::prelude::*;

pub(crate) struct Fool;

impl Behavior for Fool {
    const ID: CardId = id::FOOL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COMPANIONS: &'static [Companion] = &[Companion::Heirloom(id::LUCKY_COIN), Companion::Pile(id::WILL_O_WISP)];
}

fn play(h: Hook<'_, Fool>, me: Me) {
    let owner = me.owner();
    let s = h.state();
    if s.holds_state(owner, StateCard::LostInTheWoods) {
        return;
    }
    let held = s.holds_state(owner.other(), StateCard::LostInTheWoods);
    let mut p = h.plan();
    if held {
        p.return_state(owner.other(), StateCard::LostInTheWoods);
    }
    p.take_state(owner, StateCard::LostInTheWoods);
    for _ in 0..3 {
        p.turn_boon();
    }
    p.ask(Next { owner });
}

/// Required: with no Boon left of those turned over the decision has no legal choice and ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Next {
    owner: Player,
}

impl Decide<Fool> for Next {
    type Answer = Turned;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Fool>, Turned(boon): Turned) {
        let mut p = h.plan();
        p.receive_turned(self.owner, boon);
        p.spend_boon(self.owner, boon, true);
        p.ask(Next { owner: self.owner });
    }
}

frames!(Fool => enum Frame {
    ask Next(Next),
});
holds!(Next { owner });

#[cfg(test)]
mod tests {
    use crate::ids::StateCard;
    use crate::selfcheck::kit::*;
    const COPPERS: [CardId; 16] = [id::COPPER; 16];

    /// P0 holds `hand` over Coppers, at its Action decision.
    fn with(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    const FOOL: CardId = id::FOOL;
    const NEXT: Asker = Asker::Card(id::FOOL);
    const THREE: [CardId; 3] = [id::THE_FIELDS_GIFT, id::THE_FORESTS_GIFT, id::THE_SEAS_GIFT];

    fn lost() -> Vec<StateCard> {
        vec![StateCard::LostInTheWoods]
    }

    /// Dominion-Nocturne-Rules p.6: Lost in the Woods, taken from the other player, and three
    /// Boons received in the order chosen.
    #[test]
    fn three_boons_in_the_order_chosen() {
        let mut g = with(&["Fool"], &[FOOL]);
        g.hold(P1, StateCard::LostInTheWoods);
        g.set_boons(&THREE, &[]);
        g.play(FOOL);
        assert_eq!((g.states(P0), g.states(P1)), (lost(), vec![]));
        assert_eq!((g.asks(), g.boon_deck(), g.boon_discard()), (Some((P0, NEXT, 0)), vec![], vec![]));
        assert_eq!(g.legal(), THREE.map(card), "required");
        g.step(card(id::THE_SEAS_GIFT));
        assert_eq!((g.size(Loc::Hand(P0)), g.boon_discard()), (1, vec![id::THE_SEAS_GIFT]));
        g.step(card(id::THE_FORESTS_GIFT));
        g.close(id::THE_FIELDS_GIFT);
        if g.asks() == Some((P0, NEXT, 0)) {
            g.step(card(id::THE_FIELDS_GIFT));
        }
        assert_eq!((g.coins(), g.buys(), g.actions()), (2, 2, 1));
        assert_eq!(g.boons_kept(P0).len(), 2);
    }

    #[test]
    fn a_holder_gets_nothing() {
        let mut g = with(&["Fool"], &[FOOL]);
        g.hold(P0, StateCard::LostInTheWoods);
        g.set_boons(&THREE, &[]);
        g.play(FOOL);
        assert_eq!((g.boon_deck().len(), g.actions()), (3, 0));
    }

    #[test]
    fn fewer_than_three_boons_are_all_taken() {
        let mut g = with(&["Fool"], &[FOOL]);
        g.set_boons(&[], &[id::THE_SEAS_GIFT]);
        g.play(FOOL);
        assert_eq!((g.size(Loc::Hand(P0)), g.boon_discard()), (1, vec![id::THE_SEAS_GIFT]));
    }

    #[test]
    fn each_way_of_playing_it_takes_the_state_once() {
        for &host in Host::of(FOOL) {
            let mut g = hosted(host, FOOL, &[], &[]);
            let mut received = 0;
            for _ in 0..30 {
                if matches!(g.asks(), Some((P0, Asker::Turn(_), _))) {
                    break;
                }
                received += u8::from(g.asks() == Some((P0, NEXT, 0)));
                let legal = g.legal();
                g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
            }
            assert_eq!((g.states(P0), received <= 3), (lost(), true), "{host:?}");
        }
    }

    #[test]
    fn a_possessed_player_takes_the_state() {
        let mut g = possessed(&["Fool"], &[FOOL], &[id::COPPER; 8]);
        g.set_boons(&THREE, &[]);
        g.play(FOOL);
        assert_eq!((g.states(P1), g.actor()), (lost(), Some(P0)));
    }
}
