//! From numbers to voltages: MCP4822 and MCP4922, DAC8551 and DAC7311 on SPI, MCP4728, AD5667 and
//! DAC121C081 on I²C.
//!
//! No data sheet of these was read for this file, so times and errors are the usual ones. Commands were
//! compared with the drivers of Linux 7.4, but not those of the DAC8551.

use ecad_say::word;
use crate::slave::{Slave, on};
use crate::{Act, Change, Drive, Model, PLAIN, Talks};

/// It looks at its supply and at its reference this often.
const LOOKS: f64 = 0.01;

const ON_SPI: Model = Model {
    pins: &["SCK|SCLK", "CS|SYNC|~{SYNC}", "SDI|DIN|D_IN", "VOUT|VOUTA|VA|OUTA", "VOUTB|VB|OUTB", "LDAC", "SHDN",
        "VREF|VREFA|AVDD/AVREF", "VREFB"],
    listens: &[0, 1, 2, 5, 6, 7, 8],
    sets: &[3, 4],
    needs: 4,
    least: 2.7,
    ohms: 1.0,
    lacks: word!("its usual error"),
    ..PLAIN
};

pub const MODELS: &[Model] = &[
    Model {
        names: &["MCP4801", "MCP4811", "MCP4821"],
        numbers: &[(8, &[3, 2, 4, 8, 0, 5, 6, 0, 0]), (9, &[3, 2, 4, 8, 0, 5, 6, 0, 0])],
        make: |name| Box::new(Serial::new(&MCP48, name)),
        ..ON_SPI
    },
    Model {
        names: &["MCP4802", "MCP4812", "MCP4822"],
        numbers: &[(8, &[3, 2, 4, 8, 6, 5, 0, 0, 0]), (9, &[3, 2, 4, 8, 6, 5, 0, 0, 0])],
        make: |name| Box::new(Serial::new(&MCP48, name)),
        ..ON_SPI
    },
    Model {
        names: &["MCP4901", "MCP4911", "MCP4921"],
        numbers: &[(8, &[3, 2, 4, 8, 0, 5, 0, 6, 0]), (9, &[3, 2, 4, 8, 0, 5, 0, 6, 0])],
        make: |name| Box::new(Serial::new(&MCP49, name)),
        ..ON_SPI
    },
    Model {
        names: &["MCP4902", "MCP4912", "MCP4922"],
        numbers: &[(14, &[4, 3, 5, 14, 10, 8, 9, 13, 11])],
        make: |name| Box::new(Serial::new(&MCP49, name)),
        ..ON_SPI
    },
    Model {
        names: &["DAC8501", "DAC8531", "DAC8550", "DAC8551"],
        numbers: &[(8, &[6, 5, 7, 4, 0, 0, 0, 2, 0]), (9, &[6, 5, 7, 4, 0, 0, 0, 2, 0])],
        make: |name| Box::new(Serial::new(&DAC85, name)),
        ..ON_SPI
    },
    Model {
        names: &["DAC5311", "DAC6311", "DAC7311", "DAC8311", "DAC8411"],
        numbers: &[(6, &[2, 1, 3, 6, 0, 0, 0, 0, 0])],
        least: 1.8,
        make: |name| Box::new(Serial::new(if name.contains("8411") { &DAC84 } else { &DAC73 }, name)),
        ..ON_SPI
    },
    Model {
        names: &["MCP4728"],
        pins: &["SDA", "SCL", "LDAC", "VOUTA|VA", "VOUTB|VB", "VOUTC|VC", "VOUTD|VD", "RDY/BSY"],
        listens: &[1, 2],
        sets: &[3, 4, 5, 6],
        numbers: &[(10, &[3, 2, 4, 6, 7, 8, 9, 5])],
        least: 2.7,
        ohms: 1.0,
        lacks: word!("its usual error, and its address can't be told anew"),
        make: |_| on(Four { outs: Outs::new(4, 3), ..Four::default() }),
        ..PLAIN
    },
    Model {
        names: &["AD5627", "AD5647", "AD5667", "AD5625", "AD5645", "AD5665"],
        pins: &["SDA", "SCL", "ADDR", "LDAC", "CLR", "VOUTA", "VOUTB", "VOUTC", "VOUTD", "VREFIN/VREFOUT|VREFIN|VREF|REF"],
        listens: &[1, 2, 3, 4, 9],
        sets: &[5, 6, 7, 8],
        numbers: &[(10, &[8, 7, 6, 4, 5, 1, 2, 0, 0, 10])],
        least: 2.7,
        ohms: 1.0,
        lacks: word!("its usual error, its own reference isn't given at its pin, and its address is told as usual for its kind"),
        make: |name| on(Fine::new(name)),
        ..PLAIN
    },
    Model {
        names: &["DAC081C081", "DAC101C081", "DAC121C081", "DAC081C085", "DAC101C085", "DAC121C085"],
        pins: &["SDA", "SCL", "ADR0", "VOUT", "VREF", "ADR1"],
        listens: &[1, 2, 4, 5],
        sets: &[3],
        numbers: &[(6, &[4, 5, 6, 1, 0, 0]), (8, &[6, 7, 1, 5, 4, 2])],
        least: 2.7,
        ohms: 1.0,
        lacks: word!("its usual error"),
        make: |_| on(Short { outs: Outs::new(1, 3), first: 0, said: 0, given: 0, straps: 0, used: [true; 2] }),
        ..PLAIN
    },
];

