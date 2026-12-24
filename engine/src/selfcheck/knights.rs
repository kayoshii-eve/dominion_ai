//! The self-check's record of the attack of the Knights (`docs/rules/cards/dark_ages.md`): of the
//! cards each attack shows, the one that goes to the trash, the ones discarded, and the Knight played
//! that goes with a Knight. Read from the public log; how many attacks there are comes from the
//! engine's attack loop, which no card writes.

use crate::decision::Asker;
use crate::ids::{id, info, CardId, Cost, Player, Types};
use crate::state::State;
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

pub(super) const KNIGHTS: [CardId; 10] = [
    id::DAME_ANNA,
    id::DAME_JOSEPHINE,
    id::DAME_MOLLY,
    id::DAME_NATALIE,
    id::DAME_SYLVIA,
    id::SIR_BAILEY,
    id::SIR_DESTRY,
    id::SIR_MARTIN,
    id::SIR_MICHAEL,
    id::SIR_VANDER,
];

/// The cards one attack showed, and what became of them.
#[derive(Clone, Debug, Default)]
struct Shown {
    cards: Vec<CardId>,
    /// Those of them that cost three to six coins and nothing else.
    fit: Vec<CardId>,
    trashed: Vec<CardId>,
    discarded: Vec<CardId>,
}

impl Shown {
    /// The card that went to the trash, or what is wrong.
    fn settle(self) -> Result<Option<CardId>, String> {
        let Shown { cards, fit, trashed, discarded } = &self;
        let mut rest = cards.clone();
        for c in discarded {
            match rest.iter().position(|r| r == c) {
                Some(i) => drop(rest.remove(i)),
                None => return Err(format!("a Knight discards {} out of {cards:?}", c.name())),
            }
        }
        let right = match rest[..] {
            [] => fit.is_empty(),
            [c] => fit.contains(&c) && trashed.contains(&c),
            _ => false,
        };
        if !right {
            return Err(format!("a Knight shows {cards:?}, trashes {trashed:?} and discards {discarded:?}"));
        }
        Ok(rest.first().copied())
    }
}

/// The latest play of a Knight.
#[derive(Clone, Debug)]
struct Fight {
    attacker: Player,
    card: CardId,
    /// The card played is in play: not one played where it lies, nor one trashed since.
    here: bool,
    shown: Option<Shown>,
    /// It trashed a Knight and has to go.
    due: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct KnightRecord {
    fight: Option<Fight>,
    /// The attacks that reached a player since the last settling: with cards to show, and in all.
    /// What Sir Michael's victim discards is there to show too.
    sure: u32,
    hits: u32,
    shows: u32,
    /// One of them showed a single card and trashed none: the victim had no other.
    short: bool,
    /// The Knights each player lost from play to a Knight, until `take_gone`.
    gone: [u64; Player::COUNT],
}

impl KnightRecord {
    pub(super) fn of(s: &State) -> Option<KnightRecord> {
        s.slot_of(KNIGHTS[0]).map(|_| KnightRecord::default())
    }

    /// The Knights each player has lost from play since the last call.
    pub(super) fn take_gone(&mut self) -> [u64; Player::COUNT] {
        std::mem::take(&mut self.gone)
    }

    /// The cards shown so far have gone where they go.
    fn settle(&mut self) -> Option<String> {
        let fight = self.fight.as_mut()?;
        if let Some(shown) = fight.shown.take() {
            self.short |= shown.cards.len() < 2 && shown.trashed.is_empty();
            match shown.settle() {
                Ok(card) => {
                    fight.due |= fight.here && card.is_some_and(|c| info(c).types.has(Types::KNIGHT));
                }
                Err(wrong) => return Some(wrong),
            }
        }
        None
    }

    /// The attack is over: the Knight played is gone if it had to go.
    fn close(&mut self) -> Option<String> {
        let wrong = self.settle();
        let left = self.fight.as_ref().filter(|f| f.due);
        wrong.or_else(|| left.map(|f| format!("{} trashed a Knight and stays in play", f.card.name())))
    }

