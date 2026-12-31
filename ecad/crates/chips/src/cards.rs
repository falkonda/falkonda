//! Chips that are a set of registers: what they feel or measure stands there, and what is written
//! there says how. One engine for all of them, on I²C and on SPI. The tables are in `sensors.rs` and
//! `meters.rs`.

use crate::noise::Noise;
use crate::slave::{SCL, SDA, all_addresses};
use crate::{Act, Bus, Change, Drive, Feel, Swaps, Talk, Talks, Wire};

/// It measures voltages no more often than this while nobody reads, as each time all voltages of the
/// board are worked out.
const LAZY: f64 = 0.01;

/// What the first byte of a talk over SPI says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Serial {
    No,
    /// The highest bit: read. The rest: which register. The next ones follow by themselves.
    Plain,
    /// The same, but they follow only if the second bit is set.
    Steps,
    /// As the plain one, with a byte that says nothing before what is read.
    Late,
}

/// A chip, or one of several in the same package.
pub struct Die {
    /// Its address, by the pins of the chip and the registers of all its dies.
    pub at: fn(&Card) -> Option<u8>,
    pub serial: Serial,
    /// The pins at which it is selected and at which it answers over SPI.
    pub select: usize,
    pub out: usize,
    /// Which register a number means, and whether it came over SPI, where it has seven bits only.
    pub page: fn(&Regs, u8, bool) -> u8,
    /// On I²C the highest bit of a register's number says whether the next ones follow.
    pub is_told_to_step: bool,
    /// Bytes of a register. 1 for those that are read one after the other.
    pub wide: fn(u8) -> u8,
    /// The register that follows one, for talks of several.
    pub next: fn(u8) -> u8,
    /// The lowest byte comes first.
    pub is_little: bool,
    /// How they are after the power came, by the name of the chip.
    pub start: fn(&mut Regs, &str),
    /// Which can't be written.
    pub is_fixed: fn(u8) -> bool,
    /// What a new value does, besides standing there. The value before is told too.
    pub wrote: fn(&mut Regs, u8, u64),
    /// What reading does.
    pub was_read: fn(&mut Regs, u8),
    /// How often it measures, in hertz. 0 while it rests.
    pub rate: fn(&Regs) -> f64,
    pub measure: fn(&mut Regs, &mut World),
    /// The pin with which it tells of something new, and what it does there. None if it isn't told to.
    pub alarm: usize,
    pub tells: fn(&Regs) -> Option<Drive>,
    /// Seconds from the power to its first answer.
    pub wakes: f64,
}

pub const NONE: usize = usize::MAX;

/// Bytes over I²C.
pub const DIE: Die = Die {
    at: |_| None,
    serial: Serial::No,
    select: NONE,
    out: NONE,
    page: |_, at, _| at,
    is_told_to_step: false,
    wide: |_| 1,
    next: |at| at.wrapping_add(1),
    is_little: false,
    start: |_, _| {},
    is_fixed: |_| false,
    wrote: |_, _, _| {},
    was_read: |_, _| {},
    rate: |_| 0.0,
    measure: |_, _| {},
    alarm: NONE,
    tells: |_| None,
    wakes: 1e-3,
};

/// What a card is made of.
pub struct Kind {
    pub feels: fn() -> Vec<Feel>,
    pub dies: &'static [Die],
    /// Whether it measures voltages of the board.
    pub is_meter: bool,
}

/// The registers of a die.
#[derive(Clone, Debug)]
pub struct Regs {
    all: Vec<u64>,
    /// When it measures once, for those that are told to do so.
    pub once: f64,
    pub now: f64,
    /// Whatever else it has to remember.
    pub kept: u64,
}

impl Regs {
    pub fn get(&self, at: u8) -> u64 {
        self.all[usize::from(at)]
    }

    pub fn has(&self, at: u8, bits: u64) -> bool {
        self.get(at) & bits != 0
    }

    pub fn set(&mut self, at: u8, value: u64) {
        self.all[usize::from(at)] = value;
    }

    pub fn put(&mut self, all: &[(u8, u64)]) {
        all.iter().for_each(|(at, value)| self.set(*at, *value));
    }

    pub fn raise(&mut self, at: u8, bits: u64) {
        self.all[usize::from(at)] |= bits;
    }

    pub fn clear(&mut self, at: u8, bits: u64) {
        self.all[usize::from(at)] &= !bits;
    }

