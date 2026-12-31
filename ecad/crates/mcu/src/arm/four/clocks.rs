//! The clocks of an STM32F4, and which of its parts have one.

use crate::arm::model::Kind;

/// Seconds until a quartz swings well, and until a PLL is ready.
const SWINGS: f64 = 1e-3;
const LOCKS: f64 = 100e-6;
/// The clock that it makes itself.
pub const INNER: f64 = 16e6;
pub const SLOW_INNER: f64 = 32e3;
pub const SLOW_QUARTZ: f64 = 32768.0;

/// Places of the registers, in words.
const CONTROL: usize = 0;
const LOCK: usize = 1;
const CONFIG: usize = 2;
const LISTENS: usize = 3;
const RENEW: usize = 4;
const ON: usize = 12;
const BACKUP: usize = 28;
const STATUS: usize = 29;
const LOCK_SOUND: usize = 33;
const LOCK_SAI: usize = 34;
const CHOICE: usize = 35;
const CHOICE_TWO: usize = 37;

/// Parts of each sort, a bit for each, from the first one on.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Set {
    pub timers: u16,
    pub serials: u16,
    pub buses: u8,
    pub wires: u8,
    pub samplers: u8,
    pub movers: u8,
    pub ports: u16,
}

impl Set {
    /// Those that a kind of chip has.
    pub fn of(kind: Kind) -> Set {
        use Kind::{F401, F405, F407, F410, F411, F412, F413, F446};
        let (timers, serials, buses) = match kind {
            F401 => (0x71F, 0x23, 0x0F),
            F411 => (0x71F, 0x23, 0x1F),
            F410 => (0x531, 0x23, 0x13),
            F412 => (0x3FFF, 0x27, 0x1F),
            F413 => (0x3FFF, 0x3FF, 0x1F),
            F405 | F407 => (0x3FFF, 0x3F, 0x07),
            F446 => (0x3FFF, 0x3F, 0x0F),
            _ => (0x3FFF, 0xFF, 0x3F),
        };
        let has_three = !matches!(kind, F401 | F410 | F411 | F412 | F413);
        Set {
            timers,
            serials,
            buses,
            wires: if kind == F410 { 3 } else { 7 },
            samplers: if has_three { 7 } else { 1 },
            movers: 3,
            ports: 0x7FF,
        }
    }

    /// By the bits that stand for them in registers of three ways: the fast one, and the two for the parts.
    fn read(fast: u32, one: u32, two: u32) -> Set {
        let bit = |from: u32, k: u32, to: u32| (from >> k & 1) << to;
        let timers = (one & 0x3F) << 1
            | (one >> 6 & 7) << 11
            | bit(two, 0, 0)
            | bit(two, 1, 7)
            | (two >> 16 & 7) << 8;
        let serials = bit(two, 4, 0)
            | (one >> 17 & 15) << 1
            | bit(two, 5, 5)
            | (one >> 30) << 6
            | (two >> 6 & 3) << 8;
        let buses = bit(two, 12, 0) | (one >> 14 & 3) << 1 | bit(two, 13, 3) | (two >> 20 & 3) << 4;
        Set {
            timers: timers as u16,
            serials: serials as u16,
            buses: buses as u8,
            wires: (one >> 21 & 7) as u8,
            samplers: (two >> 8 & 7) as u8,
            movers: (fast >> 21 & 3) as u8,
            ports: (fast & 0x7FF) as u16,
        }
    }

    pub fn and(self, other: Set) -> Set {
        Set {
            timers: self.timers & other.timers,
            serials: self.serials & other.serials,
            buses: self.buses & other.buses,
            wires: self.wires & other.wires,
            samplers: self.samplers & other.samplers,
            movers: self.movers & other.movers,
            ports: self.ports & other.ports,
        }
    }

    fn count(self) -> u32 {
        let small = [self.buses, self.wires, self.samplers, self.movers].map(u8::count_ones);
        // Movers and ports count for more and less than the others.
        self.timers.count_ones() + self.serials.count_ones() + small.iter().sum::<u32>() + self.ports.count_ones() / 2
    }
}

/// The numbers of the bits that are set.
pub fn bits(mut set: u32) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        let k = set.trailing_zeros();
        set &= set.wrapping_sub(1);
        (k < 32).then_some(k as usize)
    })
}

#[derive(Clone, Debug)]
pub struct Clocks {
    words: [u32; 40],
    kind: Kind,
    pub quartz: Option<f64>,
    /// The moments at which the quartz and the three PLLs are ready.
    ready: [f64; 4],
    pub on: Set,
}

/// Where the bit is that switches each of them on. The next one says that it is ready.
const SWITCHES: [u32; 4] = [16, 24, 26, 28];

impl Clocks {
    pub fn new(kind: Kind, quartz: Option<f64>) -> Clocks {
        let mut words = [0; 40];
        words[CONTROL] = 0x83;
        words[LOCK] = 0x2400_3010;
        words[LOCK_SOUND] = 0x2400_3000;
        words[LOCK_SAI] = 0x2400_3000;
        words[STATUS] = 0x0E00_0000;
        words[ON] = if matches!(kind, Kind::F405 | Kind::F407 | Kind::F427 | Kind::F469) { 1 << 20 } else { 0 };
        Clocks { words, kind, quartz, ready: [f64::INFINITY; 4], on: Set::default() }
    }

