//! Processors with a Cortex-M3 or M4: the instructions with their cycles, interrupts, sleep, and the parts of
//! an STM32F1 or F4 around them.
//!
//! Like the [`Avr`](crate::Avr) it runs ahead of the circuit until one of its pins changes or it has to
//! know a voltage, and whoever runs it can go back to a copy.

mod around;
mod big;
mod float;
mod four;
pub(crate) mod interrupts;
mod looks;
mod memory;
mod model;
pub(crate) mod nrf;
mod ops;
mod program;
mod stm32;

use crate::esp::Memory;
use crate::meter::{Meter, Phase, Spent};
use crate::{Pin, Stop};
use interrupts::Interrupts;
use memory::{Guard, Tick};
pub use model::Stm32;
pub use nrf::Nrf;
pub(crate) use model::{name_of, pin_of};
use big::Unit;
use ops::{Alu, Flags, Mode, Op, Shift, Size, Turn};
use program::{Line, Program};
use around::{Answer, Around, Burn, Move, Shape, Waits};
pub(crate) use around::Why;

const SP: usize = 13;
const LR: usize = 14;
const PC: usize = 15;

/// Why the program can't go on as it was written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// No instruction that this processor has.
    Instruction,
    /// Nothing is at this address.
    Address(u32),
    /// Several words from an address that isn't a multiple of four.
    Aligned(u32),
    /// A division by zero, where the program asked to be told.
    Division,
    /// Numbers with a point, but the program didn't turn on the unit for them.
    Unit,
    /// A breakpoint, without anyone who looks.
    Break,
    /// It jumped to code of another kind of ARM.
    Kind,
    /// It came back from an interrupt in a way that can't be.
    Return,
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::Instruction => f.write_str("There is no instruction"),
            Fault::Address(to) => write!(f, "Nothing is at the address {to:#x}, asked for"),
            Fault::Aligned(to) => write!(f, "The address {to:#x} is no multiple of four, used"),
            Fault::Division => f.write_str("Division by zero"),
            Fault::Unit => f.write_str("Numbers with a point, but their unit (FPU) is off"),
            Fault::Break => f.write_str("A breakpoint"),
            Fault::Kind => f.write_str("A jump to a place without code"),
            Fault::Return => f.write_str("A wrong end of an interrupt"),
        }
    }
}

/// The processor itself.
#[derive(Clone, Debug)]
struct Core {
    /// `R0` to `R15`, then one that is always zero and one that nobody reads.
    r: [u32; 32],
    /// Where the next instruction is.
    pc: u32,
    /// The other of the two stack pointers.
    other: u32,
    /// The program outside of interrupts has a stack of its own.
    own_stack: bool,
    is_limited: bool,
    n: bool,
    z: bool,
    c: bool,
    v: bool,
    q: bool,
    /// The flags `GE`, one for each byte.
    ge: u8,
    /// What is left of a block of `IT`.
    block: u8,
    /// An address that is watched for a store of its own.
    alone: Option<u32>,
    event: bool,
    sleeps: bool,
    /// It sleeps until an event, and not only until an interrupt.
    is_light: bool,
    fault: Option<Fault>,
    /// Cycles since the start.
    now: u64,
}

/// How it was when it came by a place in the program.
#[derive(Clone, Copy, Default, Debug)]
struct Mark {
    is_set: bool,
    pc: u32,
    r: [u32; 16],
    flags: u32,
    at: u64,
    /// Jumps since then.
    age: u8,
}

/// A processor with its program and its parts.
#[derive(Clone, Debug)]
pub struct Arm {
    program: Program,
    core: Core,
    unit: Unit,
    irq: Interrupts,
    tick: Tick,
    guard: Guard,
    /// The memory, and behind it that which only the processor sees.
    ram: Memory,
    parts: Around,
    shape: Shape,
    /// A cycle and its moment in seconds, since when the clock is what it is now.
    begun: (u64, f64),
    hz: f64,
    meter: Meter,
    /// Seconds in which it only waited, and whether it was in a deep sleep when it was looked at last.
    waited: f64,
    is_deep: bool,
    /// Something is moved without the processor just now.
    moves: bool,
    waits: Waits,
    /// The lines of the flash that it remembers: of the program, and of what it read.
    lines: [u32; 64],
    data: [u32; 8],
    /// Up to this cycle the flash gives nothing.
    busy: u64,
    /// A place that a loop came by, to find out if it only waits.
    mark: Mark,
    /// Something happened since then that can change what a loop does.
    is_busy: bool,
    /// Up to here it may run.
    last: u64,
    /// The counter of cycles: its control, where it began, and what a debugger would set.
    counts: (u32, u64, u32),
    /// When something inside happens next.
    next: u64,
    wants_reset: bool,
    /// It failed while it handled a failure, and does nothing more.
    is_dead: bool,
    /// The first thing that went wrong, and where.
    pub trouble: Option<(u32, Fault)>,
    /// What a debugger has asked for.
    pub probe: crate::Probe,
}

