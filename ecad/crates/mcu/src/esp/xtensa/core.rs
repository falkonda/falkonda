//! It takes pieces of the program apart once, and runs them from then on.

use super::float;
use super::ops::{Kind, Op, constant, decode, length, special};
use crate::esp::parts::Parts;
use crate::esp::space::Space;
use std::collections::BTreeSet;

/// Why a program can't go on, as the processor names it.
mod cause {
    pub const INSTRUCTION: u32 = 0;
    pub const SYSTEM: u32 = 1;
    pub const INTERRUPT: u32 = 4;
    pub const STACK: u32 = 5;
    pub const DIVIDED: u32 = 6;
    pub const FETCH: u32 = 20;
    pub const LOAD: u32 = 28;
    pub const STORE: u32 = 29;
    pub const NO_FLOAT: u32 = 32;
    pub const NO_VECTOR: u32 = 35;
}

/// Where it goes from the start of its table.
mod way {
    pub const LEVELS: u32 = 0x180;
    pub const KERNEL: u32 = 0x300;
    pub const USER: u32 = 0x340;
    pub const DOUBLE: u32 = 0x3C0;
}

/// Bits of its state.
const HOLDS: u32 = 1 << 4;
const USER: u32 = 1 << 5;
/// The name of the second processor for itself, and the register with the levels of the pins that each has.
const SECOND: u32 = 0xABAB;
const OWN_PINS: i32 = 12;
const WINDOWS: u32 = 1 << 18;
/// The level up to which exceptions hold interrupts back, and that of the break.
const HELD: u32 = 3;
const BREAK: u32 = 6;

/// The level of each interrupt, and which ones its own clocks raise.
const LEVELS: [u8; 32] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 7, 3, 5, 1, 1, 2, 2, 2, 3, 3, 4, 4, 5, 3, 4, 3, 4, 5,
];
const ALARMS: [u32; 3] = [6, 15, 16];
/// Those that stay until the program clears them: from a program, from an edge, and the one that nothing holds back.
const STAYS: u32 = 0x2000_0080 | EDGES;
const EDGES: u32 = 0x5040_4400;

/// Cycles more, if it doesn't go on with the next instruction.
const JUMP: u32 = 2;
const LONGEST: usize = 64;
const SLOTS: usize = 1 << 15;

#[derive(Clone, Copy, Debug)]
struct Slot {
    pc: u32,
    after: u32,
    first: u32,
    count: u16,
    /// The highest group of four registers in it.
    high: u8,
}

const NONE: Slot = Slot { pc: !0, after: 0, first: 0, count: 0, high: 0 };

/// Pieces of the program, taken apart. A copy begins without them.
#[derive(Debug)]
pub struct Code {
    slots: Box<[Slot]>,
    ops: Vec<Op>,
    /// How many cycles and bytes come before each instruction in its piece.
    before: Vec<(u16, u16)>,
    /// Where loops end, so that no piece goes on beyond.
    ends: BTreeSet<u32>,
    is_stale: bool,
}

impl Default for Code {
    fn default() -> Code {
        Code { slots: Box::default(), is_stale: true, ops: Vec::new(), before: Vec::new(), ends: BTreeSet::new() }
    }
}

impl Clone for Code {
    fn clone(&self) -> Code {
        Code::default()
    }
}

/// Cycles of an instruction if nothing holds it up.
fn cycles(kind: Kind) -> u16 {
    match kind {
        Kind::Div | Kind::Divu | Kind::Rem | Kind::Remu => 8,
        Kind::StoreIf => 3,
        _ => 1,
    }
}

fn slot_of(pc: u32) -> usize {
    (pc ^ pc >> 15) as usize & (SLOTS - 1)
}

impl Code {
    fn forget(&mut self) {
        if self.slots.is_empty() {
            self.slots = vec![NONE; SLOTS].into();
        }
        self.slots.fill(NONE);
        self.ops.clear();
        self.before.clear();
        self.is_stale = false;
    }

    #[inline(always)]
    fn find(&mut self, pc: u32, space: &mut Space) -> Slot {
        match self.slots.get(slot_of(pc)) {
            Some(slot) if slot.pc == pc && !space.ram.is_stale && !self.is_stale => *slot,
            _ => self.make(pc, space),
        }
    }

    fn see_end(&mut self, at: u32) {
        self.is_stale |= self.ends.insert(at);
    }

    #[cold]
    #[inline(never)]
    fn make(&mut self, pc: u32, space: &mut Space) -> Slot {
        if space.is_stale() || self.is_stale || self.ops.len() > 1 << 20 {
            self.forget();
            space.forget_code();
        }
        let first = self.ops.len();
        let (mut at, mut spent, mut high, mut loaded) = (pc, 0, 0, 0xFF);
        while self.ops.len() - first < LONGEST {
            let Some(start) = space.load(at, 1) else { break };
            let long = length(start as u8);
            let more = (1..long).try_fold(start, |all, k| Some(all | space.load(at.wrapping_add(k), 1)? << (k * 8)));
            let Some(word) = more else { break };
            let op = decode(word, at);
            // What was just loaded comes a cycle too late for the next one.
            if loaded != 0xFF && op.high > u8::from(loaded < 4) && (op.a == loaded || op.b == loaded) {
                spent += 1;
            }
            let is_load = matches!(op.kind, Kind::LoadW | Kind::LoadBu | Kind::LoadHu | Kind::LoadH | Kind::Literal);
            loaded = if is_load { op.d } else { 0xFF };
            high = high.max(op.high);
            self.ops.push(op);
            self.before.push((spent, at.wrapping_sub(pc) as u16));
            spent += cycles(op.kind);
            at = at.wrapping_add(long);
            if matches!(op.kind, Kind::Loop | Kind::LoopNez | Kind::LoopGtz) {
                self.see_end(op.v as u32);
            }
            if op.kind.ends() || self.ends.contains(&at) {
                break;
            }
        }
        // One more, for how long it takes in all.
        self.ops.push(Op { kind: Kind::Nop, d: 0, a: 0, b: 0, high: 0, v: 0 });
        self.before.push((spent, at.wrapping_sub(pc) as u16));
        let count = (self.ops.len() - first - 1) as u16;
        if count > 0 {
            space.is_code(pc, at.wrapping_sub(pc));
        }
        let slot = Slot { pc, after: at, first: first as u32, count, high };
        self.slots[slot_of(pc)] = slot;
        slot
    }
}

