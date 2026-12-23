//! The self-check's record of the Allies cards, from the rules and apart from the card files: what
//! a choice leaves the turn and the hand with, which cards a decision may offer, and what Hunter
//! takes, Sentinel trashes and Barbarian gives (`docs/rules/cards/allies.md`).

use crate::decision::{Asker, Choice, Decision, Legal};
use crate::ids::{id, info, CardId, Class, Cost, Player, Slot, Types};
use crate::state::State;
use crate::view::{Entry, Verb};
use crate::zones::Loc;

/// The cards the record judges.
const CARDS: [CardId; 9] = [
    id::TOWN,
    id::INNKEEPER,
    id::MARQUIS,
    id::HUNTER,
    id::SENTINEL,
    id::MODIFY,
    id::CARPENTER,
    id::COURIER,
    id::BARBARIAN,
];

/// The types Hunter takes a card of each.
const HUNTED: [Types; 3] = [Types::ACTION, Types::TREASURE, Types::VICTORY];

#[derive(Clone, Debug, Default)]
pub(super) struct AlliesRecord {
    /// The card Modify or Carpenter trashed, until its gain is chosen or the turn moves on.
    trashed: Option<CardId>,
    /// Whether the latest card played is a Barbarian, whose attack may wait on a reply.
    attacked: bool,
    /// The cards Sentinel's pick in progress has named.
    named: u8,
    /// The hand the player of an Innkeeper or a Marquis must have once it is done.
    hand: Option<(Player, CardId, u16)>,
    /// What Hunter revealed, took and discarded, while its cards are on the way.
    hunt: Option<(Player, Vec<CardId>, Vec<CardId>, Vec<CardId>)>,
}

/// No Way and no Reckless pile: a play follows its card's instructions once.
fn plain(s: &State) -> bool {
    !s.has_way() && s.landscapes.traits.as_slice().iter().all(|&(_, i)| s.landscape_id(i) != id::RECKLESS)
}

/// The kinds on top of a Supply pile that `fits`, in slot order.
fn piles(s: &State, fits: impl Fn(Slot) -> bool) -> Vec<CardId> {
    let pile =
        |k: Slot| matches!(info(s.id(k)).class, Class::Kingdom | Class::BasicSupply) && s.landscapes.mouse != Some(k);
    s.kinds.slots().filter(|&k| pile(k) && s.count(Loc::Supply, k) > 0 && fits(k)).map(|k| s.id(k)).collect()
}

fn empty_piles(s: &State) -> usize {
    let pile =
        |k: Slot| matches!(info(s.id(k)).class, Class::Kingdom | Class::BasicSupply) && s.landscapes.mouse != Some(k);
    s.kinds.slots().filter(|&k| pile(k) && s.count(Loc::Supply, k) == 0).count()
}

fn cards_left(s: &State, p: Player) -> u16 {
    s.size(Loc::Deck(p)) + s.size(Loc::Discard(p))
}

/// Whether the cards `taken` each take a type of their own from `open` on, leaving no type that a
/// card of `gone` could have taken.
fn hunted(s: &State, taken: &[CardId], gone: &[CardId], open: usize) -> bool {
    let has = |c: CardId, t: Types| s.slot_of(c).is_some_and(|k| s.types_of(k).has(t));
    let Some(&t) = HUNTED.get(open) else { return taken.is_empty() };
    let skip = !gone.iter().chain(taken).any(|&c| has(c, t)) && hunted(s, taken, gone, open + 1);
    skip || (0..taken.len()).filter(|&i| has(taken[i], t)).any(|i| {
        let mut rest = taken.to_vec();
        rest.remove(i);
        hunted(s, &rest, gone, open + 1)
    })
}

