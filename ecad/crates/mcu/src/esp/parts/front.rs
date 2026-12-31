//! Chips that have the same parts as the ESP32-C6, but their registers at other places. Each access goes to the
//! register that the ESP32-C6 has for the same, whole or bit by bit.
//!
//! What a program has written stands in a second set of registers besides, as it wrote it, so that bits without
//! a meaning here come back too.

use super::super::model::{Model, Processors};
use super::{FROM, Parts, TO};
use crate::esp::space::Space;
use std::collections::BTreeMap;

/// How far the own registers of a chip are behind those that the parts look at.
pub const OWN: u32 = TO - FROM;
/// Bytes that go to one place together.
const PIECE: u32 = 0x800;
const PIECES: usize = ((OWN + 0x1000) / PIECE) as usize;

/// Some bits: the first of them, how many, and which one is the first at the other side.
pub type Bits = (u8, u8, u8);

#[derive(Debug)]
pub struct Row {
    at: u32,
    to: u32,
    bits: &'static [Bits],
}

/// What a pin is before the program chooses.
#[derive(Clone, Copy, Debug)]
pub struct Wiring {
    /// Signals of the fast bus that have pins of their own: the pin, and the signal.
    pub fast: &'static [(usize, u8)],
    /// The number of the function that leads them there.
    pub fast_by: u32,
    /// Pins whose own weak resistor to the supply is on from the start.
    pub held: &'static [u32],
    /// The pins of the first serial port, out and in.
    pub serial: (usize, usize),
    /// Pins that are plain ones with their first function already.
    pub plain: u64,
    pub count: usize,
}

/// The ESP32-C6: held are 9 and the serial port.
pub const C6: Wiring = Wiring {
    fast: &[
        (2, 64),
        (4, 66),
        (5, 67),
        (6, 63),
        (7, 65),
        (16, 68),
        (17, 101),
        (18, 102),
        (19, 103),
        (20, 104),
        (21, 105),
        (22, 106),
    ],
    fast_by: 2,
    held: &[9, 16, 17],
    serial: (16, 17),
    plain: 0xFF0F,
    count: 31,
};

#[derive(Debug)]
pub struct Front {
    pub model: Model,
    pub wiring: Wiring,
    /// Where each piece leads, or 0.
    pub pieces: [u32; PIECES],
    rows: Vec<Row>,
    /// The signals of the pins that lead into the chip and out of it: what the ESP32-C6 calls each one.
    pub signals: [u8; 256],
    pub outs: [u8; 256],
}

/// The number here for each signal of a chip.
fn numbers(model: Model, signals: &[(u8, u8)]) -> [u8; 256] {
    // Those that nobody needs take what is left, so that no two meet.
    let mut names = [None; 256];
    for (own, usual) in signals {
        names[usize::from(*own)] = Some(*usual);
    }
    // Number 128 says that the program drives a pin itself.
    if model.processors() == Processors::Risc {
        names[128] = Some(128);
    }
    for own in 0..=255u8 {
        if names[usize::from(own)].is_none() {
            let free = |s: &u8| *s != 128 && !names.contains(&Some(*s));
            names[usize::from(own)] = Some(own).filter(free).or_else(|| (0..=255u8).rev().find(free));
        }
    }
    names.map(|n| n.unwrap_or(128))
}

impl Front {
    pub fn new(
        model: Model,
        wiring: Wiring,
        pieces: &[(u32, u32)],
        mut rows: Vec<Row>,
        signals: &[(u8, u8)],
        outs: &[(u8, u8)],
    ) -> Front {
        rows.sort_by_key(|r| r.at);
        let mut all = [0; PIECES];
        for (at, to) in pieces {
            all[((at - FROM) / PIECE) as usize] = *to;
        }
        let (signals, outs) = (numbers(model, signals), numbers(model, outs));
        Front { model, wiring, pieces: all, rows, signals, outs }
    }

    fn piece(&self, at: u32) -> u32 {
        let to = self.pieces.get(((at - FROM) / PIECE) as usize).copied().unwrap_or(0);
        if to == 0 { 0 } else { to + (at & (PIECE - 1)) }
    }

    fn rows(&self, at: u32) -> &[Row] {
        let from = self.rows.partition_point(|r| r.at < at);
        let count = self.rows[from..].iter().take_while(|r| r.at == at).count();
        &self.rows[from..from + count]
    }

