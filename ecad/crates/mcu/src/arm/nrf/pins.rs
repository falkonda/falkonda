//! The pins of an nRF52, and the channels that tell of edges at them or make some (GPIOTE).

use crate::Pin;

const MOST: usize = 48;

/// A part has a pin: the pin, the number of the part, and which of its pins that is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Joint {
    pub pin: u8,
    pub id: u8,
    pub k: u8,
}

#[derive(Clone, Debug)]
pub(super) struct Pins {
    /// How each pin is set.
    set: [u32; MOST],
    out: u64,
    latch: u64,
    /// Whether the latch counts, and not the pins as they are, for each port.
    holds: [bool; 2],
    /// Whether a pin of a port was sensed.
    detected: [bool; 2],
    pub does: [Pin; MOST],
    /// The levels that others make, and those that are there.
    around: u64,
    levels: u64,
    pub watched: u64,
    pub joints: Vec<Joint>,
    /// Parts whose pins somebody looks at.
    seen: u64,
    /// The channels for edges, and the levels of those that make them.
    edges: [u32; 8],
    edge_out: u8,
    /// Two pins belong to the antenna for NFC, and the program wanted them for something else.
    pub is_near: bool,
    pub is_refused: bool,
}

const NEAR: u64 = 3 << 9;

impl Pins {
    pub fn new() -> Pins {
        Pins {
            set: [2; MOST],
            out: 0,
            latch: 0,
            holds: [false; 2],
            detected: [false; 2],
            does: [Pin::Free; MOST],
            around: 0,
            levels: 0,
            watched: 0,
            joints: Vec::new(),
            seen: 0,
            edges: [0; 8],
            edge_out: 0,
            is_near: false,
            is_refused: false,
        }
    }

    /// Takes over what is around from before a reset.
    pub fn keep(&mut self, old: &Pins) {
        (self.around, self.levels, self.watched, self.does) = (old.around, old.levels, old.watched, old.does);
    }

    /// Where a port has its registers, and the first bit of its pins.
    fn port(at: u32) -> (u32, usize) {
        match at {
            0x800.. => (at - 0x300, 1),
            _ => (at, 0),
        }
    }

    pub fn read(&self, at: u32) -> u32 {
        let (at, port) = Pins::port(at);
        let half = |bits: u64| (bits >> (32 * port)) as u32;
        match at {
            0x504..=0x50C => half(self.out),
            0x510 => half((0..MOST).fold(0, |all, p| all | u64::from(self.sees(p)) << p)),
            0x514..=0x51C => half(self.set.iter().enumerate().fold(0, |all, (p, s)| all | u64::from(s & 1) << p)),
            0x520 => half(self.latch),
            0x524 => self.holds[port].into(),
            0x700..=0x77C => self.set.get((at as usize - 0x700) / 4 + 32 * port).copied().unwrap_or(0),
            _ => 0,
        }
    }

    /// Gives the pins that may do something else now.
    pub fn write(&mut self, at: u32, value: u32) -> u64 {
        let (at, port) = Pins::port(at);
        let low = 32 * port;
        let bits = u64::from(value) << low;
        let whole = 0xFFFF_FFFF << low;
        let all = (1u64 << MOST) - 1;
        let was = self.out;
        match at {
            0x504 => self.out = self.out & !whole | bits & all,
            0x508 => self.out |= bits & all,
            0x50C => self.out &= !bits,
            0x514..=0x51C => {
                let mut other = 0;
                for p in low..(low + 32).min(MOST) {
                    let bit = bits >> p & 1 != 0;
                    let new = match at {
                        0x514 => bit,
                        0x518 => bit || self.set[p] & 1 != 0,
                        _ => !bit && self.set[p] & 1 != 0,
                    };
                    if new != (self.set[p] & 1 != 0) {
                        self.set[p] ^= 1;
                        other |= 1 << p;
                    }
                }
                return other;
            }
            0x520 => {
                self.latch &= !bits;
                // What is still sensed stays.
                self.sense();
                self.detected[port] = false;
            }
            0x524 => self.holds[port] = value & 1 != 0,
            0x700..=0x77C => {
                let p = (at as usize - 0x700) / 4 + low;
                if let Some(set) = self.set.get_mut(p) {
                    *set = value & 0x3_070F;
                    return 1 << p;
                }
            }
            _ => {}
        }
        was ^ self.out
    }

    /// The level of a pin, if its input is switched on.
    fn sees(&self, p: usize) -> bool {
        self.set[p] & 2 == 0 && self.levels >> p & 1 != 0
    }

    // Edges.

    pub fn read_edges(&self, at: u32) -> u32 {
        if (0x510..0x530).contains(&at) { self.edges[(at as usize - 0x510) / 4] } else { 0 }
    }

    /// Gives whether pins may do something else now.
    pub fn write_edges(&mut self, at: u32, value: u32) -> bool {
        if !(0x510..0x530).contains(&at) {
            return false;
        }
        let k = (at as usize - 0x510) / 4;
        let is_same_pin = self.edges[k] & 0x3F03 == value & 0x3F03;
        self.edges[k] = value & 0x13_3F03;
        if value & 3 == 3 && !is_same_pin {
            let bit = 1 << k;
            self.edge_out = if value >> 20 & 1 != 0 { self.edge_out | bit } else { self.edge_out & !bit };
        }
        true
    }

