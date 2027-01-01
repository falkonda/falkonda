//! Clocks that go on with a battery: DS3231, DS1307, PCF8563 and their like.

use ecad_say::word;
use crate::noise::Noise;
use crate::slave::{Pointer, Registers, Slave, on};
use crate::{Change, Drive, Feel, Model, PLAIN, Talks};

pub const MODELS: &[Model] = &[
    Model {
        names: &["DS3231", "DS3232", "ZS-042"],
        pins: &["SDA", "SCL", "INT/SQW|SQW|INT|SQW/INT|~{INT}/SQW", "32KHZ|32K", "VBAT|BAT", "RST"],
        numbers: &[(16, &[15, 16, 3, 1, 14, 4]), (8, &[7, 8, 3, 1, 6, 4]), (6, &[4, 3, 2, 1, 0, 0])],
        listens: &[1, 4],
        least: 2.3,
        make: |name| on(Watch::new(Kind::Exact { has_ram: name.contains("3232") })),
        ..PLAIN
    },
    Model {
        names: &["DS1307", "DS1338"],
        pins: &["SDA", "SCL", "SQW/OUT|SQW|OUT|SQWE|SOUT", "-", "VBAT|BAT", "-"],
        numbers: &[(8, &[5, 6, 7, 0, 3, 0])],
        listens: &[1, 4],
        least: 2.7,
        make: |_| on(Watch::new(Kind::Plain)),
        ..PLAIN
    },
    Model {
        names: &["PCF8563", "BM8563", "HYM8563"],
        pins: &["SDA", "SCL", "INT", "CLKOUT|CLKO", "-", "-"],
        numbers: &[(8, &[5, 6, 3, 7, 0, 0])],
        listens: &[1, 4],
        least: 1.0,
        make: |_| on(Watch::new(Kind::Timer)),
        ..PLAIN
    },
    Model {
        names: &["PCF85063", "DS1337"],
        numbers: &[(8, &[5, 6, 3, 7, 0, 0])],
        ..SMALL
    },
    Model {
        names: &["PCF8523", "MCP7940", "MCP7941", "DS1339", "ISL1208", "ISL1219"],
        numbers: &[(8, &[5, 6, 7, 0, 3, 0])],
        ..SMALL
    },
    Model { names: &["RV-3028", "RV3028"], numbers: &[(8, &[4, 3, 2, 1, 6, 0])], ..SMALL },
];

/// Those of which only the time is known. Registers as the drivers of Linux use them.
const SMALL: Model = Model {
    pins: &["SDA", "SCL", "INT|INTA|IRQ|IRQ/FOUT|INT1/CLKOUT|INT1/CLKO|MFP|SQW/INT", "CLKOUT|CLKO|SQW|SQW/INTB", "VBAT|VBACKUP", "-"],
    listens: &[1, 4],
    least: 1.6,
    lacks: word!("its alarm and its countdown"),
    make: |name| on(Watch::new(Kind::Small(row(name)))),
    ..PLAIN
};

/// Where the time stands in one of them.
#[derive(PartialEq, Eq, Debug)]
struct Row {
    names: &'static [&'static str],
    address: u8,
    first: u8,
    /// Second, minute, hour, weekday, day, month and year by their numbers here, in its own order.
    order: [u8; 7],
    /// It only goes once the highest bit of its seconds is set.
    is_told: bool,
    hours: Hours,
    /// What stands in its other registers after the first power, with the mark that it knows no time.
    fresh: &'static [(u8, u8)],
}

/// How it writes the hours of a day.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hours {
    /// Always up to 23.
    All,
    /// Up to 12 with bit 6.
    Half,
    /// Up to 23 only with bit 7.
    HalfAtFirst,
}

