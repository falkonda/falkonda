//! The pins of an ECP5, and the registers beside them.

use super::chip::Tile;
use super::fabric::Work;
use crate::design::*;

/// The number of the pin that is the clock of the flash. It is no pin for the design, but that can take it over.
pub const FLASH_CLOCK: usize = usize::MAX - 1;

/// The resistors in the pins, from the middle of what Lattice FPGA-DS-02012 gives for their currents.
const PULL: f64 = 40e3;

impl<'a> Work<'a> {
    /// The tiles with the settings of a pin: of itself, and of what stands between it and the cells.
    fn pin_tiles(&self, x: i16, y: i16, letter: char) -> Option<[&'a Tile; 2]> {
        let first = |x: i16, y: i16, kinds: &[&str]| kinds.iter().find_map(|k| self.tile(x, y, k));
        let is_first = letter == 'A';
        let next = if is_first { x } else { x + 1 };
        if y == 0 {
            return Some(if is_first {
                [first(x, 0, &["PIOT0"])?, first(x, 1, &["PICT0"])?]
            } else {
                [first(next, 0, &["PIOT1"])?, first(next, 1, &["PICT1"])?]
            });
        }
        if usize::from(y as u16) == self.chip.rows {
            let kinds = if is_first { ["PICB0", "EFB0_PICB0", "EFB2_PICB0", "SPICB0"] } else { ["PICB1", "EFB1_PICB1", "EFB3_PICB1", "-"] };
            let own = first(next, y, &kinds)?;
            return Some([own, own]);
        }
        let side = if x == 0 { 'L' } else { 'R' };
        let between = if letter < 'C' {
            first(x, y, &[&format!("PIC{side}0")])
        } else {
            first(x, y + 2, &[&format!("PIC{side}2"), "MIB_CIB_LR"])
        };
        Some([first(x, y + 1, &[&format!("PIC{side}1")])?, between?])
    }

    /// Takes all pins as they are set, with what the design gives to them.
    pub fn pins(&mut self) {
        let chip = self.chip;
        for (pad, site) in chip.sites.iter().enumerate() {
            let (x, y, l) = (site.x as i16, site.y as i16, site.letter);
            let Some([own, between]) = self.pin_tiles(x, y, l) else { continue };
            let pin = format!("PIO{l}");
            // Each of the two has a part of it.
            let told = chip.pin_kind(self.bits, between, &pin).or_else(|| chip.pin_kind(self.bits, own, &pin));
            let (can_drive, mut is_pair) = told.unwrap_or((false, false));
            if !can_drive {
                is_pair = chip.pin_kind(self.bits, own, &pin).is_some_and(|k| k.1);
            }
            let pull = chip.choice(self.bits, &[own], &format!("{pin}.PULLMODE"));
            let is_open = self.is(&[own], &format!("{pin}.OPENDRAIN"), "ON");
            let (mut out, mut drives) = (LOW, LOW);
            if can_drive {
                let takes = |work: &Self, name: &str, value: &str| work.is(&[between], &format!("{pin}.{name}"), value);
                let is_kept = ["DATAMUX_ODDR", "DATAMUX_OREG", "DATAMUX_MDDR"].iter().any(|n| takes(self, n, "IOLDO"));
                out = self.input(x, y, &format!("{}{l}_PIO", if is_kept { "IOLDO" } else { "PADDO" }));
                let lets_go = if takes(self, "TRIMUX_TSREG", "IOLTO") { "IOLTO" } else { "PADDT" };
                let lets_go = self.joined(x, y, &format!("{lets_go}{l}_PIO")).unwrap_or(LOW);
                drives = self.design.not(lets_go);
            }
            let other = chip.site(site.x, site.y, if l == 'A' { 'B' } else { 'D' }).filter(|_| is_pair && matches!(l, 'A' | 'C'));
            let (pulls_up, pulls_down) = match pull {
                Some("UP") => (Some(PULL), None),
                Some("NONE") => (None, None),
                _ => (None, Some(PULL)),
            };
            let new = Pad { pad, level: None, against: other, out, drives, pulls_up, pulls_down, is_open, sinks: None };
            if let Some(pad) = other.filter(|_| drives != LOW) {
                let out = self.design.not(out);
                self.design.pads.push(Pad { pad, against: None, out, ..new.clone() });
            }
            if !self.design.pads.iter().any(|p| p.pad == pad) {
                self.design.pads.push(new);
            }
        }
        self.flash_clock();
    }

    /// The design can take over the clock of the flash, to read on in it.
    fn flash_clock(&mut self) {
        let tile = |kind: &str| self.chip.all(kind).next();
        let (Some((x, y, _)), Some((_, _, mode))) = (tile("EFB1_PICB1"), tile("EFB3_PICB1")) else { return };
        if self.is(&[mode], "CCLK.MODE", "USRMCLK") {
            let (x, y) = (x as i16 - 5, y as i16);
            let out = self.input(x, y, "JPADDO_CCLK");
            let lets_go = self.joined(x, y, "JPADDT_CCLK").unwrap_or(LOW);
            let drives = self.design.not(lets_go);
            self.design.pads.push(Pad { pad: FLASH_CLOCK, level: None, against: None, out, drives, pulls_up: None, pulls_down: None, is_open: false, sinks: None });
        }
    }

