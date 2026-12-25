//! A coin, and a look at the top card of the deck, which may be trashed, discarded or, if it is an
//! Action or a Treasure, played from there. Otherwise it stays (Prosperity-2022 p.4).

use crate::card::prelude::*;

pub(crate) struct CrystalBall;

impl Behavior for CrystalBall {
    const ID: CardId = id::CRYSTAL_BALL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

/// Its hooks play a card.
impl PlaysCards for CrystalBall {}

fn play(h: Hook<'_, CrystalBall>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.add_coins(1);
    p.look_top(owner, 1);
    p.ask(Choose { owner });
}

modes!(
    pub(crate) enum CrystalBallMode {
        Trash,
        Discard,
        Play,
    }
);

/// Stop leaves the card on the deck. The card is read from the deck: the frame names none, so the
/// other player learns nothing from the question.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

/// The card looked at, while it lies there.
fn looked_at(s: &State, owner: Player) -> Option<Slot> {
    (s.looked(owner) > 0).then(|| s.known_top(owner, 0)).flatten()
}

impl Decide<CrystalBall> for Choose {
    type Answer = Option<CrystalBallMode>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Option<CrystalBallMode>) -> bool {
        let card = looked_at(s, self.owner).map(|k| s.types_of(k));
        a.is_none_or(|mode| {
            card.is_some_and(|t| mode != CrystalBallMode::Play || t.has(Types::ACTION) || t.has(Types::TREASURE))
        })
    }

    fn resume(self, h: Hook<'_, CrystalBall>, a: Option<CrystalBallMode>) {
        let owner = self.owner;
        let (Some(mode), Some(card)) = (a, looked_at(h.state(), owner)) else { return };
        let from = Loc::DeckTop(owner, 1);
        let mut p = h.plan();
        match mode {
            CrystalBallMode::Trash => p.trash(owner, card, from),
            CrystalBallMode::Discard => p.discard(owner, card, from),
            CrystalBallMode::Play => p.play(owner, card, from, None, 1),
        };
    }
}

