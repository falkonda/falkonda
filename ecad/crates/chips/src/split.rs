//! Switches for I²C, which put several buses behind one: TCA9548A, PCA9546A, PCA9547 and their like.
//!
//! A real one joins the lines by transistors. Here it pulls a line down on one side while somebody
//! pulls it down on the other, which looks the same to all that hang there. No data sheet of these was
//! read for this file; its register was compared with the driver of Linux 7.4, i2c-mux-pca954x.c.

use ecad_say::word;
use crate::slave::{SCL, SDA, all_addresses};
use crate::{Act, Change, Drive, Model, PLAIN, Talks, Wire};

const PINS: &[&str] = &[
    "SDA", "SCL|SCK", "A0", "A1", "A2", "RESET|RST", "SD0|SDA0", "SC0|SCL0|SCK0", "SD1|SDA1", "SC1|SCL1|SCK1", "SD2|SDA2",
    "SC2|SCL2|SCK2", "SD3|SDA3", "SC3|SCL3|SCK3", "SD4|SDA4", "SC4|SCL4|SCK4", "SD5|SDA5", "SC5|SCL5|SCK5", "SD6|SDA6",
    "SC6|SCL6|SCK6", "SD7|SDA7", "SC7|SCL7|SCK7",
];
const RESET: usize = 5;
const FIRST: usize = 6;

pub const MODELS: &[Model] = &[
    Model {
        names: &["TCA9548", "PCA9548", "PCA9547", "PCA9847", "PCA9848", "TCA9848"],
        pins: PINS,
        listens: &[2, 3, 4, 5],
        numbers: &[
            (24, &[23, 22, 1, 2, 21, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 15, 16, 17, 18, 19, 20]),
            (25, &[20, 19, 22, 23, 18, 24, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 16, 17]),
        ],
        least: 1.65,
        ohms: 10.0,
        lacks: word!("it pulls lines down itself instead of joining them"),
        make: |name| Box::new(Split::new(name)),
        ..PLAIN
    },
    Model {
        names: &["TCA9546", "PCA9546", "PCA9545", "TCA9545", "PCA9544", "TCA9544", "PCA9543", "PCA9646"],
        pins: PINS,
        listens: &[2, 3, 4, 5],
        numbers: &[
            (16, &[15, 14, 1, 2, 13, 3, 4, 5, 6, 7, 9, 10, 11, 12, 0, 0, 0, 0, 0, 0, 0, 0]),
            (20, &[19, 18, 1, 2, 3, 0, 5, 6, 8, 9, 12, 13, 15, 16, 0, 0, 0, 0, 0, 0, 0, 0]),
        ],
        least: 1.65,
        ohms: 10.0,
        lacks: word!("it pulls lines down itself instead of joining them, and its alarms are missing"),
        make: |name| Box::new(Split::new(name)),
        ..PLAIN
    },
];

/// How long after it lets go of a line that must have risen. If it hasn't, somebody else holds it.
const RISES: f64 = 1e-6;

/// One of the two lines, on the side of the processor and behind each switch.
#[derive(Clone, Debug, Default)]
struct Line {
    high: [bool; 9],
    /// Where it is held low, while it pulls all others.
    from: Option<usize>,
    pulls: [bool; 9],
    looks: Option<f64>,
}

#[derive(Clone, Debug)]
struct Split {
    /// One at a time, chosen by its number, and the bit that says that there is one.
    is_one: Option<u8>,
    count: usize,
    has_power: bool,
    is_reset: bool,
    straps: u8,
    told: u8,
    /// Which are joined.
    joined: u16,
    lines: [Line; 2],
    wire: Wire,
}

impl Split {
    fn new(name: &str) -> Split {
        let is = |all: &[&str]| all.iter().any(|n| name.contains(n));
        let is_one = if is(&["9547", "9847"]) { Some(8) } else { is(&["9544"]).then_some(4) };
        let high = Line { high: [true; 9], ..Line::default() };
        Split {
            is_one,
            count: if is(&["48", "9547", "9847"]) && !is(&["9546", "9544"]) { 8 } else if is(&["9543"]) { 2 } else { 4 },
            has_power: false,
            is_reset: false,
            straps: 0,
            told: 0,
            joined: 1,
            lines: [high.clone(), high],
            wire: Wire::default(),
        }
    }

    fn starts(&mut self) {
        // The one with eight begins with its first one joined.
        self.told = if self.is_one == Some(8) { 8 } else { 0 };
        self.wire.reset();
    }

    fn join(&mut self, now: f64, out: &mut Vec<Change>) {
        let chosen = match self.is_one {
            _ if !self.has_power || self.is_reset => 0,
            Some(flag) if self.told & flag != 0 => 1 << (self.told & (flag - 1)),
            Some(_) => 0,
            None => self.told,
        };
        let joined = 1 | (u16::from(chosen) & ((1 << self.count) - 1)) << 1;
        if self.joined != joined {
            self.joined = joined;
            (0..2).for_each(|l| self.settle(now, l, true, out));
        }
    }

    fn pin(l: usize, k: usize) -> usize {
        if k == 0 { l } else { FIRST + 2 * (k - 1) + l }
    }