    /// The registers beside a pin.
    pub fn pin_logic(&mut self, x: i16, y: i16, l: char) {
        let Some([_, tile]) = self.pin_tiles(x, y, l) else { return };
        let kind = if x == 0 || usize::from(x as u16) == self.chip.columns { "IOLOGIC" } else { "SIOLOGIC" };
        let wire = |name: &str| format!("{name}{l}_{kind}");
        let set = |name: &str| format!("IOLOGIC{l}.{name}");
        let choice = |work: &Self, name: &str| work.chip.choice(work.bits, &[tile], &set(name));
        let mode = choice(self, "MODE").unwrap_or("NONE");
        if !matches!(mode, "IREG_OREG" | "IDDRX1_ODDRX1" | "NONE") {
            self.lacks(if mode == "MIDDRX_MODDRX" { "its pins for DDR memories" } else { "pins that take four or seven bits with each clock" });
        }
        let clock = self.joined(x, y, &wire("JCLK")).unwrap_or(LOW);
        let edge = |work: &Self, name: &str| match choice(work, name) {
            Some("CLK") => Edge { clock, falls: false },
            Some("INV") => Edge { clock, falls: true },
            _ => Edge { clock: LOW, falls: false },
        };
        let (edge_in, edge_out) = (edge(self, "CLKIMUX"), edge(self, "CLKOMUX"));
        let enable = self.input(x, y, &wire("JCE"));
        let enable = self.turned(&[tile], &set("CEMUX"), enable);
        let held = |work: &Self, name: &str| if choice(work, name) == Some("1") { HIGH } else { enable };
        let (enable_in, enable_out) = (held(self, "CEIMUX"), held(self, "CEOMUX"));
        let reset = match self.joined(x, y, &wire("JLSR")) {
            Some(net) => self.turned(&[tile], &set("LSRMUX"), net),
            None => LOW,
        };
        let resets = |work: &Self, name: &str| if choice(work, name) == Some("LSRMUX") { reset } else { LOW };
        let (reset_in, reset_out) = (resets(self, "LSRIMUX"), resets(self, "LSROMUX"));
        let how = if choice(self, "SRMODE") == Some("LSR_OVER_CE") { Reset::Clocked } else { Reset::AtOnce };
        let is_held = choice(self, "GSR") != Some("DISABLED");
        let flip = |work: &mut Self, edge: Edge, from: Net, enable: Net, reset: Net, sets: &str| {
            let to = work.design.net();
            let sets = choice(work, sets) == Some("SET");
            work.push_flip(Flip { edge, from, enable, reset, how, sets, starts: sets, to }, is_held);
            to
        };
        let turned = |edge: Edge| Edge { falls: !edge.falls, ..edge };

        // In.
        let level = self.input(x, y, &wire("DI"));
        let straight = self.output(x, y, &wire("INDD"));
        let bare = self.input(x, y, &wire("PADDI"));
        self.copy(bare, straight);
        let first = flip(self, edge_in, level, enable_in, reset_in, "FF.REGSET");
        let to = self.output(x, y, &wire("JINFF"));
        self.copy(first, to);
        if mode == "IDDRX1_ODDRX1" {
            // Both halves come out together, one clock later.
            let second = flip(self, turned(edge_in), level, enable_in, reset_in, "FF.REGSET");
            for (from, name) in [(first, "JRXDATA0"), (second, "JRXDATA1")] {
                let from = flip(self, edge_in, from, enable_in, reset_in, "FF.REGSET");
                let to = self.output(x, y, &wire(name));
                self.copy(from, to);
            }
        }
        // Out.
        let first = self.input(x, y, &wire("JTXDATA0"));
        let mut out = flip(self, edge_out, first, enable_out, reset_out, "OUTREG.REGSET");
        if mode == "IDDRX1_ODDRX1" {
            let second = self.input(x, y, &wire("JTXDATA1"));
            let second = flip(self, edge_out, second, enable_out, reset_out, "OUTREG.REGSET");
            let falls = edge_out.falls;
            out = self.design.lut(&[clock, out, second], |v| if v[0] != falls { v[1] } else { v[2] });
        }
        for name in ["IOLDO", "IOLDOD"] {
            let to = self.output(x, y, &wire(name));
            self.copy(out, to);
        }
        let lets_go = self.joined(x, y, &wire("JTSDATA0")).unwrap_or(LOW);
        let lets_go = flip(self, edge_out, lets_go, enable_out, reset_out, "TSREG.REGSET");
        let to = self.output(x, y, &wire("IOLTO"));
        self.copy(lets_go, to);
    }
}