impl Arm {
    /// `flash` is the program from its first byte on. `quartz` is what is at its pins for one.
    pub fn new(flash: &[u8], chip: Stm32, quartz: Option<f64>) -> Arm {
        let parts = if chip.is_big() {
            Around::Four(Box::new(four::Parts::new(quartz, chip)))
        } else {
            Around::One(stm32::Parts::new(quartz, chip))
        };
        Arm::build(flash, chip.shape(), parts)
    }

    /// An nRF52 whose program begins at `start`, with the settings that came with it.
    pub fn nrf(flash: &[u8], chip: Nrf, quartz: Option<f64>, start: u32, kept: &[u32]) -> Arm {
        // A program behind something else counts on the library that Nordic puts there.
        let parts = nrf::Parts::new(chip, quartz, kept, start != 0);
        Arm::build(flash, chip.shape(start), Around::Nrf(Box::new(parts)))
    }

    fn build(flash: &[u8], shape: Shape, parts: Around) -> Arm {
        let core = Core {
            r: [0; 32],
            pc: 0,
            other: 0,
            own_stack: false,
            is_limited: false,
            n: false,
            z: false,
            c: false,
            v: false,
            q: false,
            ge: 0,
            block: 0,
            alone: None,
            event: false,
            sleeps: false,
            is_light: false,
            fault: None,
            now: 0,
        };
        let mut arm = Arm {
            program: Program::new(flash, shape.flash, shape.base, shape.is_big),
            core,
            unit: Unit::new(),
            irq: Interrupts::new(shape.bits, shape.config),
            tick: Tick::default(),
            guard: Guard::default(),
            ram: Memory::new(shape.ram + shape.close, 0),
            begun: (0, 0.0),
            hz: parts.hz(),
            parts,
            shape,
            meter: Meter::default(),
            waited: 0.0,
            is_deep: false,
            moves: false,
            waits: Waits::default(),
            lines: [!0; 64],
            data: [!0; 8],
            busy: 0,
            mark: Mark::default(),
            is_busy: true,
            last: 0,
            counts: (0, 0, 0),
            next: u64::MAX,
            wants_reset: false,
            is_dead: false,
            trouble: None,
            probe: crate::Probe::default(),
        };
        arm.reset(Why::Power);
        arm
    }

    /// Begins again. The time goes on. The program can read why.
    pub(crate) fn reset(&mut self, why: Why) {
        let now = self.core.now;
        self.parts.reset(now, why);
        self.irq = Interrupts::new(self.shape.bits, self.shape.config);
        self.unit = Unit::new();
        self.tick = Tick::default();
        self.guard = Guard::default();
        self.counts = (0, 0, 0);
        (self.is_dead, self.wants_reset, self.waits) = (false, false, Waits::default());
        self.core.r = [0; 32];
        self.core.r[LR] = !0;
        self.irq.table = self.shape.start;
        self.core.r[SP] = self.load_word(self.shape.start) & !3;
        let to = self.load_word(self.shape.start + 4);
        let core = &mut self.core;
        core.pc = to & !1;
        (core.own_stack, core.is_limited, core.sleeps) = (false, false, false);
        (core.block, core.alone, core.event) = (0, None, false);
        core.fault = (to & 1 == 0).then_some(Fault::Kind);
        core.now = now;
        self.after();
    }

    fn look_ahead(&mut self) {
        self.next = self.tick.zero.unwrap_or(u64::MAX).min(self.parts.next());
    }

    fn look_inside(&mut self) {
        if self.tick.zero.is_some_and(|z| z <= self.core.now) && self.tick.pass() {
            self.irq.raise(interrupts::number::TICK);
        }
        let due = self.parts.next();
        if due <= self.core.now {
            // At its own cycle, also if an instruction ran a little past it.
            self.parts.look(due);
            if self.parts.wants_reset() {
                return self.reset(Why::Guard);
            }
            self.after();
        } else {
            self.look_ahead();
        }
    }

