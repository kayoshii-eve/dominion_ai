//! The self-check's record of the gained cards that Tracker, Way of the Seal, Travelling Fair and
//! Tiara put on the deck, kept apart from the engine's table of waiting effects: what stands
//! registered is counted from the public log and the Way choices, and a gain is asked about no
//! more often than that, and, while it lies on the discard pile, no less often. Not kept in a game
//! where Tracker's or Tiara's instructions run without or beside a play of that card (the Mouse,
//! Inheritance, Reckless).

use crate::decision::{Asker, Choice, Decision};
use crate::frame::Frame;
use crate::ids::{id, CardId, Player};
use crate::state::State;
use crate::turn::{EngineFrame, TurnKind, When};
use crate::view::{Entry, Verb};
use crate::zones::Loc;

/// Games with one of the four, and their questions. Printed only when a game had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MovedB {
    pub games: u64,
    /// Yes or no questions about a gained card, those answered yes, and those that asked about a
    /// card a second time or more, after a no.
    pub asked: u64,
    pub decked: u64,
    pub again: u64,
}

impl MovedB {
    pub(super) fn absorb(&mut self, later: &MovedB) {
        let MovedB { games, asked, decked, again } = *later;
        self.games += games;
        self.asked += asked;
        self.decked += decked;
        self.again += again;
    }
}

/// The cards whose yes puts a gained card on the deck.
pub(super) const PUTTERS: [CardId; 5] =
    [id::TRACKER, id::WAY_OF_THE_SEAL, id::TRAVELLING_FAIR, id::TIARA, id::INSIGNIA];

/// A card gained while effects stood registered.
#[derive(Clone, Copy, Debug)]
struct Gain {
    by: Player,
    card: CardId,
    /// Its window, counted among the open ones of its player from the first: a gain made in the
    /// window of another is asked about first, also when the two cards have one name (Port).
    window: usize,
    asked: u8,
    due: u8,
    /// The copies in the discard pile after it was gained onto that pile.
    piled: Option<u8>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct MovedBRecord {
    pub(super) counts: MovedB,
    /// Effects registered in this turn, by player.
    standing: [u8; Player::COUNT],
    open: Vec<Gain>,
    /// The gain of `open` whose card the answer of the step in progress moves, if the log has a move.
    yes: Option<usize>,
    /// The latest play of the log, if it was a Tracker, which a Way may replace.
    tracker: Option<Player>,
    wrong: Option<String>,
}

/// The gain windows of `p` that are open.
fn windows(s: &State, p: Player) -> usize {
    let gain = |f: &&Frame| match f {
        Frame::Engine(EngineFrame::Window(w)) => w.when == When::Gain && w.player == p,
        _ => false,
    };
    s.stack.as_slice().iter().filter(gain).count()
}

fn discarded(s: &State, p: Player, card: CardId) -> u8 {
    s.slot_of(card).map_or(0, |k| s.count(Loc::Discard(p), k))
}

impl MovedBRecord {
    pub(super) fn of(s: &State) -> Option<MovedBRecord> {
        let has = |c| s.slot_of(c).is_some() || super::has_landscape(s, c);
        let elsewhere = super::has_landscape(s, id::INHERITANCE)
            || super::has_landscape(s, id::RECKLESS)
            || s.mouse_card().is_some_and(|k| s.id(k) == id::TRACKER);
        (PUTTERS.into_iter().any(has) && !(elsewhere && (has(id::TRACKER) || has(id::TIARA))))
            .then(|| MovedBRecord { counts: MovedB { games: 1, ..Default::default() }, ..Default::default() })
    }