const ROWS: &[Row] = &[
    Row { names: &["PCF85063"], address: 0x51, first: 4, order: [0, 1, 2, 4, 3, 5, 6], is_told: false, hours: Hours::All, fresh: &[(4, 0x80)] },
    Row { names: &["PCF8523"], address: 0x68, first: 3, order: [0, 1, 2, 4, 3, 5, 6], is_told: false, hours: Hours::All, fresh: &[(2, 0xE0), (3, 0x80)] },
    Row { names: &["MCP794"], address: 0x6F, first: 0, order: [0, 1, 2, 3, 4, 5, 6], is_told: true, hours: Hours::Half, fresh: &[] },
    Row { names: &["ISL12"], address: 0x6F, first: 0, order: [0, 1, 2, 4, 5, 6, 3], is_told: false, hours: Hours::HalfAtFirst, fresh: &[(7, 1)] },
    Row { names: &["3028"], address: 0x52, first: 0, order: [0, 1, 2, 3, 4, 5, 6], is_told: false, hours: Hours::All, fresh: &[(0x0E, 1)] },
    Row { names: &[""], address: 0x68, first: 0, order: [0, 1, 2, 3, 4, 5, 6], is_told: false, hours: Hours::Half, fresh: &[(0x0E, 0x18), (0x0F, 0x80)] },
];

fn row(name: &str) -> &'static Row {
    let is = |r: &&Row| r.names.iter().any(|n| name.contains(n));
    ROWS.iter().find(is).unwrap_or(&ROWS[ROWS.len() - 1])
}

const ALARM: usize = 2;
const WAVE: usize = 3;
const BATTERY: usize = 4;
const RESET: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// DS3231. The DS3232 has memory too.
    Exact { has_ram: bool },
    /// DS1307.
    Plain,
    /// PCF8563.
    Timer,
    Small(&'static Row),
}

fn from_coded(byte: u8) -> u8 {
    (byte >> 4) * 10 + (byte & 15)
}

fn coded(value: u8) -> u8 {
    value / 10 << 4 | value % 10
}

/// Date and time. Hours go from 0 to 23.
#[derive(Clone, Copy, Debug)]
struct Calendar {
    second: u8,
    minute: u8,
    hour: u8,
    weekday: u8,
    day: u8,
    month: u8,
    year: u8,
    /// Changes with each hundred years.
    century: bool,
}

impl Calendar {
    fn days(&self) -> u8 {
        match self.month {
            4 | 6 | 9 | 11 => 30,
            2 => 28 + u8::from(self.year.is_multiple_of(4)),
            _ => 31,
        }
    }

    /// A second later. Weekdays go from `first` on.
    fn step(&mut self, first: u8) {
        self.second += 1;
        if self.second < 60 {
            return;
        }
        (self.second, self.minute) = (0, self.minute + 1);
        if self.minute < 60 {
            return;
        }
        (self.minute, self.hour) = (0, self.hour + 1);
        if self.hour < 24 {
            return;
        }
        self.hour = 0;
        self.weekday = if self.weekday >= first + 6 { first } else { self.weekday + 1 };
        self.day += 1;
        if self.day <= self.days() {
            return;
        }
        (self.day, self.month) = (1, self.month + 1);
        if self.month <= 12 {
            return;
        }
        (self.month, self.year) = (1, self.year + 1);
        if self.year == 100 {
            (self.year, self.century) = (0, !self.century);
        }
    }
}

#[derive(Clone, Debug)]
struct Watch {
    kind: Kind,
    time: Calendar,
    /// As it was when a talk began.
    read: Calendar,
    /// When the second began that is now, and whether time goes on.
    begun: f64,
    goes: bool,
    shows_noon: bool,
    /// All other registers.
    regs: [u8; 256],
    pointer: Pointer,
    /// When its countdown is at the next step.
    counts: f64,
    left: u8,
    has_power: bool,
    has_battery: bool,
    /// Whether it lost all power before.
    is_empty: bool,
    resets_until: f64,
    /// The last moment at which it looked at its pins.
    woken: f64,
    warm: f64,
    felt: f64,
    noise: Noise,
    used: [bool; 6],
    shown: [Drive; 6],
}