    /// Runs until a moment, or until the world around it has to know something.
    pub fn run(&mut self, until: f64) -> Stop {
        self.last = self.cycle(until);
        loop {
            if let Some(stop) = self.parts.stop().take() {
                return stop;
            }
            if self.parts.wants_reset() {
                self.reset(Why::Guard);
                continue;
            }
            if self.is_deep != self.sleeps_deep() {
                self.is_deep ^= true;
                self.parts.sleep_deep(self.is_deep, self.core.now);
                self.after();
                if self.weigh() {
                    return Stop::Power;
                }
            }
            if self.is_deep && self.parts.stands() && !self.irq.wakes() {
                if self.stand(until) {
                    return Stop::Time;
                }
                continue;
            }
            if self.core.now >= self.next {
                self.look_inside();
                self.last = self.cycle(until);
                continue;
            }
            if self.core.now >= self.last {
                // The clock may be another one than at the start.
                self.last = self.cycle(until);
                if self.core.now >= self.last {
                    return Stop::Time;
                }
            }
            if self.core.now < self.busy && self.core.pc < 0x1000_0000 {
                // The next instruction, or the way to an interrupt, has to wait for the flash.
                self.core.now = self.next.min(self.last).min(self.busy).max(self.core.now);
                continue;
            }
            if self.core.sleeps && (self.irq.wakes() || self.core.is_light && self.take_event()) {
                self.core.sleeps = false;
            }
            if self.irq.is_due {
                if self.probe.is_on {
                    self.probe.interrupted(self.at());
                }
                self.interrupt();
                continue;
            }
            if self.core.sleeps || self.is_dead {
                let next = self.next.min(self.last).max(self.core.now);
                if self.core.sleeps {
                    self.waited += (next - self.core.now) as f64 / self.hz;
                }
                self.core.now = next;
                continue;
            }
            if self.probe.is_on
                && let Some(stands) = self.stands()
            {
                if stands {
                    return Stop::Halt;
                }
                continue;
            }
            self.step();
        }
    }

    fn take_event(&mut self) -> bool {
        let is_new = std::mem::take(&mut self.irq.event);
        std::mem::take(&mut self.core.event) | is_new
    }

    /// Its clock stands still, so only seconds go by and no cycles. Gives whether it got to the end.
    fn stand(&mut self, until: f64) -> bool {
        let now = self.now();
        let wakes = self.parts.next_moment();
        let to = wakes.min(until).max(now);
        self.waited += to - now;
        self.begun = (self.core.now, to);
        self.parts.set_moment(self.begun);
        if wakes > until {
            return true;
        }
        self.parts.look_slowly(wakes, self.core.now);
        self.after();
        false
    }

    fn holds(&self, cond: u8) -> bool {
        let c = &self.core;
        let holds = match cond >> 1 {
            0 => c.z,
            1 => c.c,
            2 => c.n,
            3 => c.v,
            4 => c.c && !c.z,
            5 => c.n == c.v,
            6 => c.n == c.v && !c.z,
            _ => return true,
        };
        holds != (cond & 1 != 0)
    }

    /// Goes on somewhere else, and gives the cycles that this takes.
    fn go(&mut self, to: u32) -> u64 {
        self.core.pc = to & !1;
        1 + self.refill(to)
    }

    /// Cycles until the first instruction from another place is there.
    fn refill(&mut self, to: u32) -> u64 {
        if to >= 0x1000_0000 {
            0
        } else if self.waits.is_cached {
            let line = to >> 4;
            let known = std::mem::replace(&mut self.lines[line as usize & 63], line);
            if known == line { 0 } else { self.waits.jump }
        } else {
            self.waits.jump
        }
    }

    /// Goes to an address that says by its lowest bit what kind of code is there.
    fn go_kind(&mut self, to: u32) -> u64 {
        if to >= 0xF000_0000 && self.irq.runs != 0 {
            self.leave(to);
            return 0;
        }
        if to & 1 == 0 {
            self.core.fault = Some(Fault::Kind);
        }
        self.go(to) + 1
    }

    fn put(&mut self, t: u8, value: u32) -> u64 {
        if usize::from(t) == PC {
            return self.go_kind(value) + 1;
        }
        self.core.r[usize::from(t)] = value;
        0
    }

    fn sum(&mut self, a: u32, b: u32, carry: bool, sets: bool) -> u32 {
        let (half, over) = a.overflowing_add(b);
        let (out, more) = half.overflowing_add(carry.into());
        if sets {
            self.core.c = over | more;
            self.core.v = (a ^ out) & (b ^ out) & 1 << 31 != 0;
            self.signs(out);
        }
        out
    }

    fn signs(&mut self, out: u32) {
        self.core.n = out >> 31 != 0;
        self.core.z = out == 0;
    }

