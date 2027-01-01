//! What the bits of a chip join: its switches become nets, and its tiles cells.

use super::{Bits, Chip, Die};
use crate::design::*;
use std::collections::HashMap;

/// Where a tile keeps the table of a cell, by the place among its twenty bits, for inputs of 0 to 15.
const TABLE: [usize; 16] = [4, 14, 15, 5, 6, 16, 17, 7, 3, 13, 12, 2, 1, 11, 10, 0];

/// A cell that the chip has once or a few times: for each of its pins and settings the tile and the name there.
struct Extra<'a>(HashMap<&'a str, (usize, usize, &'a str)>);

struct Work<'a> {
    chip: &'a Chip,
    bits: &'a Bits,
    /// Which wires are one, as a tree.
    up: Vec<u32>,
    /// Whether a switch or a cell is on it; by the root.
    is_used: Vec<bool>,
    nets: HashMap<u32, Net>,
    /// The nets with the levels of pins.
    levels: HashMap<usize, Net>,
    /// Pins with a driver for lamps: when it is on, and its current.
    drivers: HashMap<usize, (Net, f64)>,
    /// Pins that only ever pull down.
    open: Vec<usize>,
    design: Design,
}

/// The number that [`Pad::pad`] has for a pin of the chip.
pub fn pad(chip: &Chip, x: usize, y: usize, which: usize) -> usize {
    (x * chip.height + y) * 2 + which
}

/// The cells and nets that a bitstream makes of its chip.
pub fn build(chip: &Chip, bits: &Bits) -> Design {
    let all = chip.nets;
    let mut work = Work {
        chip,
        bits,
        up: (0..all as u32).collect(),
        is_used: vec![false; all],
        nets: HashMap::new(),
        levels: HashMap::new(),
        drivers: HashMap::new(),
        open: Vec::new(),
        design: Design::new(),
    };
    work.join();
    work.lamps();
    let drives = work.clocks();
    for x in 0..chip.width {
        for y in 0..chip.height {
            match chip.kind(x, y).map(|k| k.name.as_str()) {
                Some("logic") => work.logic(x, y),
                Some("ramb") => work.memory(x, y),
                Some("io") => work.pins(x, y, &drives),
                _ => {}
            }
        }
    }
    work.specials();
    work.design
}

fn place(row: &[String]) -> Option<(usize, usize)> {
    Some((row.first()?.parse().ok()?, row.get(1)?.parse().ok()?))
}

impl<'a> Extra<'a> {
    fn all(chip: &'a Chip, kind: &str) -> Vec<Extra<'a>> {
        let mut names: Vec<&str> = chip.lists("extra_cell ").filter(|n| n.ends_with(kind)).collect();
        names.sort_unstable();
        let read = |n: &&str| {
            let rows = chip.list(n).iter().filter_map(|r| {
                let at = place(r.get(1..)?)?;
                Some((r[0].as_str(), (at.0, at.1, r.get(3)?.as_str())))
            });
            Extra(rows.collect())
        };
        names.iter().map(read).collect()
    }
}

impl Work<'_> {
    fn root(&mut self, mut net: u32) -> u32 {
        while self.up[net as usize] != net {
            let over = self.up[net as usize];
            self.up[net as usize] = self.up[over as usize];
            net = over;
        }
        net
    }

    fn unite(&mut self, a: u32, b: u32) {
        let (a, b) = (self.root(a), self.root(b));
        self.up[a as usize] = b;
        self.is_used[b as usize] |= self.is_used[a as usize];
    }

    /// Takes all switches as they are set.
    fn join(&mut self) {
        let chip = self.chip;
        for x in 0..chip.width {
            for y in 0..chip.height {
                let Some(tile) = chip.tile(x, y).filter(|t| t.kind.is_some()) else { continue };
                let bits = self.bits;
                for switch in &chip.switches[usize::from(tile.switches)] {
                    let value = switch.bits.iter().fold(0, |v, b| v << 1 | u16::from(bits.of_tile(x, y, *b)));
                    let Some((_, from)) = switch.from.iter().find(|(v, _)| *v == value) else { continue };
                    let (from, to) = (chip.net_of(tile, *from), chip.net_of(tile, switch.to));
                    if from != u32::MAX && to != u32::MAX {
                        self.unite(from, to);
                        let root = self.root(to);
                        self.is_used[root as usize] = true;
                    }
                }
            }
        }
        // The pin of each global net from the inside of the chip, if it isn't taken by a pad, a loop or an oscillator.
        for row in chip.list("gbufin") {
            let Some((x, y)) = place(row) else { continue };
            if !self.is_outside(&row[2])
                && let Some(from) = chip.net(x, y, "fabout")
                && let Some(to) = self.global(&row[2])
            {
                self.unite(from, to);
            }
        }
    }