    /// Those of a new start, with what a battery keeps and with why it began.
    pub fn begin_again(&mut self, why: u32) {
        let (backup, status) = (self.words[BACKUP], self.words[STATUS] & 0xFE00_0000);
        *self = Clocks::new(self.kind, self.quartz);
        self.words[BACKUP] = backup;
        self.words[STATUS] = status | why;
    }

    fn is_ready(&self, k: usize, now: f64) -> bool {
        self.words[CONTROL] >> SWITCHES[k] & 1 != 0 && now >= self.ready[k]
    }

    /// When one of them is ready next.
    pub fn next(&self) -> f64 {
        self.ready.into_iter().filter(|r| *r > 0.0).fold(f64::INFINITY, f64::min)
    }

    /// Takes note of those that are ready by now. Gives whether there is a new one.
    pub fn look(&mut self, now: f64) -> bool {
        let mut is_other = false;
        for ready in self.ready.iter_mut().filter(|r| **r > 0.0 && **r <= now) {
            *ready = 0.0;
            is_other = true;
        }
        is_other
    }

    /// What the processor runs from: 0 its own clock, 1 the quartz, 2 the PLL, 3 its other way out.
    fn source(&self, now: f64) -> u32 {
        match self.words[CONFIG] & 3 {
            1 if self.is_ready(0, now) => 1,
            2 if self.is_ready(1, now) => 2,
            3 if self.is_ready(1, now) && self.kind == Kind::F446 => 3,
            _ => 0,
        }
    }

    /// What the PLL makes inside of it, before it divides that.
    fn lock(&self) -> f64 {
        let c = self.words[LOCK];
        let from = if c >> 22 & 1 != 0 { self.quartz.unwrap_or(0.0) } else { INNER };
        from / f64::from((c & 63).max(1)) * f64::from(c >> 6 & 511)
    }

    /// Cycles per second of the processor.
    pub fn hz(&self, now: f64) -> f64 {
        let c = self.words[LOCK];
        let core = match self.source(now) {
            1 => self.quartz.unwrap_or(INNER),
            2 => self.lock() / f64::from(2 * ((c >> 16 & 3) + 1)),
            3 => self.lock() / f64::from((c >> 28 & 7).max(2)),
            _ => INNER,
        };
        let by = self.words[CONFIG] >> 4 & 15;
        let by = if by & 8 == 0 { 1 } else { [2, 4, 8, 16, 64, 128, 256, 512][(by & 7) as usize] };
        (core / f64::from(by)).max(1.0)
    }

    /// The clock for USB and random numbers, which should be 48 MHz.
    pub fn usb(&self, now: f64) -> f64 {
        let from = |word: u32, base: f64| base * f64::from(word >> 6 & 511);
        let base = |by: u32| {
            let is_quartz = self.words[LOCK] >> 22 & 1 != 0;
            (if is_quartz { self.quartz.unwrap_or(0.0) } else { INNER }) / f64::from(by.max(1))
        };
        let own = self.words[LOCK] & 63;
        let (sound, sai) = (self.words[LOCK_SOUND], self.words[LOCK_SAI]);
        let other = match self.kind {
            Kind::F446 if self.words[CHOICE_TWO] >> 27 & 1 != 0 => {
                Some((3, from(sai, base(sai & 63)) / f64::from(2 * ((sai >> 16 & 3) + 1))))
            }
            Kind::F469 if self.words[CHOICE] >> 27 & 1 != 0 => {
                Some((3, from(sai, base(own)) / f64::from(2 * ((sai >> 16 & 3) + 1))))
            }
            Kind::F412 | Kind::F413 if self.words[CHOICE_TWO] >> 27 & 1 != 0 => {
                Some((2, from(sound, base(sound & 63)) / f64::from((sound >> 24 & 15).max(2))))
            }
            _ => None,
        };
        let (k, hz) = other.unwrap_or((1, self.lock() / f64::from((self.words[LOCK] >> 24 & 15).max(2))));
        if self.is_ready(k, now) { hz } else { 0.0 }
    }

    /// The clock of the calendar, or 0.
    pub fn calendar(&self) -> f64 {
        let c = self.words[BACKUP];
        if c >> 15 & 1 == 0 {
            return 0.0;
        }
        match c >> 8 & 3 {
            1 if c & 1 != 0 => SLOW_QUARTZ,
            2 if self.words[STATUS] & 1 != 0 => SLOW_INNER,
            3 => self.quartz.unwrap_or(0.0) / f64::from((self.words[CONFIG] >> 16 & 31).max(2)),
            _ => 0.0,
        }
    }

