//! What the Prosperity cards give, recounted from the choices, the public log and the states
//! around each step, apart from the cards' code: the victory tokens of Monument and Bishop, the
//! counters of the cards that count something, what Rabble's victim discards and puts back, and
//! the cost of what Expand, Forge and Anvil gain
//! (`docs/rules/cards/prosperity.md`).

use crate::decision::{Asker, Choice, Decision};
use crate::frame::Frame;
use crate::ids::{id, info, CardId, Cost, Player, Types};
use crate::state::State;
use crate::turn::{EngineFrame, Phase};
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

use super::{cards_due, coins_due, reckless_pile};

/// What the play in progress allows its gain to cost.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Gain {
    #[default]
    None,
    /// Expand or Anvil, before the card that opens the gain has moved.
    Waits(CardId),
    UpTo(Cost),
    /// Forge: the sum so far.
    Exactly(u8),
}

#[derive(Clone, Debug, Default)]
pub(super) struct ProsperityRecord {
    /// The victory tokens each player has from these cards.
    pub(super) tokens: [i64; Player::COUNT],
    /// The latest play of the log when it gave a token: a Way used instead takes it back.
    latest: Option<Player>,
    latest_tokens: i64,
    gain: Gain,
    /// The cards answered to the cards' own gains and not gained yet: the run loop can answer
    /// several in one step (a Forge under King's Court). A card a trash trigger gains in between
    /// (Hunting Grounds, Squire, Catacombs) is not held to the cost.
    chosen: Vec<CardId>,
    /// The latest play of the log was a Vault whose discard has not been seen.
    vault: bool,
    /// The turn `gain`, `vault` and `rabble` belong to: none of them outlives it.
    turn: u16,
    /// The latest play of the log was a Rabble, and its attack on each player.
    rabble: bool,
    revealed: [Revealed; Player::COUNT],
    /// Who bought Inheritance.
    heirs: [bool; Player::COUNT],
}

/// Rabble's attack on one player: what they revealed, what of it they discarded, and how many
/// cards went back on the deck.
#[derive(Clone, Debug, Default)]
struct Revealed {
    cards: Vec<CardId>,
    discarded: Vec<CardId>,
    back: usize,
}

impl Revealed {
    /// Once every card revealed has gone somewhere: the Actions and Treasures were discarded, and
    /// no other card. `heir`: the turn's player bought Inheritance, so an Estate is an Action
    /// (Dominion-Adventures-Rules p.14).
    fn done(&mut self, heir: bool) -> Option<String> {
        if self.cards.is_empty() || self.discarded.len() + self.back < self.cards.len() {
            return None;
        }
        let Revealed { cards, mut discarded, .. } = std::mem::take(self);
        let due = |c: &CardId| info(*c).types.has(Types::ACTION.with(Types::TREASURE)) || heir && *c == id::ESTATE;
        let mut want: Vec<_> = cards.iter().copied().filter(due).collect();
        want.sort_unstable_by_key(|c| c.name());
        discarded.sort_unstable_by_key(|c| c.name());
        (discarded != want).then(|| format!("Rabble: {cards:?} revealed, {discarded:?} discarded, {want:?} due"))
    }
}

/// The cards in `at` whose printed types have `t`.
fn printed(s: &State, at: Loc, t: Types) -> u16 {
    s.kinds.slots().filter(|&k| info(s.id(k)).types.has(t)).map(|k| u16::from(s.count(at, k))).sum()
}

/// The cost of `c` in `s`. The record asks for the state before a step: after it the next turn may
/// run, where a Highway no longer lowers a cost.
fn cost(s: &State, c: CardId) -> Cost {
    s.slot_of(c).map_or_else(Cost::default, |k| s.cost_of(k))
}

fn gives_tokens(c: CardId) -> bool {
    c == id::MONUMENT || c == id::BISHOP
}

impl ProsperityRecord {
    /// Whether a game of `s` needs the log's moves for this record.
    pub(super) fn reads_moves(s: &State) -> bool {
        [id::EXPAND, id::FORGE, id::ANVIL, id::VAULT, id::RABBLE].into_iter().any(|c| s.slot_of(c).is_some())
    }

