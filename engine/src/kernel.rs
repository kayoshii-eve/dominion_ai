//! The engine's own modules, gathered under one parent so that the card API can be sealed.
//!
//! Card files live inside the crate (`crate::cards`), so every `pub(crate)` item is part of what
//! a card can call. An item marked `pub(in crate::kernel)` is visible to every module listed here
//! and to none under `cards/`: that is how card code is kept from building a `Me`, a `Slot`, a
//! `PlayRef` or a `Selection`, from pushing an engine frame, and from reading the state's fields
//! (design document, B6). The files stay at `src/<module>.rs`; `lib.rs` re-exports each module
//! at the crate root, so paths read `crate::turn::Step` everywhere.

#[path = "answers.rs"]
pub(crate) mod answers;
#[path = "batch.rs"]
pub(crate) mod batch;
#[path = "card.rs"]
pub(crate) mod card;
#[path = "chance.rs"]
pub(crate) mod chance;
#[path = "decision.rs"]
pub(crate) mod decision;
#[path = "frame.rs"]
pub(crate) mod frame;
#[path = "ids.rs"]
pub(crate) mod ids;
#[path = "log.rs"]
pub(crate) mod log;
#[path = "obscheck.rs"]
pub mod obscheck;
#[path = "observe.rs"]
pub(crate) mod observe;
#[path = "par.rs"]
pub(crate) mod par;
#[path = "selfcheck.rs"]
pub mod selfcheck;
#[path = "setup.rs"]
pub(crate) mod setup;
#[path = "state.rs"]
pub(crate) mod state;
#[path = "turn.rs"]
pub(crate) mod turn;
#[cfg(test)]
#[path = "verify_turns.rs"]
mod verify_turns;
#[path = "view.rs"]
pub(crate) mod view;
#[path = "zones.rs"]
pub(crate) mod zones;