    /// The first difference after the step from `before` to `s`, whose acts are `log`.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        hits: &[(CardId, Player, bool)],
        log: &[Entry],
    ) -> Option<String> {
        for &(card, _, has) in hits {
            if KNIGHTS.contains(&card) {
                self.hits += 1;
                self.sure += u32::from(has);
            }
        }
        let mut wrong = None;
        for e in log {
            wrong = wrong.or(self.read(before, e));
        }
        let quiet =
            s.decision().is_none_or(|d| matches!(d.kind, k if k.step == 0 && matches!(k.asker, Asker::Turn(_))));
        if wrong.is_some() || !quiet {
            return wrong;
        }
        let wrong = self.close();
        let KnightRecord { sure, hits, shows, short, gone, .. } = std::mem::take(self);
        self.gone = gone;
        let more = |p: Player| before.turn_player() == p.other() && s.size(Loc::Deck(p)) > 0;
        if short && super::turn_goes_on(before, s) && [Player::P0, Player::P1].into_iter().any(more) {
            return wrong.or(Some("a Knight shows one card of a deck that has more".to_string()));
        }
        let right = (sure..=hits).contains(&shows);
        wrong.or_else(|| {
            (!right).then(|| format!("{hits} attacks of Knights, {sure} on a deck, showed cards {shows} times"))
        })
    }