    /// A choice and the types and cost of the card it names, as they were when it was asked: the card
    /// Bishop trashed gives a token for each two coins of its cost.
    pub(super) fn see(&mut self, d: Decision, c: Choice, named: Option<(Types, Cost)>) {
        // A plain Way plays no card the log would show: the play it takes the place of does nothing
        // of its own.
        if let (Asker::Turn(_), 2, Choice::Card(way)) = (d.kind.asker, d.kind.step, c) {
            if way != id::WAY_OF_THE_MOUSE {
                self.take_back();
                (self.gain, self.vault, self.rabble) = (Gain::None, false, false);
            }
        }
        if d.kind.asker == Asker::Turn(Phase::Buy) && c == Choice::Card(id::INHERITANCE) {
            self.heirs[d.subject.index()] = true;
        }
        if let (Asker::Card(id::EXPAND | id::ANVIL | id::FORGE), 1, Choice::Card(card)) = (d.kind.asker, d.kind.step, c)
        {
            self.chosen.push(card);
        }
        if let (Asker::Card(id::BISHOP), 0, Some((_, cost))) = (d.kind.asker, d.kind.step, named) {
            self.tokens[d.subject.index()] += i64::from(cost.coins / 2);
        }
    }

    /// The first difference of the step from `before` to `s`, taken at decision `d` with `c`.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        log: &[Entry],
    ) -> Option<String> {
        if matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0 || self.turn != before.turn.number {
            (self.gain, self.vault) = (Gain::None, false);
            (self.rabble, self.revealed) = (false, Default::default());
            self.turn = before.turn.number;
        }
        let mut wrong = None;
        for e in log {
            match *e {
                Entry::Played { player, card, how } => self.played(before, player, card, how),
                Entry::Moved { player, verb, count, ref cards, .. } => {
                    let paid = c == Choice::PAY_DEBT || c == Choice::SPEND_COFFERS;
                    wrong = wrong.or_else(|| self.moved(before, s, paid, player, verb, count, cards));
                }
                _ => {}
            }
        }
        // Vault's own discard is in the step that closes its player's pick.
        let pick = |d: Decision| d.kind.asker == Asker::Card(id::VAULT) && d.subject == before.turn.player;
        if pick(d) && !s.decision().is_some_and(pick) {
            self.vault = false;
        }
        wrong
            .or_else(|| self.gain_missing(before, s))
            .or_else(|| bank(before, s, d, c))
            .or_else(|| plain_plays(before, s, d, c, log))
    }

    /// The latest play used a Way: it did not follow its own instructions.
    fn take_back(&mut self) {
        if let Some(p) = self.latest.take() {
            self.tokens[p.index()] -= self.latest_tokens;
        }
    }

    fn played(&mut self, s: &State, player: Player, card: CardId, how: Play) {
        if how == Play::Aside {
            self.take_back();
        }
        self.latest = None;
        if gives_tokens(card) {
            let follows = 1 + i64::from(reckless_pile(s) == Some(card));
            self.tokens[player.index()] += follows;
            (self.latest, self.latest_tokens) = (Some(player), follows);
        }
        // Followed twice (Reckless), the second time has no entry of its own in the log.
        self.gain = match card {
            c if reckless_pile(s) == Some(c) => Gain::None,
            c if c == id::EXPAND || c == id::ANVIL => Gain::Waits(c),
            c if c == id::FORGE => Gain::Exactly(0),
            _ => Gain::None,
        };
        self.vault = card == id::VAULT;
        self.rabble = card == id::RABBLE;
    }

    /// A gain while one of these plays waits for it costs what the play allows; Vault's player
    /// gets a coin for each card discarded.
    #[allow(clippy::too_many_arguments)]
    fn moved(
        &mut self,
        before: &State,
        s: &State,
        paid: bool,
        player: Player,
        verb: Verb,
        count: u16,
        cards: &[CardId],
    ) -> Option<String> {
        if let Some(wrong) = self.rabbled(before.turn.player, player, verb, count, cards) {
            return Some(wrong);
        }
        match (self.gain, verb) {
            (Gain::Waits(by), Verb::Trash) if by == id::EXPAND => {
                let cap = cards.first().map_or_else(Cost::default, |&c| cost(before, c));
                self.gain = Gain::UpTo(cap.plus(3));
            }
            (Gain::Waits(by), Verb::Discard) if by == id::ANVIL => self.gain = Gain::UpTo(Cost::coins(4)),
            (Gain::Exactly(sum), Verb::TrashTogether) => {
                let trashed = cards.iter().fold(sum, |n, &c| n.saturating_add(cost(before, c).coins));
                self.gain = Gain::Exactly(trashed);
            }
            (Gain::UpTo(_) | Gain::Exactly(_), Verb::Gain)
                if cards.first().is_some_and(|c| self.chosen.contains(c)) =>
            {
                if let Some(i) = self.chosen.iter().position(|c| cards.first() == Some(c)) {
                    self.chosen.remove(i);
                }
                let allowed = std::mem::take(&mut self.gain);
                let got = cards.first().map_or_else(Cost::default, |&c| cost(before, c));
                let fits = match allowed {
                    Gain::UpTo(cap) => got.le(cap),
                    Gain::Exactly(n) => got == Cost::coins(n),
                    _ => true,
                };
                return (!fits).then(|| format!("{:?} was gained where {allowed:?} allows", cards));
            }
            _ => {}
        }
        // The counters are the turn's: a step that passed to a later turn says nothing of them.
        // A step that paid Debt or spent a Coffers also changed the coins.
        let same_turn = s.turn.number == before.turn.number && !paid;
        if self.vault && same_turn && verb == Verb::DiscardTogether && player == before.turn.player {
            self.vault = false;
            let got = s.turn.coins - before.turn.coins;
            let count = coins_due(before, count);
            return (got != count).then(|| format!("Vault gave {got} coins for {count} cards"));
        }
        None
    }

    fn rabbled(&mut self, turn: Player, player: Player, verb: Verb, count: u16, cards: &[CardId]) -> Option<String> {
        let heir = self.heirs[turn.index()];
        let shown = &mut self.revealed[player.index()];
        match verb {
            Verb::RevealTop if self.rabble => shown.cards.extend_from_slice(cards),
            // Famine discards from the group too: only what follows Rabble's reveal is its own.
            Verb::DiscardAside if !shown.cards.is_empty() => shown.discarded.extend_from_slice(cards),
            Verb::Topdeck | Verb::RevealTopdeck if !shown.cards.is_empty() => shown.back += usize::from(count),
            _ => return None,
        }
        shown.done(heir)
    }

    /// A gain is required while a pile has a card that fits.
    /// Read once the turn's own decision is back, when every play of it has resolved.
    fn gain_missing(&mut self, before: &State, s: &State) -> Option<String> {
        if !s.decision().is_some_and(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0) {
            return None;
        }
        // Every play has resolved: a pick that gained nothing matches no later gain.
        self.chosen.clear();
        let Gain::Exactly(n) = std::mem::take(&mut self.gain) else { return None };
        let fits = |k| s.in_supply(k) && s.count(Loc::Supply, k) > 0 && before.cost_of(k) == Cost::coins(n);
        let pile = s.kinds.slots().find(|&k| fits(k))?;
        Some(format!("Forge gained nothing with {} in the Supply", s.id(pile).name()))
    }
}

