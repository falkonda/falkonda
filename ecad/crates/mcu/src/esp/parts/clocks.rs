//! Clocks, what stays on while the chip sleeps, what is burnt in, and the parts that aren't digital.

use super::super::model::Model;
use super::{FAST, HZ, Parts, SLOW, base, due, reset, source, ticks_of};

/// A quartz for a watch, if one is there.
const WATCH: f64 = 32_768.0;
/// Bits of the clock that runs on in sleep.
const LONG: u64 = (1 << 48) - 1;

impl Parts {
    /// Ticks of a cycle of the processor, by what is chosen now.
    fn processor_step(&self) -> u32 {
        match self.model() {
            Model::C6 => {}
            Model::C3 | Model::S3 | Model::S2 => return self.c3_step(),
            Model::H2 => return self.h2_step(),
            Model::First => return self.first_step(),
        }
        let from = self.bits(base::CLOCKS + 0x110, 16, 2);
        let by = self.get(base::CLOCKS + 0x118);
        match from {
            0 => self.quartz() as u32 * ((by & 0xFF) + 1),
            1 if by >> 16 & 1 != 0 => (HZ / 120_000_000) as u32,
            // 480 MHz divided by three, and by what is chosen.
            1 => (HZ / 160_000_000) as u32 * ((by >> 8 & 0xFF) + 1),
            _ => (HZ as f64 / FAST) as u32 * ((by & 0xFF) + 1),
        }
    }

    pub(super) fn write_clocks(&mut self, k: u32, value: u32, now: u64) {
        let old = self.get(base::CLOCKS + k);
        self.set(base::CLOCKS + k, value);
        if value & !old & 2 != 0 {
            self.renew(k, now);
        }
        match k {
            0x110 | 0x118 => self.see_step(),
            0x00..=0x14 => self.see_serials(now),
            0x38 => self.see_light(now),
            _ => {}
        }
    }

    /// The processor may have another clock now.
    pub(super) fn see_step(&mut self) {
        let step = self.processor_step();
        if step != self.step {
            self.step = step;
            self.hunger.is_new = true;
            self.is_urgent = true;
        }
    }

    /// A part begins anew, because the program pulls its reset.
    pub(super) fn renew(&mut self, k: u32, now: u64) {
        // Its registers, how many bytes of them, its interrupt, its moment, and its signals with their rest.
        let (at, size, source, moment, wires, rest) = match k {
            0x20 => (base::WIRES, 0x100, source::WIRES, Some(due::WIRES), 45..47, true),
            0x1E0 => (base::MORE_WIRES, 0x100, source::MORE_WIRES, Some(due::MORE_WIRES), 55..57, true),
            // What is in the memory of the pulses stays.
            0x2C => (base::PULSES, 0x100, source::PULSES, Some(due::PULSES), 71..73, false),
            0x34 => (base::LIGHT, 0x1000, source::LIGHT, Some(due::LIGHT), 0..6, false),
            0x204 => (base::MORE_BRIDGE, 0x1000, source::MORE_BRIDGE, Some(due::MORE_BRIDGE), 140..146, false),
            0x21C => (base::MORE_BUS, 0x1000, source::MORE_BUS, Some(due::MORE_BUS), 0..0, false),
            0x80 => (base::VOLTS, 0x1000, source::VOLTS, Some(due::VOLTS), 0..0, false),
            0x94 => (base::COUNTS, 0x1000, source::COUNTS, None, 0..0, false),
            0x9C => (base::BRIDGE, 0x1000, source::BRIDGE, Some(due::BRIDGE), 87..93, false),
            0xC0 => (base::BUS, 0x1000, source::BUS, Some(due::BUS), 0..0, false),
            _ => return,
        };
        for word in (at..at + size).step_by(4) {
            if self.get(word) != 0 {
                self.set(word, 0);
            }
        }
        let resets = self.resets.clone();
        for (word, value) in resets.iter().filter(|(word, _)| (at..at + size).contains(word)) {
            self.set(*word, *value);
        }
        match k {
            0x20 => self.wires[0] = Default::default(),
            0x1E0 => self.wires[1] = Default::default(),
            0x2C => self.pulses = Default::default(),
            0x34 => self.light = Default::default(),
            0x80 => self.volts = Default::default(),
            0x94 => self.counts = Default::default(),
            0x9C => self.bridges[0] = Default::default(),
            0x204 => self.bridges[1] = Default::default(),
            0x21C => self.buses[1] = Default::default(),
            _ => self.buses[0] = Default::default(),
        }
        if let Some(moment) = moment {
            self.set_due(moment, u64::MAX);
        }
        self.raise(source, false);
        for wire in wires {
            self.put_signal(wire, rest, now);
        }
    }

    /// Hertz of the slow clock that is chosen.
    pub(super) fn slow(&self) -> f64 {
        match self.bits(base::LOW_CLOCKS, 0, 2) {
            1 => WATCH,
            // The older ones can take a part of their fast one.
            2 if self.model().is_like_c3() || self.has_lines => self.speeds().own / 256.0,
            _ => SLOW,
        }
    }

