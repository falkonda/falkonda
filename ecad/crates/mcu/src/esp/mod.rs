//! An ESP32 with a RISC-V processor, the ESP32-C6 or the ESP32-C3: its processor, its memory, and the parts around it. It begins like the real one, with the
//! program that Espressif has burnt in, which then loads the one from the flash.
//!
//! Like the [`Avr`](crate::Avr) it runs ahead of the circuit until one of its pins changes or it has to
//! know a voltage. A copy of it to go back to is small: see [`Esp::keep`].

mod core;
mod cores;
pub mod image;
mod legs;
mod looks;
pub(crate) mod memory;
pub mod model;
mod ops;
mod parts;
mod space;
pub mod xtensa;

use cores::{Codes, Cores};
use crate::meter::{Phase, Spent};
use crate::{Ask, Told, Firmware, Message, Pin, Stop, Tones};
pub use legs::{Pad, first_channel, numbered, pad_of};
pub(crate) use memory::Memory;
pub use parts::air::Frame;
use parts::sleep::Sleep;
use parts::{HZ, Parts, reset};
use model::Model;
use space::{ROWS, Space, Table};
use std::sync::Arc;

/// A kind of chip, or a module with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EspKind {
    pub name: &'static str,
    pub model: Model,
    /// Bytes of its flash, if the name tells. Otherwise it is as large as the program needs.
    pub flash: Option<usize>,
    /// Bytes of the memory beside it (PSRAM), if the name tells of one.
    pub beside: usize,
}

impl EspKind {
    /// By what a part is called, in capitals: `ESP32-C6-WROOM-1-N8`.
    pub fn of(names: &str) -> Option<EspKind> {
        let word = names.split_whitespace().find(|w| w.contains("ESP32"))?;
        let (_, rest) = word.split_once("ESP32")?;
        let rest = rest.trim_start_matches(['-', '_']);
        let models = [("C6", Model::C6), ("C3", Model::C3), ("H2", Model::H2), ("S3", Model::S3), ("S2", Model::S2), ("", Model::First)];
        let (model, rest) = models.iter().find_map(|(n, m)| Some((*m, rest.strip_prefix(n)?)))?;
        // The C61 is another one, and so is the P4. The one with the single processor is an S0WD.
        let mut letters = rest.chars();
        let is_other = match (letters.next(), letters.next()) {
            (Some('0'..='9'), _) => true,
            (Some('C' | 'E' | 'H' | 'P' | 'S'), Some('1'..='9')) => model == Model::First,
            _ => false,
        };
        if is_other {
            return None;
        }
        let size = |w: &str| {
            let w = w.strip_prefix('F').unwrap_or(w);
            let digits: String =
                w.strip_prefix(['N', 'H'])?.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok().filter(|n| [2, 4, 8, 16, 32].contains(n))
        };
        let is = |w: &str| rest.contains(w);
        // Those with the flash in their case.
        let own = || (model == Model::First && (is("U4WD") || is("PICO"))).then_some(if is("V3-02") || is("MINI-02") { 8 } else { 4 });
        let flash = rest.split(['-', '_']).find_map(size).or_else(own).map(|n: usize| n << 20);
        // `N16R8`, `R2` or `FH4R2`, with the megabytes behind the R.
        let beside = |w: &str| {
            let (before, w) = w.split_once('R')?;
            let is_size = |b: &str| b.is_empty() || b.starts_with(['N', 'H', 'F']) && b.ends_with(|c: char| c.is_ascii_digit());
            let digits: String = w.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok().filter(|n| is_size(before) && [2, 4, 8, 16, 32].contains(n))
        };
        let told = rest.split(['-', '_']).find_map(beside);
        let beside = match model {
            Model::S3 => told.unwrap_or(0),
            // The one with memory in its case, two modules with the same, and the large module, which always has some.
            Model::S2 => told.unwrap_or(if is("WROVER") { 2 } else { 0 }),
            Model::First if is("R2") || is("V3-02") || is("MINI-02") => 2,
            Model::First if is("WROVER") => told.unwrap_or(8),
            _ => 0,
        };
        // The memory beside it is a part of the name, as its maker has it.
        let name = match beside {
            0 if model == Model::First && (is("S0WD") || is("SOLO")) => "ESP32-S0WD",
            0 => model.name(),
            ..=2 if model == Model::First => "ESP32-D0WDR2",
            _ if model == Model::First => "ESP32-WROVER",
            _ if model == Model::S2 => "ESP32-S2R2",
            ..=4 => "ESP32-S3R2",
            ..=8 => "ESP32-S3R8",
            _ => "ESP32-S3R16",
        };
        Some(EspKind { name, model, flash, beside: beside << 20 })
    }
}

