//! What a Quest, a Scouting Party and a Raze do by their numbers, read from the choices and the
//! public log, never from their own frames: the cards a Quest discards and the Gold it gains, the
//! Buy a Scouting Party leaves and the cards it looks at and discards, and how many cards a Raze
//! looks at, by the cost its trashed card had, takes and discards (`docs/rules/cards/adventures.md`). Also the Experiments of the
//! Reckless pile that left play for it by their own instructions, which `TraitRecord` needs
//! (`renaissance.md`).

use crate::decision::{Asker, Choice, Decision};
use crate::frame::{Auto, Frame};
use crate::ids::{id, info, CardId, Player};
use crate::state::State;
use crate::turn::{Phase, TurnKind, When};
use crate::view::{Entry, Verb};
use crate::zones::Loc;

/// Whether the game has a card or an Event whose acts this record reads in the log.
pub(super) fn reads_moves(s: &State) -> bool {
    let landscape = [id::QUEST, id::SCOUTING_PARTY].iter().any(|&e| super::has_landscape(s, e));
    landscape || s.slot_of(id::RAZE).is_some() || super::reckless_pile(s) == Some(id::EXPERIMENT)
}

/// A purchase whose text is not yet done.
#[derive(Clone, Copy, Debug)]
struct Bought {
    event: CardId,
    buyer: Player,
    gainer: Player,
    /// The cards its text discards, and those the log has shown.
    discards: u16,
    discarded: u16,
    /// Quest's Gold, and the Golds the log has shown.
    golds: u16,
    gained: u16,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct LooksRecord {
    bought: Option<Bought>,
    /// The coins of the card a Raze trashed, or 0 for none, while its look has not come.
    raze: Option<u8>,
    /// The cards a Raze looked at, while its take has not come.
    taking: Option<u16>,
    /// Experiments of the Reckless pile that went back to it from play by their own play. Those a
    /// Way sent are `TraitRecord::sent`.
    pub(super) reckless_gone: u64,
}

/// The cards `p` can look at or draw.
fn pile(s: &State, p: Player) -> u16 {
    s.size(Loc::Deck(p)) + s.size(Loc::Discard(p))
}

impl LooksRecord {
    /// A record whose Raze has looked at `n` cards and not yet taken one.
    #[cfg(test)]
    pub(super) fn taking(n: u16) -> LooksRecord {
        LooksRecord { taking: Some(n), ..LooksRecord::default() }
    }