    /// `s`: the state the choice was asked in.
    pub(super) fn see(&mut self, s: &State, d: Decision, c: Choice) {
        let p = d.subject;
        if c != Choice::Stop && super::chooses_way(s).is_some() {
            if let Some(q) = self.tracker.take() {
                self.standing[q.index()] -= 1;
            }
            if c == Choice::Card(id::WAY_OF_THE_SEAL) {
                self.standing[p.index()] += 1;
            }
            return;
        }
        let (by, m) = match (d.kind.asker, d.kind.step, c) {
            (Asker::Card(by), _, Choice::Mode(m)) => (by, m),
            // Trappers' Lodge is paid as it is taken up: that is its yes.
            (Asker::Turn(_), 1, Choice::Card(id::TRAPPERS_LODGE)) => (id::TRAPPERS_LODGE, 1),
            _ => return,
        };
        let put = PUTTERS.contains(&by);
        if !put && !matches!(by, id::WATCHTOWER | id::TRAPPERS_LODGE) {
            return;
        }
        let Some(card) = super::moved::about(s) else { return };
        let window = windows(s, p);
        let asked_about = |g: &Gain| g.by == p && g.card == card && g.window == window;
        let at = self.open.iter().rposition(asked_about).filter(|&i| self.open[i].asked < self.open[i].due);
        if !put {
            // A Watchtower's trash moves it. Its deck and the Lodge's do not move a card gained there
            // (Q-0541).
            match at {
                Some(i) if m == 0 => drop(self.open.remove(i)),
                at => self.yes = at,
            }
            return;
        }
        self.counts.asked += 1;
        let Some(i) = at else {
            self.wrong = Some(format!("{p:?} is asked about {card:?} more often than effects stand registered"));
            return;
        };
        self.counts.again += u64::from(self.open[i].asked > 0);
        self.open[i].asked += 1;
        if m == 1 {
            self.counts.decked += 1;
            self.yes = Some(i);
        }
    }

    /// The first difference after the step from `before` to `s`, whose acts `log` holds.
    pub(super) fn differs(&mut self, before: &State, s: &State, log: &[Entry]) -> Option<String> {
        if self.wrong.is_some() {
            return self.wrong.take();
        }
        let over = s.status().over().is_some();
        // A turn that ends in the step: its gains are those before the Clean-up.
        let ended = s.turn.number != before.turn.number;
        let cleanup = |e: &Entry| matches!(e, Entry::Moved { verb: Verb::Cleanup, .. });
        let (log, _) = log.split_at(log.iter().position(|e| ended && cleanup(e)).unwrap_or(log.len()));
        if over {
            *self = MovedBRecord { counts: self.counts, ..Default::default() };
            return None;
        }
        // A card gained to the deck does not move there, and is still where it was gained (Q-0541).
        let moves = |e: &Entry| matches!(e, Entry::Moved { verb: Verb::TakeMoved, .. });
        if let Some(i) = self.yes.take().filter(|_| log.iter().any(moves)) {
            self.open.remove(i);
        }
        for e in log {
            match e {
                Entry::Played { player, card, .. } => {
                    self.tracker = (*card == id::TRACKER).then_some(*player);
                    if matches!(*card, id::TRACKER | id::TIARA | id::INSIGNIA) {
                        self.standing[player.index()] += 1;
                    }
                }
                Entry::Bought { player, event: id::TRAVELLING_FAIR } => self.standing[player.index()] += 1,
                Entry::Moved { player, verb: Verb::Gain | Verb::GainFromTrash, cards, top, .. } => {
                    let due = self.standing[player.index()];
                    // In a possessed turn the possessor gains, and nothing of theirs stands.
                    let theirs = *player == s.turn.player && s.turn.kind != TurnKind::Possessed;
                    if due > 0 && theirs {
                        let window = windows(s, *player);
                        for &card in cards {
                            let piled = (*top == Some(card)).then(|| discarded(s, *player, card));
                            self.open.push(Gain { by: *player, card, window, asked: 0, due, piled });
                        }
                    }
                }
                Entry::Moved { player, verb: Verb::Shuffle, .. } => {
                    self.open.iter_mut().filter(|g| g.by == *player).for_each(|g| g.piled = None);
                }
                _ => {}
            }
        }
        // Gains are asked about in their windows: with none of its player's open a gain is judged, and
        // at a phase's own question every gain is.
        let quiet = s.decision().is_some_and(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0);
        let asking = s.decision().is_some();
        let (judged, open): (Vec<_>, Vec<_>) =
            self.open.drain(..).partition(|g| ended || quiet || asking && windows(s, g.by) == 0);
        self.open = open;
        // The Clean-up of a turn that ended put cards on the pile that the log does not name: a card
        // its player then held or had in play cannot be told from the gained one.
        let lying = |g: &Gain| {
            let held = |k| before.count(Loc::Hand(g.by), k) + before.count(Loc::InPlay(g.by), k);
            let hidden = ended && before.slot_of(g.card).is_some_and(|k| held(k) > 0);
            if hidden {
                0
            } else {
                discarded(s, g.by, g.card)
            }
        };
        let missed = judged.into_iter().find(|g| g.asked < g.due && g.piled.is_some_and(|n| n > 0 && lying(g) >= n));
        if ended {
            *self = MovedBRecord { counts: self.counts, ..Default::default() };
        }
        missed.map(|g| format!("a gain is asked about less often than effects stand registered: {g:?}"))
    }
}

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::{GainTo, Step};
    use crate::view::{Entry, Verb};
    use crate::Observation;

