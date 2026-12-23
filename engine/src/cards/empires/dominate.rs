//! An Event: a Province, and nine victory tokens when one was gained
//! (`docs/rules/cards/empires.md`, Dominate).

use crate::card::prelude::*;

pub(crate) struct Dominate;

impl Behavior for Dominate {
    const ID: CardId = id::DOMINATE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Dominate>, buyer: Player) {
    if let Some(province) = h.state().slot_of(id::PROVINCE) {
        h.plan().gain(buyer, province, GainTo::Discard).after(Gained { buyer });
    }
}

/// Nothing gained: the pile was empty, or in a possessed turn the possessor gained it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained {
    buyer: Player,
}

impl After<Dominate> for Gained {
    fn resume(self, h: Hook<'_, Dominate>, did: Outcome) {
        if did.moved > 0 {
            h.plan().add_vp(self.buyer, 9);
        }
    }
}

frames!(Dominate => enum Frame {
    after Gained(Gained),
});
holds!(Gained { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::DOMINATE);
    const FOURTEEN: [CardId; 5] = [id::GOLD, id::GOLD, id::GOLD, id::GOLD, id::SILVER];

    fn game() -> Game {
        Game::traits(&["Festival", "Possession"], &["Dominate"], &[])
    }

    fn provinces(before: &Game, g: &Game) -> u8 {
        before.count(Loc::Supply, id::PROVINCE) - g.count(Loc::Supply, id::PROVINCE)
    }

    /// Fourteen coins exactly, for a Province and nine tokens.
    #[test]
    fn a_province_and_nine_tokens() {
        let mut g = game();
        g.buy_phase(P0, &FOURTEEN);
        let before = g;
        g.step(EVENT);
        assert_eq!((provinces(&before, &g), g.vp_tokens()), (1, [9, 0]));
    }

    #[test]
    fn bought_twice() {
        let mut g = game();
        g.arrange(P0, &[id::FESTIVAL, id::GOLD, id::GOLD, id::GOLD, id::GOLD, id::GOLD], &[], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        assert_eq!(g.coins(), 17);
        let before = g;
        g.step(EVENT);
        assert_eq!((g.coins(), g.buys(), g.vp_tokens()), (3, 1, [9, 0]));
        assert!(!g.legal().contains(&EVENT));
        assert_eq!(provinces(&before, &g), 1);
    }

    #[test]
    fn with_no_province_left_nothing_is_given() {
        let mut g = game();
        g.buy_phase(P0, &FOURTEEN);
        g.drain(id::PROVINCE, 8);
        g.step(EVENT);
        assert_eq!(g.vp_tokens(), [0, 0]);
    }

    /// The possessor gains the Province; the possessed player gained nothing, and takes no token.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &FOURTEEN, &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        let before = g;
        g.step(EVENT);
        assert_eq!((provinces(&before, &g), g.vp_tokens()), (1, [0, 0]));
    }
}