    /// `carry` is that of a shift, if there was one.
    #[inline]
    fn alu(&mut self, alu: Alu, sets: bool, d: u8, a: u32, b: u32, carry: bool) {
        let out = match alu {
            Alu::Add => self.sum(a, b, false, sets),
            Alu::Adc => self.sum(a, b, self.core.c, sets),
            Alu::Sbc => self.sum(a, !b, self.core.c, sets),
            Alu::Sub => self.sum(a, !b, true, sets),
            Alu::Rsb => self.sum(!a, b, true, sets),
            _ => {
                let out = match alu {
                    Alu::And => a & b,
                    Alu::Bic => a & !b,
                    Alu::Orn => a | !b,
                    Alu::Eor => a ^ b,
                    _ => a | b,
                };
                if sets {
                    self.core.c = carry;
                    self.signs(out);
                }
                out
            }
        };
        self.core.r[usize::from(d)] = if usize::from(d) == SP { out & !3 } else { out };
    }

    /// Shifts, and gives what falls out.
    fn shift(&self, value: u32, shift: Shift, by: u32) -> (u32, bool) {
        let old = self.core.c;
        match (shift, by) {
            (Shift::Carry, _) => (value >> 1 | u32::from(old) << 31, value & 1 != 0),
            (_, 0) => (value, old),
            (Shift::Left, 1..=31) => (value << by, value >> (32 - by) & 1 != 0),
            (Shift::Left, 32) => (0, value & 1 != 0),
            (Shift::Right, 1..=31) => (value >> by, value >> (by - 1) & 1 != 0),
            (Shift::Right, 32) => (0, value >> 31 != 0),
            (Shift::Signed, 1..=31) => ((value as i32 >> by) as u32, value >> (by - 1) & 1 != 0),
            (Shift::Signed, _) => ((value as i32 >> 31) as u32, value >> 31 != 0),
            (Shift::Round, _) => {
                let out = value.rotate_right(by);
                (out, out >> 31 != 0)
            }
            _ => (0, false),
        }
    }