    /// Whole numbers in two bytes each, one after the other, the lowest byte first. What doesn't fit
    /// stands at the end of its range.
    pub fn low_first(&mut self, at: u8, values: &[f64]) {
        for (k, value) in (0..).zip(values) {
            let word = whole(*value, 16) as u16;
            self.set(at + 2 * k, u64::from(word & 255));
            self.set(at + 2 * k + 1, u64::from(word >> 8));
        }
    }

    pub fn high_first(&mut self, at: u8, values: &[f64]) {
        for (k, value) in (0..).zip(values) {
            let word = whole(*value, 16) as u16;
            self.set(at + 2 * k, u64::from(word >> 8));
            self.set(at + 2 * k + 1, u64::from(word & 255));
        }
    }

    /// Three bytes, the lowest first.
    pub fn three(&mut self, at: u8, value: f64) {
        // Those without a sign use all of it.
        let value = value.round().clamp(-8_388_608.0, 16_777_215.0) as i64 as u64;
        (0..3).for_each(|k| self.set(at + k, value >> (8 * k) & 255));
    }

    /// Two bytes that are written, the lowest first.
    pub fn pair(&self, at: u8) -> u16 {
        (self.get(at) | self.get(at + 1) << 8) as u16
    }
}

/// A number with a sign in so many bits, at the end of its range if it doesn't fit.
pub fn whole(value: f64, bits: u32) -> u64 {
    let most = 2f64.powi(bits as i32 - 1);
    let value = value.round().clamp(-most, most - 1.0) as i64;
    value as u64 & (1 << bits) - 1
}

/// What is around the chip.
pub struct World<'a> {
    pub felt: &'a [f64],
    /// By the pins of the model, and then that of its supply.
    pub volts: &'a [f64],
    noise: &'a mut Noise,
    /// Small errors that each piece has of its own, around 0 with a usual size of 1.
    own: &'a [f64; 6],
}

impl World<'_> {
    pub fn noise(&mut self) -> f64 {
        self.noise.next()
    }

    pub fn own(&self, which: usize) -> f64 {
        self.own[which % 6]
    }

    /// What it feels, with its own error and its noise.
    pub fn feels(&mut self, which: usize, error: f64, noise: f64) -> f64 {
        self.felt[which] + error * self.own(which) + noise * self.noise()
    }

    /// The voltage at a pin of the model.
    pub fn at(&self, pin: usize) -> f64 {
        self.volts[pin]
    }

    pub fn supply(&self) -> f64 {
        *self.volts.last().unwrap_or(&0.0)
    }
}

/// To which of four an address pin is joined: ground, supply, or one of the two lines, which it
/// knows by their edges.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Strap {
    is_high: bool,
    line: Option<u8>,
}

#[derive(Clone, Copy, Debug)]
struct Talked {
    /// Where the next byte goes or comes from, and which byte of a wide register.
    at: u8,
    k: u8,
    value: u64,
    is_told: bool,
    reads: bool,
    steps: bool,
    /// Bytes over SPI that say nothing yet.
    late: bool,
}

const QUIET: Talked = Talked { at: 0, k: 0, value: 0, is_told: false, reads: false, steps: true, late: false };

#[derive(Clone, Debug)]
struct Part {
    regs: Regs,
    rate: f64,
    next: f64,
    talked: Talked,
    bus: Bus,
    shown: Drive,
}

/// Such a chip on a board.
#[derive(Clone)]
pub struct Card {
    kind: &'static Kind,
    name: String,
    felt: Vec<f64>,
    volts: Vec<f64>,
    parts: Vec<Part>,
    straps: Vec<Strap>,
    used: Vec<bool>,
    wire: Wire,
    /// The die that is spoken to.
    who: usize,
    /// Somebody has selected it, so it listens to SPI only.
    is_serial: bool,
    has_power: bool,
    ready: f64,
    clock: f64,
    /// When it got the voltages at its pins, and when somebody read them.
    heard: f64,
    asked: f64,
    noise: Noise,
    own: [f64; 6],
}

impl std::fmt::Debug for Card {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Card").field("name", &self.name).field("parts", &self.parts).finish_non_exhaustive()
    }
}

