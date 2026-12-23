//! An Event: a victory token, then trash a Victory card from the Supply
//! (`docs/rules/cards/empires.md`, Salt the Earth).

use crate::card::prelude::*;

pub(crate) struct SaltTheEarth;

impl Behavior for SaltTheEarth {
    const ID: CardId = id::SALT_THE_EARTH;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, SaltTheEarth>, buyer: Player) {
    let mut p = h.plan();
    p.add_vp(buyer, 1);
    p.ask(Choose { buyer });
}

/// Required while a Supply pile has a Victory card to give; the buyer is the one who trashes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    buyer: Player,
}

impl Decide<SaltTheEarth> for Choose {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::VICTORY) && s.in_supply(card) && s.count(Loc::Supply, card) > 0
    }

    fn resume(self, h: Hook<'_, SaltTheEarth>, card: Slot) {
        h.plan().trash(self.buyer, card, Loc::Supply);
    }
}

frames!(SaltTheEarth => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::SALT_THE_EARTH);
    const SALT: Asker = Asker::Card(id::SALT_THE_EARTH);

    fn game(landscapes: &[&str]) -> Game {
        Game::traits(&["Gardens", "Festival", "Possession"], landscapes, &[])
    }

    fn victory(g: &Game) -> Vec<Option<&'static str>> {
        offered(&g.legal())
    }

    /// A token, then one of the Victory piles; the card goes to the trash and no one gains it.
    #[test]
    fn a_token_and_a_victory_card_from_the_supply() {
        let mut g = game(&["Salt the Earth"]);
        g.buy_phase(P0, &[id::GOLD, id::COPPER]);
        g.step(EVENT);
        assert_eq!((g.vp_tokens(), g.asks()), ([1, 0], Some((P0, SALT, 0))));
        let mut names = victory(&g);
        names.sort();
        assert_eq!(names, [Some("Duchy"), Some("Estate"), Some("Gardens"), Some("Province")]);
        let (trash, supply) = (g.count(Loc::Trash, id::PROVINCE), g.count(Loc::Supply, id::PROVINCE));
        g.step(card(id::PROVINCE));
        assert_eq!((g.count(Loc::Trash, id::PROVINCE), g.count(Loc::Supply, id::PROVINCE)), (trash + 1, supply - 1));
    }

    #[test]
    fn bought_twice_and_tomb_gives_its_token() {
        let mut g = game(&["Salt the Earth", "Tomb"]);
        g.arrange(P0, &[id::FESTIVAL, id::GOLD, id::GOLD], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        for _ in 0..2 {
            g.step(EVENT);
            g.step(card(id::ESTATE));
        }
        assert_eq!(g.vp_tokens(), [4, 0]);
    }

    /// An empty pile is not offered; with every Victory pile empty the token is all.
    #[test]
    fn empty_victory_piles() {
        let mut g = game(&["Salt the Earth"]);
        g.buy_phase(P0, &[id::GOLD, id::SILVER]);
        for c in [id::ESTATE, id::DUCHY, id::PROVINCE, id::GARDENS] {
            g.drain(c, g.count(Loc::Supply, c));
        }
        g.step(EVENT);
        assert_eq!(g.vp_tokens(), [1, 0]);
    }

    /// The last Province trashed ends the game at the end of the turn.
    #[test]
    fn the_last_province_ends_the_game() {
        let mut g = game(&["Salt the Earth"]);
        g.buy_phase(P0, &[id::GOLD, id::COPPER]);
        g.drain(id::PROVINCE, 7);
        g.step(EVENT);
        g.step(card(id::PROVINCE));
        while g.s.decision().is_some() {
            g.step(Choice::Stop);
        }
        assert!(g.s.status().over().is_some());
    }

    /// The Supply's card is no card of the possessed player: it stays in the trash.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game(&["Salt the Earth"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::GOLD, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(EVENT);
        let trash = g.count(Loc::Trash, id::DUCHY);
        g.step(card(id::DUCHY));
        assert_eq!((g.vp_tokens(), g.count(Loc::Trash, id::DUCHY)), ([0, 1], trash + 1));
        assert_eq!(g.size(Loc::PossessedTrash(P1)), 0);
    }
}