impl Watch {
    fn new(kind: Kind) -> Watch {
        let start = Calendar {
            second: 0,
            minute: 0,
            hour: 0,
            weekday: 1,
            day: 1,
            month: 1,
            year: 0,
            century: false,
        };
        Watch {
            kind,
            time: start,
            read: start,
            begun: 0.0,
            goes: true,
            shows_noon: false,
            regs: [0; 256],
            pointer: Pointer::default(),
            counts: f64::INFINITY,
            left: 0,
            has_power: false,
            has_battery: false,
            is_empty: true,
            resets_until: 0.0,
            woken: 0.0,
            warm: 25.0,
            felt: 25.0,
            noise: Noise::new(3231),
            used: [true; 6],
            shown: [Drive::Off; 6],
        }
    }

    /// The register of the seconds.
    fn first(&self) -> u8 {
        match self.kind {
            Kind::Timer => 2,
            Kind::Small(row) => row.first,
            _ => 0,
        }
    }

    fn first_weekday(&self) -> u8 {
        let is_one = match self.kind {
            Kind::Timer => false,
            Kind::Small(row) => row.hours == Hours::Half,
            _ => true,
        };
        u8::from(is_one)
    }

    /// Everything as it is after the first power.
    fn forget(&mut self, now: f64) {
        let fresh = Watch::new(self.kind);
        *self = Watch {
            has_power: self.has_power,
            has_battery: self.has_battery,
            warm: self.warm,
            felt: self.warm,
            noise: self.noise,
            used: self.used,
            shown: self.shown,
            begun: now,
            ..fresh
        };
        match self.kind {
            Kind::Exact { .. } => (self.regs[0x0E], self.regs[0x0F]) = (0x1C, 0x88),
            Kind::Plain => (self.goes, self.regs[7]) = (false, 3),
            Kind::Small(row) => {
                self.goes = !row.is_told;
                self.time.weekday = self.first_weekday();
                self.shows_noon = row.hours == Hours::HalfAtFirst;
                row.fresh.iter().for_each(|&(at, byte)| self.regs[usize::from(at)] = byte);
            }
            Kind::Timer => {
                (self.regs[2], self.regs[0x0D], self.time.weekday) = (0x80, 0x80, 6);
                self.regs[9..=0x0C].fill(0x80);
            }
        }
    }

    /// The registers of the time as they are read, from the seconds on.
    fn shown_time(&self, time: &Calendar) -> [u8; 7] {
        let hour = match self.shows_noon {
            true => {
                0x40 | u8::from(time.hour >= 12) << 5 | coded((time.hour + 11) % 12 + 1)
            }
            false => coded(time.hour),
        };
        let month = coded(time.month) | u8::from(time.century) << 7;
        let [day, year] = [time.day, time.year].map(coded);
        let (second, minute) = (coded(time.second), coded(time.minute));
        match self.kind {
            Kind::Exact { .. } => [second, minute, hour, time.weekday, day, month, year],
            Kind::Plain => {
                let halts = u8::from(!self.goes) << 7;
                [second | halts, minute, hour, time.weekday, day, month & 0x1F, year]
            }
            Kind::Timer => [second | self.regs[2] & 0x80, minute, hour, day, time.weekday, month, year],
            Kind::Small(row) => {
                let (own, first) = (&self.regs, usize::from(row.first));
                // Whether it goes, or that it once stood still.
                let mark = if row.is_told { u8::from(self.goes) << 7 } else { own[first] & 0x80 };
                let (hour, weekday, month) = match row.hours {
                    Hours::All => (hour, time.weekday, month & 0x1F),
                    Hours::HalfAtFirst if self.shows_noon => (hour & 0x3F, time.weekday, month & 0x1F),
                    Hours::HalfAtFirst => (hour | 0x80, time.weekday, month & 0x1F),
                    // Whether it goes and may use its battery.
                    Hours::Half if row.is_told => {
                        (hour, time.weekday | u8::from(self.goes) << 5 | own[3] & 8, month & 0x1F)
                    }
                    Hours::Half => (hour, time.weekday, month),
                };
                let all = [second | mark, minute, hour, weekday, day, month, year];
                row.order.map(|k| all[usize::from(k)])
            }
        }
    }