frames!(CrystalBall => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Crystal Ball", "Village", "Smithy", "Sentry", "Caravan", "Possession"];
    const TRASH: Choice = Choice::Mode(0);
    const DISCARD: Choice = Choice::Mode(1);
    const PLAY: Choice = Choice::Mode(2);

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::CRYSTAL_BALL);
        g
    }

    const ASKS: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::CRYSTAL_BALL), 0));

    /// Prosperity-2022 p.4: a coin, then the top card is trashed, discarded, played, or stays.
    #[test]
    fn four_answers_for_the_card_on_top() {
        let g = ready(&[id::CRYSTAL_BALL], &[id::GOLD, id::ESTATE], &[]);
        assert_eq!((g.asks(), g.coins()), (ASKS, 1));
        assert_eq!(g.legal(), [Choice::Stop, TRASH, DISCARD, PLAY]);
        let trash = g.count(Loc::Trash, id::GOLD);
        let ends = |c: Choice| {
            let mut e = g;
            e.step(c);
            let at = [Loc::Deck(P0), Loc::Trash, Loc::Discard(P0), Loc::InPlay(P0)];
            assert_eq!(e.count(Loc::Hand(P0), id::GOLD), 0);
            (at.map(|l| e.count(l, id::GOLD)), e.coins(), e.size(Loc::Deck(P0)))
        };
        assert_eq!(ends(Choice::Stop), ([1, trash, 0, 0], 1, 2));
        assert_eq!(ends(TRASH), ([0, trash + 1, 0, 0], 1, 1));
        assert_eq!(ends(DISCARD), ([0, trash, 1, 0], 1, 1));
        assert_eq!(ends(PLAY), ([0, trash, 0, 1], 4, 1));
    }

    /// Only an Action or a Treasure can be played; the discard pile is shuffled under an empty deck,
    /// and with no card at all nothing is asked.
    #[test]
    fn an_estate_is_not_played_and_no_card_asks_nothing() {
        let g = ready(&[id::CRYSTAL_BALL], &[id::ESTATE], &[]);
        assert_eq!(g.legal(), [Choice::Stop, TRASH, DISCARD]);
        g.refused(PLAY);
        let g = ready(&[id::CRYSTAL_BALL], &[], &[id::GOLD]);
        assert_eq!((g.asks(), g.size(Loc::Discard(P0)), g.legal().len()), (ASKS, 0, 4));
        let g = ready(&[id::CRYSTAL_BALL], &[], &[]);
        assert_eq!((g.asks(), g.coins()), (Some((P0, Asker::Turn(Phase::Buy), 0)), 1));
    }

    /// An Action played in the Buy phase resolves, with the deck below it as the deck: a Village
    /// draws the next card. Its Actions play nothing more, and the Treasure it drew can be played.
    #[test]
    fn an_action_played_from_the_deck_draws_the_card_below_it() {
        let mut g = ready(&[id::CRYSTAL_BALL, id::SMITHY], &[id::VILLAGE, id::GOLD, id::COPPER], &[]);
        let actions = g.actions();
        g.step(PLAY);
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::GOLD)), (actions + 2, 1));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)));
        assert!(g.legal().contains(&card(id::GOLD)) && !g.legal().contains(&card(id::SMITHY)));
        assert_eq!(g.played(id::VILLAGE), 1);
    }

    /// The card played from the deck looks at the deck itself: a second Crystal Ball at the next
    /// card, a Sentry at the next two.
    #[test]
    fn a_card_played_from_the_deck_looks_at_the_cards_below() {
        let mut g = ready(&[id::CRYSTAL_BALL], &[id::CRYSTAL_BALL, id::GOLD, id::ESTATE], &[]);
        g.step(PLAY);
        assert_eq!((g.asks(), g.coins()), (ASKS, 2));
        g.step(PLAY);
        assert_eq!((g.coins(), g.count(Loc::DeckTop(P0, 1), id::ESTATE)), (5, 1));
        assert_eq!((g.size(Loc::Deck(P0)), g.count(Loc::InPlay(P0), id::CRYSTAL_BALL)), (1, 2));
        let mut g = ready(&[id::CRYSTAL_BALL], &[id::SENTRY, id::COPPER, id::GOLD, id::ESTATE, id::DUCHY], &[]);
        g.step(PLAY);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::SENTRY)));
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.s.looked(P0)), (1, 2));
    }

    /// It plays a Duration once, so it does not stay in play with it.
    #[test]
    fn does_not_stay_with_a_duration_it_played() {
        let mut g = ready(&[id::CRYSTAL_BALL], &[id::CARAVAN, id::GOLD], &[]);
        g.step(PLAY);
        g.next_turn();
        assert_eq!([id::CRYSTAL_BALL, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c)), [0, 1]);
    }

    /// The other player learns nothing from the question or from the card left on the deck, and sees
    /// the card trashed, discarded or played.
    #[test]
    fn the_other_player_learns_the_card_only_when_it_leaves_the_deck() {
        let [a, b] = [id::GOLD, id::ESTATE].map(|c| {
            let mut g = Game::new(&PILES);
            let other = if c == id::GOLD { id::ESTATE } else { id::GOLD };
            g.arrange(P0, &[id::CRYSTAL_BALL], &[c], &[other], &[]);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.play(id::CRYSTAL_BALL);
            g
        });
        let same = |a: &Game, b: &Game, viewer: Player| a.s.observe(viewer) == b.s.observe(viewer);
        assert!(same(&a, &b, P1) && !same(&a, &b, P0));
        assert_eq!(a.log_of_choice(Choice::Stop, P1), b.log_of_choice(Choice::Stop, P1));
        for (c, seen) in [(Choice::Stop, false), (TRASH, true), (DISCARD, true)] {
            let (mut a, mut b) = (a, b);
            a.step(c);
            b.step(c);
            assert_eq!(!same(&a, &b, P1), seen, "{c:?}");
            assert_eq!(a.seen(P1, Loc::Deck(P0), id::GOLD), 0);
        }
        // From the deck, not from the hand: the play takes nothing from what P1 knows of the hand.
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::CRYSTAL_BALL, id::GOLD, id::GOLD], &[id::GOLD, id::COPPER], &[], &[]);
        g.action_phase();
        let gold = g.slot(id::GOLD);
        g.run_steps(&[crate::turn::Step::RevealHand { player: P0 }]);
        g.until(P0, Phase::Treasure);
        g.play(id::CRYSTAL_BALL);
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::GOLD), 2);
        g.step(PLAY);
        assert_eq!((g.seen(P1, Loc::Hand(P0), id::GOLD), g.s.count(Loc::Hand(P0), gold)), (2, 2));
    }

    /// In a possessed turn the possessor sees the card and answers.
    #[test]
    fn the_possessor_sees_the_card() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[], &[], &[]);
        g.arrange(P1, &[id::CRYSTAL_BALL], &[id::GOLD], &[id::COPPER], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.until(P1, Phase::Treasure);
        g.play(id::CRYSTAL_BALL);
        assert_eq!((g.actor(), g.seen(P0, Loc::Deck(P1), id::GOLD)), (Some(P0), 1));
        g.step(TRASH);
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::GOLD), 1);
    }
}
