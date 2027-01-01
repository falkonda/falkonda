//! The pins, and what leads which signal to which of them.

use super::super::model::Model;
use super::sleep::Sleep;
use super::{Parts, base, source};
use crate::{Pin, Stop};

/// The most that a chip has: GPIO0 to GPIO48 in the ESP32-S3.
pub const COUNT: usize = 49;
/// A set of signals. Those from 129 on have no place in the ESP32-C6: they are of parts that others have twice.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signals([u64; 4]);

impl Signals {
    const ALL: Signals = Signals([!0; 4]);

    fn has(&self, signal: u8) -> bool {
        self.0[usize::from(signal >> 6)] >> (signal & 63) & 1 != 0
    }

    fn put(&mut self, signal: u8, is_on: bool) {
        let word = &mut self.0[usize::from(signal >> 6)];
        *word = *word & !(1 << (signal & 63)) | u64::from(is_on) << (signal & 63);
    }

    fn all(self) -> impl Iterator<Item = u8> {
        (0..4u8).flat_map(move |k| {
            let mut left = self.0[usize::from(k)];
            std::iter::from_fn(move || {
                let bit = (left != 0).then(|| left.trailing_zeros() as u8)?;
                left &= left - 1;
                Some(k << 6 | bit)
            })
        })
    }
}

/// The signal of a pin that the program drives itself.
const OWN: u32 = 128;
/// The first of the eight that a processor reaches with instructions of their own, for each of the two.
const BY_WORD: [u8; 2] = [28, 200];
/// Places in the table of the inputs that aren't pins.
const HIGH: u32 = 0x38;
const LOW: u32 = 0x3C;

/// Where the registers are.
/// Those of the pins from 32 on stand behind them.
const HIGHER: u32 = 0x0C;
const OUT: u32 = 0x04;
const DRIVES: u32 = 0x20;
const TOLD: u32 = 0x44;
const HIGH_TOLD: u32 = 0x50;
const EACH: u32 = 0x74;
const FROM: u32 = 0x154;
const TO: u32 = 0x554;

/// The first signal of the serial port.
const SERIAL: u8 = 6;

#[derive(Clone, Copy, Debug)]
pub struct Pins {
    /// Those where something of the board is simulated.
    pub watched: u64,
    around: u64,
    levels: u64,
    does: [Pin; COUNT],
    /// The levels of the signals, and whether each one drives.
    signals: Signals,
    drives: Signals,
    /// The signal that each pin takes, if it takes one.
    takes: [u8; COUNT],
    /// Edges that came while the program listened.
    told: u64,
    /// The signals that each pin leads into the chip.
    into: [Signals; COUNT],
    /// Those that lead somewhere because the program wants it.
    heard: u64,
}

const NOTHING: u8 = 0xFF;

impl Default for Pins {
    fn default() -> Pins {
        Pins {
            watched: 0,
            around: 0,
            levels: 0,
            does: [Pin::Free; COUNT],
            signals: Signals::default(),
            drives: Signals::ALL,
            takes: [NOTHING; COUNT],
            told: 0,
            into: [Signals::default(); COUNT],
            heard: 0,
        }
    }
}

impl Pins {
    pub fn does(&self, pin: usize) -> Pin {
        self.does.get(pin).copied().unwrap_or_default()
    }
}

impl Parts {
    /// Keeps what is around the chip when it begins again.
    pub(super) fn start_pins(&mut self, now: u64) {
        let old = self.pins;
        self.pins =
            Pins { watched: old.watched, around: old.around, does: old.does, ..Pins::default() };
        if self.model().is_like_s3() {
            // By table 2-1 of their sheets: only those of the flash are held high, and the last two that choose the start low.
            for pin in (0..self.pin_count() as u32).filter(|p| !(26..=32).contains(p)) {
                let at = base::MUX + 4 + pin * 4;
                self.set(at, self.get(at) & !(1 << 8) | u32::from(matches!(pin, 45 | 46)) << 7);
            }
        }
        for pin in self.wiring().held {
            let at = base::MUX + 4 + pin * 4;
            self.set(at, self.get(at) | 1 << 8 | 1 << 9);
        }
        if self.has_lines {
            // Nothing drives them until the program asks for it.
            for pin in 0..self.pin_count() as u32 {
                self.set(base::PINS + TO + pin * 4, u32::from(OWN));
            }
        }
        (0..=255).for_each(|signal| self.see_input(signal));
        self.see_pins(now);
        (0..self.pin_count()).for_each(|p| self.see_level(p, now));
    }

