//! What the bits of a chip join. It goes backwards: from the pins that the design drives to the cells they come from,
//! and from those on, so that only what matters is looked at.

use super::chip::{Name, Tables, Tile, Wire};
use super::{Bits, Chip};
use crate::design::*;
use std::collections::{HashMap, HashSet};

/// Where a wire comes from in the end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum End {
    /// Nothing drives it.
    Free,
    Fixed(bool),
    /// A cell, at this wire.
    Made(Wire),
}

/// A cell that is to be made. The numbers count those at one place.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Cell {
    Table(u8),
    Mux(u8),
    Sum(u8),
    Flip(u8),
    Memory,
    Product,
    Loop,
    Pin(char),
    Logic(char),
    Own,
    Gate(Name),
    Divider(u8),
}

pub(super) struct Work<'a> {
    pub chip: &'a Chip,
    pub bits: &'a Bits,
    pub tables: &'static Tables,
    ends: HashMap<Wire, End>,
    nets: HashMap<Wire, Net>,
    /// Cells that are known, and those of them that are still to be made.
    known: HashSet<(i16, i16, Cell)>,
    next: Vec<(i16, i16, Cell)>,
    pub design: Design,
    /// High while a signal of the design holds all flip-flops.
    all: Net,
}

/// The cells and nets that a bitstream makes of its chip.
pub fn build(chip: &Chip, bits: &Bits) -> Design {
    let mut work = Work {
        chip,
        bits,
        tables: Tables::get(),
        ends: HashMap::new(),
        nets: HashMap::new(),
        known: HashSet::new(),
        next: Vec::new(),
        design: Design::new(),
        all: LOW,
    };
    work.reset_of_all();
    work.pins();
    while let Some((x, y, cell)) = work.next.pop() {
        match cell {
            Cell::Table(k) => work.table(x, y, k),
            Cell::Mux(k) => work.mux(x, y, k),
            Cell::Sum(s) => work.sum(x, y, s),
            Cell::Flip(k) => work.flip(x, y, k),
            Cell::Memory => work.memory(x, y),
            Cell::Product => work.product(x, y),
            Cell::Loop => work.clock_loop(x, y),
            Cell::Own => work.own_clock(x, y),
            Cell::Gate(name) => work.gate(name),
            Cell::Divider(k) => work.divider(x, y, k),
            Cell::Logic(letter) => work.pin_logic(x, y, letter),
            // Its level is there already.
            Cell::Pin(_) => {}
        }
    }
    work.levels();
    work.design
}

impl<'a> Work<'a> {
    pub fn wire(&self, x: i16, y: i16, name: &str) -> Option<Wire> {
        Some(Wire { x, y, name: self.tables.name(name)? })
    }

    pub fn lacks(&mut self, what: &'static str) {
        if !self.design.lacks.contains(&what) {
            self.design.lacks.push(what);
        }
    }

