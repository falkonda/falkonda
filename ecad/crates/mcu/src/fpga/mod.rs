//! An FPGA on a board. It reads its design from the flash beside it, as the real one does, and then runs it.

mod beside;
mod glow;
mod line;

use crate::{Firmware, Message, Pin, Stop, Worn};
use ecad_fpga::design::Net;
use ecad_fpga::ice40::bits::{self, Found, Read, Scan};
use ecad_fpga::ice40::{self, Loads, Part};
use ecad_fpga::run::{self, Machine, SECOND};
use ecad_fpga::simplify::simplify;
use ecad_fpga::words::Plan;
pub use beside::beside;
use glow::Glow;
use line::Line;
use std::collections::HashMap;
use std::sync::Arc;

/// How many bytes it asks the flash for at once.
const PIECE: usize = 64;
/// What it says to the flash: wake up, read, and sleep.
const WAKE: u8 = 0xAB;
const FETCH: u8 = 0x0B;
const SLEEP: u8 = 0xB9;
/// So long the flash gets to wake up, in seconds.
const WAKES: f64 = 10e-6;
/// Clocks behind the design until its pins do what it says.
const LAST: u32 = 49;
/// The clock with which it reads, by what the design asks for, in hertz: for the iCE40 UltraPlus and its like the
/// typical ones of their data sheet, table 4.24, and for the older ones from memory.
const SPEEDS: [[f64; 3]; 2] = [[7.5e6, 24e6, 40e6], [12e6, 33e6, 53e6]];

/// A design that is ready to run, and where its pins are.
#[derive(Debug)]
struct Made {
    plan: Arc<Plan>,
    pins: Vec<Joined>,
    lacks: Vec<&'static str>,
}

/// A pin that the design uses.
#[derive(Clone, Copy, Debug)]
struct Joined {
    pin: usize,
    level: Option<Net>,
    /// The same pin and the other one of a pair: the level is that of the first against the second.
    against: Option<usize>,
    out: Net,
    drives: Net,
    rest: Pin,
    is_open: bool,
    sinks: Option<f64>,
}

impl Joined {
    fn does(&self, machine: &Machine) -> Pin {
        match (machine.level(self.drives), machine.level(self.out)) {
            (false, _) => self.rest,
            (true, true) if self.is_open || self.sinks.is_some() => self.rest,
            (true, true) => Pin::High,
            (true, false) => Pin::Low,
        }
    }
}

/// Where it is on its way to run.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    /// Looks at its pin for the chip select, which says who leads.
    Begins,
    /// Selects the flash and wakes it, or reads from there on.
    Wakes,
    Rests(f64),
    Asks,
    Reads,
    /// Puts the flash to sleep.
    Sleeps,
    /// Somebody else sends the design, bit by bit.
    Listens,
    Ends,
    Runs,
    /// It has no design, and why.
    Lost(&'static str),
}

/// Bytes on their way to the flash.
#[derive(Clone, Copy, Debug)]
struct Sends {
    bytes: [u8; 5],
    count: usize,
    /// Bits that are through, and whether the clock is low in the next one.
    bit: usize,
    is_low: bool,
    came: u8,
    /// The chips at the wires were asked whether they take it at once.
    was_asked: bool,
    began: f64,
}

/// All but the machine and the bytes from the flash, which only grow.
#[derive(Clone, Debug)]
struct State {
    phase: Phase,
    now: f64,
    /// When its pins changed last, as others see it.
    changed: f64,
    sends: Option<Sends>,
    /// Nothing moves until then, so that the select is there before the clock and stays behind it.
    rests: f64,
    /// Where in the flash it reads, and with which clock.
    from: u32,
    scan: Scan,
    speed: u8,
    /// The moment at which its clocks began, and which of the machines runs.
    born: f64,
    which: u64,
    levels: Vec<bool>,
    pins: Vec<Pin>,
    line: Option<Line>,
    /// Pins with nothing but a lamp.
    glows: Vec<Glow>,
    /// Bits that came from somebody who leads.
    bits: u32,
}

/// How it was at a moment.
#[derive(Clone, Debug)]
pub struct FpgaKept {
    state: State,
    read: usize,
    machine: Option<run::Kept>,
}