    /// The first difference after the choice `c` of `d`, made in `before`, led to `s` through the
    /// answers `autos`.
    pub(super) fn stepped(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        autos: &[Auto],
        log: &[Entry],
    ) -> Option<String> {
        let player = before.turn.player;
        let gainer = if before.turn.kind == TurnKind::Possessed { player.other() } else { player };
        let mut wrong = None;
        let by_player = |e: &Entry| match e {
            Entry::Moved { player: p, verb, count, cards, .. } if *p == player => Some((*verb, *count, cards.clone())),
            _ => None,
        };
        let trashed = |only: Option<CardId>| {
            log.iter().filter_map(by_player).find_map(|(verb, _, cards)| {
                let card = cards.first().copied()?;
                (matches!(verb, Verb::Trash | Verb::TrashThis) && only.is_none_or(|o| o == card)).then_some(card)
            })
        };
        // The Way choice answered with a Way, or the Butterfly's own question: the Way sends it.
        let way = |d: Decision, c: Choice| {
            let chosen = d.kind.step == 2 && matches!((d.kind.asker, c), (Asker::Turn(_), Choice::Card(_)));
            chosen || d.kind.asker == Asker::Card(id::WAY_OF_THE_BUTTERFLY)
        };
        if super::reckless_pile(s) == Some(id::EXPERIMENT)
            && !way(d, c)
            && !autos.iter().any(|a| way(a.decision, a.choice))
        {
            let back = log.iter().filter(
                |e| matches!(e, Entry::Moved { verb: Verb::LeavePlay, cards, .. } if cards.contains(&id::EXPERIMENT)),
            );
            self.reckless_gone += back.count() as u64;
        }
        let cost = |card: Option<CardId>| card.and_then(|c| before.slot_of(c)).map_or(0, |k| before.cost_of(k).coins);

        // Quest's price, chosen with the hand it is paid from. A token spent here is a mode too.
        if let (Asker::Card(id::QUEST), 0, Choice::Mode(price @ 0..=2)) = (d.kind.asker, d.kind.step, c) {
            let hand = before.size(Loc::Hand(player));
            let curses = before.slot_of(id::CURSE).map_or(0, |k| u16::from(before.count(Loc::Hand(player), k)));
            let (discards, paid) = match price {
                0 => (1, true),
                1 => (curses.min(2), curses >= 2),
                _ => (hand.min(6), hand >= 6),
            };
            let left = before.slot_of(id::GOLD).is_some_and(|k| before.count(Loc::Supply, k) > 0);
            let golds = u16::from(paid && left);
            self.bought =
                Some(Bought { event: id::QUEST, buyer: player, gainer, discards, discarded: 0, golds, gained: 0 });
        }
        if log.iter().any(|e| matches!(e, Entry::Bought { event: id::SCOUTING_PARTY, .. })) {
            let discards = pile(before, player).min(3);
            let event = id::SCOUTING_PARTY;
            self.bought = Some(Bought { event, buyer: player, gainer, discards, discarded: 0, golds: 0, gained: 0 });
            let want = pile(before, player).min(5);
            let looked = log.iter().filter_map(by_player).find(|(verb, ..)| *verb == Verb::Look);
            let has = looked.map_or(0, |(_, n, _)| n);
            if has != want {
                wrong = Some(format!("Scouting Party looked at {has} cards, {want} by its text"));
            }
            if c == Choice::Card(event) && s.turn.number == before.turn.number && s.turn.phase == Phase::Buy {
                let cost = info(event).cost.map_or(0, |c| u16::from(c.coins));
                let (has, want) = ((s.turn.buys, s.turn.coins), (before.turn.buys, before.turn.coins - cost));
                if has != want {
                    wrong = Some(format!("Scouting Party left {has:?} Buys and coins, {want:?} by its text"));
                }
            }
        }
        if let Some(mut b) = self.bought.take() {
            // What follows a Clean-up in the step is the next turn's. With no card in hand or play it
            // shows only its draw, and Possession's return of trashed cards reads as discards after
            // that: what is discarded after the buyer draws is not the purchase's.
            let cleanup = |e: &Entry| matches!(e, Entry::Moved { verb: Verb::Cleanup, .. });
            let mut drawn = false;
            for e in log.iter().take_while(|e| !cleanup(e)) {
                let Entry::Moved { player: p, verb, count, cards, .. } = e else { continue };
                drawn |= *p == b.buyer && *verb == Verb::Draw;
                if !drawn && *p == b.buyer && matches!(verb, Verb::Discard | Verb::DiscardTogether) {
                    b.discarded += count;
                }
                if *p == b.gainer && *verb == Verb::Gain {
                    b.gained += cards.iter().filter(|&&c| c == id::GOLD).count() as u16;
                }
            }
            let again = s.decision().is_some_and(|d| (d.kind.asker, d.kind.step) == (Asker::Turn(Phase::Buy), 0));
            // The window of the end of the phase comes after all a purchase does (Wine Merchant).
            let ends = super::windows(s, When::BuyPhaseEnd).count() > 0;
            let done = again
                || ends
                || s.result.is_some()
                || s.turn.number != before.turn.number
                || s.turn.phase != Phase::Buy;
            if !done {
                self.bought = Some(b);
            } else if b.discarded != b.discards {
                wrong = Some(format!("{:?} discarded {}, {} by its text", b.event, b.discarded, b.discards));
            } else if b.gained < b.golds || b.gained > b.golds && before.slot_of(id::TUNNEL).is_none() {
                // A Tunnel among the discards brings a Gold of its own.
                wrong = Some(format!("{:?} gained {} Gold, {} by its text", b.event, b.gained, b.golds));
            }
        }

        // Raze's trash: the choice's own, or the one the engine made with no card in hand.
        let razed = match (d.kind.asker, d.kind.step, c) {
            // A Raze played where it lies trashes nothing, though Procession may trash another card.
            (Asker::Card(id::RAZE), 0, Choice::Mode(0)) => Some(cost(trashed(Some(id::RAZE)))),
            (Asker::Card(id::RAZE), 1, Choice::Card(_)) => Some(cost(trashed(None))),
            _ => None,
        };
        // A trash the engine chose itself, with one card or none in hand.
        let auto = |step: u8| {
            autos.iter().any(|a| {
                let at = (a.decision.kind.asker, a.decision.kind.step);
                at == (Asker::Card(id::RAZE), step) && (step == 1 || a.choice == Choice::Mode(0))
            })
        };
        let from_hand = auto(1).then(|| cost(trashed(None)));
        let itself = auto(0).then(|| cost(trashed(Some(id::RAZE))));
        for coins in razed.into_iter().chain(from_hand).chain(itself) {
            if self.raze.replace(coins).is_some_and(|old| old > 0 && pile(before, player) > 0) {
                wrong = Some("a Raze looked at nothing for the card it trashed".to_string());
            }
        }
        if let Some(coins) = self.raze {
            // What can be looked at, as it was when the look came: the step's own Clean-up and the
            // next turn's draws come after it.
            let mut can = pile(before, player);
            let mut looked = None;
            // The Raze's own trash, when this step made it: a card trashed from play after it, and what a
            // Procession gains, come once the Raze is over.
            let mut own = razed.is_some() || auto(0) || auto(1);
            let gains = |a: &Auto| (a.decision.kind.asker, a.decision.kind.step) == (Asker::Card(id::PROCESSION), 2);
            let after: Vec<Choice> = autos.iter().filter(|a| gains(a)).map(|a| a.choice).collect();
            for (verb, n, cards) in log.iter().filter_map(by_player) {
                match verb {
                    Verb::Trash | Verb::TrashThis if own => own = false,
                    Verb::TrashThis => break,
                    Verb::Gain if cards.iter().any(|&c| after.contains(&Choice::Card(c))) => break,
                    Verb::Look => looked = Some(n),
                    Verb::Discard | Verb::DiscardTogether | Verb::Gain | Verb::GainFromTrash => can += n,
                    Verb::Draw => can = can.saturating_sub(n),
                    Verb::Cleanup => {}
                    _ => continue,
                }
                if matches!(verb, Verb::Look | Verb::Cleanup) {
                    break;
                }
            }
            let can = u16::from(coins).min(can);
            let running = |f: &Frame| f.card() == Some(id::RAZE);
            if let Some(n) = looked {
                self.raze = None;
                self.taking = Some(n);
                if n != can {
                    wrong = Some(format!("Raze looked at {n} cards, {can} by the cost of its trash"));
                }
            } else if !s.stack.as_slice().iter().any(running) {
                self.raze = None;
                if can > 0 {
                    wrong = Some(format!("Raze looked at no card, {can} by the cost of its trash"));
                }
            }
        }
        // The take, answered or forced: one card into the hand, then the others discarded at once.
        let took = std::iter::once((d, c))
            .chain(autos.iter().map(|a| (a.decision, a.choice)))
            .any(|(d, c)| matches!(c, Choice::Card(_)) && (d.kind.asker, d.kind.step) == (Asker::Card(id::RAZE), 3));
        if let Some(n) = took.then(|| self.taking.take()).flatten() {
            let acts: Vec<_> = log.iter().filter_map(by_player).collect();
            let from = acts.iter().rposition(|a| a.0 == Verb::Look).unwrap_or(0);
            let mut before_take = acts[from..].iter().take_while(|a| a.0 != Verb::Draw);
            let early = before_take.any(|a| matches!(a.0, Verb::Discard | Verb::DiscardTogether));
            // The log in order holds one entry for each card drawn.
            let mut after = acts[from..].iter().skip_while(|a| a.0 != Verb::Draw).peekable();
            let mut taken = 0;
            while let Some(a) = after.next_if(|a| a.0 == Verb::Draw) {
                taken += a.1;
            }
            let discarded =
                after.next().filter(|a| matches!(a.0, Verb::Discard | Verb::DiscardTogether)).map_or(0, |a| a.1);
            // With no other card to discard, a First Mate's draws up to six follow the take at once.
            let mate = n == 1 && taken > 1 && super::mate_left(before, s) && s.size(Loc::Hand(player)) <= 6;
            if early || (taken, discarded) != (1, n - 1) && !(mate && discarded == 0) {
                wrong = Some(format!("Raze took {taken} and discarded {discarded} of the {n} cards it looked at"));
            }
        }
        wrong
    }
}