    /// How many pins it has.
    fn pin_count(&self) -> usize {
        self.wiring().count
    }

    /// The bit of a pin in a register that has another one for the pins from 32 on.
    fn pin_bit(&self, at: u32, p: usize) -> bool {
        self.get(base::PINS + if p < 32 { at } else { at + HIGHER }) >> (p & 31) & 1 != 0
    }

    fn work_out(&mut self, p: usize) -> Pin {
        let k = p as u32;
        let mux = self.get(base::MUX + 4 + k * 4);
        let bit = |parts: &Parts, at: u32| parts.get(at) >> k & 1 != 0;
        let mut mux = mux;
        if self.model() == Model::First {
            if let Some(part) = self.older_voltage(k) {
                self.pins.takes[p] = NOTHING;
                return Pin::Part(part);
            }
            if let Some((is_on, level, is_open, pull)) = self.older_low_pin(k) {
                self.pins.takes[p] = NOTHING;
                return shape(is_on, level, is_open, pull);
            }
            // The last ones can only hear.
            if k >= 34 {
                self.pins.takes[p] = NOTHING;
                return Pin::Free;
            }
            if self.is_low_pin(k) {
                mux = mux & !(3 << 7) | self.older_pull(k);
            }
        }
        // The small part that stays on in sleep can take over the first eight, and more in the older chips.
        if self.model().is_like_s3() {
            if let Some(part) = self.s2_voltage(k).filter(|_| self.model() == Model::S2) {
                self.pins.takes[p] = NOTHING;
                return Pin::Part(part);
            }
            if let Some((is_on, level, is_open, pull)) = self.s3_low_pin(k) {
                self.pins.takes[p] = NOTHING;
                return shape(is_on, level, is_open, pull);
            }
        } else if k < 8 && !matches!(self.model(), Model::H2 | Model::First) && bit(self, base::ALWAYS + 0x28) {
            let pull = self.get(base::LOW_PINS + 0x48 + k * 4);
            let is_open = self.has(base::LOW_PINS + 0x28 + k * 4, 2);
            let level = bit(self, base::LOW_PINS);
            self.pins.takes[p] = NOTHING;
            return shape(bit(self, base::LOW_PINS + 0x0C), level, is_open, pull);
        }
        let conf = self.get(base::PINS + TO + k * 4);
        let is_open = self.has(base::PINS + EACH + k * 4, 2);
        let (takes, is_on, level) = match mux >> 12 & 7 {
            f if f == 1 || f == 0 && self.wiring().plain >> p & 1 != 0 => {
                let signal = conf & 0xFF;
                let own = self.pin_bit(DRIVES, p);
                let (takes, is_on, level) = if signal == OWN || signal > OWN && !self.has_lines {
                    (NOTHING, own, self.pin_bit(OUT, p))
                } else {
                    let is_on = if conf >> 9 & 1 != 0 { own } else { self.drives(signal as u8) };
                    (signal as u8, is_on, self.signal(signal as u8))
                };
                (takes, is_on != (conf >> 10 & 1 != 0), level != (conf >> 8 & 1 != 0))
            }
            0 if p == self.wiring().serial.0 => (SERIAL, true, self.signal(SERIAL)),
            f if f == self.wiring().fast_by => match self.wiring().fast.iter().find(|f| f.0 == p) {
                Some((_, s)) => (*s, self.drives(*s), self.signal(*s)),
                None => (NOTHING, false, false),
            },
            _ => (NOTHING, false, false),
        };
        self.pins.takes[p] = takes;
        // That one of the ESP32-S2 can only listen.
        let mut is_on = is_on && !(p == 46 && self.model() == Model::S2);
        // In light sleep a pin does what its five lowest bits say, if the second one says so. ESP-IDF lets go of nearly
        // all of them that way, so that nothing flows through a resistor for as long as it sleeps.
        if self.rest.sleep == Sleep::Light && mux >> 1 & 1 != 0 {
            is_on &= mux & 1 != 0;
            if !(self.model() == Model::First && self.is_low_pin(k)) {
                mux = mux & !(3 << 7) | (mux >> 2 & 1) << 7 | (mux >> 3 & 1) << 8;
            }
        }
        shape(is_on, level, is_open, mux)
    }