#[derive(Clone, Debug)]
pub struct Fpga {
    part: Part,
    loads: Option<Loads>,
    /// The design and what belongs to it, as it lies in the flash.
    file: Arc<Vec<u8>>,
    /// No flash is at its pins, so the design goes straight in.
    is_direct: bool,
    /// Clocks that come in from outside, by their pins.
    beats: Vec<(usize, f64)>,
    watched: Vec<bool>,
    state: State,
    read: Vec<u8>,
    made: Option<Arc<Made>>,
    /// Those that were built, by their bytes.
    built: HashMap<Vec<u8>, Result<Arc<Made>, &'static str>>,
    /// The last one runs. The others are there as long as somebody may go back to them.
    machines: Vec<(u64, Machine)>,
    worn: Worn,
}

/// Whether plain bytes are a design for an FPGA, by their beginning.
pub fn is_design(bytes: &[u8]) -> bool {
    bits::begin(&bytes[..bytes.len().min(1 << 12)]).is_some()
}

/// The chips as a design names them.
fn usual(die: ice40::Die) -> &'static str {
    match die {
        ice40::Die::D384 => "iCE40LP384",
        ice40::Die::D1k => "iCE40HX1K or LP1K",
        ice40::Die::D8k => "iCE40HX8K, LP8K, HX4K or LP4K",
        ice40::Die::D5k => "iCE40UP5K",
        ice40::Die::U4k => "iCE5LP4K",
        ice40::Die::Lm4k => "iCE5LM4K",
    }
}

fn build(part: Part, design: &[u8]) -> Result<Arc<Made>, &'static str> {
    let bits = match bits::read(design) {
        Read::Done(bits) => bits,
        Read::Bad(why) => return Err(why),
        _ => return Err("its design has no end"),
    };
    if bits.die != part.die {
        return Err("the design in its flash is for another chip");
    }
    let design = ice40::build(ice40::Chip::of(bits.die), &bits);
    let keep: Vec<Net> = design.pads.iter().flat_map(|p| [p.out, p.drives]).collect();
    let lacks = design.lacks.clone();
    let plan = Arc::new(Plan::new(simplify(design, &keep)));
    let names = part.pins();
    let place = |pad: usize| names.iter().position(|n| n.1 == pad);
    let pins = plan.simple.design.pads.iter().filter_map(|p| {
        let rest = match (p.pulls_up, p.pulls_down) {
            (Some(_), _) => Pin::Up,
            (_, Some(_)) => Pin::Down,
            _ => Pin::Free,
        };
        let against = p.against.and_then(place);
        Some(Joined { pin: place(p.pad)?, level: p.level, against, out: p.out, drives: p.drives, rest, is_open: p.is_open, sinks: p.sinks })
    });
    Ok(Arc::new(Made { pins: pins.collect(), lacks, plan }))
}

impl Fpga {
    pub fn start(firmware: &Firmware, part: Part) -> Result<Fpga, String> {
        let name = part.name;
        if firmware.machine.is_some() {
            return Err(format!("This is a program for a processor, and {name} needs the bitstream of a design."));
        }
        let mut file = firmware.image(0, 1 << 25);
        for (at, bytes) in &firmware.beside {
            let end = *at as usize + bytes.len();
            if file.len() < end {
                file.resize(end, 0xFF);
            }
            file[*at as usize..end].copy_from_slice(bytes);
        }
        match bits::read(&file) {
            _ if !is_design(&file) => return Err(format!("This file is no bitstream for {name}.")),
            Read::Done(bits) if bits.die != part.die => {
                return Err(format!("This bitstream is for {}, and the board has {name}.", usual(bits.die)));
            }
            Read::Bad(why) => return Err(format!("The bitstream can't be used: {why}.")),
            Read::More => return Err("The bitstream has no end, so a part of the file is missing.".to_owned()),
            _ => {}
        }
        let count = part.pins().len();
        let state = State {
            phase: Phase::Begins,
            now: 0.0,
            changed: 0.0,
            sends: None,
            rests: 0.0,
            from: 0,
            scan: Scan::default(),
            speed: 0,
            born: 0.0,
            which: 0,
            levels: vec![true; count + 1],
            pins: vec![Pin::Up; count + 1],
            line: None,
            glows: Vec::new(),
            bits: 0,
        };
        let mut out = Fpga {
            part,
            loads: part.loads(),
            file: Arc::new(file),
            is_direct: true,
            beats: Vec::new(),
            watched: vec![false; count + 1],
            state,
            read: Vec::new(),
            made: None,
            built: HashMap::new(),
            machines: Vec::new(),
            worn: Worn::default(),
        };
        out.restart();
        Ok(out)
    }

