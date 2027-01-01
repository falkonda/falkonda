//! Outputs for lamps that can be dimmed or blink: PCA9532 and its smaller ones, PCA9635 and its like.
//!
//! The PCA9532 goes by the data sheet of its twin CAT9532 (onsemi, CAT9532/D, pages 5 to 9). Of the
//! others no sheet was read for this file.

use ecad_say::word;
use crate::slave::{Slave, on};
use crate::{Change, Drive, Model, PLAIN, Talks};

const PINS: &[&str] = &[
    "SDA", "SCL", "A0|AD0", "A1|AD1", "A2|AD2", "RESET", "OE", "A3|AD3", "A4|AD4", "A5|AD5", "A6|AD6",
    "LED0|LS0|OUT0", "LED1|LS1|OUT1", "LED2|LS2|OUT2", "LED3|LS3|OUT3", "LED4|LS4|OUT4", "LED5|LS5|OUT5", "LED6|LS6|OUT6",
    "LED7|LS7|OUT7", "LED8|LS8|OUT8", "LED9|LS9|OUT9", "LED10|LS10|OUT10", "LED11|LS11|OUT11", "LED12|LS12|OUT12",
    "LED13|LS13|OUT13", "LED14|LS14|OUT14", "LED15|LS15|OUT15",
];
const RESET: usize = 5;
const OFF: usize = 6;
const FIRST: usize = 11;

pub const MODELS: &[Model] = &[
    Model {
        names: &["PCA9532", "CAT9532", "PCA9531", "PCA9530", "PCA9533", "PCA9551", "PCA9552", "PCA9553", "PCA9550"],
        numbers: &[
            (24, &[23, 22, 1, 2, 3, 21, 0, 0, 0, 0, 0, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 15, 16, 17, 18, 19, 20]),
            (16, &[15, 14, 1, 2, 3, 13, 0, 0, 0, 0, 0, 4, 5, 6, 7, 9, 10, 11, 12, 0, 0, 0, 0, 0, 0, 0, 0]),
        ],
        ohms: 20.0,
        ..LAMPS
    },
    Model {
        names: &["PCA9635", "PCA9634", "PCA9633", "PCA9632", "TLC59108", "TLC59116", "PCA9624", "PCA9622"],
        lacks: word!("it dims with 1 kHz and not with 97 kHz, and blinking all together is missing"),
        ohms: 15.0,
        ..LAMPS
    },
];

const LAMPS: Model = Model {
    pins: PINS,
    listens: &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
    least: 2.3,
    make: |name| on(Lamps::new(name)),
    ..PLAIN
};

/// How an output goes: always on or off, or with a rhythm of its own.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Goes {
    Off,
    On,
    /// The seconds of a round, and the part of it that it is on.
    Round(f64, f64),
}

#[derive(Clone, Debug)]
struct Lamps {
    /// PCA9532: two rhythms for all. Else each output has its own.
    is_shared: bool,
    count: usize,
    /// PCA9552: slower, and on and off have the other numbers.
    is_blinker: bool,
    /// Of its two rhythms.
    steps_a_second: f64,
    /// The part of its address that is fixed, and how many pins tell the rest.
    first: u8,
    straps: u8,
    wide: u8,
    has_power: bool,
    is_off: bool,
    /// Those that only pull down, also when they are told to push.
    is_open: bool,
    regs: [u8; 32],
    level: u16,
    at: Option<u8>,
    steps: u8,
    shown: [Drive; 16],
    /// When it was told to change, or a rhythm changes.
    due: f64,
}