    fn set_time(&mut self, now: f64, k: u8, byte: u8) {
        let k = match (self.kind, k) {
            (Kind::Timer, 3) => 4,
            (Kind::Timer, 4) => 3,
            (Kind::Small(row), k) => row.order[usize::from(k)],
            _ => k,
        };
        let time = &mut self.time;
        match k {
            0 => {
                time.second = from_coded(byte & 0x7F) % 60;
                self.begun = now;
                match self.kind {
                    Kind::Plain => self.goes = byte & 0x80 == 0,
                    Kind::Timer => self.regs[2] = byte & 0x80,
                    Kind::Exact { .. } => {}
                    Kind::Small(row) if row.is_told => self.goes = byte & 0x80 != 0,
                    Kind::Small(row) => self.regs[usize::from(row.first)] = byte & 0x80,
                }
            }
            1 => time.minute = from_coded(byte & 0x7F) % 60,
            2 => {
                self.shows_noon = match self.kind {
                    Kind::Timer | Kind::Small(Row { hours: Hours::All, .. }) => false,
                    Kind::Small(Row { hours: Hours::HalfAtFirst, .. }) => byte & 0x80 == 0,
                    _ => byte & 0x40 != 0,
                };
                time.hour = match self.shows_noon {
                    true => from_coded(byte & 0x1F) % 12 + if byte & 0x20 != 0 { 12 } else { 0 },
                    false => from_coded(byte & 0x3F) % 24,
                };
            }
            3 => {
                time.weekday = byte & 7;
                self.regs[3] = byte;
            }
            4 => time.day = from_coded(byte & 0x3F).max(1),
            5 => {
                time.month = from_coded(byte & 0x1F).max(1);
                time.century = byte & 0x80 != 0 && self.kind != Kind::Plain;
            }
            _ => time.year = from_coded(byte) % 100,
        }
    }

    /// Whether what is told of an alarm is the time now.
    fn rings(&self) -> [bool; 2] {
        let time = self.shown_time(&self.time);
        let fits = |alarm: u8, own: u8| alarm & 0x80 != 0 || alarm & 0x7F == own & 0x7F;
        let regs = &self.regs;
        let day = |alarm: u8| {
            let own = if alarm & 0x40 != 0 { time[3] | 0x40 } else { time[4] };
            fits(alarm, own)
        };
        match self.kind {
            Kind::Exact { .. } => {
                let first = (0..3).all(|k| fits(regs[7 + k], time[k])) && day(regs[0x0A]);
                let second = time[0] == 0 && (0..2).all(|k| fits(regs[0x0B + k], time[1 + k]));
                [first, second && day(regs[0x0D])]
            }
            Kind::Plain | Kind::Small(_) => [false; 2],
            Kind::Timer => {
                let is_set = regs[9..=0x0C].iter().any(|a| a & 0x80 == 0);
                let all = (0..4).all(|k| fits(regs[9 + k], time[1 + k]));
                [is_set && all && time[0] == 0, false]
            }
        }
    }

    /// Lets the seconds pass that have gone by.
    fn catch_up(&mut self, now: f64) {
        while self.goes && !self.is_empty && now >= self.begun + 1.0 - 1e-9 {
            self.begun += 1.0;
            self.time.step(self.first_weekday());
            let [first, second] = self.rings();
            match self.kind {
                Kind::Exact { .. } => {
                    self.regs[0x0F] |= u8::from(first) | u8::from(second) << 1;
                    // It measures its own temperature every 64 seconds.
                    if self.time.second == 0 {
                        self.measure();
                    }
                }
                Kind::Timer => self.regs[1] |= u8::from(first) << 3,
                Kind::Plain | Kind::Small(_) => {}
            }
        }
        while now >= self.counts - 1e-9 {
            self.counts += self.pace();
            self.left = self.left.saturating_sub(1);
            if self.left == 0 {
                self.left = self.regs[0x0F];
                self.regs[1] |= 4;
            }
        }
    }