    /// Whether a global net comes from a pad.
    fn is_outside(&self, which: &str) -> bool {
        self.chip.list("extra_bits").iter().any(|r| {
            r[0].strip_prefix("padin_glb_netwk.") == Some(which) && {
                let at: Vec<usize> = r[1..].iter().filter_map(|n| n.parse().ok()).collect();
                at.len() == 3 && self.bits.single(at[0], at[1], at[2])
            }
        })
    }

    fn global(&self, which: &str) -> Option<u32> {
        let name = format!("glb_netwk_{which}");
        let chip = self.chip;
        (0..chip.width * chip.height).find_map(|k| chip.net(k / chip.height, k % chip.height, &name))
    }

    /// The net of a wire, if anything is joined to it.
    fn wire(&mut self, x: usize, y: usize, name: &str) -> Option<Net> {
        let net = self.chip.net(x, y, name)?;
        let root = self.root(net);
        self.is_used[root as usize].then(|| self.net_of(root))
    }

    fn net_of(&mut self, root: u32) -> Net {
        let design = &mut self.design;
        *self.nets.entry(root).or_insert_with(|| design.net())
    }

    fn input(&mut self, x: usize, y: usize, name: &str, else_it_is: Net) -> Net {
        self.wire(x, y, name).unwrap_or(else_it_is)
    }

    /// The net that a cell drives, whether or not anything is joined to it.
    fn output(&mut self, x: usize, y: usize, name: &str) -> Option<Net> {
        let net = self.chip.net(x, y, name)?;
        let root = self.root(net);
        self.is_used[root as usize] = true;
        self.wire(x, y, name)
    }

    /// Bits by their name in the description.
    fn named(&self, x: usize, y: usize, name: &str) -> Vec<bool> {
        let bits = self.chip.kind(x, y).and_then(|k| k.bits.get(name));
        bits.into_iter().flatten().map(|b| self.bits.of_tile(x, y, *b)).collect()
    }

    fn is_set(&self, x: usize, y: usize, name: &str) -> bool {
        let bits = self.named(x, y, name);
        !bits.is_empty() && bits.iter().all(|b| *b)
    }

    /// A setting of a cell.
    fn set(&self, cell: &Extra, name: &str) -> bool {
        let Some(&(x, y, bit)) = cell.0.get(name) else { return false };
        ["PLL", "IpConfig", "IoCtrl"].iter().any(|group| self.is_set(x, y, &format!("{group}.{bit}")))
    }

    fn value(&self, cell: &Extra, name: &str) -> u32 {
        (0..8).filter(|k| self.set(cell, &format!("{name}_{k}"))).map(|k| 1 << k).sum()
    }

    /// A pin of a cell.
    fn pin(&mut self, cell: &Extra, name: &str) -> Option<Net> {
        let &(x, y, wire) = cell.0.get(name)?;
        self.wire(x, y, wire)
    }

    fn low(&mut self, cell: &Extra, name: &str) -> Net {
        self.pin(cell, name).unwrap_or(LOW)
    }

    fn many(&mut self, cell: &Extra, name: &str, count: usize) -> Vec<Net> {
        (0..count).map(|k| self.low(cell, &format!("{name}_{k}"))).collect()
    }

    /// What a cell drives, if anything is joined to it.
    fn driven_if_used(&mut self, cell: &Extra, name: &str) -> Option<Net> {
        let &(x, y, wire) = cell.0.get(name)?;
        // The outputs of multipliers are listed by names of their own.
        match wire.strip_prefix("mult/O_").and_then(|n| n.parse::<usize>().ok()) {
            Some(k) if self.chip.net(x, y, wire).is_none() => self.wire(x, y, &format!("slf_op_{}", k % 8)),
            _ => self.wire(x, y, wire),
        }
    }

    fn copy(&mut self, from: Net, to: Net) {
        self.design.luts.push(Lut { from: [from, LOW, LOW, LOW], table: 0xAAAA, to });
    }

