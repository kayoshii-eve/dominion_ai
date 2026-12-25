//! The self-check's own count of the Landmarks that only score, and of what Obelisk may choose.
//! It reads the cards as `cards_of` counts them, zone by zone, and the Supply's counts: nothing
//! the engine's scoring reads them through.

use super::columns::{heading, heading_slot, left_in_pile};
use super::{cards_of, types_in_game, LANDMARKS};
use crate::ids::{id, info, CardId, Class, Player, Slot, Types};
use crate::state::State;
use crate::zones::Counts;
use std::fmt;

/// The Landmarks this record counts, `super::LANDMARKS`, in the order the report names them.
fn landmarks() -> impl Iterator<Item = CardId> {
    LANDMARKS.iter().map(|n| CardId::by_name(n).expect("a card of `data/cards`"))
}

/// Whether kind `k` has a pile of the Supply: a Kingdom or basic card, Way of the Mouse's card
/// apart, and the Ruins.
fn has_supply_pile(s: &State, k: Slot) -> bool {
    matches!(info(s.id(k)).class, Class::Kingdom | Class::BasicSupply | Class::SpecialSupply)
        && s.landscapes.mouse != Some(k)
}

/// The points the game's Landmarks give `p` (Dominion-Empires-Rules pp.12-14).
pub(super) fn points(s: &State, p: Player) -> i16 {
    let (mine, theirs) = (cards_of(s, p), cards_of(s, p.other()));
    let in_game = s.landscapes.ids.as_slice().iter();
    in_game.map(|&l| one(s, l, &mine, &theirs)).sum()
}

fn one(s: &State, landmark: CardId, mine: &Counts, theirs: &Counts) -> i16 {
    let held: Vec<(Slot, i16)> = mine.iter().map(|(k, n)| (k, i16::from(n))).collect();
    let types = |k: Slot| types_in_game(s, s.id(k));
    let of = |c: CardId| held.iter().find(|&&(k, _)| s.id(k) == c).map_or(0, |&(_, n)| n);
    let sum = |f: &dyn Fn(Slot, i16) -> i16| held.iter().map(|&(k, n)| f(k, n)).sum::<i16>();
    match landmark {
        c if c == id::BANDIT_FORT => -2 * (of(id::SILVER) + of(id::GOLD)),
        c if c == id::FOUNTAIN => 15 * i16::from(of(id::COPPER) >= 10),
        c if c == id::KEEP => {
            sum(&|k, n| 5 * i16::from(types(k).has(Types::TREASURE) && n >= i16::from(theirs.get(k))))
        }
        c if c == id::MUSEUM => sum(&|_, _| 2),
        c if c == id::OBELISK => sum(&|k, n| 2 * n * i16::from(s.landscapes.obelisk == Some(heading_slot(s, k)))),
        c if c == id::ORCHARD => sum(&|k, n| 4 * i16::from(types(k).has(Types::ACTION) && n >= 3)),
        c if c == id::PALACE => 3 * of(id::COPPER).min(of(id::SILVER)).min(of(id::GOLD)),
        c if c == id::TOWER => sum(&|k, n| {
            let gone = has_supply_pile(s, k) && left_in_pile(s, heading(s.id(k))) == 0;
            n * i16::from(gone && !types(k).has(Types::VICTORY))
        }),
        c if c == id::TRIUMPHAL_ARCH => {
            let actions = held.iter().filter(|&&(k, _)| types(k).has(Types::ACTION));
            let mut counts: Vec<i16> = actions.map(|&(_, n)| n).collect();
            counts.sort_unstable();
            3 * counts.iter().rev().nth(1).copied().unwrap_or(0)
        }
        c if c == id::WALL => -(sum(&|_, n| n) - 15).max(0),
        c if c == id::WOLF_DEN => sum(&|_, n| -3 * i16::from(n == 1)),
        _ => 0,
    }
}

/// Obelisk's pile is an Action pile of the Supply, and is there when the game has Obelisk and
/// such a pile (Dominion-Empires-Rules p.13).
pub(super) fn obelisk_violation(s: &State) -> Option<String> {
    let names_it = |k: Slot| heading_slot(s, k) == k;
    let action_pile = |k: Slot| has_supply_pile(s, k) && names_it(k) && info(s.id(k)).types.has(Types::ACTION);
    let wanted = s.landscapes.ids.as_slice().contains(&id::OBELISK) && s.kinds.slots().any(action_pile);
    let right = match s.landscapes.obelisk {
        Some(k) => wanted && action_pile(k),
        None => !wanted,
    };
    let named = || s.landscapes.obelisk.map(|k| s.id(k).name());
    (!right).then(|| format!("Obelisk's pile is {:?}, an Action pile wanted: {wanted}", named()))
}

/// For each Landmark of `LANDMARKS`: the games whose kingdom had it, and in the finished ones the
/// players it gave or took points. Printed only when a game had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Landmarks {
    pub games: [u64; LANDMARKS.len()],
    pub scored: [u64; LANDMARKS.len()],
}

impl Landmarks {
    /// What the game that ended in `s` adds.
    pub(super) fn of(s: &State) -> Landmarks {
        let mut l = Landmarks::default();
        for (i, c) in landmarks().enumerate() {
            if !s.landscapes.ids.as_slice().contains(&c) {
                continue;
            }
            l.games[i] = 1;
            if s.status().over().is_some() {
                let scored = |p: &Player| one(s, c, &cards_of(s, *p), &cards_of(s, p.other())) != 0;
                l.scored[i] = [Player::P0, Player::P1].iter().filter(|&p| scored(p)).count() as u64;
            }
        }
        l
    }

    pub(super) fn absorb(&mut self, later: &Landmarks) {
        for i in 0..LANDMARKS.len() {
            self.games[i] += later.games[i];
            self.scored[i] += later.scored[i];
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.games == [0; LANDMARKS.len()]
    }
}

impl fmt::Display for Landmarks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("landmarks games/players_scored")?;
        for (i, c) in landmarks().enumerate() {
            write!(f, " {}={}/{}", c.name().replace(' ', "_"), self.games[i], self.scored[i])?;
        }
        Ok(())
    }
}