/// Against which voltage an output is a part.
#[derive(Clone, Copy, PartialEq, Debug)]
enum From {
    Supply,
    /// So many volts.
    Own(f64),
    /// That at a pin of the model.
    Pin(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Level {
    /// The part of it, times what it is made larger by. None while it is switched off.
    part: Option<f64>,
    from: From,
}

/// Outputs that give voltages.
#[derive(Clone, Debug, Default)]
struct Outs {
    has_power: bool,
    first: usize,
    /// As they are told, and as they are used.
    told: Vec<Level>,
    used: Vec<Level>,
    shown: Vec<Drive>,
    volts: Vec<f64>,
    due: f64,
}

impl Outs {
    fn new(count: usize, first: usize) -> Outs {
        let rests = Level { part: Some(0.0), from: From::Supply };
        Outs {
            has_power: false,
            first,
            told: vec![rests; count],
            used: vec![rests; count],
            shown: vec![Drive::Off; count],
            volts: vec![0.0; 40],
            due: f64::INFINITY,
        }
    }

    fn power(&mut self, now: f64, is_on: bool, starts: Level) {
        self.has_power = is_on;
        self.told.fill(starts);
        self.used.fill(starts);
        self.due = now;
    }

    /// Uses what was told, for one of them or for all.
    fn load(&mut self, now: f64, which: Option<usize>) {
        for k in 0..self.used.len() {
            if which.is_none_or(|w| w == k) && self.used[k] != self.told[k] {
                self.used[k] = self.told[k];
                self.due = now;
            }
        }
    }

    fn hears(&mut self, volts: &[f64]) {
        self.volts.clear();
        self.volts.extend(volts);
    }

    fn wake(&mut self, now: f64, out: &mut Vec<Change>) {
        self.due = if self.has_power { now + LOOKS } else { f64::INFINITY };
        let supply = self.volts.last().copied().unwrap_or(0.0).max(0.1);
        for (k, level) in self.used.iter().enumerate() {
            let to = match level.part {
                Some(part) if self.has_power => {
                    let from = match level.from {
                        From::Supply => supply,
                        From::Own(volts) => volts,
                        From::Pin(pin) => self.volts[pin],
                    };
                    Drive::Share((part * from / supply * 65535.0).round().clamp(0.0, 65535.0) as u16)
                }
                _ => Drive::Off,
            };
            // Not for each tiny movement of the supply.
            let is_near = matches!((self.shown[k], to), (Drive::Share(a), Drive::Share(b)) if a.abs_diff(b) < 3);
            if !is_near {
                self.shown[k] = to;
                out.push(Change { pin: self.first + k, to, after: 0.0 });
            }
        }
    }
}

// Those on SPI: a word, and its meaning.

struct Law {
    /// Bits of a word.
    count: u32,
    /// It takes them as the clock falls.
    at_fall: bool,
    /// Which output a word is for, and its level, by the name.
    says: fn(u32, bool) -> (usize, Level),
    /// Without a pin for that it uses them as its word ends.
    starts: Option<f64>,
}

const MCP48: Law = Law {
    count: 16,
    at_fall: false,
    says: |word, _| {
        let gain = if word & 0x2000 != 0 { 1.0 } else { 2.0 };
        let part = f64::from(word & 0xFFF) / 4096.0 * gain;
        ((word >> 15) as usize, Level { part: (word & 0x1000 != 0).then_some(part), from: From::Own(2.048) })
    },
    starts: None,
};

const MCP49: Law = Law {
    says: |word, _| {
        let (which, level) = (MCP48.says)(word, false);
        (which, Level { from: From::Pin(7 + which), ..level })
    },
    ..MCP48
};

const DAC85: Law = Law {
    count: 24,
    at_fall: true,
    says: |word, _| {
        let part = f64::from(word & 0xFFFF) / 65536.0;
        (0, Level { part: (word >> 16 & 3 == 0).then_some(part), from: From::Pin(7) })
    },
    starts: Some(0.0),
};

const DAC84: Law = Law {
    says: |word, _| {
        let part = f64::from(word >> 6 & 0xFFFF) / 65536.0;
        (0, Level { part: (word >> 22 & 3 == 0).then_some(part), from: From::Supply })
    },
    ..DAC85
};

const DAC73: Law = Law {
    count: 16,
    says: |word, _| {
        let part = f64::from(word & 0x3FFF) / 16384.0;
        (0, Level { part: (word >> 14 & 3 == 0).then_some(part), from: From::Supply })
    },
    ..DAC85
};

#[derive(Clone)]
struct Serial {
    law: &'static Law,
    outs: Outs,
    clock: bool,
    data: bool,
    is_selected: bool,
    is_loading: bool,
    is_off: bool,
    word: u32,
    count: u32,
}

impl std::fmt::Debug for Serial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Serial").field("outs", &self.outs).finish_non_exhaustive()
    }
}

