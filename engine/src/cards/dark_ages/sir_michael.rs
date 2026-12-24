//! The other player discards down to three cards in hand, then the attack of the Knights
//! (`docs/rules/cards/dark_ages.md`).

use crate::card::prelude::*;

pub(crate) struct SirMichael;

impl Behavior for SirMichael {
    const ID: CardId = id::SIR_MICHAEL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, SirMichael>, me: Me) {
    h.plan().attack_others(me, Hit);
}

/// The victim picks the cards to discard, as for Militia: they go together (Q-0009).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardDown {
    victim: Player,
    excess: u8,
}

impl DiscardDown {
    /// None for a hand of three or fewer.
    fn of(hand: u16, victim: Player) -> Option<DiscardDown> {
        let excess = hand.checked_sub(3).filter(|&n| n > 0)?;
        Some(DiscardDown { victim, excess: excess.min(u8::MAX.into()) as u8 })
    }
}

impl Selects<SirMichael> for DiscardDown {
    fn subject(&self) -> Player {
        self.victim
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.victim), min: self.excess, max: self.excess }
    }

    fn take(self, h: Hook<'_, SirMichael>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

knight!(SirMichael, first DiscardDown);

frames!(SirMichael => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
    pick Discard(DiscardDown),
});
holds!(DiscardDown { victim, excess });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Both parts are of one attack: the discard first, so that what it puts on the discard pile can
    /// be shuffled for the cards shown. A hand of three stays; Moat keeps both away.
    #[test]
    fn the_hand_goes_down_to_three_before_the_cards_are_shown() {
        let ready = |hand: &[CardId], deck: &[CardId]| {
            let mut g = Game::new(&["Dame Anna", "Moat"]);
            g.arrange(P0, &[id::SIR_MICHAEL], &[], &[], &[]);
            g.arrange(P1, hand, deck, &[], &[]);
            g.action_phase();
            g.play(id::SIR_MICHAEL);
            g
        };
        let mut g = ready(&[id::GOLD, id::GOLD, id::COPPER, id::COPPER, id::COPPER], &[]);
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::SIR_MICHAEL), 2)));
        g.step(card(id::GOLD));
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Trash, id::GOLD), g.size(Loc::Hand(P1))), (1, 3));
        assert_eq!(g.count(Loc::Discard(P1), id::GOLD), 1);

        let g = ready(&[id::COPPER; 3], &[id::GOLD, id::COPPER]);
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Trash, id::GOLD)), (3, 1));

        let mut g = ready(&[id::MOAT, id::COPPER, id::COPPER, id::COPPER], &[id::GOLD, id::COPPER]);
        g.step(card(id::MOAT));
        g.close(id::MOAT);
        assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Trash)), (4, 0));
    }
}