    fn signal(&self, signal: u8) -> bool {
        self.pins.signals.has(signal)
    }

    fn drives(&self, signal: u8) -> bool {
        self.pins.drives.has(signal)
    }

    fn see_pin(&mut self, p: usize, now: u64) {
        if self.get(base::ALWAYS + 0x2C + p as u32 / 32 * 4) >> (p & 31) & 1 != 0 {
            // It is held as it is.
            return;
        }
        if self.model() == Model::First && self.older_holds(p as u32) {
            return;
        }
        let new = self.work_out(p);
        if new == self.pins.does[p] {
            return;
        }
        self.pins.does[p] = new;
        if self.pins.watched >> p & 1 != 0 {
            self.stop = Some(Stop::Pins);
            self.changed = now;
            self.is_urgent = true;
        }
        self.see_level(p, now);
    }

    pub fn see_pins(&mut self, now: u64) {
        for p in 0..self.pin_count() {
            self.see_pin(p, now);
        }
    }

    fn level(&self, p: usize) -> bool {
        match self.pins.does[p] {
            Pin::High => true,
            Pin::Low => false,
            Pin::Part(part) => part > 127,
            _ if self.pins.watched >> p & 1 != 0 => self.pins.around >> p & 1 != 0,
            does => does == Pin::Up,
        }
    }

    pub(super) fn levels(&self) -> u64 {
        self.pins.levels
    }

    /// Finds out if the level of a pin is another now, and tells whoever listens.
    fn see_level(&mut self, p: usize, now: u64) {
        let level = self.level(p);
        if (self.pins.levels >> p & 1 != 0) == level {
            return;
        }
        self.pins.levels ^= 1 << p;
        let kind = self.bits(base::PINS + EACH + p as u32 * 4, 7, 3);
        if matches!((kind, level), (1, true) | (2, false) | (3, _)) {
            self.pins.told |= 1 << p;
        }
        self.tell_pins();
        self.signal_comes(p, now);
    }

    pub(super) fn see_levels(&mut self, now: u64) {
        (0..COUNT).for_each(|p| self.see_level(p, now));
    }

    /// Leads a change of a pin to the parts that take it in.
    fn signal_comes(&mut self, p: usize, now: u64) {
        for signal in self.pins.into[p].all() {
            let level = self.input(signal);
            self.hears(signal, level, now);
        }
    }

    fn hears(&mut self, signal: u8, level: bool, now: u64) {
        match signal {
            6 => self.serial_hears(0, level, now),
            9 => self.serial_hears(1, level, now),
            129 => self.serial_hears(2, level, now),
            71 | 72 => self.pulses_hear(usize::from(signal - 71), level, now),
            161 | 162 => self.pulses_hear(usize::from(signal - 159), level, now),
            87..=95 => self.bridge_hears(0, signal, level, now),
            140..=148 => self.bridge_hears(1, signal - 140 + 87, level, now),
            228..=231 => self.pulses_hear(usize::from(signal - 224), level, now),
            101..=116 | 208..=223 => self.counts_hear(signal, level),
            _ => {}
        }
    }

    /// Remembers where a signal comes from.
    fn see_input(&mut self, signal: u8) {
        for p in 0..self.pin_count() {
            let leads = self.leads(p, signal);
            self.pins.into[p].put(signal, leads);
        }
        self.pins.heard = (0..256)
            .map(|s| self.get(base::PINS + FROM + s * 4))
            .filter(|conf| conf >> 7 & 1 != 0 && (conf & 63) < COUNT as u32)
            .fold(0, |all, conf| all | 1 << (conf & 63));
    }

    pub(super) fn set_drives(&mut self, signal: u8, is_on: bool, now: u64) {
        if self.drives(signal) != is_on {
            self.pins.drives.put(signal, is_on);
            self.see_signal(signal, now);
        }
    }

    /// The pin that a part takes a signal from, if it is one.
    fn leads(&self, p: usize, signal: u8) -> bool {
        let conf = self.get(base::PINS + FROM + u32::from(signal) * 4);
        if conf >> 7 & 1 != 0 {
            conf & 63 == p as u32
        } else {
            match signal {
                SERIAL => p == self.wiring().serial.1,
                _ => self.wiring().fast.contains(&(p, signal)),
            }
        }
    }

