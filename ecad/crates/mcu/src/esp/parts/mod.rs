//! What is around the processor in an ESP32-C6. The others of its family are led to the same parts
//! (`front`). Registers that nothing special happens at only keep what
//! is written, from the values on that they have after a reset.

pub mod air;
pub mod beat;
mod blue;
mod bridge;
mod bus;
mod c3;
mod h2;
mod carrier;
mod ciphers;
mod clocks;
mod counts;
pub mod first;
mod first_ciphers;
mod older;
mod flash;
pub mod front;
mod guard;
mod hunger;
mod light;
mod lines;
mod missing;
mod otg;
mod pins;
mod pulses;
mod radio;
pub mod s2;
pub mod s3;
mod serial;
pub mod sleep;
mod sound;
mod ticks;
mod usb;
mod volts;
mod wires;

use super::memory::Memory;
use super::model::{Model, Processors, Speeds};
use super::space::Space;
use crate::{Pin, Stop};
use bridge::Bridge;
use bus::Bus;
use carrier::Carrier;
use ciphers::Ciphers;
use counts::Counts;
use flash::Flash;
use front::{Front, OWN};
use guard::Guard;
use light::Light;
use lines::Lines;
use pins::Pins;
use pulses::Pulses;
use serial::Serial;
use sound::Sound;
use std::collections::VecDeque;
use std::sync::Arc;
use ticks::{General, Ticks};
use otg::OTG;
use usb::Usb;
use volts::Volts;
use wires::Wires;

/// Ticks in a second. Each clock of the chip that comes from its quartz is a whole part of it.
pub const HZ: u64 = 960_000_000;
/// The clocks that the ESP32-C6 and C3 make without a quartz.
pub const FAST: f64 = 17.5e6;
pub const SLOW: f64 = 136e3;

/// The lines of an Xtensa processor that come from the parts. The others are its own.
const OUTSIDE: u32 = !(1 << 6 | 1 << 7 | 1 << 11 | 1 << 15 | 1 << 16 | 1 << 29);

/// Where the registers begin and end.
const FROM: u32 = 0x6000_0000;
const TO: u32 = 0x600D_0000;

/// The first address of each part.
mod base {
    pub const UART: u32 = 0x6000_0000;
    pub const FLASH_TABLE: u32 = 0x6000_2000;
    pub const FLASH: u32 = 0x6000_3000;
    pub const WIRES: u32 = 0x6000_4000;
    /// The ESP32-C6 has nothing in these, others a second or third one.
    pub const MORE_WIRES: u32 = 0x6002_0000;
    pub const MORE_SERIAL: u32 = 0x6002_1000;
    pub const MORE_BUS: u32 = 0x6002_2000;
    pub const MORE_SOUND: u32 = 0x6002_3000;
    pub const MORE_BRIDGE: u32 = 0x6002_4000;
    pub const PULSES: u32 = 0x6000_6000;
    pub const LIGHT: u32 = 0x6000_7000;
    pub const TIMERS: u32 = 0x6000_8000;
    pub const TICKS: u32 = 0x6000_A000;
    pub const SOUND: u32 = 0x6000_C000;
    pub const VOLTS: u32 = 0x6000_E000;
    pub const BEAT: u32 = 0x600A_D000;
    pub const USB: u32 = 0x6000_F000;
    pub const COUNTS: u32 = 0x6001_2000;
    pub const BRIDGE: u32 = 0x6001_4000;
    pub const CARRIER: u32 = 0x6008_0000;
    pub const BUS: u32 = 0x6008_1000;
    pub const CIPHER: u32 = 0x6008_8000;
    pub const DIGEST: u32 = 0x6008_9000;
    pub const LONG: u32 = 0x6008_A000;
    pub const CURVE: u32 = 0x6008_B000;
    pub const MATRIX: u32 = 0x6001_0000;
    pub const MUX: u32 = 0x6009_0000;
    pub const PINS: u32 = 0x6009_1000;
    pub const CLOCKS: u32 = 0x6009_6000;
    pub const ANALOG: u32 = 0x600A_F800;
    pub const POWER: u32 = 0x600B_0000;
    pub const LOW_CLOCKS: u32 = 0x600B_0400;
    pub const FUSES: u32 = 0x600B_0800;
    pub const LOW_TIMER: u32 = 0x600B_0C00;
    pub const ALWAYS: u32 = 0x600B_1000;
    pub const LOW_GUARD: u32 = 0x600B_1C00;
    pub const LOW_PINS: u32 = 0x600B_2000;
    pub const LOW_ANALOG: u32 = 0x600B_2400;
    pub const LOW_PARTS: u32 = 0x600B_2800;
    pub const PRIORITY: u32 = 0x600C_5000;
    pub const CACHE: u32 = 0x600C_8000;
}

