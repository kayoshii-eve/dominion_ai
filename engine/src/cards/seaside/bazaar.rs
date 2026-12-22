use crate::card::prelude::*;

pub(crate) struct Bazaar;

impl Behavior for Bazaar {
    const ID: CardId = id::BAZAAR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Bazaar>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
    p.add_coins(1);
}

frames!(Bazaar => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Seaside2nd p.4. Under Throne Room twice; with nothing to draw the rest still applies.
    #[test]
    fn bazaar_draws_one_gives_two_actions_and_a_coin() {
        let mut g = Game::new(&["Bazaar", "Throne Room"]);
        g.arrange(P0, &[id::THRONE_ROOM, id::BAZAAR], &[id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::BAZAAR));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD), g.actions(), g.coins()), (1, 1, 4, 2));
        alike(P1, drawing(&["Bazaar"], id::BAZAAR, 1), 1, playing(&[id::BAZAAR]));
    }
}
