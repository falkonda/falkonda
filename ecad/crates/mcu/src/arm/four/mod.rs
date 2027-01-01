//! What is around the processor in an STM32F4: clocks, pins, and all that works by itself. Timers, serial ports, SPI
//! and I²C are those of the STM32F1, the rest is its own.

mod burner;
mod calendar;
mod clocks;
mod legs;
mod mover;
mod sampler;

use ecad_say::word;
use super::around::{Burn, Move, Waits, Why};
use super::model::{Kind, Stm32};
use super::stm32::bus::Bus;
use super::stm32::serial::Serial;
use super::stm32::timer::{self, Form, Timer};
use super::stm32::wire::Wire;
use crate::meter::{Need, Phase};
use crate::{Pin, Reference, Source, Stop};
use burner::Burner;
use calendar::Calendar;
use clocks::{Clocks, Set, bits};
use legs::{PINS, PORTS, Role, role};
use mover::{Ask, Mover, asks};
use sampler::Sampler;
use crate::otg::{Make, Usb};

/// Bits of the second fast way, and of the first way to the parts.
const RANDOM: u32 = 6;
const USB: u32 = 7;
const WINDOW: u32 = 11;
const POWER: u32 = 28;

#[derive(Clone, Copy, Default, Debug)]
struct Port {
    /// Two bits for each pin: in, out, given to a part, or analog.
    modes: u32,
    /// It only pulls low.
    opens: u32,
    speeds: u32,
    pulls: u32,
    out: u16,
    locks: u32,
    functions: [u32; 2],
}

/// The window watchdog.
#[derive(Clone, Copy, Debug)]
struct Window {
    config: u32,
    count: u32,
    is_on: bool,
    is_early: bool,
    /// When the count was written, in cycles.
    at: u64,
}

/// What is at an address.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    Timer(usize),
    Serial(usize),
    Bus(usize),
    Wire(usize),
    Samplers,
    Calendar,
    Window,
    Guard,
    Power,
    /// Which port each edge is from.
    Choices,
    Edges,
    Port(usize),
    Sum,
    Clocks,
    Flash,
    /// Memory that a battery keeps.
    Kept,
    Mover(usize),
    Random,
    Usb,
    /// It is there, but not simulated.
    Other,
}

/// Which of its forms the USB port of a chip has.
fn make_of_usb(kind: Kind) -> Make {
    match kind {
        Kind::F446 | Kind::F469 | Kind::F412 | Kind::F413 => Make::New,
        _ => Make::Old,
    }
}

/// What a kind of chip takes: in milliamperes always and for each megahertz, while it works, while it waits, and
/// for all of its parts. Then in microamperes in a deep sleep, with less of it awake, and switched off.
struct Takes {
    base: f64,
    works: f64,
    waits: f64,
    parts: f64,
    stops: f64,
    rests: f64,
    off: f64,
}

const fn takes(milli: [f64; 4], micro: [f64; 3]) -> Takes {
    let ([base, works, waits, parts], [stops, rests, off]) = (milli, micro);
    Takes { base, works, waits, parts, stops, rests, off }
}

/// In the order of [`Kind`], at 25 °C, with the program in the flash and its cache on.
const TAKES: [Takes; 11] = [
    // An F1 has its own.
    takes([0.0; 4], [0.0; 3]),
    takes([0.8, 0.128, 0.03, 0.10], [42.0, 10.0, 2.4]),
    takes([2.0, 0.226, 0.065, 0.28], [450.0, 280.0, 2.5]),
    takes([2.0, 0.226, 0.065, 0.28], [450.0, 280.0, 2.5]),
    takes([0.8, 0.089, 0.025, 0.07], [48.0, 10.0, 2.4]),
    takes([0.8, 0.1, 0.028, 0.10], [42.0, 9.0, 1.8]),
    takes([0.8, 0.112, 0.03, 0.12], [50.0, 18.0, 2.4]),
    takes([0.8, 0.112, 0.03, 0.14], [42.0, 15.0, 2.0]),
    takes([2.0, 0.233, 0.06, 0.30], [400.0, 110.0, 2.5]),
    takes([2.0, 0.167, 0.05, 0.22], [230.0, 50.0, 2.0]),
    takes([2.0, 0.265, 0.06, 0.32], [400.0, 110.0, 2.5]),
];

#[derive(Clone, Debug)]
pub(super) struct Parts {
    chip: Stm32,
    clocks: Clocks,
    /// What the processor runs at.
    pub hz: f64,
    /// A cycle and its moment in seconds, since when the clock is what it is now.
    begun: (u64, f64),
    pub is_other_clock: bool,
    ports: [Port; PORTS],
    /// The levels that others make, and those that it sees.
    around: [u16; PORTS],
    levels: [u16; PORTS],
    pins: [Pin; PINS],
    /// What a pin is given to, and those of them that a part drives.
    roles: [Role; PINS],
    driven: Vec<u8>,
    watched: u128,
    choices: [u32; 4],
    config: u32,
    /// Edges at pins: listened to, for events, rising, falling, and those that came.
    edges: [u32; 5],
    timers: [Timer; 14],
    serials: [Serial; 10],
    buses: [Bus; 6],
    wires: [Wire; 3],
    samplers: [Sampler; 3],
    samplers_control: u32,
    /// The converter that waits for a voltage.
    asking: usize,
    movers: [Mover; 2],
    /// Moves that each timer asked for.
    wanted: [u8; 14],
    burner: Burner,
    pub busy: u64,
    /// The watchdog: what is written, its cycles, and the moment it bites.
    guard: (u32, u32),
    guard_at: Option<f64>,
    is_open: bool,
    window: Window,
    calendar: Calendar,
    sum: u32,
    kept: Vec<u32>,
    power: u32,
    /// Why it woke, and whether a pin may do that.
    wakes: u32,
    random: (u32, u64),
    usb: Usb,
    /// Its clock stands still, and it is switched off apart from what a battery keeps.
    stands: bool,
    is_off: bool,
    pub changed: u64,
    pub stop: Option<Stop>,
    pub wants_reset: bool,
    pub event: bool,
    typed: Vec<u8>,
}

fn form(k: usize) -> Form {
    let channels = match k {
        5 | 6 => 0,
        8 | 11 => 2,
        9 | 10 | 12 | 13 => 1,
        _ => 4,
    };
    Form { is_big: matches!(k, 0 | 7), is_wide: matches!(k, 1 | 4), channels }
}

