//! One point. Gained or trashed, it gives a victory token and a Silver
//! (Dominion-Empires-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct CrumblingCastle;

impl Behavior for CrumblingCastle {
    const ID: CardId = id::CRUMBLING_CASTLE;
    const TRIGGERS: &'static [Trigger<Self>] = &[
        Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: moved },
        Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: moved },
    ];
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    1
}

fn moved(h: Hook<'_, CrumblingCastle>, f: Fired) {
    let silver = h.state().slot_of(id::SILVER);
    let mut p = h.plan();
    p.add_vp(f.player, 1);
    if let Some(silver) = silver {
        p.gain(f.player, silver, GainTo::Discard);
    }
}

frames!(CrumblingCastle => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    fn gives(g: &Game) -> (i16, u8) {
        (g.s.observe(P0).vp_tokens(P0), g.count(Loc::Discard(P0), id::SILVER))
    }

    /// Empires p.5: gained, a token and a Silver; trashed, once more. With no Silver left, the token.
    #[test]
    fn a_token_and_a_silver_when_gained_and_when_trashed() {
        for silvers in [true, false] {
            let mut g = Game::new(&["Humble Castle", "Chapel"]);
            g.arrange(P0, &[id::CHAPEL, id::CRUMBLING_CASTLE], &[], &[], &[]);
            if !silvers {
                g.drain(id::SILVER, g.count(Loc::Supply, id::SILVER));
            }
            g.action_phase();
            g.play(id::CHAPEL);
            g.step(card(id::CRUMBLING_CASTLE));
            g.close(id::CHAPEL);
            assert_eq!(gives(&g), (1, u8::from(silvers)));

            let mut g = Game::new(&["Humble Castle"]);
            g.arrange(P0, &[id::GOLD, id::GOLD], &[], &[], &[]);
            g.drain(id::HUMBLE_CASTLE, 1);
            if !silvers {
                g.drain(id::SILVER, g.count(Loc::Supply, id::SILVER));
            }
            g.buy_phase(P0, &[id::GOLD, id::GOLD]);
            g.step(card(id::CRUMBLING_CASTLE));
            assert_eq!(gives(&g), (1, u8::from(silvers)));
        }
    }

    /// Empires p.12: Salt the Earth trashes the card on top of the pile, whose buyer gets both.
    #[test]
    fn trashed_from_the_supply_it_gives_its_trasher_both() {
        let k = Kingdom::from_names(&["Humble Castle"], &["Salt the Earth"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::GOLD, id::GOLD], &[], &[], &[]);
        g.drain(id::HUMBLE_CASTLE, 1);
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        g.step(card(id::SALT_THE_EARTH));
        assert!(!g.legal().contains(&card(id::SMALL_CASTLE)), "under the Crumbling Castle");
        g.step(card(id::CRUMBLING_CASTLE));
        assert_eq!(gives(&g), (2, 1), "one token is the Event's");
        assert_eq!(g.s.observe(P0).pile(id::HUMBLE_CASTLE)[0], id::SMALL_CASTLE);
    }
}