/// The numbers of the sources of interrupts.
mod source {
    pub const AIR: u8 = 0;
    pub const BEAT: u8 = 2;
    pub const BLUE: u8 = 4;
    pub const POWER: u8 = 13;
    pub const LOW_TIMER: u8 = 15;
    pub const LOW_GUARD: u8 = 18;
    pub const PROCESSOR: u8 = 22;
    pub const PINS: u8 = 30;
    pub const PINS_URGENT: u8 = 31;
    pub const UART: u8 = 43;
    pub const LIGHT: u8 = 45;
    pub const USB: u8 = 48;
    pub const PULSES: u8 = 49;
    pub const WIRES: u8 = 50;
    pub const TIMERS: u8 = 51;
    pub const TICKS: u8 = 57;
    pub const VOLTS: u8 = 60;
    pub const BRIDGE: u8 = 61;
    pub const COUNTS: u8 = 62;
    pub const CARRIER_IN: u8 = 66;
    pub const CARRIER_OUT: u8 = 69;
    pub const CARRIER_INS: [u8; 5] = [66, 67, 68, 78, 79];
    pub const CARRIER_OUTS: [u8; 5] = [69, 70, 71, 80, 81];
    pub const BUS: u8 = 72;
    pub const CIPHER: u8 = 73;
    pub const DIGEST: u8 = 74;
    pub const LONG: u8 = 75;
    pub const CURVE: u8 = 76;
    /// Not at the ESP32-C6.
    pub const MORE_WIRES: u8 = 77;
    pub const MORE_SERIAL: u8 = 82;
    pub const MORE_BUS: u8 = 83;
    pub const MORE_BRIDGE: u8 = 85;
    pub const OTG: u8 = 86;
    pub const LONG_TIMERS: u8 = 88;
}

/// Things that happen by themselves at a moment.
mod due {
    pub const TICKS: usize = 0;
    pub const TIMERS: usize = 3;
    pub const GUARDS: usize = 5;
    pub const LOW_GUARD: usize = 7;
    pub const LOW_TIMER: usize = 8;
    pub const SERIAL: usize = 9;
    pub const USB: usize = 11;
    pub const LIGHT: usize = 12;
    pub const PULSES: usize = 13;
    pub const WIRES: usize = 14;
    pub const BUS: usize = 15;
    pub const VOLTS: usize = 16;
    pub const BRIDGE: usize = 17;
    pub const AIR: usize = 18;
    pub const BEAT: usize = 19;
    pub const SOUND: usize = 20;
    pub const MORE_WIRES: usize = 21;
    pub const MORE_TIMERS: usize = 22;
    pub const MORE_SERIAL: usize = 24;
    pub const MORE_BUS: usize = 25;
    pub const MORE_SOUND: usize = 26;
    pub const MORE_BRIDGE: usize = 27;
    pub const OTG: usize = 28;
    pub const LONG_TIMERS: usize = 29;
    pub const BLUE: usize = 31;
    pub const COUNT: usize = 32;
}

/// Why it begins again, as the program can read it.
pub mod reset {
    pub const POWER: u32 = 0x01;
    pub const PROGRAM: u32 = 0x03;
    pub const GUARD0: u32 = 0x07;
    pub const GUARD1: u32 = 0x08;
    pub const LOW_GUARD: u32 = 0x09;
    pub const DEEP_SLEEP: u32 = 0x05;
    pub const PROCESSOR_GUARD0: u32 = 0x0B;
    pub const PROCESSOR: u32 = 0x0C;
    pub const PROCESSOR_LOW_GUARD: u32 = 0x0D;
    pub const LOW_GUARD_ALL: u32 = 0x10;
    pub const PROCESSOR_GUARD1: u32 = 0x11;
}

