//! A Trait. A play of a card from its pile follows the instructions twice, as one play; when
//! such a card would move from play to the discard pile, it returns to its pile instead
//! (DomPlunder p.8, F2).

use crate::card::prelude::*;

pub(crate) struct Reckless;

impl Behavior for Reckless {
    const ID: CardId = id::RECKLESS;
    const TRAIT: Option<TraitRule> = Some(TraitRule { follow: 2, cheaper: 0, return_from_play: true });
}

frames!(Reckless => enum Frame {});
