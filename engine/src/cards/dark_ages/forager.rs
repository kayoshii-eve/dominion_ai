//! An Action and a Buy, a card in hand to the trash, then a coin for each differently named
//! Treasure in the trash (Dominion-Rules-DarkAges p.6). A card set aside in a possessed turn is
//! not in the trash.

use crate::card::prelude::*;

pub(crate) struct Forager;

impl Behavior for Forager {
    const ID: CardId = id::FORAGER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Forager>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.add_buys(1);
    p.ask(TrashOne { owner: me.owner() });
    p.then(Count);
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Forager> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Forager>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

/// Counted after the trash and what it set off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Count;

impl Then<Forager> for Count {
    fn resume(self, h: Hook<'_, Forager>) {
        let s = h.state();
        let mut n = 0u8;
        s.each_kind(Loc::Trash, &mut |k| n += u8::from(s.types_of(k).has(Types::TREASURE)));
        h.plan().add_coins(n);
    }
}

frames!(Forager => enum Frame {
    ask TrashOne(TrashOne),
    then Count(Count),
});
holds!(TrashOne { owner });
holds!(Count {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    #[test]
    fn counts_the_treasure_names_through_every_host() {
        for &host in Host::of(id::FORAGER) {
            let mut g = hosted(host, id::FORAGER, &[id::COPPER, id::SILVER, id::ESTATE], &[]);
            g.step(card(id::COPPER));
            if host.plays() == 2 {
                host.again(&mut g);
                g.step(card(id::SILVER));
            }
            assert_eq!(g.coins(), if host.plays() == 2 { 1 + 2 } else { 1 }, "{host:?}");
            assert_eq!(u16::from(g.buys()), 1 + host.plays());
        }
    }

    /// Copies of one kind count once, other kinds add; a card that is no Treasure counts nothing;
    /// an empty hand still counts the trash.
    #[test]
    fn counts_kinds_and_not_copies() {
        for hand in [&[id::FORAGER, id::ESTATE, id::DUCHY][..], &[id::FORAGER]] {
            let mut g = Game::new(&["Forager"]);
            g.arrange(P0, &[id::COPPER, id::COPPER, id::SILVER, id::GOLD, id::CURSE], &[], &[], &[]);
            g.arrange(P0, hand, &[], &[], &[]);
            g.action_phase();
            g.play(id::FORAGER);
            if hand.len() > 1 {
                g.step(card(id::ESTATE));
            }
            assert_eq!(g.coins(), 3);
        }
        let mut g = Game::new(&["Forager"]);
        g.arrange(P0, &[id::FORAGER], &[], &[], &[]);
        g.action_phase();
        g.play(id::FORAGER);
        assert_eq!((g.coins(), g.buys()), (1, 2), "the Copper of the first hand is there");
    }

    /// Tomb gives its token for the card trashed, and the coins count the same.
    #[test]
    fn on_tombs_turn() {
        let mut g = Game::traits(&["Forager"], &["Tomb"], &[]);
        g.arrange(P0, &[id::FORAGER, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::FORAGER);
        g.step(card(id::COPPER));
        assert_eq!((g.coins(), g.vp_tokens()), (1, [1, 0]));
    }

    /// Dominion-Alchemy-Rules p.5: in a possessed turn the card trashed is set aside, so it is
    /// not counted.
    #[test]
    fn in_a_possessed_turn_the_card_set_aside_is_not_counted() {
        let mut g = Game::new(&["Forager", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::ESTATE; 8], &[], &[]);
        g.arrange(P1, &[id::FORAGER, id::GOLD, id::CURSE], &[], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Possessed);
        g.play(id::FORAGER);
        g.step(card(id::GOLD));
        assert_eq!((g.coins(), g.count(Loc::Trash, id::GOLD), g.count(Loc::PossessedTrash(P1), id::GOLD)), (1, 0, 1));
    }

    /// The hand is not shown: the worlds swap a card in hand and one on the deck.
    #[test]
    fn the_hand_stays_hidden() {
        let w = worlds(&["Forager"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::FORAGER, id::ESTATE, x], &[id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::FORAGER, id::ESTATE]));
    }
}