    const LEAVE: Choice = Choice::Mode(0);
    const DECK: Choice = Choice::Mode(1);

    /// The yes or no about a gained card: the second pause of each of these cards.
    fn put(by: CardId) -> Option<(Player, Asker, u8)> {
        Some((P0, Asker::Card(by), 1))
    }

    /// P0 gains `c`, outside any card.
    fn gain(g: &mut Game, c: CardId) {
        g.gain_in_turn(c, &[P0], &mut crate::chance::Rng::new(3));
    }

    fn top(g: &Game) -> Option<CardId> {
        g.s.known_top(P0, 0).map(|k| g.s.id(k))
    }

    /// Tracker: a coin and a Boon, and the Boon's Silver is offered to the deck as every later gain
    /// is. A "no" leaves it, a "yes" moves it.
    #[test]
    fn tracker_hears_its_own_boon_s_gain() {
        for (answer, decked) in [(DECK, true), (LEAVE, false)] {
            let mut g = Game::new(&["Tracker"]);
            g.arrange(P0, &[id::TRACKER], &[id::COPPER; 5], &[], &[]);
            g.set_boons(&[id::THE_MOUNTAINS_GIFT], &[]);
            g.action_phase();
            g.play(id::TRACKER);
            assert_eq!((g.coins(), g.asks()), (1, put(id::TRACKER)));
            g.step(answer);
            assert_eq!(
                (top(&g) == Some(id::SILVER), g.count(Loc::Discard(P0), id::SILVER)),
                (decked, u8::from(!decked))
            );
            gain(&mut g, id::DUCHY);
            g.step(DECK);
            assert_eq!(top(&g), Some(id::DUCHY), "later gains too");
        }
    }

    /// Pouch is a coin and a Buy, and each player's deck holds one for a Copper.
    #[test]
    fn pouch_is_the_heirloom_of_tracker() {
        let mut g = Game::new(&["Tracker"]);
        for p in [P0, P1] {
            let held: u8 = [Loc::Hand(p), Loc::Deck(p)].into_iter().map(|at| g.count(at, id::POUCH)).sum();
            assert_eq!(held, 1);
        }
        g.arrange(P0, &[id::POUCH], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::POUCH);
        assert_eq!((g.coins(), g.buys()), (1, 2));
    }

