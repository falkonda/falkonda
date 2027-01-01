//! Reading flash chips over two or four lines at once, also on both edges of the clock, as FPGAs and processors do that
//! run their program from there. By the data sheets of the W25Q128JV and, for the clocks that are left out before the
//! data, of the makers' defaults.

use crate::bus::LATE;
use crate::memory::Cells;
use crate::{Change, Drive};

/// How a command goes on once its first byte is there.
#[derive(Clone, Copy, Debug)]
struct Way {
    /// Lines for the address and for the data.
    into: u32,
    out: u32,
    /// Whether bits follow the address that say if the next talk begins without a command.
    has_mode: bool,
    /// Clocks that count for nothing.
    waits: u32,
    is_double: bool,
}

fn way(command: u8, is_micron: bool) -> Option<Way> {
    let plain = |into, out, has_mode, waits| Way { into, out, has_mode, waits, is_double: false };
    Some(match command {
        0x3B => plain(1, 2, false, 8),
        0x6B => plain(1, 4, false, 8),
        0xBB => plain(2, 2, true, if is_micron { 4 } else { 0 }),
        0xEB => plain(4, 4, true, if is_micron { 8 } else { 4 }),
        0xBD => Way { is_double: true, ..plain(2, 2, true, 4) },
        0xED => Way { is_double: true, ..plain(4, 4, true, 7) },
        _ => return None,
    })
}

pub fn is_wide(command: u8) -> bool {
    way(command, false).is_some()
}

/// Whether it needs four lines, which some chips only have once they were told so.
pub fn is_quad(command: u8) -> bool {
    way(command, false).is_some_and(|w| w.out == 4)
}

#[derive(Clone, Copy, Debug)]
struct Talk {
    command: u8,
    way: Way,
    /// Bits of the address and the mode that are still to come, then edges that count for nothing.
    bits: u32,
    edges: u32,
    at: u64,
    /// The bits of the place that it reads which went out.
    given: u32,
    /// The clock is still high from the command.
    is_fresh: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Wide {
    /// The levels at its four lines.
    lines: [bool; 4],
    clock: bool,
    talk: Option<Talk>,
    /// The command with which the next talk begins by itself.
    stays: Option<u8>,
}

impl Wide {
    pub fn line(&mut self, k: usize, is_high: bool) {
        self.lines[k] = is_high;
    }

    pub fn stays(&self) -> Option<u8> {
        self.stays
    }

    pub fn is_on(&self) -> bool {
        self.talk.is_some()
    }

    /// `address`: how many bytes it has.
    pub fn begin(&mut self, command: u8, address: u32, is_micron: bool) {
        let Some(way) = way(command, is_micron) else { return };
        let bits = 8 * (address + u32::from(way.has_mode));
        let edges = way.waits * if way.is_double { 2 } else { 1 };
        self.talk = Some(Talk { command, way, bits, edges, at: 0, given: 0, is_fresh: self.clock });
        self.stays = None;
    }

    /// The chip is let go. `pins`: those of its lines.
    pub fn end(&mut self, pins: [usize; 4], out: &mut Vec<Change>) {
        let Some(talk) = self.talk.take() else { return };
        if talk.given > 0 {
            out.extend(pins[..talk.way.out as usize].iter().map(|&pin| Change { pin, to: Drive::Off, after: LATE }));
        }
        // The bits 4 and 5 of the mode have to be 0 and 1.
        if talk.bits == 0 && talk.way.has_mode && talk.at & 0x30 == 0x20 {
            self.stays = Some(talk.command);
        }
    }

    /// The clock has changed.
    pub fn clock(&mut self, is_high: bool, cells: &Cells, size: u32, pins: [usize; 4], out: &mut Vec<Change>) {
        if std::mem::replace(&mut self.clock, is_high) == is_high {
            return;
        }
        let Some(talk) = &mut self.talk else { return };
        if std::mem::take(&mut talk.is_fresh) {
            return;
        }
        let way = talk.way;
        if talk.bits > 0 || talk.edges > 0 {
            if !is_high && !way.is_double {
                return;
            }
            if talk.bits > 0 {
                for k in (0..way.into as usize).rev() {
                    talk.at = talk.at << 1 | u64::from(self.lines[k]);
                }
                talk.bits -= way.into.min(talk.bits);
            } else {
                talk.edges -= 1;
            }
            if talk.bits > 0 || talk.edges > 0 || !way.is_double {
                return;
            }
        }
        if is_high && !way.is_double {
            return;
        }
        let begin = if way.has_mode { talk.at >> 8 } else { talk.at } as u32;
        let byte = cells.get((begin % size + talk.given / 8) % size);
        let left = 8 - talk.given % 8 - way.out;
        for k in 0..way.out as usize {
            let is_high = byte >> (left + k as u32) & 1 != 0;
            out.push(Change { pin: pins[k], to: Drive::of(is_high), after: LATE });
        }
        talk.given += way.out;
    }

    pub fn rest(&mut self) {
        (self.talk, self.stays) = (None, None);
    }
}
