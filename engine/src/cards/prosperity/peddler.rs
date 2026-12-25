//! A card, an Action and a coin. In a Buy phase each copy, wherever it is, costs two coins less for each
//! Action the turn's player has in play, never below 0 (Prosperity-2022 p.6).

use crate::card::prelude::*;

pub(crate) struct Peddler;

impl Behavior for Peddler {
    const ID: CardId = id::PEDDLER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COST: Option<CostFn> = Some(cost);
}

fn play(h: Hook<'_, Peddler>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coins(1);
}

fn cost(s: &State, printed: Cost) -> Cost {
    if !s.in_buy_phase() {
        return printed;
    }
    let actions = s.count_of(Loc::InPlay(s.turn_player()), Types::ACTION);
    Cost { coins: printed.coins.saturating_sub(actions.saturating_mul(2)), ..printed }
}

frames!(Peddler => enum Frame {});
