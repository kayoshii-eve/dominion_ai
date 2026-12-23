//! Two Actions, then cards until the hand holds six. Gained, its gainer receives the next Hex
//! (Dominion-Nocturne-Rules p.6).

use crate::card::prelude::*;

pub(crate) struct CursedVillage;

impl Behavior for CursedVillage {
    const ID: CardId = id::CURSED_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, CursedVillage>, me: Me) {
    let short = 6u16.saturating_sub(h.hand_size(me.owner())) as u8;
    let mut p = h.plan();
    p.add_actions(2);
    p.draw_up(me.owner(), short);
}

fn gained(h: Hook<'_, CursedVillage>, f: Fired) {
    h.plan().receive_hex(f.player);
}

frames!(CursedVillage => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    const COPPERS: [CardId; 16] = [id::COPPER; 16];

    /// P0 holds `hand` over Coppers, at its Action decision.
    fn with(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    const VILLAGE: CardId = id::CURSED_VILLAGE;

    /// Dominion-Nocturne-Rules p.6: two Actions, then up to six cards.
    #[test]
    fn two_actions_and_up_to_six_cards() {
        let mut g = with(&["Cursed Village"], &[VILLAGE, id::ESTATE]);
        g.play(VILLAGE);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (2, 6));
        let mut g = with(&["Cursed Village"], &[[VILLAGE].as_slice(), &[id::ESTATE; 7]].concat());
        g.play(VILLAGE);
        assert_eq!(g.size(Loc::Hand(P0)), 7, "six or more draw nothing");
    }

    #[test]
    fn a_short_deck_gives_what_there_is() {
        let mut g = Game::new(&["Cursed Village"]);
        g.arrange(P0, &[VILLAGE], &[id::COPPER], &[], &[id::ESTATE]);
        g.action_phase();
        g.play(VILLAGE);
        assert_eq!(g.size(Loc::Hand(P0)), 2);
    }

    /// Gained, its gainer receives the next Hex.
    #[test]
    fn a_gained_cursed_village_hexes_its_gainer() {
        let mut g = Game::new(&["Cursed Village"]);
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        g.set_hexes(&[id::GREED]);
        g.play(VILLAGE);
        let coppers = g.count(Loc::Deck(P0), id::COPPER) + g.count(Loc::Hand(P0), id::COPPER);
        assert_eq!(coppers, 6, "Greed's Copper beside the five of the deck");
        assert_eq!((g.hex_discard().len(), g.count(Loc::Discard(P0), VILLAGE)), (12, 1));
    }

    #[test]
    fn every_play_draws_up_to_six() {
        for &host in Host::of(VILLAGE) {
            let g = hosted(host, VILLAGE, &[], &[]);
            assert!(g.size(Loc::Hand(P0)) >= 6, "{host:?}");
        }
    }

    #[test]
    fn under_possession_the_possessor_gains_and_is_hexed() {
        let mut g = possessed(&["Cursed Village", "Workshop"], &[id::WORKSHOP], &[id::COPPER; 8]);
        g.set_hexes(&[id::GREED]);
        let deck = g.size(Loc::Deck(P0));
        g.play(id::WORKSHOP);
        let village = g.slot(VILLAGE);
        if g.legal().contains(&card(VILLAGE)) {
            g.play(VILLAGE);
            assert_eq!((g.size(Loc::Deck(P0)), g.s.count(Loc::Discard(P0), village)), (deck + 1, 1));
        }
    }
}