    fn logic(&mut self, x: usize, y: usize) {
        let falls = self.is_set(x, y, "NegClk");
        for k in 0..8 {
            let own = self.named(x, y, &format!("LC_{k}"));
            if own.len() < 20 {
                continue;
            }
            let table = TABLE.iter().enumerate().fold(0u16, |t, (i, b)| t | u16::from(own[*b]) << i);
            let [has_carry, has_flip, sets, at_once] = [8, 9, 18, 19].map(|b| own[b]);
            if table == 0 && !has_carry && !has_flip {
                continue;
            }
            let name = |what: &str| format!("lutff_{k}/{what}");
            let from = [0, 1, 2, 3].map(|i| self.input(x, y, &name(&format!("in_{i}")), LOW));
            if has_carry {
                let carry = if k > 0 {
                    self.input(x, y, &format!("lutff_{}/cout", k - 1), LOW)
                } else if self.is_set(x, y, "CarryInSet") {
                    HIGH
                } else {
                    self.input(x, y, "carry_in_mux", LOW)
                };
                if let Some(to) = self.output(x, y, &name("cout")) {
                    self.design.carries.push(Carry { from: [from[1], from[2]], carry, to });
                }
            }
            let Some(out) = self.output(x, y, &name("out")) else { continue };
            let made = match self.output(x, y, &name("lout")) {
                Some(to) => to,
                None if has_flip => self.design.net(),
                None => out,
            };
            self.design.luts.push(Lut { from, table, to: made });
            if has_flip {
                let clock = self.input(x, y, "lutff_global/clk", LOW);
                let enable = self.input(x, y, "lutff_global/cen", HIGH);
                let reset = self.input(x, y, "lutff_global/s_r", LOW);
                let how = if at_once { Reset::AtOnce } else { Reset::Enabled };
                // Lattice: all wake up low.
                let flip = Flip { edge: Edge { clock, falls }, from: made, enable, reset, how, sets, starts: false, to: out };
                self.design.flips.push(flip);
            } else if made != out {
                self.copy(made, out);
            }
        }
    }

    /// A memory of 4096 bits. `y` is its lower tile, the other one is above.
    fn memory(&mut self, x: usize, y: usize) {
        let is_on = self.is_set(x, y, "RamConfig.PowerUp") == matches!(self.bits.die, Die::D8k | Die::D5k | Die::U4k);
        let mode = |work: &Self, a: u8| {
            let bit = |k| usize::from(work.is_set(x, y + 1, &format!("RamConfig.CBIT_{k}")));
            bit(a) + 2 * bit(a + 1)
        };
        let (write_mode, read_mode) = (mode(self, 0), mode(self, 2));
        // Each of the two tiles has one of the clocks, and turns it round. Which one differs from chip to chip.
        let falls = |work: &Self, clock: &str| work.is_set(x, if work.chip.net(x, y, clock).is_some() { y } else { y + 1 }, "NegClk");
        let (read_falls, write_falls) = (falls(self, "ram/RCLK"), falls(self, "ram/WCLK"));
        let pin = |work: &mut Self, name: &str, else_it_is: Net| {
            let name = format!("ram/{name}");
            work.wire(x, y, &name).or_else(|| work.wire(x, y + 1, &name)).unwrap_or(else_it_is)
        };
        let (read_clock, write_clock) = (pin(self, "RCLK", LOW), pin(self, "WCLK", LOW));
        if !is_on || (read_clock == LOW && write_clock == LOW) {
            return;
        }
        // The first eight lines choose a word of 16 bits, the next ones a part of it.
        let address = |work: &mut Self, name: &str, mode: usize| {
            let lines = (0..8 + mode).map(|k| (pin(work, &format!("{name}_{k}"), LOW), if k < 8 { 16 << k } else { 1 << (k - 8) }));
            lines.collect::<Vec<_>>()
        };
        // Which data lines there are, and where each begins in the word.
        let lines = |mode: usize| {
            let step = 1u8 << mode;
            (0..16 / step).map(move |k| (k * step + (step / 2).saturating_sub(1), k * step))
        };
        let mut memory = Memory { bits: self.bits.memory(x, y), ports: Vec::new() };
        let mut to = Vec::new();
        for (line, offset) in lines(read_mode) {
            let name = format!("ram/RDATA_{line}");
            let y = if self.chip.net(x, y, &name).is_some() { y } else { y + 1 };
            if let Some(net) = self.output(x, y, &name) {
                to.push((net, offset));
            }
        }
        memory.ports.push(Port {
            edge: Some(Edge { clock: read_clock, falls: read_falls }),
            enable: vec![pin(self, "RCLKE", HIGH), pin(self, "RE", LOW)],
            address: address(self, "RADDR", read_mode),
            data: to,
            does: Does::Reads { clear: LOW },
        });
        let data: Vec<(Net, u8)> = lines(write_mode).map(|(line, offset)| (pin(self, &format!("WDATA_{line}"), LOW), offset)).collect();
        // Its mask says what stays.
        let mask = if write_mode == 0 { (0..16).map(|k| pin(self, &format!("MASK_{k}"), LOW)).collect() } else { vec![LOW; data.len()] };
        let mask = mask.into_iter().map(|m| self.design.not(m)).collect();
        memory.ports.push(Port {
            edge: Some(Edge { clock: write_clock, falls: write_falls }),
            enable: vec![pin(self, "WCLKE", HIGH), pin(self, "WE", LOW)],
            address: address(self, "WADDR", write_mode),
            data,
            does: Does::Writes { mask },
        });
        self.design.memories.push(memory);
        if (4..8).any(|k| self.is_set(x, y + 1, &format!("RamCascade.CBIT_{k}"))) {
            self.lacks("memories whose addresses are handed on");
        }
    }

