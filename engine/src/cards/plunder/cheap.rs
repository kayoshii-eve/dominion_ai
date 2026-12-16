//! A Trait. Cards from its pile cost one coin less for the whole game, never below zero, and
//! other cost parts are unchanged (DomPlunder p.7).

use crate::card::prelude::*;

pub(crate) struct Cheap;

impl Behavior for Cheap {
    const ID: CardId = id::CHEAP;
    const TRAIT: Option<TraitRule> = Some(TraitRule { follow: 1, cheaper: 1, return_from_play: false });
}

frames!(Cheap => enum Frame {});