    /// It counts cycles of the quartz while so many of a slow clock pass.
    pub(super) fn begin_measure(&mut self, group: usize, value: u32, now: u64) {
        if value >> 31 != 0 {
            let at = base::TIMERS + group as u32 * 0x1000;
            let (count, hz) = self.measures(value);
            self.measured[group] = (now + ticks_of(count, hz), (count * self.speeds().quartz / hz) as u32);
            self.set(at + 0x68, value);
        }
    }

    /// How many cycles of which slow clock are measured.
    fn measures(&self, conf: u32) -> (f64, f64) {
        let hz = [SLOW, self.speeds().own / 256.0, WATCH, SLOW][(conf >> 13 & 3) as usize];
        (f64::from(conf >> 16 & 0x7FFF), hz)
    }

    pub(super) fn read_measure(&self, group: usize, k: u32, now: u64) -> u32 {
        let conf = base::TIMERS + group as u32 * 0x1000 + 0x68;
        let value = self.get(conf - 0x68 + k);
        let (ends, mut found) = self.measured[group];
        if self.has(conf, 12) && !self.has(conf, 31) {
            // It measures again and again by itself, from the start of the chip on.
            let (count, hz) = self.measures(self.get(conf));
            found = (count * self.speeds().quartz / hz) as u32;
        }
        let is_ready = now >= ends;
        match k {
            0x68 => value & !(1 << 15) | u32::from(is_ready) << 15,
            _ if is_ready => found << 7 | 1,
            _ => 0,
        }
    }

    // What isn't digital has its registers behind a small bus.

    pub(super) fn read_analog(&self, k: u32) -> u32 {
        match k {
            // The clock of 480 MHz is always tuned already.
            0x18 => self.get(base::ANALOG + k) | 1 << 24,
            _ => self.get(base::ANALOG + k) & !(1 << 25),
        }
    }

    pub(super) fn write_analog(&mut self, at: u32, value: u32) {
        self.set(at, value);
        if at < base::ANALOG + 8 {
            let found = self.ask_analog(value);
            self.set(at, value & 0xFF00_FFFF | u32::from(found) << 16);
        }
    }

    /// The block, the register, what to write, and whether to write.
    fn ask_analog(&mut self, value: u32) -> u8 {
        let (block, number, new) = (value as u8, (value >> 8) as u8, (value >> 16) as u8);
        let old = self.analog.iter_mut().find(|a| a.0 == block && a.1 == number);
        if value >> 24 & 1 != 0 {
            match old {
                Some(a) => a.2 = new,
                None => self.analog.push((block, number, new)),
            }
            self.asked_analog.forget();
            return new;
        }
        let value = old.map_or(0, |a| a.2);
        if (block, number) == (0x63, 0) {
            // The clock of the radio is steady with this answer.
            return 0x5B;
        }
        self.asked_analog.answer(u32::from(block) << 8 | u32::from(number), value.into()) as u8
    }

    // What is burnt in.

    /// Each of several chips has an address of its own, with three more after it for its other radios.
    pub fn be_one_of(&mut self, number: u32) {
        self.number = number;
        self.set(base::FUSES + 0x44, 0xCAFE_0001 + number * 4);
    }

    pub(super) fn burn_fuses(&mut self) {
        // An address of its own that nobody has: the second bit says that nobody gave it out.
        self.be_one_of(self.number);
        match self.model() {
            Model::C6 => {}
            Model::C3 => return self.burn_c3(),
            Model::S3 => return self.burn_s3(),
            Model::S2 => return self.burn_s2(),
            Model::H2 => return self.burn_h2(),
            Model::First => return self.burn_first(),
        }
        self.set(base::FUSES + 0x48, 0xFFFE_0242);
        // Revision 0.2 of the chip, 4 MB of flash not inside.
        self.set(base::FUSES + 0x50, 2 << 18 | 3 << 27);
        self.set(base::FUSES + 0x38, 0x0008_0000);
        // What the factory measured: for the voltage that all others are made of, and the converter.
        self.burn(137, 0x50);
        for k in 0..4 {
            self.burn(145 + k * 10, 600);
        }
        for k in 0..4 {
            self.burn(k * 32, 0x5A17_0000 | k);
        }
    }

    /// Puts a value into the second block, from a bit on.
    pub(super) fn burn(&mut self, bit: u32, value: u32) {
        let at = base::FUSES + 0x5C + bit / 32 * 4;
        let both = u64::from(value) << (bit % 32);
        self.set(at, self.get(at) | both as u32);
        if both >> 32 != 0 {
            self.set(at + 4, self.get(at + 4) | (both >> 32) as u32);
        }
    }

    // What stays on.