    fn lacks(&mut self, what: &'static str) {
        if !self.design.lacks.contains(&what) {
            self.design.lacks.push(what);
        }
    }

    /// The level of a pin.
    fn level(&mut self, pad: usize) -> Net {
        let design = &mut self.design;
        *self.levels.entry(pad).or_insert_with(|| design.net())
    }

    fn site(&self, cell: &Extra, name: &str) -> Option<usize> {
        let &(x, y, which) = cell.0.get(name)?;
        Some(pad(self.chip, x, y, which.parse().ok()?))
    }

    /// Loops and oscillators, and the global nets that come from outside. Gives the pins that a loop takes the
    /// place of.
    fn clocks(&mut self) -> HashMap<usize, Net> {
        let chip = self.chip;
        let mut places = HashMap::new();
        for cell in Extra::all(chip, "PLL") {
            let kind = self.value(&cell, "PLLTYPE");
            let (Some(a), Some(b)) = (self.site(&cell, "PLLOUT_A"), self.site(&cell, "PLLOUT_B")) else { continue };
            if !matches!(kind, 2 | 3 | 4 | 6 | 7) {
                continue;
            }
            let reference = if matches!(kind, 2 | 4 | 6) { self.level(a) } else { self.low(&cell, "REFERENCECLK") };
            let [r, f, q] = ["DIVR", "DIVF", "DIVQ"].map(|n| f64::from(self.value(&cell, n)));
            let feedback = self.value(&cell, "FEEDBACK_PATH");
            let by = match self.value(&cell, "SHIFTREG_DIV_MODE") {
                0 => 4.0,
                1 => 7.0,
                _ => 5.0,
            };
            // The frequency at the output that isn't divided again.
            let ratio = (f + 1.0) / (r + 1.0) * match feedback {
                1 => 0.5f64.powf(q),
                2 => by,
                _ => 1.0,
            };
            if feedback == 6 {
                self.lacks("a clock loop that goes through the cells: it is taken as if it went straight");
            }
            let select = |work: &Self, name: &str| match work.value(&cell, name) {
                0 => (ratio, 0.0),
                1 => (ratio / 2.0, 0.0),
                2 => (ratio / by, 0.25),
                _ => (ratio / by, 0.0),
            };
            let mut to = Vec::new();
            if kind == 4 {
                places.insert(a, reference);
            } else {
                let (ratio, late) = select(self, "PLLOUT_SELECT_A");
                let net = self.design.net();
                to.push((net, ratio, late));
                places.insert(a, net);
            }
            if matches!(kind, 4 | 6 | 7) {
                let (ratio, late) = select(self, "PLLOUT_SELECT_B");
                let net = self.design.net();
                to.push((net, ratio, late));
                places.insert(b, net);
            }
            let (locked, runs, bypass) = (self.driven_if_used(&cell, "LOCK"), self.low(&cell, "RESETB"), self.low(&cell, "BYPASS"));
            self.design.clocks.push(Clock::Loop(Loop { reference, to, locked, runs, bypass }));
        }
        let mut own = HashMap::new();
        for (kind, name, which) in [("HFOSC", "CLKHF", "4"), ("LFOSC", "CLKLF", "5")] {
            for cell in Extra::all(chip, kind) {
                let (Some(power), Some(enable)) = (self.pin(&cell, &format!("{name}PU")), self.pin(&cell, &format!("{name}EN"))) else { continue };
                let runs = self.design.lut(&[power, enable], |v| v[0] && v[1]);
                let hertz = if kind == "LFOSC" { 10e3 } else { 48e6 / f64::from(1 << self.value(&cell, "CLKHF_DIV")) };
                let to = self.design.net();
                self.design.clocks.push(Clock::Own { hertz, runs, to });
                own.insert(which, to);
                if let Some(net) = self.driven_if_used(&cell, &format!("{name}_FABRIC")) {
                    self.copy(to, net);
                }
            }
        }
        for row in chip.list("gbufpin") {
            let Some((x, y)) = place(row) else { continue };
            let (Ok(which), name) = (row[2].parse(), row[3].as_str()) else { continue };
            let Some(to) = self.global(name) else { continue };
            let root = self.root(to);
            if !self.is_outside(name) || !self.is_used[root as usize] {
                continue;
            }
            let site = pad(chip, x, y, which);
            let from = match (places.get(&site), own.get(name)) {
                (Some(net), _) | (None, Some(net)) => *net,
                _ => self.level(site),
            };
            let to = self.net_of(root);
            self.copy(from, to);
        }
        places
    }

