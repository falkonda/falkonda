//! I²C of an nRF52 as the one that gives the clock, bit by bit on two lines that everybody only pulls low.

use super::bus::{Desk, Kind};
use super::Events;

const STOPPED: Events = 1 << 1;
const HEARD: Events = 1 << 2;
const SENT: Events = 1 << 7;
const WRONG: Events = 1 << 9;
const BETWEEN: Events = 1 << 14;
const RESTS: Events = 1 << 18;
const HEARS: Events = 1 << 19;
const SENDS: Events = 1 << 20;
const LAST_IN: Events = 1 << 23;
const LAST_OUT: Events = 1 << 24;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Does {
    #[default]
    Rests,
    /// Both lines are let go, then the data line falls, then the clock.
    Begins(u8),
    /// The clock is low, and something is missing to go on.
    Waits,
    /// A bit of a byte, the ninth being the answer: just fallen, low, going up, or high.
    Falls(u8),
    Low(u8),
    Rises(u8),
    High(u8),
    Ends(u8),
}

/// What it was told to do next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Send,
    Hear,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Twi {
    does: Does,
    due: u64,
    /// It goes this way now, and this one after the byte that is on its way.
    way: Way,
    next: Option<Way>,
    stops: bool,
    is_paused: bool,
    shift: u8,
    is_address: bool,
    /// It hears the byte that is on its way.
    hears: bool,
    /// The other one refused a byte, so nothing goes on until it ends.
    is_refused: bool,
    clock: bool,
    line: bool,
    around: [bool; 2],
}

impl Default for Twi {
    fn default() -> Twi {
        Twi {
            does: Does::Rests,
            due: u64::MAX,
            way: Way::Send,
            next: None,
            stops: false,
            is_paused: false,
            shift: 0,
            is_address: false,
            hears: false,
            is_refused: false,
            clock: true,
            line: true,
            around: [true; 2],
        }
    }
}

/// Cycles of a quarter of a bit.
fn quarter(d: &Desk) -> u64 {
    let steps = (1u64 << 33) / u64::from(d.speed.max(1 << 20));
    // The dividers that there are come out as even ones.
    (steps + 2) / 4 * 2
}

impl Twi {
    pub fn is_at_work(&self) -> bool {
        self.does != Does::Rests
    }

    /// It is switched off or on, and lets go of everything.
    pub fn stop_all(&mut self) {
        *self = Twi { around: self.around, ..Twi::default() };
    }

    fn go(&mut self, does: Does, due: u64) {
        (self.does, self.due) = (does, due);
    }

    pub fn next(&self) -> u64 {
        self.due
    }

    fn has_lists(d: &Desk) -> bool {
        d.kind == Kind::TwiLists
    }

    pub fn task(&mut self, d: &mut Desk, at: u32, now: u64) -> Events {
        let mut events = 0;
        match at {
            0x00 | 0x08 => {
                let way = if at == 0 { Way::Hear } else { Way::Send };
                if Twi::has_lists(d) {
                    let list = if at == 0 { &mut d.hears } else { &mut d.sends };
                    list.begin();
                    list.amount = 0;
                    events |= if at == 0 { HEARS } else { SENDS };
                }
                (self.next, self.is_paused) = (Some(way), false);
            }
            0x14 if self.does == Does::Rests && self.next.is_none() => return STOPPED,
            0x14 => (self.stops, self.is_paused) = (true, false),
            0x1C => {
                self.is_paused = true;
                if matches!(self.does, Does::Waits | Does::Rests) {
                    events |= RESTS;
                }
            }
            0x20 => self.is_paused = false,
            _ => {}
        }
        events | self.go_on(d, now)
    }

    /// Goes on if it waits and has what it needs.
    pub fn go_on(&mut self, d: &mut Desk, now: u64) -> Events {
        let q = quarter(d);
        match self.does {
            Does::Rests if self.next.is_some() && self.around == [true; 2] => {
                self.go(Does::Begins(1), now + q);
                0
            }
            Does::Waits => self.choose(d, now),
            _ => 0,
        }
    }

    fn choose(&mut self, d: &mut Desk, now: u64) -> Events {
        let q = quarter(d);
        if self.is_address {
            self.byte(u8::from(self.way == Way::Hear) | (d.address as u8) << 1, false, now, q);
            return 0;
        }
        if self.stops {
            self.go(Does::Ends(0), now + q);
            return 0;
        }
        if self.is_paused {
            return 0;
        }
        if self.next.is_some() {
            self.go(Does::Begins(0), now + q);
            return 0;
        }
        if self.is_refused {
            return 0;
        }
        match self.way {
            Way::Send => {
                if let Some(byte) = d.waits.take() {
                    self.byte(byte, false, now, q);
                    if Twi::has_lists(d) && d.sends.left == 0 {
                        d.sends.amount = d.sends.done();
                        return LAST_OUT | self.shorts(d, [7, 8, 9], Way::Hear);
                    }
                } else if Twi::has_lists(d) {
                    d.fetches = d.sends.left > 0;
                }
            }
            Way::Hear if Twi::has_lists(d) => {
                // The last byte may still be on its way to the list.
                let left = d.hears.left - u32::from(d.puts.is_some());
                if left > 0 {
                    self.byte(0xFF, true, now, q);
                    if left == 1 {
                        return LAST_IN | self.shorts(d, [10, 11, 12], Way::Send);
                    }
                }
            }
            Way::Hear if d.heard[1].is_none() => self.byte(0xFF, true, now, q),
            Way::Hear => {}
        }
        0
    }