    fn low_time(&self, now: u64) -> u64 {
        let now = now + self.rest.slept;
        (self.low_begun.0 + ((now - self.low_begun.1) as f64 * self.slow() / HZ as f64) as u64)
            & LONG
    }

    pub(super) fn look_at_low_timer(&mut self, now: u64) {
        let word = |k: u32| u64::from(self.get(base::LOW_TIMER + k));
        let target = (word(4) & 0xFFFF) << 32 | word(0);
        let is_on = word(4) >> 31 != 0;
        let left = target.saturating_sub(self.low_time(now));
        let at = if is_on { now + ticks_of(left as f64, self.slow()).max(1) } else { u64::MAX };
        self.set_due(due::LOW_TIMER, at);
    }

    pub(super) fn low_timer_rings(&mut self, now: u64) {
        let _ = now;
        let at = base::LOW_TIMER + 4;
        self.set(at, self.get(at) & !(1 << 31));
        self.low_rang |= 1 << 31;
        self.tell_low_timer();
    }

    fn tell_low_timer(&mut self) {
        let is_on = self.low_rang & self.get(base::LOW_TIMER + 0x30) != 0;
        self.raise(source::LOW_TIMER, is_on);
    }

    pub(super) fn read_low(&mut self, at: u32, now: u64) -> u32 {
        let block = at & !0x3FF;
        let k = at & 0x3FF;
        match block {
            base::LOW_TIMER => match k {
                0x28 => self.low_rang,
                0x2C => self.low_rang & self.get(base::LOW_TIMER + 0x30),
                _ => self.get(at),
            },
            base::LOW_GUARD => self.read_low_guard(k),
            base::POWER => self.read_power(k),
            base::LOW_CLOCKS if k == 0x10 => self.why | 1 << 5,
            // Nobody burns anything in, so it is idle.
            base::FUSES if k == 0x1D0 => self.get(at) & !15 | 1,
            base::LOW_ANALOG if k == 0 => self.get(at) & !(1 << 25),
            // Chance only has to look like that. The ESP32-H2 has it at a second place since version 1.2.
            base::LOW_PARTS if k == 0x08 || k == 0x0C && self.model() == Model::H2 => {
                self.any_number(now)
            }
            base::LOW_PINS if k == 0x24 => self.levels() as u32 & 0xFF,
            _ => self.get(at),
        }
    }

    pub(super) fn any_number(&mut self, now: u64) -> u32 {
        self.chance = self.chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(now | 1);
        (self.chance >> 32) as u32
    }

    pub(super) fn write_low(&mut self, at: u32, value: u32, now: u64) {
        let block = at & !0x3FF;
        let k = at & 0x3FF;
        match (block, k) {
            (base::LOW_TIMER, 0x10) if value >> 28 & 1 != 0 => {
                // The last value moves on to the second place.
                let time = self.low_time(now);
                for k in [0x14, 0x18] {
                    self.set(block + k + 8, self.get(block + k));
                }
                self.set(block + 0x14, time as u32);
                self.set(block + 0x18, (time >> 32) as u32);
            }
            (base::LOW_TIMER, 0x34) => {
                self.low_rang &= !value;
                self.tell_low_timer();
            }
            (base::LOW_TIMER, _) => {
                self.set(at, value);
                if k < 8 {
                    if self.model() == Model::First {
                        // Its programs never take back that it rang, as only what happens in sleep wakes it.
                        self.low_rang &= !(1 << 31);
                    }
                    self.look_at_low_timer(now);
                }
                self.tell_low_timer();
            }
            (base::LOW_GUARD, _) => self.write_low_guard(k, value, now),
            (base::POWER, _) => self.write_power(k, value),
            (base::ALWAYS, 0x40) => {
                // The pins that woke it are forgotten with the bit for that.
                let woke = if value >> 14 & 1 != 0 { 0 } else { self.get(at) & 0xFF };
                self.set(at, value & !0x40FF | woke);
            }
            (base::LOW_CLOCKS, 0x00) => {
                self.low_begun = (self.low_time(now), now + self.rest.slept);
                self.set(at, value);
                self.look_at_low_timer(now);
            }
            (base::ALWAYS, 0x34) if value >> 31 != 0 => self.wants_reset = Some(reset::PROGRAM),
            (base::ALWAYS, 0x38) if value >> 28 & 1 != 0 => {
                self.wants_reset = Some(reset::PROCESSOR);
            }
            (base::LOW_ANALOG, 0x00) => {
                let found = self.ask_analog(value);
                self.set(at, value);
                let data = self.get(block + 8);
                self.set(block + 8, data & !0xFF | u32::from(found));
            }
            (base::LOW_PINS, _) => self.write_low_pins(k, value, now),
            (base::FUSES, 0x1D4) => {}
            (base::FUSES, 0x1D8 | 0x1DC) => {}
            _ => self.set(at, value),
        }
        if self.wants_reset.is_some() {
            self.is_urgent = true;
        }
    }
}
