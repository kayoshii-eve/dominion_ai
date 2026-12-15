use crate::cards::*;
use crate::rng::Rng;

pub const PLAYERS: usize = 2;
pub const TURN_CAP: u16 = 500;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Card(u16);

impl Card {
    fn new(kind: Kind, serial: u8) -> Card {
        Card((kind as u16) << 8 | serial as u16)
    }

    pub fn kind(self) -> Kind {
        (self.0 >> 8) as Kind
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    End,
    Play(Kind),
    Buy(Kind),
    Pick(Kind),
    Decline,
    Reveal,
}

impl Action {
    pub fn code(self) -> u16 {
        match self {
            Action::End => 0,
            Action::Play(k) => 0x100 | k as u16,
            Action::Buy(k) => 0x200 | k as u16,
            Action::Pick(k) => 0x300 | k as u16,
            Action::Decline => 0x400,
            Action::Reveal => 0x500,
        }
    }

    pub fn from_code(code: u16) -> Option<Action> {
        let k = (code & 0xff) as Kind;
        Some(match code >> 8 {
            0 => Action::End,
            1 => Action::Play(k),
            2 => Action::Buy(k),
            3 => Action::Pick(k),
            4 => Action::Decline,
            5 => Action::Reveal,
            _ => return None,
        })
    }
}

pub fn describe(a: Action) -> String {
    let name = |k: Kind| CARDS[k as usize].name;
    match a {
        Action::Play(k) => format!("play {}", name(k)),
        Action::Buy(k) => format!("buy {}", name(k)),
        Action::Pick(k) => format!("pick {}", name(k)),
        other => format!("{other:?}"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DecisionKind {
    ActionPhase,
    BuyPhase,
    CellarDiscard,
    MoatReveal,
    MilitiaDiscard,
    ThroneRoomTarget,
    BandOfMisfitsTarget,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decision {
    pub player: u8,
    pub subject: u8,
    pub kind: DecisionKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Frame {
    ActionPhase,
    BuyPhase,
    Cleanup,
    Duration(Kind),
    Host(Card),
    Play(Kind),
    Cellar { discarded: u8 },
    Attack { kind: Kind, next: u8, immune: u8, asking: u8 },
    MilitiaDiscard { victim: u8 },
    ThroneRoom,
    BandOfMisfits,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Player {
    pub deck: Vec<Card>,
    pub hand: Vec<Card>,
    pub discard: Vec<Card>,
    pub play: Vec<Card>,
    staying: Vec<Card>,
    durations: Vec<Kind>,
    pub normal_turns: u16,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Turn {
    pub player: u8,
    pub controller: u8,
    pub possessed: bool,
    pub actions: u8,
    pub buys: u8,
    pub coins: u16,
    pub potions: u8,
    pub bought: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Running,
    Finished,
    Capped,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub players: [Player; PLAYERS],
    pub supply: [u8; MAX_KINDS],
    next_serial: [u8; MAX_KINDS],
    pub trash: Vec<Card>,
    pub turn: Turn,
    next_normal: u8,
    extra_turns: Vec<(u8, u8)>,
    pub total_normal_turns: u16,
    stack: Vec<Frame>,
    decision: Option<Decision>,
    legal: Vec<Action>,
    rng: Rng,
    pub outcome: Outcome,
    pub checks: bool,
}

fn total_of(kind: Kind) -> u32 {
    let start: u32 = STARTING.iter().filter(|s| s.0 == kind).map(|s| s.1 as u32).sum();
    CARDS[kind as usize].pile as u32 + start * PLAYERS as u32
}

fn bits(mut mask: u32) -> impl Iterator<Item = Kind> {
    std::iter::from_fn(move || {
        if mask == 0 {
            return None;
        }
        let k = mask.trailing_zeros() as Kind;
        mask &= mask - 1;
        Some(k)
    })
}

impl Game {
    pub fn new(seed: u64, checks: bool) -> Game {
        let mut g = Game {
            players: Default::default(),
            supply: [0; MAX_KINDS],
            next_serial: [0; MAX_KINDS],
            trash: Vec::new(),
            turn: Turn::default(),
            next_normal: 0,
            extra_turns: Vec::new(),
            total_normal_turns: 0,
            stack: Vec::with_capacity(16),
            decision: None,
            legal: Vec::with_capacity(32),
            rng: Rng::new(seed),
            outcome: Outcome::Running,
            checks,
        };
        for (k, def) in CARDS.iter().enumerate() {
            g.supply[k] = def.pile;
        }
        for p in 0..PLAYERS {
            for &(kind, n) in STARTING.iter() {
                for _ in 0..n {
                    let c = g.new_card(kind);
                    g.players[p].deck.push(c);
                }
            }
            g.rng.shuffle(&mut g.players[p].deck);
            g.draw(p, 5);
        }
        g.next_turn();
        g.advance();
        g
    }

    pub fn decision(&self) -> Option<Decision> {
        self.decision
    }

    pub fn legal(&self) -> &[Action] {
        if self.decision.is_some() { &self.legal } else { &[] }
    }

    pub fn step(&mut self, a: Action) {
        let d = self.decision.take().expect("step after game over");
        assert!(self.legal.contains(&a), "illegal action {a:?} for {d:?}");
        let f = self.stack.pop().expect("decision without frame");
        self.answer(f, d, a);
        self.advance();
    }

    fn advance(&mut self) {
        while self.decision.is_none() {
            let Some(f) = self.stack.pop() else { return };
            self.run(f);
            if self.checks {
                self.check_invariants();
            }
        }
    }

    fn run(&mut self, f: Frame) {
        let p = self.turn.player as usize;
        match f {
            Frame::ActionPhase => self.ask(f, p, DecisionKind::ActionPhase),
            Frame::BuyPhase => self.ask(f, p, DecisionKind::BuyPhase),
            Frame::Cleanup => self.cleanup(),
            Frame::Play(k) => self.play_effect(k),
            Frame::Host(_) => {}
            Frame::Duration(k) => match k {
                CARAVAN => self.draw(p, 1),
                _ => unreachable!(),
            },
            Frame::Cellar { .. } => self.ask(f, p, DecisionKind::CellarDiscard),
            Frame::Attack { kind, next, immune, .. } => {
                if (next as usize) < PLAYERS {
                    let victim = (p + next as usize) % PLAYERS;
                    let f = Frame::Attack { kind, next: next + 1, immune, asking: victim as u8 };
                    if self.players[victim].hand.iter().any(|c| c.kind() == MOAT) {
                        self.ask(f, victim, DecisionKind::MoatReveal);
                    } else {
                        self.stack.push(f);
                    }
                } else {
                    self.attack_body(kind, immune);
                }
            }
            Frame::ThroneRoom => self.ask(f, p, DecisionKind::ThroneRoomTarget),
            Frame::BandOfMisfits => self.ask(f, p, DecisionKind::BandOfMisfitsTarget),
            Frame::MilitiaDiscard { victim } => {
                if self.players[victim as usize].hand.len() > 3 {
                    self.ask(f, victim as usize, DecisionKind::MilitiaDiscard);
                }
            }
        }
    }

    fn answer(&mut self, f: Frame, d: Decision, a: Action) {
        let p = self.turn.player as usize;
        match (f, a) {
            (Frame::ActionPhase | Frame::BuyPhase, Action::End) => {}
            (Frame::ActionPhase, Action::Play(k)) => {
                let c = self.take_from_hand(p, k);
                self.players[p].play.push(c);
                self.turn.actions -= 1;
                self.stack.push(f);
                self.stack.push(Frame::Host(c));
                self.stack.push(Frame::Play(k));
            }
            (Frame::BuyPhase, Action::Play(k)) => {
                let c = self.take_from_hand(p, k);
                self.players[p].play.push(c);
                let def = &CARDS[k as usize];
                self.turn.coins += def.coins as u16;
                self.turn.potions += def.potions;
                self.stack.push(f);
            }
            (Frame::BuyPhase, Action::Buy(k)) => {
                let def = &CARDS[k as usize];
                self.turn.coins -= def.cost as u16;
                self.turn.potions -= def.potion_cost as u8;
                self.turn.buys -= 1;
                self.turn.bought = true;
                self.gain(p, k);
                self.stack.push(f);
            }
            (Frame::Cellar { discarded }, Action::Pick(k)) => {
                let c = self.take_from_hand(p, k);
                self.players[p].discard.push(c);
                self.stack.push(Frame::Cellar { discarded: discarded + 1 });
            }
            (Frame::Cellar { discarded }, Action::Decline) => self.draw(p, discarded as usize),
            (Frame::Attack { kind, next, immune, asking }, Action::Reveal) => {
                self.stack.push(Frame::Attack { kind, next, immune: immune | 1 << asking, asking });
            }
            (Frame::Attack { .. }, Action::Decline) => self.stack.push(f),
            (Frame::MilitiaDiscard { victim }, Action::Pick(k)) => {
                let c = self.take_from_hand(victim as usize, k);
                self.players[victim as usize].discard.push(c);
                self.stack.push(f);
            }
            (Frame::ThroneRoom, Action::Pick(k)) => {
                let c = self.take_from_hand(p, k);
                self.players[p].play.push(c);
                for _ in 0..2 {
                    self.stack.push(Frame::Host(c));
                    self.stack.push(Frame::Play(k));
                }
            }
            (Frame::ThroneRoom, Action::Decline) => {}
            (Frame::BandOfMisfits, Action::Pick(k)) => self.stack.push(Frame::Play(k)),
            _ => unreachable!("no handler for {f:?} {d:?} {a:?}"),
        }
    }

    fn play_effect(&mut self, k: Kind) {
        let p = self.turn.player as usize;
        match k {
            VILLAGE => {
                self.draw(p, 1);
                self.turn.actions += 2;
            }
            SMITHY => self.draw(p, 3),
            MOAT => self.draw(p, 2),
            THRONE_ROOM => self.stack.push(Frame::ThroneRoom),
            BAND_OF_MISFITS => self.stack.push(Frame::BandOfMisfits),
            POSSESSION => {
                let next = (self.turn.player + 1) % PLAYERS as u8;
                self.extra_turns.push((next, self.turn.player));
            }
            CARAVAN => {
                self.draw(p, 1);
                self.turn.actions += 1;
                let pl = &mut self.players[p];
                pl.durations.push(k);
                for f in &self.stack {
                    if let Frame::Host(c) = *f {
                        pl.staying.push(c);
                    }
                }
            }
            MILITIA | WITCH => self.stack.push(Frame::Attack { kind: k, next: 1, immune: 0, asking: 0 }),
            CELLAR => {
                self.turn.actions += 1;
                self.stack.push(Frame::Cellar { discarded: 0 });
            }
            _ => unreachable!("no effect for {}", CARDS[k as usize].name),
        }
    }

    fn victims(&self, immune: u8) -> impl DoubleEndedIterator<Item = usize> + use<> {
        let p = self.turn.player as usize;
        (1..PLAYERS).map(move |i| (p + i) % PLAYERS).filter(move |v| immune & 1 << v == 0)
    }

    fn attack_body(&mut self, kind: Kind, immune: u8) {
        match kind {
            MILITIA => {
                self.turn.coins += 2;
                for v in self.victims(immune).rev() {
                    self.stack.push(Frame::MilitiaDiscard { victim: v as u8 });
                }
            }
            WITCH => {
                self.draw(self.turn.player as usize, 2);
                for v in self.victims(immune) {
                    self.gain(v, CURSE);
                }
            }
            _ => unreachable!(),
        }
    }

    fn ask(&mut self, f: Frame, subject: usize, kind: DecisionKind) {
        self.legal.clear();
        match kind {
            DecisionKind::ActionPhase => {
                if self.turn.actions > 0 {
                    for k in bits(self.hand_kinds(subject, ACTION)) {
                        self.legal.push(Action::Play(k));
                    }
                }
                self.legal.push(Action::End);
            }
            DecisionKind::BuyPhase => {
                if !self.turn.bought {
                    for k in bits(self.hand_kinds(subject, TREASURE)) {
                        self.legal.push(Action::Play(k));
                    }
                }
                if self.turn.buys > 0 {
                    for (k, def) in CARDS.iter().enumerate() {
                        if self.supply[k] > 0
                            && def.cost as u16 <= self.turn.coins
                            && (def.potion_cost as u8) <= self.turn.potions
                        {
                            self.legal.push(Action::Buy(k as Kind));
                        }
                    }
                }
                self.legal.push(Action::End);
            }
            DecisionKind::CellarDiscard => {
                for k in bits(self.hand_kinds(subject, 0xff)) {
                    self.legal.push(Action::Pick(k));
                }
                self.legal.push(Action::Decline);
            }
            DecisionKind::ThroneRoomTarget => {
                for k in bits(self.hand_kinds(subject, ACTION)) {
                    self.legal.push(Action::Pick(k));
                }
                self.legal.push(Action::Decline);
            }
            DecisionKind::BandOfMisfitsTarget => {
                let limit = CARDS[BAND_OF_MISFITS as usize].cost;
                for (k, def) in CARDS.iter().enumerate() {
                    let kind = k as Kind;
                    if self.supply[k] > 0
                        && is(kind, ACTION)
                        && !is(kind, COMMAND)
                        && def.cost < limit
                        && !def.potion_cost
                    {
                        self.legal.push(Action::Pick(kind));
                    }
                }
            }
            DecisionKind::MoatReveal => {
                self.legal.push(Action::Reveal);
                self.legal.push(Action::Decline);
            }
            DecisionKind::MilitiaDiscard => {
                for k in bits(self.hand_kinds(subject, 0xff)) {
                    self.legal.push(Action::Pick(k));
                }
            }
        }
        if self.legal.is_empty() {
            return;
        }
        self.stack.push(f);
        let player = if self.turn.possessed && subject == self.turn.player as usize {
            self.turn.controller
        } else {
            subject as u8
        };
        self.decision = Some(Decision { player, subject: subject as u8, kind });
    }

    fn hand_kinds(&self, p: usize, types: u8) -> u32 {
        let mut mask = 0u32;
        for c in &self.players[p].hand {
            if is(c.kind(), types) {
                mask |= 1 << c.kind();
            }
        }
        mask
    }

    fn new_card(&mut self, kind: Kind) -> Card {
        let serial = self.next_serial[kind as usize];
        self.next_serial[kind as usize] += 1;
        Card::new(kind, serial)
    }

    fn take_from_hand(&mut self, p: usize, kind: Kind) -> Card {
        let hand = &mut self.players[p].hand;
        let i = hand.iter().position(|c| c.kind() == kind).expect("card not in hand");
        hand.swap_remove(i)
    }

    fn gain(&mut self, p: usize, kind: Kind) {
        if self.supply[kind as usize] == 0 {
            return;
        }
        self.supply[kind as usize] -= 1;
        let c = self.new_card(kind);
        let to = if self.turn.possessed && p == self.turn.player as usize { self.turn.controller } else { p as u8 };
        self.players[to as usize].discard.push(c);
    }

    fn draw(&mut self, p: usize, n: usize) {
        for _ in 0..n {
            if self.players[p].deck.is_empty() {
                if self.players[p].discard.is_empty() {
                    return;
                }
                let pl = &mut self.players[p];
                std::mem::swap(&mut pl.deck, &mut pl.discard);
                self.rng.shuffle(&mut self.players[p].deck);
            }
            let c = self.players[p].deck.pop().unwrap();
            self.players[p].hand.push(c);
        }
    }

    fn cleanup(&mut self) {
        let p = self.turn.player as usize;
        let Player { hand, discard, play, staying, .. } = &mut self.players[p];
        discard.append(hand);
        play.retain(|c| {
            let stays = staying.contains(c);
            if !stays {
                discard.push(*c);
            }
            stays
        });
        staying.clear();
        self.draw(p, 5);
        self.next_turn();
    }

    fn game_over(&self) -> bool {
        let empty = (0..CARDS.len()).filter(|&k| self.supply[k] == 0).count();
        self.supply[PROVINCE as usize] == 0 || empty >= 3
    }

    fn next_turn(&mut self) {
        if self.game_over() {
            self.outcome = Outcome::Finished;
            return;
        }
        if self.total_normal_turns >= TURN_CAP {
            self.outcome = Outcome::Capped;
            return;
        }
        if !self.extra_turns.is_empty() {
            let (p, by) = self.extra_turns.remove(0);
            self.begin_turn(p, by);
            return;
        }
        let p = self.next_normal;
        self.next_normal = (p + 1) % PLAYERS as u8;
        self.players[p as usize].normal_turns += 1;
        self.total_normal_turns += 1;
        self.begin_turn(p, p);
    }

    fn begin_turn(&mut self, p: u8, controller: u8) {
        let possessed = p != controller;
        self.turn = Turn { player: p, controller, possessed, actions: 1, buys: 1, ..Turn::default() };
        self.stack.push(Frame::Cleanup);
        self.stack.push(Frame::BuyPhase);
        self.stack.push(Frame::ActionPhase);
        while let Some(k) = self.players[p as usize].durations.pop() {
            self.stack.push(Frame::Duration(k));
        }
    }

    fn zones(&self) -> impl Iterator<Item = &Vec<Card>> {
        self.players
            .iter()
            .flat_map(|pl| [&pl.deck, &pl.hand, &pl.discard, &pl.play])
            .chain(std::iter::once(&self.trash))
    }

    pub fn check_invariants(&self) {
        let mut counts = [0u32; MAX_KINDS];
        for (k, def) in CARDS.iter().enumerate() {
            assert!(self.supply[k] <= def.pile, "supply of {} above pile size", def.name);
            counts[k] += self.supply[k] as u32;
        }
        for zone in self.zones() {
            for c in zone {
                counts[c.kind() as usize] += 1;
            }
        }
        for pl in &self.players {
            assert!(pl.staying.iter().all(|c| pl.play.contains(c)), "staying card not in play");
        }
        for (k, def) in CARDS.iter().enumerate() {
            assert_eq!(counts[k], total_of(k as Kind), "card count of {} changed", def.name);
        }
    }

    pub fn fingerprint(&self) -> u64 {
        let mut h = self.turn.coins as u64 ^ (self.stack.len() as u64) << 16;
        for zone in self.zones() {
            h = h.wrapping_mul(31).wrapping_add(zone.len() as u64);
            if let Some(c) = zone.first() {
                h ^= c.0 as u64;
            }
        }
        h
    }

    pub fn vp(&self, p: usize) -> i32 {
        let pl = &self.players[p];
        [&pl.deck, &pl.hand, &pl.discard, &pl.play]
            .iter()
            .flat_map(|z| z.iter())
            .map(|c| CARDS[c.kind() as usize].vp as i32)
            .sum()
    }

    pub fn winner(&self) -> Option<usize> {
        let (a, b) = (self.vp(0), self.vp(1));
        if a != b {
            return Some(if a > b { 0 } else { 1 });
        }
        let (ta, tb) = (self.players[0].normal_turns, self.players[1].normal_turns);
        if ta != tb {
            return Some(if ta < tb { 0 } else { 1 });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn give(g: &mut Game, p: usize, k: Kind) {
        g.supply[k as usize] -= 1;
        let c = g.new_card(k);
        g.players[p].hand.push(c);
        let f = g.stack.pop().unwrap();
        g.decision = None;
        g.run(f);
    }

    fn end_turn(g: &mut Game) {
        g.step(Action::End);
        g.step(Action::End);
    }

    fn kinds(zone: &[Card]) -> Vec<Kind> {
        let mut v: Vec<Kind> = zone.iter().map(|c| c.kind()).collect();
        v.sort();
        v
    }

    #[test]
    fn throne_room_caravan_stays_and_draws_twice() {
        let mut g = Game::new(7, true);
        give(&mut g, 0, THRONE_ROOM);
        give(&mut g, 0, CARAVAN);
        g.step(Action::Play(THRONE_ROOM));
        g.step(Action::Pick(CARAVAN));
        assert_eq!(g.players[0].hand.len(), 7);
        assert_eq!(g.turn.actions, 2);
        end_turn(&mut g);
        assert_eq!(kinds(&g.players[0].play), vec![THRONE_ROOM, CARAVAN]);
        end_turn(&mut g);
        assert_eq!(g.turn.player, 0);
        assert_eq!(g.players[0].hand.len(), 7);
        end_turn(&mut g);
        assert!(g.players[0].play.is_empty());
    }

    #[test]
    fn band_of_misfits_plays_supply_caravan_and_stays() {
        let mut g = Game::new(9, true);
        give(&mut g, 0, BAND_OF_MISFITS);
        let caravans = g.supply[CARAVAN as usize];
        g.step(Action::Play(BAND_OF_MISFITS));
        assert!(!g.legal().contains(&Action::Pick(WITCH)));
        assert!(!g.legal().contains(&Action::Pick(BAND_OF_MISFITS)));
        g.step(Action::Pick(CARAVAN));
        assert_eq!(g.supply[CARAVAN as usize], caravans);
        assert_eq!(g.players[0].hand.len(), 6);
        end_turn(&mut g);
        assert_eq!(kinds(&g.players[0].play), vec![BAND_OF_MISFITS]);
        end_turn(&mut g);
        assert_eq!(g.players[0].hand.len(), 6);
        end_turn(&mut g);
        assert!(g.players[0].play.is_empty());
    }

    #[test]
    fn possession_gives_control_and_gains_to_possessor() {
        let mut g = Game::new(11, true);
        give(&mut g, 0, POSSESSION);
        g.step(Action::Play(POSSESSION));
        end_turn(&mut g);
        let d = g.decision().unwrap();
        assert_eq!((g.turn.player, d.player, d.subject), (1, 0, 1));
        assert_eq!(g.players[1].normal_turns, 0);
        let coppers = |pl: &Player| pl.discard.iter().filter(|c| c.kind() == COPPER).count();
        let (before0, before1) = (coppers(&g.players[0]), coppers(&g.players[1]));
        g.step(Action::End);
        g.step(Action::Buy(COPPER));
        assert_eq!(coppers(&g.players[0]), before0 + 1);
        assert_eq!(coppers(&g.players[1]), before1);
        g.step(Action::End);
        let d = g.decision().unwrap();
        assert_eq!((g.turn.player, d.player, g.turn.possessed), (1, 1, false));
        assert_eq!((g.players[0].normal_turns, g.players[1].normal_turns), (1, 1));
    }
}
