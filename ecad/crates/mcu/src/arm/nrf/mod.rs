//! What is around the processor in an nRF52. Each part has tasks that begin something, events that tell of it, and
//! shortcuts between them; the events of one may begin the tasks of another without the processor (PPI).

mod beat;
mod bus;
mod clocks;
mod kinds;
mod pins;
mod serial;
mod small;
mod spi;
mod timer;
mod twi;
mod twins;
mod usb;
mod volts;
mod wave;

use super::around::{Answer, Burn, Move, Shape, Waits, Why};
use crate::meter::{Need, Phase};
use crate::{Pin, Reference, Source, Stop};
use beat::Beat;
use bus::Bus;
use clocks::Clocks;
pub use kinds::Nrf;
pub(crate) use kinds::{SETTINGS, name_of, pin_of, place};
use pins::Pins;
use serial::Serial;
use small::{Cipher, Dice, Guard, Kelvin, Post};
use std::collections::VecDeque;
use timer::Timer;
use usb::Usb;
use volts::Volts;
use wave::Wave;

/// The clock of the processor never changes.
const HZ: f64 = 64e6;
/// Cycles in a microsecond.
const US: u64 = 64;
/// Numbers of parts: thousands of bytes behind the first one, and of their interrupts too.
const PARTS: usize = 48;
const GPIOTE: usize = 6;
const NVMC: usize = 0x1E;
const PPI: usize = 0x1F;
const USBD: usize = 0x27;
/// Where the parts take and give what they move from memory and to it. No program finds that.
const DOOR: u32 = 0x5F00_0000;
/// Bytes of the flash that are erased together.
const PAGE: usize = 4096;

/// Bits of events, 0 is the one at 0x100.
type Events = u32;

/// What each part has: the events that came, those that ask for the processor, and its shortcuts.
#[derive(Clone, Copy, Default, Debug)]
struct Block {
    events: Events,
    listens: Events,
    shorts: u32,
}

/// One part.
trait Unit {
    /// Registers from 0x400 on. The others are the same for all.
    fn read(&mut self, _at: u32, _now: u64) -> u32 {
        0
    }

    fn write(&mut self, _at: u32, _value: u32, _now: u64) -> Events {
        0
    }

    fn task(&mut self, _at: u32, _now: u64) -> Events {
        0
    }

    /// Other shortcuts, or other events that are listened to.
    fn tell(&mut self, _block: Block, _now: u64) {}

    fn next(&self) -> u64 {
        u64::MAX
    }

    /// Does what is due.
    fn look(&mut self, _now: u64) -> Events {
        0
    }

    /// Something to move from memory to its door or from there.
    fn wants(&mut self) -> Option<Want> {
        None
    }

    /// What it wanted from memory.
    fn take(&mut self, _value: u32, _now: u64) -> Events {
        0
    }

    /// What it wanted to put into memory is there.
    fn put(&mut self, _now: u64) -> Events {
        0
    }

    /// The pins that it has, as they stand in its registers. None are there while it is off.
    fn pins(&self) -> &[u32] {
        &[]
    }

    /// What it does with one of them. None if it only listens.
    fn level(&self, _k: usize, _now: u64) -> Option<bool> {
        None
    }

    /// One of its pins changes.
    fn see(&mut self, _k: usize, _level: bool, _now: u64) -> Events {
        0
    }

    /// Whether somebody looks at its pins, so that it has to come by each edge.
    fn watched(&mut self, _is: bool) {}
}

/// Something to move without the processor.
#[derive(Clone, Copy, Debug)]
enum Want {
    /// So many bytes, as a power of two, from an address.
    Read(u32, u32),
    Write(u32, u32, u32),
    /// Nothing is left to move, but it has to come to its end.
    Nothing,
}

/// A part that isn't there, or that does nothing here.
#[derive(Clone, Copy, Debug)]
struct Nothing;

impl Unit for Nothing {}

/// A list in memory that a part reads or writes by itself.
#[derive(Clone, Copy, Default, Debug)]
struct List {
    at: u32,
    most: u32,
    /// How many it was when it ended.
    amount: u32,
    kind: u32,
    /// Where it is at work: the next address, and how many are left.
    to: u32,
    left: u32,
    is_open: bool,
}