    pub fn tile(&self, x: i16, y: i16, kind: &str) -> Option<&'a Tile> {
        self.chip.tile(usize::try_from(x).ok()?, usize::try_from(y).ok()?, kind)
    }

    pub fn is(&self, tiles: &[&Tile], name: &str, value: &str) -> bool {
        self.chip.is(self.bits, tiles, name, value)
    }

    /// What drives a wire directly.
    pub fn before(&self, wire: Wire) -> Option<Wire> {
        let name = self.tables.names[wire.name as usize].as_str();
        let at = |name: &str| self.wire(wire.x, wire.y, name);
        match name.as_bytes() {
            // The bits of its switch say something else while the cell adds.
            [b'F', k @ b'0'..=b'7'] => {
                let (slice, tile) = ((k - b'0') / 2, self.tile(wire.x, wire.y, "PLC2")?);
                if self.is(&[tile], &format!("SLICE{}.MODE", letter(slice)), "CCU2") {
                    return at(&format!("{name}_SLICE"));
                }
            }
            // The third part hands on what the first two write into their memory.
            [b'W', ..] if name.ends_with("C_SLICE") => {
                let of = [
                    ("WDO0C", "C5"), ("WDO1C", "A5"), ("WDO2C", "D5"), ("WDO3C", "B5"),
                    ("WADO0C", "D4"), ("WADO1C", "B4"), ("WADO2C", "C4"), ("WADO3C", "A4"),
                ];
                if let Some((_, from)) = of.iter().find(|o| name.strip_suffix("_SLICE") == Some(o.0)) {
                    return at(&format!("{from}_SLICE"));
                }
            }
            _ => {}
        }
        self.chip.driver(self.bits, wire)
    }

    pub fn end(&mut self, wire: Wire) -> End {
        if let Some(end) = self.ends.get(&wire) {
            return *end;
        }
        let (mut at, mut steps) = (wire, 0);
        let end = loop {
            match self.before(at) {
                Some(from) if steps < 1000 => at = from,
                _ => break self.last(at),
            }
            steps += 1;
        };
        self.ends.insert(wire, end);
        end
    }

    /// What a wire without a driver is.
    fn last(&self, wire: Wire) -> End {
        let name = self.tables.names[wire.name as usize].as_str();
        if self.maker(wire).is_some() {
            return End::Made(wire);
        }
        // Inputs of the blocks beside the logic can have a fixed level.
        let (x, y) = (i32::from(wire.x), i32::from(wire.y));
        let choice = self.chip.choice(self.bits, &self.chip.around(x..=x, y..=y), &format!("CIB.{name}MUX"));
        match choice {
            // Clocks and resets are high there, whatever Trellis calls it.
            Some("0") => End::Fixed(name.starts_with("JCLK") || name.starts_with("JLSR")),
            Some("1") => End::Fixed(true),
            _ => End::Free,
        }
    }

    /// The cell that has an output with this name.
    fn maker(&self, wire: Wire) -> Option<Cell> {
        let name = self.tables.names[wire.name as usize].as_str();
        let (own, kind) = name.rsplit_once('_')?;
        let count = |rest: &str| rest.parse::<u8>().ok();
        let part = |rest: &str| rest.bytes().next().filter(|b| (b'A'..=b'D').contains(b)).map(|b| b - b'A');
        match kind {
            "SLICE" => {
                let adds = |s: u8| {
                    let tile = self.tile(wire.x, wire.y, "PLC2");
                    tile.is_some_and(|t| self.is(&[t], &format!("SLICE{}.MODE", letter(s)), "CCU2"))
                };
                if let Some(k) = own.strip_prefix('Q').and_then(count) {
                    Some(Cell::Flip(k))
                } else if let Some(k) = own.strip_prefix('F').and_then(count) {
                    Some(if adds(k / 2) { Cell::Sum(k / 2) } else { Cell::Table(k) })
                } else if let Some(s) = own.strip_prefix("F5").and_then(part) {
                    Some(Cell::Mux(2 * s))
                } else if let Some(s) = own.strip_prefix("FX").filter(|r| r.len() == 1).and_then(part) {
                    Some(Cell::Mux(2 * s + 1))
                } else {
                    let rest = own.strip_prefix("FCO")?;
                    Some(Cell::Sum(if rest.is_empty() { 3 } else { part(rest)? }))
                }
            }
            "EBR" => own.starts_with("JDO").then_some(Cell::Memory),
            "MULT18" => ["JP", "JSRO", "JRO", "JSIGNEDP"].iter().any(|b| own.starts_with(b)).then_some(Cell::Product),
            "PLL" => ["JCLKO", "JLOCK", "JINTLOCK", "CLKINTFB"].iter().any(|b| own.starts_with(b)).then_some(Cell::Loop),
            "PIO" => own.strip_prefix("JPADDI")?.chars().next().map(Cell::Pin),
            "IOLOGIC" | "SIOLOGIC" => {
                let is = ["IOLDO", "IOLDOD", "IOLTO", "JRXDATA", "JINFF", "INDD", "JCFLAG"].iter().any(|b| own.starts_with(b));
                own.chars().last().filter(|l| is && ('A'..='D').contains(l)).map(Cell::Logic)
            }
            "OSC" => (own == "G_JOSC").then_some(Cell::Own),
            _ if kind.contains("DCC") || kind.starts_with("DCS") => (own == "G_CLKO" || own == "G_DCSOUT").then_some(Cell::Gate(wire.name)),
            _ if kind.starts_with("CLKDIV") => (own == "JCDIVX").then(|| count(&kind[6..]).map(Cell::Divider)).flatten(),
            _ => None,
        }
    }

    /// The net that a cell drives at one of its wires. The cell is made later, if it isn't yet.
    pub fn made(&mut self, wire: Wire) -> Net {
        if let Some(net) = self.nets.get(&wire) {
            return *net;
        }
        let net = self.design.net();
        self.nets.insert(wire, net);
        if let Some(cell) = self.maker(wire)
            && self.known.insert((wire.x, wire.y, cell))
        {
            self.next.push((wire.x, wire.y, cell));
        }
        net
    }

    /// The net at an input. None if nothing is joined to it.
    pub fn joined(&mut self, x: i16, y: i16, name: &str) -> Option<Net> {
        let wire = self.wire(x, y, name)?;
        match self.end(wire) {
            End::Free => None,
            End::Fixed(is_high) => Some(if is_high { HIGH } else { LOW }),
            End::Made(from) => Some(self.made(from)),
        }
    }

    /// The net at an input. All are high while nothing is joined to them.
    pub fn input(&mut self, x: i16, y: i16, name: &str) -> Net {
        self.joined(x, y, name).unwrap_or(HIGH)
    }

    pub fn inputs(&mut self, x: i16, y: i16, count: usize, name: impl Fn(usize) -> String) -> Vec<Net> {
        (0..count).map(|k| self.input(x, y, &name(k))).collect()
    }

    /// The net of an output.
    pub fn output(&mut self, x: i16, y: i16, name: &str) -> Net {
        match self.wire(x, y, name) {
            Some(wire) => self.made(wire),
            None => self.design.net(),
        }
    }

    pub fn copy(&mut self, from: Net, to: Net) {
        self.design.luts.push(Lut { from: [from, LOW, LOW, LOW], table: 0xAAAA, to });
    }

    /// An input that can be turned round or held at a level: what is chosen is its own name, `INV`, `0` or `1`.
    pub fn turned(&mut self, tiles: &[&Tile], choice: &str, net: Net) -> Net {
        match self.chip.choice(self.bits, tiles, choice) {
            Some("INV") => self.design.not(net),
            Some("0") => LOW,
            Some("1") => HIGH,
            _ => net,
        }
    }

    /// An input of a slice that comes over one of two wires, which the setting belongs to.
    fn shared(&mut self, tile: &Tile, x: i16, y: i16, name: &str, slice: u8) -> Option<(Net, usize)> {
        let first = self.wire(x, y, &format!("MUX{name}{slice}"))?;
        let wire = self.before(first)?;
        let which = usize::from(self.tables.names[wire.name as usize].ends_with('1'));
        let net = match self.end(wire) {
            End::Free => return None,
            End::Fixed(is_high) => if is_high { HIGH } else { LOW },
            End::Made(from) => self.made(from),
        };
        // A clock is turned round at its edge.
        Some((if name == "CLK" { net } else { self.turned(&[tile], &format!("{name}{which}.{name}MUX"), net) }, which))
    }

    fn word(&self, tile: &Tile, k: u8) -> u16 {
        let name = format!("SLICE{}.K{}.INIT", letter(k / 2), k % 2);
        self.chip.word(self.bits, &[tile], &name).unwrap_or(0) as u16
    }

    fn four(&mut self, x: i16, y: i16, k: u8) -> [Net; 4] {
        ["A", "B", "C", "D"].map(|n| self.input(x, y, &format!("{n}{k}_SLICE")))
    }

    fn table(&mut self, x: i16, y: i16, k: u8) {
        let Some(tile) = self.tile(x, y, "PLC2") else { return };
        let (from, table) = (self.four(x, y, k), self.word(tile, k));
        let to = self.output(x, y, &format!("F{k}_SLICE"));
        let slice = letter(k / 2);
        if k < 4 && self.is(&[tile], &format!("SLICE{slice}.MODE"), "DPRAM") {
            return self.small_memory(tile, x, y, k, from, table, to);
        }
        self.design.luts.push(Lut { from, table, to });
    }

    /// A table whose bits can be written.
    #[allow(clippy::too_many_arguments)]
    fn small_memory(&mut self, tile: &Tile, x: i16, y: i16, k: u8, from: [Net; 4], table: u16, to: Net) {
        let slice = letter(k / 2);
        let clock = self.input(x, y, &format!("WCK{}_SLICE", k / 2));
        let edge = Edge { clock, falls: self.is(&[tile], "CLK1.CLKMUX", "INV") };
        let writes = self.input(x, y, &format!("WRE{}_SLICE", k / 2));
        let writes = self.turned(&[tile], "SLICEA.WREMUX", writes);
        let data = self.input(x, y, &format!("WD{}{slice}_SLICE", k % 2));
        let to_write = [3, 1, 2, 0].map(|a| self.input(x, y, &format!("WAD{a}{slice}_SLICE")));
        let lines = |all: [Net; 4]| all.into_iter().zip([1, 2, 4, 8]).collect::<Vec<_>>();
        let reads = Port { edge: None, enable: Vec::new(), address: lines(from), data: vec![(to, 0)], does: Does::Reads { clear: LOW } };
        let writes = Port { edge: Some(edge), enable: vec![writes], address: lines(to_write), data: vec![(data, 0)], does: Does::Writes { mask: vec![HIGH] } };
        self.design.memories.push(Memory { bits: vec![u64::from(table)], ports: vec![reads, writes] });
    }

    /// Chooses between two tables, or between two of these.
    fn mux(&mut self, x: i16, y: i16, k: u8) {
        let slice = letter(k / 2);
        let choice = self.input(x, y, &format!("M{k}_SLICE"));
        let (low, high, to) = if k % 2 == 0 {
            (format!("F{k}_SLICE"), format!("F{}_SLICE", k + 1), format!("F5{slice}_SLICE"))
        } else {
            (format!("FXA{slice}_SLICE"), format!("FXB{slice}_SLICE"), format!("FX{slice}_SLICE"))
        };
        let (low, high) = (self.input(x, y, &low), self.input(x, y, &high));
        let to = self.output(x, y, &to);
        // high where it is chosen, else low
        self.design.luts.push(Lut { from: [low, high, choice, LOW], table: 0xCACA, to });
    }

    /// Two bits of a sum.
    fn sum(&mut self, x: i16, y: i16, s: u8) {
        let Some(tile) = self.tile(x, y, "PLC2") else { return };
        let slice = letter(s);
        // The line for the carry goes through all slices, also through those that don't add.
        if !self.is(&[tile], &format!("SLICE{slice}.MODE"), "CCU2") {
            let to = self.output(x, y, &if s == 3 { "FCO_SLICE".to_owned() } else { format!("FCO{slice}_SLICE") });
            return self.copy(LOW, to);
        }
        let name = if s == 0 { "FCI_SLICE".to_owned() } else { format!("FCI{slice}_SLICE") };
        let mut carry = self.input(x, y, &name);
        for i in 0..2 {
            let (from, table) = (self.four(x, y, 2 * s + i), self.word(tile, 2 * s + i));
            let is_cut = self.is(&[tile], &format!("SLICE{slice}.CCU2.INJECT1_{i}"), "YES");
            let to = self.output(x, y, &format!("F{}_SLICE", 2 * s + i));
            let own = self.design.net();
            self.design.luts.push(Lut { from, table, to: own });
            let next = if i == 1 {
                self.output(x, y, &if s == 3 { "FCO_SLICE".to_owned() } else { format!("FCO{slice}_SLICE") })
            } else {
                self.design.net()
            };
            if is_cut {
                // It only hands the carry on where its table is high.
                self.copy(own, to);
                self.design.luts.push(Lut { from: [own, carry, LOW, LOW], table: 0x8888, to: next });
            } else {
                self.design.luts.push(Lut { from: [own, carry, LOW, LOW], table: 0x6666, to });
                // Where the table is high the carry goes through, else it is what the lowest four bits say. That is the
                // majority of these two and the carry.
                let small = (0..16u16).fold(0, |t, k| t | (table >> (k & 3) & 1) << k);
                let (a, b) = (self.design.net(), self.design.net());
                self.design.luts.push(Lut { from, table: small, to: a });
                self.design.luts.push(Lut { from, table: small ^ table, to: b });
                self.design.carries.push(Carry { from: [a, b], carry, to: next });
            }
            carry = next;
        }
    }

    fn flip(&mut self, x: i16, y: i16, k: u8) {
        let Some(tile) = self.tile(x, y, "PLC2") else { return };
        let (slice, i) = (letter(k / 2), k % 2);
        let to = self.output(x, y, &format!("Q{k}_SLICE"));
        let beside = |work: &mut Self| work.input(x, y, &format!("M{k}_SLICE"));
        let from = if self.is(&[tile], &format!("SLICE{slice}.REG{i}.SD"), "1") {
            self.input(x, y, &format!("DI{k}_SLICE"))
        } else {
            beside(self)
        };
        let (clock, which) = self.shared(tile, x, y, "CLK", k / 2).unwrap_or((LOW, 0));
        let edge = Edge { clock, falls: self.is(&[tile], &format!("CLK{which}.CLKMUX"), "INV") };
        let enable = self.input(x, y, &format!("CE{}_SLICE", k / 2));
        let enable = self.turned(&[tile], &format!("SLICE{slice}.CEMUX"), enable);
        let (reset, which) = self.shared(tile, x, y, "LSR", k / 2).unwrap_or((LOW, 0));
        let how = if self.is(&[tile], &format!("LSR{which}.SRMODE"), "ASYNC") { Reset::AtOnce } else { Reset::Clocked };
        let sets = self.is(&[tile], &format!("SLICE{slice}.REG{i}.REGSET"), "SET");
        let mut flip = Flip { edge, from, enable, reset, how, sets, starts: sets, to };
        if reset != LOW && self.is(&[tile], &format!("SLICE{slice}.REG{i}.LSRMODE"), "PRLD") {
            let other = beside(self);
            if how == Reset::AtOnce {
                self.lacks("flip-flops that take over a level at once at a reset");
            }
            flip.from = self.design.lut(&[from, other, reset], |v| if v[2] { v[1] } else { v[0] });
            flip.enable = self.design.lut(&[enable, reset], |v| v[0] || v[1]);
            (flip.reset, flip.how) = (LOW, Reset::Clocked);
        }
        let is_held = self.all != LOW && !self.is(&[tile], &format!("SLICE{slice}.GSR"), "DISABLED");
        self.push_flip(flip, is_held);
    }

    /// Adds a flip-flop, which the signal for all can hold too.
    pub fn push_flip(&mut self, mut flip: Flip, is_held: bool) {
        if is_held && self.all != LOW {
            if flip.how != Reset::AtOnce && flip.reset != LOW {
                let sets = flip.sets;
                flip.from = self.design.lut(&[flip.from, flip.reset], |v| if v[1] { sets } else { v[0] });
                if flip.how == Reset::Clocked {
                    flip.enable = self.design.lut(&[flip.enable, flip.reset], |v| v[0] || v[1]);
                }
                flip.reset = LOW;
            }
            flip.reset = if flip.reset == LOW { self.all } else { self.design.lut(&[flip.reset, self.all], |v| v[0] || v[1]) };
            flip.how = Reset::AtOnce;
        }
        self.design.flips.push(flip);
    }

    /// The signal that holds all flip-flops, if the design has one.
    fn reset_of_all(&mut self) {
        let Some((x, y, tile)) = self.chip.all("EFB0_PICB0").next() else { return };
        let mode = self.chip.choice(self.bits, &[tile], "GSR.GSRMODE").unwrap_or("NONE");
        if mode != "NONE"
            && let Some(net) = self.joined(x as i16, y as i16 - 1, "JGSR_GSR")
        {
            self.all = if mode == "ACTIVE_LOW" { self.design.not(net) } else { net };
        }
    }

    /// What the pins that are used give to the design.
    fn levels(&mut self) {
        let chip = self.chip;
        for pad in &mut self.design.pads {
            let Some(site) = chip.sites.get(pad.pad) else { continue };
            let Some(name) = self.tables.name(&format!("JPADDI{}_PIO", site.letter)) else { continue };
            pad.level = self.nets.get(&Wire { x: site.x as i16, y: site.y as i16, name }).copied();
        }
    }
}

pub(super) fn letter(k: u8) -> char {
    char::from(b'A' + k)
}