    fn pin_of(edge: u32) -> usize {
        (edge >> 8 & 0x3F) as usize
    }

    /// Makes an edge. Gives its pin.
    pub fn task(&mut self, at: u32) -> Option<usize> {
        let k = (at / 4 % 12) as usize;
        let edge = *self.edges.get(k)?;
        if edge & 3 != 3 {
            return None;
        }
        let bit = 1u8 << k;
        match (at / 0x30, edge >> 16 & 3) {
            (0, 1) | (1, _) => self.edge_out |= bit,
            (0, 2) | (2, _) => self.edge_out &= !bit,
            (0, 3) => self.edge_out ^= bit,
            _ => return None,
        }
        Some(Pins::pin_of(edge))
    }

    /// The channels that listen to a pin and to such an edge.
    pub fn happened(&self, pin: usize, level: bool) -> u32 {
        let polarity = if level { 1 } else { 2 };
        let is_heard = self.set[pin] & 2 == 0;
        let hears = |e: &u32| is_heard && e & 3 == 1 && Pins::pin_of(*e) == pin && e >> 16 & polarity != 0;
        self.edges.iter().enumerate().fold(0, |all, (k, e)| all | u32::from(hears(e)) << k)
    }

    fn sense(&mut self) -> u64 {
        let is_sensed = |p: usize| match self.set[p] >> 16 & 3 {
            2 => self.sees(p),
            3 => self.set[p] & 2 == 0 && !self.sees(p),
            _ => false,
        };
        let now = (0..MOST).fold(0, |all, p| all | u64::from(is_sensed(p)) << p);
        self.latch |= now;
        now
    }

    /// Whether a pin of a port is sensed, where none was before.
    pub fn detects(&mut self) -> bool {
        let now = self.sense();
        let mut is_new = false;
        for port in 0..2 {
            let bits = if self.holds[port] { self.latch } else { now };
            let is = bits >> (32 * port) & 0xFFFF_FFFF != 0;
            is_new |= is && !self.detected[port];
            self.detected[port] = is;
        }
        is_new
    }

    // Levels.

    /// A part has these pins from now on. Gives whether that is new.
    pub fn join(&mut self, id: usize, pins: &[u32]) -> bool {
        let own = |j: &Joint| usize::from(j.id) == id;
        let new = pins.iter().enumerate().filter(|(_, p)| *p >> 31 == 0 && (**p as usize & 63) < MOST);
        let new = new.map(|(k, p)| Joint { pin: (p & 63) as u8, id: id as u8, k: k as u8 });
        if self.joints.iter().filter(|j| own(j)).copied().eq(new.clone()) {
            return false;
        }
        let new: Vec<Joint> = new.collect();
        self.joints.retain(|j| !own(j));
        self.joints.extend(new);
        true
    }

    /// Remembers whether somebody looks at the pins of a part. Gives whether that is new.
    pub fn is_seen(&mut self, id: usize, is: bool) -> bool {
        let was = self.seen >> id & 1 != 0;
        self.seen = self.seen & !(1 << id) | u64::from(is) << id;
        was != is
    }

    /// What a pin does, if a part drives it to a level or nobody does. Gives whether that is new.
    pub fn see(&mut self, pin: usize, part: Option<bool>) -> bool {
        let made = self.edges.iter().position(|e| e & 3 == 3 && Pins::pin_of(*e) == pin);
        let set = self.set[pin];
        let own = (set & 1 != 0).then_some(self.out >> pin & 1 != 0);
        let level = made.map(|k| self.edge_out >> k & 1 != 0).or(part).or(own);
        let drive = set >> 8 & 7;
        let does = match level {
            _ if self.is_near && NEAR >> pin & 1 != 0 => {
                self.is_refused |= level.is_some() || set & 2 == 0;
                Pin::Free
            }
            Some(true) if drive < 6 => Pin::High,
            Some(false) if !matches!(drive, 4 | 5) => Pin::Low,
            _ => match set >> 2 & 3 {
                1 => Pin::Down,
                3 => Pin::Up,
                _ => Pin::Free,
            },
        };
        std::mem::replace(&mut self.does[pin], does) != does
    }

    /// Whether a pin drives with its strong transistor.
    pub fn is_strong(&self, pin: usize) -> bool {
        match (self.does[pin], self.set[pin] >> 8 & 7) {
            (Pin::Low, drive) => matches!(drive, 1 | 3 | 7),
            (_, drive) => matches!(drive, 2 | 3 | 5),
        }
    }

    pub fn set_around(&mut self, pin: usize, level: bool) {
        self.around = self.around & !(1 << pin) | u64::from(level) << pin;
    }

    /// The level that a pin has now, if that is another one than before.
    pub fn edge(&mut self, pin: usize) -> Option<bool> {
        let old = self.levels >> pin & 1 != 0;
        let new = match self.does[pin] {
            Pin::High => true,
            Pin::Low => false,
            _ if self.watched >> pin & 1 != 0 => self.around >> pin & 1 != 0,
            Pin::Up => true,
            Pin::Down => false,
            // Nothing is there, so it stays.
            Pin::Free => old,
        };
        self.levels ^= u64::from(old != new) << pin;
        (old != new).then_some(new)
    }
}