    pub(super) fn input(&self, signal: u8) -> bool {
        let conf = self.get(base::PINS + FROM + u32::from(signal) * 4);
        let turns = conf >> 6 & 1 != 0;
        let level = if conf >> 7 & 1 != 0 {
            match conf & 63 {
                HIGH => true,
                LOW => false,
                p => self.pins.levels >> p & 1 != 0,
            }
        } else {
            match signal {
                SERIAL => self.pins.levels >> self.wiring().serial.1 & 1 != 0,
                _ => match self.wiring().fast.iter().find(|f| f.1 == signal) {
                    Some((p, _)) => self.pins.levels >> p & 1 != 0,
                    None => true,
                },
            }
        };
        level != (turns && conf >> 7 & 1 != 0)
    }

    /// The eight pins that a processor reads and writes with instructions of their own.
    pub fn own_inputs(&self, is_second: bool) -> u32 {
        let first = BY_WORD[usize::from(is_second)];
        (0..8).map(|k| u32::from(self.input(first + k)) << k).sum()
    }

    pub fn drive_own(&mut self, levels: u32, is_second: bool, now: u64) {
        for k in 0..8u8 {
            self.put_signal(BY_WORD[usize::from(is_second)] + k, levels >> k & 1 != 0, now);
        }
    }

    /// Whether anything of the board or of the chip sees a signal.
    pub(super) fn is_listened(&self, signal: u8) -> bool {
        let seen = self.pins.watched | self.pins.heard;
        (0..self.pin_count()).any(|p| self.pins.takes[p] == signal && seen >> p & 1 != 0)
    }

    /// The only pin that shows a signal, if somebody outside sees it and nothing in the chip listens.
    pub(super) fn only_pin(&self, signal: u8) -> Option<usize> {
        let mut all = (0..self.pin_count()).filter(|p| self.pins.takes[*p] == signal);
        let own = all.next().filter(|_| all.next().is_none())?;
        let is = |set: u64| set >> own & 1 != 0;
        let level = if self.signal(signal) { Pin::High } else { Pin::Low };
        (is(self.pins.watched) && !is(self.pins.heard) && self.pins.does[own] == level)
            .then_some(own)
    }

    /// The pin that leads a signal into the chip, as it is.
    pub(super) fn pin_into(&self, signal: u8) -> Option<usize> {
        let conf = self.get(base::PINS + FROM + u32::from(signal) * 4);
        match conf >> 6 & 3 {
            2 => Some((conf & 63) as usize).filter(|p| *p < COUNT),
            0 | 1 => self.wiring().fast.iter().find(|f| f.1 == signal).map(|f| f.0),
            _ => None,
        }
    }

    /// A part has another level at one of its outputs.
    pub(super) fn put_signal(&mut self, signal: u8, level: bool, now: u64) {
        if self.signal(signal) != level {
            self.pins.signals.put(signal, level);
            self.see_signal(signal, now);
        }
    }

    fn see_signal(&mut self, signal: u8, now: u64) {
        for p in 0..self.pin_count() {
            if self.pins.takes[p] == signal {
                self.see_pin(p, now);
            }
        }
    }

    pub fn set_level(&mut self, p: usize, level: bool, now: u64) {
        if p < COUNT {
            let bit = 1 << p;
            self.pins.around = if level { self.pins.around | bit } else { self.pins.around & !bit };
            self.see_level(p, now);
        }
    }

    /// Whether a pin has the level that shall wake the chip.
    pub(super) fn pins_wake(&self) -> bool {
        (0..self.pin_count()).any(|p| {
            let conf = self.get(base::PINS + EACH + p as u32 * 4);
            let level = self.pins.levels >> p & 1 != 0;
            conf >> 10 & 1 != 0 && matches!((conf >> 7 & 7, level), (4, false) | (5, true))
        })
    }

    /// The pins that the program listens to by their level rather than an edge.
    fn told_now(&self) -> u64 {
        let mut told = self.pins.told;
        for p in 0..self.pin_count() {
            let kind = self.bits(base::PINS + EACH + p as u32 * 4, 7, 3);
            let level = self.pins.levels >> p & 1 != 0;
            if matches!((kind, level), (4, false) | (5, true)) {
                told |= 1 << p;
            }
        }
        told
    }

