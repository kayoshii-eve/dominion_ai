use crate::card::prelude::*;

pub(crate) struct TreasureMap;

impl Behavior for TreasureMap {
    const ID: CardId = id::TREASURE_MAP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, TreasureMap>, me: Me) {
    h.plan().trash_this(me).after(TrashedThis { owner: me.owner() });
}

/// The copy in hand is trashed whether or not this one was there to trash (Q-0065).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashedThis {
    owner: Player,
}

impl After<TreasureMap> for TrashedThis {
    fn resume(self, h: Hook<'_, TreasureMap>, did: Outcome) {
        let s = h.state();
        let copy = s.slot_of(id::TREASURE_MAP).filter(|&k| s.count(Loc::Hand(self.owner), k) > 0);
        if let Some(copy) = copy {
            let next = TrashedCopy { owner: self.owner, this: did.moved > 0 };
            h.plan().trash(self.owner, copy, Loc::Hand(self.owner)).after(next);
        }
    }
}

/// The Golds are for two cards trashed, `this` and the copy (Seaside2nd p.6). Each is gained onto
/// the deck while the pile has one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashedCopy {
    owner: Player,
    this: bool,
}

impl After<TreasureMap> for TrashedCopy {
    fn resume(self, h: Hook<'_, TreasureMap>, did: Outcome) {
        let Some(gold) = h.state().slot_of(id::GOLD) else { return };
        let mut p = h.plan();
        if self.this && did.moved > 0 {
            for _ in 0..4 {
                p.gain(self.owner, gold, GainTo::DeckTop);
            }
        }
    }
}

frames!(TreasureMap => enum Frame {
    after TrashedThis(TrashedThis),
    after TrashedCopy(TrashedCopy),
});
holds!(TrashedThis { owner });
holds!(TrashedCopy { owner, this });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 7] =
        ["Treasure Map", "Throne Room", "Overlord", "Possession", "Royal Carriage", "Vassal", "Band of Misfits"];
    const MAP: CardId = id::TREASURE_MAP;

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// Maps trashed since `before`, and the Golds on P0's deck.
    fn did(g: &Game, before: &Game) -> (u8, u8) {
        (g.count(Loc::Trash, MAP) - before.count(Loc::Trash, MAP), g.count(Loc::Deck(P0), id::GOLD))
    }

    /// Seaside2nd p.6: both trashed, four Golds onto the deck, in sight of both players.
    #[test]
    fn two_maps_bring_four_golds_onto_the_deck() {
        let start = ready(&[MAP, MAP, MAP], &[id::COPPER]);
        let mut g = start;
        g.play(MAP);
        assert_eq!((did(&g, &start), g.count(Loc::Hand(P0), MAP)), ((2, 4), 1));
        assert_eq!(g.known(P1, Loc::Deck(P0)), 4);
    }

    #[test]
    fn a_lone_map_is_trashed_for_nothing() {
        let start = ready(&[MAP, id::COPPER], &[]);
        let mut g = start;
        g.play(MAP);
        assert_eq!(did(&g, &start), (1, 0));
    }

    /// As many Golds as the pile has.
    #[test]
    fn a_short_gold_pile_gives_what_it_has() {
        for left in [0, 1, 3] {
            let mut g = ready(&[MAP, MAP], &[]);
            let pile = g.count(Loc::Supply, id::GOLD);
            g.drain(id::GOLD, pile - left);
            let start = g;
            g.play(MAP);
            assert_eq!(did(&g, &start), (2, left));
        }
    }

    /// Seaside2nd p.6: the second play has no "this" to trash, so its copy goes for nothing.
    #[test]
    fn throne_room_gives_golds_for_the_first_play_alone() {
        for (maps, want) in [(1, (1, 0)), (2, (2, 4)), (3, (3, 4))] {
            let mut hand = vec![MAP; maps];
            hand.push(id::THRONE_ROOM);
            let start = ready(&hand, &[]);
            let mut g = start;
            g.play(id::THRONE_ROOM);
            g.play(MAP);
            assert_eq!(did(&g, &start), want, "{maps} maps in hand");
        }
    }

    /// Played where it lies it is not trashed, so the copy from hand brings nothing.
    #[test]
    fn from_the_supply_only_the_copy_from_hand_is_trashed_and_for_nothing() {
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let start = ready(&[by, MAP, MAP], &[]);
            let mut g = start;
            g.play(by);
            g.play(MAP);
            assert_eq!((did(&g, &start), g.count(Loc::Supply, MAP)), ((1, 0), start.count(Loc::Supply, MAP)));
        }
    }

    #[test]
    fn vassal_plays_it_from_the_discard_pile() {
        let start = ready(&[id::VASSAL, MAP], &[MAP]);
        let mut g = start;
        g.play(id::VASSAL);
        g.play(MAP);
        assert_eq!(did(&g, &start), (2, 4));
    }

    /// The map left play before its play ended, so no Royal Carriage can replay it.
    #[test]
    fn a_royal_carriage_is_not_offered_for_it() {
        let mut g = ready(&[MAP, id::COPPER], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(MAP);
        assert!(g.past_actions(), "{:?}", g.asks());
    }

    /// Possession: the possessed player's maps count as trashed and come back at the end of the
    /// turn; the possessor gains the Golds, to their own discard pile.
    #[test]
    fn a_possessed_player_s_maps_pay_the_possessor() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[MAP, MAP], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        let trash = g.count(Loc::Trash, MAP);
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(MAP);
        assert_eq!((g.count(Loc::Trash, MAP), g.count(Loc::PossessedTrash(P1), MAP)), (trash, 2));
        assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::GOLD)), [4, 0]);
        g.next_turn();
        assert_eq!((g.count(Loc::Discard(P1), MAP), g.turn().0), (2, P1));
    }

    /// Tomb: one token for each map trashed (Dominion-Empires-Rules p.14).
    #[test]
    fn tomb_pays_for_both_maps() {
        let mut g = Game::traits(&["Treasure Map"], &["Tomb"], &[]);
        g.arrange(P0, &[MAP, MAP], &[], &[], &[]);
        g.action_phase();
        let before = g.vp()[0];
        g.play(MAP);
        assert_eq!(g.vp()[0] - before, 2);
    }
}