impl Parts {
    pub fn new(quartz: Option<f64>, chip: Stm32) -> Parts {
        let mut parts = Parts {
            chip,
            clocks: Clocks::new(chip.kind, quartz),
            hz: clocks::INNER,
            begun: (0, 0.0),
            is_other_clock: true,
            ports: [Port::default(); PORTS],
            around: [0; PORTS],
            levels: [0; PORTS],
            pins: [Pin::Free; PINS],
            roles: [Role::None; PINS],
            driven: Vec::new(),
            watched: 0,
            choices: [0; 4],
            config: 0,
            edges: [0; 5],
            timers: std::array::from_fn(|k| Timer::new(form(k))),
            serials: Default::default(),
            buses: Default::default(),
            wires: Default::default(),
            samplers: Default::default(),
            samplers_control: 0,
            asking: 0,
            movers: Default::default(),
            wanted: [0; 14],
            burner: Burner::new(chip.flash, matches!(chip.kind, Kind::F427 | Kind::F469)),
            busy: 0,
            guard: (0, 0xFFF),
            guard_at: None,
            is_open: false,
            window: Window { config: 0x7F, count: 0x7F, is_on: false, is_early: false, at: 0 },
            calendar: Calendar::new(),
            sum: !0,
            kept: Vec::new(),
            power: if chip.kind == Kind::F405 || chip.kind == Kind::F407 { 0x4000 } else { 0xC000 },
            wakes: 0,
            random: (0, 0x9E37_79B9_7F4A_7C15),
            // Its time is counted in nanoseconds, because the clock of the processor may change.
            usb: Usb::new(make_of_usb(chip.kind), 1000),
            stands: false,
            is_off: false,
            changed: 0,
            stop: None,
            wants_reset: false,
            event: false,
            typed: Vec::new(),
        };
        // The pins for a debugger are held by weak resistors.
        (parts.ports[0].modes, parts.ports[0].pulls) = (0xA800_0000, 0x6400_0000);
        (parts.ports[1].modes, parts.ports[1].pulls) = (0x0000_0280, 0x0000_0100);
        parts
    }

    pub fn reset(&mut self, now: u64, why: Why) {
        let is_awake = std::mem::take(&mut self.is_off) && why != Why::Power;
        let why = match why {
            Why::Power => 0x0E00_0000,
            _ if is_awake => 0,
            Why::Pin => 1 << 26,
            Why::Guard if self.window.is_on && self.guard_at.is_none() => 1 << 30 | 1 << 26,
            Why::Guard => 1 << 29 | 1 << 26,
            Why::Program => 1 << 28 | 1 << 26,
        };
        let mut new = Parts::new(self.clocks.quartz, self.chip);
        std::mem::swap(&mut new.clocks, &mut self.clocks);
        new.clocks.begin_again(why);
        (new.around, new.watched, new.levels, new.pins) = (self.around, self.watched, self.levels, self.pins);
        std::mem::swap(&mut new.calendar, &mut self.calendar);
        std::mem::swap(&mut new.kept, &mut self.kept);
        new.wakes = self.wakes | if is_awake { 2 } else { 0 };
        new.random = (0, self.random.1);
        for (new, old) in new.serials.iter_mut().zip(&mut self.serials) {
            new.said = std::mem::take(&mut old.said);
        }
        new.typed = std::mem::take(&mut self.typed);
        std::mem::swap(&mut new.usb, &mut self.usb);
        new.usb.renew();
        (new.begun, new.hz, new.changed) = (self.begun, self.hz, self.changed);
        *self = new;
        self.see_clocks(now);
        self.is_other_clock = true;
        self.route(now);
    }

    // Time.

    fn moment(&self, cycle: u64) -> f64 {
        self.begun.1 + cycle.saturating_sub(self.begun.0) as f64 / self.hz
    }

    /// The cycle at which a moment is over.
    fn cycle(&self, moment: f64) -> u64 {
        if moment == f64::INFINITY {
            return u64::MAX;
        }
        self.begun.0 + ((moment - self.begun.1).max(0.0) * self.hz).ceil() as u64
    }

    /// A little later than a cycle, so that what is due at it is due.
    fn late(&self, now: u64) -> f64 {
        self.moment(now) + 1e-10
    }

    fn nanoseconds(&self, now: u64) -> u64 {
        (self.late(now) * 1e9) as u64
    }

    fn next_usb(&self) -> u64 {
        match self.usb.next() {
            u64::MAX => u64::MAX,
            at => self.cycle(at as f64 * 1e-9),
        }
    }

    /// Whether there is a computer at the other end of its USB port.
    pub fn plug(&mut self, is_there: bool, now: u64) {
        self.usb.has_computer = is_there;
        self.see_usb(now);
    }

    /// What the computer at the USB port may see has changed.
    fn see_usb(&mut self, now: u64) {
        if self.usb.is_used() {
            self.usb.level = self.levels[0] >> 9 & 1 != 0;
            let moment = self.late(now);
            self.usb.stir(self.clocks.usb(moment) > 0.0, self.nanoseconds(now));
        }
    }

    pub fn set_moment(&mut self, begun: (u64, f64)) {
        self.begun = begun;
    }

    /// Whether its clock stands still, so that only its own slow ones go on.
    pub fn stands(&self) -> bool {
        self.stands
    }

    /// The moment at which one of those wakes it or does something.
    pub fn next_moment(&self) -> f64 {
        self.guard_at.unwrap_or(f64::INFINITY).min(self.calendar.next())
    }

    /// The processor goes to a deep sleep, or comes back from it.
    pub fn sleep_deep(&mut self, is_deep: bool, now: u64) {
        self.stands = is_deep;
        if !is_deep {
            self.clocks.wake();
            self.see_clocks(now);
            return;
        }
        self.timers.iter_mut().for_each(|t| {
            t.catch_up(now);
        });
        if self.power & 2 != 0 {
            // On standby its pins let go of everything.
            self.is_off = true;
            self.edges = [0; 5];
            self.ports = [Port { modes: !0, ..Port::default() }; PORTS];
            self.clocks.on = Set::default();
            self.route(now);
        }
    }

    // Clocks.

    fn see_clocks(&mut self, now: u64) {
        let moment = self.late(now);
        let hz = self.clocks.hz(moment);
        if hz != self.hz {
            self.begun = (now, self.moment(now));
            self.hz = hz;
            self.is_other_clock = true;
        }
        let [one, two, timers_one, timers_two] = self.clocks.slow();
        for (k, t) in self.timers.iter_mut().enumerate() {
            let new = if matches!(k, 1..=6 | 11..=13) { timers_one } else { timers_two };
            if t.slow != new {
                t.catch_up(now);
                t.slow = new;
            }
        }
        for (k, s) in self.serials.iter_mut().enumerate() {
            s.slow = if matches!(k, 0 | 5 | 8 | 9) { two } else { one };
        }
        for (k, s) in self.buses.iter_mut().enumerate() {
            s.slow = if matches!(k, 1 | 2) { one } else { two };
        }
        self.wires.iter_mut().for_each(|w| w.slow = one);
        let slow = two * u64::from((self.samplers_control >> 16 & 3) * 2 + 2);
        self.samplers.iter_mut().for_each(|s| s.slow = slow);
        self.calendar.feed(self.clocks.calendar(), self.moment(now));
        self.see_usb(now);
    }