    /// The two pins of a tile at the edge.
    fn pins(&mut self, x: usize, y: usize, places: &HashMap<usize, Net>) {
        let chip = self.chip;
        let clock = |work: &mut Self, name| work.input(x, y, &format!("io_global/{name}"), LOW);
        let (enable, falls) = (self.input(x, y, "io_global/cen", HIGH), self.is_set(x, y, "NegClk"));
        for k in 0..2 {
            let site = pad(chip, x, y, k);
            let driver = self.drivers.get(&site).copied();
            let kind: [bool; 6] = std::array::from_fn(|b| self.is_set(x, y, &format!("IOB_{k}.PINTYPE_{b}")));
            let wire = |name: &str| format!("io_{k}/{name}");
            let flip = |work: &mut Self, clock: Net, falls: bool, from: Net| {
                let to = work.design.net();
                let edge = Edge { clock, falls };
                work.design.flips.push(Flip { edge, from, enable, reset: LOW, how: Reset::Enabled, sets: false, starts: false, to });
                to
            };
            // In.
            let source = |work: &mut Self| places.get(&site).copied().unwrap_or_else(|| work.level(site));
            if let Some(to) = self.wire(x, y, &wire("D_IN_0")) {
                let mut from = source(self);
                if !kind[0] {
                    let clock = clock(self, "inclk");
                    from = flip(self, clock, falls, from);
                }
                let latch = clock(self, "latch");
                if kind[1] && latch != LOW {
                    let open = self.design.not(latch);
                    self.design.latches.push(Latch { from, open, to });
                } else {
                    self.copy(from, to);
                }
            }
            if let Some(to) = self.wire(x, y, &wire("D_IN_1")) {
                let from = source(self);
                let clock = clock(self, "inclk");
                let from = flip(self, clock, !falls, from);
                self.copy(from, to);
            }
            // Out.
            let (mut out, mut drives, mut sinks) = (LOW, LOW, None);
            if let Some((when, amps)) = driver {
                (drives, sinks) = (when, Some(amps));
            } else if kind[4] || kind[5] {
                let clock = clock(self, "outclk");
                let first = self.input(x, y, &wire("D_OUT_0"), LOW);
                out = match (kind[2], kind[3]) {
                    (false, true) => first,
                    (false, false) => {
                        let second = self.input(x, y, &wire("D_OUT_1"), LOW);
                        let (a, b) = (flip(self, clock, falls, first), flip(self, clock, !falls, second));
                        self.design.lut(&[clock, a, b], |v| if v[0] != falls { v[1] } else { v[2] })
                    }
                    (true, false) => flip(self, clock, falls, first),
                    (true, true) => {
                        let held = flip(self, clock, falls, first);
                        self.design.not(held)
                    }
                };
                drives = match (kind[4], kind[5]) {
                    (true, false) => HIGH,
                    _ => self.input(x, y, &wire("OUT_ENB"), HIGH),
                };
                if kind[4] && kind[5] {
                    drives = flip(self, clock, falls, drives);
                }
            }
            let pulls_up = self.pull(x, y, k);
            let level = self.levels.get(&site).copied();
            let against = (k == 0 && self.is_set(x, y, "IoCtrl.LVDS")).then_some(site + 1);
            self.design.pads.push(Pad { pad: site, level, against, out, drives, pulls_up, pulls_down: None, is_open: self.open.contains(&site), sinks });
        }
    }

    /// The resistor to the supply at a pin.
    fn pull(&self, x: usize, y: usize, which: usize) -> Option<f64> {
        let at = self.chip.list("ieren").iter().find_map(|r| {
            let n: Vec<usize> = r.iter().filter_map(|n| n.parse().ok()).collect();
            (n.len() == 6 && n[..3] == [x, y, which]).then(|| [n[3], n[4], n[5]])
        });
        let [x, y, which] = at?;
        let has = |k: usize| self.is_set(x, y, &format!("IoCtrl.cf_bit_{}", which * 4 + k));
        // Lattice FPGA-DS-02008 for those with a choice; FPGA-DS-02029 gives the others 11 to 128 uA.
        match [32, 33, 34].map(has) {
            [true, ..] => Some(3.3e3),
            [_, true, _] => Some(6.8e3),
            [.., true] => Some(10e3),
            _ if self.is_set(x, y, &format!("IoCtrl.REN_{which}")) => None,
            _ => Some(100e3),
        }
    }

