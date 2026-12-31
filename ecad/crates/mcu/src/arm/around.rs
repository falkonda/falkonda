//! What stands around the core: the parts of one family of chips. A family is a struct with the same methods and the
//! same few fields as the others, and one line in [`Around`] and in `each!`.

use super::{four, nrf, stm32};
use crate::meter::Need;
use crate::{Pin, Stop};

/// What the core has to know of its chip.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    /// Bytes for the program, and the address that it has.
    pub flash: usize,
    pub base: u32,
    /// Where the table is that it begins with, behind the first byte of the flash.
    pub start: u32,
    /// Bytes of memory, and of that which only the processor can reach.
    pub ram: usize,
    pub close: usize,
    /// It has a Cortex-M4 and not an M3.
    pub is_big: bool,
    /// The bits of a priority that are there.
    pub bits: u8,
    /// What the core is set to when it starts.
    pub config: u32,
}

/// Why it begins again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Why {
    Power,
    /// Its reset pin was low.
    Pin,
    /// A watchdog.
    Guard,
    /// The program wished it.
    Program,
}

/// One thing to move without the processor (DMA).
#[derive(Clone, Copy, Debug)]
pub(super) struct Move {
    pub from: u32,
    pub to: u32,
    /// Bytes to read and to write, as powers of two.
    pub sizes: (u32, u32),
}

/// A change of the flash. Places count from its first byte.
#[derive(Clone, Copy, Debug)]
pub(super) enum Burn {
    /// So many bytes of a number. Only ones become zeros.
    Bytes { at: usize, value: u32, count: usize },
    Erase { from: usize, size: usize },
}

/// How a call to a program of the maker ends.
#[derive(Clone, Copy, Debug)]
pub(super) enum Answer {
    Word(u32),
    /// A byte at the place that the program has named, and that all went well.
    Byte(u32),
    /// So many words as the third value says are written to the flash.
    Copy,
}

/// Cycles that the flash makes the processor wait.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Waits {
    /// For what it reads, and for the first instruction behind a jump.
    pub data: u64,
    pub jump: u64,
    /// It remembers the last lines of 16 bytes, and those cost nothing.
    pub is_cached: bool,
}

#[derive(Clone, Debug)]
pub(super) enum Around {
    /// STM32F1.
    One(stm32::Parts),
    /// nRF52.
    Nrf(Box<nrf::Parts>),
    /// STM32F4.
    Four(Box<four::Parts>),
}

/// Calls the same on each family.
macro_rules! each {
    ($around:expr, $it:ident => $does:expr) => {
        match $around {
            Around::One($it) => $does,
            Around::Nrf($it) => $does,
            Around::Four($it) => $does,
        }
    };
}

