//! Two coins, then the next Boon (Dominion-Nocturne-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct Bard;

impl Behavior for Bard {
    const ID: CardId = id::BARD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    /// The Swamp's Gift gains from this pile.
    const COMPANIONS: &'static [Companion] = &[Companion::Pile(id::WILL_O_WISP)];
}

fn play(h: Hook<'_, Bard>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.receive_boon(me.owner());
}

frames!(Bard => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    const COPPERS: [CardId; 16] = [id::COPPER; 16];

    /// P0 holds `hand` over Coppers, at its Action decision.
    fn with(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Bard"]);
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    /// Stop, or the first legal choice, up to the next decision of the turn itself.
    fn settle(g: &mut Game) {
        while !matches!(g.asks(), Some((_, Asker::Turn(_), _))) {
            let legal = g.legal();
            g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
    }

    /// Dominion-Nocturne-Rules p.3, p.5: two coins and the next Boon, which goes to the discard
    /// pile; one of the kind kept stays in front of the player.
    #[test]
    fn two_coins_and_the_next_boon() {
        let mut g = with(&[id::BARD]);
        g.set_boons(&[id::THE_SEAS_GIFT], &[]);
        g.play(id::BARD);
        assert_eq!((g.coins(), g.size(Loc::Hand(P0)), g.boon_discard()), (2, 1, vec![id::THE_SEAS_GIFT]));
        let mut g = with(&[id::BARD]);
        g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
        g.play(id::BARD);
        assert_eq!((g.coins(), g.actions(), g.boons_kept(P0)), (3, 1, vec![id::THE_FIELDS_GIFT]));
    }

    /// An empty Boon deck is the discard pile shuffled.
    #[test]
    fn an_empty_deck_is_the_discard_pile_shuffled() {
        let mut g = with(&[id::BARD]);
        g.set_boons(&[], &[id::THE_SEAS_GIFT]);
        g.play(id::BARD);
        assert_eq!((g.size(Loc::Hand(P0)), g.boon_deck(), g.boon_discard()), (1, vec![], vec![id::THE_SEAS_GIFT]));
    }

    /// Each play receives a Boon: Throne Room, Royal Carriage, Overlord, Band of Misfits and the
    /// Estate under Inheritance.
    #[test]
    fn every_play_receives_a_boon() {
        for &host in Host::of(id::BARD) {
            let mut g = hosted(host, id::BARD, &[], &[]);
            settle_one(&mut g, host);
            let taken = g.boon_discard().len() + g.boons_kept(P0).len();
            assert_eq!(taken, usize::from(host.plays()), "{host:?}");
        }
    }

    fn settle_one(g: &mut Game, host: Host) {
        for _ in 1..host.plays() {
            while !g.legal().contains(&Choice::Card(id::ROYAL_CARRIAGE)) && host == Host::Carriage {
                let legal = g.legal();
                g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
            }
            host.again(g);
        }
        settle(g);
    }

    #[test]
    fn a_possessed_player_receives_the_boon() {
        let mut g = possessed(&["Bard"], &[id::BARD], &[id::COPPER; 8]);
        g.set_boons(&[id::THE_SEAS_GIFT], &[]);
        g.play(id::BARD);
        assert_eq!((g.coins(), g.size(Loc::Hand(P1))), (2, 1));
    }
}