#[derive(Clone, Debug)]
pub struct Parts {
    /// What the registers hold, and what they hold after a reset.
    raw: Memory,
    resets: Arc<[(u32, u32)]>,
    /// How the registers of another chip lead to these.
    front: Option<&'static Front>,
    due: [u64; due::COUNT],
    /// The first of those moments.
    pub next: u64,
    /// The last moment at which a processor came by. One of two may be a little behind the other, and the parts don't
    /// go back for it.
    pub latest: u64,
    /// What the first processor does with the second.
    second: s3::Second,
    /// It has two processors of the older kind, whose lines for interrupts lead there directly.
    has_lines: bool,
    lines: Lines,
    pins: Pins,
    ticks: Ticks,
    timers: [General; 6],
    guards: [Guard; 2],
    low_guard: Guard,
    serials: [Serial; 3],
    usb: Usb,
    /// The port with which it can be any device.
    otg: Option<crate::otg::Usb>,
    pub flash: Flash,
    carrier: Carrier,
    ciphers: Ciphers,
    digests: first_ciphers::Digests,
    light: Light,
    pulses: Pulses,
    wires: [Wires; 2],
    buses: [Bus; 2],
    volts: Volts,
    counts: Counts,
    bridges: [Bridge; 2],
    sounds: [Sound; 2],
    /// Which of two has bytes or tones for somebody outside.
    message_of: usize,
    tones_of: usize,
    air: air::Air,
    pub blue: blue::Blue,
    beats: [beat::Clock; 4],
    /// Degrees of the chip.
    pub warmth: f64,
    /// Registers of the parts that aren't digital, by block and number.
    analog: Vec<(u8, u8, u8)>,
    /// Ticks of a cycle of the processor.
    pub step: u32,
    /// Something is different now, so the processor has to look up.
    pub is_urgent: bool,
    pub stop: Option<Stop>,
    pub changed: u64,
    pub wants_reset: Option<u32>,
    pub rest: sleep::Rest,
    pub hunger: hunger::Hunger,
    /// What the program says, in the order in which it says it.
    pub said: Vec<u8>,
    /// Lines that it said over one way and may say again over the other.
    twice: VecDeque<u64>,
    line: Vec<u8>,
    /// When a measurement of a slow clock ends, and what it finds.
    measured: [(u64, u32); 2],
    /// What the clock that runs on in sleep had, and when.
    low_begun: (u64, u64),
    low_rang: u32,
    /// Why it began the last time.
    why: u32,
    chance: u64,
    asked: radio::Asked,
    asked_analog: radio::Asked,
    /// What it has turned on that isn't simulated, bit by bit.
    missing: u32,
    /// What is burnt into the first ESP32 about its case and its processors.
    case: u32,
    /// Which one of several chips it is.
    number: u32,
    /// When the first ESP32 has read what is burnt in.
    fuses_ready: u64,
    is_strapped: bool,
}

impl Parts {
    pub fn new(resets: Arc<[(u32, u32)]>, front: Option<&'static Front>) -> Parts {
        let own = if front.is_some() { OWN + 0x1000 } else { 0 };
        let mut raw = Memory::new((TO - FROM + own) as usize, 0);
        for (at, value) in resets.iter() {
            raw.set_word((at - FROM) as usize, *value);
        }
        let mut parts = Parts {
            raw,
            resets,
            front,
            due: [u64::MAX; due::COUNT],
            next: u64::MAX,
            latest: 0,
            second: Default::default(),
            has_lines: false,
            lines: Lines::default(),
            pins: Pins::default(),
            ticks: Ticks::default(),
            timers: Default::default(),
            guards: Default::default(),
            low_guard: Guard::default(),
            serials: Default::default(),
            usb: Usb::default(),
            otg: front.is_some_and(|f| f.model.is_like_s3()).then(otg::port),
            flash: Flash::default(),
            carrier: Carrier::default(),
            ciphers: Ciphers::default(),
            digests: Default::default(),
            light: Light::default(),
            pulses: Pulses::default(),
            wires: Default::default(),
            buses: Default::default(),
            volts: Volts::default(),
            counts: Counts::default(),
            bridges: Default::default(),
            sounds: Default::default(),
            message_of: 0,
            tones_of: 0,
            air: Default::default(),
            blue: Default::default(),
            beats: Default::default(),
            warmth: 25.0,
            analog: Vec::new(),
            step: 1,
            is_urgent: false,
            stop: None,
            changed: 0,
            wants_reset: None,
            rest: Default::default(),
            hunger: Default::default(),
            said: Vec::new(),
            twice: VecDeque::new(),
            line: Vec::new(),
            measured: [(0, 0); 2],
            low_begun: (0, 0),
            low_rang: 0,
            why: reset::POWER,
            chance: 0x1234_5678_9ABC_DEF1,
            asked: Default::default(),
            asked_analog: Default::default(),
            missing: 0,
            case: 0,
            number: 0,
            fuses_ready: 0,
            is_strapped: false,
        };
        parts.has_lines = parts.model().processors() != Processors::Risc;
        parts.lines.has_first = parts.has_lines;
        parts.step = parts.quartz() as u32;
        parts.burn_fuses();
        parts
    }

