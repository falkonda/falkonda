//! An FPGA of any family that is known, as the board around it sees it: its pins, and how it loads its design.

use crate::design::Design;
use crate::{ecp5, ice40};

/// What a pin is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    /// For the design, by its place among [`Part::pins`].
    Pin(usize),
    /// Holds the chip in reset while it is low.
    Reset,
    /// Low until the chip has its design. The same count goes on with it.
    Done,
}

/// The pins over which a chip reads its design, by their places among [`Part::pins`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Loads {
    pub out: usize,
    pub into: usize,
    pub clock: usize,
    pub select: usize,
}

/// What [`Scan::go_on`] has found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Found {
    More,
    /// The chip has heard enough, so that [`Part::read`] tells more.
    Enough,
    /// Nothing that begins like a bitstream.
    Nothing,
}

/// One that somebody can buy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Ice40(ice40::Part),
    Ecp5(ecp5::Part),
}

/// The contents of a bitstream.
#[derive(Clone, Debug)]
pub enum Bits {
    Ice40(Box<ice40::Bits>),
    Ecp5(Box<ecp5::Bits>),
}

/// What came of reading.
#[derive(Debug)]
pub enum Read {
    Done(Bits),
    /// It goes on behind these bytes.
    More,
    /// Another one from this place of the flash on is to be read instead.
    Goes(u32),
    /// Bytes that are not a bitstream, or damaged, and why.
    Bad(&'static str),
}

/// Goes through a bitstream while it comes in.
#[derive(Clone, Debug)]
pub enum Scan {
    Ice40(ice40::bits::Scan),
    Ecp5(ecp5::bits::Scan),
}

/// Whether plain bytes are a design for an FPGA, by their beginning.
pub fn is_design(bytes: &[u8]) -> bool {
    let begin = &bytes[..bytes.len().min(1 << 12)];
    ice40::bits::begin(begin).is_some() || ecp5::bits::begin(begin).is_some()
}

/// The clock with which an iCE40 reads, by what the design asks for, in hertz: for the UltraPlus and its like the
/// typical ones of their data sheet, table 4.24, and for the older ones from memory.
const ICE40: [[f64; 3]; 2] = [[7.5e6, 24e6, 40e6], [12e6, 33e6, 53e6]];
/// The same for an ECP5, by the bits that Project Trellis knows.
const ECP5: [(u8, f64); 6] = [(0x00, 2.4e6), (0x01, 4.8e6), (0x20, 9.7e6), (0x30, 19.4e6), (0x38, 38.8e6), (0x3B, 62e6)];

macro_rules! both {
    ($self:expr, $part:ident => $does:expr) => {
        match $self {
            Part::Ice40($part) => $does,
            Part::Ecp5($part) => $does,
        }
    };
}

impl Part {
    /// The chip that a part is, by what is written at it, in capitals.
    pub fn of(names: &str) -> Option<Part> {
        ice40::Part::of(names).map(Part::Ice40).or_else(|| ecp5::Part::of(names).map(Part::Ecp5))
    }

    pub fn name(&self) -> &'static str {
        both!(self, p => p.name)
    }

    /// Takes the package that pads with these numbers fit best, if the name doesn't tell.
    pub fn with(self, numbers: &[&str]) -> Part {
        match self {
            Part::Ice40(p) => Part::Ice40(p.with(numbers)),
            Part::Ecp5(p) => Part::Ecp5(p.with(numbers)),
        }
    }