/// What [`Esp::keep`] gives.
#[derive(Clone, Debug)]
pub struct EspKept {
    /// The moment, for each of the memories.
    at: [u64; 5],
    cores: Cores,
    parts: Parts,
    table: Table,
    page: u32,
    probe: crate::Probe,
}

/// A processor with its program and its parts.
#[derive(Clone, Debug)]
pub struct Esp {
    cores: Cores,
    codes: Codes,
    space: Space,
    parts: Parts,
    /// The frequency of its quartz. Everything runs faster or slower with it.
    quartz: f64,
    /// What a debugger has asked for.
    pub probe: crate::Probe,
}

impl Esp {
    /// `flash` is all that is in the flash, from its first byte on.
    pub fn new(model: Model, flash: &[u8], size: usize, quartz: f64) -> Esp {
        let mut memory = Memory::new(size, 0xFF);
        memory.put(0, flash);
        let (burnt, map) = (model.burnt(), model.map());
        let mut esp = Esp {
            cores: Cores::new(model, 0, (HZ as f64 / model.speeds().quartz) as u32),
            codes: Codes::default(),
            space: Space::new(map, burnt.rom.clone(), memory),
            parts: Parts::new(burnt.resets.clone(), burnt.front),
            quartz,
            probe: crate::Probe::default(),
        };
        if model == Model::First {
            // Its table is for the memory beside it, too, which has smaller pages.
            esp.space.page = 15;
        }
        esp.reset(reset::POWER);
        esp
    }

    /// Puts a program in, in any form in which the tools write it.
    pub fn start(firmware: &Firmware, kind: EspKind, quartz: f64) -> Result<Esp, String> {
        // What is there without a program is about as large as the smallest flash.
        let wants =
            firmware.beside.iter().chain(&firmware.pieces).map(|p| p.0 as usize + p.1.len());
        let wants = if firmware.machine.is_some() { 0 } else { wants.max().unwrap_or(0) };
        let size = kind.flash.unwrap_or_else(|| wants.next_power_of_two().clamp(4 << 20, 16 << 20));
        let flash = image::image(firmware, &kind.model.files(), size)?;
        let mut esp = Esp::new(kind.model, &flash, size, quartz);
        esp.space.beside = Memory::new(kind.beside, 0);
        if kind.model == Model::First {
            // Which case it comes in is burnt in, and whether it has a single processor.
            esp.parts.burn_case(if kind.name == "ESP32-D0WDR2" { 7 } else { 1 }, kind.name == "ESP32-S0WD");
        }
        Ok(esp)
    }

    /// One without any program.
    pub fn empty(kind: EspKind, quartz: Option<f64>) -> Esp {
        Esp::new(kind.model, &[], kind.flash.unwrap_or(4 << 20), quartz.unwrap_or(kind.model.quartz()))
    }

    /// What goes into the flash of a real chip for a program: the same that starts here, in pieces. Where nothing is
    /// for at least a page of 4096 bytes, there is no piece, so that what the last program kept there stays.
    pub fn for_flash(firmware: &Firmware, kind: EspKind) -> Result<Vec<(u32, Vec<u8>)>, String> {
        const PAGE: usize = 0x1000;
        let size = kind.flash.unwrap_or(4 << 20);
        let flash = image::image(firmware, &kind.model.files(), size)?;
        let mut out: Vec<(u32, Vec<u8>)> = Vec::new();
        for (k, page) in flash.chunks(PAGE).enumerate().filter(|(_, p)| p.iter().any(|b| *b != 0xFF)) {
            match out.last_mut() {
                Some((at, last)) if *at as usize + last.len() == k * PAGE => last.extend(page),
                _ => out.push(((k * PAGE) as u32, page.to_vec())),
            }
        }
        Ok(out)
    }