    /// Lets a line follow whoever pulls it. `looks`: whether those that are low count that didn't
    /// just fall.
    fn settle(&mut self, now: f64, l: usize, looks: bool, out: &mut Vec<Change>) {
        let joined = self.joined;
        let line = &mut self.lines[l];
        let is_in = |k: usize| joined >> k & 1 != 0;
        if line.from.is_some_and(|k| line.high[k] || !is_in(k)) {
            line.from = None;
            line.looks = Some(now + RISES);
        }
        if line.from.is_none() && looks {
            line.from = (0..9).find(|k| is_in(*k) && !line.high[*k] && !line.pulls[*k]);
        }
        for k in 0..9 {
            let pulls = is_in(k) && line.from.is_some_and(|f| f != k);
            if line.pulls[k] != pulls {
                line.pulls[k] = pulls;
                out.push(Change { pin: Split::pin(l, k), to: if pulls { Drive::Low } else { Drive::Off }, after: 0.0 });
            }
        }
    }
}

impl Talks for Split {
    fn answers(&self, _now: f64, address: u8) -> bool {
        self.has_power && !self.is_reset && address == 0x70 | self.straps
    }

    fn begins(&mut self, _now: f64, _address: u8, _reads: bool) {}

    fn takes(&mut self, _now: f64, byte: u8) -> bool {
        self.told = byte;
        true
    }

    fn gives(&mut self, _now: f64) -> u8 {
        self.told
    }
}

impl Act for Split {
    fn copy(&self) -> Box<dyn Act> {
        Box::new(self.clone())
    }

    fn power(&mut self, now: f64, is_on: bool, out: &mut Vec<Change>) {
        self.has_power = is_on;
        self.starts();
        self.join(now, out);
    }

    fn edge(&mut self, now: f64, pin: usize, is_high: bool, out: &mut Vec<Change>) {
        match pin {
            2..=4 => self.straps = self.straps & !(1 << (pin - 2)) | u8::from(is_high) << (pin - 2),
            RESET => {
                self.is_reset = !is_high;
                if !is_high {
                    self.starts();
                }
                self.join(now, out);
            }
            _ => {
                let (l, k) = if pin < 2 { (pin, 0) } else { ((pin - FIRST) % 2, (pin - FIRST) / 2 + 1) };
                let fell = self.lines[l].high[k] && !is_high;
                self.lines[l].high[k] = is_high;
                let is_own = !self.lines[l].pulls[k];
                self.settle(now, l, fell && is_own, out);
                if k == 0 {
                    let (mut wire, clock) = (self.wire, self.lines[SCL].high[0]);
                    match l {
                        SDA => wire.data(now, is_high, SDA, self, out),
                        _ => wire.clock(now, is_high, SDA, self, out),
                    }
                    self.wire = wire;
                    // What it was told counts from the end of the talk on.
                    if l == SDA && is_high && clock {
                        self.join(now, out);
                    }
                }
            }
        }
    }

    fn due(&self) -> f64 {
        self.lines.iter().filter_map(|l| l.looks).fold(f64::INFINITY, f64::min)
    }

    fn wake(&mut self, now: f64, out: &mut Vec<Change>) {
        for l in 0..2 {
            if self.lines[l].looks.is_some_and(|at| at <= now + 1e-12) {
                self.lines[l].looks = None;
                self.settle(now, l, true, out);
            }
        }
    }

    fn addresses(&self) -> Vec<u8> {
        all_addresses(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slave::tests::Line as Talked;

    #[test]
    fn lets_one_bus_through() {
        let mut line = Talked::new("TCA9548APWR");
        (0..8).for_each(|k| (line.edge(FIRST + 2 * k, true), line.edge(FIRST + 2 * k + 1, true)).0);
        line.edge(RESET, true);
        assert_eq!(line.chip.addresses(), [0x70]);
        assert_eq!(line.count(FIRST + 5, 1e-3), 0);
        line.write(0x70, &[4]);
        assert_eq!(line.read(0x70, &[], 1), [4]);
        // The third one follows, the others don't.
        line.edge(SCL, false);
        line.rests(1e-7);
        assert_eq!((line.drive(FIRST + 5), line.drive(FIRST + 3)), (Drive::Low, Drive::Off));
        line.edge(FIRST + 5, false);
        line.edge(SCL, true);
        line.rests(1e-7);
        assert_eq!(line.drive(FIRST + 5), Drive::Off);
        // Somebody behind it still holds that line, which shows in front.
        line.rests(2e-6);
        assert_eq!(line.drive(SCL), Drive::Low);
        line.edge(FIRST + 5, true);
        line.rests(1e-7);
        assert_eq!(line.drive(SCL), Drive::Off);
    }

    #[test]
    fn some_join_one_only() {
        let mut line = Talked::new("PCA9547PW");
        line.edge(RESET, true);
        assert_eq!(line.read(0x70, &[], 1), [8]);
        line.edge(SCL, false);
        line.rests(1e-7);
        assert_eq!(line.drive(FIRST + 1), Drive::Low);
    }
}