    /// Puts parts back to how they begin.
    fn renew(&mut self, which: Set, now: u64) {
        bits(which.timers.into()).for_each(|k| self.timers[k] = Timer::new(form(k)));
        bits(which.serials.into()).for_each(|k| self.serials[k].renew());
        bits(which.buses.into()).for_each(|k| {
            let input = self.buses[k].input;
            self.buses[k] = Bus::default();
            self.buses[k].input = input;
        });
        bits(which.wires.into()).for_each(|k| {
            let around = self.wires[k].around;
            self.wires[k] = Wire::default();
            self.wires[k].around = around;
        });
        if which.samplers != 0 {
            (self.samplers, self.samplers_control) = (Default::default(), 0);
        }
        bits(which.movers.into()).for_each(|k| self.movers[k] = Mover::default());
        for k in bits(which.ports.into()).filter(|k| *k < PORTS) {
            self.ports[k] = Parts::new(None, self.chip).ports[k];
        }
        self.timers.iter_mut().for_each(|t| t.catch_up(now));
        self.see_clocks(now);
        self.route(now);
    }

    /// Parts with a clock that aren't simulated.
    pub fn misses(&self) -> Vec<&'static str> {
        let all = [
            (1, 0, word!("the camera port")),
            (4, 25, word!("CAN")),
            (4, 26, word!("CAN")),
            (4, 24, word!("the fast I²C")),
            (4, 29, word!("the converter from numbers to voltages (DAC)")),
            (5, 11, word!("the port for memory cards (SDIO)")),
            (5, 22, word!("the port for sound (SAI)")),
            (5, 26, word!("the display controller")),
            (2, 0, word!("memory outside (FMC)")),
            (2, 1, word!("memory outside (QUADSPI)")),
            (0, 25, word!("Ethernet")),
            (0, 29, word!("the fast USB port")),
        ];
        let mut out: Vec<&str> = all.into_iter().filter(|a| self.clocks.is_on(a.0, a.1)).map(|a| a.2).collect();
        out.dedup();
        if bits(self.clocks.on.buses.into()).any(|k| self.buses[k].is_sound()) {
            out.push(word!("sound over I²S"));
        }
        if self.samplers_control & 31 != 0 {
            out.push(word!("converters that work together"));
        }
        out
    }

    /// What is written into the chip when it is made, and what a debugger reads about it.
    pub fn system(&self, at: u32) -> Option<u32> {
        let size = self.chip.flash / 1024;
        let number = match self.chip.kind {
            Kind::F401 if size <= 256 => 0x423,
            Kind::F401 => 0x433,
            Kind::F410 => 0x458,
            Kind::F411 => 0x431,
            Kind::F412 => 0x441,
            Kind::F413 => 0x463,
            Kind::F427 => 0x419,
            Kind::F446 => 0x421,
            Kind::F469 => 0x434,
            _ => 0x413,
        };
        Some(match at {
            0xE004_2000 => 0x1000_0000 | number,
            0x1FFF_7A10 => 0x0033_0025,
            0x1FFF_7A14 => 0x3236_510B,
            0x1FFF_7A18 => 0x3338_3337,
            0x1FFF_7A20 => (size as u32) << 16 | 0xFFFF,
            // Its reference and its sensor for the temperature, as it was measured at 3.3 V: the first is 1.21 V, and the
            // second 0.76 V at 25 °C and 2.5 mV more for each degree. At 30 and at 110 °C.
            0x1FFF_7A28 => 1502 << 16 | 0xFFFF,
            0x1FFF_7A2C => 1207 << 16 | 959,
            0x1FFF_0000..=0x1FFF_7A4F | 0x1FFF_C000..=0x1FFF_C00F => !0,
            _ => return None,
        })
    }

    pub fn need(&self, is_deep: bool) -> Need {
        let takes = &TAKES[self.chip.kind as usize];
        if is_deep {
            let is_resting = self.power & 1 != 0;
            let phase = if self.is_off { Phase::Sleeps } else { Phase::Naps };
            return Need::flat(1e-6 * if self.is_off { takes.off } else if is_resting { takes.rests } else { takes.stops }, phase);
        }
        let mega = self.hz / 1e6;
        let parts = takes.parts * self.clocks.clocked() * mega;
        let works = takes.works * if self.chip.kind == Kind::F401 && self.chip.flash > 0x4_0000 { 1.14 } else { 1.0 };
        Need::awake(1e-3 * (takes.base + works * mega + parts), 1e-3 * (takes.base / 2.0 + takes.waits * mega + parts))
    }

    // Registers.

    fn place(at: u32) -> Option<Place> {
        use Place::{Bus, Calendar, Choices, Edges, Guard, Mover, Other, Port, Power, Random, Samplers, Serial, Timer, Usb, Window, Wire};
        Some(match at.wrapping_sub(0x4000_0000) >> 10 {
            k @ 0x00..=0x05 => Timer(k as usize + 1),
            k @ 0x06..=0x08 => Timer(k as usize + 5),
            0x09 | 0x0D | 0x10 | 0x18..=0x1A | 0x1D => Other,
            0x0A => Calendar,
            0x0B => Window,
            0x0C => Guard,
            k @ (0x0E | 0x0F) => Bus(k as usize - 0x0D),
            k @ 0x11..=0x14 => Serial(k as usize - 0x10),
            k @ 0x15..=0x17 => Wire(k as usize - 0x15),
            0x1C => Power,
            k @ (0x1E | 0x1F) => Serial(k as usize - 0x18),
            0x40 => Timer(0),
            0x41 => Timer(7),
            0x44 => Serial(0),
            0x45 => Serial(5),
            k @ (0x46 | 0x47) => Serial(k as usize - 0x3E),
            0x48 => Samplers,
            0x4B => Other,
            0x4C => Bus(0),
            0x4D => Bus(3),
            0x4E => Choices,
            0x4F => Edges,
            k @ 0x50..=0x52 => Timer(k as usize - 0x48),
            0x54 => Bus(4),
            0x55 => Bus(5),
            0x56 | 0x57 | 0x58..=0x5B => Other,
            k @ 0x80..=0x87 => Port(k as usize - 0x80),
            0x88..=0x8A => Other,
            0x8C => Place::Sum,
            0x8E => Place::Clocks,
            0x8F => Place::Flash,
            0x90..=0x93 => Place::Kept,
            k @ (0x98 | 0x99) => Mover(k as usize - 0x98),
            0xA0..=0xAF | 0x100..=0x1FF => Other,
            0x4_0000..=0x4_00FF => Usb,
            0x4_0182 => Random,
            0x4_0140 => Other,
            _ => return None,
        })
    }

    fn is_clocked(&self, place: Place) -> bool {
        let on = &self.clocks.on;
        match place {
            Place::Timer(k) => on.timers >> k & 1 != 0,
            Place::Serial(k) => on.serials >> k & 1 != 0,
            Place::Bus(k) => on.buses >> k & 1 != 0,
            Place::Wire(k) => on.wires >> k & 1 != 0,
            Place::Samplers => on.samplers != 0,
            Place::Port(k) => on.ports >> k & 1 != 0,
            Place::Mover(k) => on.movers >> k & 1 != 0,
            Place::Window => self.clocks.is_on(4, WINDOW),
            Place::Power => self.clocks.is_on(4, POWER),
            Place::Choices => self.clocks.is_on(5, 14),
            Place::Sum => self.clocks.is_fast_on(12),
            Place::Kept => self.clocks.is_fast_on(18),
            Place::Random => self.clocks.is_on(1, RANDOM),
            Place::Usb => self.clocks.is_on(1, USB) && self.chip.kind != Kind::F410,
            _ => true,
        }
    }

    pub fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        let place = Parts::place(at)?;
        if !self.is_clocked(place) {
            // A part without its clock is deaf.
            return Some(0);
        }
        let k = at & 0x3FF;
        Some(match place {
            Place::Timer(t) => self.timers[t].read(k, now),
            Place::Serial(s) => self.serials[s].read(k),
            Place::Bus(s) => self.buses[s].read(k),
            Place::Wire(w) => self.wires[w].read(k, now),
            Place::Samplers => self.read_samplers(k),
            Place::Calendar => self.calendar.read(k, self.moment(now)),
            Place::Window => match k {
                0x00 => u32::from(self.window.is_on) << 7 | self.window_count(now),
                0x04 => self.window.config,
                0x08 => self.window.is_early.into(),
                _ => 0,
            },
            Place::Guard => match k {
                0x04 => self.guard.0,
                0x08 => self.guard.1,
                _ => 0,
            },
            Place::Power => match k {
                0x00 => self.power,
                // The regulator is always ready, and so is what gives it more speed.
                0x04 => self.wakes | self.wakes >> 6 & 8 | 1 << 14 | (self.power >> 16 & 3) << 16,
                _ => 0,
            },
            Place::Choices => match k {
                0x00 => 0,
                0x04 => self.config,
                0x08..=0x14 => self.choices[(k as usize - 8) / 4],
                0x20 => 1 << 8,
                _ => 0,
            },
            Place::Edges => match k {
                0x00..=0x0C => self.edges[k as usize / 4],
                0x14 => self.edges[4],
                _ => 0,
            },
            Place::Port(p) => {
                let port = &self.ports[p];
                match k {
                    0x00 => port.modes,
                    0x04 => port.opens,
                    0x08 => port.speeds,
                    0x0C => port.pulls,
                    0x10 => self.levels[p].into(),
                    0x14 => port.out.into(),
                    0x1C => port.locks,
                    0x20 | 0x24 => port.functions[(k as usize - 0x20) / 4],
                    _ => 0,
                }
            }
            Place::Sum if k == 0 => self.sum,
            Place::Clocks => self.clocks.read(k, self.late(now)),
            Place::Flash => self.burner.read(k, now),
            Place::Kept => self.kept.get((at & 0xFFF) as usize / 4).copied().unwrap_or(0),
            Place::Mover(m) => self.movers[m].read(k),
            Place::Usb => self.usb.read(at & 0x3_FFFF, self.nanoseconds(now)),
            Place::Random => match k {
                0x00 => self.random.0,
                // Without its clock there are none.
                0x04 if self.clocks.usb(self.late(now)) <= 0.0 => 1 << 1,
                0x04 => self.random.0 >> 2 & 1,
                0x08 if self.random.0 & 4 != 0 => {
                    let x = &mut self.random.1;
                    (*x ^= *x << 13, *x ^= *x >> 7, *x ^= *x << 17);
                    (*x >> 16) as u32
                }
                _ => 0,
            },
            _ => 0,
        })
    }

    pub fn write(&mut self, at: u32, value: u32, now: u64) -> bool {
        let Some(place) = Parts::place(at) else { return false };
        if !self.is_clocked(place) {
            return true;
        }
        let k = at & 0x3FF;
        match place {
            Place::Timer(t) => {
                self.timers[t].write(k, value, now);
                self.see_happened(now);
                self.see_driven(now);
            }
            Place::Serial(s) => {
                self.serials[s].write(k, value, now);
                self.see_driven(now);
            }
            Place::Bus(s) => {
                self.buses[s].write(k, value, now);
                self.see_driven(now);
            }
            Place::Wire(w) => {
                self.wires[w].write(k, value, now);
                self.see_driven(now);
            }
            Place::Samplers => {
                match k {
                    0x304 => {
                        self.samplers_control = value;
                        self.see_clocks(now);
                    }
                    0..=0x2FF => self.samplers[k as usize >> 8].write(k & 0xFF, value, now),
                    _ => {}
                }
                self.see_wanted();
            }
            Place::Calendar if self.power >> 8 & 1 != 0 || k == 0x24 => {
                let moment = self.moment(now);
                self.calendar.write(k, value, moment);
            }
            Place::Window => self.write_window(k, value, now),
            Place::Guard => self.write_guard(k, value, now),
            Place::Power => match k {
                0x00 => {
                    if value & 1 << 2 != 0 {
                        self.wakes &= !1;
                    }
                    if value & 1 << 3 != 0 {
                        self.wakes &= !2;
                    }
                    self.power = value & 0x000F_EFF3;
                }
                0x04 => self.wakes = self.wakes & 3 | value & 0x300,
                _ => {}
            },
            Place::Choices => {
                match k {
                    0x04 => self.config = value,
                    0x08..=0x14 => self.choices[(k as usize - 8) / 4] = value & 0xFFFF,
                    _ => {}
                }
            }
            Place::Edges => match k {
                0x00..=0x0C => self.edges[k as usize / 4] = value & 0x7F_FFFF,
                0x10 => self.edge(value & self.edges[0], now),
                0x14 => self.edges[4] &= !value,
                _ => {}
            },
            Place::Port(p) => self.write_port(p, k, value, now),
            Place::Sum => match k {
                0x00 => {
                    self.sum = (0..32).fold(self.sum ^ value, |s, _| {
                        if s >> 31 != 0 { s << 1 ^ 0x04C1_1DB7 } else { s << 1 }
                    });
                }
                0x08 if value & 1 != 0 => self.sum = !0,
                _ => {}
            },
            Place::Clocks => {
                let was = self.clocks.on;
                let renewed = self.clocks.write(k, value, self.late(now));
                if k == 0x70 && value >> 16 & 1 != 0 {
                    self.calendar = Calendar::new();
                }
                if k == 0x14 && value >> USB & 1 != 0 {
                    self.usb.renew();
                }
                if renewed != Set::default() {
                    self.renew(renewed, now);
                }
                self.see_clocks(now);
                if was != self.clocks.on {
                    self.route(now);
                }
            }
            Place::Flash => self.burner.write(k, value, now, self.hz),
            Place::Kept if self.power >> 8 & 1 != 0 => {
                self.kept.resize(1024, 0);
                self.kept[(at & 0xFFF) as usize / 4] = value;
            }
            Place::Mover(m) => self.movers[m].write(k, value),
            Place::Usb => {
                self.usb.write(at & 0x3_FFFF, value);
                self.see_usb(now);
            }
            Place::Random if k == 0 => self.random.0 = value & 0xC,
            _ => {}
        }
        self.busy = self.burner.ends.unwrap_or(0);
        true
    }

    pub fn is_quiet(&self, at: u32, is_read: bool) -> bool {
        let Some(place) = Parts::place(at) else { return false };
        let k = at & 0x3FF;
        match place {
            Place::Port(_) => true,
            Place::Bus(_) | Place::Serial(_) if is_read => k != 0x0C && k != 0x04 && k != 0x08 || matches!(place, Place::Bus(_)) && k == 8,
            Place::Wire(_) if is_read => k == 0x14 || k < 0x10,
            Place::Timer(_) => is_read && k == 0,
            Place::Samplers => is_read && k & 0xFF != 0x4C,
            // Only taking what came in does something.
            Place::Usb => is_read && at & 0x3_FFFF != 0x20 && at & 0x3_FFFF < 0x1000,
            _ => is_read,
        }
    }

    fn read_samplers(&mut self, at: u32) -> u32 {
        match at {
            0x300 => self.samplers.iter().enumerate().fold(0, |all, (k, s)| all | s.status() << (8 * k)),
            0x304 => self.samplers_control,
            0..=0x2FF => self.samplers[at as usize >> 8].read(at & 0xFF),
            _ => 0,
        }
    }

    // The flash.

    pub fn waits(&self) -> Waits {
        self.burner.waits()
    }

    pub fn store_flash(&mut self, at: usize, count: usize, value: u32, now: u64) -> bool {
        self.burner.store(at, count, value, now, self.hz);
        self.busy = self.burner.ends.unwrap_or(0);
        true
    }

    pub fn next_burn(&mut self) -> Option<Burn> {
        self.burner.burns.take()
    }

    // Watchdogs.

    fn write_guard(&mut self, at: u32, value: u32, now: u64) {
        match at {
            0x00 => match value & 0xFFFF {
                0x5555 => self.is_open = true,
                key @ (0xAAAA | 0xCCCC) if key == 0xCCCC || self.guard_at.is_some() => {
                    self.is_open = false;
                    let ticks = f64::from(4u32 << self.guard.0.min(6)) * f64::from(self.guard.1 + 1);
                    self.guard_at = Some(self.moment(now) + ticks / clocks::SLOW_INNER);
                }
                _ => self.is_open = false,
            },
            0x04 if self.is_open => self.guard.0 = value & 7,
            0x08 if self.is_open => self.guard.1 = value & 0xFFF,
            _ => {}
        }
    }

    fn window_step(&self) -> u64 {
        self.clocks.slow()[0] * 4096 << (self.window.config >> 7 & 3)
    }

    fn window_count(&self, now: u64) -> u32 {
        let gone = if self.window.is_on { now.saturating_sub(self.window.at) / self.window_step() } else { 0 };
        self.window.count.wrapping_sub(gone as u32) & 0x7F
    }

    /// The cycles at which it tells that it is about to bite, and at which it does.
    fn window_ends(&self) -> [u64; 2] {
        if !self.window.is_on {
            return [u64::MAX; 2];
        }
        let left = |to: u32| self.window.at + u64::from(self.window.count.saturating_sub(to)) * self.window_step();
        [if self.window.is_early || self.window.count <= 0x40 { u64::MAX } else { left(0x40) }, left(0x3F)]
    }

    fn write_window(&mut self, at: u32, value: u32, now: u64) {
        match at {
            0x00 => {
                // Too early is as wrong as too late.
                let is_early = self.window.is_on && self.window_count(now) > self.window.config & 0x7F;
                self.wants_reset |= is_early || value & 0x40 == 0 && (self.window.is_on || value & 0x80 != 0);
                self.window.is_on |= value & 0x80 != 0;
                (self.window.count, self.window.at) = (value & 0x7F, now);
            }
            0x04 => self.window.config = value & 0x3FF,
            0x08 => self.window.is_early &= value & 1 != 0,
            _ => {}
        }
    }

    // Pins.

    fn write_port(&mut self, p: usize, at: u32, value: u32, now: u64) {
        let port = &mut self.ports[p];
        // Pins that are locked keep what they do.
        let locked = if port.locks & 1 << 16 != 0 { port.locks & 0xFFFF } else { 0 };
        let wide = bits(locked).fold(0, |all, k| all | 3 << (2 * k));
        let half = |k: u32| bits(locked >> (8 * k) & 0xFF).fold(0, |all, k| all | 15 << (4 * k));
        let was = port.out;
        match at {
            0x00 => port.modes = port.modes & wide | value & !wide,
            0x04 => port.opens = port.opens & locked | value & !locked & 0xFFFF,
            0x08 => port.speeds = port.speeds & wide | value & !wide,
            0x0C => port.pulls = port.pulls & wide | value & !wide,
            0x20 => port.functions[0] = port.functions[0] & half(0) | value & !half(0),
            0x24 => port.functions[1] = port.functions[1] & half(1) | value & !half(1),
            0x14 => port.out = value as u16,
            0x18 => port.out = port.out & !((value >> 16) as u16) | value as u16,
            0x1C => port.locks = value & 0x1_FFFF,
            _ => {}
        }
        match at {
            0x00 | 0x20 | 0x24 => self.route(now),
            0x04 | 0x0C => {
                (p * 16..p * 16 + 16).for_each(|pin| {
                    self.see_pin(pin, now);
                });
                self.see_port(p, now);
            }
            _ => {
                let mut is_other = false;
                for k in bits((was ^ self.ports[p].out).into()) {
                    is_other |= self.see_pin(p * 16 + k, now);
                }
                if is_other {
                    self.see_port(p, now);
                }
            }
        }
    }

    /// Finds what each pin is given to.
    fn route(&mut self, now: u64) {
        let was = self.roles;
        for pin in 0..PINS {
            let (port, k) = (&self.ports[pin / 16], pin % 16);
            let is_given = port.modes >> (2 * k) & 3 == 2;
            let function = (port.functions[k / 8] >> (4 * (k % 8)) & 15) as usize;
            self.roles[pin] = if is_given { role(self.chip.kind, pin, function) } else { Role::None };
        }
        let drives = |r: &Role| !matches!(r, Role::None | Role::Hear(_) | Role::In(_) | Role::Usb);
        self.driven = (0..PINS as u8).filter(|p| drives(&self.roles[usize::from(*p)])).collect();
        let is_seen = |r: Role| (0..PINS).any(|p| self.roles[p] == r && self.watched >> p & 1 != 0);
        for k in 0..self.serials.len() {
            self.serials[k].is_watched = is_seen(Role::Send(k as u8));
        }
        for k in 0..self.timers.len() {
            let is_wave = |p: usize| matches!(self.roles[p], Role::Wave(t, ..) if usize::from(t) == k);
            self.timers[k].is_watched = (0..PINS).any(|p| is_wave(p) && self.watched >> p & 1 != 0);
        }
        let now_is = self.roles;
        // A part that lost its pin hears what is there without one.
        for pin in (0..PINS).filter(|p| was[*p] != now_is[*p]) {
            let rests = matches!(was[pin], Role::Hear(_) | Role::WireClock(_) | Role::WireLine(_));
            self.tell(was[pin], rests, now);
        }
        (0..PINS).for_each(|pin| {
            self.see_pin(pin, now);
        });
        (0..PORTS).for_each(|p| self.see_port(p, now));
        for pin in (0..PINS).filter(|p| was[*p] != now_is[*p]) {
            self.tell(now_is[pin], self.levels[pin / 16] >> (pin % 16) & 1 != 0, now);
        }
    }

    fn role_level(&self, role: Role, now: u64) -> Option<bool> {
        let on = &self.clocks.on;
        let k = |k: u8| usize::from(k);
        match role {
            Role::Wave(t, c, not) if on.timers >> t & 1 != 0 => self.timers[k(t)].level(c.into(), not),
            Role::Send(s) if on.serials >> s & 1 != 0 => self.serials[k(s)].output(now),
            Role::Clock(b) if on.buses >> b & 1 != 0 && self.buses[k(b)].leads() => Some(self.buses[k(b)].clock()),
            Role::Out(b) if on.buses >> b & 1 != 0 && self.buses[k(b)].leads() => Some(self.buses[k(b)].output()),
            Role::Choose(b) if on.buses >> b & 1 != 0 && self.buses[k(b)].chooses() => Some(false),
            Role::WireClock(w) if on.wires >> w & 1 != 0 && self.wires[k(w)].is_on() => Some(self.wires[k(w)].clock),
            Role::WireLine(w) if on.wires >> w & 1 != 0 && self.wires[k(w)].is_on() => Some(self.wires[k(w)].line),
            _ => None,
        }
    }

    /// Finds what a pin does now. Gives whether that is something else than before.
    fn see_pin(&mut self, pin: usize, now: u64) -> bool {
        let (port, k) = (&self.ports[pin / 16], pin % 16);
        let weak = match port.pulls >> (2 * k) & 3 {
            1 => Pin::Up,
            2 => Pin::Down,
            _ => Pin::Free,
        };
        let level = match port.modes >> (2 * k) & 3 {
            1 => Some(port.out >> k & 1 != 0),
            2 => self.role_level(self.roles[pin], now),
            _ => None,
        };
        let does = match level {
            Some(false) => Pin::Low,
            Some(true) if port.opens >> k & 1 == 0 => Pin::High,
            _ if port.modes >> (2 * k) & 3 == 3 => Pin::Free,
            _ => weak,
        };
        if does == self.pins[pin] {
            return false;
        }
        self.pins[pin] = does;
        if self.watched >> pin & 1 != 0 {
            self.changed = now;
            self.stop.get_or_insert(Stop::Pins);
        }
        true
    }

    /// Looks again at pins that one of the parts drives.
    fn see_driven(&mut self, now: u64) {
        let mut others = 0u8;
        for k in 0..self.driven.len() {
            let pin = usize::from(self.driven[k]);
            if self.see_pin(pin, now) {
                others |= 1 << (pin / 16);
            }
        }
        bits(others.into()).for_each(|p| self.see_port(p, now));
    }

    pub fn pin(&self, pin: usize) -> Pin {
        self.pins.get(pin).copied().unwrap_or(Pin::Free)
    }

    pub fn watch(&mut self, pins: u128, now: u64) {
        self.watched = pins;
        self.route(now);
    }

    pub fn set_level(&mut self, pin: usize, level: bool, now: u64) {
        if pin >= PINS {
            return;
        }
        let (p, k) = (pin / 16, pin % 16);
        let was = self.around[p] >> k & 1 != 0;
        self.around[p] = self.around[p] & !(1 << k) | u16::from(level) << k;
        if self.is_off && pin == 0 && level && !was && self.wakes >> 8 & 1 != 0 {
            self.wakes |= 1;
            self.wants_reset = true;
        }
        let new = self.level_at(p, k);
        if new != (self.levels[p] >> k & 1 != 0) {
            self.levels[p] ^= 1 << k;
            if pin == 9 {
                self.see_usb(now);
            }
            self.see_edge(p, k, new, now);
        }
    }

    fn see_port(&mut self, p: usize, now: u64) {
        let levels = (0..16).fold(0, |all, k| all | u16::from(self.level_at(p, k)) << k);
        let other = levels ^ self.levels[p];
        self.levels[p] = levels;
        for k in bits(other.into()) {
            self.see_edge(p, k, levels >> k & 1 != 0, now);
        }
    }

    fn level_at(&self, p: usize, k: usize) -> bool {
        let pin = p * 16 + k;
        match self.pins[pin] {
            Pin::High => true,
            Pin::Low => false,
            Pin::Part(part) => part > 127,
            _ if self.ports[p].modes >> (2 * k) & 3 == 3 => false,
            _ if self.watched >> pin & 1 != 0 => self.around[p] >> k & 1 != 0,
            Pin::Up => true,
            Pin::Down => false,
            // Nothing is there, so it stays.
            Pin::Free => self.levels[p] >> k & 1 != 0,
        }
    }

    fn see_edge(&mut self, p: usize, k: usize, level: bool, now: u64) {
        let from = self.choices[k / 4] >> (4 * (k % 4)) & 15;
        if from as usize == p && self.edges[if level { 2 } else { 3 }] >> k & 1 != 0 {
            self.edge(1 << k, now);
        }
        self.tell(self.roles[p * 16 + k], level, now);
    }

    /// Tells a part the level at its pin.
    fn tell(&mut self, role: Role, level: bool, now: u64) {
        let k = |k: u8| usize::from(k);
        match role {
            Role::Wave(t, c, false) if self.clocks.on.timers >> t & 1 != 0 => {
                self.timers[k(t)].see(c.into(), level, now);
                self.see_happened(now);
            }
            Role::Hear(s) => self.serials[k(s)].see(level, now),
            Role::Send(s) if self.serials[k(s)].is_single() => self.serials[k(s)].see(level, now),
            Role::In(b) => self.buses[k(b)].input = level,
            Role::WireClock(w) => self.wires[k(w)].see(0, level, now),
            Role::WireLine(w) => self.wires[k(w)].see(1, level, now),
            _ => {}
        }
    }

    /// Edges that the program listens to.
    fn edge(&mut self, lines: u32, now: u64) {
        self.edges[4] |= lines & (self.edges[0] | self.edges[1]);
        self.event |= lines & self.edges[1] != 0;
        for k in 0..self.samplers.len() {
            if lines >> 11 & 1 != 0 && self.samplers[k].trigger() == Some(15) {
                self.samplers[k].start(now);
            }
            if lines >> 15 & 1 != 0 && self.samplers[k].first_trigger() == Some(15) {
                self.samplers[k].start_first(now);
            }
        }
    }

    // What is due.

    pub fn next(&self) -> u64 {
        let on = &self.clocks.on;
        let mut next = self.cycle(self.clocks.next().min(self.next_moment()));
        next = bits(on.timers.into()).fold(next, |n, k| n.min(self.timers[k].next()));
        next = bits(on.serials.into()).fold(next, |n, k| n.min(self.serials[k].next()));
        next = bits(on.buses.into()).fold(next, |n, k| n.min(self.buses[k].next()));
        next = bits(on.wires.into()).fold(next, |n, k| n.min(self.wires[k].next()));
        next = bits(on.samplers.into()).fold(next, |n, k| n.min(self.samplers[k].next()));
        let [early, bites] = self.window_ends();
        next.min(early).min(bites).min(self.next_usb()).min(self.burner.ends.unwrap_or(u64::MAX))
    }

    /// Does all that is due.
    pub fn look(&mut self, now: u64) {
        let moment = self.late(now);
        if self.clocks.look(moment) {
            self.see_clocks(now);
        }
        self.look_slowly(moment, now);
        let [early, bites] = self.window_ends();
        self.window.is_early |= early <= now;
        self.wants_reset |= bites <= now;
        if self.wants_reset {
            return;
        }
        self.burner.look(now);
        if self.next_usb() <= now {
            self.usb.look(self.nanoseconds(now));
        }
        self.busy = self.burner.ends.unwrap_or(0);
        let on = self.clocks.on;
        let mut is_other = false;
        for k in bits(on.timers.into()) {
            if self.timers[k].next() <= now {
                self.timers[k].catch_up(now);
                is_other = true;
            }
        }
        if is_other {
            self.see_happened(now);
        }
        for k in bits(on.serials.into()) {
            if self.serials[k].next() <= now {
                self.serials[k].look(now);
                is_other = true;
            }
        }
        for k in bits(on.buses.into()) {
            if self.buses[k].next() <= now {
                self.buses[k].look(now);
                is_other = true;
            }
        }
        for k in bits(on.wires.into()) {
            if self.wires[k].next() <= now {
                self.wires[k].look(now);
                is_other = true;
            }
        }
        for k in bits(on.samplers.into()) {
            // One question at a time.
            if self.samplers[k].next() <= now && !matches!(self.stop, Some(Stop::Sample(..))) {
                self.sample(k, now);
            }
        }
        if is_other {
            self.see_driven(now);
        }
    }

    fn sample(&mut self, k: usize, now: u64) {
        let Some(channel) = self.samplers[k].look(now) else { return };
        let is_warmth_late = !matches!(
            self.chip.kind,
            Kind::F401 | Kind::F405 | Kind::F407 | Kind::F410 | Kind::F412
        );
        let source = match channel {
            // The battery is at the supply on nearly every board, and it is divided by two or four.
            18 if self.samplers_control >> 22 & 1 != 0 => {
                let is_half = matches!(self.chip.kind, Kind::F405 | Kind::F407);
                self.samplers[k].give(if is_half { 0.5 } else { 0.25 });
                return;
            }
            16 | 18 if (channel == 18) == is_warmth_late => Source::Warmth,
            17 => Source::Band,
            16.. => Source::Ground,
            // The third one has other pins, which are counted from 20 on.
            4..=9 | 14 | 15 if k == 2 => Source::Pin(20 + channel),
            _ => Source::Pin(channel),
        };
        self.asking = k;
        self.stop = Some(Stop::Sample(source, Reference::Supply));
    }

    /// What its own slow clocks do.
    pub fn look_slowly(&mut self, moment: f64, now: u64) {
        if self.guard_at.is_some_and(|at| at <= moment) {
            self.wants_reset = true;
            return;
        }
        if self.calendar.next() <= moment {
            let lines = self.calendar.look(moment);
            if self.is_off && lines != 0 {
                self.wakes |= 1;
                self.wants_reset = true;
            }
            self.edge(lines & self.edges[2], now);
        }
    }

    /// Which timer begins a row of a converter, and at what: its compares, or 4 for the sign it gives to others.
    fn begins(which: u32) -> (usize, usize) {
        const ALL: [(usize, usize); 15] = [
            (0, 0),
            (0, 1),
            (0, 2),
            (1, 1),
            (1, 2),
            (1, 3),
            (1, 4),
            (2, 0),
            (2, 4),
            (3, 3),
            (4, 0),
            (4, 1),
            (4, 2),
            (7, 0),
            (7, 4),
        ];
        ALL.get(which as usize).copied().unwrap_or((usize::MAX, 0))
    }

    /// The same for those that go before the others.
    fn begins_first(which: u32) -> (usize, usize) {
        const ALL: [(usize, usize); 15] = [
            (0, 3),
            (0, 4),
            (1, 0),
            (1, 4),
            (2, 1),
            (2, 3),
            (3, 0),
            (3, 1),
            (3, 2),
            (3, 4),
            (4, 3),
            (4, 4),
            (7, 1),
            (7, 2),
            (7, 3),
        ];
        ALL.get(which as usize).copied().unwrap_or((usize::MAX, 0))
    }

    /// Passes on what the timers did.
    fn see_happened(&mut self, now: u64) {
        // One that follows another may have something to tell by that.
        for _ in 0..3 {
            let mut is_quiet = true;
            for t in bits(self.clocks.on.timers.into()) {
                let happened = std::mem::take(&mut self.timers[t].happened);
                if happened == 0 {
                    continue;
                }
                is_quiet = false;
                timer::lead(&mut self.timers, t, happened, now);
                self.wanted[t] |= self.timers[t].transfers(happened) as u8;
                let sign = self.timers[t].sends_out(happened);
                let is_now = |(timer, what): (usize, usize)| {
                    timer == t && if what == 4 { sign } else { happened >> (what + 1) & 1 != 0 }
                };
                for s in &mut self.samplers {
                    if s.trigger().is_some_and(|k| is_now(Parts::begins(k))) {
                        s.start(now);
                    }
                    if s.first_trigger().is_some_and(|k| is_now(Parts::begins_first(k))) {
                        s.start_first(now);
                    }
                }
            }
            if is_quiet {
                break;
            }
        }
        self.see_wanted();
    }

    /// Finds the timers whose signs somebody waits for.
    fn see_wanted(&mut self) {
        for t in bits(self.clocks.on.timers.into()) {
            let begins = |s: &Sampler| {
                s.trigger().is_some_and(|k| Parts::begins(k).0 == t)
                    || s.first_trigger().is_some_and(|k| Parts::begins_first(k).0 == t)
            };
            let is_wanted = timer::leads(&self.timers, t) || self.samplers.iter().any(begins);
            self.timers[t].is_wanted = is_wanted;
        }
    }

    fn is_asked(&self, by: Ask) -> bool {
        let on = &self.clocks.on;
        let k = |k: u8| usize::from(k);
        match by {
            Ask::Update(t) => self.wanted[k(t)] & 1 != 0,
            Ask::Compare(t, c) => self.wanted[k(t)] >> (c + 1) & 1 != 0,
            Ask::Trigger(_) => false,
            Ask::Send(s) => on.serials >> s & 1 != 0 && self.serials[k(s)].transfers().0,
            Ask::Hear(s) => on.serials >> s & 1 != 0 && self.serials[k(s)].transfers().1,
            Ask::Out(b) => on.buses >> b & 1 != 0 && self.buses[k(b)].transfers().0,
            Ask::In(b) => on.buses >> b & 1 != 0 && self.buses[k(b)].transfers().1,
            Ask::WireOut(w) => on.wires >> w & 1 != 0 && self.wires[k(w)].transfers().0,
            Ask::WireIn(w) => on.wires >> w & 1 != 0 && self.wires[k(w)].transfers().1,
            Ask::Sample(s) => on.samplers >> s & 1 != 0 && self.samplers[k(s)].transfers(),
        }
    }

    /// The next thing that is to be moved without the processor.
    pub fn next_move(&mut self) -> Option<Move> {
        for m in bits(self.clocks.on.movers.into()) {
            if self.movers[m].is_idle() {
                continue;
            }
            let mut best: Option<(u32, usize, Option<Ask>)> = None;
            for (k, s) in self.movers[m].streams.iter().enumerate().filter(|s| s.1.is_on()) {
                let all = asks(self.chip.kind, m, k, s.channel());
                let by = if s.is_copy() { None } else { all.iter().find(|a| self.is_asked(**a)).copied() };
                if (by.is_some() || s.is_copy()) && best.is_none_or(|b| s.urgency() > b.0) {
                    best = Some((s.urgency(), k, by));
                }
            }
            let Some((_, k, by)) = best else { continue };
            let (moved, is_last) = self.movers[m].take(k);
            match by {
                Some(Ask::Update(t)) => self.wanted[usize::from(t)] &= !1,
                Some(Ask::Compare(t, c)) => self.wanted[usize::from(t)] &= !(2 << c),
                Some(Ask::Sample(s)) if is_last => self.samplers[usize::from(s)].round_is_over(),
                _ => {}
            }
            return Some(moved);
        }
        None
    }

    /// The lines that ask for the processor, as in the table of the data sheet.
    pub fn lines(&self) -> u128 {
        let mut lines = 0u128;
        let mut ask = |k: u32, is_asked: bool| lines |= u128::from(is_asked) << k;
        ask(0, self.window.is_early && self.window.config >> 9 & 1 != 0);
        let edges = self.edges[4] & self.edges[0];
        ask(3, edges >> calendar::WAKE_LINE & 1 != 0);
        ask(41, edges >> calendar::ALARM_LINE & 1 != 0);
        ask(4, self.burner.asks());
        (0..5).for_each(|k| ask(6 + k, edges >> k & 1 != 0));
        ask(23, edges & 0x3E0 != 0);
        ask(40, edges & 0xFC00 != 0);
        let on = &self.clocks.on;
        for m in bits(on.movers.into()) {
            const LINES: [[u32; 8]; 2] = [[11, 12, 13, 14, 15, 16, 17, 47], [56, 57, 58, 59, 60, 68, 69, 70]];
            bits(self.movers[m].asks()).for_each(|k| ask(LINES[m][k], true));
        }
        for k in bits(on.timers.into()) {
            let asks = self.timers[k].asks();
            if asks == 0 {
                continue;
            }
            match k {
                // The largest two share theirs with small ones.
                0 | 7 => {
                    let from = if k == 0 { 24 } else { 43 };
                    ask(from + 1, asks & 1 != 0);
                    ask(from + 2, asks & 0x60 != 0);
                    ask(from + 3, asks & 0x1E != 0);
                }
                _ => ask([0, 28, 29, 30, 50, 54, 55, 0, 24, 25, 26, 43, 44, 45][k], true),
            }
        }
        for k in bits(on.serials.into()) {
            ask([37, 38, 39, 52, 53, 71, 82, 83, 88, 89][k], self.serials[k].asks());
        }
        for k in bits(on.buses.into()) {
            ask([35, 36, 51, 84, 85, 86][k], self.buses[k].asks());
        }
        for k in bits(on.wires.into()) {
            let (events, wrong) = self.wires[k].asks();
            ask([31, 33, 72][k], events);
            ask([32, 34, 73][k], wrong);
        }
        ask(18, bits(on.samplers.into()).any(|k| self.samplers[k].asks()));
        ask(80, self.random.0 & 12 == 12);
        ask(67, self.usb.asks());
        lines
    }

    pub fn give(&mut self, part: f64) {
        self.samplers[self.asking].give(part);
    }

    pub fn said(&mut self) -> Vec<u8> {
        let mut said: Vec<u8> = self.serials.iter_mut().flat_map(|s| std::mem::take(&mut s.said)).collect();
        // Many programs say all of it on both, so the port that a computer has opened goes first.
        if self.usb.is_open() {
            said = self.usb.said();
        }
        said
    }

    /// Types something: to a computer at its USB port if the program uses that, or to the first serial port that listens.
    pub fn hear(&mut self, bytes: &[u8], now: u64) {
        self.typed.extend(bytes);
        self.pass_on(now);
    }

    pub fn pass_on(&mut self, now: u64) {
        if self.typed.is_empty() {
            return;
        }
        // With a computer at its USB port that has not opened it yet, it waits for that.
        if self.usb.has_computer && self.usb.is_used() {
            if self.usb.is_open() {
                let at = self.nanoseconds(now);
                self.usb.hear(&std::mem::take(&mut self.typed), at);
            }
            return;
        }
        if let Some(k) = bits(self.clocks.on.serials.into()).find(|k| self.serials[*k].hears_on()) {
            self.serials[k].typed.extend(self.typed.drain(..));
            self.serials[k].listen(now);
        }
    }
}
