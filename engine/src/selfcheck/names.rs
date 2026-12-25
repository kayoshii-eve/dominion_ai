//! The self-check's record of the cards that compare names, and of the draw Soothsayer owes:
//! what a decision offers, worked out apart from the card, and what the public log shows a play
//! did.

use crate::decision::{Asker, Choice, Decision, Legal};
use crate::ids::{id, info, CardId, Cost, Player, Types};
use crate::state::State;
use crate::turn::{Phase, When};
use crate::view::{Entry, Verb};
use crate::zones::Loc;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct NameRecord {
    /// The cost of the card Remake trashed last.
    trashed: Cost,
    /// The latest card played this turn and its player.
    latest: Option<(Player, CardId)>,
    turn: u16,
    /// First Mate played its last card in this step, and drew.
    drew_up: bool,
    /// The cards each player is still to draw for Curses whose windows ask, and the gain windows
    /// open under the Soothsayer.
    to_draw: Option<(usize, [i32; Player::COUNT])>,
}

impl NameRecord {
    /// Whether the record of a game of `s` reads moves as well as plays.
    pub(super) fn reads_moves(s: &State) -> bool {
        let read = [id::MENAGERIE, id::CARNIVAL, id::HUNTING_PARTY, id::SOOTHSAYER];
        read.iter().any(|&c| s.slot_of(c).is_some())
    }

    /// What was asked, and the types and cost the card its choice names had then.
    pub(super) fn see(&mut self, d: Decision, named: Option<(Types, Cost)>) {
        // What a purchase gains is no play's: in a possessed turn a Curse bought goes to the
        // possessor, the other player. A Buy phase with nothing to buy can pass in the step that ends
        // the window of a Soothsayer's Curse, whose draw the log has still to show.
        if (d.kind.asker, d.kind.step) == (Asker::Turn(Phase::Buy), 0) && named.is_some() {
            self.latest = None;
        }
        if let (Asker::Card(id::REMAKE), 0, Some((_, cost))) = (d.kind.asker, d.kind.step, named) {
            self.trashed = cost;
        }
        self.drew_up |= d.kind.asker == Asker::Card(id::FIRST_MATE) && named.is_none();
    }

    /// The first difference between what `d` offers and what its card should.
    pub(super) fn offered(&self, s: &State, d: Decision, legal: &Legal) -> Option<String> {
        let Asker::Card(by) = d.kind.asker else { return None };
        let supply = || s.kinds.slots().filter(|&k| s.in_supply(k) && s.count(Loc::Supply, k) > 0);
        let in_play = |k| s.count(Loc::InPlay(d.subject), k) > 0;
        let want: Vec<CardId> = match (by, d.kind.step) {
            (id::HORN_OF_PLENTY, 0) => {
                let names = s.kinds.slots().filter(|&k| in_play(k)).count() as u8;
                supply().filter(|&k| s.cost_of(k).le(Cost::coins(names))).map(|k| s.id(k)).collect()
            }
            (id::REMAKE, 1) => {
                let cost = Cost { coins: self.trashed.coins + 1, ..self.trashed };
                supply().filter(|&k| s.cost_of(k) == cost).map(|k| s.id(k)).collect()
            }
            (id::SHOP, 0) => {
                let held = s.kinds.slots().filter(|&k| s.count(Loc::Hand(d.subject), k) > 0);
                held.filter(|&k| s.types_of(k).has(Types::ACTION) && !in_play(k)).map(|k| s.id(k)).collect()
            }
            _ => return None,
        };
        let cards = |&c: &Choice| if let Choice::Card(c) = c { Some(c) } else { None };
        let got: Vec<CardId> = legal.as_slice().iter().filter_map(cards).collect();
        (got != want).then(|| format!("{} offers {got:?}, the names and costs say {want:?}", by.name()))
    }