    pub fn speeds(&self) -> &'static Speeds {
        self.model().speeds()
    }

    /// Ticks of a cycle of the quartz.
    fn quartz(&self) -> u64 {
        (HZ as f64 / self.speeds().quartz) as u64
    }

    /// Ticks of a cycle of a clock that a part takes, if it isn't the usual one.
    fn odd_step(&self, from: u32) -> u64 {
        if from == 2 { (HZ as f64 / self.speeds().own) as u64 } else { self.quartz() }
    }

    pub fn memory(&mut self) -> &mut Memory {
        &mut self.raw
    }

    /// Takes all but the registers from a copy that has none.
    pub fn go_back(&mut self, light: &Parts) {
        let raw = std::mem::replace(&mut self.raw, Memory::new(0, 0));
        self.clone_from(light);
        self.raw = raw;
    }

    /// A copy without the registers, which go back by themselves.
    pub fn light(&mut self) -> Parts {
        let raw = std::mem::replace(&mut self.raw, Memory::new(0, 0));
        let copy = self.clone();
        self.raw = raw;
        copy
    }

    #[inline]
    fn get(&self, at: u32) -> u32 {
        self.raw.word((at - FROM) as usize)
    }

    #[inline]
    fn set(&mut self, at: u32, value: u32) {
        self.raw.set_word((at - FROM) as usize, value);
    }

    /// Some bits of a register.
    fn bits(&self, at: u32, from: u32, count: u32) -> u32 {
        self.get(at) >> from & ((1 << count) - 1)
    }

    fn has(&self, at: u32, bit: u32) -> bool {
        self.get(at) >> bit & 1 != 0
    }

    fn set_due(&mut self, what: usize, at: u64) {
        if self.due[what] != at {
            self.due[what] = at;
            let next = self.due.iter().copied().min().unwrap_or(u64::MAX);
            self.is_urgent |= next < self.next;
            self.next = next;
        }
    }

    /// Does what is due at a moment.
    pub fn look(&mut self, now: u64, space: &mut Space) {
        for k in 0..due::COUNT {
            if self.due[k] > now {
                continue;
            }
            self.due[k] = u64::MAX;
            match k {
                due::TICKS..due::TIMERS => self.tick(k - due::TICKS, now),
                due::TIMERS..due::GUARDS => self.timer_rings(k - due::TIMERS, now),
                due::MORE_TIMERS..due::MORE_SERIAL => self.timer_rings(k - due::MORE_TIMERS + 2, now),
                due::LONG_TIMERS..due::BLUE => self.timer_rings(k - due::LONG_TIMERS + 4, now),
                due::MORE_SERIAL => self.serial_moves(2, now),
                due::GUARDS..due::LOW_GUARD => self.guard_bites(k - due::GUARDS, now),
                due::LOW_GUARD => self.low_guard_bites(now),
                due::LOW_TIMER => self.low_timer_rings(now),
                due::SERIAL..due::USB => self.serial_moves(k - due::SERIAL, now),
                due::USB => self.usb_moves(now),
                due::LIGHT => self.light_moves(now),
                due::PULSES => self.pulses_move(now),
                due::WIRES => self.wires_move(0, now),
                due::MORE_WIRES => self.wires_move(1, now),
                due::BUS => self.bus_moves(0, now, space),
                due::MORE_BUS => self.bus_moves(1, now, space),
                due::VOLTS => self.volts_move(now),
                due::AIR => self.air_moves(now, space),
                due::BLUE => self.blue_moves(now, space),
                due::BEAT => self.beat(now),
                due::SOUND => self.sound_moves(0, now, space),
                due::MORE_SOUND => self.sound_moves(1, now, space),
                due::BRIDGE => self.bridge_moves(0, now),
                due::MORE_BRIDGE => self.bridge_moves(1, now),
                _ => self.otg_moves(now),
            }
        }
        self.next = self.due.iter().copied().min().unwrap_or(u64::MAX);
    }

    /// None if nothing is at this address.
    pub fn load(&mut self, at: u32, size: u32, now: u64, space: &mut Space) -> Option<u32> {
        self.latest = self.latest.max(now);
        let word = if self.otg.is_some() && OTG.contains(&at) {
            self.read_otg(at - OTG.start & !3, self.latest)
        } else {
            let at = self.place(at);
            self.read(at & !3, self.latest, space)?
        } >> (at & 3) * 8;
        Some(match size {
            1 => word & 0xFF,
            2 => word & 0xFFFF,
            _ => word,
        })
    }

    /// Where the registers of an address stand here.
    #[inline]
    fn place(&self, at: u32) -> u32 {
        match self.front {
            Some(f) if f.model == Model::S3 => s3::as_c3(at),
            Some(f) if f.model == Model::S2 => s2::as_own(at),
            Some(f) if f.model == Model::First => first::as_own(at),
            _ => at,
        }
    }

    pub fn store(
        &mut self,
        at: u32,
        size: u32,
        value: u32,
        now: u64,
        space: &mut Space,
    ) -> Option<()> {
        match self.model() {
            Model::S3 if self.has_lines => self.see_missing_s3(at, value),
            Model::S2 if self.has_lines => self.see_missing_s2(at, value),
            _ => {}
        }
        if self.otg.is_some() && OTG.contains(&at) {
            self.latest = self.latest.max(now);
            self.write_otg(at - OTG.start & !3, value, self.latest);
            return Some(());
        }
        let at = self.place(at);
        let whole = at & !3;
        let value = if size == 4 {
            value
        } else {
            let mask = ((1 << (size * 8)) - 1) << ((at & 3) * 8);
            let old = match self.front {
                Some(_) if (FROM..TO + 0x1000).contains(&whole) => self.own(whole),
                None if (FROM..TO).contains(&whole) => self.get(whole),
                _ => 0,
            };
            old & !mask | value << ((at & 3) * 8) & mask
        };
        self.latest = self.latest.max(now);
        self.write(whole, value, self.latest, space)
    }

    fn read(&mut self, at: u32, now: u64, space: &mut Space) -> Option<u32> {
        match self.front {
            Some(f) if f.model == Model::H2 && at >> 13 == 0x2000_0000 >> 13 => self.read_here(at, now, space),
            Some(_) if !(FROM..TO + 0x1000).contains(&at) => None,
            Some(front) => self.read_front(front, at, now, space),
            None => self.read_here(at, now, space),
        }
    }

    fn write(&mut self, at: u32, value: u32, now: u64, space: &mut Space) -> Option<()> {
        match self.front {
            Some(f) if f.model == Model::H2 && at >> 13 == 0x2000_0000 >> 13 => self.write_here(at, value, now, space),
            Some(_) if !(FROM..TO + 0x1000).contains(&at) => None,
            Some(front) => self.write_front(front, at, value, now, space),
            None => self.write_here(at, value, now, space),
        }
    }

    /// As the ESP32-C6 has its registers.
    fn read_here(&mut self, at: u32, now: u64, space: &mut Space) -> Option<u32> {
        if at & 0xFFFF_E000 == 0x2000_0000 {
            return Some(self.lines.read(at));
        }
        if !(FROM..TO).contains(&at) {
            return None;
        }
        let k = at & 0xFFF;
        Some(match at & 0xFFFF_F000 {
            t @ (base::UART | 0x6000_1000) => {
                self.read_serial(usize::from(t != base::UART), k, now)
            }
            base::MORE_SERIAL => self.read_serial(2, k, now),
            base::FLASH_TABLE => self.read_table(k, space),
            base::FLASH => self.read_flash(k, now),
            t @ (base::TIMERS | 0x6000_9000) => {
                self.read_timer(usize::from(t != base::TIMERS), k, now)
            }
            base::TICKS => self.read_ticks(k, now),
            base::USB => self.read_usb(k, now),
            t @ (base::WIRES | base::MORE_WIRES) => self.read_wires(usize::from(t != base::WIRES), k),
            base::PULSES => self.read_pulses(k),
            base::LIGHT => self.read_light(k, now),
            base::VOLTS => self.read_volts(k),
            base::COUNTS => self.read_counts(k),
            t @ (base::BRIDGE | base::MORE_BRIDGE) => {
                self.read_bridge(usize::from(t != base::BRIDGE), k, now)
            },
            t @ (base::BUS | base::MORE_BUS) => self.read_bus(usize::from(t != base::BUS), k),
            t @ (base::SOUND | base::MORE_SOUND) => self.read_sound(usize::from(t != base::SOUND), k),
            base::CARRIER => self.read_carrier(k),
            // It is ready at once.
            base::LONG if k == 0x818 || k == 0x808 => 1,
            base::PINS => self.read_pins(k),
            0x600A_F000 if at >= base::ANALOG => self.read_analog(at - base::ANALOG),
            0x600B_0000..=0x600B_3000 => self.read_low(at, now),
            base::PRIORITY => match k {
                0x08 => self.lines.pending(),
                _ => self.get(at),
            },
            0x600A_D000 if at > 0x600A_D000 => self.read_beat(at),
            0x600A_1000 | 0x600A_8000 | 0x600A_9000 | 0x600A_E000 if self.is_blue(at) => self.read_blue(at, now),
            0x600A_0000..=0x600A_E000 => self.read_radio(at, now),
            base::CACHE => self.read_cache(k),
            _ => self.get(at),
        })
    }

    fn write_here(
        &mut self,
        at: u32,
        value: u32,
        now: u64,
        space: &mut Space,
    ) -> Option<()> {
        if at & 0xFFFF_E000 == 0x2000_0000 {
            self.lines.write(at, value);
            self.is_urgent = true;
            return Some(());
        }
        if !(FROM..TO).contains(&at) {
            return None;
        }
        self.see_missing(at, value);
        let k = at & 0xFFF;
        match at & 0xFFFF_F000 {
            t @ (base::UART | 0x6000_1000) => {
                self.write_serial(usize::from(t != base::UART), k, value, now);
            }
            base::MORE_SERIAL => self.write_serial(2, k, value, now),
            base::FLASH_TABLE => self.write_table(k, value, space),
            base::FLASH => self.write_flash(k, value, now, space),
            t @ (base::TIMERS | 0x6000_9000) => {
                self.write_timer(usize::from(t != base::TIMERS), k, value, now);
            }
            base::TICKS => self.write_ticks(k, value, now),
            base::USB => self.write_usb(k, value, now),
            base::MATRIX => {
                self.set(at, value);
                self.lines.set_way((k / 4) as usize, value as u8 & 31);
                self.is_urgent = true;
            }
            base::MUX => {
                self.set(at, value);
                self.see_pins(now);
            }
            t @ (base::WIRES | base::MORE_WIRES) => {
                self.write_wires(usize::from(t != base::WIRES), k, value, now);
            },
            base::PULSES => self.write_pulses(k, value, now),
            base::LIGHT => self.write_light(k, value, now),
            base::VOLTS => self.write_volts(k, value, now),
            base::COUNTS => self.write_counts(k, value),
            t @ (base::BRIDGE | base::MORE_BRIDGE) => {
                self.write_bridge(usize::from(t != base::BRIDGE), k, value, now);
            },
            t @ (base::BUS | base::MORE_BUS) => {
                self.write_bus(usize::from(t != base::BUS), k, value, now, space);
            },
            t @ (base::SOUND | base::MORE_SOUND) => {
                self.write_sound(usize::from(t != base::SOUND), k, value, now, space);
            },
            base::CARRIER => self.write_carrier(k, value, space),
            base::CIPHER => self.write_cipher(k, value, space),
            base::DIGEST => self.write_digest(k, value, space),
            base::LONG => self.write_long(k, value),
            base::CURVE => self.write_curve(k, value),
            base::PINS => self.write_pins(k, value, now),
            base::CLOCKS => self.write_clocks(k, value, now),
            0x600A_F000 if at >= base::ANALOG => self.write_analog(at, value),
            0x600B_0000..=0x600B_3000 => self.write_low(at, value, now),
            base::PRIORITY => {
                self.set(at, value);
                match k {
                    0x90..=0x9C => {
                        self.raise(source::PROCESSOR + ((k - 0x90) / 4) as u8, value & 1 != 0);
                    }
                    0x00..=0x8C | 0xA8 => {
                        self.lines
                            .write(0x2000_1000 | if k == 0xA8 { 8 } else { priority(k) }, value);
                    }
                    _ => {}
                }
                self.is_urgent = true;
            }
            0x600A_4000..=0x600A_5000 => self.write_air(at, value, now, space),
            0x600A_D000 => self.write_beat(at, value, now),
            0x600A_1000 | 0x600A_8000 | 0x600A_9000 | 0x600A_E000 if self.is_blue(at) => {
                self.write_blue(at, value, now, space)
            }
            0x600A_0000..=0x600A_E000 => {
                self.write_radio(at, value);
                if Parts::feeds(at) {
                    (self.hunger.is_new, self.is_urgent) = (true, true);
                }
            }
            _ => self.set(at, value),
        }
        Some(())
    }

    /// A source wants an interrupt, or doesn't any more.
    fn raise(&mut self, source: u8, is_on: bool) {
        if self.lines.raise(source, is_on) {
            self.is_urgent = true;
        }
    }

    /// The interrupt that is to be taken now, if there is one.
    pub fn line(&self) -> Option<u32> {
        self.lines.first()
    }

    /// The lines that are up for an Xtensa processor, for the first one of the chip or the second.
    pub fn outside(&self, which: usize) -> u32 {
        self.lines.up(which) & OUTSIDE
    }

    pub fn second(&mut self) -> &mut s3::Second {
        &mut self.second
    }

    pub fn lines(&self) -> u32 {
        self.lines.pending()
    }

    pub fn wakes(&self) -> bool {
        self.lines.pending() != 0 || self.lines.has_first && self.outside(0) | self.outside(1) != 0
    }

    pub fn pin(&self, pin: usize) -> Pin {
        self.pins.does(pin)
    }

    pub fn watch(&mut self, pins: u128, now: u64) {
        self.pins.watched = pins as u64;
        self.see_levels(now);
    }

    /// Takes a line of the other port, if this one didn't have it.
    fn says(&mut self, line: &[u8]) {
        match self.twice.iter().position(|t| *t == number_of(line)) {
            Some(k) => drop(self.twice.drain(..=k)),
            None => self.said.extend(line),
        }
    }
}

