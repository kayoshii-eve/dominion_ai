//! Three coins; for the rest of the turn its player may put each card they gain onto their deck
//! (DomPlunder p.9). It adds a question to every gain, so "play all" leaves it.

use crate::card::prelude::*;
use crate::cards::menagerie::way_of_the_seal::may_deck;

pub(crate) struct Insignia;

impl Behavior for Insignia {
    const ID: CardId = id::INSIGNIA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Insignia>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.each_time(me.owner(), When::Gain, Gained);
}

may_deck!(Insignia);

frames!(Insignia => enum Frame {
    each Gained(Gained),
    ask Put(Put),
});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// DomPlunder p.9: each later gain of the turn may go onto the deck, a Loot too, whichever it is.
    #[test]
    fn each_gain_may_go_onto_the_deck() {
        let mut g = Game::loots(&[], &["Looting"]);
        g.arrange(P0, &[id::INSIGNIA, id::GOLD, id::GOLD], &[id::COPPER; 5], &[], &[]);
        g.show_on_pile(id::SWORD);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        [id::INSIGNIA, id::GOLD, id::GOLD].into_iter().for_each(|c| g.play(c));
        g.until(P0, Phase::Buy);
        g.set_buys(3);
        g.step(card(id::LOOTING));
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::INSIGNIA)));
        g.step(Choice::Mode(1));
        assert_eq!((g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (0, 6));
        assert_eq!(g.seen(P1, Loc::Deck(P0), id::SWORD), 1, "both saw it");
        g.step(card(id::COPPER));
        g.step(Choice::Mode(0));
        assert_eq!((g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (1, 6));
        g.next_turn();
        g.next_turn();
        g.buy_phase(P0, &[id::GOLD]);
        g.step(card(id::SILVER));
        assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 1, "it lasts for one turn");
    }
}