impl Lamps {
    fn new(name: &str) -> Lamps {
        let is = |all: &[&str]| all.iter().any(|n| name.contains(n));
        let is_shared = is(&["953", "955"]);
        let count = match () {
            () if is(&["9532", "9552", "9635", "59116", "9622"]) => 16,
            () if is(&["9531", "9551", "9634", "59108", "9624"]) => 8,
            () if is(&["9530", "9550"]) => 2,
            () => 4,
        };
        let (first, wide) = match () {
            () if is(&["9532", "9531", "9552", "9551", "9530", "9550"]) => (0x60, 7),
            () if is(&["9533", "9553"]) => (if is(&["02"]) { 0x63 } else { 0x62 }, 0),
            () if is(&["59108"]) => (0x40, 0x0F),
            () if is(&["59116"]) => (0x60, 0x0F),
            () if is(&["9633", "9632"]) => (0x62, 0),
            () => (0x00, 0x7F),
        };
        let mut new = Lamps {
            is_shared,
            count,
            is_blinker: is(&["955"]),
            steps_a_second: match () {
                () if is(&["9551"]) => 38.0,
                () if is(&["955"]) => 44.0,
                () => 152.0,
            },
            first,
            wide,
            straps: 0,
            has_power: false,
            is_off: false,
            is_open: is_shared || is(&["59108", "59116", "9624", "9622"]),
            regs: [0; 32],
            level: 0,
            at: None,
            steps: 0,
            shown: [Drive::Off; 16],
            due: 0.0,
        };
        new.reset();
        new
    }

    /// Where the registers begin that say which way each output goes.
    fn ways(&self) -> usize {
        match (self.is_shared, self.count) {
            (true, 16) => 6,
            // They have a single one for what stands at their pins.
            (true, _) => 5,
            (_, 16) => 0x14,
            (_, 8) => 0x0C,
            _ => 8,
        }
    }

    fn reset(&mut self) {
        self.regs = [0; 32];
        if self.is_shared {
            let from = self.ways() - 4;
            (self.regs[from + 1], self.regs[from + 3]) = (0x80, 0x80);
            if self.is_blinker {
                // They begin with all off, which is another number there.
                let from = self.ways();
                self.regs[from..from + 4].fill(0x55);
            }
        } else {
            (self.regs[0], self.regs[1]) = (0x91, 0x05);
        }
        (self.at, self.due) = (None, 0.0);
    }

    fn goes(&self, k: usize) -> Goes {
        if !self.has_power || self.is_off {
            return Goes::Off;
        }
        let from = self.ways();
        let way = self.regs[from + k / 4] >> (2 * (k % 4)) & 3;
        let part = |byte: u8| f64::from(byte) / 256.0;
        if self.is_shared {
            let of = |n: usize| {
                let [scale, on] = [self.regs[from - 4 + 2 * n], self.regs[from - 3 + 2 * n]];
                Goes::Round((f64::from(scale) + 1.0) / self.steps_a_second, part(on))
            };
            return match way {
                0 | 1 => if (way == 1) != self.is_blinker { Goes::On } else { Goes::Off },
                2 => of(0),
                _ => of(1),
            };
        }
        let is_asleep = self.regs[0] & 0x10 != 0;
        let group = part(self.regs[2 + self.count]);
        match way {
            0 => Goes::Off,
            _ if is_asleep => Goes::Off,
            1 => Goes::On,
            2 => Goes::Round(1e-3, part(self.regs[2 + k])),
            _ => Goes::Round(1e-3, part(self.regs[2 + k]) * group),
        }
    }

    fn show(&mut self, now: f64, out: &mut Vec<Change>) {
        self.due = f64::INFINITY;
        for k in 0..self.count {
            let is_on = match self.goes(k) {
                Goes::Off => false,
                Goes::On => true,
                Goes::Round(_, part) if part <= 0.0 => false,
                Goes::Round(time, part) => {
                    let since = (now / time + 1e-9).fract();
                    let left = if since < part { part - since } else { 1.0 - since };
                    self.due = self.due.min(now + (left * time).max(1e-7));
                    since < part
                }
            };
            // Some push up while a lamp is on that hangs at the supply, or the other way round.
            let turns = !self.is_shared && self.regs[1] & 0x10 != 0;
            let is_low = is_on != turns;
            let pushes = !self.is_open && self.regs[1] & 4 != 0;
            let to = match (self.has_power, is_low) {
                (false, _) => Drive::Off,
                (_, true) => Drive::Low,
                _ if pushes => Drive::High,
                _ => Drive::Off,
            };
            if self.shown[k] != to {
                self.shown[k] = to;
                out.push(Change { pin: FIRST + k, to, after: 0.0 });
            }
        }
    }
}