/// A number for a line, so that many of them are light to remember.
fn number_of(line: &[u8]) -> u64 {
    line.iter()
        .fold(0xCBF2_9CE4_8422_2325, |sum, b| (sum ^ u64::from(*b)).wrapping_mul(0x100_0000_01B3))
}

/// Where the controller has what the other place of the same registers calls by another number.
fn priority(k: u32) -> u32 {
    match k {
        0x08 => 0x0C,
        0x0C..=0x88 => k + 4,
        0x8C => 0x90,
        _ => k,
    }
}

/// Ticks for something that takes so many cycles of a clock.
fn ticks_of(cycles: f64, hz: f64) -> u64 {
    (cycles * HZ as f64 / hz).ceil() as u64
}

impl Parts {
    /// Begins again. What stays on in sleep keeps its values unless the power was gone.
    pub fn reset(&mut self, why: u32, now: u64) {
        self.why = why;
        self.rest.sleep = Default::default();
        let is_all = !matches!(
            why,
            reset::PROCESSOR
                | reset::PROCESSOR_GUARD0
                | reset::PROCESSOR_GUARD1
                | reset::PROCESSOR_LOW_GUARD
        );
        if !is_all {
            return self.see_step();
        }
        let had_power = why != reset::POWER;
        // Out of deep sleep it goes by what these pins said when it got its power.
        let strap = (why == reset::DEEP_SLEEP && self.is_strapped).then(|| self.get(base::PINS + 0x38));
        let model = self.model();
        let stays = |at: u32| {
            had_power && model.is_like_c3() && c3::stays(at)
                || had_power && model.is_like_s3() && s3::stays(at)
                || had_power && model == Model::First && first::stays(at)
                || had_power && model == Model::H2 && h2::stays(at)
                || had_power
                    && (base::POWER..base::POWER + 0x4000).contains(&at)
                && at & !0x3FF != base::LOW_GUARD
        };
        let end = FROM + self.raw.len() as u32;
        for at in (FROM..end).step_by(4).filter(|at| !stays(*at)) {
            if self.get(at) != 0 {
                self.set(at, 0);
            }
        }
        let resets = self.resets.clone();
        for (at, value) in resets.iter().filter(|r| !stays(r.0)) {
            self.set(*at, *value);
        }
        // In the first ESP32 what is burnt in lies among what goes off in sleep.
        if !had_power || model == Model::First {
            self.burn_fuses();
        }
        if !had_power {
            self.analog.clear();
            self.low_begun = (0, now + self.rest.slept);
            self.low_rang = 0;
        }
        self.due = [u64::MAX; due::COUNT];
        self.next = u64::MAX;
        self.lines = Lines::default();
        self.lines.has_first = self.has_lines;
        self.second = Default::default();
        self.timers = Default::default();
        self.guards = Default::default();
        self.low_guard = Guard::default();
        self.flash = Flash::default();
        self.carrier = Carrier::default();
        self.ciphers = Ciphers::default();
        self.light = Light::default();
        self.pulses = Pulses::default();
        self.volts = Volts::default();
        self.counts = Counts::default();
        self.bridges = Default::default();
        self.stop_sound(0);
        self.stop_sound(1);
        self.air = Default::default();
        self.blue.stop();
        self.beats = Default::default();
        self.measured = [(0, 0); 2];
        self.start_pins(now);
        self.is_strapped = strap.is_some();
        if let Some(strap) = strap {
            self.set(base::PINS + 0x38, strap);
        }
        self.start_serials(now);
        self.start_wires(0, now);
        if matches!(self.model(), Model::H2 | Model::S3 | Model::S2 | Model::First) {
            self.start_wires(1, now);
        }
        self.start_bus(0, now);
        self.start_bus(1, now);
        self.start_usb();
        self.renew_otg();
        self.start_ticks(now);
        self.feed(0, now);
        self.feed_low(now);
        self.look_at_low_timer(now);
        self.step = self.quartz() as u32;
        if self.model() == Model::S2 {
            self.start_s2(now);
        }
        if self.model().is_like_c3() {
            self.c3_clocks(now);
        }
        if self.model() == Model::First {
            self.first_clocks(now);
        }
    }