impl Serial {
    fn new(law: &'static Law, name: &str) -> Serial {
        let is_two = ["02", "12", "22"].iter().any(|n| name.contains(&format!("MCP48{n}")) || name.contains(&format!("MCP49{n}")));
        Serial {
            law,
            outs: Outs::new(if is_two { 2 } else { 1 }, 3),
            clock: false,
            data: false,
            is_selected: false,
            is_loading: true,
            is_off: false,
            word: 0,
            count: 0,
        }
    }

    fn done(&mut self, now: f64) {
        let (which, level) = (self.law.says)(self.word, false);
        if let Some(told) = self.outs.told.get_mut(which) {
            *told = level;
        }
        if !self.is_off && (self.is_loading || self.law.starts.is_some()) {
            self.outs.load(now, None);
        }
    }
}

impl Act for Serial {
    fn copy(&self) -> Box<dyn Act> {
        Box::new(self.clone())
    }

    fn power(&mut self, now: f64, is_on: bool, _out: &mut Vec<Change>) {
        self.outs.power(now, is_on, Level { part: self.law.starts, from: From::Supply });
        self.is_selected = false;
    }

    fn edge(&mut self, now: f64, pin: usize, is_high: bool, _out: &mut Vec<Change>) {
        match pin {
            0 if self.clock != is_high => {
                self.clock = is_high;
                if self.is_selected && is_high != self.law.at_fall && self.count < self.law.count {
                    (self.word, self.count) = (self.word << 1 | u32::from(self.data), self.count + 1);
                    // Those that count the bits don't wait for the end.
                    if self.law.at_fall && self.count == self.law.count {
                        self.done(now);
                    }
                }
            }
            1 if self.outs.has_power && self.is_selected == is_high => {
                self.is_selected = !is_high;
                if is_high && !self.law.at_fall && self.count == self.law.count {
                    self.done(now);
                }
                (self.word, self.count) = (0, 0);
            }
            2 => self.data = is_high,
            5 => {
                self.is_loading = !is_high;
                if !is_high && !self.is_off {
                    self.outs.load(now, None);
                }
            }
            6 if is_high => {
                self.is_off = false;
                self.outs.load(now, None);
            }
            6 => {
                self.is_off = true;
                self.outs.used.iter_mut().for_each(|l| l.part = None);
                self.outs.due = now;
            }
            _ => {}
        }
    }