    /// Way of the Seal: a coin in place of the card's text. Two uses are two registrations: after "no"
    /// to the first the second asks again, after "yes" it finds the card gone.
    #[test]
    fn way_of_the_seal_registers_once_a_use() {
        let mut g = Game::traits(&["Village", "Throne Room"], &["Way of the Seal"], &[]);
        g.arrange(P0, &[id::THRONE_ROOM, id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(Choice::Stop);
        g.play(id::VILLAGE);
        for _ in 0..2 {
            g.step(card(id::WAY_OF_THE_SEAL));
        }
        assert_eq!(g.coins(), 2);
        gain(&mut g, id::SILVER);
        ask_order(&mut g);
        assert_eq!(g.asks(), put(id::WAY_OF_THE_SEAL));
        g.step(LEAVE);
        assert_eq!(g.asks(), put(id::WAY_OF_THE_SEAL), "the second registration");
        g.step(LEAVE);
        assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 1);
        gain(&mut g, id::GOLD);
        ask_order(&mut g);
        g.step(DECK);
        assert_ne!(g.asks(), put(id::WAY_OF_THE_SEAL), "moved: nothing more to ask");
        assert_eq!(top(&g), Some(id::GOLD));
    }

    /// Where several effects wait at once the player orders them first.
    fn ask_order(g: &mut Game) {
        while let Some((_, Asker::Turn(_), 1)) = g.asks() {
            let first = g.legal().into_iter().find(|&c| c != Choice::Stop).expect("an effect waits");
            g.step(first);
        }
    }

    /// Travelling Fair is bought: two Buys each, no question for a gain made by the same purchase, and
    /// two bought are two registrations.
    #[test]
    fn travelling_fair_twice_is_four_buys_and_two_registrations() {
        let mut g = Game::traits(&["Village"], &["Travelling Fair"], &[]);
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        g.step(card(id::TRAVELLING_FAIR));
        g.step(card(id::TRAVELLING_FAIR));
        assert_eq!((g.buys(), g.coins()), (3, 2));
        gain(&mut g, id::SILVER);
        ask_order(&mut g);
        g.step(LEAVE);
        assert_eq!(g.asks(), put(id::TRAVELLING_FAIR));
        g.step(DECK);
        assert_eq!(top(&g), Some(id::SILVER));
    }

    /// A Watchtower is not offered for a card another effect moved, and the other way round.
    #[test]
    fn a_watchtower_and_the_seal_move_a_card_once() {
        let mut g = Game::traits(&["Watchtower", "Village"], &["Way of the Seal"], &[]);
        g.arrange(P0, &[id::VILLAGE, id::WATCHTOWER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_SEAL));
        gain(&mut g, id::SILVER);
        g.step(card(id::WAY_OF_THE_SEAL));
        g.step(DECK);
        assert_eq!(top(&g), Some(id::SILVER));
        assert!(!matches!(g.asks(), Some((_, Asker::Card(_), _))), "{:?}", g.asks());
    }

    /// Ghost Town: nothing now; at the next turn a card and an Action. It is bought into the hand.
    #[test]
    fn ghost_town_draws_one_and_gives_an_action_next_turn() {
        let mut g = Game::new(&["Ghost Town"]);
        g.arrange(P0, &[id::GHOST_TOWN], &[id::COPPER; 5], &[id::SILVER; 9], &[]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.play(id::GHOST_TOWN);
        assert_eq!(g.turn().0, P1, "no other Night card");
        g.next_turn();
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (6, 2));
        let mut g = Game::new(&["Ghost Town"]);
        g.buy_phase(P0, &[id::GOLD]);
        g.step(card(id::GHOST_TOWN));
        assert_eq!(g.count(Loc::Hand(P0), id::GHOST_TOWN), 1);
    }

    const WATCHED: [CardId; 5] = [id::ESTATE, id::SILVER, id::GOLD, id::DUCHY, id::COPPER];

    /// P0 has played Night Watchman over `WATCHED`.
    fn watching() -> Game {
        let mut g = Game::new(&["Night Watchman"]);
        // A second one in hand, so that the turn does not end with the first.
        g.arrange(P0, &[id::NIGHT_WATCHMAN; 2], &WATCHED, &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.play(id::NIGHT_WATCHMAN);
        g
    }

    /// Night Watchman: five looked at, any discarded together, the rest back in the order chosen.
    #[test]
    fn night_watchman_discards_and_reorders() {
        let mut g = watching();
        assert_eq!(g.s.looked(P0), 5);
        g.step(card(id::ESTATE));
        // A set is picked in the order of its kinds: after the Duchy nothing more can be.
        g.step(card(id::DUCHY));
        g.step(card(id::COPPER));
        g.step(card(id::GOLD));
        assert_eq!([Loc::Discard(P0)].map(|at| g.size(at)), [2]);
        let deck: Vec<_> = (0..3).filter_map(|i| g.s.known_top(P0, i)).map(|k| g.s.id(k)).collect();
        assert_eq!(deck, [id::COPPER, id::GOLD, id::SILVER]);
    }

    /// The other player is told the number and the top card discarded, and nothing of the order.
    #[test]
    fn night_watchman_s_order_is_the_owner_s_alone() {
        let ends = [[id::GOLD, id::SILVER], [id::SILVER, id::GOLD]].map(|order| {
            let mut g = watching();
            g.step(card(id::ESTATE));
            g.step(card(id::DUCHY));
            g.step(card(order[0]));
            g
        });
        let [a, b] = ends.map(|g| g.s.observe(P1));
        assert!(a == b, "{:?}", difference(&a, &b));
    }

    fn difference(a: &Observation, b: &Observation) -> (String, String) {
        (format!("{a:?}"), format!("{b:?}"))
    }

    /// Tiara: a Buy, a Treasure played twice, and a gain offered to the deck.
    #[test]
    fn tiara_plays_a_treasure_twice() {
        let mut g = Game::new(&["Tiara"]);
        g.arrange(P0, &[id::TIARA, id::GOLD], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::TIARA);
        g.play(id::GOLD);
        assert_eq!((g.coins(), g.buys()), (6, 2));
        gain(&mut g, id::SILVER);
        g.step(DECK);
        assert_eq!(top(&g), Some(id::SILVER));
    }

    /// Tiara by Tiara: two Treasures twice each, never one four times.
    #[test]
    fn a_tiara_played_twice_picks_two_treasures() {
        let mut g = Game::new(&["Tiara"]);
        g.arrange(P0, &[id::TIARA, id::TIARA, id::GOLD, id::SILVER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::TIARA);
        g.play(id::TIARA);
        g.play(id::GOLD);
        g.play(id::SILVER);
        assert_eq!((g.coins(), g.buys()), (10, 4), "three Buys of two Tiaras' plays");
    }

    /// In a possessed turn the buyer gains nothing, so nothing is asked, and the possessor's gain is
    /// not heard.
    #[test]
    fn a_possessed_buyer_gains_nothing_to_put_on_the_deck() {
        let mut g = Game::traits(&["Possession", "Village"], &["Travelling Fair"], &[]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::GOLD, id::GOLD], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Possessed);
        g.action_phase();
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P1, Phase::Buy);
        g.step(card(id::TRAVELLING_FAIR));
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1);
        assert!(!matches!(g.asks(), Some((_, Asker::Card(_), _))), "{:?}", g.asks());
    }