    /// Runs one instruction.
    fn step(&mut self) {
        let at = self.core.pc;
        let Some(Line { op, size }) = self.line(at) else {
            self.fail(self.core.fault.unwrap_or(Fault::Address(at)));
            return;
        };
        self.core.pc = at.wrapping_add(size.into());
        self.core.r[PC] = at.wrapping_add(4);
        let in_block = self.core.block != 0;
        if in_block {
            let block = self.core.block;
            self.core.block = if block & 7 == 0 { 0 } else { block & 0xE0 | block << 1 & 0x1F };
            if !self.holds(block >> 4) {
                self.core.now += 1;
                return;
            }
        }
        macro_rules! r {
            ($k:expr) => {
                self.core.r[usize::from($k) & 31]
            };
        }
        let mut loops = false;
        let sets = |flags| flags == Flags::Set || flags == Flags::Usual && !in_block;
        let cycles = match op {
            Op::Unknown => {
                self.core.fault = Some(Fault::Instruction);
                1
            }
            Op::Nop => 1,
            Op::Imm { alu, flags, d, n, v } => {
                self.alu(alu, sets(flags), d, r!(n), v, self.core.c);
                1
            }
            Op::Turned { alu, flags, d, n, v } => {
                self.alu(alu, sets(flags), d, r!(n), v, v >> 31 != 0);
                1
            }
            Op::Reg { alu, flags, d, n, m } => {
                self.alu(alu, sets(flags), d, r!(n), r!(m), self.core.c);
                1
            }
            Op::Shifted { alu, flags, d, n, m, shift, by } => {
                let (value, carry) = self.shift(r!(m), shift, by.into());
                self.alu(alu, sets(flags), d, r!(n), value, carry);
                1
            }
            Op::ShiftBy { shift, flags, d, n, m } => {
                let (value, carry) = self.shift(r!(n), shift, r!(m) & 0xFF);
                self.alu(Alu::Orr, sets(flags), d, 0, value, carry);
                1
            }
            Op::MovPc { m } => 1 + self.go(r!(m)),
            Op::AddPc { m } => {
                let to = r!(PC as u8).wrapping_add(r!(m));
                1 + self.go(to)
            }
            Op::Load { size, t, n, off } => {
                let value = self.load(r!(n).wrapping_add_signed(off), size);
                2 + self.put(t, value)
            }
            Op::LoadMoves { size, t, n, off, mode } => {
                let to = r!(n).wrapping_add_signed(off.into());
                let value = self.load(if mode == Mode::Before { to } else { r!(n) }, size);
                r!(n) = to;
                2 + self.put(t, value)
            }
            Op::LoadReg { size, t, n, m, by } => {
                let value = self.load(r!(n).wrapping_add(r!(m) << by), size);
                2 + self.put(t, value)
            }
            Op::LoadAt { size, t, at } => {
                let value = self.load(at, size);
                2 + self.put(t, value)
            }
            Op::Store { size, t, n, off } => {
                self.store(r!(n).wrapping_add_signed(off), size, r!(t));
                1
            }
            Op::StoreMoves { size, t, n, off, mode } => {
                let to = r!(n).wrapping_add_signed(off.into());
                self.store(if mode == Mode::Before { to } else { r!(n) }, size, r!(t));
                r!(n) = to;
                1
            }
            Op::StoreReg { size, t, n, m, by } => {
                self.store(r!(n).wrapping_add(r!(m) << by), size, r!(t));
                2
            }
            Op::LoadTwo { t, u, n, off, mode } => {
                let base = if usize::from(n) == PC { r!(n) & !3 } else { r!(n) };
                let to = base.wrapping_add_signed(off.into());
                let at = if mode == Mode::After { base } else { to };
                self.align(at);
                let (a, b) = (self.load_word(at), self.load_word(at.wrapping_add(4)));
                if mode != Mode::Stays {
                    r!(n) = to;
                }
                (r!(t), r!(u)) = (a, b);
                3
            }
            Op::StoreTwo { t, u, n, off, mode } => {
                let to = r!(n).wrapping_add_signed(off.into());
                let at = if mode == Mode::After { r!(n) } else { to };
                self.align(at);
                self.store_word(at, r!(t));
                self.store_word(at.wrapping_add(4), r!(u));
                if mode != Mode::Stays {
                    r!(n) = to;
                }
                3
            }
            Op::LoadMany { n, list, down, moves } => {
                let count = list.count_ones();
                let base = r!(n);
                let mut from = if down { base.wrapping_sub(count * 4) } else { base };
                self.align(from);
                if moves {
                    r!(n) = if down { from } else { base.wrapping_add(count * 4) };
                }
                let mut more = 0;
                let mut left = list;
                while left != 0 {
                    let value = self.load_word(from);
                    more += self.put(left.trailing_zeros() as u8, value);
                    left &= left - 1;
                    from = from.wrapping_add(4);
                }
                1 + u64::from(count) + more
            }
            Op::StoreMany { n, list, down, moves } => {
                let count = list.count_ones();
                let base = r!(n);
                let mut to = if down { base.wrapping_sub(count * 4) } else { base };
                self.align(to);
                let end = if down { to } else { base.wrapping_add(count * 4) };
                let mut left = list;
                while left != 0 {
                    self.store_word(to, r!(left.trailing_zeros() as u8));
                    left &= left - 1;
                    to = to.wrapping_add(4);
                }
                if moves {
                    r!(n) = end;
                }
                1 + u64::from(count)
            }
            Op::LoadAlone { size, t, n, off } => {
                let at = r!(n).wrapping_add(off.into());
                let value = self.load(at, size);
                self.core.alone = Some(at);
                2 + self.put(t, value)
            }
            Op::StoreAlone { size, d, t, n, off } => {
                let at = r!(n).wrapping_add(off.into());
                let may = self.core.alone.take().is_some();
                if may {
                    self.store(at, size, r!(t));
                }
                r!(d) = (!may).into();
                2
            }
            Op::ClearAlone => {
                self.core.alone = None;
                1
            }
            Op::Table { n, m, half } => {
                let (n, m) = (r!(n), r!(m));
                let far = if half {
                    self.load(n.wrapping_add(m << 1), Size::Half)
                } else {
                    self.load(n.wrapping_add(m), Size::Byte)
                };
                let to = at.wrapping_add(4).wrapping_add(far * 2);
                3 + self.go(to)
            }
            Op::Jump { far } => {
                let cycles = 1 + self.go(at.wrapping_add(4).wrapping_add_signed(far));
                loops = far < 0;
                cycles
            }
            Op::JumpIf { cond, far } => {
                if self.holds(cond) {
                    loops = far < 0;
                    1 + self.go(at.wrapping_add(4).wrapping_add_signed(far))
                } else {
                    1
                }
            }
            Op::Call { far } => {
                self.core.r[LR] = self.core.pc | 1;
                1 + self.go(at.wrapping_add(4).wrapping_add_signed(far))
            }
            Op::JumpTo { m } => 1 + self.go_kind(r!(m)),
            Op::CallTo { m } => {
                let to = r!(m);
                self.core.r[LR] = self.core.pc | 1;
                1 + self.go_kind(to)
            }
            Op::JumpZero { n, not, far } => {
                if (r!(n) == 0) != not {
                    1 + self.go(at.wrapping_add(4 + u32::from(far)))
                } else {
                    1
                }
            }
            Op::If { state } => {
                self.core.block = state;
                1
            }
            Op::Mul { flags, d, n, m } => {
                let out = r!(n).wrapping_mul(r!(m));
                r!(d) = out;
                if sets(flags) {
                    self.signs(out);
                }
                1
            }
            Op::MulAdd { d, n, m, a } => {
                r!(d) = r!(n).wrapping_mul(r!(m)).wrapping_add(r!(a));
                if self.shape.is_big { 1 } else { 2 }
            }
            Op::MulSub { d, n, m, a } => {
                r!(d) = r!(a).wrapping_sub(r!(n).wrapping_mul(r!(m)));
                if self.shape.is_big { 1 } else { 2 }
            }
            Op::Long { signed, adds, low, high, n, m } => {
                let (n, m) = (r!(n), r!(m));
                let mut out = if signed {
                    (i64::from(n as i32) * i64::from(m as i32)) as u64
                } else {
                    u64::from(n) * u64::from(m)
                };
                if adds {
                    out = out.wrapping_add(u64::from(r!(high)) << 32 | u64::from(r!(low)));
                }
                (r!(low), r!(high)) = (out as u32, (out >> 32) as u32);
                // Small numbers are quicker, on the larger ones all are quick.
                let bits = |x: u32| {
                    let x = if signed && x >> 31 != 0 { !x } else { x };
                    32 - x.leading_zeros()
                };
                if self.shape.is_big {
                    1
                } else {
                    (if bits(n) <= 16 && bits(m) <= 16 { 3 } else { 5 }) + u64::from(adds)
                }
            }
            Op::Div { signed, d, n, m } => {
                let (a, b) = (r!(n), r!(m));
                if b == 0 && self.irq.config & 1 << 4 != 0 {
                    self.core.fault = Some(Fault::Division);
                }
                r!(d) = match (b, signed) {
                    (0, _) => 0,
                    (_, true) => (a as i32).wrapping_div(b as i32) as u32,
                    _ => a / b,
                };
                let size = |x: u32| {
                    if signed {
                        (x as i32).unsigned_abs().leading_zeros()
                    } else {
                        x.leading_zeros()
                    }
                };
                // Two to twelve cycles, by how long the result is.
                2 + u64::from((size(b).saturating_sub(size(a)) + 1).min(32)) * 10 / 32
            }
            Op::Extend { size, d, n, m, by } => {
                let value = memory::cut(r!(m).rotate_right(by.into()), size);
                r!(d) = r!(n).wrapping_add(value);
                1
            }
            Op::Turn { turn, d, m } => {
                let m = r!(m);
                r!(d) = match turn {
                    Turn::Rev => m.swap_bytes(),
                    Turn::Rev16 => m.swap_bytes().rotate_left(16),
                    Turn::RevSigned => (m as u16).swap_bytes() as i16 as u32,
                    Turn::Bits => m.reverse_bits(),
                    Turn::Zeros => m.leading_zeros(),
                };
                1
            }
            Op::MovTop { d, v } => {
                r!(d) = r!(d) & 0xFFFF | u32::from(v) << 16;
                1
            }
            Op::Insert { d, n, low, count } => {
                let mask = (!0u32 >> (32 - count)) << low;
                r!(d) = r!(d) & !mask | r!(n) << low & mask;
                1
            }
            Op::Extract { signed, d, n, low, count } => {
                let left = 32u32.saturating_sub(u32::from(low) + u32::from(count));
                let value = r!(n) << left;
                let back = 32 - u32::from(count);
                r!(d) = if signed { (value as i32 >> back) as u32 } else { value >> back };
                1
            }
            Op::Saturate { signed, d, n, bits, shift, by } => {
                let value = i64::from(self.shift(r!(n), shift, by.into()).0 as i32);
                let (low, high) = if signed {
                    (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1)
                } else {
                    (0, (1i64 << bits) - 1)
                };
                let out = value.clamp(low, high);
                self.core.q |= out != value;
                r!(d) = out as u32;
                1
            }
            Op::ReadSpecial { d, which } => {
                r!(d) = self.special(which);
                2
            }
            Op::More(op) => self.step_more(op),
            Op::WriteSpecial { n, which, flags } => {
                self.is_busy = true;
                self.set_special(which, flags, r!(n));
                2
            }
            Op::Mask { off, primask, faultmask } => {
                self.is_busy = true;
                if primask {
                    self.irq.primask = off;
                }
                if faultmask {
                    self.irq.faultmask = off;
                }
                self.irq.see();
                1
            }
            Op::Service => {
                let number = self.load(at, Size::Byte);
                let [to, from, count] = [0, 1, 2].map(|r| self.core.r[r]);
                if let Some(answer) = self.parts.service(number, to, self.core.now) {
                    // What its maker put beside the program answers at once.
                    self.core.r[0] = 0;
                    match answer {
                        Answer::Word(word) => self.core.r[0] = word,
                        Answer::Byte(byte) => self.store(to, Size::Byte, byte),
                        Answer::Copy => {
                            for k in (0..count.min(1024)).map(|k| 4 * k) {
                                let word = self.load(from.wrapping_add(k), Size::Word);
                                let at = to.wrapping_add(k).wrapping_sub(self.shape.base) as usize;
                                self.program.burn(at, &word.to_le_bytes());
                            }
                            self.core.now += u64::from(count) * (41e-6 * self.hz) as u64;
                        }
                    }
                    self.core.now += 50;
                    self.after();
                    return;
                }
                self.irq.raise(interrupts::number::SERVICE);
                if !self.irq.is_due {
                    // Nobody may answer now.
                    self.irq.pending &= !(1 << interrupts::number::SERVICE);
                    self.core.fault = Some(Fault::Break);
                }
                1
            }
            Op::Break => {
                self.core.fault = Some(Fault::Break);
                1
            }
            Op::WaitInterrupt => {
                (self.core.sleeps, self.core.is_light) = (true, false);
                1
            }
            Op::WaitEvent => {
                self.is_busy = true;
                (self.core.sleeps, self.core.is_light) = (!self.take_event(), true);
                1
            }
            Op::Event => {
                self.core.event = true;
                1
            }
        };
        self.core.now += cycles;
        if loops {
            self.skip_waiting();
        }
        if let Some(fault) = self.core.fault.take() {
            self.core.pc = at;
            self.fail(fault);
        }
        if self.wants_reset {
            self.reset(Why::Program);
        }
    }