    fn due(&self) -> f64 {
        self.outs.due
    }

    fn asks(&self) -> bool {
        true
    }

    fn hears(&mut self, _now: f64, volts: &[f64]) {
        self.outs.hears(volts);
    }

    fn wake(&mut self, now: f64, out: &mut Vec<Change>) {
        self.outs.wake(now, out);
    }
}

// MCP4728.

#[derive(Clone, Debug, Default)]
struct Four {
    outs: Outs,
    is_held: bool,
    bytes: Vec<u8>,
    /// Which one comes next, for those that are told one after the other.
    next: usize,
    /// The bytes of each: how, and the number.
    set: [u16; 4],
    kept: [u16; 4],
    given: usize,
    busy: f64,
}

impl Four {
    /// Its reference, two bits to switch it off, the gain and 12 bits of a number.
    fn level(word: u16) -> Level {
        let (own, off, gain) = (word & 0x8000 != 0, word >> 13 & 3, word & 0x1000 != 0);
        let part = f64::from(word & 0xFFF) / 4096.0 * if own && gain { 2.0 } else { 1.0 };
        Level { part: (off == 0).then_some(part), from: if own { From::Own(2.048) } else { From::Supply } }
    }

    fn put(&mut self, now: f64, which: usize, word: u16, uses: bool) {
        self.set[which] = word;
        self.outs.told[which] = Four::level(word);
        if uses || !self.is_held {
            self.outs.load(now, Some(which));
        }
    }
}

impl Talks for Four {
    fn answers(&self, _now: f64, address: u8) -> bool {
        self.outs.has_power && address == 0x60
    }

    fn begins(&mut self, _now: f64, _address: u8, _reads: bool) {
        self.bytes.clear();
        (self.next, self.given) = (0, 0);
    }

    fn takes(&mut self, now: f64, byte: u8) -> bool {
        self.bytes.push(byte);
        match self.bytes[..] {
            // Two bytes for each one, from the first on.
            [a, b] if a >> 6 == 0 => {
                let old = self.set[self.next];
                let word = old & 0x9000 | u16::from(a >> 4 & 3) << 13 | u16::from(a & 15) << 8 | u16::from(b);
                self.put(now, self.next, word, false);
                self.next = (self.next + 1) % 4;
                self.bytes.clear();
            }
            // One after the other with all that belongs to it, and one that it keeps as well.
            [a, b, c] if matches!(a >> 3, 0b01000 | 0b01011) => {
                let which = usize::from(a >> 1 & 3);
                self.put(now, which, u16::from_be_bytes([b, c]), a & 1 == 0);
                if a >> 3 == 0b01011 {
                    (self.kept[which], self.busy) = (self.set[which], now + 0.05);
                }
                self.bytes.clear();
            }
            [a, b, c] if a >> 3 == 0b01010 => {
                let which = (usize::from(a >> 1 & 3) + self.next).min(3);
                self.put(now, which, u16::from_be_bytes([b, c]), a & 1 == 0);
                (self.kept[which], self.busy) = (self.set[which], now + 0.05);
                (self.next, self.bytes) = (self.next + 1, vec![a]);
            }
            // The reference, the gain, and whether they are on, for all at once.
            [a] if a >> 5 == 0b100 || a >> 5 == 0b110 => {
                let bit = if a >> 5 == 0b100 { 15 } else { 12 };
                for k in 0..4 {
                    let word = self.set[k] & !(1 << bit) | u16::from(a >> (3 - k) & 1) << bit;
                    self.put(now, k, word, true);
                }
                self.bytes.clear();
            }
            _ => {}
        }
        true
    }

