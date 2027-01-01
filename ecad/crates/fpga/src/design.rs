//! What a bitstream makes of a chip: cells and the nets between them. Every kind of chip ends up as this.

/// Between cells. Two are always there: [`LOW`] and [`HIGH`].
pub type Net = u32;

pub const LOW: Net = 0;
pub const HIGH: Net = 1;

/// Four inputs, and a bit of the table for each of their states. The first input counts one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lut {
    pub from: [Net; 4],
    pub table: u16,
    pub to: Net,
}

/// High if two of the three are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Carry {
    pub from: [Net; 2],
    pub carry: Net,
    pub to: Net,
}

/// A clock edge.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Edge {
    pub clock: Net,
    pub falls: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Reset {
    /// At the clock edge, and only while it is enabled.
    Enabled,
    /// At the clock edge, also if it isn't enabled.
    Clocked,
    /// At once.
    AtOnce,
}

/// A flip-flop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Flip {
    pub edge: Edge,
    pub from: Net,
    pub enable: Net,
    pub reset: Net,
    pub how: Reset,
    /// What the reset makes of it, and how it is when the chip wakes up.
    pub sets: bool,
    pub starts: bool,
    pub to: Net,
}

/// Follows while it is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Latch {
    pub from: Net,
    pub open: Net,
    pub to: Net,
}

/// Two numbers multiplied. Both are as long as they are; the result is cut off at its own length.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Product {
    pub a: Vec<Net>,
    pub b: Vec<Net>,
    /// Whether the highest bit of each counts negative.
    pub signed: [bool; 2],
    pub to: Vec<Net>,
}

/// Two numbers and a carry added.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Sum {
    pub a: Vec<Net>,
    pub b: Vec<Net>,
    pub carry: Net,
    /// One longer than the numbers, if the carry at the end matters.
    pub to: Vec<Net>,
}

/// A port of a memory. Its address leads to a bit, and each data line is so many bits behind that.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Port {
    /// None if it has no clock: then it reads all the time.
    pub edge: Option<Edge>,
    /// All have to be high.
    pub enable: Vec<Net>,
    /// Each line, and how many bits it goes on by: a power of two.
    pub address: Vec<(Net, u32)>,
    /// Each line, and its distance, less than 64.
    pub data: Vec<(Net, u8)>,
    pub does: Does,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Does {
    /// What the output is while the net is high at a clock edge, by a reset.
    Reads { clear: Net },
    /// A line for each data line; only where it is high something is written.
    Writes { mask: Vec<Net> },
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Memory {
    pub bits: Vec<u64>,
    pub ports: Vec<Port>,
}

/// Something that gives a clock.
#[derive(Clone, PartialEq, Debug)]
pub enum Clock {
    /// It runs by itself while the net is high.
    Own { hertz: f64, runs: Net, to: Net },
    /// It makes others out of one.
    Loop(Loop),
}

/// A phase locked loop.
#[derive(Clone, PartialEq, Debug)]
pub struct Loop {
    pub reference: Net,
    /// The net, its frequency by that of the reference, and how late it is as a part of its period.
    pub to: Vec<(Net, f64, f64)>,
    pub locked: Option<Net>,
    /// Low while it is held.
    pub runs: Net,
    /// While it is high, the outputs are the reference.
    pub bypass: Net,
}

/// A pin of the chip.
#[derive(Clone, PartialEq, Debug)]
pub struct Pad {
    /// Which one, by the count of the chip.
    pub pad: usize,
    /// The net that gets its level.
    pub level: Option<Net>,
    /// The pin it is compared with, if it is one of a pair.
    pub against: Option<usize>,
    pub out: Net,
    /// It drives while this is high.
    pub drives: Net,
    /// Resistors to the supply and to ground.
    pub pulls_up: Option<f64>,
    pub pulls_down: Option<f64>,
    /// It only ever pulls down.
    pub is_open: bool,
    /// It pulls down with this current, as a driver for lamps.
    pub sinks: Option<f64>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Design {
    pub nets: u32,
    pub luts: Vec<Lut>,
    pub carries: Vec<Carry>,
    pub flips: Vec<Flip>,
    pub latches: Vec<Latch>,
    pub products: Vec<Product>,
    pub sums: Vec<Sum>,
    pub memories: Vec<Memory>,
    pub clocks: Vec<Clock>,
    pub pads: Vec<Pad>,
    /// The chip starts again with another bitstream when the first rises; the others say which one.
    pub starts_again: Option<(Net, Vec<Net>)>,
    /// What the bitstream uses that isn't simulated.
    pub lacks: Vec<&'static str>,
}

impl Design {
    pub fn new() -> Design {
        Design { nets: 2, ..Design::default() }
    }

    pub fn net(&mut self) -> Net {
        self.nets += 1;
        self.nets - 1
    }

    pub fn bus(&mut self, count: usize) -> Vec<Net> {
        (0..count).map(|_| self.net()).collect()
    }

    pub fn not(&mut self, net: Net) -> Net {
        match net {
            LOW => HIGH,
            HIGH => LOW,
            _ => self.lut(&[net], |v| !v[0]),
        }
    }

    /// A net that is a function of up to four others.
    pub fn lut(&mut self, from: &[Net], table: impl Fn(&[bool]) -> bool) -> Net {
        let mut all = [LOW; 4];
        all[..from.len()].copy_from_slice(from);
        let table = (0..16u16).fold(0, |out, k| {
            let bits = [0, 1, 2, 3].map(|b| k >> b & 1 != 0);
            out | u16::from(table(&bits[..from.len()])) << k
        });
        let to = self.net();
        self.luts.push(Lut { from: all, table, to });
        to
    }
}