    /// What follows by itself from the last byte of a list: the other way, a pause, or the end.
    fn shorts(&mut self, d: &mut Desk, bits: [u32; 3], other: Way) -> Events {
        let [begins, pauses, stops] = bits.map(|b| d.shorts >> b & 1 != 0);
        self.stops |= stops;
        self.is_paused |= pauses;
        if !begins {
            return 0;
        }
        self.next = Some(other);
        let list = if other == Way::Hear { &mut d.hears } else { &mut d.sends };
        list.begin();
        list.amount = 0;
        if other == Way::Hear { HEARS } else { SENDS }
    }

    fn byte(&mut self, value: u8, hears: bool, now: u64, q: u64) {
        (self.shift, self.hears) = (value, hears);
        self.put(0);
        self.go(Does::Low(0), now + 2 * q);
    }

    /// Puts a bit on the line while the clock is low.
    fn put(&mut self, bit: u8) {
        self.clock = false;
        self.line = match (bit, self.hears) {
            // The last byte that it wants is not answered.
            (8, true) => self.stops || self.next.is_some(),
            (8, false) | (_, true) => true,
            _ => self.shift >> 7 != 0,
        };
    }

    fn wait(&mut self, d: &mut Desk, now: u64) -> Events {
        self.clock = false;
        self.go(Does::Waits, u64::MAX);
        let rests = if self.is_paused && !self.is_address { RESTS } else { 0 };
        rests | self.go_on(d, now)
    }

    pub fn look(&mut self, d: &mut Desk, now: u64) -> Events {
        let q = quarter(d);
        match self.does {
            _ if self.due > now => {}
            Does::Rests | Does::Waits | Does::Rises(_) => self.due = u64::MAX,
            // For a start in the middle of a talk both lines go up first.
            Does::Begins(0) => {
                self.line = true;
                self.go(Does::Begins(3), now + q);
            }
            Does::Begins(3) => {
                self.clock = true;
                self.go(Does::Begins(1), now + 2 * q);
            }
            Does::Begins(1) => {
                if !self.around[0] {
                    // Somebody still holds the clock.
                    self.due = now + q;
                    return 0;
                }
                self.line = false;
                self.go(Does::Begins(2), now + 2 * q);
            }
            Does::Begins(_) => {
                self.way = self.next.take().unwrap_or(self.way);
                (self.is_address, self.is_refused) = (true, false);
                if !Twi::has_lists(d) {
                    d.heard = [None; 2];
                }
                return self.wait(d, now);
            }
            Does::Falls(bit) => {
                self.put(bit);
                self.go(Does::Low(bit), now + q);
            }
            Does::Low(bit) => {
                self.clock = true;
                self.go(Does::Rises(bit), u64::MAX);
                if self.around[0] {
                    self.rose(now, q);
                }
            }
            Does::High(bit) => return self.after(d, bit, now, q),
            Does::Ends(0) => {
                self.line = false;
                self.go(Does::Ends(1), now + q);
            }
            Does::Ends(1) => {
                self.clock = true;
                self.go(Does::Ends(2), now + 2 * q);
            }
            Does::Ends(_) => {
                self.line = true;
                if Twi::has_lists(d) {
                    let list = if self.way == Way::Hear { &mut d.hears } else { &mut d.sends };
                    list.amount = list.done();
                }
                self.stops = false;
                d.waits = None;
                self.is_refused = false;
                self.go(Does::Rests, u64::MAX);
                return STOPPED | self.go_on(d, now);
            }
        }
        0
    }

    fn rose(&mut self, now: u64, q: u64) {
        if let Does::Rises(bit) = self.does {
            self.go(Does::High(bit), now + 2 * q);
        }
    }

    /// The clock was high for long enough.
    fn after(&mut self, d: &mut Desk, bit: u8, now: u64, q: u64) -> Events {
        let level = self.around[1];
        let mut events = 0;
        if bit < 8 {
            self.shift = self.shift << 1 | u8::from(level);
            self.clock = false;
            self.go(Does::Falls(bit + 1), now + q);
            if bit == 7 && self.hears && !Twi::has_lists(d) {
                events |= self.between(d);
            }
            return events;
        }
        if self.hears {
            if Twi::has_lists(d) {
                d.puts = Some(self.shift);
            } else {
                let place = usize::from(d.heard[0].is_some());
                d.heard[place] = Some(self.shift);
                events |= HEARD;
            }
        } else if level {
            d.source |= if self.is_address { 1 << 1 } else { 1 << 2 };
            self.is_refused = true;
            self.next = None;
            d.waits = None;
            events |= WRONG;
        } else if !self.is_address && !Twi::has_lists(d) {
            events |= SENT | self.between(d);
        }
        self.is_address = false;
        events | self.wait(d, now)
    }

    /// Between two bytes, a program that takes them one by one can pause it or end it.
    fn between(&mut self, d: &Desk) -> Events {
        self.is_paused |= d.shorts & 1 != 0;
        self.stops |= d.shorts & 2 != 0;
        BETWEEN
    }

    pub fn level(&self, k: usize) -> Option<bool> {
        [self.clock, self.line].get(k).copied()
    }

    pub fn see(&mut self, d: &mut Desk, k: usize, level: bool, now: u64) -> Events {
        if k > 1 {
            return 0;
        }
        self.around[k] = level;
        if k == 0 && level {
            self.rose(now, quarter(d));
        }
        if self.does == Does::Rests { self.go_on(d, now) } else { 0 }
    }
}