    /// The first difference between what the log of the step to `s` shows and what the plays in
    /// it should have done, save the one at `other` (`replaced`). A kingdom with a Way is not read: the
    /// Way's choice stands between a play and its instructions. `causes`: the cause of each entry of the
    /// log (`Beside::rest_causes`). `asks`: for each question of a Shop in the step, how many of the
    /// step's plays came before it.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        (log, other): (&[Entry], Option<usize>),
        causes: &[Option<CardId>],
        asks: &[u16],
    ) -> Option<String> {
        let drew_up = std::mem::take(&mut self.drew_up);
        if s.has_way() {
            return None;
        }
        // The Curses each player gained, from which entry on, and the cards they drew after.
        let (mut curses, mut drew) = ([0u16; Player::COUNT], [0u16; Player::COUNT]);
        let mut first = [log.len(); Player::COUNT];
        let mut counted = false;
        for (i, e) in log.iter().enumerate() {
            match e {
                Entry::Played { .. } if other == Some(i) => self.latest = None,
                Entry::Played { player, card, .. } => {
                    self.latest = Some((*player, *card));
                    let wrong = match *card {
                        id::MENAGERIE if !counted => {
                            counted = true;
                            let six = drew_up && s.size(Loc::Hand(*player)) <= 6;
                            menagerie(before, d, *player, log, i, (asks, six))
                        }
                        id::CARNIVAL => carnival(*player, &log[i + 1..]),
                        id::HUNTING_PARTY => hunting_party(*player, &log[i + 1..]),
                        _ => None,
                    };
                    if wrong.is_some() {
                        return wrong;
                    }
                }
                Entry::Bought { .. } => self.latest = None,
                Entry::Moved { player, verb, count, cards, .. } => {
                    // Its player gains a Gold and then does nothing more for this play: any
                    // other move of theirs ends it, as their Clean-up does.
                    let own = self.latest.is_some_and(|(p, _)| p == *player);
                    if own && !matches!(verb, Verb::Gain | Verb::Shuffle) {
                        self.latest = None;
                    }
                    let attacked = self.latest.is_some_and(|(p, c)| c == id::SOOTHSAYER && p != *player);
                    if attacked && *verb == Verb::Gain && cards.contains(&id::CURSE) {
                        curses[player.index()] += count;
                        first[player.index()] = first[player.index()].min(i);
                    }
                    // A draw with a cause of its own is that card's: a Lost City's, gained for the Gold.
                    if attacked && *verb == Verb::Draw && causes[i].is_none() {
                        drew[player.index()] += count;
                    }
                }
                _ => {}
            }
        }
        if self.turn != s.turn.number {
            (self.turn, self.latest) = (s.turn.number, None);
        }
        // The window of a Curse asks before its gainer draws for it.
        let carried = self.to_draw.take();
        let outer = carried.map_or_else(|| super::outer_windows(before, s, When::Gain), |c| c.0);
        let asks = super::asks_above(s, When::Gain, outer) && s.turn.number == before.turn.number;
        let waited = carried.map_or([0; Player::COUNT], |c| c.1);
        [Player::P0, Player::P1].into_iter().find_map(|p| {
            let i = p.index();
            let due = super::cards_due(before, p, &log[..first[i]], curses[i]);
            let left = i32::from(due) + waited[i] - i32::from(drew[i]);
            let spent = s.size(Loc::Deck(p)) + s.size(Loc::Discard(p)) == 0;
            if asks && left >= 0 {
                self.to_draw.get_or_insert((outer, [0; Player::COUNT])).1[i] = left;
                return None;
            }
            (left < 0 || left > 0 && !spent)
                .then(|| format!("Soothsayer: {p:?} drew {left} fewer than due for its Curses"))
        })
    }
}

/// The moves of `p` that follow a play, up to the next play.
fn moves(p: Player, after: &[Entry]) -> impl Iterator<Item = (Verb, u16, &[CardId])> {
    let same = after.iter().take_while(|e| !matches!(e, Entry::Played { .. }));
    same.filter_map(move |e| match e {
        Entry::Moved { player, verb, count, cards, .. } if *player == p => Some((*verb, *count, cards.as_slice())),
        _ => None,
    })
}

/// Whether `d` is Shop's question, which follows the card each of its follows draws.
pub(super) fn shop_asks(d: Decision) -> bool {
    d.kind.asker == Asker::Card(id::SHOP)
}