    /// What all registers hold after a reset: those that the parts look at, and the own ones behind them.
    pub fn resets(&self, usual: &[(u32, u32)], own: &[(u32, u32)]) -> Vec<(u32, u32)> {
        // Files say nothing about a few that are the same in both.
        let is_unknown = |to: u32| self.piece(to) == to && !own.iter().any(|r| r.0 & !(PIECE - 1) == to);
        let is_replaced = |at: u32| {
            let to = at & !(PIECE - 1);
            self.pieces.contains(&to) && !is_unknown(to)
        };
        let mut all: BTreeMap<u32, u32> =
            usual.iter().copied().filter(|r| !is_replaced(r.0)).collect();
        for (at, value) in own {
            let rows = self.rows(*at);
            for row in rows {
                let old = all.entry(row.to).or_default();
                *old = there(row.bits, *old, *value);
            }
            if rows.is_empty() && self.piece(*at) != 0 {
                all.insert(self.piece(*at), *value);
            }
            all.insert(at + OWN, *value);
        }
        all.into_iter().collect()
    }
}

pub fn row(at: u32, to: u32, bits: &'static [Bits]) -> Row {
    Row { at, to, bits }
}

fn mask(count: u8) -> u32 {
    if count >= 32 { !0 } else { (1 << count) - 1 }
}

/// Puts the bits of a value where the other side has them.
fn there(bits: &[Bits], old: u32, value: u32) -> u32 {
    bits.iter().fold(old, |all, (from, count, to)| {
        all & !(mask(*count) << to) | (value >> from & mask(*count)) << to
    })
}

fn back(bits: &[Bits], old: u32, value: u32) -> u32 {
    bits.iter().fold(old, |all, (from, count, to)| {
        all & !(mask(*count) << from) | (value >> to & mask(*count)) << from
    })
}

impl Parts {
    pub fn model(&self) -> Model {
        self.front.map_or(Model::C6, |f| f.model)
    }

    pub(super) fn wiring(&self) -> &'static Wiring {
        self.front.map_or(&C6, |f| &f.wiring)
    }

    /// What the program has written to a register of its chip.
    pub(super) fn own(&self, at: u32) -> u32 {
        self.get(at + OWN)
    }

    pub(super) fn set_own(&mut self, at: u32, value: u32) {
        self.set(at + OWN, value);
    }

    pub(super) fn read_front(
        &mut self,
        front: &'static Front,
        at: u32,
        now: u64,
        space: &mut Space,
    ) -> Option<u32> {
        let special = match front.model {
            Model::C3 => self.read_c3(at, now, space),
            Model::S3 => self.read_s3(at, now, space),
            Model::S2 => self.read_s2(at, now, space),
            Model::First => self.read_first(at, now),
            Model::H2 => self.read_h2(at, now),
            Model::C6 => None,
        };
        if special.is_some() {
            return special;
        }
        let rows = front.rows(at);
        if rows.is_empty() {
            return match front.piece(at) {
                0 => Some(self.own(at)),
                to => self.read_here(to, now, space),
            };
        }
        let mut value = self.own(at);
        for row in rows {
            value = back(row.bits, value, self.read_here(row.to, now, space)?);
        }
        Some(value)
    }

    pub(super) fn write_front(
        &mut self,
        front: &'static Front,
        at: u32,
        value: u32,
        now: u64,
        space: &mut Space,
    ) -> Option<()> {
        let is_done = match front.model {
            Model::C3 => self.write_c3(at, value, now, space),
            Model::S3 => self.write_s3(at, value, now, space),
            Model::S2 => self.write_s2(at, value, now, space),
            Model::First => self.write_first(at, value, now, space),
            Model::H2 => self.write_h2(at, value, now),
            Model::C6 => false,
        };
        if is_done {
            return Some(());
        }
        self.set_own(at, value);
        let rows = front.rows(at);
        if rows.is_empty() {
            return match front.piece(at) {
                0 => Some(()),
                to => self.write_here(to, value, now, space),
            };
        }
        for row in rows {
            let old = self.get(row.to);
            self.write_here(row.to, there(row.bits, old, value), now, space)?;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_go_there_and_back() {
        let bits: &[Bits] = &[(0, 6, 0), (17, 1, 22), (18, 1, 23)];
        let there_ = there(bits, 0xF000_0000, 0x0006_0025);
        assert_eq!(there_, 0xF0C0_0025);
        assert_eq!(back(bits, 0x100, there_), 0x0006_0125);
    }

    #[test]
    fn no_two_signals_meet() {
        let mut all = Front::c3().signals;
        all.sort_unstable();
        assert!(all.windows(2).all(|w| w[0] != w[1]), "{all:?}");
    }
}