impl AlliesRecord {
    /// The record of a game with one of the cards; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<AlliesRecord> {
        CARDS.iter().any(|&c| s.slot_of(c).is_some()).then(AlliesRecord::default)
    }

    /// The first difference between what decision `d` of `s` offers and what the rules say.
    pub(super) fn offers(&self, s: &State, d: Decision, legal: &Legal) -> Option<String> {
        let Asker::Card(by) = d.kind.asker else { return None };
        let p = d.subject;
        let offered: Vec<CardId> = legal
            .as_slice()
            .iter()
            .filter_map(|&c| match c {
                Choice::Card(card) => Some(card),
                _ => None,
            })
            .collect();
        let cost = |c: CardId| s.slot_of(c).map_or(Cost::default(), |k| s.cost_of(k));
        let types = |c: CardId| s.slot_of(c).map_or(Types::default(), |k| s.types_of(k));
        let want = match (by, d.kind.step) {
            (id::MODIFY, 2) | (id::CARPENTER, 1) => {
                let cap = match self.trashed {
                    Some(card) => cost(card).plus(2),
                    None if by == id::CARPENTER && empty_piles(s) == 0 => Cost::coins(4),
                    None => return Some(format!("{} asks for a gain with nothing trashed", by.name())),
                };
                piles(s, |k| s.cost_of(k).le(cap))
            }
            (id::CARPENTER, 0) if empty_piles(s) == 0 => {
                return Some("Carpenter trashes with no pile empty".to_string())
            }
            (id::BARBARIAN, 2) => {
                let Some(card) = self.trashed else { return Some("Barbarian gives a card for none".to_string()) };
                if cost(card).coins < 3 {
                    return Some(format!("Barbarian gives a card for {}, which costs under three", card.name()));
                }
                piles(s, |k| s.cost_of(k).lt(cost(card)) && s.types_of(k).has(types(card)))
            }
            (id::COURIER, 0) => s
                .kinds
                .slots()
                .filter(|&k| s.count(Loc::Discard(p), k) > 0)
                .filter(|&k| s.types_of(k).has(Types::ACTION.with(Types::TREASURE)))
                .map(|k| s.id(k))
                .collect(),
            (id::SENTINEL, 0) => {
                let looked = u16::from(s.looked(p));
                let there = cards_left(s, p).min(5);
                if looked != there {
                    return Some(format!("Sentinel looks at {looked} cards, {there} are there"));
                }
                return (self.named >= 2 && !offered.is_empty() && plain(s))
                    .then(|| "Sentinel offers a third card to trash".to_string());
            }
            _ => return None,
        };
        (offered != want).then(|| {
            let names = |cards: &[CardId]| cards.iter().map(|c| c.name()).collect::<Vec<_>>();
            format!("{} offers {:?}, the rules {:?}", by.name(), names(&offered), names(&want))
        })
    }

    /// A choice, made by the player or by the run loop.
    pub(super) fn see(&mut self, d: Decision, c: Choice) {
        match (d.kind.asker, d.kind.step, c) {
            (Asker::Card(id::MODIFY | id::CARPENTER), 0, Choice::Card(card)) => self.trashed = Some(card),
            (Asker::Card(id::MODIFY), 2, _) | (Asker::Card(id::CARPENTER), 1, _) => self.trashed = None,
            (Asker::Card(id::SENTINEL), 0, Choice::Card(_)) => self.named += 1,
            (Asker::Card(id::SENTINEL), 0, Choice::Stop) => self.named = 0,
            // A window during a card's trash is step 1: only the turn's own decisions end the card.
            (Asker::Turn(_), 0, _) => (self.trashed, self.named) = (None, 0),
            _ => {}
        }
        if d.kind.asker != Asker::Card(id::SENTINEL) {
            self.named = 0;
        }
    }

    /// The first difference after the step that answered `d` with `c` from `before`. `plain`: no
    /// Way and no Reckless pile, so a play follows its card's instructions once.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        log: &[Entry],
    ) -> Option<String> {
        // Paying off Debt is offered at a card's decision and answers nothing of it.
        if c == Choice::PAY_DEBT {
            return None;
        }
        let p = d.subject;
        let plain = plain(s);
        // A window of the trash (Market Square) is a turn's decision of step 1: the gain may wait.
        let turn = |d: Option<Decision>| matches!(d.map(|d| (d.kind.asker, d.kind.step)), Some((Asker::Turn(_), 0)));
        let same_turn = s.turn.number == before.turn.number;
        if let (Asker::Card(id::TOWN), 0, Choice::Mode(mode), true) = (d.kind.asker, d.kind.step, c, same_turn) {
            let (a, b) = (&before.turn, &s.turn);
            let got = (
                i32::from(b.actions) - i32::from(a.actions),
                i32::from(b.buys) - i32::from(a.buys),
                i32::from(b.coins) - i32::from(a.coins),
            );
            let want = if mode == 0 { (2, 0, 0) } else { (0, 1, 2) };
            if got != want {
                return Some(format!("Town gave {got:?} Actions, Buys and coins, not {want:?}"));
            }
        }
        if let (Asker::Card(id::INNKEEPER), 0, Choice::Mode(mode)) = (d.kind.asker, d.kind.step, c) {
            let (drawn, gone) = [(1, 0), (3, 3), (5, 6)][usize::from(mode)];
            let held = before.size(Loc::Hand(p)) + cards_left(before, p).min(drawn);
            self.hand = Some((p, id::INNKEEPER, held - held.min(gone)));
        }
        let from_hand = d.kind.asker == Asker::Turn(crate::turn::Phase::Action);
        if from_hand && c == Choice::Card(id::MARQUIS) && plain {
            let held = before.size(Loc::Hand(p)) - 1;
            self.hand = Some((p, id::MARQUIS, (held + held.min(cards_left(before, p))).min(10)));
        }
        if let Some((q, card, want)) = self.hand {
            let busy = s.decision().is_some_and(|d| d.kind.asker == Asker::Card(card));
            if !busy {
                self.hand = None;
                let got = s.size(Loc::Hand(q));
                if got != want && s.turn.number == before.turn.number {
                    return Some(format!("{} left {got} cards in hand, not {want}", card.name()));
                }
            }
        }
        self.read(before, s, log, plain).or_else(|| {
            // With nothing left to ask of it, a Barbarian played by this step has attacked: a card
            // under three coins, or none (Q-0212), gave a Curse.
            let settled = c == Choice::Card(id::BARBARIAN) && from_hand && plain && turn(s.decision());
            let curse = before.slot_of(id::CURSE).filter(|&k| before.count(Loc::Supply, k) > 0);
            if !settled || curse.is_none() {
                return None;
            }
            let cost = self.trashed.and_then(|c| before.slot_of(c)).map_or(0, |k| before.cost_of(k).coins);
            let given = log
                .iter()
                .any(|e| matches!(e, Entry::Moved { verb: Verb::Gain, cards, .. } if cards.contains(&id::CURSE)));
            let name = self.trashed.map_or("no card", |c| c.name());
            (given != (cost < 3)).then(|| format!("Barbarian trashed {name}, Curse given: {given}"))
        })
    }

    /// The acts of the step: the card Barbarian trashes, and what Hunter reveals, takes and
    /// discards.
    fn read(&mut self, before: &State, s: &State, log: &[Entry], plain: bool) -> Option<String> {
        for e in log {
            match e {
                Entry::Played { player, card, .. } => {
                    // A second Sentinel's picks may follow the first's with no other decision.
                    self.named = 0;
                    self.attacked = *card == id::BARBARIAN;
                    if self.attacked {
                        self.trashed = None;
                    }
                    if *card == id::HUNTER {
                        self.hunt = Some((*player, Vec::new(), Vec::new(), Vec::new()));
                    }
                }
                Entry::Moved { verb: Verb::TrashFromDeck, cards, .. } if self.attacked => {
                    self.trashed = cards.first().copied();
                }
                Entry::Moved { player, verb, cards, .. } => {
                    let Some((p, revealed, taken, gone)) = &mut self.hunt else { continue };
                    if player != p {
                        continue;
                    }
                    match verb {
                        Verb::RevealInPlace => revealed.extend(cards),
                        Verb::TopToHand => taken.extend(cards),
                        Verb::Discard | Verb::DiscardFromDeck => gone.extend(cards),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        let asked = s.decision().is_some_and(|d| d.kind.asker == Asker::Card(id::HUNTER));
        if asked {
            return None;
        }
        let (p, revealed, taken, gone) = self.hunt.take()?;
        // A Way's play reveals nothing, and a Reckless one reveals twice with one entry of the log.
        if !plain {
            return None;
        }
        // Fewer than three only when the deck and the discard pile held no more.
        let short = revealed.len() < 3 && usize::from(cards_left(s, p)) != gone.len();
        if before.turn.number == s.turn.number && short {
            return Some(format!("Hunter revealed {} cards with more there", revealed.len()));
        }
        (revealed.len() > 3 || taken.len() + gone.len() != revealed.len() || !hunted(before, &taken, &gone, 0))
            .then(|| format!("Hunter revealed {revealed:?}, took {taken:?}, discarded {gone:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::{AlliesRecord, CARDS};
    use crate::frame::Steps;
    use crate::ids::{id, info, CardId};
    use crate::selfcheck::kit::*;
    use crate::view::{Journal, Watched};

    /// The pile of `c`, the hosts' piles and Village.
    fn piles(c: CardId, host: &'static str) -> Vec<&'static str> {
        vec![c.name(), host, "Village"]
    }

    const DECK: [CardId; 6] = [id::COPPER, id::ESTATE, id::SILVER, id::VILLAGE, id::COPPER, id::ESTATE];

    /// Answers the cards' decisions with the first legal choice until none is left.
    fn resolve(g: &mut Game) {
        for _ in 0..200 {
            match g.asks() {
                Some((_, Asker::Card(_), _)) => g.step(g.legal()[0]),
                _ => return,
            }
        }
        panic!("a card never stops asking");
    }

    fn plays(g: &Game, c: CardId) -> u8 {
        g.s.played_this_turn(g.slot(c))
    }

    fn ready(piles: &[&str], hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    #[test]
    fn under_throne_room_and_overlord() {
        for c in CARDS {
            let mut g = ready(&piles(c, "Throne Room"), &[id::THRONE_ROOM, c, id::COPPER, id::ESTATE], &DECK, &[]);
            g.play(id::THRONE_ROOM);
            g.step(card(c));
            resolve(&mut g);
            assert_eq!(plays(&g, c), 2, "{}", c.name());
            if info(c).cost.is_some_and(|x| x.coins <= 5) {
                let mut g = ready(&piles(c, "Overlord"), &[id::OVERLORD, id::COPPER, id::ESTATE], &DECK, &[]);
                g.play(id::OVERLORD);
                g.step(card(c));
                resolve(&mut g);
                assert_eq!(g.count(Loc::InPlay(P0), id::OVERLORD), 1, "{}", c.name());
            }
        }
    }

    #[test]
    fn replayed_by_a_royal_carriage() {
        for c in CARDS {
            let mut g = Game::new(&piles(c, "Royal Carriage"));
            g.to_mat(P0, id::ROYAL_CARRIAGE);
            g.arrange(P0, &[c, id::COPPER, id::ESTATE], &DECK, &[id::COPPER; 6], &[]);
            g.action_phase();
            g.play(c);
            resolve(&mut g);
            g.step(card(id::ROYAL_CARRIAGE));
            resolve(&mut g);
            assert_eq!(plays(&g, c), 2, "{}", c.name());
        }
    }

    /// Band of Misfits and an inherited Estate play the cards that cost four or less; Way of the
    /// Mouse the one that costs two or three.
    #[test]
    fn as_the_cheaper_cards() {
        let cheap: Vec<CardId> = CARDS.into_iter().filter(|&c| info(c).cost.is_some_and(|x| x.coins <= 4)).collect();
        assert_eq!(cheap, [id::TOWN, id::INNKEEPER, id::SENTINEL, id::CARPENTER, id::COURIER]);
        let piles = ["Town", "Innkeeper", "Sentinel", "Carpenter", "Courier", "Band of Misfits", "Village"];
        for c in cheap {
            let mut g = ready(&piles, &[id::BAND_OF_MISFITS, id::COPPER], &DECK, &[]);
            g.play(id::BAND_OF_MISFITS);
            g.step(card(c));
            resolve(&mut g);
            assert_eq!(g.count(Loc::InPlay(P0), id::BAND_OF_MISFITS), 1, "{}", c.name());

            let mut g = Game::traits(&piles, &["Inheritance"], &[]);
            let k = g.slot(c);
            g.run_steps(&[crate::turn::Step::Inherit { player: P0, card: Some(k) }]);
            g.arrange(P0, &[id::ESTATE, id::COPPER], &DECK, &[], &[]);
            g.action_phase();
            g.play(id::ESTATE);
            resolve(&mut g);
            assert_eq!(g.count(Loc::InPlay(P0), id::ESTATE), 1, "{}", c.name());
        }
        let mut g = Game::mouse(&["Village", "Smithy"], "Sentinel", Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE, id::COPPER], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(Choice::Card(id::WAY_OF_THE_MOUSE));
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::SENTINEL)));
        resolve(&mut g);
        assert_eq!(g.count(Loc::InPlay(P0), id::VILLAGE), 1);
    }

    #[test]
    fn in_a_possessed_turn() {
        for c in CARDS {
            let mut g = Game::new(&piles(c, "Possession"));
            g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
            g.arrange(P1, &[c, id::COPPER, id::ESTATE], &DECK, &[], &[]);
            g.action_phase();
            g.play(id::POSSESSION);
            g.next_turn();
            g.play(c);
            resolve(&mut g);
            assert_eq!(g.count(Loc::InPlay(P1), c), 1, "{}", c.name());
        }
    }

    /// Point 5 of the unit's rules: a step that plays Hunter, takes its one card without a
    /// decision and runs on into the next turn (1 Debt, no coins, Highway in play) is judged
    /// from the state before it.
    #[test]
    fn a_step_that_ends_the_turn_is_judged_from_before_it() {
        let top = [id::CURSE, id::ESTATE, id::CURSE, id::CURSE];
        let mut g = ready(&["Hunter", "Highway"], &[id::HIGHWAY, id::HUNTER], &top, &[]);
        g.play(id::HIGHWAY);
        g.set_debt(P0, 1);
        let mut record = AlliesRecord::of(&g.s).expect("a kingdom with Hunter");
        let d = g.s.decision().expect("the Action decision");
        let c = Choice::Card(id::HUNTER);
        let before = g.s;
        let mut steps = Steps::new();
        let mut watched = Watched { inner: g.rng, journal: Journal::default() };
        g.s.step_with(c, &mut watched, &mut steps).expect("Hunter is in hand");
        assert!(g.s.turn.number > before.turn.number, "the turn ended inside the step");
        record.see(d, c);
        for a in steps.take_auto() {
            record.see(a.decision, a.choice);
        }
        let log = watched.journal.in_order_seen_by(P0);
        assert_eq!(record.differs(&before, &g.s, d, c, &log), None);
        assert!(record.hunt.is_none(), "Hunter's cards were judged in this step");
    }

    /// With the deck empty the draws and looks take the shuffled discard pile; with nothing left
    /// anywhere and the small piles gone the card still finishes.
    #[test]
    fn with_a_reshuffle_and_with_nothing_left() {
        for c in CARDS {
            let piles = piles(c, "Smithy");
            let mut g = ready(&piles, &[c, id::COPPER, id::ESTATE], &[], &DECK);
            g.play(c);
            resolve(&mut g);
            assert_eq!(plays(&g, c), 1, "{}", c.name());

            let mut g = ready(&piles, &[c], &[], &[]);
            g.arrange(P1, &[], &[], &[], &[]);
            g.drain(id::CURSE, 10);
            g.drain(id::VILLAGE, 10);
            g.play(c);
            resolve(&mut g);
            assert_eq!(plays(&g, c), 1, "{}", c.name());
        }
    }
}
