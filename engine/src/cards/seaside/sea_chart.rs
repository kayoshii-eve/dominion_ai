use crate::card::prelude::*;

pub(crate) struct SeaChart;

impl Behavior for SeaChart {
    const ID: CardId = id::SEA_CHART;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, SeaChart>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.reveal_in_place(me.owner(), 1);
    p.then(Chart { owner: me.owner() });
}

/// The revealed card goes to hand when its owner has a card of its name in play, this Sea Chart
/// and a Duration of an earlier turn among them (Seaside2nd p.5). No decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Chart {
    owner: Player,
}

impl Then<SeaChart> for Chart {
    fn resume(self, h: Hook<'_, SeaChart>) {
        let s = h.state();
        if s.known_top(self.owner, 0).is_some_and(|k| s.count(Loc::InPlay(self.owner), k) > 0) {
            h.plan().top_to_hand(self.owner);
        }
    }
}

frames!(SeaChart => enum Frame {
    then Chart(Chart),
});
holds!(Chart { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 2] = ["Sea Chart", "Throne Room"];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// Seaside2nd p.5: a card and an Action; the revealed card stays on top unless its name is
    /// in play, the Sea Chart itself included. Both players have seen it.
    #[test]
    fn a_card_named_in_play_goes_to_hand() {
        let mut g = ready(&[id::SEA_CHART], &[id::COPPER, id::SEA_CHART]);
        g.play(id::SEA_CHART);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::SEA_CHART), g.actions()), (2, 1, 1));

        let mut g = ready(&[id::SEA_CHART], &[id::COPPER, id::GOLD]);
        g.play(id::SEA_CHART);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::DeckTop(P0, 1), id::GOLD)), (1, 1));
        assert_eq!(g.seen(P1, Loc::DeckTop(P0, 1), id::GOLD), 1);
    }

    /// Under Throne Room twice; with nothing to draw or reveal, only the Action.
    #[test]
    fn under_throne_room_and_with_an_empty_deck() {
        let top = [id::COPPER, id::THRONE_ROOM, id::COPPER, id::GOLD];
        let mut g = ready(&[id::THRONE_ROOM, id::SEA_CHART], &top);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SEA_CHART));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::THRONE_ROOM), g.actions()), (3, 1, 2));

        let mut g = ready(&[id::SEA_CHART], &[]);
        g.play(id::SEA_CHART);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (0, 1));
    }

    /// The set-aside card of Way of the Mouse is not in play.
    #[test]
    fn as_the_way_of_the_mouse_card() {
        let mut g = Game::mouse(&["Throne Room", "Village"], "Sea Chart", Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE], &[id::GOLD, id::VILLAGE], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.count(Loc::Hand(P0), id::VILLAGE), g.actions()), (1, 1));
    }

    /// The card drawn is hidden from the other player.
    #[test]
    fn the_draw_is_hidden() {
        alike(P1, drawing(&PILES, id::SEA_CHART, 1), 1, playing(&[id::SEA_CHART]));
    }
}