    fn measure(&mut self) {
        self.felt = self.warm + 0.1 * self.noise.next();
    }

    /// The seconds of a step of the countdown.
    fn pace(&self) -> f64 {
        [1.0 / 4096.0, 1.0 / 64.0, 1.0, 60.0][usize::from(self.regs[0x0E] & 3)]
    }

    /// The waves at the pin of the alarm and at the other one, in hertz.
    fn waves(&self) -> [Option<f64>; 2] {
        let regs = &self.regs;
        let of = |all: [f64; 4], k: u8| Some(all[usize::from(k & 3)]);
        let waves = match self.kind {
            Kind::Exact { .. } => {
                let own = of([1.0, 1024.0, 4096.0, 8192.0], regs[0x0E] >> 3);
                [own.filter(|_| regs[0x0E] & 4 == 0), Some(32768.0).filter(|_| regs[0x0F] & 8 != 0)]
            }
            Kind::Plain => {
                let own = of([1.0, 4096.0, 8192.0, 32768.0], regs[7]);
                [own.filter(|_| regs[7] & 0x10 != 0), None]
            }
            Kind::Timer => {
                let own = of([32768.0, 1024.0, 32.0, 1.0], regs[0x0D]);
                [None, own.filter(|_| regs[0x0D] & 0x80 != 0)]
            }
            Kind::Small(row) if row.first == 4 => {
                let rates = [32768.0, 16384.0, 8192.0, 4096.0, 2048.0, 1024.0, 1.0];
                [None, rates.get(usize::from(regs[1] & 7)).copied()]
            }
            Kind::Small(_) => [None; 2],
        };
        let works = self.goes && self.has_power;
        [0, 1].map(|k| waves[k].filter(|_| works && self.used[ALARM + k]))
    }

    /// Whether the alarm pulls its pin down.
    fn is_alarm(&self) -> bool {
        let regs = &self.regs;
        match self.kind {
            Kind::Exact { .. } => regs[0x0E] & 4 != 0 && regs[0x0E] & regs[0x0F] & 3 != 0,
            Kind::Plain => regs[7] & 0x80 == 0,
            Kind::Timer => regs[1] >> 2 & regs[1] & 3 != 0,
            Kind::Small(_) => false,
        }
    }

    fn show(&mut self, now: f64, out: &mut Vec<Change>) {
        // Low in the first half of a period, so that a second begins as the wave falls.
        let since = now - self.begun + 1e-9;
        let of_wave = |f: f64| (since * 2.0 * f) as u64 & 1 == 0;
        let waves = self.waves();
        let is_dead = self.is_empty;
        let low = [
            waves[0].map_or_else(|| self.is_alarm(), of_wave) && !is_dead,
            waves[1].is_some_and(of_wave) && !is_dead,
        ];
        let mut set = |pin: usize, to: Drive| {
            if self.shown[pin] != to {
                self.shown[pin] = to;
                out.push(Change { pin, to, after: 0.0 });
            }
        };
        let pulls = |is_low: bool| if is_low { Drive::Low } else { Drive::Off };
        set(ALARM, pulls(low[0]));
        // None of these pins drives high.
        set(WAVE, pulls(low[1]));
        if matches!(self.kind, Kind::Exact { .. }) {
            set(RESET, pulls(now < self.resets_until || !self.has_power && !is_dead));
        }
    }
}

