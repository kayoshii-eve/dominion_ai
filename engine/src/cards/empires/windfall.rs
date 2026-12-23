//! An Event: with the deck and the discard pile both empty, three Golds
//! (`docs/rules/cards/empires.md`, Windfall).

use crate::card::prelude::*;

pub(crate) struct Windfall;

impl Behavior for Windfall {
    const ID: CardId = id::WINDFALL;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

/// Looked at once, so the first Gold in the discard pile does not stop the others. A short pile
/// gives what it has.
fn buy(h: Hook<'_, Windfall>, buyer: Player) {
    let s = h.state();
    let empty = s.size(Loc::Deck(buyer)) == 0 && s.size(Loc::Discard(buyer)) == 0;
    let Some(gold) = s.slot_of(id::GOLD).filter(|_| empty) else { return };
    let mut p = h.plan();
    for _ in 0..3 {
        p.gain(buyer, gold, GainTo::Discard);
    }
}

frames!(Windfall => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::WINDFALL);

    fn game() -> Game {
        Game::traits(&["Festival", "Possession"], &["Windfall"], &[])
    }

    /// Golds that have left the pile since `g` was `before`.
    fn taken(before: &Game, g: &Game) -> u8 {
        before.count(Loc::Supply, id::GOLD) - g.count(Loc::Supply, id::GOLD)
    }

    /// `P0` in its Buy phase with `treasures` played, and nothing in deck or discard pile but
    /// what `top` and `discard` name.
    fn at(treasures: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = game();
        g.arrange(P0, treasures, top, &[], discard);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g
    }

    #[test]
    fn three_golds_with_deck_and_discard_empty() {
        let before = at(&[id::GOLD, id::SILVER], &[], &[]);
        let mut g = before;
        g.step(EVENT);
        assert_eq!(taken(&before, &g), 3);
    }

    #[test]
    fn a_card_in_the_deck_or_the_discard_pile_stops_it() {
        for (top, discard) in [(&[id::ESTATE][..], &[][..]), (&[], &[id::ESTATE])] {
            let before = at(&[id::GOLD, id::SILVER], top, discard);
            let mut g = before;
            g.step(EVENT);
            assert_eq!(taken(&before, &g), 0);
        }
    }

    /// Bought again the discard pile holds the first Golds, so nothing comes; two Buys and ten
    /// coins are exactly enough. A short pile gives what it has.
    #[test]
    fn bought_twice_and_with_a_short_pile() {
        let mut g = game();
        g.arrange(P0, &[id::FESTIVAL, id::GOLD, id::GOLD, id::SILVER], &[], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.drain(id::GOLD, g.count(Loc::Supply, id::GOLD) - 2);
        g.step(EVENT);
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.size(Loc::Discard(P0))), (2, 2));
        assert_eq!((g.coins(), g.buys()), (5, 1));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)), "no Treasure after it");
        g.step(EVENT);
        assert_eq!(g.count(Loc::Supply, id::GOLD), 0);
    }

    /// The possessed player's empty deck and discard pile are read, and the possessor gains.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::GOLD, id::SILVER], &[], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        let owned = |g: &Game, p: Player| {
            [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p)].map(|at| g.count(at, id::GOLD)).iter().sum::<u8>()
        };
        let before = (g, owned(&g, P0), owned(&g, P1));
        g.step(EVENT);
        assert_eq!(taken(&before.0, &g), 3);
        assert_eq!(owned(&g, P0) - before.1, 3);
    }
}