    /// A loop that comes back to exactly how it was, and changed nothing on its way, goes on like that
    /// until something happens. So its rounds up to there don't have to be run.
    fn skip_waiting(&mut self) {
        let now = self.core.now;
        self.mark.age = self.mark.age.wrapping_add(1);
        if self.mark.is_set && self.mark.pc == self.core.pc && !self.is_busy {
            self.mark.is_set = false;
            let r = &self.core.r;
            if r[..PC] == self.mark.r[..PC] && self.flags() == self.mark.flags {
                let end = self.next.min(self.last);
                let round = now - self.mark.at;
                self.core.now += end.saturating_sub(now) / round * round;
                return;
            }
        }
        // Most loops do something, so not each of them is looked at.
        if self.mark.age % 8 == 0 {
            let mut r = [0; 16];
            r.copy_from_slice(&self.core.r[..16]);
            self.mark =
                Mark { is_set: true, pc: self.core.pc, r, flags: self.flags(), at: now, age: 0 };
            self.is_busy = false;
        }
    }

    fn align(&mut self, at: u32) {
        if at & 3 != 0 {
            self.core.fault = Some(Fault::Aligned(at));
        }
    }

    // Parts around the core.

    fn read_part(&mut self, at: u32) -> Option<u32> {
        let value = self.parts.read(at, self.core.now);
        if !self.parts.is_quiet(at, true) {
            self.after();
        }
        value
    }