impl Registers for Watch {
    fn read(&mut self, now: f64, at: u8) -> u8 {
        let first = self.first();
        if (first..first + 7).contains(&at) {
            return self.shown_time(&self.read)[usize::from(at - first)];
        }
        match (self.kind, at) {
            (Kind::Exact { .. }, 0x11 | 0x12) => {
                let quarters = (self.felt * 4.0).round() as i16;
                (quarters << 6).to_be_bytes()[usize::from(at - 0x11)]
            }
            (Kind::Timer, 0x0F) => {
                self.catch_up(now);
                self.left
            }
            _ => self.regs[usize::from(at)],
        }
    }

    fn write(&mut self, now: f64, at: u8, value: u8) {
        self.catch_up(now);
        let first = self.first();
        if (first..first + 7).contains(&at) {
            if let Kind::Small(Row { hours: Hours::HalfAtFirst, .. }) = self.kind {
                // It has to be told first that its time may be written.
                if self.regs[7] & 0x10 == 0 {
                    return;
                }
                self.regs[7] &= !1;
            }
            return self.set_time(now, at - first, value);
        }
        let own = usize::from(at);
        match (self.kind, at) {
            (Kind::Exact { .. }, 0x0E) => {
                if value & 0x20 != 0 {
                    self.measure();
                }
                self.regs[own] = value & !0x20;
            }
            (Kind::Exact { .. }, 0x0F) => {
                self.regs[own] = value & 8 | self.regs[own] & value & 0x83;
            }
            (Kind::Exact { .. }, 0x11..=0x13) => {}
            (Kind::Exact { has_ram: false }, 0x14..) => {}
            (Kind::Timer, 0) => {
                self.regs[0] = value;
                self.goes = value & 0x20 == 0;
                self.begun = now;
            }
            // Its flags can only be cleared.
            (Kind::Timer, 1) => self.regs[1] = value & 0x13 | self.regs[1] & value & 0x0C,
            (Kind::Timer, 0x0E | 0x0F) => {
                self.regs[own] = value;
                self.left = self.regs[0x0F];
                let runs = self.regs[0x0E] & 0x80 != 0 && self.left > 0;
                self.counts = if runs { now + self.pace() } else { f64::INFINITY };
            }
            (Kind::Timer, 0x10..) => {}
            // These two stand still while told so.
            (Kind::Small(row), 0) if row.first > 2 => {
                self.regs[0] = value;
                if self.goes != (value & 0x20 == 0) {
                    (self.goes, self.begun) = (!self.goes, now);
                }
            }
            _ => self.regs[own] = value,
        }
    }

    fn after(&self, at: u8) -> u8 {
        let last = match self.kind {
            Kind::Exact { has_ram: true } => 0xFF,
            Kind::Exact { has_ram: false } => 0x12,
            Kind::Plain => 0x3F,
            Kind::Timer => 0x0F,
            Kind::Small(_) => 0x3F,
        };
        if at >= last { 0 } else { at + 1 }
    }
}

impl Talks for Watch {
    fn answers(&self, _now: f64, address: u8) -> bool {
        self.has_power && address
            == match self.kind {
                Kind::Timer => 0x51,
                Kind::Small(row) => row.address,
                _ => 0x68,
            }
    }

    fn begins(&mut self, now: f64, _address: u8, reads: bool) {
        self.catch_up(now);
        self.read = self.time;
        self.pointer.begins(reads);
    }

    fn takes(&mut self, now: f64, byte: u8) -> bool {
        let mut pointer = self.pointer;
        pointer.takes(now, byte, self);
        self.pointer = pointer;
        true
    }

    fn gives(&mut self, now: f64) -> u8 {
        let mut pointer = self.pointer;
        let byte = pointer.gives(now, self);
        self.pointer = pointer;
        byte
    }
}

