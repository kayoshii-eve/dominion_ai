//! The self-check's record of the piles of several kinds: the order of each, kept from the setup
//! the rulebook gives and the public log, never from the engine's column, which it is compared
//! with after every step. Of a shuffled pile it keeps the cards shown, how many lie face down, and
//! the cards those can be: each card turned up must be one of them, exactly when the last card
//! known has left. With it, what the Supply offers of such a pile, how many Supply piles
//! are empty, and the victory tokens the cards of these piles give when they are gained or trashed.

use crate::decision::{Asker, Choice, Decision, Legal};
use crate::ids::{id, info, CardId, Player, Slot, Types};
use crate::state::State;
use crate::turn::Phase;
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

/// Each pile from the top down with two players, written out here apart from setup's table
/// (Dominion-Empires-Rules p.4, p.5; Allies-2023 p.6).
pub(super) const COLUMNS: [&[(CardId, u8)]; 4] = [
    &[(id::BATTLE_PLAN, 4), (id::ARCHER, 4), (id::WARLORD, 4), (id::TERRITORY, 4)],
    &[(id::SETTLERS, 5), (id::BUSTLING_VILLAGE, 5)],
    &[(id::PATRICIAN, 5), (id::EMPORIUM, 5)],
    &[
        (id::HUMBLE_CASTLE, 1),
        (id::CRUMBLING_CASTLE, 1),
        (id::SMALL_CASTLE, 1),
        (id::HAUNTED_CASTLE, 1),
        (id::OPULENT_CASTLE, 1),
        (id::SPRAWLING_CASTLE, 1),
        (id::GRAND_CASTLE, 1),
        (id::KINGS_CASTLE, 1),
    ],
];

/// A shuffled pile: its kinds, the first of which names it, the copies of each it is dealt from,
/// and its cards with two players (Dominion-Rules-DarkAges p.3).
pub(super) struct Shuffled {
    pub(super) kinds: &'static [CardId],
    pub(super) copies: u8,
    pub(super) cards: u8,
}

pub(super) const SHUFFLED: [Shuffled; 2] = [
    Shuffled {
        kinds: &[id::ABANDONED_MINE, id::RUINED_LIBRARY, id::RUINED_MARKET, id::RUINED_VILLAGE, id::SURVIVORS],
        copies: 10,
        cards: 10,
    },
    Shuffled { kinds: &super::knights::KNIGHTS, copies: 1, cards: 10 },
];

/// The card that names the pile of `c`: its first, or `c` itself for a pile of one kind.
pub(super) fn heading(c: CardId) -> CardId {
    let column = COLUMNS.iter().find(|p| p.iter().any(|&(k, _)| k == c)).map(|p| p[0].0);
    column.or(SHUFFLED.iter().find(|p| p.kinds.contains(&c)).map(|p| p.kinds[0])).unwrap_or(c)
}

/// `heading` of a kind of the game, as a kind.
pub(super) fn heading_slot(s: &State, k: Slot) -> Slot {
    s.slot_of(heading(s.id(k))).unwrap_or(k)
}

/// The cards left in the pile that `heading` names, of every kind.
pub(super) fn left_in_pile(s: &State, heading: CardId) -> u16 {
    // The Supply counts every card that can lie face down there.
    if let Some(k) = s.slot_of(heading).filter(|_| SHUFFLED.iter().any(|p| p.kinds[0] == heading)) {
        return s.zones.left_in_pile(k) as u16;
    }
    let kinds = COLUMNS.iter().find(|p| p[0].0 == heading).map_or(vec![heading], |p| p.iter().map(|c| c.0).collect());
    kinds.into_iter().filter_map(|c| s.slot_of(c)).map(|k| u16::from(s.count(Loc::Supply, k))).sum()
}

/// Whether the act gains or trashes its cards.
fn acts(verb: Verb) -> bool {
    matches!(verb, Verb::Gain | Verb::Trash | Verb::TrashThis | Verb::TrashTogether | Verb::TrashFromDeck)
}

/// The Warlords of `p` that stay in play as `s` stands, after the Clean-up of the step to it.
fn stays(s: &State, p: Player) -> usize {
    s.slot_of(id::WARLORD).map_or(0, |k| s.count(Loc::InPlay(p), k).into())
}

#[derive(Clone, Debug)]
struct Pile {
    /// The card that names it.
    heading: CardId,
    /// The cards both players know, from the bottom up.
    known: Vec<CardId>,
    /// The cards face down under them, and those they can be, each with its copies.
    hidden: u8,
    unseen: Vec<(CardId, u8)>,
}

