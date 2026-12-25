//! It trashes itself for a cheaper card, which its player may play if it is an Action or a Treasure
//! (DomPlunder p.10). An Action in the Action phase, a Treasure in the Buy phase; the play of the card
//! gained uses no Action. A play that finds it out of play, the second of a Throne Room, gains nothing.

use crate::card::prelude::*;

pub(crate) struct SpellScroll;

impl Behavior for SpellScroll {
    const ID: CardId = id::SPELL_SCROLL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

/// Its hooks play a card.
impl PlaysCards for SpellScroll {}

fn play(h: Hook<'_, SpellScroll>, me: Me) {
    h.plan().trash_this(me).after(Trashed { me });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trashed {
    me: Me,
}

impl After<SpellScroll> for Trashed {
    fn resume(self, h: Hook<'_, SpellScroll>, did: Outcome) {
        if did.moved > 0 {
            h.plan().ask(Cheaper { me: self.me });
        }
    }
}

/// Required while a pile offers a cheaper card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Cheaper {
    me: Me,
}

impl Decide<SpellScroll> for Cheaper {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).lt(s.cost_of(self.me.card()))
    }

    fn resume(self, h: Hook<'_, SpellScroll>, card: Slot) {
        h.plan().gain(self.me.owner(), card, GainTo::Discard).after(Gained { owner: self.me.owner() });
    }
}

/// The card can be played from the discard pile while the gain's effects left it there: no Action and
/// no Treasure is gained to another place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained {
    owner: Player,
}

impl After<SpellScroll> for Gained {
    fn resume(self, h: Hook<'_, SpellScroll>, did: Outcome) {
        let Some(card) = did.card.filter(|_| did.lies()) else { return };
        let types = h.state().types_of(card);
        if types.has(Types::ACTION) || types.has(Types::TREASURE) {
            h.plan().ask(PlayIt { owner: self.owner, card });
        }
    }
}

/// Picking the card plays it; Stop leaves it where it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayIt {
    owner: Player,
    card: Slot,
}

impl Decide<SpellScroll> for PlayIt {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn allows(&self, _s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| c == self.card)
    }

    fn resume(self, h: Hook<'_, SpellScroll>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().play(self.owner, card, Loc::DiscardTop(self.owner), None, 1);
        }
    }
}

frames!(SpellScroll => enum Frame {
    after Trashed(Trashed),
    ask Cheaper(Cheaper),
    after Gained(Gained),
    ask PlayIt(PlayIt),
});
holds!(Trashed { me });
holds!(Cheaper { me });
holds!(Gained { owner });
holds!(PlayIt { owner } cards { card });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const C: CardId = id::COPPER;

    fn ready(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::loots(piles, &[]);
        g.arrange(P0, hand, &[C; 8], &[], &[]);
        g.action_phase();
        g
    }

    /// DomPlunder p.10: played as an Action it uses one, is trashed, and the card gained may be played for
    /// none. It costs seven, so no Province and no other Loot.
    #[test]
    fn as_an_action_it_becomes_a_cheaper_card() {
        let mut g = ready(&["Village"], &[id::SPELL_SCROLL]);
        g.play(id::SPELL_SCROLL);
        assert_eq!(g.count(Loc::Trash, id::SPELL_SCROLL), 1);
        let offered = [id::GOLD, id::VILLAGE, id::PROVINCE, id::SWORD].map(|c| g.legal().contains(&card(c)));
        assert_eq!(offered, [true, true, false, false]);
        g.step(card(id::VILLAGE));
        assert_eq!(g.legal(), [Choice::Stop, card(id::VILLAGE)]);
        let mut kept = g;
        kept.step(Choice::Stop);
        assert_eq!(kept.count(Loc::Discard(P0), id::VILLAGE), 1);
        g.play(id::VILLAGE);
        assert_eq!((g.actions(), g.count(Loc::InPlay(P0), id::VILLAGE), g.size(Loc::Hand(P0))), (2, 1, 1));
    }

    /// In the Buy phase it is a Treasure, and plays an Action all the same. A Victory card is not played.
    #[test]
    fn as_a_treasure_in_the_buy_phase() {
        let mut g = ready(&["Village"], &[id::SPELL_SCROLL]);
        g.until(P0, Phase::Treasure);
        g.play(id::SPELL_SCROLL);
        let mut duchy = g;
        duchy.step(card(id::DUCHY));
        assert!(!duchy.legal().contains(&card(id::DUCHY)));
        g.step(card(id::VILLAGE));
        g.play(id::VILLAGE);
        assert_eq!((g.count(Loc::InPlay(P0), id::VILLAGE), g.size(Loc::Hand(P0))), (1, 1));
    }

    /// The second play of a Throne Room finds it gone: one card.
    #[test]
    fn played_twice_it_gains_once() {
        let mut g = ready(&["Throne Room"], &[id::THRONE_ROOM, id::SPELL_SCROLL]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SPELL_SCROLL));
        g.step(card(id::GOLD));
        g.play(id::GOLD);
        assert_eq!((g.count(Loc::InPlay(P0), id::GOLD), g.size(Loc::Discard(P0)), g.coins()), (1, 0, 3));
        assert!(matches!(g.asks(), Some((P0, Asker::Turn(_), _))));
    }

    /// Moved on by an effect of the gain, the card is not there to be played.
    #[test]
    fn a_card_moved_on_is_not_played() {
        let mut g = ready(&["Village", "Watchtower"], &[id::SPELL_SCROLL, id::WATCHTOWER]);
        g.play(id::SPELL_SCROLL);
        g.step(card(id::VILLAGE));
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(1));
        assert!(matches!(g.asks(), Some((P0, Asker::Turn(_), _))), "{:?}", g.asks());
        assert_eq!(g.count(Loc::InPlay(P0), id::VILLAGE), 0);
    }

    /// In a possessed turn the possessor gains the card, so nothing is played.
    #[test]
    fn a_possessor_gains_the_card() {
        let mut g = possessed(&["Jewelled Egg", "Village"], &[id::SPELL_SCROLL], &[C; 6]);
        g.play(id::SPELL_SCROLL);
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1);
        assert!(matches!(g.asks(), Some((P1, Asker::Turn(_), _))), "{:?}", g.asks());
    }

    /// The deepest play: its trash heard by Tomb, its gain by a trigger, within the bound.
    #[test]
    fn the_stack_stays_within_the_bound() {
        let k = Kingdom::on_trial(&["Jewelled Egg", "Border Village", "King's Cache"], &["Tomb"]).expect("runs");
        let mut g = Game::of(k.clone(), Rules::default(), 17);
        g.arrange(P0, &[id::KINGS_CACHE, id::SPELL_SCROLL], &[C; 8], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::KINGS_CACHE);
        g.step(card(id::SPELL_SCROLL));
        g.step(card(id::BORDER_VILLAGE));
        g.step(card(id::SILVER));
        g.play(id::BORDER_VILLAGE);
        assert!(g.max.stack <= k.stack_bound(), "{} of {}", g.max.stack, k.stack_bound());
        assert_eq!(g.vp_tokens(), [1, 0]);
    }
}