    fn tell_pins(&mut self) {
        let told = self.told_now();
        let (mut normal, mut urgent) = (0u64, 0u64);
        for p in 0..self.pin_count() {
            let to = self.bits(base::PINS + EACH + p as u32 * 4, 13, 5);
            normal |= u64::from(to & 1) << p;
            urgent |= u64::from(to >> 1 & 1) << p;
        }
        self.raise(source::PINS, told & normal != 0);
        self.raise(source::PINS_URGENT, told & urgent != 0);
    }

    pub(super) fn read_pins(&mut self, k: u32) -> u32 {
        match k {
            0x3C => self.pins.levels as u32,
            0x40 => (self.pins.levels >> 32) as u32,
            0x38 if !self.is_strapped => {
                self.start_strap();
                self.get(base::PINS + k)
            }
            TOLD => self.told_now() as u32,
            HIGH_TOLD => (self.told_now() >> 32) as u32,
            0x5C | 0x60 | 0x68 | 0x6C => {
                let bit = if matches!(k, 0x5C | 0x68) { 13 } else { 14 };
                let listens = |p: &u32| self.has(base::PINS + EACH + p * 4, bit);
                let mask: u64 = (0..COUNT as u32).filter(listens).map(|p| 1 << p).sum();
                let told = self.told_now() & mask;
                (if k < 0x68 { told } else { told >> 32 }) as u32
            }
            _ => self.get(base::PINS + k),
        }
    }

    pub(super) fn write_pins(&mut self, k: u32, value: u32, now: u64) {
        let at = base::PINS + k;
        match k {
            // Three registers for each: the value, bits to set, bits to clear.
            0x04 | 0x20 | 0x10 | 0x2C => self.set(at, value),
            0x08 | 0x24 | 0x14 | 0x30 => self.set(at - 4, self.get(at - 4) | value),
            0x0C | 0x28 | 0x18 | 0x34 => self.set(at - 8, self.get(at - 8) & !value),
            0x44 => self.pins.told = self.pins.told >> 32 << 32 | u64::from(value),
            0x48 => self.pins.told |= u64::from(value),
            0x4C => self.pins.told &= !u64::from(value),
            0x50 => self.pins.told = self.pins.told & 0xFFFF_FFFF | u64::from(value) << 32,
            0x54 => self.pins.told |= u64::from(value) << 32,
            0x58 => self.pins.told &= !(u64::from(value) << 32),
            0x38..=0x40 => {}
            _ => self.set(at, value),
        }
        match k {
            0x04..=0x34 => {
                let changed = if matches!(k, 0x04 | 0x20 | 0x10 | 0x2C) { !0 } else { value };
                let from = if matches!(k, 0x10..=0x18 | 0x2C..=0x34) { 32 } else { 0 };
                for p in (from..self.pin_count().min(from + 32)).filter(|p| changed >> (p & 31) & 1 != 0) {
                    self.see_pin(p, now);
                }
            }
            0x44..=0x58 => self.tell_pins(),
            0x74..=0x134 => {
                self.see_pin(((k - EACH) / 4) as usize, now);
                self.tell_pins();
            }
            FROM..=0x550 => {
                let signal = ((k - FROM) / 4) as u8;
                self.see_input(signal);
            }
            TO..=0x614 => self.see_pin(((k - TO) / 4) as usize, now),
            _ => {}
        }
    }

    pub(super) fn write_low_pins(&mut self, k: u32, value: u32, now: u64) {
        let at = base::LOW_PINS + k;
        match k {
            0x04 | 0x10 | 0x1C => self.set(at - 4, self.get(at - 4) | value),
            0x08 | 0x14 | 0x20 => self.set(at - 8, self.get(at - 8) & !value),
            _ => self.set(at, value),
        }
        self.see_pins(now);
    }
}

fn shape(is_on: bool, level: bool, is_open: bool, pull: u32) -> Pin {
    match (is_on, level) {
        (true, false) => Pin::Low,
        (true, true) if !is_open => Pin::High,
        _ if pull >> 8 & 1 != 0 => Pin::Up,
        _ if pull >> 7 & 1 != 0 => Pin::Down,
        _ => Pin::Free,
    }
}