    fn write_part(&mut self, at: u32, value: u32) -> bool {
        self.is_busy = true;
        let is_there = self.parts.write(at, value, self.core.now);
        if !self.parts.is_quiet(at, false) {
            self.after();
        }
        is_there
    }

    /// Follows up on what changed in the parts.
    fn after(&mut self) {
        if self.moves {
            return;
        }
        self.is_busy = true;
        self.moves = true;
        while let Some(Move { from, to, sizes }) = self.parts.next_move() {
            let size = |k: u32| [Size::Byte, Size::Half, Size::Word][k.min(2) as usize];
            let value = self.load(from, size(sizes.0));
            self.store(to, size(sizes.1), value);
        }
        self.moves = false;
        while let Some(burn) = self.parts.next_burn() {
            match burn {
                Burn::Bytes { at, value, count } => self.program.burn(at, &value.to_le_bytes()[..count]),
                Burn::Erase { from, size } => self.program.erase(from, size),
            }
        }
        self.busy = self.parts.busy();
        if self.parts.is_other_clock() {
            let now = self.core.now;
            self.begun = (now, self.moment(now));
            self.hz = self.parts.hz();
            self.parts.set_moment(self.begun);
        }
        self.waits = self.parts.waits();
        self.core.event |= self.parts.event();
        self.irq.hold(self.parts.lines());
        self.parts.pass_on(self.core.now);
        self.look_ahead();
    }

