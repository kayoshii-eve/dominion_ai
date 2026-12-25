//! The self-check's record of the attack of the Knights (`docs/rules/cards/dark_ages.md`): of the
//! cards each attack shows, the one that goes to the trash, the ones discarded, and the Knight played
//! that goes with a Knight. Read from the public log; how many attacks there are comes from the
//! engine's attack loop, which no card writes.

use crate::decision::{Asker, Choice};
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
    /// The Sir Vanders trashed less the Golds gained since the last settling: each brings its player
    /// one, in a possessed turn the possessor.
    golds: i64,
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

    /// The first difference after the step from `before` to `s`, whose acts are `log`, with their
    /// `causes` (`Beside`).
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        hits: &[(CardId, Player, bool)],
        (log, causes): (&[Entry], &[Option<CardId>]),
    ) -> Option<String> {
        for &(card, _, has) in hits {
            if KNIGHTS.contains(&card) {
                self.hits += 1;
                self.sure += u32::from(has);
            }
        }
        let mut wrong = own_parts_differ(before, s);
        for e in log {
            wrong = wrong.or(self.read(before, e));
            if let Entry::Moved { verb, cards, .. } = e {
                let of = |c: CardId| cards.iter().filter(|&&k| k == c).count() as i64;
                self.golds += match verb {
                    Verb::Trash | Verb::TrashThis | Verb::TrashTogether | Verb::TrashFromDeck => of(id::SIR_VANDER),
                    Verb::Gain => -of(id::GOLD),
                    _ => 0,
                };
            }
        }
        let wrong = wrong.or_else(|| self.hand_differs(before, s, log, causes));
        let quiet =
            s.decision().is_none_or(|d| matches!(d.kind, k if k.step == 0 && matches!(k.asker, Asker::Turn(_))));
        if wrong.is_some() || !quiet {
            return wrong;
        }
        let wrong = self.close();
        let KnightRecord { sure, hits, shows, short, gone, golds, .. } = std::mem::take(self);
        self.gone = gone;
        if golds > 0 && s.slot_of(id::GOLD).is_some_and(|k| s.count(Loc::Supply, k) > 0) {
            return wrong.or(Some(format!("{golds} Sir Vanders trashed brought no Gold")));
        }
        let more = |p: Player| before.turn_player() == p.other() && s.size(Loc::Deck(p)) > 0;
        if short && super::turn_goes_on(before, s) && [Player::P0, Player::P1].into_iter().any(more) {
            return wrong.or(Some("a Knight shows one card of a deck that has more".to_string()));
        }
        let right = (sure..=hits).contains(&shows);
        wrong.or_else(|| {
            (!right).then(|| format!("{hits} attacks of Knights, {sure} on a deck, showed cards {shows} times"))
        })
    }

    /// Sir Michael's victim holds three cards when the cards of the attack are shown, or the fewer
    /// they had: less the one Sewers trashed from it in the step, for the card an attack before this
    /// one trashed, and the Reaction discarded at the play (Beggar). What it sets off may draw them more, or a Market Square leave the hand.
    fn hand_differs(&self, before: &State, s: &State, log: &[Entry], causes: &[Option<CardId>]) -> Option<String> {
        let fight = self.fight.as_ref().filter(|f| f.card == id::SIR_MICHAEL)?;
        let victim = fight.attacker.other();
        let did = |v: Verb| {
            log.iter().any(|e| matches!(e, Entry::Moved { player, verb, .. } if (*player, *verb) == (victim, v)))
        };
        let moved = did(Verb::Draw) || s.slot_of(id::MARKET_SQUARE).is_some() || !super::turn_goes_on(before, s);
        if !did(Verb::RevealTop) || moved {
            return None;
        }
        // The discard of the attack itself is `DiscardTogether`.
        let gone = |(e, by): &(&Entry, &Option<CardId>)| {
            matches!(e, Entry::Moved { player, verb, .. }
                if *player == victim && (**by == Some(id::SEWERS) || *verb == Verb::Discard))
        };
        let [had, has] = [before, s].map(|s| s.size(Loc::Hand(victim)));
        let had = had - log.iter().zip(causes).filter(gone).count() as u16;
        (has != had.min(3)).then(|| format!("Sir Michael leaves {has} cards in a hand of {had}"))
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
                        // Whether a Procession was to trash it is for `AgainRecord` to say.
                        let due = due || before.slot_of(id::PROCESSION).is_some();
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

/// Dame Natalie offers the cards of the Supply that cost up to three, and no other.
fn own_parts_differ(before: &State, s: &State) -> Option<String> {
    s.decision().filter(|d| (d.kind.asker, d.kind.step) == (Asker::Card(id::DAME_NATALIE), 2))?;
    let due = super::allies::piles(s, |k| s.cost_of(k).le(Cost::coins(3)));
    let legal = s.legal();
    let offers = |c: &CardId| legal.contains(Choice::Card(*c));
    let has = legal.as_slice().iter().filter(|c| matches!(c, Choice::Card(_))).count();
    (super::turn_goes_on(before, s) && (has != due.len() || !due.iter().all(offers)))
        .then(|| format!("Dame Natalie offers {legal:?}, due {due:?}"))
}

/// Each Cultist that reaches a player gives them the Ruins on top at once, while there is one.
/// `hits`: the attacks of the step from `before` to `s`, by the engine's attack loop.
pub(super) fn ruins_differ(
    before: &State,
    s: &State,
    hits: &[(CardId, Player, bool)],
    log: &[Entry],
) -> Option<String> {
    let victim = hits.iter().find(|h| h.0 == id::CULTIST)?.1;
    let reached = hits.iter().filter(|h| (h.0, h.1) == (id::CULTIST, victim)).count();
    let due = reached.min(usize::from(super::columns::left_in_pile(before, id::ABANDONED_MINE)));
    let ruins = |e: &Entry| match e {
        Entry::Moved { player, verb: Verb::Gain, cards, .. } if *player == victim => {
            cards.iter().filter(|&&c| info(c).types.has(Types::RUINS)).count()
        }
        _ => 0,
    };
    let got: usize = log.iter().map(ruins).sum();
    (got < due || got > due && super::turn_goes_on(before, s))
        .then(|| format!("{reached} Cultists reached {victim:?}, who gained {got} Ruins, {due} due"))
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
        r.differs(&g.s, &g.s, &vec![(M, P1, true); hits], (&log, &vec![None; log.len()]))
    }

    /// A Ruins not given and one given twice; with the pile empty none is due.
    #[test]
    fn the_ruins_of_a_cultist_are_counted() {
        let mut g = Game::new(&["Cultist"]);
        g.action_phase();
        let gain = moved(P1, Verb::Gain, &[id::SURVIVORS]);
        let said = |g: &Game, log: &[Entry]| ruins_differ(&g.s, &g.s, &[(id::CULTIST, P1, true)], log);
        assert_eq!(said(&g, &[gain.clone()]), None);
        assert!(said(&g, &[]).is_some() && said(&g, &[gain.clone(), gain]).is_some());
        while let Some(k) = g.s.top_ruins() {
            g.drain(g.s.id(k), 1);
        }
        assert_eq!(said(&g, &[]), None);
    }

    /// A Sir Vander trashed brings one Gold, before the attack is settled.
    #[test]
    fn the_gold_of_a_sir_vander_is_counted() {
        let acts = [
            moved(P1, Verb::RevealTop, &[id::COPPER, id::SIR_VANDER]),
            moved(P1, Verb::Trash, &[id::SIR_VANDER]),
            moved(P1, Verb::Gain, &[id::GOLD]),
            moved(P1, Verb::DiscardAside, &[id::COPPER]),
            moved(P0, Verb::TrashThis, &[M]),
        ];
        assert_eq!(said(Play::Entered, 1, &acts), None);
        assert!(said(Play::Entered, 1, &[&acts[..2], &acts[3..]].concat()).is_some());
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
