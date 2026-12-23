//! The tokens a player spends or draws through, counted from the choices and the public log,
//! apart from the engine's counters: the Coffers and Villagers each player holds are those
//! given less those spent, a spent one is a coin or an Action, and the -1 Card token lies where
//! Relic put it until its player draws, and takes one card of the next hand. The -1 coin token
//! lies where Ball put it until its player gets coins: a Coffers or a basic Treasure takes it, a
//! purchase does not, and no other player's step does (`docs/rules/cards/renaissance.md`,
//! `adventures.md`).

use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, Player};
use crate::state::State;
use crate::turn::{Phase, TurnKind};
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

use super::{has_landscape, reckless_pile, TrashRecord};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct TokenRecord {
    /// Acting Troupes of the Reckless pile that trashed themselves.
    pub(super) reckless_gone: u64,
    coffers: [i64; Player::COUNT],
    villagers: [i64; Player::COUNT],
    /// Who holds the -1 Card token.
    card: [bool; Player::COUNT],
    /// Who holds the -1 coin token.
    coin: [bool; Player::COUNT],
    /// A Relic was played at this player, who has not got its token yet.
    attacked: Option<Player>,
    /// The Coffers and Villagers the latest play of the log gave, which a Way used instead takes
    /// back.
    latest: Option<(Player, i64, i64)>,
}

fn held(s: &State, at: [Loc; 2]) -> u16 {
    s.size(at[0]) + s.size(at[1])
}

impl TokenRecord {
    pub(super) fn of(s: &State) -> TokenRecord {
        let start = i64::from(s.slot_of(id::BAKER).is_some());
        TokenRecord { coffers: [start; Player::COUNT], ..TokenRecord::default() }
    }

    /// Whether a game of `s` can hold a token, and so needs the log's moves.
    pub(super) fn reads_moves(s: &State) -> bool {
        [id::BAKER, id::DUCAT, id::RELIC, id::ACTING_TROUPE].into_iter().any(|c| s.slot_of(c).is_some())
            || has_landscape(s, id::BALL)
    }