    fn gives(&mut self, now: f64) -> u8 {
        let k = self.given;
        self.given = (k + 1) % 24;
        let word = if k % 6 < 3 { self.set[k / 6] } else { self.kept[k / 6] };
        match k % 3 {
            0 => u8::from(now >= self.busy) << 7 | 0x40 | (k as u8 / 6) << 4,
            n => word.to_be_bytes()[n - 1],
        }
    }
}

impl Slave for Four {
    fn power(&mut self, now: f64, is_on: bool) {
        self.outs.power(now, is_on, Level { part: Some(0.0), from: From::Supply });
        for k in 0..4 {
            self.put(now, k, self.kept[k], true);
        }
    }

    fn edge(&mut self, now: f64, pin: usize, is_high: bool, _out: &mut Vec<Change>) {
        if pin == 2 {
            self.is_held = is_high;
            if !is_high {
                self.outs.load(now, None);
            }
        }
    }

    fn due(&self) -> f64 {
        self.outs.due
    }

    fn asks(&self) -> bool {
        true
    }

    fn hears(&mut self, _now: f64, volts: &[f64]) {
        self.outs.hears(volts);
    }

    fn wake(&mut self, now: f64, out: &mut Vec<Change>) {
        self.outs.wake(now, out);
    }
}

// AD5667 and its like.

#[derive(Clone, Debug)]
struct Fine {
    outs: Outs,
    /// The volts of its own reference times two, for those that have one.
    own: Option<f64>,
    is_own: bool,
    strap: Option<bool>,
    is_held: bool,
    bytes: Vec<u8>,
    codes: [u16; 4],
    off: [bool; 4],
}

impl Fine {
    fn new(name: &str) -> Fine {
        let count = if ["5625", "5645", "5665"].iter().any(|n| name.contains(n)) { 4 } else { 2 };
        // `AD5667RBRMZ-1` has one of 1.25 V, and `-2` one of 2.5 V.
        let has_own = ["5R", "7R"].iter().any(|n| name.contains(n));
        Fine {
            outs: Outs::new(count, 5),
            own: has_own.then_some(if name.contains("-1") { 2.5 } else { 5.0 }),
            is_own: false,
            strap: None,
            is_held: false,
            bytes: Vec::new(),
            codes: [0; 4],
            off: [false; 4],
        }
    }

    fn tell(&mut self, k: usize) {
        let from = self.own.filter(|_| self.is_own).map_or(From::Pin(9), From::Own);
        let part = (!self.off[k]).then_some(f64::from(self.codes[k]) / 65536.0);
        if let Some(told) = self.outs.told.get_mut(k) {
            *told = Level { part, from };
        }
    }

    fn done(&mut self, now: f64) {
        let [command, high, low] = self.bytes[..] else { return };
        let word = u16::from_be_bytes([high, low]);
        let which = usize::from(command & 7);
        let all = if which == 7 { 0..4 } else { which.min(4)..(which + 1).min(4) };
        match command >> 3 & 7 {
            what @ (0 | 2 | 3) => {
                for k in all.clone() {
                    self.codes[k] = word;
                    self.tell(k);
                }
                match what {
                    2 => self.outs.load(now, None),
                    3 => all.for_each(|k| self.outs.load(now, Some(k))),
                    _ if !self.is_held => self.outs.load(now, None),
                    _ => {}
                }
            }
            1 => all.for_each(|k| self.outs.load(now, Some(k))),
            4 => {
                for k in (0..4).filter(|k| low >> k & 1 != 0) {
                    self.off[k] = low >> 4 & 3 != 0;
                    self.tell(k);
                }
                self.outs.load(now, None);
            }
            5 => {
                (self.codes, self.off) = ([0; 4], [false; 4]);
                (0..4).for_each(|k| self.tell(k));
                self.outs.load(now, None);
            }
            7 => {
                self.is_own = low & 1 != 0;
                (0..4).for_each(|k| self.tell(k));
                self.outs.load(now, None);
            }
            _ => {}
        }
    }
}