/// Fields and methods that are the same for all.
macro_rules! passes {
    ($($(#[$note:meta])* $name:ident($($arg:ident: $kind:ty),*) -> $out:ty;)*) => {
        $($(#[$note])* #[inline]
        pub fn $name(&mut self, $($arg: $kind),*) -> $out {
            each!(self, p => p.$name($($arg),*))
        })*
    };
}

impl Around {
    passes! {
        /// Begins again, but keeps what is around it and what a battery would keep.
        reset(now: u64, why: Why) -> ();
        /// The cycle at which something happens next.
        next() -> u64;
        /// Does all that is due.
        look(now: u64) -> ();
        /// A whole word. None if nothing is at this address.
        read(at: u32, now: u64) -> Option<u32>;
        /// Gives whether anything is at this address.
        write(at: u32, value: u32, now: u64) -> bool;
        /// What its maker wrote into the chip.
        system(at: u32) -> Option<u32>;
        /// The program writes to its flash. Gives whether it may be asked for that at all.
        store_flash(at: usize, count: usize, value: u32, now: u64) -> bool;
        /// The next change of the flash that this makes.
        next_burn() -> Option<Burn>;
        next_move() -> Option<Move>;
        waits() -> Waits;
        /// The lines that ask for the processor, a bit for each.
        lines() -> u128;
        /// Passes on what somebody typed.
        pass_on(now: u64) -> ();
        watch(pins: u128, now: u64) -> ();
        set_level(pin: usize, level: bool, now: u64) -> ();
        /// Answers the question for a voltage, as a part of the whole.
        give(part: f64) -> ();
        said() -> Vec<u8>;
        hear(bytes: &[u8], now: u64) -> ();
    }

    /// Whether nothing else follows from reading a register, or from writing it.
    #[inline]
    pub fn is_quiet(&self, at: u32, is_read: bool) -> bool {
        each!(self, p => p.is_quiet(at, is_read))
    }

    /// The program calls what the maker of the chip put beside it, by a number and with a first value. None if
    /// that is a call to itself.
    pub fn service(&mut self, number: u32, first: u32, now: u64) -> Option<Answer> {
        match self {
            Around::Nrf(p) => p.service(number, first, now),
            _ => None,
        }
    }

    /// The program writes to where [`Around::system`] reads. Gives whether it may.
    pub fn store_system(&mut self, at: u32, value: u32, now: u64) -> bool {
        match self {
            Around::Nrf(p) => p.store_system(at, value, now),
            _ => false,
        }
    }

    pub fn pin(&self, pin: usize) -> Pin {
        each!(self, p => p.pin(pin))
    }

    /// What the program has turned on that isn't simulated.
    pub fn misses(&self) -> Vec<&'static str> {
        each!(self, p => p.misses())
    }

    /// The current that it takes, at 3.3 V and 25 °C.
    pub fn need(&self, is_deep: bool) -> Need {
        each!(self, p => p.need(is_deep))
    }

    /// Up to this cycle the flash is at work and gives nothing.
    pub fn busy(&self) -> u64 {
        each!(self, p => p.busy)
    }

    pub fn hz(&self) -> f64 {
        each!(self, p => p.hz)
    }

    /// When its pins changed last.
    pub fn changed(&self) -> u64 {
        each!(self, p => p.changed)
    }

    /// What the world around it has to know.
    pub fn stop(&mut self) -> &mut Option<Stop> {
        each!(self, p => &mut p.stop)
    }

    pub fn wants_reset(&self) -> bool {
        each!(self, p => p.wants_reset)
    }

    /// The clock changed, so what is counted in cycles has to be looked at again.
    pub fn is_other_clock(&mut self) -> bool {
        each!(self, p => std::mem::take(&mut p.is_other_clock))
    }

    /// An event for a processor that waits for one.
    pub fn event(&mut self) -> bool {
        each!(self, p => std::mem::take(&mut p.event))
    }

    /// Its clock stands still in a deep sleep, and only a slow one goes on.
    pub fn stands(&self) -> bool {
        matches!(self, Around::Four(p) if p.stands())
    }

    /// The processor goes to a deep sleep at this cycle, or comes back from it.
    pub fn sleep_deep(&mut self, is_deep: bool, now: u64) {
        if let Around::Four(p) = self {
            p.sleep_deep(is_deep, now);
        }
    }

    /// A cycle and its moment in seconds, from which on others are counted.
    pub fn set_moment(&mut self, begun: (u64, f64)) {
        if let Around::Four(p) = self {
            p.set_moment(begun);
        }
    }

    /// Whether there is a computer at the other end of its USB port.
    pub fn plug(&mut self, is_there: bool, now: u64) {
        match self {
            Around::One(_) => {}
            Around::Nrf(p) => p.plug(is_there, now),
            Around::Four(p) => p.plug(is_there, now),
        }
    }

    /// The moment at which something happens while its clock stands still.
    pub fn next_moment(&self) -> f64 {
        match self {
            Around::Four(p) => p.next_moment(),
            _ => f64::INFINITY,
        }
    }

    pub fn look_slowly(&mut self, moment: f64, now: u64) {
        if let Around::Four(p) = self {
            p.look_slowly(moment, now);
        }
    }
}