    /// The drivers of lamps.
    fn lamps(&mut self) {
        for (kind, enable) in [("RGBA_DRV", "RGBA_DRV_EN"), ("RGB_DRV", "RGB_DRV_EN")] {
            for cell in Extra::all(self.chip, kind) {
                let sites = [0, 1, 2].map(|k| self.site(&cell, &format!("RGB{k}")));
                self.open.extend(sites.iter().flatten());
                if !self.set(&cell, enable) {
                    continue;
                }
                let current = match self.pin(&cell, "CURREN") {
                    Some(net) => net,
                    None => Extra::all(self.chip, "LED_DRV_CUR").first().and_then(|c| self.pin(c, "EN")).unwrap_or(LOW),
                };
                let is_on = self.low(&cell, "RGBLEDEN");
                let step = if self.set(&cell, "CURRENT_MODE") { 2e-3 } else { 4e-3 };
                for (k, site) in sites.iter().enumerate() {
                    let light = self.low(&cell, &format!("RGB{k}PWM"));
                    let when = self.design.lut(&[current, is_on, light], |v| v[0] && v[1] && v[2]);
                    let amps = step * f64::from(self.value(&cell, &format!("RGB{k}_CURRENT")).count_ones());
                    if let Some(site) = site {
                        self.drivers.insert(*site, (when, amps));
                    }
                }
            }
        }
    }

    fn specials(&mut self) {
        let chip = self.chip;
        for cell in Extra::all(chip, "WARMBOOT") {
            if let Some(boot) = self.pin(&cell, "BOOT") {
                let which = ["S0", "S1"].map(|n| self.low(&cell, n));
                self.design.starts_again = Some((boot, which.to_vec()));
            }
        }
        for cell in Extra::all(chip, "SPRAM") {
            self.large_memory(&cell);
        }
        // Each hands its carry on to the one above, the uppermost begins anew.
        let mut multipliers = Extra::all(chip, "MAC16");
        multipliers.sort_by_key(|c| c.0.get("CLK").map(|at| (at.0, at.1)));
        let mut before: Option<(usize, usize, [Net; 2])> = None;
        for cell in multipliers {
            let Some(&(x, y, _)) = cell.0.get("CLK") else { continue };
            let handed = before.filter(|b| b.0 == x && b.1 + 5 == y).map_or([LOW; 2], |b| b.2);
            before = self.multiplier(&cell, handed).map(|to| (x, y, to));
        }
        for (kind, what) in [
            ("SPI", "its SPI block (SB_SPI)"),
            ("I2C", "its I2C block (SB_I2C)"),
            ("LEDDA_IP", "its block for fading lamps (SB_LEDDA_IP)"),
            ("SMCCLK", "the clock it was loaded with"),
        ] {
            for cell in Extra::all(chip, kind) {
                let pins: Vec<&str> = cell.0.iter().filter(|(_, at)| at.2.contains('/') || at.2.starts_with("slf_op")).map(|(n, _)| *n).collect();
                if pins.iter().any(|n| self.pin(&cell, n).is_some()) {
                    self.lacks(what);
                }
            }
        }
    }

    /// 16,384 words of 16 bits.
    fn large_memory(&mut self, cell: &Extra) {
        if !self.set(cell, "SPRAM_EN") {
            return;
        }
        let edge = Some(Edge { clock: self.low(cell, "CLOCK"), falls: false });
        let address: Vec<(Net, u32)> = self.many(cell, "ADDRESS", 14).into_iter().enumerate().map(|(k, n)| (n, 16 << k)).collect();
        let [chosen, writes, power, sleeps, waits] = ["CHIPSELECT", "WREN", "POWEROFF", "SLEEP", "STANDBY"].map(|n| self.low(cell, n));
        let awake = self.design.lut(&[power, sleeps, waits, chosen], |v| v[0] && !v[1] && !v[2] && v[3]);
        let reads = self.design.not(writes);
        let mask: Vec<Net> = (0..16).map(|k| self.low(cell, &format!("MASKWREN_{}", k / 4))).collect();
        let data = self.many(cell, "DATAIN", 16).into_iter().zip(0..).collect();
        let to = (0..16).filter_map(|k| Some((self.driven_if_used(cell, &format!("DATAOUT_{k}"))?, k))).collect();
        let ports = vec![
            Port { edge, enable: vec![awake, reads], address: address.clone(), data: to, does: Does::Reads { clear: LOW } },
            Port { edge, enable: vec![awake, writes], address, data, does: Does::Writes { mask } },
        ];
        self.design.memories.push(Memory { bits: vec![0; 4096], ports });
    }

