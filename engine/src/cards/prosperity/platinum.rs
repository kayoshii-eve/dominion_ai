//! Five coins, under Envious too, which names Silver and Gold. In the Supply of a game with Colony (Prosperity-2022 p.2).

use crate::card::prelude::*;

pub(crate) struct Platinum;

impl Behavior for Platinum {
    const ID: CardId = id::PLATINUM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Platinum>, _me: Me) {
    h.plan().add_coins(5);
}

frames!(Platinum => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    /// Prosperity-2022 p.2: 12 cards in the Supply, five coins, played by "play all".
    #[test]
    fn it_gives_five_coins() {
        let k = Kingdom::from_names(&["Village"], &[]).and_then(Kingdom::with_colony).expect("runs");
        let mut g = Game::of(k, Rules::default(), 17);
        assert_eq!(g.count(Loc::Supply, id::PLATINUM), 12);
        g.buy_phase(P0, &[id::PLATINUM, id::GOLD, id::COPPER]);
        assert_eq!(g.coins(), 9);
        let left = g.count(Loc::Supply, id::PLATINUM);
        g.step(card(id::PLATINUM));
        assert_eq!(g.count(Loc::Supply, id::PLATINUM), left - 1, "it can be bought");
        assert_eq!(Game::new(&["Village"]).s.slot_of(id::PLATINUM), None, "only when asked for");
    }
}