impl Talks for Fine {
    fn answers(&self, _now: f64, address: u8) -> bool {
        let own = match self.strap {
            Some(true) => 0x0C,
            None => 0x0E,
            Some(false) => 0x0F,
        };
        self.outs.has_power && address == own
    }

    fn begins(&mut self, _now: f64, _address: u8, _reads: bool) {
        self.bytes.clear();
    }

    fn takes(&mut self, now: f64, byte: u8) -> bool {
        self.bytes.push(byte);
        if self.bytes.len() == 3 {
            self.done(now);
            // Whether more numbers follow for the same command.
            let again = self.bytes[0] & 0x40 != 0;
            self.bytes.truncate(usize::from(again));
        }
        true
    }

    fn gives(&mut self, _now: f64) -> u8 {
        let k = self.bytes.len();
        self.bytes.push(0);
        self.codes[0].to_be_bytes()[k % 2]
    }
}

impl Slave for Fine {
    fn power(&mut self, now: f64, is_on: bool) {
        self.outs.power(now, is_on, Level { part: Some(0.0), from: From::Pin(9) });
        (self.codes, self.off, self.is_own) = ([0; 4], [false; 4], false);
    }

    fn wires(&mut self, used: &[bool]) {
        self.strap = used[2].then_some(self.strap.unwrap_or(false));
    }

    fn edge(&mut self, now: f64, pin: usize, is_high: bool, _out: &mut Vec<Change>) {
        match pin {
            2 => self.strap = self.strap.map(|_| is_high),
            3 => {
                self.is_held = is_high;
                if !is_high {
                    self.outs.load(now, None);
                }
            }
            4 if !is_high => {
                self.codes = [0; 4];
                (0..4).for_each(|k| self.tell(k));
                self.outs.load(now, None);
            }
            _ => {}
        }
    }

    fn due(&self) -> f64 {
        self.outs.due
    }

    fn asks(&self) -> bool {
        true
    }

    fn hears(&mut self, _now: f64, volts: &[f64]) {
        self.outs.hears(volts);
    }

    fn wake(&mut self, now: f64, out: &mut Vec<Change>) {
        self.outs.wake(now, out);
    }
}

// DAC121C081 and its smaller ones.

#[derive(Clone, Debug)]
struct Short {
    outs: Outs,
    first: u8,
    said: usize,
    given: usize,
    straps: u8,
    used: [bool; 2],
}

impl Talks for Short {
    fn answers(&self, _now: f64, address: u8) -> bool {
        // By one pin: open, ground or supply.
        let own = match (self.used[0], self.straps & 1) {
            (false, _) => 0x0C,
            (_, 0) => 0x0D,
            _ => 0x0E,
        };
        self.outs.has_power && address == own
    }

    fn begins(&mut self, _now: f64, _address: u8, _reads: bool) {
        (self.said, self.given) = (0, 0);
    }

    fn takes(&mut self, now: f64, byte: u8) -> bool {
        self.said += 1;
        if self.said % 2 == 1 {
            self.first = byte;
            return true;
        }
        let part = f64::from(u16::from(self.first & 15) << 8 | u16::from(byte)) / 4096.0;
        // With a pin for its reference in the larger package.
        let from = if self.used[1] { From::Pin(4) } else { From::Supply };
        self.outs.told[0] = Level { part: (self.first >> 4 & 3 == 0).then_some(part), from };
        self.outs.load(now, None);
        true
    }

    fn gives(&mut self, _now: f64) -> u8 {
        self.given += 1;
        let code = (self.outs.used[0].part.unwrap_or(0.0) * 4096.0) as u16;
        code.to_be_bytes()[(self.given - 1) % 2]
    }
}

impl Slave for Short {
    fn power(&mut self, now: f64, is_on: bool) {
        self.outs.power(now, is_on, Level { part: Some(0.0), from: From::Supply });
    }