    /// The first difference after the choice `c` of `d`, made in `before`, led to `s`.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        log: &[Entry],
        trashes: &mut TrashRecord,
    ) -> Option<String> {
        let turn = before.turn.player;
        let t = turn.index();
        let (had_card, had_coin) = (self.card, self.coin);
        // A token move can leave nothing else to choose, and the step then ends the turn (A1).
        if c.is_token_move(d.kind) && c != Choice::PAY_DEBT {
            let less = u16::from(self.coin[t] && c == Choice::SPEND_COFFERS);
            let (coins, actions) = (before.turn.coins, before.turn.actions);
            let (got, want) = if c == Choice::SPEND_COFFERS {
                self.coffers[t] -= 1;
                ((s.turn.coins, s.turn.actions), (coins + 1 - less, actions))
            } else {
                self.villagers[t] -= 1;
                ((s.turn.coins, s.turn.actions), (coins, actions + 1))
            };
            if s.decision() == Some(d) && got != want {
                return Some(format!("{c:?} left {got:?} coins and Actions, {want:?} due"));
            }
        }
        if let (Asker::Turn(_), 2, Choice::Card(way)) = (d.kind.asker, d.kind.step, c) {
            if way != id::WAY_OF_THE_MOUSE {
                self.take_back();
            }
        }
        if c == Choice::Card(id::MOAT) && self.attacked == Some(d.subject) {
            self.attacked = None;
        }
        let buys = d.kind.asker == Asker::Turn(Phase::Buy) && d.kind.step == 0;
        let mut coins_got = c == Choice::SPEND_COFFERS;
        if buys && c == Choice::Card(id::BALL) {
            self.coin[t] = true;
        }
        let mut drew = [false; Player::COUNT];
        for e in log {
            match *e {
                Entry::Played { player, card, how } => {
                    if how == Play::Aside {
                        self.take_back();
                    }
                    self.latest = None;
                    let follows = 1 + i64::from(reckless_pile(s) == Some(card));
                    let (coffers, villagers) = match card {
                        id::BAKER | id::DUCAT => (follows, 0),
                        id::ACTING_TROUPE => (0, 4 * follows),
                        _ => (0, 0),
                    };
                    if (coffers, villagers) != (0, 0) {
                        self.coffers[player.index()] += coffers;
                        self.villagers[player.index()] += villagers;
                        self.latest = Some((player, coffers, villagers));
                    }
                    coins_got |= player == turn && [id::COPPER, id::SILVER, id::GOLD].contains(&card);
                    if card == id::RELIC {
                        self.attacked = Some(player.other());
                    }
                }
                Entry::Moved { player, verb: Verb::Draw, count, .. } if count > 0 => drew[player.index()] = true,
                // Acting Troupe's trash is no choice.
                Entry::Moved { player, verb: Verb::TrashThis, ref cards, .. } if cards.contains(&id::ACTING_TROUPE) => {
                    trashes.by[player.index()] += 1;
                    self.reckless_gone += u64::from(reckless_pile(s) == Some(id::ACTING_TROUPE));
                    let possessed = before.turn.kind == TurnKind::Possessed && before.turn.player == player;
                    trashes.possessed += u64::from(possessed);
                }
                _ => {}
            }
        }
        // The turn ended at a Buy or Night decision: what its player then holds is the next hand.
        let ended = c == Choice::Stop
            && matches!(d.kind.asker, Asker::Turn(Phase::Buy | Phase::Night))
            && d.kind.step == 0
            && s.turn.number != before.turn.number
            && s.turn.player != turn;
        if ended {
            let due = u16::from(before.turn.cleanup_draw - u8::from(self.card[t]));
            let hand = s.size(Loc::Hand(turn));
            let enough = held(s, [Loc::Deck(turn), Loc::Discard(turn)]) > 0;
            // The River's Gift and Way of the Squirrel draw after the next hand.
            let more = s.slot_of(id::DRUID).is_some() || has_landscape(s, id::WAY_OF_THE_SQUIRREL);
            if (hand > due && !more) || (enough && hand < due) {
                return Some(format!("{turn:?} drew a next hand of {hand} cards, {due} due"));
            }
        }
        for p in [Player::P0, Player::P1] {
            let i = p.index();
            // With no card to draw the token goes at a draw the log does not show (Q-0100).
            let nothing = [before, s].into_iter().any(|x| held(x, [Loc::Deck(p), Loc::Discard(p)]) == 0);
            if drew[i] || (ended && p == turn) || (nothing && !s.has_minus_card(p)) {
                self.card[i] = false;
            }
        }
        if let Some(victim) = self.attacked {
            if s.decision().is_none_or(|d| d.subject != victim) {
                self.card[victim.index()] = true;
                self.attacked = None;
            }
        }
        // Coins also come from cards and waiting effects this record does not count, and a draw of
        // one card under the -1 Card token draws nothing the log shows: a token held before the
        // step may go at any step but a purchase.
        if coins_got || (had_coin[t] && !buys && !s.has_minus_coin(turn)) {
            self.coin[t] = false;
        }
        for p in [Player::P0, Player::P1] {
            if had_card[p.index()] && !buys && !s.has_minus_card(p) {
                self.card[p.index()] = false;
            }
        }
        // A play that has not run out (a Way still asked, a second time to follow) has not given
        // all it gives.
        if s.decision().is_some_and(|d| !matches!(d.kind.asker, Asker::Turn(_)) || d.kind.step != 0) {
            return None;
        }
        for p in [Player::P0, Player::P1] {
            let i = p.index();
            let has = (i64::from(s.coffers(p)), i64::from(s.villagers(p)), s.has_minus_card(p), s.has_minus_coin(p));
            let want = (self.coffers[i], self.villagers[i], self.card[i], self.coin[i]);
            if has != want {
                return Some(format!("{p:?} holds {has:?} Coffers, Villagers, -1 Card and -1 coin, {want:?} due"));
            }
        }
        None
    }

    fn take_back(&mut self) {
        self.attacked = None;
        if let Some((p, coffers, villagers)) = self.latest.take() {
            self.coffers[p.index()] -= coffers;
            self.villagers[p.index()] -= villagers;
        }
    }
}