    /// The pins over which it reads, by clock, data out, data in and chip select.
    pub fn loads(&self) -> Option<[usize; 4]> {
        self.loads.map(|l| [l.clock, l.out, l.into, l.select])
    }

    /// What belongs into the flash beside it.
    pub fn file(&self) -> Arc<Vec<u8>> {
        self.file.clone()
    }

    /// The flash at its pins has the design now.
    pub fn has_flash(&mut self) {
        self.is_direct = false;
    }

    pub fn is_direct(&self) -> bool {
        self.is_direct
    }

    /// Clocks that come in at pins all the time.
    pub fn beat(&mut self, beats: &[(usize, f64)]) {
        self.beats = beats.to_vec();
    }

    /// Pins with nothing but a lamp, and whether that is lit when they are high.
    pub fn lamps(&mut self, all: &[(usize, bool)]) {
        let new = |&(pin, is_high): &(usize, bool)| Glow::new(pin, if is_high { Pin::High } else { Pin::Low });
        self.state.glows = all.iter().map(new).collect();
    }

    /// Where a computer is joined to its serial line: the pin where the design talks, and where it listens.
    pub fn talks(&mut self, out: usize, into: usize) {
        self.state.line = Some(Line::new(out, into));
        self.state.levels[into] = true;
    }

    /// Lets the chip begin, after power came or its reset pin was let go.
    pub fn restart(&mut self) {
        self.begin(0);
        self.state.phase = Phase::Begins;
    }

    /// Reads a design from a place on.
    fn begin(&mut self, from: u32) {
        let own = &mut self.state;
        (own.from, own.scan, own.speed, own.bits) = (from, Scan::default(), 0, 0);
        (own.phase, own.sends, own.rests) = (Phase::Wakes, None, 0.0);
        self.read.clear();
        self.made = None;
        own.pins.fill(Pin::Up);
        if let Some(done) = own.pins.last_mut() {
            *done = Pin::Low;
        }
        if let Some(line) = &mut own.line {
            line.rest();
            // The line to the design is high while nobody types.
            own.levels[line.into] = true;
        }
        own.glows.iter_mut().for_each(Glow::rest);
        own.changed = own.now;
    }

    pub fn now(&self) -> f64 {
        self.state.now
    }

    pub fn changed(&self) -> f64 {
        self.state.changed
    }

    /// From a clock at a pin to the change at another one, in seconds: the sum of what IceStorm's tables give for the
    /// usual way, in the middle between quick and slow chips.
    fn delay(&self) -> f64 {
        match self.part.die {
            ice40::Die::D5k | ice40::Die::U4k => 10e-9,
            _ if self.part.name.contains("LP") => 8e-9,
            _ => 6.5e-9,
        }
    }

    /// Seconds from power or reset until it looks for its design.
    pub fn wait(part: Part) -> f64 {
        match part.die {
            ice40::Die::D384 | ice40::Die::D1k => 800e-6,
            _ => 1200e-6,
        }
    }

    fn bit(&self) -> f64 {
        1.0 / self.speed(self.state.speed)
    }

    fn speed(&self, asked: u8) -> f64 {
        let is_new = matches!(self.part.die, ice40::Die::D5k | ice40::Die::U4k | ice40::Die::Lm4k);
        SPEEDS[usize::from(is_new)][usize::from(asked.min(2))]
    }

    fn put(&mut self, pin: usize, to: Pin) {
        self.state.pins[pin] = to;
    }

    fn is_high(&self, pin: usize) -> bool {
        self.state.levels[pin]
    }