/// The processor itself.
#[derive(Clone, Debug)]
pub struct Cpu {
    /// All registers, the window that is seen now, and those that are taken, bit by bit.
    all: [u32; 64],
    window: u32,
    windows: u32,
    pub pc: u32,
    /// The clock in ticks, and how many of them a cycle takes.
    pub now: u64,
    pub step: u32,
    state: u32,
    shift: u32,
    loops: [u32; 3],
    bits: u32,
    compare: u32,
    sum: i64,
    factors: [u32; 4],
    table: u32,
    /// By level, from 1 on: where it was, its state, and a word that is kept.
    back: [u32; 8],
    states: [u32; 8],
    double: u32,
    cause: u32,
    value: u32,
    parts: u32,
    raised: u32,
    heard: u32,
    count: (u32, u64),
    alarms: [u32; 3],
    /// When each of its clocks rings next.
    rings: [u64; 3],
    /// The first of those moments.
    pub next: u64,
    pub floats: [u32; 16],
    thread: u32,
    /// The levels it gives to its own eight pins.
    own_pins: u32,
    who: u32,
    others: Vec<(u16, u32)>,
    /// The lines from the parts as it saw them last.
    outside: u32,
    pub sleeps: bool,
}

/// An instruction that couldn't be done: why, and with what.
type Fault = (u32, u32);

impl Cpu {
    /// The second one of a chip has another name for itself.
    pub fn new(pc: u32, now: u64, step: u32, is_second: bool) -> Cpu {
        let mut cpu = Cpu {
            all: [0; 64],
            window: 0,
            windows: 1,
            pc,
            now,
            step,
            state: 0x1F,
            shift: 0,
            loops: [0; 3],
            bits: 0,
            compare: 0,
            sum: 0,
            factors: [0; 4],
            table: 0x4000_0000,
            back: [0; 8],
            states: [0; 8],
            double: 0,
            cause: 0,
            value: 0,
            parts: 0,
            raised: 0,
            heard: 0,
            count: (0, now),
            alarms: [0; 3],
            rings: [u64::MAX; 3],
            next: u64::MAX,
            floats: [0; 16],
            thread: 0,
            own_pins: 0,
            who: if is_second { SECOND } else { 0xCDCD },
            others: Vec::new(),
            outside: 0,
            sleeps: false,
        };
        cpu.see_alarms();
        cpu
    }

    /// A register of the window.
    pub fn register(&self, k: usize) -> u32 {
        self.all[(self.window as usize * 4 + k) & 63]
    }

    fn counted(&self, now: u64) -> u32 {
        let (had, since) = self.count;
        had.wrapping_add((now.saturating_sub(since) / u64::from(self.step)) as u32)
    }

    /// Runs at another speed from now on.
    pub fn set_step(&mut self, step: u32) {
        if step != self.step {
            self.count = (self.counted(self.now), self.now);
            self.step = step;
            self.see_alarms();
        }
    }

    /// Finds out anew when its clocks ring.
    fn see_alarms(&mut self) {
        let now = self.now.max(self.count.1);
        for k in 0..3 {
            let left = u64::from(self.alarms[k].wrapping_sub(self.counted(now)).wrapping_sub(1)) + 1;
            let begun = now - (now - self.count.1) % u64::from(self.step);
            self.rings[k] = begun + left * u64::from(self.step);
        }
        self.next = self.rings.into_iter().min().unwrap_or(u64::MAX);
    }

    /// Raises what its clocks have to say by now.
    fn ring(&mut self) {
        for (k, line) in ALARMS.iter().enumerate() {
            if self.rings[k] <= self.now {
                self.raised |= 1 << line;
                self.rings[k] += u64::from(self.step) << 32;
            }
        }
        self.next = self.rings.into_iter().min().unwrap_or(u64::MAX);
    }

    fn level(&self) -> u32 {
        (self.state & 15).max(if self.state & HOLDS != 0 { HELD } else { 0 })
    }

    /// The highest level at which something waits and may come through. `outside` are the lines from the parts.
    pub fn wanted(&self, outside: u32) -> Option<u32> {
        let mut left = (self.raised | outside) & self.heard;
        let mut best = self.level();
        let mut is_there = false;
        while left != 0 {
            let level = u32::from(LEVELS[left.trailing_zeros() as usize]);
            left &= left - 1;
            if level > best {
                (best, is_there) = (level, true);
            }
        }
        is_there.then_some(best)
    }

    /// Looks at the lines from the parts and at its own clocks.
    #[inline]
    pub fn see(&mut self, outside: u32) {
        self.raised |= outside & !self.outside & EDGES;
        self.outside = outside;
        if self.next <= self.now {
            self.ring();
        }
    }

