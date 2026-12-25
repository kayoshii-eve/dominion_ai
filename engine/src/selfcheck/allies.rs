//! The self-check's record of the Allies cards, from the rules and apart from the card files: what
//! a choice leaves the turn and the hand with, which cards a decision may offer, and what Hunter
//! takes, Sentinel trashes and Barbarian gives (`docs/rules/cards/allies.md`).

use super::{asks_above, cards_due, coins_due, mate_left, outer_windows, ran_on};
use crate::decision::{Asker, Choice, Decision, Legal};
use crate::ids::{id, info, CardId, Class, Cost, Player, Slot, Types};
use crate::state::State;
use crate::turn::When;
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
    /// The discard windows open under the Hunter's play.
    hunt_outer: usize,
    /// The card chosen from the hand whose instructions have not run: a window or the Way choice
    /// comes first.
    chosen: Option<CardId>,
    /// The player of a Courier whose offer has not been seen.
    courier: Option<Player>,
    offered: bool,
    /// The card Modify trashed, while its gain is chosen and not asked.
    gain_due: Option<CardId>,
    /// The card of three coins or more a Barbarian trashed, until its victim is asked or gains.
    owed: Option<(Player, CardId)>,
}

/// Reckless is on the pile of `card`, so one play follows its instructions twice.
fn reckless(s: &State, card: CardId) -> bool {
    let on = |&(k, i): &(Slot, u8)| s.id(k) == super::columns::heading(card) && s.landscape_id(i) == id::RECKLESS;
    s.landscapes.traits.as_slice().iter().any(on)
}