    /// Runs until a moment, or until the world around it has to know something.
    pub fn run(&mut self, until: f64) -> Stop {
        loop {
            if self.state.phase == Phase::Runs {
                if let Some(stop) = self.go_on(until) {
                    return stop;
                }
                continue;
            }
            if self.state.now >= until {
                return Stop::Time;
            }
            if let Some(stop) = self.load(until) {
                return stop;
            }
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        let mut own = [0; 5];
        let count = bytes.len();
        own[..count.min(5)].copy_from_slice(&bytes[..count.min(5)]);
        let began = self.state.now + self.bit();
        self.state.rests = began;
        self.state.sends = Some(Sends { bytes: own, count, bit: 0, is_low: false, came: 0, was_asked: false, began });
    }

    fn pins(&mut self) -> Option<Stop> {
        self.state.changed = self.state.now;
        Some(Stop::Pins)
    }

    /// One step on the way to its design.
    fn load(&mut self, until: f64) -> Option<Stop> {
        if self.state.rests > self.state.now {
            if self.state.rests > until {
                return self.pass(until);
            }
            self.state.now = self.state.rests;
        }
        if self.state.sends.is_some() {
            return self.clock_out(until);
        }
        let Some(loads) = self.loads.filter(|_| !self.is_direct) else {
            return match self.state.phase {
                Phase::Lost(_) => self.pass(until),
                _ => self.straight(),
            };
        };
        match self.state.phase {
            Phase::Begins if !self.is_high(loads.select) => self.state.phase = Phase::Listens,
            Phase::Begins => self.state.phase = Phase::Wakes,
            Phase::Wakes => {
                self.put(loads.select, Pin::Low);
                self.put(loads.clock, Pin::High);
                self.put(loads.out, Pin::High);
                self.send(&[WAKE]);
                self.state.phase = Phase::Rests(0.0);
                return self.pins();
            }
            Phase::Rests(0.0) => {
                self.put(loads.select, Pin::High);
                self.state.phase = Phase::Rests(self.state.now + WAKES);
                return self.pins();
            }
            Phase::Rests(end) if end > until => return self.pass(until),
            Phase::Rests(end) => {
                self.state.now = end.max(self.state.now);
                self.state.phase = Phase::Asks;
            }
            Phase::Asks => {
                self.put(loads.select, Pin::Low);
                let [_, a, b, c] = self.state.from.to_be_bytes();
                self.send(&[FETCH, a, b, c, 0]);
                self.state.phase = Phase::Reads;
                return self.pins();
            }
            Phase::Reads => match self.state.scan.go_on(&self.read) {
                Found::More => {
                    self.state.speed = self.state.scan.speed;
                    let began = self.state.now;
                    let bytes = [0xFF; 5];
                    self.state.sends = Some(Sends { bytes, count: PIECE, bit: 0, is_low: false, came: 0, was_asked: false, began });
                }
                Found::Nothing => {
                    self.state.phase = Phase::Lost("there is no design in its flash");
                    self.put(loads.select, Pin::High);
                    return self.pins();
                }
                Found::Enough => {
                    self.put(loads.select, Pin::High);
                    match bits::read(&self.read) {
                        Read::Goes(from) => {
                            self.read.clear();
                            (self.state.from, self.state.scan) = (from, Scan::default());
                            self.state.phase = Phase::Asks;
                        }
                        Read::Done(bits) if bits.keeps_flash_awake => self.state.phase = Phase::Ends,
                        Read::Done(_) => self.state.phase = Phase::Sleeps,
                        Read::Bad(why) => self.state.phase = Phase::Lost(why),
                        Read::More => self.state.phase = Phase::Lost("its design has no end"),
                    }
                    self.state.now += self.bit();
                    return self.pins();
                }
            },
            Phase::Sleeps => {
                self.put(loads.select, Pin::Low);
                self.send(&[SLEEP]);
                self.state.phase = Phase::Ends;
                return self.pins();
            }
            Phase::Ends => {
                self.state.now += f64::from(LAST) * self.bit();
                return self.wake_up();
            }
            Phase::Listens | Phase::Lost(_) | Phase::Runs => return self.pass(until),
        }
        None
    }

    fn pass(&mut self, until: f64) -> Option<Stop> {
        self.state.now = until;
        Some(Stop::Time)
    }

    /// The design goes in without a flash, in the time that a programmer takes at least.
    fn straight(&mut self) -> Option<Stop> {
        let from = (self.state.from as usize).min(self.file.len());
        let mut scan = Scan::default();
        let (found, read) = (scan.go_on(&self.file[from..]), bits::read(&self.file[from..]));
        match (found, read) {
            (Found::Enough, Read::Goes(next)) if next != self.state.from => self.state.from = next,
            (Found::Enough, Read::Done(bits)) => {
                let end = self.state.now + (bits.length * 8) as f64 / self.speed(bits.speed);
                self.read = self.file[from..from + bits.length].to_vec();
                // Nobody else can change anything until then.
                self.state.now = end;
                return self.wake_up();
            }
            _ => self.state.phase = Phase::Lost("there is no design at the place where it looks"),
        }
        None
    }

    /// Makes the edges of bytes, unless the chips at the wires take them at once.
    fn clock_out(&mut self, until: f64) -> Option<Stop> {
        let (Some(loads), Some(mut sends)) = (self.loads, self.state.sends) else { return None };
        if !sends.was_asked {
            sends.was_asked = true;
            self.state.sends = Some(sends);
            return Some(Stop::Bytes);
        }
        let half = self.bit() / 2.0;
        let next = sends.began + half * (2 * sends.bit + 1 + usize::from(sends.is_low)) as f64;
        if next > until {
            return self.pass(until);
        }
        self.state.now = next;
        let byte = sends.bytes[(sends.bit / 8).min(4)];
        if sends.is_low {
            sends.came = sends.came << 1 | u8::from(self.is_high(loads.into));
            sends.bit += 1;
            self.put(loads.clock, Pin::High);
            if sends.bit % 8 == 0 && self.state.phase == Phase::Reads && sends.count == PIECE {
                self.read.push(sends.came);
            }
        } else {
            self.put(loads.clock, Pin::Low);
            self.put(loads.out, if byte >> (7 - sends.bit % 8) & 1 != 0 { Pin::High } else { Pin::Low });
        }
        sends.is_low = !sends.is_low;
        self.state.sends = Some(sends).filter(|s| s.bit < s.count * 8);
        if self.state.sends.is_none() && !sends.is_low {
            self.state.rests = next + half;
        }
        self.pins()
    }

    /// What [`Stop::Bytes`] is about.
    pub fn message(&self) -> Option<Message> {
        let (loads, sends) = (self.loads?, self.state.sends.filter(|s| s.was_asked && s.bit == 0 && !s.is_low)?);
        let bytes = (0..sends.count).map(|k| sends.bytes[k.min(4)]).collect();
        Some(Message { clock: loads.clock, data: loads.out, answers: Some(loads.into), bytes, bit: self.bit() })
    }

    /// Those on the wires took these bytes at once, and gave this back.
    pub fn reply(&mut self, answers: &[Option<u8>]) {
        let Some(sends) = self.state.sends.take() else { return };
        self.state.now = sends.began + self.bit() * (sends.count * 8) as f64;
        if self.state.phase == Phase::Reads && sends.count == PIECE {
            self.read.extend(answers.iter().map(|a| a.unwrap_or(0xFF)));
        }
    }

    /// Builds what it has read, and begins with it.
    fn wake_up(&mut self) -> Option<Stop> {
        let part = self.part;
        let made = match self.built.get(&self.read) {
            Some(made) => made.clone(),
            None => {
                let made = build(part, &self.read);
                self.built.insert(self.read.clone(), made.clone());
                made
            }
        };
        if let Some(done) = self.state.pins.last_mut() {
            *done = if made.is_ok() { Pin::Up } else { Pin::Low };
        }
        let made = match made {
            Ok(made) => made,
            Err(why) => {
                self.state.phase = Phase::Lost(why);
                return self.pins();
            }
        };
        let mut machine = Machine::with(made.plan.clone());
        self.state.born = self.state.now;
        self.state.which += 1;
        let levels: Vec<(Net, bool)> = made.pins.iter().filter_map(|p| Some((p.level?, self.level(p)))).collect();
        machine.begin(levels);
        for &(pin, hertz) in &self.beats {
            if let Some(net) = made.pins.iter().find(|p| p.pin == pin).and_then(|p| p.level) {
                // Its clock runs since long before.
                let half = 0.5 / hertz;
                let gone = (self.state.now / half).rem_euclid(2.0);
                let begin = if gone <= 0.0 { 0.0 } else { (2.0 - gone) * half };
                machine.clock(net, Some(hertz), (begin * SECOND) as u64);
            }
        }
        // Nobody can go back to one that nobody kept.
        self.machines.push((self.state.which, machine));
        self.made = Some(made);
        self.state.phase = Phase::Runs;
        self.look_at_pins();
        self.pins()
    }

    fn level(&self, pin: &Joined) -> bool {
        let own = self.state.levels[pin.pin];
        match pin.against {
            Some(other) => own && !self.state.levels[other],
            None => own,
        }
    }

    /// Takes over what the design does with its pins. Whether somebody has to know.
    fn look_at_pins(&mut self) -> bool {
        let (Some(made), Some((_, machine))) = (self.made.clone(), self.machines.last_mut()) else { return false };
        let mut is_news = false;
        let mut own = Vec::new();
        for p in &made.pins {
            let does = p.does(machine);
            if let Some(glow) = self.state.glows.iter_mut().find(|g| g.pin == p.pin) {
                let was_dimmed = glow.share().is_some();
                let is_told = glow.change(self.state.now, does == glow.lit);
                let shown = glow.shows(does);
                let is_same = std::mem::replace(&mut self.state.pins[p.pin], shown) == shown;
                is_news |= is_told && !(is_same && was_dimmed == glow.share().is_some());
                continue;
            }
            if std::mem::replace(&mut self.state.pins[p.pin], does) == does {
                continue;
            }
            if let Some(line) = self.state.line.as_mut().filter(|l| l.out == p.pin) {
                line.see(self.state.now, does != Pin::Low);
            }
            is_news |= self.watched[p.pin];
            if !self.watched[p.pin] {
                // Nobody else is at this pin, so that it sees itself.
                self.state.levels[p.pin] = !matches!(does, Pin::Low | Pin::Down);
                own.extend(p.level.map(|net| (net, self.state.levels[p.pin])));
            }
        }
        if !own.is_empty() {
            machine.set(own);
        }
        is_news
    }

    /// Looks at the lamps that are dimmed. Whether somebody has to know.
    fn count_glows(&mut self) -> bool {
        let now = self.state.now;
        let mut is_news = false;
        for k in 0..self.state.glows.len() {
            let glow = &mut self.state.glows[k];
            if glow.due() > now {
                continue;
            }
            is_news |= glow.look(now);
            if glow.share().is_none() {
                // It is switched again, so the pin shows what it does.
                let pin = glow.pin;
                self.state.pins[pin] = self.does(pin);
            }
        }
        if is_news {
            self.state.changed = now + self.delay();
        }
        is_news
    }

    fn does(&self, pin: usize) -> Pin {
        let pins = self.made.iter().flat_map(|m| &m.pins);
        let own = pins.into_iter().find(|p| p.pin == pin).zip(self.machines.last());
        own.map_or(Pin::Up, |(p, (_, machine))| p.does(machine))
    }

    fn go_on(&mut self, until: f64) -> Option<Stop> {
        let counted = self.state.glows.iter().map(Glow::due).fold(f64::INFINITY, f64::min);
        let due = self.state.line.as_ref().map_or(f64::INFINITY, |l| l.due()).min(counted);
        let born = self.state.born;
        let (_, machine) = self.machines.last_mut()?;
        let to = (until.min(due) - born).max(0.0) * SECOND;
        let has_changed = machine.run(to as u64, true);
        self.state.now = born + machine.now() as f64 / SECOND;
        if let Some(which) = machine.starts_again() {
            self.begin(32 * (which as u32 + 1));
            return Some(Stop::Pins);
        }
        if has_changed && self.look_at_pins() {
            self.state.changed = self.state.now + self.delay();
            return Some(Stop::Pins);
        }
        if has_changed {
            return None;
        }
        if counted <= due && due <= until {
            self.state.now = counted.max(self.state.now);
            return self.count_glows().then_some(Stop::Pins);
        }
        if due <= until {
            if let Some((pin, is_high)) = self.state.line.as_mut().and_then(Line::next) {
                self.tell(pin, is_high);
            }
            return None;
        }
        self.state.now = until;
        Some(Stop::Time)
    }

    /// Tells the design the level at a pin.
    fn tell(&mut self, pin: usize, is_high: bool) {
        if std::mem::replace(&mut self.state.levels[pin], is_high) == is_high {
            return;
        }
        if self.state.phase != Phase::Runs {
            return;
        }
        let Some(made) = self.made.clone() else { return };
        let own = made.pins.iter().filter(|p| p.pin == pin || p.against == Some(pin));
        let new: Vec<(Net, bool)> = own.filter_map(|p| Some((p.level?, self.level(p)))).collect();
        if let Some((_, machine)) = self.machines.last_mut().filter(|_| !new.is_empty()) {
            machine.set(new);
        }
    }

    pub fn set_level(&mut self, pin: usize, level: bool) {
        if self.state.line.as_ref().is_some_and(|l| l.into == pin) || pin >= self.state.levels.len() {
            return;
        }
        let is_edge = level && !self.state.levels[pin];
        self.tell(pin, level);
        if let Some(loads) = self.loads.filter(|l| self.state.phase == Phase::Listens && pin == l.clock && is_edge) {
            self.hears(self.is_high(loads.into));
        }
    }

    /// A bit from somebody who leads.
    fn hears(&mut self, is_high: bool) {
        let own = &mut self.state;
        if own.bits % 8 == 0 {
            self.read.push(0);
        }
        if let Some(last) = self.read.last_mut() {
            *last = *last << 1 | u8::from(is_high);
        }
        own.bits += 1;
        if own.bits % 8 == 0 && own.scan.go_on(&self.read) == Found::Enough {
            own.phase = Phase::Ends;
        }
    }

    pub fn pin(&self, pin: usize) -> Pin {
        self.state.pins.get(pin).copied().unwrap_or_default()
    }

    /// The current with which a pin pulls down, if it is a driver for lamps, and the part of the time in which a
    /// lamp is lit that is dimmed too quickly to see. None if it is a pin like others.
    pub fn held(&self, pin: usize) -> Option<(Option<f64>, f64)> {
        let sinks = self.made.as_ref()?.pins.iter().find(|p| p.pin == pin)?.sinks;
        let share = self.state.glows.iter().find(|g| g.pin == pin).and_then(Glow::share);
        (sinks.is_some() || share.is_some()).then_some((sinks, share.unwrap_or(1.0)))
    }

    pub fn watch(&mut self, pins: &[usize]) {
        for (k, own) in self.watched.iter_mut().enumerate() {
            *own = pins.contains(&k);
        }
    }

    pub fn keep(&mut self) -> FpgaKept {
        let machine = self.machines.last_mut().filter(|_| self.made.is_some()).map(|m| m.1.keep());
        FpgaKept { state: self.state.clone(), read: self.read.len(), machine }
    }

    pub fn go_back(&mut self, kept: &FpgaKept) {
        let is_other = self.state.which != kept.state.which || self.made.is_some() != kept.machine.is_some();
        self.state.clone_from(&kept.state);
        if is_other || self.read.len() < kept.read {
            // It has begun anew in between, so that what it had read is the whole design again.
            self.machines.retain(|m| m.0 <= kept.state.which);
        }
        self.read.truncate(kept.read);
        match (&kept.machine, self.machines.last_mut()) {
            (Some(own), Some((which, machine))) if *which == kept.state.which => {
                machine.go_back(own);
                if self.made.as_ref().is_none_or(|m| !Arc::ptr_eq(&m.plan, machine.shared())) {
                    let all = self.built.values().filter_map(|b| b.as_ref().ok());
                    self.made = all.into_iter().find(|m| Arc::ptr_eq(&m.plan, machine.shared())).cloned();
                }
            }
            _ => self.made = None,
        }
    }

    pub fn forget(&mut self, before: &FpgaKept) {
        let first = before.state.which;
        self.machines.retain(|m| m.0 >= first);
        if let (Some(own), Some((_, machine))) = (&before.machine, self.machines.iter_mut().find(|m| m.0 == first)) {
            machine.forget(own);
        }
    }

    pub fn said(&mut self) -> Vec<u8> {
        let now = self.state.now;
        self.state.line.as_mut().map_or(Vec::new(), |l| l.said(now))
    }

    pub fn hear(&mut self, bytes: &[u8]) {
        let now = self.state.now;
        if let Some(line) = &mut self.state.line {
            line.hear(now, bytes);
        }
    }

    /// The speed of its serial line, if it has said enough to tell.
    pub fn baud(&self) -> Option<f64> {
        self.state.line.as_ref()?.baud()
    }

    pub fn hz(&self) -> f64 {
        self.beats.first().map_or(48e6, |b| b.1)
    }

    pub fn worn(&self) -> &Worn {
        &self.worn
    }

    /// Whether it has got its design and runs it.
    pub fn is_running(&self) -> bool {
        self.state.phase == Phase::Runs
    }

    pub fn misses(&self) -> Vec<&'static str> {
        let mut all = self.made.as_ref().map_or(Vec::new(), |m| m.lacks.clone());
        if self.machines.last().is_some_and(|m| self.made.is_some() && m.1.is_restless()) {
            all.push("a circle of gates that never comes to rest");
        }
        all
    }

    pub fn trouble(&self) -> Option<String> {
        match self.state.phase {
            Phase::Lost(why) => Some(why.to_owned()),
            _ => None,
        }
    }
}