    // Time.

    fn moment(&self, cycle: u64) -> f64 {
        self.begun.1 + (cycle - self.begun.0) as f64 / self.hz
    }

    fn cycle(&self, moment: f64) -> u64 {
        self.begun.0 + ((moment - self.begun.1).max(0.0) * self.hz + 1e-3) as u64
    }

    /// Seconds since it was made.
    pub fn now(&self) -> f64 {
        self.moment(self.core.now)
    }

    /// The moment at which its pins changed last. An instruction may run a little past it.
    pub fn changed(&self) -> f64 {
        self.moment(self.parts.changed().max(self.begun.0))
    }

    /// How often the program has erased places of its flash.
    pub fn worn(&self) -> &crate::Worn {
        &self.program.worn
    }

    pub fn hz(&self) -> f64 {
        self.hz
    }

    fn sleeps_deep(&self) -> bool {
        self.core.sleeps && self.irq.sleep & 4 != 0
    }

    fn weigh(&mut self) -> bool {
        self.meter.change(self.now(), self.waited, self.parts.need(self.is_deep))
    }

    /// The charge that it has taken since its first start, in ampere seconds, and its current now.
    pub fn charge(&mut self) -> (f64, f64) {
        self.weigh();
        let need = self.meter.need;
        (self.meter.charge(self.now(), self.waited), if self.core.sleeps { need.waits } else { need.works })
    }

    /// The same by what it was at.
    pub fn spent(&mut self) -> Spent {
        self.weigh();
        self.meter.spent(self.now(), self.waited)
    }

    pub fn phase(&mut self) -> Phase {
        self.weigh();
        self.meter.phase(self.core.sleeps)
    }

    // The world around it.

    /// Pins that are joined to something, a bit for each. Others change without a stop.
    pub fn watch(&mut self, pins: u128) {
        self.parts.watch(pins, self.core.now);
        self.after();
    }

    /// Pins are counted from `PA0`: port A has 0 to 15, port B 16 to 31, and so on.
    pub fn pin(&self, pin: usize) -> Pin {
        self.parts.pin(pin)
    }

    /// Others give a pin this level.
    pub fn set_level(&mut self, pin: usize, level: bool) {
        self.parts.set_level(pin, level, self.core.now);
        self.after();
    }

    /// Answers [`Stop::Sample`]: the voltage as a part of the reference.
    pub fn give(&mut self, part: f64) {
        self.parts.give(part);
        self.after();
    }

    /// Takes what it said over its serial ports.
    pub fn said(&mut self) -> Vec<u8> {
        self.parts.said()
    }

    /// Types something to its serial port.
    pub fn hear(&mut self, bytes: &[u8]) {
        self.parts.hear(bytes, self.core.now);
        self.after();
    }

    /// Whether there is a computer at the other end of its USB port.
    pub fn plug(&mut self, is_there: bool) {
        self.parts.plug(is_there, self.core.now);
        self.after();
    }

    /// Whether it does nothing until something wakes it.
    pub fn sleeps(&self) -> bool {
        self.core.sleeps
    }

    /// What the program has turned on that isn't simulated.
    pub fn misses(&self) -> Vec<&'static str> {
        self.parts.misses()
    }

    /// Where it is.
    pub fn place(&self) -> u32 {
        self.core.pc
    }

    pub fn register(&self, r: usize) -> u32 {
        self.core.r[r]
    }
}

/// How it was at a moment, without a copy of its memory.
#[derive(Clone, Debug)]
pub struct ArmKept {
    at: u64,
    arm: Arm,
}

impl Arm {
    /// How it is now, to go back to it with [`Arm::go_back`] as often as one wants.
    pub fn keep(&mut self) -> ArmKept {
        let at = self.ram.keep();
        let ram = std::mem::replace(&mut self.ram, Memory::new(0, 0));
        let arm = self.clone();
        self.ram = ram;
        ArmKept { at, arm }
    }

    /// Goes back to a moment. What was kept after it is worth nothing any more.
    pub fn go_back(&mut self, kept: &ArmKept) {
        let mut ram = std::mem::replace(&mut self.ram, Memory::new(0, 0));
        ram.go_back(kept.at);
        self.clone_from(&kept.arm);
        self.ram = ram;
    }

    /// Nobody goes back to before this moment any more.
    pub fn forget(&mut self, before: &ArmKept) {
        self.ram.forget(before.at);
    }
}