    /// Multiplies and adds. Gives the carry and the sign that it hands on. Taken from the picture in Lattice
    /// FPGA-TN-02007.
    fn multiplier(&mut self, cell: &Extra, [carry_in, sign_in]: [Net; 2]) -> Option<[Net; 2]> {
        let to: Vec<Option<Net>> = (0..32).map(|k| self.driven_if_used(cell, &format!("O_{k}"))).collect();
        let carry_out = self.driven_if_used(cell, "CO");
        let bus = |work: &mut Self, name: &str| work.many(cell, name, 16);
        let (a, b, c, d) = (bus(self, "A"), bus(self, "B"), bus(self, "C"), bus(self, "D"));
        let is_used = to.iter().any(Option::is_some) || carry_out.is_some() || [&a, &b, &c, &d].iter().any(|n| n.iter().any(|n| *n != LOW));
        if !is_used {
            return None;
        }
        let edge = {
            let &(x, y, _) = cell.0.get("CLK")?;
            Edge { clock: self.low(cell, "CLK"), falls: self.is_set(x, y, "NegClk") }
        };
        let enable = self.pin(cell, "CE").unwrap_or(HIGH);
        let [in_top, in_bottom, out_top, out_bottom] = ["IRSTTOP", "IRSTBOT", "ORSTTOP", "ORSTBOT"].map(|n| self.low(cell, n));
        let set = |work: &Self, name: &str| work.set(cell, name);
        let choice = |work: &Self, name: &str| work.value(cell, name);
        let flips = |work: &mut Self, from: &[Net], to: &[Net], reset: Net, hold: Net| {
            let enable = if hold == LOW { enable } else { work.design.lut(&[enable, hold], |v| v[0] && !v[1]) };
            for (from, to) in from.iter().zip(to) {
                let flip = Flip { edge, from: *from, enable, reset, how: Reset::AtOnce, sets: false, starts: false, to: *to };
                work.design.flips.push(flip);
            }
        };
        let kept = |work: &mut Self, is_kept: bool, from: Vec<Net>, reset: Net, hold: Net| {
            if !is_kept {
                return from;
            }
            let to = work.design.bus(from.len());
            flips(work, &from, &to, reset, hold);
            to
        };
        let [hold_a, hold_b, hold_c, hold_d] = ["AHOLD", "BHOLD", "CHOLD", "DHOLD"].map(|n| self.low(cell, n));
        let a = kept(self, set(self, "A_REG"), a, in_top, hold_a);
        let b = kept(self, set(self, "B_REG"), b, in_bottom, hold_b);
        let c = kept(self, set(self, "C_REG"), c, in_top, hold_c);
        let d = kept(self, set(self, "D_REG"), d, in_bottom, hold_d);

        let is_small = set(self, "MODE_8x8");
        let (signed_a, signed_b) = (set(self, "A_SIGNED"), set(self, "B_SIGNED"));
        let [keeps_top, keeps_bottom, keeps_first, keeps_second] =
            ["TOP_8x8_MULT_REG", "BOT_8x8_MULT_REG", "PIPELINE_16x16_MULT_REG1", "PIPELINE_16x16_MULT_REG2"].map(|n| set(self, n));
        let (top_lower, bottom_lower) = (choice(self, "TOPADDSUB_LOWERINPUT"), choice(self, "BOTADDSUB_LOWERINPUT"));
        let (top_output, bottom_output) = (choice(self, "TOPOUTPUT_SELECT"), choice(self, "BOTOUTPUT_SELECT"));
        let product = |work: &mut Self, a: &[Net], b: &[Net], signed: [bool; 2]| {
            let to = work.design.bus(a.len() + b.len());
            work.design.products.push(Product { a: a.to_vec(), b: b.to_vec(), signed, to: to.clone() });
            to
        };
        let uses_parts = top_lower == 1 || bottom_lower == 1 || top_output == 2 || bottom_output == 2;
        let is_even = keeps_top == keeps_bottom && keeps_top == keeps_first && (!keeps_top || in_top == in_bottom);
        let (high, low, whole);
        if !uses_parts && !is_small && is_even {
            // One product instead of four and their sum.
            let all = product(self, &a, &b, [signed_a, signed_b]);
            whole = kept(self, keeps_top, all, in_top, LOW);
            (high, low) = (vec![LOW; 16], vec![LOW; 16]);
        } else {
            let (a_low, a_high) = a.split_at(8);
            let (b_low, b_high) = b.split_at(8);
            let part = product(self, a_high, b_high, [signed_a, signed_b]);
            high = kept(self, keeps_top, part, in_top, LOW);
            let part = product(self, a_low, b_low, [signed_a && is_small, signed_b && is_small]);
            low = kept(self, keeps_bottom, part, in_bottom, LOW);
            let hold = if is_small { HIGH } else { LOW };
            let part = product(self, a_low, b_high, [false, signed_b]);
            let j = kept(self, keeps_first, part, in_top, hold);
            let part = product(self, a_high, b_low, [signed_a, false]);
            let k = kept(self, keeps_first, part, in_bottom, hold);
            let longer = |part: &[Net], is_signed: bool| {
                let fill = if is_signed { part[15] } else { LOW };
                part.iter().copied().chain([fill; 8]).collect::<Vec<Net>>()
            };
            let upper: Vec<Net> = low[8..].iter().chain(&high).copied().collect();
            let (first, second) = (self.design.bus(24), self.design.bus(24));
            self.design.sums.push(Sum { a: longer(&j, signed_b), b: longer(&k, signed_a), carry: LOW, to: first.clone() });
            self.design.sums.push(Sum { a: upper, b: first, carry: LOW, to: second.clone() });
            whole = low[..8].iter().chain(&second).copied().collect();
        }
        let whole = kept(self, keeps_second, whole, in_bottom, if is_small { HIGH } else { LOW });

        // Each half adds, or takes away, and keeps the sum.
        let (held_top, held_bottom) = (self.design.bus(16), self.design.bus(16));
        let [takes_top, takes_bottom, hold_top, hold_bottom, load_top, load_bottom] =
            ["ADDSUBTOP", "ADDSUBBOT", "OHOLDTOP", "OHOLDBOT", "OLOADTOP", "OLOADBOT"].map(|n| self.low(cell, n));
        let turned = |work: &mut Self, from: &[Net], by: Net| -> Vec<Net> {
            if by == LOW { from.to_vec() } else { from.iter().map(|n| work.design.lut(&[*n, by], |v| v[0] != v[1])).collect() }
        };
        let half = |work: &mut Self, lower: &[Net], upper: &[Net], takes: Net, carry: Net, load: Net, value: &[Net]| {
            let upper = turned(work, upper, takes);
            let sum = work.design.bus(17);
            work.design.sums.push(Sum { a: lower.to_vec(), b: upper, carry, to: sum.clone() });
            let out = turned(work, &sum[..16], takes);
            let out = if load == LOW {
                out
            } else {
                out.iter().zip(value).map(|(s, v)| work.design.lut(&[*s, *v, load], |v| if v[2] { v[1] } else { v[0] })).collect()
            };
            (out, sum[16])
        };
        let lower = match bottom_lower {
            0 => b,
            1 => low.clone(),
            2 => whole[..16].to_vec(),
            _ => vec![sign_in; 16],
        };
        let carry = match choice(self, "BOTADDSUB_CARRYSELECT") {
            0 => LOW,
            1 => HIGH,
            2 => carry_in,
            _ => self.low(cell, "CI"),
        };
        let upper = if set(self, "BOTADDSUB_UPPERINPUT") { d.clone() } else { held_bottom.clone() };
        let (bottom, carry) = half(self, &lower, &upper, takes_bottom, carry, load_bottom, &d);
        let sign = lower[15];
        let lower = match top_lower {
            0 => a,
            1 => high.clone(),
            2 => whole[16..].to_vec(),
            _ => vec![sign; 16],
        };
        let carry = match choice(self, "TOPADDSUB_CARRYSELECT") {
            0 => LOW,
            1 => HIGH,
            2 => carry,
            _ => self.design.lut(&[carry, takes_bottom], |v| v[0] != v[1]),
        };
        let upper = if set(self, "TOPADDSUB_UPPERINPUT") { c.clone() } else { held_top.clone() };
        let (top, carry) = half(self, &lower, &upper, takes_top, carry, load_top, &c);
        flips(self, &bottom, &held_bottom, out_bottom, hold_bottom);
        flips(self, &top, &held_top, out_top, hold_top);
        let bottom = match bottom_output {
            0 => bottom,
            1 => held_bottom,
            2 => low,
            _ => whole[..16].to_vec(),
        };
        let top = match top_output {
            0 => top,
            1 => held_top,
            2 => high,
            _ => whole[16..].to_vec(),
        };
        for (to, from) in to.into_iter().zip(bottom.into_iter().chain(top)) {
            if let Some(to) = to {
                self.copy(from, to);
            }
        }
        if let Some(to) = carry_out {
            self.design.luts.push(Lut { from: [carry, takes_top, LOW, LOW], table: 0x6666, to });
        }
        Some([carry, lower[15]])
    }
}