impl List {
    fn begin(&mut self) {
        (self.to, self.left) = (self.at, self.most);
        if self.kind & 1 != 0 {
            // The next one lies behind it.
            self.at = self.at.wrapping_add(self.most);
        }
    }

    fn done(&self) -> u32 {
        self.most.saturating_sub(self.left)
    }

    /// The place of the next one, of so many bytes.
    fn step(&mut self, size: u32) -> Option<u32> {
        self.left = self.left.checked_sub(1)?;
        let at = self.to;
        self.to = at.wrapping_add(size);
        Some(at)
    }

    fn read(&self, at: u32) -> u32 {
        [self.at, self.most, self.amount, self.kind][(at / 4) as usize & 3]
    }

    fn write(&mut self, at: u32, value: u32) {
        match at {
            0 => self.at = value,
            4 => self.most = value & 0xFFFF,
            12 => self.kind = value & 7,
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
pub(in crate::arm) struct Parts {
    chip: Nrf,
    pub hz: f64,
    pub is_other_clock: bool,
    pub changed: u64,
    pub stop: Option<Stop>,
    pub wants_reset: bool,
    pub event: bool,
    pub busy: u64,
    blocks: [Block; PARTS],
    /// Parts whose events ask for the processor, a bit for each.
    asks: u64,
    /// When each part does something next, and the first of those.
    due: [u64; PARTS],
    soon: u64,
    /// Parts that may want something from memory.
    wants: u64,
    /// What goes to memory now, and the time that counts for what is moved.
    door: u32,
    at: u64,
    clocks: Clocks,
    serials: [Serial; 2],
    buses: [Bus; 4],
    volts: Volts,
    timers: [Timer; 5],
    beats: [Beat; 3],
    kelvin: Kelvin,
    dice: Dice,
    cipher: Cipher,
    guard: Guard,
    posts: [Post; 6],
    waves: [Wave; 4],
    usb: Box<Usb>,
    nothing: Nothing,
    /// Joins of events and tasks: which are on, their ends, a second task, and groups.
    joins: u32,
    ends: [[u32; 2]; 20],
    forks: [u32; 32],
    groups: [u32; 6],
    /// How deep events have led to tasks and these to events.
    depth: u8,
    pins: Pins,
    /// The flash: what may be done with it, how its store is set, and changes that wait.
    burns: u32,
    store: u32,
    burning: VecDeque<Burn>,
    /// What stays without power: the settings of the user.
    kept: Box<[u32; 256]>,
    /// The program was put behind a library that isn't here, so its calls are answered as if that slept.
    has_calls: bool,
    needs_library: bool,
    /// Parts that were used and do nothing.
    missing: u64,
    /// It gave the flash to a part that only reaches memory.
    is_far: bool,
    is_off: bool,
    typed: Vec<u8>,
    /// What it said before it began anew.
    said: Vec<u8>,
    twins: twins::Twins,
}

impl Parts {
    pub fn new(chip: Nrf, quartz: Option<f64>, kept: &[u32], has_calls: bool) -> Parts {
        let mut own = Box::new([!0u32; 256]);
        for (to, from) in own.iter_mut().zip(kept) {
            *to = *from;
        }
        let four = || Timer::new(4);
        Parts {
            chip,
            hz: HZ,
            is_other_clock: false,
            changed: 0,
            stop: None,
            wants_reset: false,
            event: false,
            busy: 0,
            blocks: [Block::default(); PARTS],
            asks: 0,
            due: [u64::MAX; PARTS],
            soon: u64::MAX,
            wants: 0,
            door: 0,
            at: 0,
            clocks: Clocks::new(quartz.is_some(), chip.has_usb()),
            serials: Default::default(),
            buses: Default::default(),
            volts: Volts::default(),
            timers: [four(), four(), four(), Timer::new(6), Timer::new(6)],
            beats: [Beat::new(3), Beat::new(4), Beat::new(4)],
            kelvin: Kelvin::default(),
            dice: Dice::default(),
            cipher: Cipher::default(),
            guard: Guard::default(),
            posts: Default::default(),
            waves: Default::default(),
            usb: Box::new(Usb::new()),
            nothing: Nothing,
            joins: 0,
            ends: [[0; 2]; 20],
            forks: [0; 32],
            groups: [0; 6],
            depth: 0,
            pins: Pins::new(),
            burns: 0,
            store: 0,
            burning: VecDeque::new(),
            kept: own,
            has_calls,
            needs_library: false,
            missing: 0,
            is_far: false,
            is_off: false,
            typed: Vec::new(),
            said: Vec::new(),
            twins: Default::default(),
        }
    }

    pub fn reset(&mut self, now: u64, why: Why) {
        let said = self.said();
        let mut new = Parts::new(self.chip, self.clocks.has_quartz.then_some(32e6), &self.kept[..], self.has_calls);
        new.clocks.begin(&self.clocks, why, self.is_off, now);
        new.pins.keep(&self.pins);
        new.busy = if why == Why::Power { 0 } else { self.busy };
        new.typed = std::mem::take(&mut self.typed);
        new.said = said;
        new.usb.keep(&mut self.usb);
        new.dice.begin(&self.dice);
        *self = new;
        self.pins.is_near = self.kept[0x20C / 4] & 1 != 0 && self.chip.has_near();
        (0..PARTS).for_each(|id| self.see_due(id));
        self.see_all(now);
        let begun = self.clocks.take_events();
        self.fire(0, begun, now);
    }

    /// The program uses a part. The unit for numbers, and what only forbids things, need nothing here.
    fn miss(&mut self, id: usize) {
        const LACKS: u64 = 1 << 1 | 1 << 5 | 1 << 0xF | 1 << 0x12 | 1 << 0x13 | 1 << 0x1D | 1 << 0x25 | 1 << 0x29;
        self.missing |= LACKS & 1 << id;
    }

    fn unit(&mut self, id: usize) -> &mut dyn Unit {
        match id {
            0 => &mut self.clocks,
            2 => &mut self.serials[0],
            0x28 => &mut self.serials[1],
            3 | 4 => &mut self.buses[id - 3],
            0x23 => &mut self.buses[2],
            0x2F => &mut self.buses[3],
            7 => &mut self.volts,
            8..=10 => &mut self.timers[id - 8],
            0x1A | 0x1B => &mut self.timers[id - 0x17],
            0xB => &mut self.beats[0],
            0x11 => &mut self.beats[1],
            0x24 => &mut self.beats[2],
            0xC => &mut self.kelvin,
            0xD => &mut self.dice,
            0xE => &mut self.cipher,
            0x10 => &mut self.guard,
            0x14..=0x19 => &mut self.posts[id - 0x14],
            0x1C => &mut self.waves[0],
            0x21 | 0x22 => &mut self.waves[id - 0x20],
            0x2D => &mut self.waves[3],
            USBD => &mut *self.usb,
            _ => &mut self.nothing,
        }
    }

    fn see_due(&mut self, id: usize) {
        self.due[id] = self.unit(id).next();
        self.soon = self.due.iter().copied().min().unwrap_or(u64::MAX);
    }

    /// Follows up after a part was at work.
    fn after(&mut self, id: usize, events: Events, now: u64) {
        self.at = now;
        self.wants |= 1 << id;
        self.see_due(id);
        if id == 0 {
            self.see_slow(now);
        }
        self.fire(id, events, now);
        self.see_unit(id, now);
    }

    /// The slow clock begins or ends, which others count.
    fn see_slow(&mut self, now: u64) {
        let slow = self.clocks.slow();
        if self.beats[0].slow == slow {
            return;
        }
        for (k, id) in [0xB, 0x11, 0x24].into_iter().enumerate() {
            self.beats[k].set_slow(slow, now);
            self.see_due(id);
        }
    }

    // Events and tasks.

    fn see_asks(&mut self, id: usize) {
        let b = self.blocks[id];
        self.asks = self.asks & !(1 << id) | u64::from(b.events & b.listens != 0) << id;
    }

    fn fire(&mut self, id: usize, events: Events, now: u64) {
        if events == 0 {
            return;
        }
        self.blocks[id].events |= events;
        self.see_asks(id);
        if self.joins == 0 || self.depth > 24 {
            return;
        }
        self.depth += 1;
        let base = 0x4000_0100 + id as u32 * 0x1000;
        let mut left = self.joins;
        while left != 0 {
            let k = left.trailing_zeros() as usize;
            left &= left - 1;
            let [event, task] = self.join(k);
            let bit = event.wrapping_sub(base) / 4;
            if event >= base && bit < 32 && events >> bit & 1 != 0 {
                self.begin(task, now);
                self.begin(self.forks[k], now);
            }
        }
        self.depth -= 1;
    }

    /// The two ends of a join. The last twelve can't be changed.
    fn join(&self, k: usize) -> [u32; 2] {
        const T: u32 = 0x4000_8000;
        const R: u32 = 0x4000_1000;
        const B: u32 = 0x4000_B140;
        const FIXED: [[u32; 2]; 12] = [
            [T + 0x140, R],
            [T + 0x140, R + 4],
            [T + 0x144, R + 0x10],
            [R + 0x128, 0x4000_F000],
            [R + 0x100, 0x4000_F000],
            [R + 0x104, 0x4000_F004],
            [R + 0x104, T + 0x44],
            [R + 0x10C, T + 0x48],
            [B, R],
            [B, R + 4],
            [B, T + 0xC],
            [B, T],
        ];
        if k < 20 { self.ends[k] } else { FIXED[k - 20] }
    }

    /// Begins a task by its address.
    fn begin(&mut self, at: u32, now: u64) {
        let id = (at.wrapping_sub(0x4000_0000) >> 12) as usize;
        if id < PARTS && at & 0xFFF < 0x100 && at & 3 == 0 {
            self.task(id, at & 0xFFF, now);
        }
    }

    fn task(&mut self, id: usize, at: u32, now: u64) {
        match id {
            GPIOTE => {
                if let Some(pin) = self.pins.task(at) {
                    self.see_pin(pin, now);
                }
            }
            PPI => {
                if let Some(group) = self.groups.get((at / 8) as usize).copied() {
                    if at & 4 == 0 { self.joins |= group } else { self.joins &= !group }
                }
            }
            _ => {
                let events = self.unit(id).task(at, now);
                self.after(id, events, now);
            }
        }
    }

    // Registers.

    pub fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        if at >= DOOR {
            return Some(self.door);
        }
        if at >> 12 == 0x5_0000 {
            return Some(self.pins.read(at & 0xFFF));
        }
        if !(0x4000_0000..0x4008_0000).contains(&at) {
            // Registers of the block for ciphers. It is never ready, and `misses` says so.
            let is_there = at >> 16 == 0x5002 && self.chip.has_ciphers();
            self.missing |= u64::from(is_there) << 42;
            return is_there.then_some(0);
        }
        let id = (at - 0x4000_0000) as usize >> 12;
        let k = at & 0xFFF;
        if id >= PARTS {
            return Some(0);
        }
        let b = self.blocks[id];
        Some(match k {
            0x100..=0x17C => b.events >> ((k - 0x100) / 4) & 1,
            0x200 => b.shorts,
            0x300..=0x308 => b.listens,
            _ => match id {
                GPIOTE => self.pins.read_edges(k),
                PPI => match k {
                    0x500..=0x508 => self.joins,
                    0x510..=0x5AC => self.ends[(k as usize - 0x510) / 8][(k as usize & 7) / 4],
                    0x800..=0x814 => self.groups[(k as usize - 0x800) / 4],
                    0x910..=0x98C => self.forks[(k as usize - 0x910) / 4],
                    _ => 0,
                },
                NVMC => match k {
                    0x400 | 0x408 => (now >= self.busy).into(),
                    0x504 => self.burns,
                    0x540 => self.store,
                    _ => 0,
                },
                _ => self.unit(id).read(k, now),
            },
        })
    }

    pub fn write(&mut self, at: u32, value: u32, now: u64) -> bool {
        if at >= DOOR {
            // What a part wanted. It counts for the moment at which it was asked for.
            let (id, now) = ((at - DOOR) as usize >> 4, self.at);
            let events = self.unit(id).take(value, now);
            self.after(id, events, now);
            return true;
        }
        if at >> 12 == 0x5_0000 {
            self.at = now;
            let mut other = self.pins.write(at & 0xFFF, value);
            while other != 0 {
                self.see_pin(other.trailing_zeros() as usize, now);
                other &= other - 1;
            }
            self.see_detect(now);
            return true;
        }
        if !(0x4000_0000..0x4008_0000).contains(&at) {
            return at >> 16 == 0x5002 && self.chip.has_ciphers();
        }
        let id = (at - 0x4000_0000) as usize >> 12;
        let k = at & 0xFFF;
        if id >= PARTS {
            return true;
        }
        match k {
            0x000..=0x0FC => {
                if value & 1 != 0 {
                    self.miss(id);
                    self.task(id, k, now);
                }
            }
            0x100..=0x17C => {
                let bit = 1 << ((k - 0x100) / 4);
                let events = &mut self.blocks[id].events;
                *events = if value & 1 != 0 { *events | bit } else { *events & !bit };
                self.see_asks(id);
            }
            0x200 | 0x300..=0x308 => {
                let b = &mut self.blocks[id];
                match k {
                    0x200 => b.shorts = value,
                    0x300 => b.listens = value,
                    0x304 => b.listens |= value,
                    _ => b.listens &= !value,
                }
                let block = *b;
                self.see_asks(id);
                self.unit(id).tell(block, now);
                self.see_due(id);
            }
            _ => match id {
                GPIOTE => {
                    if self.pins.write_edges(k, value) {
                        self.see_all(now);
                    }
                }
                PPI => match k {
                    0x500 => self.joins = value,
                    0x504 => self.joins |= value,
                    0x508 => self.joins &= !value,
                    0x510..=0x5AC => self.ends[(k as usize - 0x510) / 8][(k as usize & 7) / 4] = value,
                    0x800..=0x814 => self.groups[(k as usize - 0x800) / 4] = value,
                    0x910..=0x98C => self.forks[(k as usize - 0x910) / 4] = value,
                    _ => {}
                },
                NVMC => self.write_flash_control(k, value, now),
                _ => {
                    let events = self.unit(id).write(k, value, now);
                    self.after(id, events, now);
                    if id == USBD {
                        self.clocks.set_port(self.usb.is_on(), now);
                        self.see_due(0);
                    }
                    if k >= 0x500 {
                        self.see_joints(id, now);
                    }
                    if id == 0 && self.clocks.is_off {
                        self.is_off = true;
                    }
                }
            },
        }
        true
    }

    pub fn is_quiet(&self, at: u32, is_read: bool) -> bool {
        if self.wants != 0 || self.wants_reset || at >= DOOR {
            return false;
        }
        if at >> 12 == 0x5_0000 {
            // Tasks may have been begun by an edge, and those asked for the processor.
            return is_read;
        }
        // A count goes on without anything that happens.
        let id = at >> 12 & 0xFF;
        is_read && !(matches!(id, 0xB | 0x11 | 0x24) && at & 0xFFF == 0x504) && id != USBD as u32
    }

    // Memory.

    pub fn system(&mut self, at: u32) -> Option<u32> {
        match at {
            0x1000_0000..=0x1000_0FFF => Some(self.chip.made(at & 0xFFF)),
            0x1000_1000..=0x1000_1FFF => Some(self.kept.get((at & 0xFFF) as usize / 4).copied().unwrap_or(!0)),
            // The maker's number, by which programs find out about the faults of a chip.
            0xF000_0FE0..=0xF000_0FEC => Some(self.chip.number((at >> 2 & 3) as usize)),
            0xF000_0000..=0xF000_0FFF => Some(0),
            _ => None,
        }
    }

    pub fn store_system(&mut self, at: u32, value: u32, now: u64) -> bool {
        let k = (at & 0xFFF) as usize / 4;
        if at >> 12 != 0x1_0001 || self.burns & 1 == 0 {
            return false;
        }
        if let Some(word) = self.kept.get_mut(k) {
            *word &= value;
        }
        self.busy = now + 41 * US;
        self.at = now;
        true
    }

    pub fn store_flash(&mut self, at: usize, count: usize, value: u32, now: u64) -> bool {
        if count != 4 || at & 3 != 0 || at >= self.chip.flash {
            return false;
        }
        // Nothing comes of a word that is written while that is off. The usual MicroPython does so before it uses I2C,
        // as it sets the pins of a bus that has none yet, and it runs on real boards.
        if self.burns & 1 == 0 {
            return true;
        }
        self.burning.push_back(Burn::Bytes { at, value, count });
        self.busy = now + 41 * US;
        self.at = now;
        true
    }

    fn write_flash_control(&mut self, at: u32, value: u32, now: u64) {
        self.at = now;
        match at {
            0x504 => self.burns = value & 3,
            0x508 | 0x518 if self.burns == 2 && (value as usize) < self.chip.flash => {
                self.burning.push_back(Burn::Erase { from: value as usize & !(PAGE - 1), size: PAGE });
                self.busy = now + 85_000 * US;
            }
            0x50C if self.burns == 2 && value & 1 != 0 => {
                self.burning.push_back(Burn::Erase { from: 0, size: self.chip.flash });
                self.kept.fill(!0);
                self.busy = now + 169_000 * US;
            }
            0x514 if self.burns == 2 && value & 1 != 0 => {
                self.kept.fill(!0);
                self.busy = now + 85_000 * US;
            }
            0x540 => self.store = value & 0x101,
            _ => {}
        }
    }

    pub fn next_burn(&mut self) -> Option<Burn> {
        self.burning.pop_front()
    }

    pub fn waits(&self) -> Waits {
        Waits { data: 2, jump: 2, is_cached: self.store & 1 != 0 }
    }

    pub fn next_move(&mut self) -> Option<Move> {
        while self.wants != 0 {
            let id = self.wants.trailing_zeros() as usize;
            let door = DOOR | (id as u32) << 4;
            // Nothing but the memory can be reached, which many programs find out too late.
            let (now, ram) = (self.at, self.chip.ram as u32);
            let is_near = |at: u32| at >> 28 == 2 && (at & 0xFFF_FFFF) < ram;
            match self.unit(id).wants() {
                None => self.wants &= !(1 << id),
                Some(Want::Nothing) => {
                    let events = self.unit(id).put(now);
                    self.after(id, events, now);
                }
                Some(Want::Read(at, size)) if is_near(at) => {
                    return Some(Move { from: at, to: door, sizes: (size, 2) });
                }
                Some(Want::Read(..)) => {
                    self.is_far = true;
                    let events = self.unit(id).take(0, now);
                    self.after(id, events, now);
                }
                Some(Want::Write(at, size, value)) => {
                    // The part goes on as if it were there already, as nothing else happens before.
                    self.door = value;
                    let events = self.unit(id).put(now);
                    self.after(id, events, now);
                    if is_near(at) {
                        return Some(Move { from: DOOR, to: at, sizes: (2, size) });
                    }
                    self.is_far = true;
                }
            }
        }
        None
    }

    /// The library for the radio lies in front of most programs. Its calls begin at 0x10. Where it is missing,
    /// they are answered as it does while it is switched off.
    pub fn service(&mut self, number: u32, first: u32, now: u64) -> Option<Answer> {
        const IS_OFF: u32 = 2;
        const NOTHING: u32 = 5;
        const WRONG: u32 = 16;
        if !self.has_calls || number < 0x10 {
            return None;
        }
        // To turn it on, or anything of Bluetooth.
        self.needs_library |= matches!(number, 0x10 | 0x60 | 0x62..=0xBF);
        Some(match number {
            0x11 => Answer::Word(0),
            // Whether it is on.
            0x12 => Answer::Byte(0),
            // The flash can be written even while it is off, and then it is done when the call ends.
            0x28 if (first as usize) < self.chip.flash / PAGE => {
                self.burning.push_back(Burn::Erase { from: first as usize * PAGE, size: PAGE });
                self.busy = now + 85_000 * US;
                self.at = now;
                Answer::Word(0)
            }
            0x29 if (first as usize) < self.chip.flash && first % 4 == 0 => Answer::Copy,
            0x28 | 0x29 => Answer::Word(WRONG),
            // Its events, and those of Bluetooth.
            0x4B | 0x61 => Answer::Word(NOTHING),
            _ => Answer::Word(IS_OFF),
        })
    }

    // Pins.

    /// Finds again which part has which pins.
    fn see_joints(&mut self, id: usize, now: u64) {
        let mut own = [!0u32; 5];
        for (to, from) in own.iter_mut().zip(self.unit(id).pins()) {
            *to = *from;
        }
        if self.pins.join(id, &own) {
            self.see_all(now);
        }
    }

    fn see_unit(&mut self, id: usize, now: u64) {
        for j in 0..self.pins.joints.len() {
            let joint = self.pins.joints[j];
            if usize::from(joint.id) == id {
                self.see_pin(joint.pin.into(), now);
            }
        }
    }

    /// Finds what a pin does now, and tells those who listen.
    fn see_pin(&mut self, pin: usize, now: u64) {
        let mut level = None;
        for j in 0..self.pins.joints.len() {
            let joint = self.pins.joints[j];
            if usize::from(joint.pin) == pin && level.is_none() {
                level = self.unit(joint.id.into()).level(joint.k.into(), now);
            }
        }
        if self.pins.see(pin, level) && self.pins.watched >> pin & 1 != 0 {
            self.changed = now;
            self.stop.get_or_insert(Stop::Pins);
        }
        self.see_level(pin, now);
    }

    fn see_all(&mut self, now: u64) {
        for id in [2, 3, 4, 0x23, 0x28, 0x2F, 0x1C, 0x21, 0x22, 0x2D] {
            let is = self.pins.joints.iter().any(|j| usize::from(j.id) == id && self.pins.watched >> j.pin & 1 != 0);
            if self.pins.is_seen(id, is) {
                self.unit(id).watched(is);
                self.see_due(id);
            }
        }
        for pin in 0..self.chip.pins {
            self.see_pin(pin, now);
        }
    }

    fn see_level(&mut self, pin: usize, now: u64) {
        let Some(level) = self.pins.edge(pin) else { return };
        for j in 0..self.pins.joints.len() {
            let joint = self.pins.joints[j];
            if usize::from(joint.pin) == pin {
                let id = usize::from(joint.id);
                let events = self.unit(id).see(joint.k.into(), level, now);
                self.after(id, events, now);
            }
        }
        let events = self.pins.happened(pin, level);
        self.fire(GPIOTE, events, now);
        self.see_detect(now);
    }

    /// Pins that are sensed may tell of it, or wake a chip that is off.
    fn see_detect(&mut self, now: u64) {
        if self.pins.detects() {
            self.fire(GPIOTE, 1 << 31, now);
            self.wants_reset |= self.is_off;
        }
    }

    pub fn pin(&self, pin: usize) -> Pin {
        self.pins.does[pin]
    }

    pub fn watch(&mut self, pins: u128, now: u64) {
        self.pins.watched = pins as u64;
        self.see_all(now);
    }

    pub fn set_level(&mut self, pin: usize, level: bool, now: u64) {
        self.pins.set_around(pin, level);
        self.see_level(pin, now);
    }

    // Time.

    pub fn next(&self) -> u64 {
        if self.wants_reset {
            return 0;
        }
        if self.is_off {
            return u64::MAX;
        }
        // Whoever asks whether the flash is ready has to find out when it is.
        if self.busy > self.at { self.soon.min(self.busy) } else { self.soon }
    }

    pub fn look(&mut self, now: u64) {
        if self.wants_reset {
            return;
        }
        self.at = now;
        while self.soon <= now {
            let Some(id) = self.due.iter().position(|d| *d <= now) else { break };
            if id == 7 && self.volts.asks(now) && self.stop.is_some() {
                // One question after the other.
                self.volts.put_off(now);
                self.see_due(id);
                continue;
            }
            let events = self.unit(id).look(now);
            self.after(id, events, now);
            if id == 7
                && let Some((source, reference)) = self.volts.question()
            {
                self.stop = Some(Stop::Sample(source, reference));
                break;
            }
            if id == 0x10 && self.guard.has_bitten {
                self.wants_reset = true;
                return;
            }
        }
    }

    pub fn give(&mut self, part: f64) {
        let events = self.volts.give(part);
        self.after(7, events, self.at);
    }

    /// The lines that ask for the processor.
    pub fn lines(&self) -> u128 {
        self.asks.into()
    }

    // The world.

    /// Whether there is a computer at the other end of its USB port, from the next start on.
    pub fn plug(&mut self, is_there: bool, _now: u64) {
        (self.clocks.has_computer, self.usb.has_computer) = (is_there, is_there);
    }

    pub fn said(&mut self) -> Vec<u8> {
        let wired = self.serials.iter_mut().flat_map(|s| std::mem::take(&mut s.said)).collect();
        let mut said = std::mem::take(&mut self.said);
        said.extend(self.twins.hear(false, wired));
        said.extend(self.twins.hear(true, std::mem::take(self.usb.said())));
        said
    }

    pub fn hear(&mut self, bytes: &[u8], now: u64) {
        self.typed.extend(bytes);
        self.pass_on(now);
    }

    pub fn pass_on(&mut self, now: u64) {
        if self.typed.is_empty() {
            return;
        }
        if self.usb.is_open() {
            let bytes = std::mem::take(&mut self.typed);
            self.usb.hear(&bytes, now);
            self.see_due(USBD);
        } else if let Some(k) = self.serials.iter().position(Serial::hears_on) {
            let bytes = std::mem::take(&mut self.typed);
            self.serials[k].hear(&bytes, now);
            self.see_due([2, 0x28][k]);
        }
    }

    pub fn misses(&self) -> Vec<&'static str> {
        let all = [
            (1, "the radio"),
            (5, "NFC"),
            (0xF, "the ciphers of the radio"),
            (0x12, "the counter for turning knobs"),
            (0x13, "the comparator"),
            (0x1D, "digital microphones"),
            (0x25, "I²S"),
            (0x29, "a flash at QSPI"),
            (42, "the block for ciphers"),
        ];
        let mut out: Vec<&str> = all.into_iter().filter(|m| self.missing >> m.0 & 1 != 0).map(|m| m.1).collect();
        if self.buses.iter().any(|b| b.follows) {
            out.push("SPI and I²C where another one gives the clock");
        }
        if self.needs_library {
            out.push("Bluetooth, for which Nordic's own library (SoftDevice) would have to be there");
        }
        if self.is_far {
            out.push("a list in the flash for a part that only reaches the memory, so it got zeros");
        }
        if self.pins.is_refused {
            out.push("P0.09 and P0.10 as pins, as they are for NFC until the program turns that off");
        }
        out
    }

    /// What it takes at 3 V: 64 MHz from the flash with its store, by the converter or without it. While it waits,
    /// only what needs the fast clock counts. From memory, as Nordic doesn't let programs read its data sheets.
    pub fn need(&self, _is_deep: bool) -> Need {
        if self.is_off {
            return Need::flat(0.5e-6, Phase::Sleeps);
        }
        let (most, share) = if self.chip.is_first() { (7.4e-3, 0.5) } else { (6.3e-3, 0.52) };
        let share = if self.clocks.saves { share } else { 1.0 };
        let is_fast = self.timers.iter().any(Timer::is_on)
            || self.waves.iter().any(Wave::is_on)
            || self.serials.iter().any(Serial::is_on)
            || self.buses.iter().any(Bus::is_at_work)
            || self.usb.is_on();
        let quartz = if self.clocks.is_exact(self.at) { 0.25e-3 } else { 0.0 };
        let volts = if self.volts.is_at_work() { 0.7e-3 } else { 0.0 };
        let fast = if is_fast { 0.5e-3 } else { 0.0 } + quartz + volts;
        Need::awake((most + volts + quartz) * share, 2e-6 + fast * share)
    }
}

impl Nrf {
    /// The chip as the core sees it. `start` is where the program begins.
    pub(in crate::arm) fn shape(&self, start: u32) -> Shape {
        Shape {
            flash: self.flash,
            base: 0,
            start,
            ram: self.ram,
            close: 0,
            is_big: true,
            bits: 0xE0,
            config: 0x200,
        }
    }
}

/// What the converter measures, and against what.
type Question = (Source, Reference);