/// Bank is worth a coin for each Treasure in play, itself included.
fn bank(before: &State, s: &State, d: Decision, c: Choice) -> Option<String> {
    if d.kind.asker != Asker::Turn(Phase::Treasure)
        || c != Choice::Card(id::BANK)
        || s.turn.number != before.turn.number
    {
        return None;
    }
    let follows = 1 + u16::from(reckless_pile(before) == Some(id::BANK));
    let want = coins_due(before, follows * (1 + printed(before, Loc::InPlay(d.subject), Types::TREASURE)));
    let got = s.turn.coins - before.turn.coins;
    (got != want).then(|| format!("Bank gave {got} coins, the Treasures in play say {want}"))
}

/// The counters and the hand after a step that played, from the hand, one card that asks
/// nothing: once, or several times by the card that picked it.
fn plain_plays(before: &State, s: &State, d: Decision, c: Choice, log: &[Entry]) -> Option<String> {
    let Choice::Card(card) = c else { return None };
    let direct = d.kind.asker == Asker::Turn(Phase::Action) && d.kind.step == 0;
    let repeated = matches!(d.kind.asker, Asker::Card(by) if by == id::THRONE_ROOM || by == id::KINGS_COURT);
    let counted = [id::MONUMENT, id::WORKERS_VILLAGE, id::CITY, id::MAGNATE].contains(&card);
    // A turn that ends the game keeps its number after its Clean-up.
    let ended = s.turn.number != before.turn.number || s.status().over().is_some();
    // A Reckless card around the play (a Shop) follows its instructions again in the same step.
    let again = |f: &Frame| matches!(f, Frame::Engine(EngineFrame::Playing { follow, .. }) if *follow > 0);
    let around = before.stack.as_slice().iter().any(again);
    let twice = around || reckless_pile(before) == Some(card);
    if !(direct || repeated) || !counted || ended || twice || before.has_way() {
        return None;
    }
    let plays = log.iter().filter(|e| matches!(e, Entry::Played { .. }));
    let n = plays.clone().count() as i64;
    let same = plays.clone().all(|e| matches!(e, Entry::Played { card: c, .. } if *c == card));
    if n == 0 || !same || (card == id::MAGNATE && n > 1) {
        return None;
    }
    let p = d.subject;
    let size = |at| i64::from(before.size(at));
    let to_draw = size(Loc::Deck(p)) + size(Loc::Discard(p));
    let empty = before.empty_supply_piles();
    let (second, third) = (i64::from(empty >= 1), i64::from(empty >= 2));
    // Actions, Buys, coins, cards drawn.
    let [actions, buys, coins, drawn] = match card {
        x if x == id::MONUMENT => [0, 0, 2 * n, 0],
        x if x == id::WORKERS_VILLAGE => [2 * n, n, 0, n],
        x if x == id::CITY => [2 * n, n * third, n * third, n * (1 + second)],
        _ => [0, 0, 0, i64::from(printed(before, Loc::Hand(p), Types::TREASURE))],
    };
    let used = i64::from(direct);
    let drawn = i64::from(cards_due(before, p, &[], drawn as u16));
    let hand = size(Loc::Hand(p)) - 1 + drawn.min(to_draw);
    let want = [
        i64::from(before.turn.actions) - used + actions,
        i64::from(before.turn.buys) + buys,
        i64::from(before.turn.coins) + i64::from(coins_due(before, coins as u16)),
        hand,
    ];
    // A First Mate under the card that picked this one can end in the step too, and leaves the
    // stack: it draws up to six from what is left.
    let mates = |s: &State| {
        let mate = |f: &&Frame| matches!(f, Frame::Card(c) if c.card_id() == id::FIRST_MATE);
        s.stack.as_slice().iter().filter(mate).count()
    };
    let drew_up = mates(s) < mates(before);
    let six = if drew_up { hand.max(6.min(hand + to_draw - drawn.min(to_draw))) } else { hand };
    let got = [s.turn.actions.into(), s.turn.buys.into(), s.turn.coins.into(), i64::from(s.size(Loc::Hand(p)))];
    (got != want && got != [want[0], want[1], want[2], six])
        .then(|| format!("{}: Actions, Buys, coins, hand {got:?}, {want:?} by the card", card.name()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::kit::{card, Game, P0, P1};

    /// A wrong coin of Bank and a wrong counter of a card that asks nothing are each reported,
    /// and the engine's own step is not.
    #[test]
    fn the_prosperity_records_report_a_wrong_count() {
        let mut g = Game::new(&["Bank", "Monument"]);
        g.arrange(P0, &[id::MONUMENT, id::BANK], &[], &[], &[]);
        g.action_phase();
        let (before, d, c) = (g.s, g.s.decision().expect("an Action"), Choice::Card(id::MONUMENT));
        g.play(id::MONUMENT);
        let log = [Entry::Played { player: P0, card: id::MONUMENT, how: Play::Entered }];
        assert_eq!(plain_plays(&before, &g.s, d, c, &log), None);
        let mut wrong = g.s;
        wrong.turn.coins -= 1;
        assert!(plain_plays(&before, &wrong, d, c, &log).is_some_and(|m| m.contains("Monument")));

        g.until(P0, Phase::Treasure);
        let (before, d, c) = (g.s, g.s.decision().expect("a Treasure"), Choice::Card(id::BANK));
        g.play(id::BANK);
        assert_eq!(bank(&before, &g.s, d, c), None);
        let mut wrong = g.s;
        wrong.turn.coins += 1;
        assert!(bank(&before, &wrong, d, c).is_some_and(|m| m.contains("Bank gave")));
    }

    /// First Mate plays a King's Court on a Worker's Village and draws up to six in the same step:
    /// the hand may hold what the three plays draw, or six cards, and nothing between them.
    #[test]
    fn a_first_mate_that_draws_up_is_not_a_wrong_count() {
        let mut g = Game::new(&["First Mate", "King's Court", "Worker's Village"]);
        let hand = [id::FIRST_MATE, id::KINGS_COURT, id::WORKERS_VILLAGE, id::ESTATE];
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::FIRST_MATE);
        g.step(card(id::KINGS_COURT));
        let (before, d, c) = (g.s, g.s.decision().expect("King's Court's pick"), Choice::Card(id::WORKERS_VILLAGE));
        g.step(card(id::WORKERS_VILLAGE));
        assert_eq!(g.size(Loc::Hand(P0)), 6);
        let played = |how| Entry::Played { player: P0, card: id::WORKERS_VILLAGE, how };
        let log = [played(Play::Entered), played(Play::Again), played(Play::Again)];
        assert_eq!(plain_plays(&before, &g.s, d, c, &log), None);
        // Two plays draw two: with First Mate's four the hand is the same, but not the Actions.
        assert!(plain_plays(&before, &g.s, d, c, &log[..2]).is_some());
        g.arrange(P0, &[id::COPPER; 5], &[id::COPPER; 7], &[], &[]);
        assert!(plain_plays(&before, &g.s, d, c, &log).is_some_and(|m| m.contains("Worker's Village")));
    }

    /// With no First Mate, or with one that stays for another Throne Room, a hand of six is not
    /// what a Worker's Village leaves.
    #[test]
    fn six_cards_are_allowed_only_when_a_first_mate_left() {
        let piles = ["First Mate", "Throne Room", "Worker's Village"];
        for mate in [false, true] {
            let mut g = Game::new(&piles);
            let throne = [id::THRONE_ROOM, id::WORKERS_VILLAGE, id::ESTATE];
            let hand = [&[id::FIRST_MATE, id::THRONE_ROOM][..], &throne].concat();
            g.arrange(P0, &hand[usize::from(!mate)..], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            if mate {
                g.play(id::FIRST_MATE);
                g.step(card(id::THRONE_ROOM));
            } else {
                g.play(id::THRONE_ROOM);
            }
            let (before, d, c) = (g.s, g.s.decision().expect("the pick"), Choice::Card(id::WORKERS_VILLAGE));
            g.step(card(id::WORKERS_VILLAGE));
            let played = |how| Entry::Played { player: P0, card: id::WORKERS_VILLAGE, how };
            let log = [played(Play::Entered), played(Play::Again)];
            assert_eq!(plain_plays(&before, &g.s, d, c, &log), None, "{mate}");
            g.arrange(P0, &[id::COPPER; 6], &[id::COPPER; 6], &[], &[]);
            assert!(plain_plays(&before, &g.s, d, c, &log).is_some(), "{mate}");
        }
    }

    /// An Action or Treasure Rabble's victim keeps is reported, as is another card discarded.
    #[test]
    fn the_rabble_record_reports_a_wrong_discard() {
        let shown = [id::VILLAGE, id::ESTATE, id::SILVER];
        let two = vec![id::SILVER, id::VILLAGE];
        let cases = [(two.clone(), false, true), (vec![id::SILVER], false, false), (shown.to_vec(), false, false)];
        // Once the turn's player has Inheritance the Estate is an Action too.
        for (gone, heir, ok) in cases.into_iter().chain([(shown.to_vec(), true, true), (two, true, false)]) {
            let heirs = [heir, false];
            let mut r = ProsperityRecord { rabble: true, heirs, ..ProsperityRecord::default() };
            assert_eq!(r.rabbled(P0, P1, Verb::DiscardAside, 1, &[id::VILLAGE]), None, "Famine's");
            assert_eq!(r.rabbled(P0, P1, Verb::RevealTop, 3, &shown), None);
            let wrong = r.rabbled(P0, P1, Verb::DiscardAside, gone.len() as u16, &gone);
            let back = (shown.len() - gone.len()) as u16;
            let wrong = wrong.or_else(|| r.rabbled(P0, P1, Verb::Topdeck, back, &[]));
            assert_eq!(wrong.is_none(), ok, "{gone:?}: {wrong:?}");
        }
    }
}