    /// Under a Throne Room the two plays are two registrations and two Boons.
    #[test]
    fn a_throne_room_s_tracker_registers_twice() {
        let mut g = Game::new(&["Tracker", "Throne Room"]);
        g.arrange(P0, &[id::THRONE_ROOM, id::TRACKER], &[id::COPPER; 5], &[], &[]);
        g.set_boons(&[id::THE_SEAS_GIFT, id::THE_FIELDS_GIFT], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.play(id::TRACKER);
        gain(&mut g, id::DUCHY);
        ask_order(&mut g);
        g.step(LEAVE);
        assert_eq!(g.asks(), put(id::TRACKER), "the second play's");
    }

    /// Night Watchman over a deck that must be shuffled, and with fewer than five cards in all.
    #[test]
    fn night_watchman_looks_at_what_there_is() {
        let mut g = Game::new(&["Night Watchman"]);
        g.arrange(P0, &[id::NIGHT_WATCHMAN], &[id::ESTATE], &[], &[id::GOLD, id::GOLD]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.play(id::NIGHT_WATCHMAN);
        assert_eq!(g.size(Loc::DeckTop(P0, 5)), 3);
    }

    /// A Tunnel Night Watchman discards asks after the discard, and its Gold is gained with the
    /// kept cards still to be put in order.
    #[test]
    fn night_watchman_discards_a_tunnel() {
        let mut g = Game::new(&["Night Watchman", "Tunnel"]);
        g.arrange(P0, &[id::NIGHT_WATCHMAN], &[id::TUNNEL, id::SILVER, id::COPPER], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.play(id::NIGHT_WATCHMAN);
        g.step(card(id::TUNNEL));
        g.close(id::NIGHT_WATCHMAN);
        assert!(g.legal().contains(&card(id::TUNNEL)), "{:?}", g.asks());
        g.play(id::TUNNEL);
        assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
    }

    /// P0 answers what is open, a "no" where there is one and a Royal Carriage called where it can
    /// be, and then gains a Duchy: how often `by` asks about it.
    fn asked_after(mut g: Game, by: CardId) -> u16 {
        while !matches!(g.asks(), Some((_, Asker::Turn(_), 0))) {
            let legal = g.legal();
            let calls = legal.iter().find(|&&c| c == card(id::ROYAL_CARRIAGE));
            let stops = legal.iter().find(|&&c| c == Choice::Stop);
            g.step(*calls.or(stops).unwrap_or(&legal[0]));
        }
        gain(&mut g, id::DUCHY);
        let mut asked = 0;
        loop {
            ask_order(&mut g);
            if g.asks() != put(by) {
                return asked;
            }
            asked += 1;
            g.step(LEAVE);
        }
    }

    /// Tracker by each card that can play it: every play registers once.
    #[test]
    fn each_way_of_playing_tracker_registers_once_a_play() {
        for &host in Host::of(id::TRACKER) {
            assert_eq!(asked_after(hosted(host, id::TRACKER, &[], &[]), id::TRACKER), host.plays(), "{host:?}");
        }
    }

    /// A Village that Way of the Mouse makes a Tracker: the coin, the Boon and the effect.
    #[test]
    fn way_of_the_mouse_plays_a_tracker() {
        let mut g = Game::mouse(&["Village"], "Tracker", Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.coins(), g.actions()), (2, 1));
        assert_eq!(asked_after(g, id::TRACKER), 1);
    }

    /// Nothing to gain, to look at or to play: the rest of the card happens and nothing is asked.
    #[test]
    fn with_nothing_there_nothing_is_asked() {
        let asks_nothing = |g: &Game| assert!(!matches!(g.asks(), Some((_, Asker::Card(_), _))), "{:?}", g.asks());
        let mut g = Game::new(&["Tracker", "Ghost Town"]);
        g.arrange(P0, &[id::TRACKER], &[id::COPPER; 5], &[], &[]);
        g.set_boons(&[id::THE_MOUNTAINS_GIFT], &[]);
        for c in [id::SILVER, id::GHOST_TOWN] {
            g.drain(c, g.count(Loc::Supply, c));
        }
        g.action_phase();
        g.play(id::TRACKER);
        assert_eq!(g.coins(), 1);
        asks_nothing(&g);
        gain(&mut g, id::GHOST_TOWN);
        assert_eq!(g.size(Loc::Hand(P0)), 0);
        asks_nothing(&g);

        let mut g = Game::new(&["Night Watchman"]);
        g.arrange(P0, &[id::NIGHT_WATCHMAN; 2], &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.play(id::NIGHT_WATCHMAN);
        asks_nothing(&g);

        let mut g = Game::new(&["Tiara"]);
        g.arrange(P0, &[id::TIARA, id::ESTATE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::TIARA);
        assert_eq!(g.buys(), 2);
        asks_nothing(&g);
    }

    /// Complete games of pool 75 with the record beside them.
    #[test]
    fn games_with_these_cards_pass_the_record() {
        use crate::selfcheck::{run, Agent, Config, MOVED_B_POOL};
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 1500, seed: 75, agent, turn_cap: 400, pool: &MOVED_B_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            assert!(r.moved_b.decked > 50 && r.moved_b.again > 0, "{:?}", r.moved_b);
        }
    }

    /// The record itself: a question beyond the effects that stand is reported.
    #[test]
    fn the_record_reports_a_question_too_many() {
        let mut g = Game::new(&["Tracker"]);
        g.arrange(P0, &[id::TRACKER], &[id::COPPER; 5], &[], &[]);
        g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
        g.action_phase();
        g.play(id::TRACKER);
        gain(&mut g, id::SILVER);
        let d = g.s.decision().expect("the yes or no");
        for (asked, too_many) in [(0, false), (1, true)] {
            // Another Silver, whose own question is still to come, does not take this one.
            let gain = |window, asked| super::Gain { by: P0, card: id::SILVER, window, asked, due: 1, piled: None };
            let open = vec![gain(0, 0), gain(1, asked), gain(2, 0)];
            let mut r = super::MovedBRecord { open, ..Default::default() };
            r.see(&g.s, d, LEAVE);
            assert_eq!(r.wrong.is_some(), too_many, "asked {asked} times before");
        }
    }

    /// A gain that is still on the discard pile at the next quiet decision, asked about less often
    /// than effects stand, is reported; one that has left the pile is not.
    #[test]
    fn the_record_reports_a_question_missing() {
        let mut g = Game::new(&["Tracker"]);
        g.arrange(P0, &[], &[id::COPPER; 5], &[], &[id::SILVER]);
        g.action_phase();
        for (asked, piled, missing) in [(0, 1, true), (1, 1, false), (0, 2, false)] {
            let open = vec![super::Gain { by: P0, card: id::SILVER, window: 1, asked, due: 1, piled: Some(piled) }];
            let mut r = super::MovedBRecord { open, ..Default::default() };
            assert_eq!(r.differs(&g.s, &g.s, &[]).is_some(), missing, "asked {asked}, {piled} on the pile");
        }
    }

    /// A turn that ends in the step leaves no gain unjudged; a copy that the Clean-up discards is not
    /// taken for the gained one, which had left the pile.
    #[test]
    fn the_record_reports_a_question_missing_when_the_turn_ends() {
        let cleaned = Entry::Moved { player: P0, verb: Verb::Cleanup, count: 1, cards: vec![], top: None };
        for (hand, pile, missing) in [(&[][..], &[id::SILVER][..], true), (&[id::SILVER][..], &[][..], false)] {
            let mut g = Game::new(&["Tracker"]);
            g.arrange(P0, hand, &[id::COPPER; 12], &[], pile);
            g.action_phase();
            let before = g.s;
            g.next_turn();
            let open = vec![super::Gain { by: P0, card: id::SILVER, window: 1, asked: 0, due: 1, piled: Some(1) }];
            let mut r = super::MovedBRecord { open, ..Default::default() };
            assert_eq!(r.differs(&before, &g.s, std::slice::from_ref(&cleaned)).is_some(), missing, "{hand:?}");
        }
    }

    /// Once no gain window is open a gain is judged, at whatever question: later another copy can
    /// leave the pile.
    #[test]
    fn the_record_reports_a_question_missing_once_the_window_is_gone() {
        let mut g = Game::new(&["Tracker", "Chapel"]);
        g.arrange(P0, &[id::CHAPEL, id::ESTATE, id::COPPER], &[id::COPPER; 5], &[], &[id::SILVER]);
        g.action_phase();
        g.play(id::CHAPEL);
        assert!(matches!(g.asks(), Some((_, Asker::Card(_), _))), "{:?}", g.asks());
        let open = vec![super::Gain { by: P0, card: id::SILVER, window: 1, asked: 0, due: 1, piled: Some(1) }];
        let mut r = super::MovedBRecord { open, ..Default::default() };
        assert!(r.differs(&g.s, &g.s, &[]).is_some());
    }

    /// Q-0541: a Watchtower that "puts on the deck" a card gained there moves nothing, so the other
    /// effects may still ask; its trash ends that.
    #[test]
    fn the_record_keeps_a_gain_a_watchtower_leaves_in_place() {
        let mut g = Game::new(&["Watchtower"]);
        g.arrange(P0, &[id::WATCHTOWER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.run_steps(&[Step::Gain {
            player: P0,
            card: g.slot(id::SILVER),
            to: GainTo::DeckTop,
            own: true,
            bought: false,
        }]);
        g.step(card(id::WATCHTOWER));
        let d = g.s.decision().expect("trash or deck");
        for (answer, kept) in [(DECK, 1), (LEAVE, 0)] {
            let open = vec![super::Gain { by: P0, card: id::SILVER, window: 1, asked: 0, due: 1, piled: None }];
            let mut r = super::MovedBRecord { open, ..Default::default() };
            r.see(&g.s, d, answer);
            r.differs(&g.s, &g.s, &[]);
            assert_eq!(r.open.len(), kept, "{answer:?}");
        }
    }
}