/// The draws of a step from its first Menagerie play, `log[first]`, on. Each follow of a play
/// draws three cards for a hand with no name twice, one for a hand with one (an empty hand shows
/// nothing), and each question a Shop asked from that play on, up to the play of another card, came
/// after one card more: a Reckless Shop follows again after the card it played, with no entry of
/// its own. Short only when the deck and the discard pile had run out, before whatever the step did
/// next. More only when First Mate drew up in the step and the hand holds six cards at most
/// (`drew_up`): no entry tells its draw from Menagerie's, and it draws up to six.
fn menagerie(
    before: &State,
    d: Decision,
    p: Player,
    log: &[Entry],
    first: usize,
    (asks, drew_up): (&[u16], bool),
) -> Option<String> {
    let own = 1 + log[..first].iter().filter(|e| matches!(e, Entry::Played { .. })).count() as u16;
    let mut last = own - 1;
    let each = if super::reckless_pile(before) == Some(id::MENAGERIE) { 2 } else { 1 };
    let earlier: u16 = moves(p, &log[..first]).filter(|m| m.0 == Verb::Draw).map(|m| m.1).sum();
    let (mut want, mut drawn, mut follows, mut shown): (u16, u16, u16, u16) = (0, 0, 0, 0);
    for e in &log[first..] {
        match e {
            Entry::Played { card: id::MENAGERIE, .. } => (last, follows) = (last + 1, follows + each),
            Entry::Played { card: id::SHOP, .. } => last += 1,
            Entry::Played { .. } => break,
            Entry::Moved { player, verb, count, cards, .. } if *player == p => match verb {
                Verb::RevealHand => {
                    shown += 1;
                    want += if cards.windows(2).any(|w| w[0] == w[1]) { 1 } else { 3 };
                }
                Verb::Draw => drawn += count,
                Verb::Shuffle => {}
                _ => break,
            },
            _ => {}
        }
    }
    want += 3 * follows.saturating_sub(shown);
    want += asks.iter().filter(|&n| (own..=last).contains(n)).count() as u16;
    want = super::cards_due(before, p, &log[..first], want);
    // One played from the discard pile was in it as the step began.
    let from_discard = [id::VASSAL, id::COURIER, id::MARCH, id::GAMBLE].map(Asker::Card);
    let taken = u16::from(from_discard.contains(&d.kind.asker));
    let left = before.size(Loc::Deck(p)) + before.size(Loc::Discard(p)) - taken;
    (drawn > want && !drew_up || drawn < want && earlier + drawn < left)
        .then(|| format!("Menagerie drew {drawn} cards, not {want}"))
}

/// Of each four shown: one of each name taken, and nothing passed over whose name was not. A
/// Reckless play shows four twice.
fn carnival(p: Player, after: &[Entry]) -> Option<String> {
    let (mut shown, mut taken, mut passed) = (Vec::new(), Vec::new(), Vec::new());
    let wrong = |shown: &[CardId], taken: &[CardId], passed: &[CardId]| {
        let twice = taken.iter().enumerate().any(|(i, c)| taken[..i].contains(c));
        let lost = passed.iter().any(|c| !taken.contains(c));
        let short = taken.len() + passed.len() != shown.len();
        (twice || lost || short).then(|| format!("Carnival showed {shown:?}, took {taken:?} and passed {passed:?}"))
    };
    for (verb, _, cards) in moves(p, after) {
        match verb {
            Verb::RevealInPlace => {
                if !taken.is_empty() {
                    if let Some(found) = wrong(&shown, &taken, &passed) {
                        return Some(found);
                    }
                    (shown, taken, passed) = (Vec::new(), Vec::new(), Vec::new());
                }
                shown.extend_from_slice(cards);
            }
            Verb::TopToHand => taken.extend_from_slice(cards),
            Verb::RevealTop => passed.extend_from_slice(cards),
            Verb::Shuffle => {}
            _ => break,
        }
    }
    wrong(&shown, &taken, &passed)
}

/// The card taken has a name the hand lacked, and every card passed over one it had.
fn hunting_party(p: Player, after: &[Entry]) -> Option<String> {
    let mut held: Vec<CardId> = Vec::new();
    for (verb, _, cards) in moves(p, after) {
        let wrong = match verb {
            Verb::RevealHand => {
                held = cards.to_vec();
                false
            }
            Verb::TopToHand => cards.iter().any(|c| held.contains(c)),
            Verb::RevealTop => cards.iter().any(|c| !held.contains(c)),
            Verb::Draw | Verb::Shuffle | Verb::RevealInPlace => false,
            _ => break,
        };
        if wrong {
            return Some(format!("Hunting Party, with {held:?} in hand, {verb:?} {cards:?}"));
        }
    }
    None
}

/// Fairgrounds: two points for each full five names among its owner's cards.
pub(super) fn fairgrounds(names: usize) -> i16 {
    (names / 5 * 2) as i16
}