/// The kinds on top of a Supply pile that `fits`, in slot order.
pub(super) fn piles(s: &State, fits: impl Fn(Slot) -> bool) -> Vec<CardId> {
    let supply = |k: Slot| matches!(info(s.id(k)).class, Class::Kingdom | Class::BasicSupply | Class::SpecialSupply);
    let pile = |k: Slot| supply(k) && s.landscapes.mouse != Some(k);
    let had = |k: Slot| s.count(Loc::Supply, k) > 0 && s.zones.column(k).is_none_or(|c| c.last() == Some(&k));
    s.kinds.slots().filter(|&k| pile(k) && had(k) && fits(k)).map(|k| s.id(k)).collect()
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
                    // With no pile empty it trashes nothing: a card named here is an earlier one's.
                    _ if by == id::CARPENTER && super::empty_piles(s) == 0 => Cost::coins(4),
                    Some(card) => cost(card).plus(2),
                    None => return Some(format!("{} asks for a gain with nothing trashed", by.name())),
                };
                piles(s, |k| s.cost_of(k).le(cap))
            }
            (id::CARPENTER, 0) if super::empty_piles(s) == 0 => {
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
                return (self.named >= 2 && !offered.is_empty() && !reckless(s, id::SENTINEL))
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
            // The other mode of Modify asks for no gain.
            (Asker::Card(id::MODIFY), 1, Choice::Mode(0)) => self.trashed = None,
            (Asker::Card(id::MODIFY), 1, Choice::Mode(1)) => self.gain_due = self.trashed,
            (Asker::Card(id::SENTINEL), 0, Choice::Card(_)) => self.named += 1,
            (Asker::Card(id::SENTINEL), 0, Choice::Stop) => self.named = 0,
            // A window during a card's trash is step 1: only the turn's own decisions end the card.
            (Asker::Turn(_), 0, _) => (self.trashed, self.named) = (None, 0),
            _ => {}
        }
        match (d.kind.asker, d.kind.step) {
            (Asker::Card(id::COURIER), 0) => self.offered = true,
            (Asker::Card(id::MODIFY), 2) => self.gain_due = None,
            (Asker::Card(id::BARBARIAN), 2) => self.owed = None,
            _ => {}
        }
        if d.kind.asker != Asker::Card(id::SENTINEL) {
            self.named = 0;
        }
    }

    /// The first difference after the step that answered `d` with `c` from `before`. `cut`: the cards Frigates
    /// took out of each hand in it, once the Action had resolved.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        (d, c): (Decision, Choice),
        log: &[Entry],
        cut: [u16; Player::COUNT],
    ) -> Option<String> {
        // Paying off Debt or spending a Coffers is offered at a card's decision and answers nothing
        // of it, but the run loop may finish the card in the same step, once one choice is left.
        let answered = !c.is_token_move(d.kind);
        let p = d.subject;
        // A window of the trash (Market Square) is a turn's decision of step 1: the gain may wait.
        let step = |d: Option<Decision>| d.and_then(|d| matches!(d.kind.asker, Asker::Turn(_)).then_some(d.kind.step));
        let turn = |d: Option<Decision>| step(d) == Some(0);
        let same_turn = s.turn.number == before.turn.number;
        // The Town itself logs only its draw: another entry is another card's, which goes on in the
        // same step (a Vassal played again, whose coins would be counted here).
        let alone = log.iter().all(|e| matches!(e, Entry::Moved { verb: Verb::Draw | Verb::Shuffle, .. }));
        let judged = answered && alone && !ran_on(before, s, id::TOWN);
        if let (Asker::Card(id::TOWN), 0, Choice::Mode(mode), true) = (d.kind.asker, d.kind.step, c, judged) {
            let (a, b) = (&before.turn, &s.turn);
            let got = (
                i32::from(b.actions) - i32::from(a.actions),
                i32::from(b.buys) - i32::from(a.buys),
                i32::from(b.coins) - i32::from(a.coins),
            );
            let want = if mode == 0 { (2, 0, 0) } else { (0, 1, i32::from(coins_due(before, 2))) };
            if got != want {
                return Some(format!("Town gave {got:?} Actions, Buys and coins, not {want:?}"));
            }
        }
        if let (Asker::Card(id::INNKEEPER), 0, Choice::Mode(mode), true) = (d.kind.asker, d.kind.step, c, answered) {
            let (drawn, gone) = [(1, 0), (3, 3), (5, 6)][usize::from(mode)];
            let held = before.size(Loc::Hand(p)) + cards_left(before, p).min(cards_due(before, p, &[], drawn));
            self.hand = Some((p, id::INNKEEPER, held - held.min(gone)));
        }
        let from_hand = d.kind.asker == Asker::Turn(crate::turn::Phase::Action) && d.kind.step == 0;
        if let (true, Choice::Card(card)) = (from_hand, c) {
            self.chosen = Some(card);
        }
        // A play by a Way runs nothing of the card's own: it is not judged.
        if matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 2 && matches!(c, Choice::Card(_)) {
            (self.chosen, self.hunt, self.courier) = (None, None, None);
        }
        // Its instructions start in the step that chose it, or in the one that answers the Way
        // choice. A window that comes first leaves them unjudged: a reply to the Attack may block it.
        let own = if step(s.decision()) == Some(2) { None } else { self.chosen.take() };
        let own = own.filter(|&c| !reckless(s, c));
        if own == Some(id::MARQUIS) {
            let held = before.size(Loc::Hand(p)) - u16::from(from_hand);
            self.hand =
                Some((p, id::MARQUIS, (held + cards_due(before, p, &[], held).min(cards_left(before, p))).min(10)));
        }
        if let Some((q, card, want)) = self.hand {
            let busy = s.decision().is_some_and(|d| d.kind.asker == Asker::Card(card));
            if !busy {
                self.hand = None;
                let got = s.size(Loc::Hand(q)) + cut[q.index()];
                let drew_up = mate_left(before, s) && got > want && (got == 6 || got < 6 && cards_left(s, q) == 0);
                if got != want && !drew_up && !ran_on(before, s, card) {
                    return Some(format!("{} left {got} cards in hand, not {want}", card.name()));
                }
            }
        }
        let read = self.read(before, s, log);
        let missed = self.unasked(before, s, turn(s.decision()));
        read.or(missed).or_else(|| {
            // With nothing left to ask of it, a Barbarian that started in this step has attacked: a
            // card under three coins, or none (Q-0212), gave a Curse.
            let kept_off = super::shielded(before, before.turn.player.other());
            let settled = own == Some(id::BARBARIAN) && turn(s.decision()) && same_turn && !kept_off;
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

    /// At a turn's decision the cards are done: a Courier with an Action or Treasure to play has
    /// offered it, Modify has asked for the gain chosen, and Barbarian's victim has had the
    /// cheaper card.
    fn unasked(&mut self, before: &State, s: &State, done: bool) -> Option<String> {
        let ended = s.turn.number != before.turn.number;
        if !done && !ended {
            return None;
        }
        let courier = self.courier.take();
        let offered = std::mem::take(&mut self.offered);
        let (gain, owed) = (self.gain_due.take(), self.owed.take());
        // The hands and costs of a turn that ended are gone: nothing is judged.
        if ended {
            return None;
        }
        let cost = |c: CardId| before.slot_of(c).map_or(Cost::default(), |k| before.cost_of(k));
        let types = |c: CardId| before.slot_of(c).map_or(Types::default(), |k| before.types_of(k));
        if let (Some(p), false) = (courier, offered) {
            let played = Types::ACTION.with(Types::TREASURE);
            let there = |k: Slot| s.count(Loc::Discard(p), k) > 0 && s.types_of(k).has(played);
            if s.kinds.slots().any(there) {
                return Some("Courier offers nothing with a card to play".to_string());
            }
        }
        if let Some(card) = gain {
            if !piles(s, |k| s.cost_of(k).le(cost(card).plus(2))).is_empty() {
                return Some(format!("Modify gains nothing for {}", card.name()));
            }
        }
        let (_, card) = owed?;
        let cheaper = piles(s, |k| s.cost_of(k).lt(cost(card)) && s.types_of(k).has(types(card)));
        (!cheaper.is_empty()).then(|| format!("Barbarian gives nothing for {}", card.name()))
    }

    /// The acts of the step: the card Barbarian trashes, and what Hunter reveals, takes and
    /// discards.
    fn read(&mut self, before: &State, s: &State, log: &[Entry]) -> Option<String> {
        // The next play ends Hunter's: what is discarded after it is not Hunter's.
        let mut over = false;
        for e in log {
            match e {
                Entry::Played { player, card, .. } => {
                    over = true;
                    // A second Sentinel's picks may follow the first's with no other decision.
                    self.named = 0;
                    self.attacked = *card == id::BARBARIAN;
                    if self.attacked {
                        self.trashed = None;
                    }
                    if *card == id::HUNTER {
                        self.hunt = Some((*player, Vec::new(), Vec::new(), Vec::new()));
                        self.hunt_outer = outer_windows(before, s, When::Discard);
                        over = false;
                    }
                    if *card == id::COURIER {
                        self.courier = Some(*player);
                    }
                }
                Entry::Moved { player, verb: Verb::TrashFromDeck, cards, .. } if self.attacked => {
                    self.trashed = cards.first().copied();
                    let coins = |c: CardId| before.slot_of(c).map_or(0, |k| before.cost_of(k).coins);
                    self.owed = self.trashed.filter(|&c| coins(c) >= 3).map(|c| (*player, c));
                }
                Entry::Moved { player, verb: Verb::Gain, .. } if self.owed.is_some_and(|o| o.0 == *player) => {
                    self.owed = None;
                }
                Entry::Moved { player, verb, cards, .. } => {
                    let Some((p, revealed, taken, gone)) = &mut self.hunt else { continue };
                    if player != p || over {
                        continue;
                    }
                    match verb {
                        Verb::RevealInPlace => revealed.extend(cards),
                        Verb::TopToHand => taken.extend(cards),
                        // Hunter discards before it takes: once every revealed card is accounted
                        // for, a discard is another card's (a Reckless Courier's second time).
                        Verb::Discard | Verb::DiscardFromDeck if taken.len() + gone.len() < revealed.len() => {
                            gone.extend(cards)
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        // While a window or the Way choice comes first, nothing is revealed yet.
        let waits = self.hunt.as_ref().is_some_and(|h| h.1.is_empty())
            && s.decision().is_some_and(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step > 0);
        let asks = s.decision().is_some_and(|d| d.kind.asker == Asker::Card(id::HUNTER));
        // A card it discarded asks before it takes the others.
        if waits || asks || asks_above(s, When::Discard, self.hunt_outer) {
            return None;
        }
        let (p, revealed, taken, gone) = self.hunt.take()?;
        // A Reckless one reveals twice with one entry of the log.
        if reckless(s, id::HUNTER) {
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
        assert_eq!(record.differs(&before, &g.s, (d, c), &log, [0; 2]), None);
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

    /// Steps `c` as the self-check does, and gives what the record finds in the step.
    fn judged(g: &mut Game, record: &mut AlliesRecord, c: Choice) -> Option<String> {
        let d = g.s.decision().expect("a decision");
        let offered = record.offers(&g.s, d, &g.s.legal());
        let before = g.s;
        // Only a measuring run keeps the decisions the engine answers itself.
        let mut steps = Steps::measuring();
        let mut watched = Watched { inner: g.rng, journal: Journal::default() };
        g.s.step_with(c, &mut watched, &mut steps).expect("a legal choice");
        g.rng = watched.inner;
        if c != Choice::PAY_DEBT {
            record.see(d, c);
        }
        for a in steps.take_auto() {
            record.see(a.decision, a.choice);
        }
        let log = watched.journal.in_order_seen_by(d.subject);
        offered.or_else(|| record.differs(&before, &g.s, (d, c), &log, [0; 2]))
    }

    /// Steps each choice and then the next turn's first: the record finds nothing.
    fn clean(g: &mut Game, script: &[Choice]) {
        let mut record = AlliesRecord::of(&g.s).expect("a kingdom with an Allies card");
        for &c in script {
            assert_eq!(judged(g, &mut record, c), None, "{c:?}");
        }
        while g.asks().is_some_and(|(_, a, _)| matches!(a, Asker::Card(_))) {
            let first = g.legal()[0];
            assert_eq!(judged(g, &mut record, first), None, "{first:?}");
        }
        assert_eq!(judged(g, &mut record, Choice::Stop), None, "the step after");
        assert!(record.hunt.is_none(), "Hunter's cards were judged");
    }

    /// Debt paid off at Hunter's decision leaves one card to take: the same step finishes it.
    #[test]
    fn debt_paid_in_the_step_that_ends_the_card() {
        let mut g = ready(&["Hunter"], &[id::HUNTER, id::ESTATE], &[id::COPPER, id::CURSE, id::CURSE], &[]);
        g.set_debt(P0, 1);
        g.s.turn.coins = 1;
        g.set_actions(2);
        let mut record = AlliesRecord::of(&g.s).expect("a kingdom with Hunter");
        assert_eq!(judged(&mut g, &mut record, card(id::HUNTER)), None);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::HUNTER)));
        assert_eq!(judged(&mut g, &mut record, Choice::PAY_DEBT), None);
        assert!(record.hunt.is_none(), "Hunter's cards were judged in this step");
    }

    /// A Vassal under Throne Room plays Town, and its second play's coins come in the step of
    /// Town's choice.
    #[test]
    fn town_followed_by_a_vassal_played_again() {
        let piles = ["Town", "Vassal", "Throne Room"];
        let mut g = ready(&piles, &[id::THRONE_ROOM, id::VASSAL], &[id::TOWN, id::COPPER, id::CURSE], &[]);
        let script = [card(id::THRONE_ROOM), card(id::VASSAL), card(id::TOWN), Choice::Mode(0)];
        clean(&mut g, &script);
    }

    /// The first Modify draws nothing and the second has no card to trash: its gain mode asks for
    /// none.
    #[test]
    fn modify_s_other_mode_keeps_no_trashed_card() {
        let mut g = ready(&["Modify", "Throne Room"], &[id::THRONE_ROOM, id::MODIFY, id::ESTATE], &[], &[]);
        let script = [card(id::THRONE_ROOM), card(id::MODIFY), Choice::Mode(0), Choice::Mode(1)];
        clean(&mut g, &script);
    }

    /// Courier under Throne Room plays Barbarian, which trashes a Gold, and then Carpenter, which
    /// with no pile empty gains a card of four or less.
    #[test]
    fn carpenter_after_another_card_s_trash() {
        let piles = ["Courier", "Barbarian", "Carpenter", "Throne Room"];
        let mut g =
            ready(&piles, &[id::THRONE_ROOM, id::COURIER], &[id::COPPER, id::COPPER], &[id::BARBARIAN, id::CARPENTER]);
        g.arrange(P1, &[], &[id::GOLD], &[], &[]);
        let script =
            [card(id::THRONE_ROOM), card(id::COURIER), card(id::BARBARIAN), card(id::SILVER), card(id::CARPENTER)];
        clean(&mut g, &script);
    }

    /// The second play of a Vassal discards a card in the step in which the Hunter that its first
    /// play turned up ends.
    #[test]
    fn hunter_followed_by_another_play() {
        let piles = ["Hunter", "Vassal", "Throne Room"];
        let top = [id::HUNTER, id::CURSE, id::CURSE, id::CURSE, id::ESTATE, id::CURSE];
        let mut g = ready(&piles, &[id::THRONE_ROOM, id::VASSAL], &top, &[]);
        clean(&mut g, &[card(id::THRONE_ROOM), card(id::VASSAL), card(id::HUNTER)]);
    }

    /// In a game with a Way, a play that takes it is not judged and a play that does not is.
    #[test]
    fn in_a_game_with_a_way_each_play_is_judged_by_its_choice() {
        for c in [id::HUNTER, id::MARQUIS, id::BARBARIAN] {
            for way in [Choice::Stop, Choice::Card(id::WAY_OF_THE_MOUSE)] {
                let mut g = Game::mouse(&[c.name(), "Village"], "Sentinel", Rules::default(), 17);
                g.arrange(P0, &[c, id::COPPER], &DECK, &[], &[]);
                g.action_phase();
                let mut record = AlliesRecord::of(&g.s).expect("a kingdom with an Allies card");
                assert_eq!(judged(&mut g, &mut record, card(c)), None);
                assert_eq!(judged(&mut g, &mut record, way), None, "{}", c.name());
                for _ in 0..20 {
                    if matches!(g.asks(), Some((_, Asker::Turn(_), 0))) {
                        break;
                    }
                    let first = g.legal()[0];
                    assert_eq!(judged(&mut g, &mut record, first), None, "{}", c.name());
                }
                assert!(record.hunt.is_none() && record.chosen.is_none(), "{}", c.name());
            }
        }
    }

    /// A Moat answers the Attack before Barbarian's instructions: a later step is not judged for
    /// a Curse.
    #[test]
    fn a_blocked_barbarian_owes_no_curse() {
        let mut g = ready(&["Barbarian", "Moat"], &[id::BARBARIAN], &[], &[]);
        g.arrange(P1, &[id::MOAT], &[id::COPPER], &[], &[]);
        clean(&mut g, &[card(id::BARBARIAN), card(id::MOAT)]);
    }

    /// A Reckless Courier plays Hunter and, in the same step, discards a card for its second time
    /// with no new play in the log.
    #[test]
    fn a_discard_after_hunter_s_own_is_another_card_s() {
        let mut g = Game::traits(&["Courier", "Hunter"], &["Reckless"], &[("Reckless", "Courier")]);
        let top = [id::COPPER, id::CURSE, id::CURSE, id::CURSE, id::ESTATE, id::ESTATE];
        g.arrange(P0, &[id::COURIER], &top, &[], &[id::HUNTER]);
        g.action_phase();
        clean(&mut g, &[card(id::COURIER), card(id::HUNTER)]);
    }

    /// What is owed at a turn's decision and was never asked is a difference.
    #[test]
    fn a_decision_not_asked_is_noticed() {
        let g = ready(&["Courier", "Modify", "Barbarian"], &[], &[], &[id::COPPER]);
        let owing = [
            AlliesRecord { courier: Some(P0), ..AlliesRecord::default() },
            AlliesRecord { gain_due: Some(id::ESTATE), ..AlliesRecord::default() },
            AlliesRecord { owed: Some((P1, id::GOLD)), ..AlliesRecord::default() },
        ];
        for mut record in owing {
            assert_eq!(record.clone().unasked(&g.s, &g.s, false), None);
            assert!(record.unasked(&g.s, &g.s, true).is_some());
        }
    }
}
