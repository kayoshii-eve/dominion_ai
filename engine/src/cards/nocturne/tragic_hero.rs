//! Three cards and a Buy; with eight or more cards in hand after the draw, Tragic Hero is trashed
//! and a Treasure gained. The Treasure is gained also when Tragic Hero cannot be trashed
//! (Dominion-Nocturne-Rules p.7, p.8).

use crate::card::prelude::*;

pub(crate) struct TragicHero;

impl Behavior for TragicHero {
    const ID: CardId = id::TRAGIC_HERO;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, TragicHero>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.add_buys(1);
    p.then(Count { me });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Count {
    me: Me,
}

impl Then<TragicHero> for Count {
    fn resume(self, h: Hook<'_, TragicHero>) {
        let owner = self.me.owner();
        if h.hand_size(owner) < 8 {
            return;
        }
        let mut p = h.plan();
        p.trash_this(self.me);
        p.ask(GainTreasure { owner });
    }
}

/// Required: with no Treasure left in the Supply the decision has no legal choice and ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainTreasure {
    owner: Player,
}

impl Decide<TragicHero> for GainTreasure {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::TREASURE)
    }

    fn resume(self, h: Hook<'_, TragicHero>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(TragicHero => enum Frame {
    then Count(Count),
    ask GainTreasure(GainTreasure),
});
holds!(Count { me });
holds!(GainTreasure { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Takes every card of the pile.
    fn empty(g: &mut Game, c: CardId) {
        let n = g.count(Loc::Supply, c);
        g.drain(c, n);
    }
    const COPPERS: [CardId; 16] = [id::COPPER; 16];

    /// P0 holds `hand` over Coppers, at its Action decision.
    fn with(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Tragic Hero"]);
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    const HERO: CardId = id::TRAGIC_HERO;

    fn hand(n: usize) -> Vec<CardId> {
        [vec![HERO], vec![id::ESTATE; n]].concat()
    }

    /// Dominion-Nocturne-Rules p.8: the hand is counted after the draw. Seven cards keep the
    /// Hero; eight trash it for a Treasure, which is required.
    #[test]
    fn eight_cards_after_the_draw_trash_it_for_a_treasure() {
        let mut g = with(&hand(4));
        g.play(HERO);
        assert_eq!((g.size(Loc::Hand(P0)), g.buys(), g.count(Loc::InPlay(P0), HERO)), (7, 2, 1));
        let mut g = with(&hand(5));
        g.play(HERO);
        assert_eq!(g.size(Loc::Hand(P0)), 8);
        assert_eq!((g.count(Loc::Trash, HERO), g.asks()), (1, Some((P0, Asker::Card(HERO), 1))));
        assert_eq!(g.legal(), [id::COPPER, id::SILVER, id::GOLD].map(card), "no Stop");
        g.step(card(id::GOLD));
        assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
    }

    /// The second play of a Throne Room finds no Hero to trash and gains all the same
    /// (Dominion-Nocturne-Rules p.7, p.8), as do the plays that leave the card where it lies.
    #[test]
    fn a_hero_that_cannot_be_trashed_still_gains() {
        for &host in Host::of(HERO) {
            let mut g = hosted(host, HERO, &[id::ESTATE; 6], &[]);
            let mut gained = 0;
            for _ in 0..8 {
                if g.asks() == Some((P0, Asker::Card(HERO), 1)) {
                    g.step(card(id::SILVER));
                    gained += 1;
                } else if host == Host::Carriage && g.legal().contains(&card(id::ROYAL_CARRIAGE)) {
                    host.again(&mut g);
                }
            }
            // Royal Carriage replays a card in play only, and the trashed Hero is not.
            let plays = if host == Host::Carriage { 1 } else { host.plays() };
            assert_eq!((gained, g.count(Loc::Discard(P0), id::SILVER)), (plays, plays as u8), "{host:?}");
            let trashed = u8::from(matches!(host, Host::Hand | Host::Throne | Host::Carriage));
            assert_eq!(g.count(Loc::Trash, HERO), trashed, "{host:?}");
        }
    }

    #[test]
    fn a_short_deck_reshuffles_and_an_empty_one_keeps_the_hero() {
        let mut g = Game::new(&["Tragic Hero"]);
        g.arrange(P0, &hand(5), &[id::COPPER], &[], &[id::COPPER; 4]);
        g.action_phase();
        g.play(HERO);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Trash, HERO)), (8, 1), "drawn across the shuffle");
        let mut g = Game::new(&["Tragic Hero"]);
        g.arrange(P0, &hand(5), &[id::COPPER], &[], &[]);
        g.action_phase();
        g.play(HERO);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Trash, HERO)), (6, 0));
    }

    #[test]
    fn with_no_treasure_left_the_hero_is_trashed_for_nothing() {
        let mut g = with(&hand(5));
        for c in [id::COPPER, id::SILVER, id::GOLD] {
            empty(&mut g, c);
        }
        g.play(HERO);
        assert_eq!((g.count(Loc::Trash, HERO), g.size(Loc::Discard(P0))), (1, 0));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)));
    }

    #[test]
    fn under_possession_the_possessor_gains_the_treasure() {
        let mut g = possessed(&["Tragic Hero"], &hand(5), &[id::COPPER; 8]);
        g.play(HERO);
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Discard(P1), id::GOLD)), (1, 0));
    }
}
