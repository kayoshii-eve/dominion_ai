//! An Artifact: its holder's Clean-up draws one card more (Dominion-Renaissance-Rules p.5). The
//! draw reads who holds it (`turn::cleanup_discard`): no window opens between the discard and the
//! draw.

use crate::card::prelude::*;

pub(crate) struct Flag;

impl Behavior for Flag {
    const ID: CardId = id::FLAG;
}

frames!(Flag => enum Frame {});