    pub fn package(&self) -> Option<&'static str> {
        both!(self, p => p.package())
    }

    /// The pins that a design can use, each by its name and by the count of the chip, as in [`crate::design::Pad`].
    pub fn pins(&self) -> Vec<(&'static str, usize)> {
        both!(self, p => p.pins())
    }

    /// What a pad is, by its number and by what it is called, if that is written at it.
    pub fn leg(&self, number: &str, name: &str) -> Option<Use> {
        both!(self, p => p.leg(number, name))
    }

    /// The bank of a pin, whose supply it gets.
    pub fn bank(&self, pin: usize) -> Option<usize> {
        both!(self, p => p.bank(pin))
    }

    /// The bank that a pad brings the supply of.
    pub fn supplies(&self, number: &str, name: &str) -> Option<usize> {
        match self {
            Part::Ice40(p) => p.supplies(number, name),
            Part::Ecp5(p) => p.supplies(name),
        }
    }

    /// The pins at the flash.
    pub fn loads(&self) -> Option<Loads> {
        both!(self, p => p.loads())
    }

    pub fn scan(&self) -> Scan {
        match self {
            Part::Ice40(_) => Scan::Ice40(Default::default()),
            Part::Ecp5(_) => Scan::Ecp5(Default::default()),
        }
    }

    /// Reads a bitstream from its first byte on.
    pub fn read(&self, bytes: &[u8]) -> Read {
        match self {
            Part::Ice40(_) => match ice40::bits::read(bytes) {
                ice40::bits::Read::Done(bits) => Read::Done(Bits::Ice40(bits)),
                ice40::bits::Read::More => Read::More,
                ice40::bits::Read::Goes(to) => Read::Goes(to),
                ice40::bits::Read::Bad(why) => Read::Bad(why),
            },
            Part::Ecp5(_) => match ecp5::bits::read(bytes) {
                ecp5::bits::Read::Done(bits) => Read::Done(Bits::Ecp5(bits)),
                ecp5::bits::Read::More => Read::More,
                ecp5::bits::Read::Goes(to) => Read::Goes(to),
                ecp5::bits::Read::Bad(why) => Read::Bad(why),
            },
        }
    }

    /// Whether a design is for this chip.
    pub fn takes(&self, bits: &Bits) -> bool {
        match (self, bits) {
            (Part::Ice40(p), Bits::Ice40(b)) => p.die == b.die,
            (Part::Ecp5(p), Bits::Ecp5(b)) => p.id == b.id,
            _ => false,
        }
    }

    /// Bits a second while it loads, by [`Scan::speed`].
    pub fn speed(&self, asked: u8) -> f64 {
        match self {
            Part::Ice40(p) => {
                let is_new = matches!(p.die, ice40::Die::D5k | ice40::Die::U4k | ice40::Die::Lm4k);
                ICE40[usize::from(is_new)][usize::from(asked.min(2))]
            }
            Part::Ecp5(_) => {
                let clock = ECP5.iter().find(|s| s.0 == asked & 0x3F).map_or(2.4e6, |s| s.1);
                clock * f64::from(1u8 << (asked >> 6))
            }
        }
    }

    /// What it says to the flash to read from a place on.
    pub fn asks(&self, from: u32) -> Vec<u8> {
        let [_, a, b, c] = from.to_be_bytes();
        match self {
            Part::Ice40(_) => vec![0x0B, a, b, c, 0],
            // From memory.
            Part::Ecp5(_) => vec![0x03, a, b, c],
        }
    }

    /// Whether it wakes the flash before, and puts it to sleep behind it if the design doesn't say no.
    pub fn wakes_flash(&self) -> bool {
        matches!(self, Part::Ice40(_))
    }

    /// Whether somebody else can send the design, bit by bit, if its select is low at the start.
    pub fn listens(&self) -> bool {
        matches!(self, Part::Ice40(_))
    }

    /// From a clock at a pin to the change at another one, in seconds: the sum of what IceStorm's tables give for the
    /// usual way, in the middle between quick and slow chips. That of the ECP5 is what nextpnr says for a small design.
    pub fn delay(&self) -> f64 {
        match self {
            Part::Ice40(p) => match p.die {
                ice40::Die::D5k | ice40::Die::U4k => 10e-9,
                _ if p.name.contains("LP") => 8e-9,
                _ => 6.5e-9,
            },
            Part::Ecp5(_) => 6.5e-9,
        }
    }

    /// Seconds from power or reset until it looks for its design. That of the ECP5 is from memory.
    pub fn wait(&self) -> f64 {
        match self {
            Part::Ice40(p) => match p.die {
                ice40::Die::D384 | ice40::Die::D1k => 800e-6,
                _ => 1200e-6,
            },
            Part::Ecp5(_) => 10e-3,
        }
    }
}

impl Bits {
    /// The chips as a design names them.
    pub fn usual(&self) -> &'static str {
        match self {
            Bits::Ice40(b) => match b.die {
                ice40::Die::D384 => "iCE40LP384",
                ice40::Die::D1k => "iCE40HX1K or LP1K",
                ice40::Die::D8k => "iCE40HX8K, LP8K, HX4K or LP4K",
                ice40::Die::D5k => "iCE40UP5K",
                ice40::Die::U4k => "iCE5LP4K",
                ice40::Die::Lm4k => "iCE5LM4K",
            },
            Bits::Ecp5(b) => ecp5::named(b.id).unwrap_or("another ECP5"),
        }
    }

    /// How many bytes it takes in the flash.
    pub fn length(&self) -> usize {
        match self {
            Bits::Ice40(b) => b.length,
            Bits::Ecp5(b) => b.length,
        }
    }

    /// As [`Scan::speed`] at its end.
    pub fn speed(&self) -> u8 {
        match self {
            Bits::Ice40(b) => b.speed,
            Bits::Ecp5(b) => b.speed,
        }
    }

    pub fn keeps_flash_awake(&self) -> bool {
        match self {
            Bits::Ice40(b) => b.keeps_flash_awake,
            Bits::Ecp5(_) => true,
        }
    }

    pub fn build(&self) -> Design {
        match self {
            Bits::Ice40(b) => ice40::build(ice40::Chip::of(b.die), b),
            Bits::Ecp5(b) => ecp5::build(ecp5::Chip::of(b.die), b),
        }
    }
}

impl Scan {
    /// `bytes` are all from the first one on.
    pub fn go_on(&mut self, bytes: &[u8]) -> Found {
        match self {
            Scan::Ice40(s) => s.go_on(bytes),
            Scan::Ecp5(s) => s.go_on(bytes),
        }
    }

    /// Whether these bytes begin like a bitstream of this family.
    pub fn is_begun(&self, bytes: &[u8]) -> bool {
        match self {
            Scan::Ice40(_) => ice40::bits::begin(bytes).is_some(),
            Scan::Ecp5(_) => ecp5::bits::begin(bytes).is_some(),
        }
    }

    /// The clock that the design has asked for until now, as [`Part::speed`] takes it.
    pub fn speed(&self) -> u8 {
        match self {
            Scan::Ice40(s) => s.speed,
            Scan::Ecp5(s) => s.speed,
        }
    }
}