impl Talks for Lamps {
    fn answers(&self, _now: f64, address: u8) -> bool {
        self.has_power && address == self.first | self.straps & self.wide
    }

    fn begins(&mut self, _now: f64, _address: u8, reads: bool) {
        if !reads {
            self.at = None;
        }
    }

    fn takes(&mut self, _now: f64, byte: u8) -> bool {
        let Some(at) = self.at else {
            // Whether it goes on to the next one stands above the number.
            let (place, steps) = if self.is_shared { (15, byte & 0x10 != 0) } else { (31, byte & 0x80 != 0) };
            (self.at, self.steps) = (Some(byte & place), u8::from(steps));
            return true;
        };
        let is_read_only = self.is_shared && usize::from(at) < self.ways() - 4;
        if !is_read_only {
            self.regs[usize::from(at) % 32] = byte;
            self.due = 0.0;
        }
        self.at = Some(at + self.steps);
        true
    }

    fn gives(&mut self, _now: f64) -> u8 {
        let at = self.at.unwrap_or(0);
        self.at = Some(at + self.steps);
        if self.is_shared && usize::from(at) < self.ways() - 4 {
            return (self.level >> (8 * at)) as u8;
        }
        self.regs[usize::from(at) % 32]
    }
}

impl Slave for Lamps {
    fn power(&mut self, _now: f64, is_on: bool) {
        self.has_power = is_on;
        self.reset();
    }

    fn edge(&mut self, _now: f64, pin: usize, is_high: bool, _out: &mut Vec<Change>) {
        let mut strap = |k: usize| self.straps = self.straps & !(1 << k) | u8::from(is_high) << k;
        match pin {
            2..=4 => strap(pin - 2),
            7..=10 => strap(pin - 4),
            RESET if !is_high => self.reset(),
            OFF => (self.is_off, self.due) = (is_high, 0.0),
            FIRST.. => {
                let k = pin - FIRST;
                self.level = self.level & !(1 << k) | u16::from(is_high) << k;
            }
            _ => {}
        }
    }

    fn shows(&mut self, now: f64, out: &mut Vec<Change>) {
        if self.due == 0.0 {
            self.show(now, out);
        }
    }

    fn due(&self) -> f64 {
        self.due
    }

    fn wake(&mut self, now: f64, out: &mut Vec<Change>) {
        self.show(now, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slave::tests::Line;

    #[test]
    fn one_with_two_rhythms() {
        let mut line = Line::new("CAT9532YI-T2");
        // The first on, the second blinks once a second for a quarter of it, the third is off.
        line.write(0x60, &[0x12, 151, 64]);
        line.write(0x60, &[0x06, 0b1001]);
        line.rests(0.1);
        assert_eq!((line.drive(FIRST), line.drive(FIRST + 2)), (Drive::Low, Drive::Off));
        let changes = line.count(FIRST + 1, 4.0);
        assert!((7..=9).contains(&changes), "{changes}");
        assert_eq!(line.read(0x60, &[0x12], 2), [151, 64]);
        // Those that are free are inputs.
        line.edge(FIRST + 9, true);
        assert_eq!(line.read(0x60, &[1], 1), [2]);
    }

    #[test]
    fn one_that_dims_each() {
        let mut line = Line::new("PCA9635PW");
        line.edge(2, true);
        // Awake, the first at half, the second on.
        line.write(0x01, &[0]);
        for pair in [[0x00, 0x01], [0x02, 0x80], [0x14, 0b0110]] {
            line.write(0x01, &pair);
        }
        line.rests(0.01);
        assert_eq!(line.drive(FIRST + 1), Drive::Low);
        assert_eq!(line.drive(FIRST + 2), Drive::High);
        assert!((19..=21).contains(&line.count(FIRST, 0.01)));
    }
}