impl Slave for Watch {
    fn power(&mut self, now: f64, is_on: bool) {
        self.catch_up(now);
        self.has_power = is_on;
        if is_on {
            if self.is_empty {
                self.forget(now);
                self.is_empty = false;
            }
            self.resets_until = now + 0.25;
        } else {
            let is_kept = self.has_battery && match self.kind {
                Kind::Small(row) if row.is_told => self.regs[3] & 8 != 0,
                _ => true,
            };
            self.is_empty |= !is_kept;
        }
    }

    fn edge(&mut self, now: f64, pin: usize, is_high: bool, _out: &mut Vec<Change>) {
        if pin == BATTERY {
            self.catch_up(now);
            self.has_battery = is_high;
            self.is_empty |= !is_high && !self.has_power;
        }
    }

    fn wires(&mut self, used: &[bool]) {
        self.used.copy_from_slice(used);
    }

    fn shows(&mut self, now: f64, out: &mut Vec<Change>) {
        self.catch_up(now);
        self.woken = now;
        self.show(now, out);
    }

    fn due(&self) -> f64 {
        if self.is_empty {
            return f64::INFINITY;
        }
        let rate = self.waves().into_iter().flatten().fold(0.0, f64::max);
        let asks = match self.kind {
            Kind::Exact { .. } => self.regs[0x0E] & 4 != 0 && self.regs[0x0E] & 3 != 0,
            Kind::Plain | Kind::Small(_) => false,
            Kind::Timer => self.regs[1] & 3 != 0,
        } && self.used[ALARM];
        let next = self.begun + 1.0;
        let is_held = self.has_power && self.shown[RESET] == Drive::Low;
        let reset = if is_held { self.resets_until } else { f64::INFINITY };
        let wave = if rate > 0.0 { self.next_edge(rate).min(next) } else { f64::INFINITY };
        let tick = if asks && self.goes { next.min(self.counts) } else { f64::INFINITY };
        wave.min(tick).min(reset)
    }

    fn wake(&mut self, now: f64, out: &mut Vec<Change>) {
        self.shows(now, out);
    }

    fn feels(&self) -> Vec<Feel> {
        match self.kind {
            Kind::Exact { .. } => vec![Feel {
                name: word!("Temperature"),
                unit: "°C",
                least: -40.0,
                most: 85.0,
                value: self.warm,
            }],
            _ => Vec::new(),
        }
    }

    fn feel(&mut self, _which: usize, value: f64) {
        self.warm = value;
    }
}