    fn memories(&mut self) -> [&mut Memory; 5] {
        let s = &mut self.space;
        [&mut s.ram, &mut s.low, &mut s.flash, &mut s.beside, self.parts.memory()]
    }

    /// How it is now. The large memories go back by themselves.
    pub fn keep(&mut self) -> EspKept {
        EspKept {
            at: self.memories().map(Memory::keep),
            cores: self.cores.clone(),
            parts: self.parts.light(),
            table: self.space.table,
            page: self.space.page,
            probe: self.probe.clone(),
        }
    }

    pub fn go_back(&mut self, kept: &EspKept) {
        for (m, at) in self.memories().into_iter().zip(kept.at) {
            m.go_back(at);
        }
        self.parts.go_back(&kept.parts);
        self.cores.clone_from(&kept.cores);
        self.space.other_table |= self.space.table != kept.table || self.space.page != kept.page;
        self.space.table = kept.table;
        self.space.page = kept.page;
        self.probe.clone_from(&kept.probe);
    }

    /// Nobody goes back to before this moment any more.
    pub fn forget(&mut self, before: &EspKept) {
        for (m, at) in self.memories().into_iter().zip(before.at) {
            m.forget(at);
        }
    }

    /// Begins again. The time goes on.
    fn reset(&mut self, why: u32) {
        let now = self.moment();
        self.parts.reset(why, now);
        self.space.table = [0; ROWS];
        self.space.other_table = true;
        if why == reset::POWER {
            for m in [&mut self.space.ram, &mut self.space.low] {
                let size = m.len();
                m.fill(0, size, 0);
            }
        }
        self.cores = Cores::new(self.parts.model(), now, self.parts.step);
    }

    /// Forgets all but what stays on, and begins anew when it wakes.
    fn reset_for_sleep(&mut self) {
        self.reset(reset::DEEP_SLEEP);
        self.parts.rest.sleep = Sleep::Deep;
        let size = self.space.ram.len();
        self.space.ram.fill(0, size, 0);
    }

    /// Begins again, after it had no power or was held in reset.
    pub fn restart(&mut self) {
        self.reset(reset::POWER);
        // The board has to hear about each pin again.
        self.parts.stop = Some(Stop::Pins);
        self.parts.changed = self.moment();
    }

    /// The latest moment that a processor has seen the parts at.
    fn moment(&self) -> u64 {
        self.cores.now().max(self.parts.latest)
    }

    /// Ticks of the processor at a moment, by its own quartz and without those that it slept.
    fn ticks(&self, seconds: f64) -> u64 {
        ((seconds * self.speed() + 0.5).max(0.0) as u64).saturating_sub(self.parts.rest.slept)
    }

    fn speed(&self) -> f64 {
        HZ as f64 * self.quartz / self.parts.speeds().quartz
    }

    pub fn now(&self) -> f64 {
        (self.cores.now() + self.parts.rest.slept) as f64 / self.speed()
    }

    pub fn changed(&self) -> f64 {
        (self.parts.changed + self.parts.rest.slept) as f64 / self.speed()
    }

    /// How often the program has erased places of its flash.
    pub fn worn(&self) -> &crate::Worn {
        &self.parts.flash.worn
    }

    pub fn hz(&self) -> f64 {
        self.speed() / f64::from(self.cores.step())
    }

    pub fn place(&self) -> u32 {
        self.cores.pc()
    }

    /// It waits for a new program over a cable, as GPIO9 (GPIO0 in the ESP32-S3, S2 and the first one) was low when it started.
    pub fn waits(&self) -> bool {
        self.parts.is_for_download()
    }