    fn read(&mut self, before: &State, e: &Entry) -> Option<String> {
        match e {
            Entry::Played { player, card, how } => {
                let wrong = self.close();
                let last = self.fight.take();
                // Played again, it is in play unless it was trashed.
                let here = match how {
                    Play::Entered => true,
                    Play::Again => last.is_none_or(|f| f.card != *card || f.here),
                    Play::Supply | Play::Aside => false,
                };
                if KNIGHTS.contains(card) {
                    self.fight = Some(Fight { attacker: *player, card: *card, here, shown: None, due: false });
                }
                return wrong;
            }
            Entry::Moved { player, verb, cards, .. } => {
                let fight = self.fight.as_mut()?;
                match verb {
                    Verb::RevealTop if *player != fight.attacker => {
                        let cost = |c: CardId| before.slot_of(c).map_or(Cost::default(), |k| before.cost_of(k));
                        let fits =
                            |c: &CardId| (3..=6).contains(&cost(*c).coins) && cost(*c) == Cost::coins(cost(*c).coins);
                        let fit: Vec<_> = cards.iter().copied().filter(fits).collect();
                        // The log has an entry for each card shown.
                        let open = |s: &&mut Shown| s.cards.len() < 2 && s.trashed.is_empty() && s.discarded.is_empty();
                        if let Some(shown) = fight.shown.as_mut().filter(open) {
                            shown.cards.extend_from_slice(cards);
                            shown.fit.extend(fit);
                            return None;
                        }
                        // Followed twice (Reckless), the play has one entry and two attacks.
                        let wrong = self.close();
                        self.shows += 1;
                        if let Some(fight) = &mut self.fight {
                            fight.due = false;
                            fight.shown = Some(Shown { cards: cards.clone(), fit, ..Shown::default() });
                        }
                        return wrong;
                    }
                    Verb::Trash if *player != fight.attacker => {
                        if let Some(shown) = &mut fight.shown {
                            shown.trashed.extend_from_slice(cards);
                        }
                    }
                    Verb::DiscardAside if *player != fight.attacker => {
                        if let Some(shown) = &mut fight.shown {
                            shown.discarded.extend_from_slice(cards);
                        }
                    }
                    Verb::TrashThis if *player == fight.attacker && cards.contains(&fight.card) => {
                        let wrong = self.settle();
                        let fight = self.fight.as_mut()?;
                        let due = std::mem::take(&mut fight.due);
                        fight.here = false;
                        self.gone[player.index()] += u64::from(due);
                        let name = fight.card.name();
                        return wrong.or_else(|| (!due).then(|| format!("{name} is trashed and trashed no Knight")));
                    }
                    // A Way took it out of play.
                    Verb::LeavePlay if *player == fight.attacker && cards.contains(&fight.card) => fight.here = false,
                    _ => {}
                }
            }
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::kit::*;

    const M: CardId = id::DAME_MOLLY;

    fn moved(player: Player, verb: Verb, cards: &[CardId]) -> Entry {
        Entry::Moved { player, verb, count: cards.len() as u16, cards: cards.to_vec(), top: None }
    }

    /// What the record says of a play of a Knight by P0 whose acts are `acts`, `hits` attacks made.
    fn said(how: Play, hits: usize, acts: &[Entry]) -> Option<String> {
        let mut g = Game::new(&["Dame Anna"]);
        g.action_phase();
        let mut r = KnightRecord::of(&g.s).expect("a game with Knights");
        let log = [&[Entry::Played { player: P0, card: M, how }], acts].concat();
        r.differs(&g.s, &g.s, &vec![(M, P1, true); hits], &log)
    }

    #[test]
    fn the_record_passes_what_the_rules_say() {
        let gold = [
            moved(P1, Verb::RevealTop, &[id::COPPER]),
            moved(P1, Verb::RevealTop, &[id::GOLD]),
            moved(P1, Verb::Trash, &[id::GOLD]),
            moved(P1, Verb::DiscardAside, &[id::COPPER]),
        ];
        let knight = [
            moved(P1, Verb::RevealTop, &[id::COPPER, id::SIR_DESTRY]),
            moved(P1, Verb::Trash, &[id::SIR_DESTRY]),
            moved(P1, Verb::DiscardAside, &[id::COPPER]),
        ];
        let gone = moved(P0, Verb::TrashThis, &[M]);
        assert_eq!(said(Play::Entered, 1, &gold), None);
        assert_eq!(said(Play::Entered, 1, &[&knight[..], &[gone.clone()]].concat()), None);
        assert_eq!(said(Play::Supply, 1, &knight), None);
        assert_eq!(said(Play::Entered, 2, &[&knight[..], &[gone], &knight].concat()), None);
    }

    /// An effect that does not happen, and one that happens twice.
    #[test]
    fn the_record_reports_what_is_missing_and_what_is_doubled() {
        let show = moved(P1, Verb::RevealTop, &[id::COPPER, id::SIR_DESTRY]);
        let trash = moved(P1, Verb::Trash, &[id::SIR_DESTRY]);
        let rest = moved(P1, Verb::DiscardAside, &[id::COPPER]);
        let both = moved(P1, Verb::DiscardAside, &[id::COPPER, id::SIR_DESTRY]);
        let gone = moved(P0, Verb::TrashThis, &[M]);
        let of = |acts: &[&Entry]| said(Play::Entered, 1, &acts.iter().map(|&e| e.clone()).collect::<Vec<_>>());
        assert_eq!(of(&[&show, &trash, &rest, &gone]), None);
        assert!(of(&[]).is_some(), "nothing is shown");
        let one = moved(P1, Verb::RevealTop, &[id::COPPER]);
        assert!(of(&[&one, &rest]).is_some(), "one card is shown of a deck of five");
        assert!(of(&[&one, &one, &one, &both]).is_some(), "three are shown");
        assert!(of(&[&show, &both]).is_some(), "nothing is trashed");
        assert!(of(&[&show, &trash, &gone]).is_some(), "the rest is not discarded");
        assert!(of(&[&show, &trash, &rest]).is_some(), "the Knight stays");
        assert!(of(&[&show, &trash, &gone, &rest]).is_some(), "the Knight goes before the rest");
        assert!(of(&[&show, &trash, &rest, &gone, &gone]).is_some(), "it goes twice");
        assert!(of(&[&show, &trash, &rest, &gone, &show, &trash, &rest]).is_some(), "one attack shows twice");
    }
}