    fn wires(&mut self, used: &[bool]) {
        self.used = [used[2], used[4]];
    }

    fn edge(&mut self, _now: f64, pin: usize, is_high: bool, _out: &mut Vec<Change>) {
        if pin == 2 {
            self.straps = u8::from(is_high);
        }
    }

    fn due(&self) -> f64 {
        self.outs.due
    }

    fn asks(&self) -> bool {
        true
    }

    fn hears(&mut self, _now: f64, volts: &[f64]) {
        self.outs.hears(volts);
    }

    fn wake(&mut self, now: f64, out: &mut Vec<Change>) {
        self.outs.wake(now, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slave::tests::Line;

    /// Shifts a word in, with the clock at rest low or high.
    fn send(line: &mut Line, word: u32, bits: u32, rests_high: bool) {
        line.edge(0, rests_high);
        line.edge(1, false);
        for k in (0..bits).rev() {
            line.edge(2, word >> k & 1 != 0);
            line.rests(1e-7);
            line.edge(0, !rests_high);
            line.rests(1e-7);
            line.edge(0, rests_high);
        }
        line.edge(1, true);
        line.rests(1e-6);
    }

    fn part(line: &Line, pin: usize) -> f64 {
        match line.drive(pin) {
            Drive::Share(part) => f64::from(part) / 65535.0,
            other => panic!("{other:?}"),
        }
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-3, "{a} instead of {b}");
    }

    #[test]
    fn those_on_spi_take_words() {
        let mut line = Line::new("MCP4822-E/P");
        line.volts = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 5.0];
        line.edge(5, false);
        assert_eq!(line.drive(3), Drive::Off);
        send(&mut line, 0x1800, 16, false);
        near(part(&line, 3) * 5.0, 2.048);
        // The second one, without the gain, and held until its pin says so.
        line.edge(5, true);
        send(&mut line, 0xB800, 16, false);
        assert_eq!(line.drive(4), Drive::Off);
        line.edge(5, false);
        line.rests(1e-6);
        near(part(&line, 4) * 5.0, 1.024);
        let mut line = Line::new("DAC8551IADGK");
        line.volts = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.5, 0.0, 5.0];
        send(&mut line, 0x8000, 24, true);
        // With the clock at rest high, the first bit is taken as it falls first.
        near(part(&line, 3) * 5.0, 1.25);
        let mut line = Line::new("DAC7311IDCKR");
        send(&mut line, 0x1000, 16, true);
        near(part(&line, 3), 0.25);
    }

    #[test]
    fn those_on_i2c_do_too() {
        let mut line = Line::new("MCP4728-E/UN");
        *line.volts.last_mut().unwrap() = 3.3;
        line.write(0x60, &[0x08, 0, 0x04, 0, 0x02, 0, 0x01, 0]);
        line.rests(0.02);
        near(part(&line, 3), 0.5);
        near(part(&line, 6), 0.0625);
        // The third one with its own reference and twice the voltage.
        line.write(0x60, &[0x44, 0x94, 0]);
        line.rests(0.02);
        near(part(&line, 5) * 3.3, 1.024);
        assert_eq!(line.read(0x60, &[], 15)[12..], [0xE0, 0x94, 0]);
        let mut line = Line::new("AD5667RBRMZ-2");
        line.volts = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 3.0, 5.0];
        line.chip.wires(&[true; 10]);
        line.edge(3, false);
        line.write(0x0F, &[0x18, 0x80, 0]);
        line.rests(0.02);
        near(part(&line, 5) * 5.0, 1.5);
        line.write(0x0F, &[0x38, 0, 1]);
        line.rests(0.02);
        near(part(&line, 5) * 5.0, 2.5);
        let mut line = Line::new("DAC121C081CIMK");
        line.chip.wires(&[true, true, false, true, false, false]);
        line.write(0x0C, &[0x04, 0]);
        line.rests(0.02);
        near(part(&line, 3), 0.25);
    }
}
