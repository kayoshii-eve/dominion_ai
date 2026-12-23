//! Five cards. Then the hand is shown, and every Copper in it is discarded
//! (`docs/rules/cards/empires.md`, Royal Blacksmith). Its cost is Debt alone.

use crate::card::prelude::*;

pub(crate) struct RoyalBlacksmith;

impl Behavior for RoyalBlacksmith {
    const ID: CardId = id::ROYAL_BLACKSMITH;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, RoyalBlacksmith>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.draw(owner, 5);
    p.reveal_hand(owner);
    p.then(Coppers { owner });
}

/// One Copper of the hand, then itself again while one is left. The hand was shown and every
/// Copper goes, so each discard is public; a set picked and discarded at once would show only its
/// number and top (Q-0009) and unmake what the reveal told of the cards kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Coppers {
    owner: Player,
}

impl Then<RoyalBlacksmith> for Coppers {
    fn resume(self, h: Hook<'_, RoyalBlacksmith>) {
        let s = h.state();
        let held = s.slot_of(id::COPPER).filter(|&k| s.count(Loc::Hand(self.owner), k) > 0);
        if let Some(copper) = held {
            let mut p = h.plan();
            p.discard(self.owner, copper, Loc::Hand(self.owner));
            p.then(self);
        }
    }
}

frames!(RoyalBlacksmith => enum Frame {
    then Coppers(Coppers),
});
holds!(Coppers { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Royal Blacksmith", "Throne Room", "Royal Carriage", "Possession"];
    const SMITH: CardId = id::ROYAL_BLACKSMITH;

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    fn held(g: &Game, p: Player) -> (u16, u8, u8) {
        (g.size(Loc::Hand(p)), g.count(Loc::Hand(p), id::COPPER), g.count(Loc::Discard(p), id::COPPER))
    }

    /// Five cards, then every Copper goes, those held before and those drawn.
    #[test]
    fn draws_five_and_discards_every_copper() {
        let top = [id::COPPER, id::SILVER, id::COPPER, id::GOLD, id::ESTATE];
        let mut g = ready(&[SMITH, id::COPPER, id::COPPER, id::ESTATE], &top, &[]);
        g.play(SMITH);
        assert_eq!(held(&g, P0), (4, 0, 4));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::GOLD), 1, "the hand was shown");
        assert!(g.past_actions(), "no Action is left");
    }

    /// Fewer cards than five give what there is, after a shuffle in the middle of the draw; a
    /// hand with no Copper discards nothing.
    #[test]
    fn with_few_cards_and_with_no_copper() {
        let mut g = ready(&[SMITH], &[id::ESTATE], &[id::COPPER, id::COPPER]);
        g.play(SMITH);
        assert_eq!(held(&g, P0), (1, 0, 2));

        let mut g = ready(&[SMITH, id::ESTATE], &[], &[]);
        g.play(SMITH);
        assert_eq!(held(&g, P0), (1, 0, 0));
        assert!(g.past_actions());
    }

    /// The second play draws five more and shows the hand again; a Royal Carriage's replay too.
    #[test]
    fn under_throne_room_and_royal_carriage() {
        let top = [id::COPPER, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE, id::COPPER, id::SILVER];
        let mut g = ready(&[id::THRONE_ROOM, SMITH], &top, &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(SMITH));
        assert_eq!(held(&g, P0), (5, 0, 2));

        let mut g = ready(&[SMITH], &top, &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(SMITH);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(held(&g, P0), (5, 0, 2));
    }

    /// In a possessed turn the possessed player's own Coppers are discarded.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[SMITH, id::COPPER], &[id::GOLD; 5], &[id::SILVER; 6], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(SMITH);
        assert_eq!((g.turn().1, held(&g, P1)), (TurnKind::Possessed, (5, 0, 1)));
    }

    /// The hand is shown after the draw; the cards left in the deck stay unknown. The worlds
    /// swap the sixth and seventh cards.
    #[test]
    fn the_cards_left_in_the_deck_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![id::ESTATE; 5];
            top.extend([x, y]);
            top.extend([id::COPPER; 8]);
            g.arrange(P0, &[SMITH], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[SMITH, id::COPPER]));
    }
}