/// Makes such a chip.
pub fn card(kind: &'static Kind, name: &str) -> Box<dyn Act> {
    let name = name.to_uppercase();
    let regs = || Regs { all: vec![0; 256], once: f64::INFINITY, now: 0.0, kept: 0 };
    let part = |_| Part {
        regs: regs(),
        rate: 0.0,
        next: f64::INFINITY,
        talked: QUIET,
        bus: Bus::default(),
        shown: Drive::Off,
    };
    let mut card = Card {
        kind,
        felt: (kind.feels)().iter().map(|f| f.value).collect(),
        volts: vec![0.0; 40],
        parts: kind.dies.iter().map(part).collect(),
        straps: vec![Strap::default(); 40],
        used: vec![true; 40],
        wire: Wire::default(),
        who: 0,
        is_serial: false,
        has_power: false,
        ready: 0.0,
        clock: -1.0,
        heard: 0.0,
        asked: f64::NEG_INFINITY,
        noise: Noise::new(name.bytes().fold(7, |n, b| n * 31 % 99_991 + u64::from(b))),
        own: [0.0; 6],
        name,
    };
    card.restart(0.0);
    Box::new(card)
}

impl Card {
    /// Whether an address pin is joined to the supply. Open ones are low.
    pub fn is_high(&self, pin: usize) -> bool {
        self.straps[pin].is_high
    }

    /// Whether a pin leads anywhere.
    pub fn is_used(&self, pin: usize) -> bool {
        self.used[pin]
    }

    /// 0 for ground, 1 for the supply, 2 for the data and 3 for the clock.
    pub fn strap(&self, pin: usize) -> u8 {
        self.straps[pin].line.unwrap_or(u8::from(self.straps[pin].is_high))
    }

    pub fn regs(&self, die: usize) -> &Regs {
        &self.parts[die].regs
    }

    /// The voltage at a pin, and that of its supply, as they were when it last measured.
    pub fn volt(&self, pin: usize) -> f64 {
        self.volts[pin]
    }

    pub fn supply(&self) -> f64 {
        self.volts.last().copied().unwrap_or(0.0)
    }

    pub fn is_called(&self, word: &str) -> bool {
        self.name.contains(word)
    }

    fn restart(&mut self, now: f64) {
        for (die, part) in self.kind.dies.iter().zip(&mut self.parts) {
            part.regs.all.fill(0);
            (part.regs.once, part.regs.kept, part.regs.now) = (f64::INFINITY, 0, now);
            (die.start)(&mut part.regs, &self.name);
            (part.rate, part.next, part.talked) = (0.0, f64::INFINITY, QUIET);
        }
        (0..self.parts.len()).for_each(|k| self.pace(now, k));
    }

    /// Notices that a die was told to measure at another pace.
    fn pace(&mut self, now: f64, k: usize) {
        let part = &mut self.parts[k];
        let rate = (self.kind.dies[k].rate)(&part.regs);
        if part.rate != rate {
            part.rate = rate;
            part.next = if rate > 0.0 { now + 1.0 / rate } else { f64::INFINITY };
        }
    }

    fn catch_up(&mut self, now: f64, k: usize) {
        let part = &mut self.parts[k];
        part.regs.now = now;
        let is_due = now >= part.next - 1e-9;
        if !is_due && now < part.regs.once - 1e-9 {
            return;
        }
        if is_due {
            part.next += (((now - part.next) * part.rate + 1e-6).floor() + 1.0) / part.rate;
        }
        if now >= part.regs.once - 1e-9 {
            part.regs.once = f64::INFINITY;
        }
        let mut world = World { felt: &self.felt, volts: &self.volts, noise: &mut self.noise, own: &self.own };
        (self.kind.dies[k].measure)(&mut part.regs, &mut world);
        self.pace(now, k);
    }

    fn read(&mut self) -> u8 {
        let die = &self.kind.dies[self.who];
        let part = &mut self.parts[self.who];
        let own = &mut part.talked;
        let wide = (die.wide)(own.at).max(1);
        if own.k == 0 {
            own.value = part.regs.get(own.at);
        }
        let place = if die.is_little { own.k } else { wide - 1 - own.k };
        let byte = (own.value >> (8 * u32::from(place))) as u8;
        own.k += 1;
        if own.k == wide {
            own.k = 0;
            (die.was_read)(&mut part.regs, own.at);
            if own.steps {
                own.at = (die.next)(own.at);
            }
        }
        byte
    }