    /// Runs until a moment, or until the world around it has to know something.
    pub fn run(&mut self, until: f64) -> Stop {
        loop {
            let last = self.ticks(until);
            if let Some(stop) = self.parts.stop.take() {
                return stop;
            }
            self.parts.is_urgent = false;
            if std::mem::take(&mut self.parts.hunger.is_new) && self.weigh() {
                return Stop::Power;
            }
            if let Some(why) = self.parts.wants_reset.take() {
                self.reset(why);
                continue;
            }
            if self.parts.rest.sleep == Sleep::Soon {
                if self.parts.fall_asleep() {
                    self.reset_for_sleep();
                } else {
                    self.parts.see_pins(self.cores.now());
                }
                self.parts.hunger.is_new = true;
                continue;
            }
            if self.parts.is_asleep() {
                if self.parts.wakes_up() {
                    self.parts.see_pins(self.cores.now());
                    self.parts.hunger.is_new = true;
                    continue;
                }
                let left = self.ticks(until).saturating_sub(self.cores.now());
                if left == 0 {
                    return Stop::Time;
                }
                self.parts.pass(left.min(self.parts.until_ring(self.cores.now())), self.cores.now());
                continue;
            }
            if self.parts.next <= self.cores.now().min(last) {
                // At its own moment, also if an instruction ran a little past it. What comes only after
                // the end waits, as others may change a level before.
                self.parts.look(self.parts.next, &mut self.space);
                continue;
            }
            if self.cores.now() >= last {
                return Stop::Time;
            }
            if self.cores.go(&mut self.codes, &mut self.space, &mut self.parts, &mut self.probe, last) {
                return Stop::Halt;
            }
        }
    }

    /// Looks anew at how much current it takes. Whether that has changed much.
    fn weigh(&mut self) -> bool {
        let need = self.parts.need();
        let (now, waited) = (self.now(), self.waited());
        self.parts.hunger.meter.change(now, waited, need)
    }

    fn waited(&self) -> f64 {
        self.parts.hunger.waited as f64 / self.speed()
    }

    /// The charge that it has taken since its first start, in ampere seconds, and its current now.
    pub fn charge(&mut self) -> (f64, f64) {
        self.weigh();
        let need = self.parts.hunger.meter.need;
        let amps = if self.cores.sleeps() { need.waits } else { need.works };
        (self.parts.hunger.meter.charge(self.now(), self.waited()), amps)
    }

    /// The same by what it was at.
    pub fn spent(&mut self) -> Spent {
        self.weigh();
        self.parts.hunger.meter.spent(self.now(), self.waited())
    }

    pub fn phase(&mut self) -> Phase {
        self.weigh();
        let sleeps = self.cores.sleeps();
        self.parts.hunger.meter.phase(sleeps)
    }

    /// Whether nearly all of it is off until something wakes it.
    pub fn is_asleep(&self) -> bool {
        self.parts.is_asleep()
    }

    pub fn watch(&mut self, pins: u128) {
        self.parts.watch(pins, self.moment());
    }

    pub fn set_level(&mut self, pin: usize, level: bool) {
        self.parts.set_level(pin, level, self.moment());
    }

    /// Answers [`Stop::Sample`]: the voltage as a part of what it is compared with.
    pub fn give(&mut self, part: f64) {
        self.parts.give(part, self.moment(), &mut self.space);
    }

    /// What [`Stop::Bytes`] is about.
    pub fn message(&self) -> Option<Message> {
        self.parts.message(self.speed())
    }

    /// Those on the wires took it at once, and gave this back.
    pub fn reply(&mut self, answers: &[Option<u8>]) {
        self.parts.reply(answers, self.moment());
    }

    /// What [`Stop::Tones`] is about.
    pub fn tones(&self) -> Option<Tones> {
        self.parts.tones(self.speed())
    }

    pub fn tones_are_taken(&mut self) {
        self.parts.tones_are_taken(self.moment());
    }

    pub fn pin(&self, pin: usize) -> Pin {
        self.parts.pin(pin)
    }

    pub fn said(&mut self) -> Vec<u8> {
        self.parts.take_said()
    }

    pub fn hear(&mut self, bytes: &[u8]) {
        self.parts.stir(0);
        self.parts.hear(bytes, self.moment());
    }

    /// The frames that it sent since the last time.
    pub fn sent(&mut self) -> Vec<Frame> {
        let mut all = self.parts.take_sent();
        for frame in &mut all {
            frame.at =
                frame.at * HZ as f64 / self.speed() + self.parts.rest.slept as f64 / self.speed();
        }
        all
    }

    /// A frame is on its way to it.
    pub fn catch(&mut self, mut frame: Frame) {
        frame.at = frame.at * self.speed() / HZ as f64 - self.parts.rest.slept as f64 / HZ as f64;
        self.parts.catch(frame, self.moment());
    }

