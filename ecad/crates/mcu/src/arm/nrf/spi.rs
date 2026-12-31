//! SPI of an nRF52 as the one that gives the clock.

use super::bus::{Desk, Kind};
use super::Events;

const STOPPED: Events = 1 << 1;
const READY: Events = 1 << 2;
const HEARD_ALL: Events = 1 << 4;
const DONE: Events = 1 << 6;
const SENT_ALL: Events = 1 << 8;
const BEGAN: Events = 1 << 19;

const CLOCK: usize = 0;
const OUT: usize = 1;
const IN: usize = 2;
const SELECT: usize = 3;

#[derive(Clone, Copy, Debug)]
struct Byte {
    out: u8,
    came: u8,
    begun: u64,
    /// Edges of the clock that are over.
    edges: u8,
}

#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Spi {
    byte: Option<Byte>,
    /// Bytes of the lists that are still to come, and whether it was told to stop.
    left: u32,
    is_open: bool,
    stops: bool,
    out: bool,
    input: bool,
}

/// Cycles of half a bit.
fn half(d: &Desk) -> u64 {
    match d.speed {
        0x0A00_0000 => 2,
        0x1400_0000 => 1,
        speed => 2 * ((1u64 << 32) / u64::from(speed.max(1 << 20))).max(2),
    }
}

impl Spi {
    pub fn is_at_work(&self) -> bool {
        self.byte.is_some()
    }

    /// Begins with a byte that waits, if the last one is out.
    pub fn go_on(&mut self, d: &mut Desk, now: u64) {
        if self.byte.is_none()
            && let Some(out) = d.waits.take()
        {
            let out = if d.config & 1 != 0 { out.reverse_bits() } else { out };
            self.byte = Some(Byte { out, came: 0, begun: now, edges: 0 });
            if d.config & 2 == 0 {
                self.out = out >> 7 != 0;
            }
        }
    }

    /// The next byte of the lists, or what fills them up.
    fn fetch(&mut self, d: &mut Desk, now: u64) {
        if d.sends.left > 0 {
            d.fetches = true;
        } else {
            d.waits = Some(d.filler as u8);
            self.go_on(d, now);
        }
    }

    fn close(&mut self, d: &mut Desk) -> Events {
        self.is_open = false;
        (d.hears.amount, d.sends.amount) = (d.hears.done(), d.sends.done());
        HEARD_ALL | SENT_ALL | DONE
    }

    pub fn task(&mut self, d: &mut Desk, at: u32, now: u64) -> Events {
        if d.kind != Kind::SpiLists {
            return 0;
        }
        match at {
            0x10 if !self.is_open => {
                d.hears.begin();
                d.sends.begin();
                self.left = d.hears.left.max(d.sends.left);
                if self.left == 0 {
                    return BEGAN | self.close(d);
                }
                self.is_open = true;
                self.fetch(d, now);
                BEGAN
            }
            0x14 if self.is_open => {
                self.stops = true;
                0
            }
            0x14 => STOPPED,
            _ => 0,
        }
    }

    pub fn next(&self, d: &Desk) -> u64 {
        self.byte.map_or(u64::MAX, |b| {
            b.begun + half(d) * if d.is_watched { u64::from(b.edges) + 1 } else { 16 }
        })
    }

    pub fn look(&mut self, d: &mut Desk, now: u64) -> Events {
        let half = half(d);
        let Some(mut b) = self.byte else { return 0 };
        let is_late = d.config & 2 != 0;
        while b.edges < 16 && b.begun + half * (u64::from(b.edges) + 1) <= now {
            b.edges += 1;
            // Odd ones lead. They take a bit, or give one if the clock is late.
            if (b.edges & 1 != 0) != is_late {
                b.came = b.came << 1 | u8::from(self.input);
            } else if b.edges < 16 {
                let k = b.edges / 2;
                self.out = b.out << k >> 7 != 0;
            }
        }
        self.byte = Some(b);
        if b.edges < 16 {
            return 0;
        }
        self.byte = None;
        let came = if d.config & 1 != 0 { b.came.reverse_bits() } else { b.came };
        if d.kind == Kind::Spi {
            let place = usize::from(d.heard[0].is_some());
            d.heard[place] = Some(came);
            self.go_on(d, now);
            return READY;
        }
        if d.hears.left > 0 {
            d.puts = Some(came);
        }
        self.left -= 1;
        let mut events = 0;
        if self.left == 0 || self.stops {
            // The last byte is still on its way to its list.
            events |= self.close(d);
            d.hears.amount += u32::from(d.puts.is_some());
            if std::mem::take(&mut self.stops) {
                events = events & !DONE | STOPPED;
            } else if d.shorts & 1 << 17 != 0 {
                events |= self.task(d, 0x10, now);
            }
        } else {
            self.fetch(d, now);
        }
        events
    }

    pub fn level(&self, d: &Desk, k: usize) -> Option<bool> {
        match k {
            CLOCK => Some((d.config & 4 != 0) != self.byte.is_some_and(|b| b.edges & 1 != 0)),
            OUT => Some(self.out),
            SELECT => Some(!self.is_open),
            _ => None,
        }
    }

    pub fn see(&mut self, k: usize, level: bool) {
        if k == IN {
            self.input = level;
        }
    }
}
