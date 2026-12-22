use crate::card::prelude::*;

pub(crate) struct Island;

impl Behavior for Island {
    const ID: CardId = id::ISLAND;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    2
}

fn play(h: Hook<'_, Island>, me: Me) {
    let mut p = h.plan();
    p.to_island_mat(me);
    p.ask(PutOne { owner: me.owner() });
}

/// Required while the hand holds a card, whether or not this Island was there to move
/// (Seaside2nd p.4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutOne {
    owner: Player,
}

impl Decide<Island> for PutOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Island>, card: Slot) {
        h.plan().hand_to_island_mat(self.owner, card);
    }
}

frames!(Island => enum Frame {
    ask PutOne(PutOne),
});
holds!(PutOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 7] =
        ["Island", "Throne Room", "Village", "Overlord", "Royal Carriage", "Vassal", "Band of Misfits"];

    fn ready(piles: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    fn mat(g: &Game) -> [u8; 3] {
        [id::ISLAND, id::ESTATE, id::COPPER].map(|c| g.count(Loc::IslandMat(P0), c))
    }

    /// Seaside2nd p.4: this card and one from hand, in sight of both players, stay there past the
    /// Clean-up and count at the end.
    #[test]
    fn it_and_a_card_from_hand_go_to_the_mat_and_count_for_their_owner() {
        let mut g = ready(&PILES, &[id::ISLAND, id::ESTATE, id::COPPER], &[id::COPPER; 12]);
        assert_eq!(g.vp(), [3, 3], "an Island and an Estate in hand");
        g.play(id::ISLAND);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::ISLAND), 0)));
        g.refused(Choice::Stop);
        g.play(id::ESTATE);
        assert_eq!((mat(&g), g.count(Loc::InPlay(P0), id::ISLAND)), ([1, 1, 0], 0));
        assert_eq!(g.known(P1, Loc::IslandMat(P0)), 2);
        g.next_turn();
        g.next_turn();
        assert_eq!((mat(&g), g.vp()), ([1, 1, 0], [3, 3]));
    }

    #[test]
    fn with_an_empty_hand_it_goes_alone() {
        let mut g = ready(&PILES, &[id::ISLAND], &[]);
        g.play(id::ISLAND);
        assert_eq!((mat(&g), g.past_actions()), ([1, 0, 0], true));
    }

    /// Seaside2nd p.4: played twice, the second play finds the Island gone and still takes a card
    /// from hand. A Royal Carriage cannot replay it: it has left play.
    #[test]
    fn throne_room_puts_one_island_and_two_cards_there() {
        let mut g = ready(&PILES, &[id::THRONE_ROOM, id::ISLAND, id::ESTATE, id::COPPER, id::SILVER], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::THRONE_ROOM);
        g.play(id::ISLAND);
        g.play(id::ESTATE);
        g.play(id::COPPER);
        assert_eq!((mat(&g), g.size(Loc::Hand(P0))), ([1, 1, 1], 1));
        let about_island = g.asks().is_some_and(|a| a.1 == Asker::Card(id::ISLAND));
        assert!(!about_island && g.count(Loc::Tavern(P0), id::ROYAL_CARRIAGE) == 1);
    }

    /// Another Island on the way does not stand in for the one that left: with two in hand the
    /// second goes only as the card picked.
    #[test]
    fn a_second_island_goes_only_when_it_is_picked() {
        let mut g = ready(&PILES, &[id::THRONE_ROOM, id::ISLAND, id::ISLAND, id::COPPER, id::ESTATE], &[]);
        g.play(id::THRONE_ROOM);
        g.play(id::ISLAND);
        g.play(id::COPPER);
        assert_eq!(mat(&g), [1, 0, 1]);
        g.play(id::ESTATE);
        assert_eq!((mat(&g), g.count(Loc::Hand(P0), id::ISLAND)), ([1, 1, 1], 1));
    }

    /// Played where it lies, "this" does not move: Overlord's Supply card, an Estate's set-aside
    /// card, Band of Misfits's (the February 2025 errata; `docs/rules/cards/seaside.md`).
    #[test]
    fn played_from_the_supply_it_stays_there_and_the_hand_card_goes() {
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&PILES, &[by, id::ESTATE, id::COPPER], &[]);
            let pile = g.count(Loc::Supply, id::ISLAND);
            g.play(by);
            g.play(id::ISLAND);
            g.play(id::ESTATE);
            assert_eq!((mat(&g), g.count(Loc::Supply, id::ISLAND)), ([0, 1, 0], pile));
            assert_eq!(g.count(Loc::InPlay(P0), by), 1);
        }
    }

    #[test]
    fn vassal_plays_it_from_the_discard_pile_onto_the_mat() {
        let mut g = ready(&PILES, &[id::VASSAL, id::ESTATE, id::COPPER], &[id::ISLAND]);
        g.play(id::VASSAL);
        g.play(id::ISLAND);
        g.play(id::ESTATE);
        assert_eq!((mat(&g), g.size(Loc::Discard(P0))), ([1, 1, 0], 0));
    }

    /// Possession: the possessed player's cards go to the possessed player's mat, and the
    /// possessor picks.
    #[test]
    fn in_a_possessed_turn_the_mat_is_the_possessed_player_s() {
        let mut g = Game::new(&["Island", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::ISLAND, id::PROVINCE, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!((g.turn().0, g.actor()), (P1, Some(P0)));
        g.play(id::ISLAND);
        g.play(id::PROVINCE);
        assert_eq!([P0, P1].map(|p| g.size(Loc::IslandMat(p))), [0, 2]);
        assert_eq!(g.vp()[1], 8);
    }
}