    fn write(&mut self, now: f64, byte: u8) {
        let die = &self.kind.dies[self.who];
        let part = &mut self.parts[self.who];
        let own = &mut part.talked;
        let wide = (die.wide)(own.at).max(1);
        if own.k == 0 {
            own.value = 0;
        }
        let place = if die.is_little { own.k } else { wide - 1 - own.k };
        own.value |= u64::from(byte) << (8 * u32::from(place));
        own.k += 1;
        if own.k < wide {
            return;
        }
        own.k = 0;
        let (at, before) = (own.at, part.regs.get(own.at));
        if own.steps {
            own.at = (die.next)(own.at);
        }
        if !(die.is_fixed)(at) {
            part.regs.set(at, own.value);
            part.regs.now = now;
            (die.wrote)(&mut part.regs, at, before);
            self.pace(now, self.who);
        }
    }

    fn shows(&mut self, out: &mut Vec<Change>) {
        for (die, part) in self.kind.dies.iter().zip(&mut self.parts) {
            if die.alarm == NONE {
                continue;
            }
            let to = if self.has_power { (die.tells)(&part.regs).unwrap_or_default() } else { Drive::Off };
            if part.shown != to {
                part.shown = to;
                out.push(Change { pin: die.alarm, to, after: 0.0 });
            }
        }
    }

    /// Lets the bus of a die do something with the chip.
    fn on_bus(&mut self, k: usize, does: impl FnOnce(&mut Bus, Option<usize>, &mut Card)) {
        let before = std::mem::replace(&mut self.who, k);
        let mut bus = self.parts[k].bus;
        let out = Some(self.kind.dies[k].out).filter(|o| *o != NONE);
        does(&mut bus, out, self);
        self.parts[k].bus = bus;
        self.who = before;
    }

    fn serials(&self) -> impl Iterator<Item = usize> + use<> {
        self.kind.dies.iter().enumerate().filter(|d| d.1.serial != Serial::No).map(|d| d.0)
    }
}

impl Talks for Card {
    fn answers(&self, now: f64, address: u8) -> bool {
        self.has_power
            && !self.is_serial
            && now >= self.ready
            && self.kind.dies.iter().any(|d| (d.at)(self) == Some(address))
    }

    fn begins(&mut self, now: f64, address: u8, reads: bool) {
        self.asked = now;
        self.who = self.kind.dies.iter().position(|d| (d.at)(self) == Some(address)).unwrap_or(0);
        self.catch_up(now, self.who);
        let own = &mut self.parts[self.who].talked;
        (own.is_told, own.reads, own.k) = (reads, reads, 0);
    }

    fn takes(&mut self, now: f64, byte: u8) -> bool {
        let steps = self.kind.dies[self.who].is_told_to_step;
        let page = self.kind.dies[self.who].page;
        let part = &mut self.parts[self.who];
        let own = &mut part.talked;
        if std::mem::replace(&mut own.is_told, true) {
            self.write(now, byte);
        } else if steps {
            (own.at, own.steps) = (byte & 0x7F, byte & 0x80 != 0);
        } else {
            (own.at, own.steps) = (page(&part.regs, byte, false), true);
        }
        true
    }

    fn gives(&mut self, _now: f64) -> u8 {
        self.read()
    }
}

impl Swaps for Card {
    fn begins(&mut self, _now: f64) {
        self.is_serial = true;
        self.parts[self.who].talked = QUIET;
    }

    fn swaps(&mut self, now: f64, byte: u8) -> Option<u8> {
        if !self.has_power || now < self.ready {
            return None;
        }
        let serial = self.kind.dies[self.who].serial;
        if !self.parts[self.who].talked.is_told {
            self.catch_up(now, self.who);
            let is_stepped = serial == Serial::Steps;
            let part = &mut self.parts[self.who];
            let at = (self.kind.dies[self.who].page)(&part.regs, byte & if is_stepped { 0x3F } else { 0x7F }, true);
            let own = &mut part.talked;
            *own = Talked {
                at,
                is_told: true,
                reads: byte & 0x80 != 0,
                steps: !is_stepped || byte & 0x40 != 0,
                late: serial == Serial::Late,
                ..QUIET
            };
            if own.reads && own.late {
                return Some(0);
            }
            return own.reads.then(|| self.read());
        }
        if self.parts[self.who].talked.reads {
            return Some(self.read());
        }
        self.write(now, byte);
        None
    }
}

impl Act for Card {
    fn copy(&self) -> Box<dyn Act> {
        Box::new(self.clone())
    }