/// Horn of Plenty trashes itself when the card chosen to gain is a Victory card.
pub(super) fn horn_trashes(by: CardId, step: u8, card: CardId) -> bool {
    by == id::HORN_OF_PLENTY && step == 0 && info(card).types.has(Types::VICTORY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::kit::{Game, P0, P1};

    /// Two Coppers were shown: one card is owed, and one more for each question Shop asked.
    #[test]
    fn menagerie_draws_are_counted_exactly() {
        let mut g = Game::new(&["Menagerie"]);
        g.arrange(P0, &[], &[id::GOLD; 4], &[], &[]);
        let d = g.s.decision().expect("a decision");
        let moved =
            |verb, cards: &[CardId]| Entry::Moved { player: P0, verb, count: 1, cards: cards.to_vec(), top: None };
        let wrong = |draws: usize, asks: &[u16]| {
            let mut log = vec![
                Entry::Played { player: P0, card: id::MENAGERIE, how: crate::view::Play::Entered },
                moved(Verb::RevealHand, &[id::COPPER, id::COPPER]),
            ];
            log.extend(std::iter::repeat_n(moved(Verb::Draw, &[]), draws));
            menagerie(&g.s, d, P0, &log, 0, (asks, false)).is_some()
        };
        assert_eq!([0, 1, 2].map(|n| wrong(n, &[])), [true, false, true]);
        assert_eq!([1, 2, 3].map(|n| wrong(n, &[1])), [true, false, true]);

        // An Estate that plays Shop again after the Menagerie draws for the question, not it.
        let play = |card| Entry::Played { player: P0, card, how: crate::view::Play::Entered };
        let shown = moved(Verb::RevealHand, &[id::COPPER, id::COPPER]);
        let (menagerie_, estate) = (play(id::MENAGERIE), play(id::ESTATE));
        let log = [menagerie_, shown, moved(Verb::Draw, &[]), estate, moved(Verb::Draw, &[])];
        assert_eq!(menagerie(&g.s, d, P0, &log, 0, (&[2], false)), None);
        // A Shop's question before the Menagerie is not its own either.
        let log = [&[play(id::SHOP), moved(Verb::Draw, &[])], &log[..3]].concat();
        assert_eq!(menagerie(&g.s, d, P0, &log, 2, (&[1], false)), None);
    }

    /// A First Mate draws up to six: with more cards in hand the draws are Menagerie's alone.
    #[test]
    fn a_draw_up_hides_the_menagerie_s_count_only_up_to_six_cards() {
        let mut g = Game::new(&["Menagerie"]);
        for (held, silent) in [(6, true), (7, false)] {
            g.arrange(P0, &vec![id::COPPER; held], &[id::GOLD; 4], &[], &[]);
            let d = g.s.decision().expect("a decision");
            let moved =
                |verb, cards: &[CardId]| Entry::Moved { player: P0, verb, count: 1, cards: cards.to_vec(), top: None };
            let play = Entry::Played { player: P0, card: id::MENAGERIE, how: crate::view::Play::Entered };
            // One card for a hand with a name twice: two were drawn.
            let shown = moved(Verb::RevealHand, &[id::COPPER, id::COPPER]);
            let log = [play, shown, moved(Verb::Draw, &[]), moved(Verb::Draw, &[])];
            let mut record = NameRecord { drew_up: true, ..NameRecord::default() };
            assert_eq!(record.differs(&g.s, &g.s, d, (&log, None), &[None; 4], &[]).is_none(), silent, "{held}");
        }
    }

    /// The record reports each difference: a decision that offers what the names and costs do not
    /// say, and a log that does not show what a play does.
    #[test]
    fn the_names_record_reports_each_difference() {
        let played = |ask: bool, hand: &[CardId], by: &[CardId]| {
            let mut g = Game::new(&["Horn of Plenty", "Shop", "Remake", "Village", "Smithy"]);
            if ask {
                g.ask_everything();
            }
            g.arrange(P0, hand, &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            for &c in by {
                g.play(c);
            }
            g
        };
        let offers = |r: NameRecord, decided: &Game, s: &State| {
            r.offered(s, decided.s.decision().expect("a decision"), &decided.s.legal()).unwrap_or_default()
        };
        let none = NameRecord::default();
        let horn = played(false, &[id::HORN_OF_PLENTY], &[id::HORN_OF_PLENTY]);
        let more = played(false, &[id::VILLAGE, id::HORN_OF_PLENTY], &[id::VILLAGE, id::HORN_OF_PLENTY]);
        assert_eq!(offers(none, &horn, &horn.s), "");
        assert!(offers(none, &horn, &more.s).contains("Horn of Plenty offers"));
        let shop = played(false, &[id::SHOP, id::VILLAGE], &[id::SHOP]);
        let other = played(false, &[id::SHOP, id::SMITHY], &[id::SHOP]);
        assert_eq!(offers(none, &shop, &shop.s), "");
        assert!(offers(none, &shop, &other.s).contains("Shop offers"));
        let mut remake = played(true, &[id::REMAKE, id::ESTATE], &[id::REMAKE]);
        let mut record = NameRecord::default();
        let estate = remake.s.named(Choice::Card(id::ESTATE));
        record.see(remake.s.decision().expect("Remake asks"), estate);
        remake.step(Choice::Card(id::ESTATE));
        assert_eq!(offers(record, &remake, &remake.s), "");
        assert!(offers(none, &remake, &remake.s).contains("Remake offers"));

        let g = Game::new(&["Menagerie", "Carnival", "Hunting Party", "Soothsayer"]);
        let d = g.s.decision().expect("a decision");
        let says = |log: &[Entry]| {
            let mut r = NameRecord { turn: g.s.turn.number, ..NameRecord::default() };
            r.differs(&g.s, &g.s, d, (log, None), &vec![None; log.len()], &[]).unwrap_or_default()
        };
        let play = |card| Entry::Played { player: P0, card, how: crate::view::Play::Entered };
        let moved = |player, verb, cards: &[CardId]| {
            let count = cards.len() as u16;
            Entry::Moved { player, verb, count, cards: cards.to_vec(), top: None }
        };
        let shown = moved(P0, Verb::RevealHand, &[id::COPPER, id::COPPER]);
        let drawn = |n| moved(P0, Verb::Draw, &vec![id::COPPER; n]);
        assert_eq!(says(&[play(id::MENAGERIE), shown.clone(), drawn(1)]), "");
        assert!(says(&[play(id::MENAGERIE), shown.clone(), drawn(3)]).contains("Menagerie drew"));
        let four = moved(P0, Verb::RevealInPlace, &[id::COPPER, id::ESTATE]);
        let take = |c| moved(P0, Verb::TopToHand, &[c]);
        assert_eq!(says(&[play(id::CARNIVAL), four.clone(), take(id::COPPER), take(id::ESTATE)]), "");
        assert!(says(&[play(id::CARNIVAL), four, take(id::COPPER)]).contains("Carnival showed"));
        assert_eq!(says(&[play(id::HUNTING_PARTY), shown.clone(), take(id::ESTATE)]), "");
        assert!(says(&[play(id::HUNTING_PARTY), shown, take(id::COPPER)]).contains("Hunting Party, with"));
        let curse = moved(P1, Verb::Gain, &[id::CURSE]);
        let owed = moved(P1, Verb::Draw, &[id::COPPER]);
        assert_eq!(says(&[play(id::SOOTHSAYER), curse.clone(), owed.clone()]), "");
        assert!(says(&[play(id::SOOTHSAYER), curse.clone()]).contains("drew 1 fewer"));
        // The draw of a Lost City gained for the Gold is not its own.
        let log = [play(id::SOOTHSAYER), owed.clone(), curse, owed.clone()];
        let caused = |causes: [Option<CardId>; 4]| {
            let mut r = NameRecord { turn: g.s.turn.number, ..NameRecord::default() };
            r.differs(&g.s, &g.s, d, (&log, None), &causes, &[]).unwrap_or_default()
        };
        assert_eq!(caused([None, Some(id::LOST_CITY), None, None]), "");
        assert!(caused([None; 4]).contains("drew -1 fewer"));
        assert!(says(&[play(id::SOOTHSAYER), owed]).contains("drew -1 fewer"));

        assert_eq!([4, 5, 9, 10].map(fairgrounds), [0, 2, 2, 4]);
        let trashes = |c| horn_trashes(id::HORN_OF_PLENTY, 0, c);
        assert_eq!([id::ESTATE, id::COPPER].map(trashes), [true, false]);
    }
}