    /// Cycles of the processor for each of the two ways to the parts, and for the timers on them.
    pub fn slow(&self) -> [u64; 4] {
        let c = self.words[CONFIG];
        let part = |bits: u32| if bits & 4 == 0 { 1 } else { 2 << (bits & 3) };
        let (one, two) = (part(c >> 10 & 7), part(c >> 13 & 7));
        // The timers run twice as fast as the other parts on their way, or four times if the program wants that.
        let more = if self.words[CHOICE] >> 24 & 1 != 0 { 4 } else { 2 };
        [one, two, (one / more).max(1), (two / more).max(1)]
    }

    pub fn is_fast_on(&self, bit: u32) -> bool {
        self.words[ON] >> bit & 1 != 0
    }

    /// Bits of the second of the fast ways, and of the two for the parts.
    pub fn is_on(&self, way: usize, bit: u32) -> bool {
        self.words[ON + way] >> bit & 1 != 0
    }

    /// How much of all its parts has a clock.
    pub fn clocked(&self) -> f64 {
        f64::from(self.on.count()) / f64::from(Set::of(self.kind).count())
    }

    pub fn read(&self, at: u32, now: f64) -> u32 {
        let k = at as usize / 4;
        let word = self.words.get(k).copied().unwrap_or(0);
        match k {
            CONTROL => {
                let ready = (0..4).filter(|k| self.is_ready(*k, now)).fold(0, |all, k| all | 2 << SWITCHES[k]);
                word | (word & 1) << 1 | ready
            }
            CONFIG => word & !12 | self.source(now) << 2,
            // The slow ones are ready as soon as they are wanted.
            BACKUP | STATUS => word | (word & 1) << 1,
            _ => word,
        }
    }

    /// Gives the parts that are put back to how they begin.
    pub fn write(&mut self, at: u32, value: u32, now: f64) -> Set {
        let k = at as usize / 4;
        let Some(word) = self.words.get_mut(k) else { return Set::default() };
        match k {
            CONTROL => {
                let new = value & !*word;
                *word = value & 0x150D_00F9 | *word & 0xFF00;
                for (k, switch) in SWITCHES.into_iter().enumerate() {
                    if new >> switch & 1 != 0 {
                        let is_there = k != 0 || self.quartz.is_some();
                        let long = if k == 0 { SWINGS } else { LOCKS };
                        self.ready[k] = if is_there { now + long } else { f64::INFINITY };
                    }
                }
            }
            LISTENS => *word = value & 0x7F00,
            BACKUP => *word = if value >> 16 & 1 != 0 { 1 << 16 } else { value & 0x830D },
            STATUS => *word = if value >> 24 & 1 != 0 { value & 1 } else { *word & 0xFE00_0000 | value & 1 },
            _ => *word = value,
        }
        self.on = Set::read(self.words[ON], self.words[ON + 4], self.words[ON + 5]).and(Set::of(self.kind));
        if (RENEW..RENEW + 6).contains(&k) {
            return Set::read(self.words[RENEW], self.words[RENEW + 4], self.words[RENEW + 5]).and(Set::of(self.kind));
        }
        Set::default()
    }

    /// After a deep sleep it runs from its own clock again.
    pub fn wake(&mut self) {
        self.words[CONTROL] = self.words[CONTROL] & !(0x150D_0000) | 1;
        self.words[CONFIG] &= !3;
        self.ready = [f64::INFINITY; 4];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quartz_and_the_pll_give_what_the_sheet_says() {
        let mut c = Clocks::new(Kind::F411, Some(25e6));
        assert_eq!(c.hz(0.0), 16e6);
        // 25 MHz / 25 * 192 / 2 = 96 MHz, and a fourth of it for USB.
        c.write(0x04, 25 | 192 << 6 | 1 << 22 | 4 << 24, 0.0);
        c.write(0x00, 0x83 | 1 << 16, 0.0);
        assert!(c.read(0, 0.5e-3) >> 17 & 1 == 0 && c.read(0, 1.1e-3) >> 17 & 1 == 1);
        c.write(0x00, 0x83 | 1 << 16 | 1 << 24, 2e-3);
        c.write(0x08, 2 | 4 << 10, 2e-3);
        assert_eq!((c.hz(2.05e-3), c.hz(2.2e-3)), (16e6, 96e6));
        assert_eq!((c.usb(2.05e-3), c.usb(2.2e-3)), (0.0, 48e6));
        assert_eq!((c.slow(), c.read(8, 2.2e-3) & 15), ([2, 1, 1, 1], 10));
    }

    #[test]
    fn parts_are_switched_on_by_their_bits() {
        let mut c = Clocks::new(Kind::F411, None);
        c.write(0x40, 1 | 1 << 17 | 1 << 21, 0.0);
        c.write(0x44, 1 | 1 << 8 | 1 << 18, 0.0);
        assert_eq!((c.on.timers, c.on.serials, c.on.wires, c.on.samplers), (0b100_0000_0011, 2, 1, 1));
        let renewed = c.write(0x20, 1 << 17, 0.0);
        assert_eq!((renewed.serials, renewed.timers), (2, 0));
        assert_eq!(bits(0b1010).collect::<Vec<_>>(), [1, 3]);
    }
}