    fn power(&mut self, now: f64, is_on: bool, out: &mut Vec<Change>) {
        out.push(Change { pin: SDA, to: Drive::Off, after: 0.0 });
        self.wire.reset();
        (self.has_power, self.is_serial) = (is_on, false);
        self.ready = now + self.kind.dies[0].wakes;
        self.restart(now);
        for (die, part) in self.kind.dies.iter().zip(&mut self.parts) {
            part.bus = Bus::default();
            if die.out != NONE {
                out.push(Change { pin: die.out, to: Drive::Off, after: 0.0 });
            }
        }
        self.shows(out);
    }

    fn edge(&mut self, now: f64, pin: usize, is_high: bool, out: &mut Vec<Change>) {
        let strap = &mut self.straps[pin];
        if now > 0.0 && strap.is_high != is_high && pin > SCL {
            // Both lines never move at once. The clock is told of before.
            strap.line = Some(if now - self.clock < 1e-9 { 3 } else { 2 });
        }
        strap.is_high = is_high;
        if pin == SCL {
            self.clock = now;
        }
        if !self.is_serial {
            match pin {
                SDA => {
                    let mut wire = self.wire;
                    wire.data(now, is_high, SDA, self, out);
                    self.wire = wire;
                }
                SCL => {
                    let mut wire = self.wire;
                    wire.clock(now, is_high, SDA, self, out);
                    self.wire = wire;
                }
                _ => {}
            }
        }
        for k in self.serials() {
            match pin {
                SDA => self.parts[k].bus.data(is_high),
                SCL => self.on_bus(k, |bus, pin, own| bus.clock(now, is_high, pin, own, out)),
                // It is told of all levels as it starts, which selects nothing.
                _ if pin == self.kind.dies[k].select && self.has_power => {
                    self.on_bus(k, |bus, pin, own| bus.select(now, !is_high, pin, own, out));
                }
                _ => {}
            }
        }
        self.shows(out);
    }

    fn talk(&self, clock: usize, data: usize) -> Talk {
        if !self.is_serial || (clock, data) != (SCL, SDA) {
            return Talk::Edges;
        }
        let mut chosen = self.serials().filter(|k| self.parts[*k].bus.is_selected());
        match (chosen.next(), chosen.next()) {
            (None, _) => Talk::Deaf,
            (Some(k), None) => self.parts[k].bus.talk(true),
            _ => Talk::Edges,
        }
    }

    fn bytes(&mut self, now: f64, bit: f64, bytes: &[u8], answers: &mut [Option<u8>], out: &mut Vec<Change>) {
        if let Some(k) = self.serials().find(|k| self.parts[*k].bus.is_selected()) {
            self.on_bus(k, |bus, pin, own| bus.bytes(now, bit, bytes, answers, pin, own, out));
            self.shows(out);
        }
    }

    fn due(&self) -> f64 {
        let mut due = f64::INFINITY;
        for (die, part) in self.kind.dies.iter().zip(&self.parts) {
            let tells = die.alarm != NONE && self.used[die.alarm] && (die.tells)(&part.regs).is_some();
            if self.kind.is_meter {
                let is_read = self.heard - self.asked < 0.05;
                let next = if is_read { part.next } else { part.next.max(self.heard + LAZY) };
                due = due.min(next).min(part.regs.once);
            } else if tells {
                due = due.min(part.next).min(part.regs.once);
            }
        }
        if self.has_power { due } else { f64::INFINITY }
    }

    fn wake(&mut self, now: f64, out: &mut Vec<Change>) {
        (0..self.parts.len()).for_each(|k| self.catch_up(now, k));
        self.shows(out);
    }

    fn wires(&mut self, used: &[bool]) {
        self.used[..used.len()].copy_from_slice(used);
    }

    fn feels(&self) -> Vec<Feel> {
        let all = (self.kind.feels)();
        all.into_iter().zip(&self.felt).map(|(f, value)| Feel { value: *value, ..f }).collect()
    }

    fn feel(&mut self, which: usize, value: f64) {
        self.felt[which] = value;
    }

    fn addresses(&self) -> Vec<u8> {
        if self.is_serial { Vec::new() } else { all_addresses(self) }
    }

    fn seat(&mut self, place: u32) {
        self.noise = Noise::new(2 * u64::from(place) + 4711);
        self.own = [0.0; 6].map(|_| self.noise.next().clamp(-2.0, 2.0));
    }

    fn asks(&self) -> bool {
        self.kind.is_meter
    }

    fn hears(&mut self, now: f64, volts: &[f64]) {
        self.heard = now;
        self.volts.clear();
        self.volts.extend(volts);
    }
}