impl Pile {
    fn see(&mut self, c: CardId) -> bool {
        let copies = self.unseen.iter_mut().find(|u| u.0 == c && u.1 > 0);
        copies.map(|u| u.1 -= 1).is_some()
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct ColumnRecord {
    /// The piles of the game.
    piles: Vec<Pile>,
    /// Each player's cards of these piles in play, first played first, from the plays of the log. A
    /// card played again keeps its place.
    played: [Vec<CardId>; Player::COUNT],
    /// Salt the Earth was bought and has not trashed: the next card trashed is the Supply's.
    salted: bool,
    /// The gainer of a Grand Castle whose hand is still to be shown.
    grand: Option<Player>,
    /// Victory tokens the gains and trashes gave.
    pub(super) tokens: [i64; Player::COUNT],
}

impl ColumnRecord {
    /// The record at the start of a game with such a pile; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<ColumnRecord> {
        let mouse = s.landscapes.mouse.map(|m| s.id(m));
        let there = |p: &&&[(CardId, u8)]| s.slot_of(p[0].0).is_some() && mouse != Some(p[0].0);
        let up = |p: &&[(CardId, u8)]| {
            let cards = p.iter().rev().flat_map(|&(c, n)| (0..n).map(move |_| c));
            Pile { heading: p[0].0, known: cards.collect(), hidden: 0, unseen: Vec::new() }
        };
        // Which card lies on top as the game starts is the one thing taken from the engine.
        let shuffled = |p: &Shuffled| {
            let top = s.zones.column(s.slot_of(p.kinds[0])?)?.first().map(|&k| s.id(k))?;
            let unseen = p.kinds.iter().map(|&c| (c, p.copies)).collect();
            let mut pile = Pile { heading: p.kinds[0], known: vec![top], hidden: p.cards - 1, unseen };
            pile.see(top);
            Some(pile)
        };
        let piles: Vec<_> = COLUMNS.iter().filter(there).map(up).chain(SHUFFLED.iter().filter_map(shuffled)).collect();
        (!piles.is_empty()).then(|| ColumnRecord { piles, ..ColumnRecord::default() })
    }

    /// A hand-built game starts in the middle: its piles as they lie then.
    #[cfg(test)]
    pub(super) fn begin_at(&mut self, s: &State) {
        for pile in &mut self.piles {
            (pile.known, pile.hidden, pile.unseen) = lies(s, pile.heading);
        }
        for (p, k) in s.zones.play_order() {
            self.played[p.index()].push(s.id(k));
        }
    }

    fn pile(&mut self, c: CardId) -> Option<&mut Vec<CardId>> {
        self.piles.iter_mut().find(|p| p.heading == heading(c)).map(|p| &mut p.known)
    }

    /// A card is turned up: the pile shows none, and `c` can be the next.
    fn turned_up(&mut self, c: CardId) -> Option<String> {
        let Some(pile) = self.piles.iter_mut().find(|p| p.heading == heading(c)) else {
            return Some(format!("{} is turned up on no shuffled pile", c.name()));
        };
        if !pile.known.is_empty() || pile.hidden == 0 || !pile.see(c) {
            return Some(format!("{} is turned up on {pile:?}", c.name()));
        }
        pile.hidden -= 1;
        pile.known.push(c);
        None
    }

    /// The pile of `c` is turned: the cards of the name on top go under it, and the log says how many.
    fn turned(&mut self, c: CardId, cards: u8) -> Option<String> {
        let pile = self.pile(c)?;
        let run = pile.iter().rev().take_while(|&k| k == &c).count();
        pile.rotate_right(run);
        (run != usize::from(cards) || run == 0)
            .then(|| format!("{cards} {} went under their pile, {run} lay on top", c.name()))
    }

    fn take(&mut self, c: CardId) -> Option<String> {
        let pile = self.pile(c)?;
        if pile.last() == Some(&c) {
            pile.pop();
            return None;
        }
        Some(format!("{} left its pile from under {:?}", c.name(), pile.last().map(|t| t.name())))
    }

    /// A card of `p` goes back from play as `c`: the pile gets the first played, whatever the
    /// engine's log says went. The latest `stay` Warlords do not go.
    fn returned(&mut self, p: Player, c: CardId, stay: usize) -> Option<String> {
        self.pile(c)?;
        let played = &mut self.played[p.index()];
        let lords = played.iter().filter(|&&k| k == id::WARLORD).count();
        let mut goes = lords.saturating_sub(stay);
        let i = played.iter().position(|&k| {
            let leaves = k != id::WARLORD || goes > 0;
            goes -= usize::from(k == id::WARLORD && goes > 0);
            leaves && heading(k) == heading(c)
        });
        let Some(i) = i else {
            return Some(format!("{} went back to its pile and was not in play", c.name()));
        };
        let first = played.remove(i);
        self.pile(c)?.push(first);
        (first != c).then(|| format!("{} went back to its pile before {}, played first", c.name(), first.name()))
    }

    /// A card of `p` left play by its own effect or a Way's. That is the play in progress, so of
    /// equal cards the last played: no card of these piles plays another.
    fn left_play(&mut self, p: Player, c: CardId) {
        let played = &mut self.played[p.index()];
        if let Some(i) = played.iter().rposition(|&k| k == c) {
            played.remove(i);
        }
    }

    /// What is wrong with the offer of a purchase: a card that lies under another.
    pub(super) fn offered(&self, d: Decision, legal: &Legal) -> Option<String> {
        if (d.kind.asker, d.kind.step) != (Asker::Turn(Phase::Buy), 0) {
            return None;
        }
        let covered = |c: &Choice| match *c {
            Choice::Card(c) => {
                self.piles.iter().any(|p| p.heading == heading(c) && p.known.last() != Some(&c)).then_some(c)
            }
            _ => None,
        };
        let card = legal.as_slice().iter().find_map(covered)?;
        Some(format!("{} is offered from under another card", card.name()))
    }

    /// The first difference after the step from `before` to `s`, whose acts are `log`.
    pub(super) fn differs(&mut self, before: &State, s: &State, log: &[Entry]) -> Option<String> {
        // Actions and Victory cards in play at each act: those before the step, those the step
        // played or took out.
        let counted = [Types::ACTION, Types::VICTORY];
        let is = |c: CardId, t: Types| i64::from(before.slot_of(c).is_some_and(|k| before.types_of(k).has(t)));
        let mut in_play =
            counted.map(|t| [Player::P0, Player::P1].map(|p| i64::from(before.count_of(Loc::InPlay(p), t))));
        let mut wrong = None;
        for e in log {
            // The Grand Castle's own reveal comes before anything else is played or bought.
            if matches!(e, Entry::Played { .. } | Entry::Bought { .. } | Entry::Moved { verb: Verb::Cleanup, .. }) {
                self.grand = None;
            }
            match e {
                Entry::Played { player, card, how: Play::Entered } => {
                    for (n, t) in in_play.iter_mut().zip(counted) {
                        n[player.index()] += is(*card, t);
                    }
                    if self.pile(*card).is_some() {
                        self.played[player.index()].push(*card);
                    }
                }
                Entry::TurnedUp { card } => wrong = wrong.or(self.turned_up(*card)),
                Entry::Rotated { card, cards } => wrong = wrong.or(self.turned(*card, *cards)),
                Entry::Bought { event: id::SALT_THE_EARTH, .. } => self.salted = true,
                Entry::Moved { player, verb, cards, .. } => {
                    let p = player.index();
                    match verb {
                        Verb::Gain | Verb::Inherit => {
                            for &c in cards {
                                wrong = wrong.or(self.take(c));
                            }
                        }
                        Verb::Trash if std::mem::take(&mut self.salted) => {
                            for &c in cards {
                                wrong = wrong.or(self.take(c));
                            }
                        }
                        Verb::LeavePlay => {
                            for &c in cards {
                                self.left_play(*player, c);
                                if let Some(pile) = self.pile(c) {
                                    pile.push(c);
                                }
                            }
                        }
                        Verb::TrashThis => cards.iter().for_each(|&c| self.left_play(*player, c)),
                        Verb::ReturnFromPlay => {
                            for &c in cards {
                                wrong = wrong.or(self.returned(*player, c, stays(s, *player)));
                            }
                        }
                        // Of the cards of these piles only a Warlord stays, and no play comes between the
                        // Clean-up and `s`.
                        Verb::Cleanup => {
                            let lords = self.played[p].iter().filter(|&&c| c == id::WARLORD).count();
                            self.played[p] = vec![id::WARLORD; lords.min(stays(s, *player))];
                        }
                        _ => {}
                    }
                    if matches!(verb, Verb::LeavePlay | Verb::TrashThis) {
                        for (n, t) in in_play.iter_mut().zip(counted) {
                            n[p] -= cards.iter().map(|&c| is(c, t)).sum::<i64>();
                        }
                    }
                    for &c in cards {
                        self.tokens[p] += match c {
                            id::CRUMBLING_CASTLE if acts(*verb) => 1,
                            id::EMPORIUM if *verb == Verb::Gain && in_play[0][p] >= 5 => 2,
                            id::GRAND_CASTLE if *verb == Verb::Gain => {
                                // An empty hand is not shown.
                                self.grand = Some(*player);
                                in_play[1][p]
                            }
                            _ => 0,
                        };
                    }
                    if *verb == Verb::RevealHand && self.grand == Some(*player) {
                        self.grand = None;
                        let shown = cards.iter().filter(|&&c| info(c).types.has(Types::VICTORY));
                        self.tokens[p] += shown.count() as i64;
                    }
                }
                _ => {}
            }
        }
        wrong.or_else(|| self.piles_differ(s)).or_else(|| {
            let (has, want) = (usize::from(s.empty_supply_piles()), super::empty_piles(s));
            (has != want).then(|| format!("{has} empty Supply piles, {want} by the cards left"))
        })
    }

    fn piles_differ(&self, s: &State) -> Option<String> {
        self.piles.iter().find_map(|pile| {
            let Pile { heading, known: want, hidden, unseen } = pile;
            let names = |cards: &[CardId]| cards.iter().map(|c| c.name()).collect::<Vec<_>>().join(", ");
            let (has, under, of) = lies(s, *heading);
            if has != *want {
                return Some(format!("the pile from the bottom up is {}; by the moves {}", names(&has), names(want)));
            }
            if want.is_empty() && *hidden > 0 {
                return Some(format!(
                    "{hidden} cards lie face down in the pile {} and none is turned up",
                    heading.name()
                ));
            }
            let mut left = unseen.clone();
            left.retain(|u| u.1 > 0 && *hidden > 0);
            if (under, &of) != (*hidden, &left) {
                return Some(format!(
                    "{under} cards lie face down out of {of:?}; by the moves {hidden} out of {left:?}"
                ));
            }
            let mut kinds = s.kinds.slots().filter(|&k| super::columns::heading(s.id(k)) == *heading);
            let wrong = kinds.find(|&k| s.in_supply(k) != (want.last() == Some(&s.id(k))))?;
            Some(format!("{} is or is not to be had, with {:?} on top", s.id(wrong).name(), want.last()))
        })
    }
}

/// How the engine's pile `heading` lies: the known cards from the bottom up, how many lie face down,
/// and the cards those can be.
fn lies(s: &State, heading: CardId) -> (Vec<CardId>, u8, Vec<(CardId, u8)>) {
    let Some(k) = s.slot_of(heading) else { return Default::default() };
    let known = s.zones.column(k).unwrap_or_default().iter().map(|&k| s.id(k)).collect();
    let (hidden, of) = s.zones.face_down(k);
    (known, hidden, of.iter().map(|(k, n)| (s.id(k), n)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::kit::*;

    fn moved(verb: Verb, c: CardId) -> Entry {
        Entry::Moved { player: P0, verb, count: 1, cards: vec![c], top: Some(c) }
    }

    fn entered(card: CardId) -> Entry {
        Entry::Played { player: P0, card, how: Play::Entered }
    }

    /// Settlers over Bustling Village, and the Castles.
    fn piles() -> Game {
        Game::new(&["Settlers", "Humble Castle"])
    }

    /// What the record says of a step that ended in `after` and said `log`, `before` being `piles`.
    fn says(after: &Game, log: &[Entry]) -> String {
        let before = piles();
        let mut r = ColumnRecord::of(&before.s).expect("two such piles");
        r.differs(&before.s, &after.s, log).unwrap_or_default()
    }

    /// A gain that the log shows and the pile did not lose, one that the pile lost twice, and one of
    /// a card under another.
    #[test]
    fn a_gain_leaves_the_pile_once_and_from_the_top() {
        let gone = |c: CardId, n: u8| {
            let mut g = piles();
            g.drain(c, n);
            g
        };
        let log = [moved(Verb::Gain, id::SETTLERS)];
        assert_eq!(says(&gone(id::SETTLERS, 1), &log), "");
        for n in [0, 2] {
            assert!(says(&gone(id::SETTLERS, n), &log).contains("from the bottom up"), "{n}");
        }
        assert!(says(&gone(id::BUSTLING_VILLAGE, 1), &[moved(Verb::Gain, id::BUSTLING_VILLAGE)]).contains("from under"));
        assert!(says(&gone(id::SETTLERS, 1), &[]).contains("from the bottom up"), "a card gone unsaid");
    }

    /// A card sent back lies on top: in another order, unsaid, or not there.
    #[test]
    fn a_return_puts_the_card_on_top_once() {
        // Each card leaves the pile for the trash and comes back.
        let back = |cards: &[CardId]| {
            let mut g = piles();
            for &c in cards {
                g.drain(c, 1);
                let k = g.slot(c);
                g.s.zones.trash_to_supply(k);
            }
            g
        };
        let log = [moved(Verb::Gain, id::SETTLERS), entered(id::SETTLERS), moved(Verb::ReturnFromPlay, id::SETTLERS)];
        assert_eq!(says(&back(&[id::SETTLERS]), &log), "");
        assert!(says(&back(&[id::BUSTLING_VILLAGE]), &log).contains("from the bottom up"), "another order");
        assert!(says(&back(&[id::SETTLERS]), &log[..1]).contains("from the bottom up"), "back unsaid");
        let mut none = piles();
        none.drain(id::SETTLERS, 1);
        assert!(says(&none, &log).contains("from the bottom up"), "not back");
    }

    /// The cards go back in the order of the plays, whatever order the engine's log gives; one that a
    /// Way sent back is not among them, and of equal cards it is the last played.
    #[test]
    fn the_returns_follow_the_plays_and_not_the_log_of_the_returns() {
        const S: CardId = id::SETTLERS;
        const B: CardId = id::BUSTLING_VILLAGE;
        let says = |plays: &[CardId], sent: Option<CardId>, back: &[CardId]| {
            let g = piles();
            let mut r = ColumnRecord::of(&g.s).expect("two such piles");
            let log = plays.iter().map(|&c| entered(c)).chain(sent.map(|c| moved(Verb::LeavePlay, c)));
            let log: Vec<Entry> = log.chain(back.iter().map(|&c| moved(Verb::ReturnFromPlay, c))).collect();
            r.differs(&g.s, &g.s, &log).unwrap_or_default().contains("went back")
        };
        assert!(!says(&[S, B, S], None, &[S, B, S]));
        assert!(says(&[S, B], None, &[B, S]), "the other order");
        assert!(says(&[S, B, B], None, &[S, S]), "a card that was not played");
        assert!(!says(&[S, B, S], Some(S), &[S, B]));
        assert!(says(&[S, B, S], Some(S), &[B, S]), "the last Settlers was sent back");
    }

    /// The offer of a purchase holds no card that lies under another.
    #[test]
    fn a_covered_card_is_no_purchase() {
        let mut g = piles();
        g.buy_phase(P0, &[id::GOLD; 4]);
        let d = g.s.decision().expect("the Buy decision");
        let r = ColumnRecord::of(&piles().s).expect("two such piles");
        assert_eq!(r.offered(d, &g.s.legal()), None);
        g.drain(id::SETTLERS, 5);
        assert!(r.offered(d, &g.s.legal()).is_some_and(|e| e.contains("Bustling Village")));
    }

    /// The tokens of a Crumbling Castle gained and trashed, of an Emporium, and of a Grand Castle
    /// whose gainer shows an Estate.
    #[test]
    fn the_tokens_are_counted_from_the_log() {
        let g = Game::new(&["Patrician", "Humble Castle"]);
        let tokens = |log: &[Entry]| {
            let mut r = ColumnRecord::of(&g.s).expect("two such piles");
            r.differs(&g.s, &g.s, log);
            r.tokens
        };
        let crumbling = [moved(Verb::Gain, id::CRUMBLING_CASTLE), moved(Verb::Trash, id::CRUMBLING_CASTLE)];
        assert_eq!(tokens(&crumbling), [2, 0]);
        assert_eq!(tokens(&[moved(Verb::Gain, id::EMPORIUM)]), [0, 0]);
        let grand = [moved(Verb::Gain, id::GRAND_CASTLE), moved(Verb::RevealHand, id::ESTATE)];
        assert_eq!(tokens(&grand), [1, 0]);
        // Gained with an empty hand it shows none: the hand a card played later shows is not its.
        let later = [moved(Verb::Gain, id::GRAND_CASTLE), entered(id::PATRICIAN), moved(Verb::RevealHand, id::ESTATE)];
        assert_eq!(tokens(&later), [0, 0]);
    }
}