impl Watch {
    /// When the fastest of its waves changes next.
    fn next_edge(&self, rate: f64) -> f64 {
        let since = (self.woken - self.begun).max(0.0) + 1e-9;
        self.begun + ((since * 2.0 * rate).floor() + 1.0) / (2.0 * rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slave::tests::Line;

    #[test]
    fn goes_over_the_end_of_a_leap_february() {
        let mut line = Line::new("DS3231");
        // 23:59:58 on Wednesday, 28 February 2024.
        line.write(0x68, &[0, 0x58, 0x59, 0x23, 3, 0x28, 0x02, 0x24]);
        line.rests(2.5);
        assert_eq!(line.read(0x68, &[0], 7), [0x00, 0x00, 0x00, 4, 0x29, 0x02, 0x24]);
        // At noon in the other way to write hours.
        line.write(0x68, &[0, 0x59, 0x59, 0x51]);
        line.rests(1.5);
        assert_eq!(line.read(0x68, &[2], 1), [0x72]);
    }

    #[test]
    fn rings_and_goes_on_with_its_battery() {
        let mut line = Line::new("DS3231");
        line.edge(BATTERY, true);
        line.write(0x68, &[0, 0, 0, 0]);
        // At second 3 of each minute.
        line.write(0x68, &[7, 0x03, 0x80, 0x80, 0x80]);
        line.write(0x68, &[0x0E, 0x05, 0x00]);
        line.rests(2.8);
        assert_eq!(line.drive(ALARM), Drive::Off);
        line.rests(0.3);
        assert_eq!(line.drive(ALARM), Drive::Low);
        line.write(0x68, &[0x0F, 0x00]);
        assert_eq!(line.drive(ALARM), Drive::Off);
        line.power(false);
        line.rests(10.0);
        line.power(true);
        assert_eq!(line.read(0x68, &[0], 2), [0x13, 0x00]);
    }

    #[test]
    fn beats_at_the_told_pace() {
        let mut line = Line::new("DS1307");
        // It stands still until it is told to go.
        line.rests(2.0);
        assert_eq!(line.read(0x68, &[0], 1), [0x80]);
        line.write(0x68, &[0, 0]);
        line.write(0x68, &[7, 0x11]);
        let changes = line.count(ALARM, 0.1);
        assert!((818..=820).contains(&changes), "{changes}");
        line.write(0x68, &[7, 0x10]);
        assert_eq!(line.count(ALARM, 3.0), 6);
    }

    #[test]
    fn others_have_their_own_order() {
        let mut line = Line::new("PCF85063ATT/AJ");
        line.write(0x51, &[4, 0x59, 0x59, 0x23, 0x31, 4, 0x12, 0x26]);
        line.rests(1.5);
        assert_eq!(line.read(0x51, &[4], 7), [0, 0, 0, 1, 5, 1, 0x27]);
        // Told to stand still.
        line.write(0x51, &[0, 0x20]);
        line.rests(3.0);
        assert_eq!(line.read(0x51, &[4], 1), [0]);
        // This one stands still until it is told to go.
        let mut line = Line::new("MCP7940N");
        line.write(0x6F, &[0, 0x10]);
        line.rests(2.5);
        assert_eq!(line.read(0x6F, &[0], 1), [0x10]);
        line.write(0x6F, &[0, 0x90]);
        line.rests(2.5);
        assert_eq!(line.read(0x6F, &[0], 1), [0x92]);
    }

    #[test]
    fn others_say_that_they_know_no_time() {
        for (name, address, at, mark) in [
            ("PCF85063ATT/AJ", 0x51, 4, 0x80),
            ("PCF8523T", 0x68, 3, 0x80),
            ("ISL1208IB8Z", 0x6F, 7, 1),
            ("RV-3028-C7", 0x52, 0x0E, 1),
            ("DS1337S+", 0x68, 0x0F, 0x80),
        ] {
            let mut line = Line::new(name);
            assert_eq!(line.read(address, &[at], 1)[0] & mark, mark, "{name}");
        }
        // Hours up to 23 need their mark here, and the time may only be written once that is allowed.
        let mut line = Line::new("ISL1208IB8Z");
        line.write(0x6F, &[0, 0x30, 0x59, 0x95]);
        assert_eq!(line.read(0x6F, &[1], 1), [0]);
        line.write(0x6F, &[7, 0x10]);
        line.write(0x6F, &[0, 0x30, 0x59, 0x95]);
        assert_eq!(line.read(0x6F, &[1], 2), [0x59, 0x95]);
        assert_eq!(line.read(0x6F, &[7], 1), [0x10]);
        // This one only uses its battery if it may.
        for (told, kept) in [(0, 0), (8, 0x59)] {
            let mut line = Line::new("MCP7940N");
            line.edge(BATTERY, true);
            line.write(0x6F, &[0, 0x80, 0x59, 0x12, told | 2]);
            assert_eq!(line.read(0x6F, &[3], 1), [0x20 | told | 2]);
            line.power(false);
            line.rests(1.0);
            line.power(true);
            assert_eq!(line.read(0x6F, &[1], 1), [kept]);
        }
    }

    #[test]
    fn counts_down() {
        let mut line = Line::new("PCF8563");
        line.write(0x51, &[1, 0x01]);
        line.write(0x51, &[0x0F, 32]);
        line.write(0x51, &[0x0E, 0x81]);
        line.rests(0.45);
        assert_eq!(line.drive(ALARM), Drive::Off);
        line.rests(0.1);
        assert_eq!(line.drive(ALARM), Drive::Low);
    }
}