    pub fn state(&self) -> String {
        let all: Vec<String> = (0..16).map(|k| format!("{:08x}", self.register(k))).collect();
        format!(
            "pc {:08x} cause {} value {:08x} back {:08x} state {:x} window {} raised {:x} heard {:x}{}\n{}",
            self.pc,
            self.cause,
            self.value,
            self.back[1],
            self.state,
            self.window,
            self.raised,
            self.heard,
            if self.sleeps { " waits" } else { "" },
            all.chunks(8).map(|r| r.join(" ")).collect::<Vec<_>>().join("\n")
        )
    }

    /// Goes to where interrupts of a level are handled.
    pub fn interrupt(&mut self, level: u32) {
        self.sleeps = false;
        if level == 1 {
            self.trap(cause::INTERRUPT, self.value);
        } else {
            self.go(level);
        }
    }

    fn go(&mut self, level: u32) {
        self.back[level as usize] = self.pc;
        self.states[level as usize] = self.state;
        self.state = self.state & !15 | HOLDS | level;
        self.pc = self.table.wrapping_add(way::LEVELS + (level - 2) * 0x40);
        self.now += u64::from(self.step) * 5;
    }

    fn trap(&mut self, cause: u32, value: u32) {
        let to = if self.state & HOLDS != 0 {
            self.double = self.pc;
            way::DOUBLE
        } else {
            self.back[1] = self.pc;
            if self.state & USER != 0 { way::USER } else { way::KERNEL }
        };
        self.state |= HOLDS;
        self.cause = cause;
        self.value = value;
        self.pc = self.table.wrapping_add(to);
        self.now += u64::from(self.step) * 5;
    }

    /// How many groups of four registers behind the first one are free.
    fn room(&self) -> u8 {
        if self.state & HOLDS != 0 || self.state & WINDOWS == 0 {
            return 3;
        }
        let taken = |n: &u32| self.windows >> ((self.window + n) & 15) & 1 != 0;
        (1..=3).find(taken).map_or(3, |n| n as u8 - 1)
    }

    /// Asks the program to put the registers of an older call away, as many as begin behind these.
    fn overflow(&mut self, free: u8) {
        self.back[1] = self.pc;
        self.state = self.state & !(15 << 8) | HOLDS | self.window << 8;
        self.window = (self.window + u32::from(free) + 1) & 15;
        let taken = |n: &u32| self.windows >> ((self.window + n) & 15) & 1 != 0;
        let size = (1..=2).find(taken).unwrap_or(3);
        self.pc = self.table.wrapping_add((size - 1) * 0x80);
        self.now += u64::from(self.step) * 5;
    }

    /// Back from a call that moved the window. None if this can't be one.
    fn come_back(&mut self) -> Option<u32> {
        let a0 = self.register(0);
        let n = a0 >> 30;
        let is_taken = |n: &u32| self.windows >> (self.window.wrapping_sub(*n) & 15) & 1 != 0;
        let nearest = (1..=3).find(is_taken).unwrap_or(0);
        if n == 0 || nearest != 0 && nearest != n || self.state & HOLDS != 0 || self.state & WINDOWS == 0 {
            return None;
        }
        let old = self.window;
        self.window = old.wrapping_sub(n) & 15;
        if nearest == n {
            self.windows &= !(1 << old);
            return Some(self.pc & 0xC000_0000 | a0 & 0x3FFF_FFFF);
        }
        self.back[1] = self.pc;
        self.state = self.state & !(15 << 8) | HOLDS | old << 8;
        self.now += u64::from(self.step) * 5;
        Some(self.table.wrapping_add((n - 1) * 0x80 + 0x40))
    }

    fn read(&mut self, number: u8, now: u64) -> u32 {
        use special::*;
        match number {
            LOOP_BEGIN..=LOOP_COUNT => self.loops[usize::from(number)],
            SHIFT => self.shift,
            BITS => self.bits,
            COMPARE => self.compare,
            SUM_LOW => self.sum as u32,
            SUM_HIGH => (self.sum >> 32) as u32,
            32..36 => self.factors[usize::from(number - FACTORS)],
            WINDOW => self.window,
            WINDOWS => self.windows,
            BACK..184 => self.back[usize::from(number - BACK) + 1],
            DOUBLE => self.double,
            STATES..200 => self.states[usize::from(number - STATES) + 2],
            ENABLED => self.parts,
            RAISED => self.raised | self.outside & !EDGES,
            HEARD => self.heard,
            STATE => self.state,
            TABLE => self.table,
            CAUSE => self.cause,
            WHO => self.who,
            COUNT => self.counted(now),
            VALUE => self.value,
            ALARMS..243 => self.alarms[usize::from(number - ALARMS)],
            _ => self.others.iter().find(|o| o.0 == number.into()).map_or(0, |o| o.1),
        }
    }

