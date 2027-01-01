//! What the chips are called, and which pin of a package is what.

use super::{Chip, Die, FLASH_CLOCK};
use crate::part::{Loads, Use};

/// One of the ECP5, as somebody can buy it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub name: &'static str,
    /// The number that a bitstream has to name.
    pub id: u32,
    /// As Project Trellis calls it. None if the name doesn't tell.
    package: Option<&'static str>,
}

/// How names go on behind `LFE5U`, and their numbers, from Project Trellis.
const NAMES: [(&str, &str, u32); 10] = [
    ("-12", "LFE5U-12F", 0x2111_1043),
    ("-25", "LFE5U-25F", 0x4111_1043),
    ("-45", "LFE5U-45F", 0x4111_2043),
    ("-85", "LFE5U-85F", 0x4111_3043),
    ("M-25", "LFE5UM-25F", 0x0111_1043),
    ("M-45", "LFE5UM-45F", 0x0111_2043),
    ("M-85", "LFE5UM-85F", 0x0111_3043),
    ("M5G-25", "LFE5UM5G-25F", 0x8111_1043),
    ("M5G-45", "LFE5UM5G-45F", 0x8111_2043),
    ("M5G-85", "LFE5UM5G-85F", 0x8111_3043),
];

/// What the packages are called in the names of parts.
const PACKAGES: [(&str, &str); 5] =
    [("BG256", "CABGA256"), ("BG381", "CABGA381"), ("BG554", "CABGA554"), ("BG756", "CABGA756"), ("MG285", "CSFBGA285")];

/// The pins for loading that no design has, in packages where KiCad's library names them: the clock of the flash, and
/// that which says that the design is there.
const FIXED: [(&str, &str, &str); 2] = [("CABGA381", "U3", "Y3"), ("CABGA756", "AM3", "AJ4")];

/// The name of the chip that a number belongs to.
pub fn named(id: u32) -> Option<&'static str> {
    NAMES.iter().find(|n| n.2 == id).map(|n| n.1)
}

impl Part {
    /// The chip that a part is, by what is written at it, in capitals.
    pub fn of(names: &str) -> Option<Part> {
        names.match_indices("LFE5U").find_map(|(k, begin)| {
            let rest = &names[k + begin.len()..];
            let (_, name, id) = NAMES.iter().find(|n| rest.starts_with(n.0))?;
            let called = PACKAGES.iter().find(|p| rest.contains(p.0)).map(|p| p.1);
            Some(Part { name, id: *id, package: called })
        })
    }

    fn chip(&self) -> &'static Chip {
        Chip::of(Die::of(self.id).unwrap_or(Die::D25))
    }

    /// Takes the package that pads with these numbers fit best, if the name doesn't tell.
    pub fn with(mut self, numbers: &[&str]) -> Part {
        if self.package.is_none() {
            let has_all = |p: &&(&str, &'static str)| {
                let pins = self.chip().package(p.1);
                pins.is_some_and(|p| p.1.iter().all(|pin| numbers.contains(&pin.0.as_str())))
            };
            let count = |p: &&(&str, &'static str)| self.chip().package(p.1).map_or(0, |p| p.1.len());
            self.package = PACKAGES.iter().filter(has_all).max_by_key(count).map(|p| p.1);
        }
        self
    }

    pub fn package(&self) -> Option<&'static str> {
        self.package
    }

    fn rows(&self) -> &'static [(String, usize)] {
        self.package.and_then(|p| self.chip().package(p)).map_or(&[], |p| &p.1)
    }

    /// The pins that a design can use, each by its name and by the count of the chip, as in [`crate::design::Pad`]. The
    /// last one is the clock of the flash.
    pub fn pins(&self) -> Vec<(&'static str, usize)> {
        let rows = self.rows().iter().map(|r| (r.0.as_str(), r.1));
        rows.chain([("CCLK", FLASH_CLOCK)]).collect()
    }

    /// What a pad is, by its number and by what it is called, if that is written at it.
    pub fn leg(&self, number: &str, name: &str) -> Option<Use> {
        let rows = self.rows();
        if let Some(k) = rows.iter().position(|r| r.0 == number) {
            return Some(Use::Pin(k));
        }
        let fixed = FIXED.iter().find(|f| Some(f.0) == self.package);
        let is = |words: &[&str]| words.iter().any(|w| name.contains(w));
        if is(&["PROGRAM"]) {
            return Some(Use::Reset);
        }
        if name == "DONE" || fixed.is_some_and(|f| f.2 == number) {
            return Some(Use::Done);
        }
        (is(&["CCLK", "MCLK"]) || fixed.is_some_and(|f| f.1 == number)).then_some(Use::Pin(rows.len()))
    }

    /// The bank of a pin, whose supply it gets.
    pub fn bank(&self, pin: usize) -> Option<usize> {
        let Some((_, site)) = self.rows().get(pin) else { return Some(8) };
        self.chip().sites.get(*site).map(|s| s.bank)
    }

    /// The bank that a pad brings the supply of.
    pub fn supplies(&self, name: &str) -> Option<usize> {
        let (_, behind) = name.split_once("VCCIO")?;
        let digit = behind.trim_start_matches(['_', ' ']).chars().next()?;
        digit.to_digit(10).map(|d| d as usize)
    }

    /// The pins at the flash.
    pub fn loads(&self) -> Option<Loads> {
        let sites = &self.chip().sites;
        let at = |word: &str| {
            let is_it = |r: &(String, usize)| sites.get(r.1).is_some_and(|s| s.does.split('/').any(|w| w == word));
            self.rows().iter().position(is_it)
        };
        Some(Loads { out: at("MOSI")?, into: at("MISO")?, clock: self.rows().len(), select: at("CSSPIN")? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tell_chip_package_and_pins() {
        let part = Part::of("LFE5U-85F-6BG381C").expect("a chip");
        assert_eq!((part.name, part.package), ("LFE5U-85F", Some("CABGA381")));
        assert_eq!(Part::of("LFE5UM5G-45F-8MG285C").map(|p| (p.name, p.package)), Some(("LFE5UM5G-45F", Some("CSFBGA285"))));
        assert_eq!(Part::of("LFE5UM-25F").map(|p| (p.name, p.package)), Some(("LFE5UM-25F", None)));
        assert!(Part::of("LFE5").is_none());
        // As on the ULX3S.
        let loads = part.loads().expect("pins at the flash");
        let pins = part.pins();
        assert_eq!([loads.out, loads.into, loads.clock, loads.select].map(|k| pins[k].0), ["W2", "V2", "CCLK", "R2"]);
        assert_eq!(part.leg("U3", ""), Some(Use::Pin(loads.clock)));
        assert_eq!(part.leg("W3", "PROGRAMN"), Some(Use::Reset));
        assert_eq!(part.leg("Y3", "DONE"), Some(Use::Done));
        assert_eq!((part.supplies("VCCIO2"), part.leg("A1", "GND")), (Some(2), None));
    }
}