    /// Says who is near, as each one confirms the frames that are for it.
    pub fn meet(&mut self, near: Arc<[[u8; 6]]>) {
        self.parts.meet(near);
    }

    pub fn is_on_air(&self) -> bool {
        self.parts.is_on_air()
    }

    /// Whether it uses Bluetooth, or did since it began.
    pub fn is_near(&self) -> bool {
        self.parts.blue.is_used
    }

    /// Whether its program looks for others over Bluetooth, or did since it began.
    pub fn has_looked(&self) -> bool {
        self.parts.blue.has_looked
    }

    /// The long numbers of services and values that are written in its program, as 8-4-4-4-12 digits.
    pub fn numbers(&self) -> Vec<String> {
        const LEN: usize = 36;
        /// The one of web sockets (RFC 6455) is in many programs, too, MicroPython among them.
        const SOCKETS: &str = "258eafa5-e914-47da-95ca-c5ab0dc85b11";
        let is_it = |w: &[u8]| {
            w.iter().enumerate().all(|(k, b)| if matches!(k, 8 | 13 | 18 | 23) { *b == b'-' } else { b.is_ascii_hexdigit() })
        };
        let mut out: Vec<String> = Vec::new();
        let flash = &self.space.flash.bytes;
        for k in (0..flash.len().saturating_sub(LEN)).filter(|k| flash[k + 8] == b'-') {
            let word = &flash[k..k + LEN];
            if is_it(word) && !flash[k + LEN].is_ascii_hexdigit() {
                let word = String::from_utf8_lossy(word).to_lowercase();
                if word != SOCKETS && !out.contains(&word) {
                    out.push(word);
                }
            }
        }
        out
    }

    /// Somebody near is asked to do something over Bluetooth.
    pub fn ask_near(&mut self, ask: Ask) {
        let blue = &mut self.parts.blue;
        match ask {
            Ask::Near(shown) => blue.neighbours.shown = shown,
            Ask::Answer(who, message) => blue.neighbours.answer(who, &message),
            Ask::Drop(who) => blue.neighbours.leave(who),
            ask => blue.central.ask(ask),
        }
    }

    /// What came over Bluetooth since the last time.
    pub fn take_near(&mut self) -> Vec<Told> {
        let now = self.moment() / (HZ / 1_000_000);
        let blue = &mut self.parts.blue;
        blue.central.look(now);
        blue.neighbours.look(now);
        let did = blue.neighbours.take_did().into_iter().map(|(who, did)| Told::Did(who, did));
        blue.central.take_told().into_iter().chain(did).collect()
    }

    /// Which one of several on a board it is, so that each has an address of its own on the air.
    pub fn be_one_of(&mut self, number: u32) {
        self.parts.be_one_of(number);
    }

    /// Words in the memory of the chip that may be the password of a network with this name.
    pub fn passwords(&self, name: &[u8]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let is_shown = |b: &u8| (0x20..0x7F).contains(b);
        for memory in [&self.space.ram, &self.space.low] {
            let all = &memory.bytes;
            for at in places(all, name) {
                // Programs hand over 32 bytes with the name, then the password.
                let Some(rest) = all.get(at + 32..at + 96) else { continue };
                let len = rest.iter().position(|b| !is_shown(b)).unwrap_or(64);
                let is_whole = rest.get(len).is_none_or(|b| *b == 0);
                let is_alone = all[at + name.len()..at + 32].iter().all(|b| *b == 0);
                let word = String::from_utf8_lossy(&rest[..len]).into_owned();
                if (8..64).contains(&len) && is_whole && is_alone && !out.contains(&word) {
                    out.push(word);
                }
            }
        }
        out
    }

    /// What the program has turned on that isn't simulated.
    pub fn misses(&self) -> Vec<&'static str> {
        self.parts.misses()
    }

    /// The registers of the processor, to look for mistakes.
    pub fn state(&self) -> String {
        self.cores.state()
    }
}

fn places<'a>(all: &'a [u8], word: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    let is_it = move |k: &usize| !word.is_empty() && all[*k..].starts_with(word);
    (0..all.len()).filter(is_it)
}