    fn write(&mut self, number: u8, value: u32, now: u64) {
        use special::*;
        match number {
            LOOP_BEGIN..=LOOP_COUNT => self.loops[usize::from(number)] = value,
            SHIFT => self.shift = value & 63,
            BITS => self.bits = value & 0xFFFF,
            COMPARE => self.compare = value,
            SUM_LOW => self.sum = self.sum & !0xFFFF_FFFF | i64::from(value),
            SUM_HIGH => self.sum = i64::from(value as i8) << 32 | self.sum & 0xFFFF_FFFF,
            32..36 => self.factors[usize::from(number - FACTORS)] = value,
            WINDOW => self.window = value & 15,
            WINDOWS => self.windows = value & 0xFFFF,
            BACK..184 => self.back[usize::from(number - BACK) + 1] = value,
            DOUBLE => self.double = value,
            STATES..200 => self.states[usize::from(number - STATES) + 2] = value,
            ENABLED => self.parts = value & 0xFF,
            RAISED => self.raised |= value & STAYS,
            CLEARED => self.raised &= !(value & STAYS),
            HEARD => self.heard = value,
            STATE => self.state = value & 0x7_0F3F,
            TABLE => self.table = value & !0x3FF,
            CAUSE => self.cause = value & 63,
            WHO => {}
            COUNT => {
                self.count = (value, now);
                self.see_alarms();
            }
            VALUE => self.value = value,
            ALARMS..243 => {
                let k = usize::from(number - ALARMS);
                self.alarms[k] = value;
                self.raised &= !(1 << super::core::ALARMS[k]);
                self.see_alarms();
            }
            _ => self.keep_other(number.into(), value),
        }
    }

    fn keep_other(&mut self, number: u16, value: u32) {
        match self.others.iter_mut().find(|o| o.0 == number) {
            Some(o) => o.1 = value,
            None => self.others.push((number, value)),
        }
    }

    fn is_second(&self) -> bool {
        self.who == SECOND
    }

    fn put_own(&mut self, levels: u32, now: u64, parts: &mut Parts) {
        self.own_pins = levels;
        parts.drive_own(levels, self.is_second(), now);
    }