    /// The pins that say at the start where the program comes from: 8 and 9, the second one high for the
    /// flash, and in the ESP32-S3 pin 0. They are looked at when the program first asks, so that weak resistors have pulled by then.
    fn start_strap(&mut self) {
        let levels = self.levels();
        let is_seen = |p: u32| self.pins.watched >> p & 1 != 0;
        let is_high = |p: u32| !is_seen(p) || levels >> p & 1 != 0;
        self.is_strapped = true;
        let strap = if self.model() == Model::First {
            self.first_strap()
        } else if self.model().is_like_s3() {
            // Pin 0 is held high, 45 and 46 low.
            let is_up = |p: u32| is_seen(p) && is_high(p);
            u32::from(is_up(46)) << 2 | u32::from(is_high(0)) << 3 | u32::from(is_up(45)) << 4
        } else {
            // The ESP32-C3 shows its pin 2, too.
            let two = self.model().is_like_c3() && is_high(2);
            u32::from(two) << 1 | u32::from(is_high(8)) << 2 | u32::from(is_high(9)) << 3
        };
        self.set(base::PINS + 0x38, strap);
    }

    pub fn is_for_download(&self) -> bool {
        let bit = if self.model() == Model::First { 4 } else { 3 };
        self.is_strapped && !self.has(base::PINS + 0x38, bit)
    }

    pub fn take_said(&mut self) -> Vec<u8> {
        self.otg_says();
        self.usb_says();
        std::mem::take(&mut self.said)
    }

    /// Types to the port over which the program talks.
    pub fn hear(&mut self, bytes: &[u8], now: u64) {
        if self.usb.is_console && self.has_otg_port() {
            self.type_to_otg(bytes, now);
        } else if self.usb.is_console {
            self.type_to_usb(bytes, now);
        } else {
            self.type_to_serial(bytes, now);
        }
    }

    /// A byte of the first port, which is heard at once.
    fn says_byte(&mut self, byte: u8) {
        self.said.push(byte);
        self.line.push(byte);
        if byte == b'\n' {
            let line = number_of(&std::mem::take(&mut self.line));
            if self.twice.len() > 2000 {
                self.twice.pop_front();
            }
            self.twice.push_back(line);
        }
    }
}
