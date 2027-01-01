//! The large blocks of an ECP5: memories, multipliers and clocks.

use super::chip::{Name, Tile};
use super::fabric::{End, Work};
use crate::design::*;

impl<'a> Work<'a> {
    fn tiles(&self, x: i16, from: i32, to: i32, y: i16, high: i32) -> Vec<&'a Tile> {
        let (x, y) = (i32::from(x), i32::from(y));
        self.chip.around(x + from..=x + to, y..=y + high)
    }

    /// 2048 times nine bits. In here each nine take the place of sixteen, so that all steps are powers of two.
    pub fn memory(&mut self, x: i16, y: i16) {
        let here = (i32::from(x), i32::from(y));
        let which = ["MIB_EBR0", "MIB_EBR2", "MIB_EBR4", "MIB_EBR6"].iter().position(|k| self.chip.kind(here.0, here.1, k).is_some());
        let ebr = format!("EBR{}", which.unwrap_or(0));
        let tiles = self.tiles(x, 0, 2, y, 0);
        let chip = self.chip;
        let choice = |work: &Self, name: &str| chip.choice(work.bits, &tiles, &format!("{ebr}.{name}"));
        let is_wide = choice(self, "MODE") == Some("PDPW16KD");
        let mut bits = vec![0u64; 512];
        let number = chip.word(self.bits, &tiles, &format!("{ebr}.WID")).unwrap_or(0);
        // Its number stands there the other way round.
        let number = (0..9).fold(0u16, |n, k| n | ((number >> k & 1) as u16) << (8 - k));
        for (k, nine) in self.bits.memory(number).unwrap_or(&[]).iter().enumerate() {
            bits[k / 4] |= u64::from(*nine) << (k % 4 * 16);
        }
        let is_at_once = choice(self, "RESETMODE") == Some("ASYNC");
        let mut ports = Vec::new();
        for side in ['A', 'B'] {
            let pin = |name: &str| format!("J{name}{side}_EBR");
            let set = |name: &str| format!("{ebr}.{name}{side}MUX");
            let clock = self.input(x, y, &pin("CLK"));
            let edge = Edge { clock, falls: self.is(&tiles, &set("CLK"), "INV") };
            let line = |work: &mut Self, name: &str| {
                let net = work.input(x, y, &pin(name));
                work.turned(&tiles, &set(name), net)
            };
            let (enable, reads_on, reset) = (line(self, "CE"), line(self, "OCE"), line(self, "RST"));
            let writes = if is_wide { if side == 'A' { HIGH } else { LOW } } else { line(self, "WE") };
            // It is meant if its three lines are what the setting says.
            let meant = chip.word(self.bits, &tiles, &format!("{ebr}.CSDECODE_{side}")).unwrap_or(7);
            let lines = [0, 1, 2].map(|k| self.input(x, y, &format!("JCS{side}{k}_EBR")));
            let chosen = self.design.lut(&lines, |v| (0..3).all(|k| v[k] == (meant >> (2 - k) & 1 != 0)));
            let on = self.design.lut(&[enable, chosen], |v| v[0] && v[1]);
            let address = self.inputs(x, y, 14, |k| format!("JAD{side}{k}_EBR"));
            let data = self.inputs(x, y, 18, |k| format!("JDI{side}{k}_EBR"));

            // Writing.
            let width = if is_wide {
                36
            } else {
                choice(self, &format!("DP16KD.DATA_WIDTH_{side}")).and_then(|w| w.parse().ok()).unwrap_or(18)
            };
            let mut written = None;
            if writes != LOW {
                let data = if is_wide && side == 'A' { [data.clone(), self.inputs(x, y, 18, |k| format!("JDIB{k}_EBR"))].concat() } else { data };
                let mask = (0..width).map(|k| if width >= 18 { address[k / 9] } else { HIGH }).collect::<Vec<_>>();
                let own = Port {
                    edge: Some(edge),
                    enable: vec![on, writes, self.design.not(reset)],
                    address: lines_of(&address, width),
                    data: data.iter().copied().take(width).enumerate().map(|(k, n)| (n, place_of(k))).collect(),
                    does: Does::Writes { mask: mask.clone() },
                };
                written = Some((data, mask));
                ports.push(own);
            }
            if is_wide && side == 'A' {
                continue;
            }

            // Reading.
            let width = if is_wide { choice(self, "PDPW16KD.DATA_WIDTH_R").and_then(|w| w.parse().ok()).unwrap_or(36) } else { width };
            let mode = if is_wide { "NORMAL" } else { choice(self, &format!("DP16KD.WRITEMODE_{side}")).unwrap_or("NORMAL") };
            let mut reads = on;
            if mode == "NORMAL" && writes != LOW {
                reads = self.design.lut(&[on, writes], |v| v[0] && !v[1]);
            }
            let (clear, at_once) = if is_at_once { (LOW, reset) } else { (reset, LOW) };
            // The reset works without the enable.
            let reads = self.design.lut(&[reads, clear], |v| v[0] || v[1]);
            let kept = self.design.bus(width);
            ports.push(Port {
                edge: Some(edge),
                enable: vec![reads],
                address: lines_of(&address, width),
                data: kept.iter().copied().enumerate().map(|(k, n)| (n, place_of(k))).collect(),
                does: Does::Reads { clear },
            });
            let flip = |work: &mut Self, from: Net, enable: Net, reset: Net, how: Reset, sets: bool| {
                let to = work.design.net();
                work.design.flips.push(Flip { edge, from, enable, reset, how, sets, starts: sets, to });
                to
            };
            let mut shown = kept;
            if mode == "WRITETHROUGH"
                && let Some((data, mask)) = written
            {
                for (k, net) in shown.iter_mut().enumerate() {
                    let is_new = self.design.lut(&[writes, mask[k]], |v| v[0] && v[1]);
                    let (is_new, new) = (flip(self, is_new, on, clear, Reset::Clocked, false), flip(self, data[k], on, clear, Reset::Clocked, false));
                    *net = self.design.lut(&[is_new, new, *net], |v| if v[0] { v[1] } else { v[2] });
                }
            }
            if at_once != LOW {
                // Low from the reset on until it reads again.
                let is_low = flip(self, LOW, reads, at_once, Reset::AtOnce, true);
                for net in &mut shown {
                    *net = self.design.lut(&[*net, is_low], |v| v[0] && !v[1]);
                }
            }
            let is_kept = choice(self, &format!("REGMODE_{side}")) == Some("OUTREG");
            for (k, mut net) in shown.into_iter().enumerate() {
                if is_kept {
                    let how = if is_at_once { Reset::AtOnce } else { Reset::Clocked };
                    net = flip(self, net, reads_on, reset, how, false);
                }
                // With 36 lines the lower half comes out at the side that writes.
                let (side, k) = if width < 36 { (side, k) } else { (if k < 18 { 'A' } else { 'B' }, k % 18) };
                let to = self.output(x, y, &format!("JDO{side}{k}_EBR"));
                self.copy(net, to);
            }
        }
        self.design.memories.push(Memory { bits, ports });
    }

    /// 18 times 18 bits.
    pub fn product(&mut self, x: i16, y: i16) {
        let here = (i32::from(x), i32::from(y));
        let Some(which) = [0, 1, 4, 5].into_iter().find(|k| self.chip.kind(here.0, here.1, &format!("MIB_DSP{k}")).is_some()) else { return };
        let first = if which % 4 == 0 { 0 } else { -1 };
        let tiles = self.tiles(x, first, first + 4, y, 0);
        let chip = self.chip;
        let dsp = format!("MULT18_{which}");
        let choice = |work: &Self, name: &str| chip.choice(work.bits, &tiles, &format!("{dsp}.{name}"));
        let how = if choice(self, "RESETMODE") == Some("ASYNC") { Reset::AtOnce } else { Reset::Clocked };
        let is_held = choice(self, "GSR") != Some("DISABLED");
        // The registers of each part have one of four clocks, enables and resets.
        let kept = |work: &mut Self, part: &str, from: Vec<Net>| {
            let clock = choice(work, &format!("REG_{part}_CLK")).unwrap_or("NONE");
            if clock == "NONE" {
                return from;
            }
            let pin = |work: &mut Self, name: &str, free: Net| {
                let net = work.joined(x, y, &format!("J{name}_MULT18")).unwrap_or(free);
                work.turned(&tiles, &format!("{dsp}.{name}MUX"), net)
            };
            let named = |work: &Self, what: &str| choice(work, &format!("REG_{part}_{what}")).unwrap_or(if what == "CE" { "CE0" } else { "RST0" }).to_owned();
            let (enable, reset) = (named(work, "CE"), named(work, "RST"));
            let net = work.joined(x, y, &format!("J{clock}_MULT18")).unwrap_or(LOW);
            let edge = Edge { clock: net, falls: work.is(&tiles, &format!("{dsp}.{clock}MUX"), "INV") };
            let (enable, reset) = (pin(work, &enable, HIGH), pin(work, &reset, LOW));
            from.into_iter().map(|from| {
                let to = work.design.net();
                work.push_flip(Flip { edge, from, enable, reset, how, sets: false, starts: false, to }, is_held);
                to
            }).collect()
        };
        let mut sides = Vec::new();
        for side in ['A', 'B'] {
            let mut own = self.inputs(x, y, 18, |k| format!("J{side}{k}_MULT18"));
            let source = self.joined(x, y, &format!("JSOURCE{side}_MULT18")).unwrap_or(LOW);
            if source != LOW {
                let other = self.inputs(x, y, 18, |k| format!("JSRI{side}{k}_MULT18"));
                own = own.iter().zip(other).map(|(a, b)| self.design.lut(&[*a, b, source], |v| if v[2] { v[1] } else { v[0] })).collect();
            }
            own.push(self.joined(x, y, &format!("JSIGNED{side}_MULT18")).unwrap_or(LOW));
            let own = kept(self, &format!("INPUT{side}"), own);
            for k in 0..18 {
                for name in ["SRO", "RO"] {
                    let to = self.output(x, y, &format!("J{name}{side}{k}_MULT18"));
                    self.copy(own[k], to);
                }
            }
            sides.push(own);
        }
        let mut signed = [false; 2];
        for (own, is_signed) in sides.iter_mut().zip(&mut signed) {
            match own.pop().unwrap_or(LOW) {
                LOW => {}
                HIGH => *is_signed = true,
                // Only the design knows, so a further bit says it.
                net => {
                    let high = self.design.lut(&[own[17], net], |v| v[0] && v[1]);
                    own.push(high);
                    *is_signed = true;
                }
            }
        }
        let to = self.design.bus(36);
        let [a, b] = [sides[0].clone(), sides[1].clone()];
        self.design.products.push(Product { a, b, signed, to: to.clone() });
        let to = kept(self, "PIPELINE", to);
        let to = kept(self, "OUTPUT", to);
        for (k, net) in to.into_iter().enumerate() {
            let out = self.output(x, y, &format!("JP{k}_MULT18"));
            self.copy(net, out);
        }
        let any = ["ALU54_3", "ALU54_7"].iter().any(|a| {
            let all = self.tiles(x, -7, 7, y, 0);
            self.is(&all, &format!("{a}.MODE"), "ALU54B")
        });
        if any {
            self.lacks("adders of 54 bits (ALU54B)");
        }
    }

    /// A phase locked loop.
    pub fn clock_loop(&mut self, x: i16, y: i16) {
        let tiles: Vec<&Tile> = self.tiles(x, -1, 1, y, 1);
        let chip = self.chip;
        let choice = |work: &Self, name: &str| chip.choice(work.bits, &tiles, name);
        let word = |work: &Self, name: &str| chip.word(work.bits, &tiles, name).unwrap_or(0) as f64;
        let names = ["CLKOP", "CLKOS", "CLKOS2", "CLKOS3"];
        let by = names.map(|n| word(self, &format!("{n}_DIV")) + 1.0);
        let late = names.map(|n| word(self, &format!("{n}_CPHASE")) + word(self, &format!("{n}_FPHASE")) / 8.0);
        // Which output comes back to it.
        let back = self.wire(x, y, "CLKFB_PLL").map(|w| self.end(w));
        let mut fed = match choice(self, "FEEDBK_PATH").unwrap_or("CLKOP") {
            "INT_OS" | "CLKOS" => 1,
            "INT_OS2" | "CLKOS2" => 2,
            "INT_OS3" | "CLKOS3" => 3,
            _ => 0,
        };
        let mut next = back;
        for _ in 0..4 {
            let Some(End::Made(wire)) = next else { break };
            let name = self.tables.names[wire.name as usize].clone();
            if let Some(k) = names.iter().position(|n| name == format!("J{n}_PLL")) {
                fed = k;
                break;
            }
            // Through a switch for clocks.
            let Some(gate) = name.strip_prefix("G_CLKO_") else { break };
            next = self.wire(0, 0, &format!("G_CLKI_{gate}")).map(|w| self.end(w));
        }
        let ratio = (word(self, "CLKFB_DIV") + 1.0) / (word(self, "CLKI_DIV") + 1.0) * by[fed];
        let reference = self.joined(x, y, "CLKI_PLL").unwrap_or(LOW);
        let mut to = Vec::new();
        for (k, name) in names.iter().enumerate() {
            let net = self.output(x, y, &format!("J{name}_PLL"));
            if choice(self, &format!("{name}_ENABLE")) == Some("DISABLED") {
                self.copy(LOW, net);
                continue;
            }
            let late = ((late[k] - late[fed]) / by[k]).rem_euclid(1.0);
            to.push((net, ratio / by[k], late));
        }
        let mut runs = HIGH;
        for (name, is_on) in [("RST", "PLLRST_ENA"), ("STDBY", "STDBY_ENABLE")] {
            if choice(self, is_on) == Some("ENABLED")
                && let Some(stops) = self.joined(x, y, &format!("J{name}_PLL"))
            {
                runs = self.design.lut(&[runs, stops], |v| v[0] && !v[1]);
            }
        }
        let steps = self.joined(x, y, "JPHASESTEP_PLL").unwrap_or(LOW);
        if choice(self, "DPHASE_SOURCE") == Some("ENABLED") && steps > HIGH {
            self.lacks("a clock whose phase the design moves");
        }
        let locked = self.output(x, y, "JLOCK_PLL");
        let other = self.output(x, y, "JINTLOCK_PLL");
        self.copy(locked, other);
        self.design.clocks.push(Clock::Loop(Loop { reference, to, locked: Some(locked), runs, bypass: LOW }));
    }

    /// The oscillator in the chip.
    pub fn own_clock(&mut self, _: i16, _: i16) {
        let chip = self.chip;
        let tiles: Vec<&Tile> = ["EFB0_PICB0", "EFB1_PICB1"].iter().filter_map(|k| chip.all(k).next().map(|t| t.2)).collect();
        let by: f64 = chip.choice(self.bits, &tiles, "OSC.DIV").and_then(|d| d.parse().ok()).unwrap_or(128.0);
        let to = self.output(0, 0, "G_JOSC_OSC");
        // Lattice FPGA-DS-02012: 310 MHz. The longest one stands there as 127.
        let hertz = 310e6 / if by == 127.0 { 128.0 } else { by };
        self.design.clocks.push(Clock::Own { hertz, runs: HIGH, to });
    }

    /// A switch for a clock of the whole chip.
    pub fn gate(&mut self, name: Name) {
        let name = self.tables.names[name as usize].clone();
        let to = self.output(0, 0, &name);
        if let Some(which) = name.strip_prefix("G_CLKO_") {
            let clock = self.joined(0, 0, &format!("G_CLKI_{which}")).unwrap_or(LOW);
            let enable = self.input(0, 0, &format!("G_JCE_{which}"));
            if enable == HIGH {
                return self.copy(clock, to);
            }
            // It switches only while the clock is low.
            let (open, held) = (self.design.not(clock), self.design.net());
            self.design.latches.push(Latch { from: enable, open, to: held });
            self.design.luts.push(Lut { from: [clock, held, LOW, LOW], table: 0x8888, to });
        } else if let Some(which) = name.strip_prefix("G_DCSOUT_") {
            let [a, b] = ["CLK0", "CLK1"].map(|n| self.joined(0, 0, &format!("G_{n}_{which}")).unwrap_or(LOW));
            let [first, second] = ["JSEL0", "JSEL1"].map(|n| self.input(0, 0, &format!("G_{n}_{which}")));
            self.design.luts.push(Lut { from: [a, b, first, second], table: 0x0CA0, to });
            self.lacks("a switch between two clocks: it is taken as if it switched at once");
        }
    }

    /// Divides a quick clock of the edge.
    pub fn divider(&mut self, x: i16, y: i16, k: u8) {
        let side = if x < 5 { 'L' } else { 'R' };
        let tile = self.chip.all(&format!("ECLK_{side}")).next().map(|t| t.2);
        let by = tile.and_then(|t| self.chip.choice(self.bits, &[t], &format!("CLKDIV_{side}{k}.DIV")));
        let clock = self.joined(x, y, &format!("CLKI_CLKDIV{k}")).unwrap_or(LOW);
        let reset = self.joined(x, y, &format!("JRST_CLKDIV{k}")).unwrap_or(LOW);
        let to = self.output(x, y, &format!("JCDIVX_CLKDIV{k}"));
        if by == Some("3.5") {
            self.lacks("a clock divided by 3.5");
        }
        let from = self.design.not(to);
        self.design.flips.push(Flip { edge: Edge { clock, falls: false }, from, enable: HIGH, reset, how: Reset::AtOnce, sets: false, starts: false, to });
    }
}

/// Where a data line has its bit.
fn place_of(line: usize) -> u8 {
    (line / 9 * 16 + line % 9) as u8
}

/// The address lines that matter for data of a width, and the steps that they make.
fn lines_of(address: &[Net], width: usize) -> Vec<(Net, u32)> {
    let least = match width {
        1 => 0,
        2 => 1,
        4 => 2,
        9 => 3,
        18 => 4,
        _ => 5,
    };
    (least..14).map(|k| (address[k], if k < 3 { 1 << k } else { 16 << (k - 3) })).collect()
}