    /// Runs a piece of the program, but nothing that would begin at the limit or later.
    pub fn piece(&mut self, code: &mut Code, space: &mut Space, parts: &mut Parts, limit: u64) {
        let slot = code.find(self.pc, space);
        let first = slot.first as usize;
        let Some(all) = code.ops.get(first..first + usize::from(slot.count)) else { return };
        let Some(before) = code.before.get(first..=first + usize::from(slot.count)) else { return };
        if all.is_empty() {
            return self.trap(cause::FETCH, self.pc);
        }
        let begun = self.now;
        let step = u64::from(self.step);
        let at = |k: usize| begun + u64::from(before[k].0) * step;
        let mut count = all.len();
        if at(count) >= limit {
            while count > 1 && at(count - 1) >= limit {
                count -= 1;
            }
        }
        // Registers that still belong to an older call have to be put away first.
        let mut full = None;
        if slot.high > 0 {
            let room = self.room();
            if slot.high > room
                && let Some(k) = all[..count].iter().position(|op| op.high > room)
            {
                (count, full) = (k, Some(room));
            }
        }
        let (mut to, mut more) = (None, 0);
        let mut fault: Option<Fault> = None;
        let mut new_end = None;
        let (ram_from, ram_size) = (space.map.ram.0, (space.map.ram.1 - space.map.ram.0) - 3);
        let window = self.window as usize * 4;
        let has_floats = self.parts & 1 != 0;
        let is_second = self.who == SECOND;
        macro_rules! x {
            ($k:expr) => {
                self.all[(window + usize::from($k)) & 63]
            };
        }
        macro_rules! f {
            ($k:expr) => {
                f32::from_bits(self.floats[usize::from($k) & 15])
            };
        }
        for (k, op) in all[..count].iter().enumerate() {
            let Op { kind, d, a, b, v, .. } = *op;
            macro_rules! fail {
                ($why:expr, $with:expr) => {{
                    fault = Some(($why, $with));
                    count = k;
                    break;
                }};
            }
            macro_rules! load {
                ($get:ident, $size:expr, $from:expr) => {{
                    let from: u32 = $from;
                    let near = from.wrapping_sub(ram_from);
                    if near < ram_size {
                        space.ram.$get(near as usize)
                    } else {
                        match space.load(from, $size) {
                            Some(value) if $size == 4 && is_second => space.second(from, value),
                            Some(value) => value,
                            None => match parts.load(from, $size, at(k), space) {
                                Some(value) => {
                                    if parts.is_urgent {
                                        count = k + 1;
                                    }
                                    value
                                }
                                None => fail!(cause::LOAD, from),
                            },
                        }
                    }
                }};
            }
            macro_rules! store {
                ($put:ident, $size:expr, $to:expr, $value:expr) => {{
                    let (to, value): (u32, u32) = ($to, $value);
                    let near = to.wrapping_sub(ram_from);
                    if near < ram_size {
                        space.ram.$put(near as usize, value);
                    } else if space.store(to, $size, value).is_none() {
                        if parts.store(to, $size, value, at(k), space).is_none() {
                            fail!(cause::STORE, to);
                        }
                        if parts.is_urgent {
                            count = k + 1;
                        }
                    }
                }};
            }
            macro_rules! jump_if {
                ($is:expr) => {
                    if $is {
                        to = Some(v as u32);
                        more = JUMP;
                    }
                };
            }
            if kind.is_float() && !has_floats {
                fail!(cause::NO_FLOAT, 0);
            }
            match kind {
                Kind::Nop => {}
                Kind::Set => x!(d) = v as u32,
                Kind::Literal => {
                    let value = load!(word, 4, v as u32);
                    x!(d) = value;
                }
                Kind::Move => x!(d) = x!(a),
                Kind::MoveSp => {
                    let is_there = |n: u32| self.windows >> (self.window.wrapping_sub(n) & 15) & 1 != 0;
                    if self.state & WINDOWS != 0 && !(1..=3).any(is_there) {
                        fail!(cause::STACK, 0);
                    }
                    x!(d) = x!(a);
                }
                Kind::And => x!(d) = x!(a) & x!(b),
                Kind::Or => x!(d) = x!(a) | x!(b),
                Kind::Xor => x!(d) = x!(a) ^ x!(b),
                Kind::Add => x!(d) = x!(a).wrapping_add(x!(b)),
                Kind::Add2 => x!(d) = (x!(a) << 1).wrapping_add(x!(b)),
                Kind::Add4 => x!(d) = (x!(a) << 2).wrapping_add(x!(b)),
                Kind::Add8 => x!(d) = (x!(a) << 3).wrapping_add(x!(b)),
                Kind::Sub => x!(d) = x!(a).wrapping_sub(x!(b)),
                Kind::Sub2 => x!(d) = (x!(a) << 1).wrapping_sub(x!(b)),
                Kind::Sub4 => x!(d) = (x!(a) << 2).wrapping_sub(x!(b)),
                Kind::Sub8 => x!(d) = (x!(a) << 3).wrapping_sub(x!(b)),
                Kind::AddI => x!(d) = x!(a).wrapping_add_signed(v),
                Kind::Neg => x!(d) = x!(a).wrapping_neg(),
                Kind::Abs => x!(d) = (x!(a) as i32).wrapping_abs() as u32,
                Kind::SllI => x!(d) = x!(a).checked_shl(v as u32).unwrap_or(0),
                Kind::SrlI => x!(d) = x!(a) >> (v & 31),
                Kind::SraI => x!(d) = (x!(a) as i32 >> (v & 31)) as u32,
                Kind::Bits => x!(d) = x!(a) >> (v & 31) & ((1 << b) - 1),
                Kind::Sll => x!(d) = ((u64::from(x!(a)) << 32) >> self.shift) as u32,
                Kind::Srl => x!(d) = (u64::from(x!(a)) >> self.shift) as u32,
                Kind::Sra => x!(d) = (i64::from(x!(a) as i32) >> self.shift) as u32,
                Kind::Src => {
                    x!(d) = ((u64::from(x!(a)) << 32 | u64::from(x!(b))) >> self.shift) as u32;
                }
                Kind::ShiftRight => self.shift = x!(a) & 31,
                Kind::ShiftLeft => self.shift = 32 - (x!(a) & 31),
                Kind::ShiftBytes => self.shift = (x!(a) & 3) * 8,
                Kind::ShiftBytesBig => self.shift = 32 - (x!(a) & 3) * 8,
                Kind::ShiftBy => self.shift = v as u32,
                Kind::Signs => {
                    let value = x!(a) as i32;
                    x!(d) = (value ^ value >> 31).leading_zeros() - 1;
                }
                Kind::Zeros => x!(d) = x!(a).leading_zeros(),
                Kind::Sext => x!(d) = ((x!(a) as i32) << (31 - v) >> (31 - v)) as u32,
                Kind::Clamp => {
                    let most = 1i64 << v;
                    x!(d) = i64::from(x!(a) as i32).clamp(-most, most - 1) as u32;
                }
                Kind::Min => x!(d) = (x!(a) as i32).min(x!(b) as i32) as u32,
                Kind::Max => x!(d) = (x!(a) as i32).max(x!(b) as i32) as u32,
                Kind::Minu => x!(d) = x!(a).min(x!(b)),
                Kind::Maxu => x!(d) = x!(a).max(x!(b)),
                Kind::IsBelow => x!(d) = u32::from(x!(a) < x!(b)),
                Kind::IsLess => x!(d) = u32::from((x!(a) as i32) < x!(b) as i32),
                Kind::IfZero => {
                    if x!(b) == 0 {
                        x!(d) = x!(a);
                    }
                }
                Kind::IfNot => {
                    if x!(b) != 0 {
                        x!(d) = x!(a);
                    }
                }
                Kind::IfLess => {
                    if (x!(b) as i32) < 0 {
                        x!(d) = x!(a);
                    }
                }
                Kind::IfMore => {
                    if (x!(b) as i32) >= 0 {
                        x!(d) = x!(a);
                    }
                }
                Kind::IfFalse => {
                    if self.bits >> b & 1 == 0 {
                        x!(d) = x!(a);
                    }
                }
                Kind::IfTrue => {
                    if self.bits >> b & 1 != 0 {
                        x!(d) = x!(a);
                    }
                }
                Kind::Mul16u => x!(d) = (x!(a) & 0xFFFF).wrapping_mul(x!(b) & 0xFFFF),
                Kind::Mul16s => {
                    x!(d) = (i32::from(x!(a) as i16) * i32::from(x!(b) as i16)) as u32;
                }
                Kind::Mul => x!(d) = x!(a).wrapping_mul(x!(b)),
                Kind::Muluh => x!(d) = (u64::from(x!(a)) * u64::from(x!(b)) >> 32) as u32,
                Kind::Mulsh => {
                    x!(d) = (i64::from(x!(a) as i32) * i64::from(x!(b) as i32) >> 32) as u32;
                }
                Kind::Divu | Kind::Div | Kind::Remu | Kind::Rem => {
                    let (n, by) = (x!(a), x!(b));
                    if by == 0 {
                        fail!(cause::DIVIDED, 0);
                    }
                    x!(d) = match kind {
                        Kind::Divu => n / by,
                        Kind::Remu => n % by,
                        Kind::Div => (n as i32).wrapping_div(by as i32) as u32,
                        _ => (n as i32).wrapping_rem(by as i32) as u32,
                    };
                }
                Kind::BitAnd | Kind::BitAndNot | Kind::BitOr | Kind::BitOrNot | Kind::BitXor => {
                    let (p, q) = (self.bits >> a & 1, self.bits >> b & 1);
                    let new = match kind {
                        Kind::BitAnd => p & q,
                        Kind::BitAndNot => p & (q ^ 1),
                        Kind::BitOr => p | q,
                        Kind::BitOrNot => p | (q ^ 1),
                        _ => p ^ q,
                    };
                    self.set_bit(d, new != 0);
                }
                Kind::Any | Kind::All => {
                    let mask = (1 << b) - 1;
                    let some = self.bits >> a & mask;
                    self.set_bit(d, if kind == Kind::Any { some != 0 } else { some == mask });
                }
                Kind::LoadBu => {
                    let value = load!(byte, 1, x!(a).wrapping_add_signed(v));
                    x!(d) = value;
                }
                Kind::LoadHu => {
                    let value = load!(half, 2, x!(a).wrapping_add_signed(v));
                    x!(d) = value;
                }
                Kind::LoadH => {
                    let value = load!(half, 2, x!(a).wrapping_add_signed(v));
                    x!(d) = value as i16 as u32;
                }
                Kind::LoadW => {
                    let value = load!(word, 4, x!(a).wrapping_add_signed(v));
                    x!(d) = value;
                }
                Kind::StoreB => store!(set_byte, 1, x!(a).wrapping_add_signed(v), x!(b)),
                Kind::StoreH => store!(set_half, 2, x!(a).wrapping_add_signed(v), x!(b)),
                Kind::StoreW => store!(set_word, 4, x!(a).wrapping_add_signed(v), x!(b)),
                Kind::StoreIf => {
                    let place = x!(a).wrapping_add_signed(v);
                    let old = load!(word, 4, place);
                    if old == self.compare {
                        store!(set_word, 4, place, x!(d));
                    }
                    x!(d) = old;
                }
                Kind::Mac => {
                    let (op1, op2) = (v & 15, v >> 4);
                    let mut word = None;
                    if !matches!(op2, 2 | 3 | 6 | 7) {
                        let place = x!(a).wrapping_add_signed(if op2 & 1 == 0 { 4 } else { -4 });
                        word = Some((place, load!(word, 4, place)));
                    }
                    if op2 < 8 {
                        let one = if matches!(op2, 3 | 7) { x!(a) } else { self.factors[usize::from(d >> 2 & 1)] };
                        let two = if op2 >= 4 { x!(b) } else { self.factors[usize::from(b >> 2 & 1) + 2] };
                        self.multiply(op1, one, two);
                    }
                    if let Some((place, value)) = word {
                        x!(a) = place;
                        self.factors[usize::from(d & 3)] = value;
                    }
                }
                Kind::Read => x!(d) = self.read(v as u8, at(k)),
                Kind::Write | Kind::WriteNow => {
                    self.write(v as u8, x!(a), at(k));
                    if v as u8 == special::LOOP_END {
                        new_end = Some(self.loops[1]);
                    }
                }
                Kind::Swap | Kind::SwapNow => {
                    let old = self.read(v as u8, at(k));
                    self.write(v as u8, x!(a), at(k));
                    x!(d) = old;
                    if v as u8 == special::LOOP_END {
                        new_end = Some(self.loops[1]);
                    }
                }
                Kind::ReadUser => {
                    x!(d) = match v {
                        231 => self.thread,
                        OWN_PINS => self.own_pins,
                        _ => self.others.iter().find(|o| i32::from(o.0) == v + 256).map_or(0, |o| o.1),
                    };
                }
                Kind::WriteUser => match v {
                    231 => self.thread = x!(a),
                    OWN_PINS => self.put_own(x!(a), at(k), parts),
                    _ => self.keep_other(v as u16 + 256, x!(a)),
                },
                Kind::ReadFar => x!(d) = 0,
                Kind::WriteFar => {}
                Kind::Way => x!(d) = x!(a),
                Kind::FLoad | Kind::FLoadMove | Kind::FLoadBy | Kind::FLoadByMove => {
                    let by = if kind >= Kind::FLoadBy { x!(b) } else { v as u32 };
                    let moves = matches!(kind, Kind::FLoadMove | Kind::FLoadByMove);
                    // It moves on after it has loaded.
                    let place = x!(a).wrapping_add(if moves { 0 } else { by });
                    self.floats[usize::from(d)] = load!(word, 4, place);
                    if moves {
                        x!(a) = place.wrapping_add(by);
                    }
                }
                Kind::FStore | Kind::FStoreMove | Kind::FStoreBy | Kind::FStoreByMove => {
                    let by = if kind >= Kind::FStoreBy { x!(b) } else { v as u32 };
                    let moves = matches!(kind, Kind::FStoreMove | Kind::FStoreByMove);
                    let place = x!(a).wrapping_add(if moves { 0 } else { by });
                    store!(set_word, 4, place, self.floats[usize::from(d)]);
                    if moves {
                        x!(a) = place.wrapping_add(by);
                    }
                }
                Kind::FAdd | Kind::FSub | Kind::FMul | Kind::FMulAdd | Kind::FMulSub => {
                    let (one, two, old) = (f!(a), f!(b), f!(d));
                    self.set_float(d, float::sum(kind, old, one, two));
                }
                Kind::FMulAddN
                | Kind::FDivN
                | Kind::FDiv0
                | Kind::FRecip0
                | Kind::FSqrt0
                | Kind::FRsqrt0
                | Kind::FNexp
                | Kind::FMksadj
                | Kind::FMkdadj
                | Kind::FAddExp
                | Kind::FAddExpM => {
                    let (one, two) = (self.floats[usize::from(a)], self.floats[usize::from(b)]);
                    let old = &mut self.floats[usize::from(d)];
                    *old = float::step(kind, *old, one, two);
                }
                Kind::FRound | Kind::FTrunc | Kind::FFloor | Kind::FCeil | Kind::FTruncU => {
                    x!(d) = float::whole(kind, f!(a), v);
                }
                Kind::FOf => self.set_float(d, (f64::from(x!(a) as i32) / f64::from(1u32 << v)) as f32),
                Kind::FOfU => self.set_float(d, (f64::from(x!(a)) / f64::from(1u32 << v)) as f32),
                Kind::FMove => self.floats[usize::from(d)] = self.floats[usize::from(a)],
                Kind::FAbs => self.floats[usize::from(d)] = self.floats[usize::from(a)] & !(1 << 31),
                Kind::FNeg => self.floats[usize::from(d)] = self.floats[usize::from(a)] ^ 1 << 31,
                Kind::FConst => self.floats[usize::from(d)] = float::constant(v),
                Kind::FGet => x!(d) = self.floats[usize::from(a)],
                Kind::FSet => self.floats[usize::from(d)] = x!(a),
                Kind::FUn => self.set_bit(d, f!(a).partial_cmp(&f!(b)).is_none()),
                Kind::FOeq => self.set_bit(d, f!(a) == f!(b)),
                Kind::FUeq => self.set_bit(d, !(f!(a) < f!(b) || f!(a) > f!(b))),
                Kind::FOlt => self.set_bit(d, f!(a) < f!(b)),
                Kind::FUlt => self.set_bit(d, !matches!(f!(a).partial_cmp(&f!(b)), Some(o) if o.is_ge())),
                Kind::FOle => self.set_bit(d, f!(a) <= f!(b)),
                Kind::FUle => self.set_bit(d, !matches!(f!(a).partial_cmp(&f!(b)), Some(o) if o.is_gt())),
                Kind::FIfZero | Kind::FIfNot | Kind::FIfLess | Kind::FIfMore | Kind::FIfFalse | Kind::FIfTrue => {
                    let does = match kind {
                        Kind::FIfZero => x!(b) == 0,
                        Kind::FIfNot => x!(b) != 0,
                        Kind::FIfLess => (x!(b) as i32) < 0,
                        Kind::FIfMore => (x!(b) as i32) >= 0,
                        Kind::FIfFalse => self.bits >> b & 1 == 0,
                        _ => self.bits >> b & 1 != 0,
                    };
                    if does {
                        self.floats[usize::from(d)] = self.floats[usize::from(a)];
                    }
                }
                Kind::OwnIn => {
                    x!(d) = parts.own_inputs(self.is_second());
                }
                Kind::OwnOut | Kind::OwnSet => {
                    let bits = v as u32 & 0xFF;
                    let own = match (kind, v >> 8) {
                        (Kind::OwnOut, _) => self.own_pins & !x!(b) | x!(a) & x!(b),
                        (_, 0) => self.own_pins & !bits,
                        _ => self.own_pins | bits,
                    };
                    self.put_own(own, at(k), parts);
                }
                Kind::Vector if self.parts & 8 == 0 => fail!(cause::NO_VECTOR, 0),
                Kind::Vector => {
                    parts.see_vectors();
                    fail!(cause::INSTRUCTION, 0);
                }
                Kind::Beqz => jump_if!(x!(a) == 0),
                Kind::Bnez => jump_if!(x!(a) != 0),
                Kind::Bltz => jump_if!((x!(a) as i32) < 0),
                Kind::Bgez => jump_if!((x!(a) as i32) >= 0),
                Kind::BeqI => jump_if!(x!(a) as i32 == constant(b, true)),
                Kind::BneI => jump_if!(x!(a) as i32 != constant(b, true)),
                Kind::BltI => jump_if!((x!(a) as i32) < constant(b, true)),
                Kind::BgeI => jump_if!(x!(a) as i32 >= constant(b, true)),
                Kind::BltuI => jump_if!(x!(a) < constant(b, false) as u32),
                Kind::BgeuI => jump_if!(x!(a) >= constant(b, false) as u32),
                Kind::Bnone => jump_if!(x!(a) & x!(b) == 0),
                Kind::Beq => jump_if!(x!(a) == x!(b)),
                Kind::Blt => jump_if!((x!(a) as i32) < x!(b) as i32),
                Kind::Bltu => jump_if!(x!(a) < x!(b)),
                Kind::Ball => jump_if!(!x!(a) & x!(b) == 0),
                Kind::Bbc => jump_if!(x!(a) >> (x!(b) & 31) & 1 == 0),
                Kind::BbcI => jump_if!(x!(a) >> b & 1 == 0),
                Kind::Bany => jump_if!(x!(a) & x!(b) != 0),
                Kind::Bne => jump_if!(x!(a) != x!(b)),
                Kind::Bge => jump_if!(x!(a) as i32 >= x!(b) as i32),
                Kind::Bgeu => jump_if!(x!(a) >= x!(b)),
                Kind::Bnall => jump_if!(!x!(a) & x!(b) != 0),
                Kind::Bbs => jump_if!(x!(a) >> (x!(b) & 31) & 1 != 0),
                Kind::BbsI => jump_if!(x!(a) >> b & 1 != 0),
                Kind::Bf => jump_if!(self.bits >> b & 1 == 0),
                Kind::Bt => jump_if!(self.bits >> b & 1 != 0),
                Kind::Jump => {
                    to = Some(v as u32);
                    more = JUMP;
                }
                Kind::JumpTo => {
                    to = Some(x!(a));
                    more = JUMP;
                }
                Kind::Call | Kind::CallTo => {
                    to = Some(if kind == Kind::Call { v as u32 } else { x!(a) });
                    more = JUMP;
                    let n = u32::from(d >> 2);
                    if n == 0 {
                        x!(0u8) = slot.after;
                    } else {
                        self.state = self.state & !(3 << 16) | n << 16;
                        x!(d) = n << 30 | slot.after & 0x3FFF_FFFF;
                    }
                }
                Kind::Return => {
                    to = Some(x!(0u8));
                    more = JUMP;
                }
                Kind::ReturnWindow => {
                    self.pc = slot.pc.wrapping_add(u32::from(before[k].1));
                    match self.come_back() {
                        Some(there) => to = Some(there),
                        None => fail!(cause::INSTRUCTION, 0),
                    }
                    more = JUMP;
                }
                Kind::Entry => {
                    let by = self.state >> 16 & 3;
                    if a > 3 || self.state & WINDOWS == 0 || self.state & HOLDS != 0 {
                        fail!(cause::INSTRUCTION, 0);
                    }
                    let room = self.room();
                    if by > room.into() {
                        (count, full) = (k, Some(room));
                        break;
                    }
                    let stack = x!(a).wrapping_sub(v as u32);
                    self.window = (self.window + by) & 15;
                    self.windows |= 1 << self.window;
                    self.all[(self.window as usize * 4 + usize::from(a)) & 63] = stack;
                }
                Kind::Loop | Kind::LoopNez | Kind::LoopGtz => {
                    let times = x!(a);
                    self.loops = [slot.after, v as u32, times.wrapping_sub(1)];
                    let is_left = match kind {
                        Kind::Loop => false,
                        Kind::LoopNez => times == 0,
                        _ => times as i32 <= 0,
                    };
                    if is_left {
                        to = Some(v as u32);
                        more = JUMP;
                    }
                }
                Kind::Hold => {
                    x!(d) = self.state;
                    self.state = self.state & !15 | v as u32;
                }
                Kind::Wait => {
                    self.state = self.state & !15 | v as u32;
                    self.sleeps = true;
                }
                Kind::Turn => self.window = self.window.wrapping_add_signed(v) & 15,
                Kind::Back => {
                    more = JUMP;
                    match v {
                        0 => {
                            self.state &= !HOLDS;
                            to = Some(self.back[1]);
                        }
                        1 => to = Some(self.double),
                        level => {
                            self.state = self.states[level as usize & 7];
                            to = Some(self.back[level as usize & 7]);
                        }
                    }
                }
                Kind::BackWindow => {
                    let own = 1 << self.window;
                    self.windows = if v == 0 { self.windows & !own } else { self.windows | own };
                    self.window = self.state >> 8 & 15;
                    self.state &= !HOLDS;
                    to = Some(self.back[1]);
                    more = JUMP;
                }
                Kind::Break => {
                    if self.level() < BREAK {
                        self.keep_other(233, if v == 0 { 8 } else { 16 });
                        self.pc = slot.pc.wrapping_add(u32::from(before[k].1));
                        self.now = at(k);
                        return self.go(BREAK);
                    }
                }
                // Otherwise it is a question to a program around the simulation: nobody is there.
                Kind::System => {
                    if v == 0 {
                        fail!(cause::SYSTEM, 0);
                    }
                }
                Kind::Unknown => fail!(cause::INSTRUCTION, 0),
            }
            if count <= k + 1 {
                break;
            }
        }
        self.now = at(count) + u64::from(more) * step;
        self.pc = match to {
            Some(to) if count == all.len() => to,
            _ => {
                let next = slot.pc.wrapping_add(u32::from(before[count].1));
                let [begin, end, left] = self.loops;
                if count == all.len() && next == end && left != 0 && self.state & HOLDS == 0 {
                    self.loops[2] = left - 1;
                    begin
                } else {
                    next
                }
            }
        };
        if let Some((cause, value)) = fault {
            self.trap(cause, value);
        } else if let Some(room) = full {
            self.overflow(room);
        }
        if let Some(end) = new_end {
            code.see_end(end);
        }
    }

    fn set_bit(&mut self, k: u8, is_set: bool) {
        self.bits = self.bits & !(1 << k) | u32::from(is_set) << k;
    }

    fn set_float(&mut self, k: u8, value: f32) {
        self.floats[usize::from(k) & 15] = value.to_bits();
    }

    /// Adds the product of two halves to the long sum, or takes it away.
    fn multiply(&mut self, how: i32, one: u32, two: u32) {
        let half = |word: u32, is_high: bool| if is_high { word >> 16 } else { word & 0xFFFF };
        let (one, two) = (half(one, how & 1 != 0), half(two, how & 2 != 0));
        let product = i64::from(one as i16) * i64::from(two as i16);
        let sum = match how >> 2 {
            0 => i64::from(one) * i64::from(two),
            1 => product,
            2 => self.sum + product,
            _ => self.sum - product,
        };
        self.sum = sum << 24 >> 24;
    }
}
