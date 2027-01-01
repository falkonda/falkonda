//! What the chips are called, and which pin of a package is what.

use super::{Chip, Die, pad};

/// One of the iCE40, as somebody can buy it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub name: &'static str,
    pub die: Die,
    /// As IceStorm calls it. None if the name doesn't tell.
    package: Option<&'static str>,
}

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

/// How names go on behind `ICE40`, and the chip that is inside. The iCE40UL have one that nobody has described.
const NAMES: [(&str, &str, Die); 21] = [
    ("LP384", "iCE40LP384", Die::D384),
    ("LP640", "iCE40LP640", Die::D1k),
    ("LP1K", "iCE40LP1K", Die::D1k),
    ("LP4K", "iCE40LP4K", Die::D8k),
    ("LP8K", "iCE40LP8K", Die::D8k),
    ("HX640", "iCE40HX640", Die::D1k),
    ("HX1K", "iCE40HX1K", Die::D1k),
    ("HX4K", "iCE40HX4K", Die::D8k),
    ("HX8K", "iCE40HX8K", Die::D8k),
    ("UP3K", "iCE40UP3K", Die::D5k),
    ("UP5K", "iCE40UP5K", Die::D5k),
    ("LM1K", "iCE5LM1K", Die::Lm4k),
    ("LM2K", "iCE5LM2K", Die::Lm4k),
    ("LM4K", "iCE5LM4K", Die::Lm4k),
    ("5LP1K", "iCE5LP1K", Die::U4k),
    ("5LP2K", "iCE5LP2K", Die::U4k),
    ("5LP4K", "iCE5LP4K", Die::U4k),
    ("U1K", "iCE5LP1K", Die::U4k),
    ("U2K", "iCE5LP2K", Die::U4k),
    ("U4K", "iCE5LP4K", Die::U4k),
    ("5LM4K", "iCE5LM4K", Die::Lm4k),
];

/// Packages where boards without names of pins are common: the numbers of `CDONE`, `CRESET_B`, and the supplies of the
/// banks.
type Fixed = (&'static str, &'static str, &'static str, &'static [(&'static str, usize)]);
const FIXED: [Fixed; 4] = [
    ("sg48", "7", "8", &[("33", 0), ("22", 1), ("1", 2)]),
    ("tq144", "65", "66", &[]),
    ("tq144:4k", "65", "66", &[]),
    ("cm81", "E6", "H6", &[]),
];

fn packages(die: Die) -> Vec<&'static str> {
    let mut all: Vec<&str> = Chip::of(die).lists("pins ").filter_map(|l| l.strip_prefix("pins ")).collect();
    all.sort_unstable();
    all
}

impl Part {
    /// The chip that a part is, by what is written at it, in capitals.
    pub fn of(names: &str) -> Option<Part> {
        let begins = names.match_indices("ICE").map(|(k, _)| &names[k + 3..]);
        let behind = begins.map(|n| n.strip_prefix("40").unwrap_or(n).trim_start_matches(['-', '_', ' ']));
        behind.filter_map(|n| {
            let (begin, name, die) = NAMES.iter().filter(|o| n.starts_with(o.0)).max_by_key(|o| o.0.len())?;
            let rest = n[begin.len()..].trim_start_matches(['-', '_', ' ']).to_ascii_lowercase();
            // Those with half of a large chip have pins of their own.
            let is_half = begin.ends_with("4K") && *die == Die::D8k;
            let bare = |p: &str| p.trim_end_matches(":4k").trim_end_matches("tr").to_owned();
            let fits = |p: &&str| rest.starts_with(&bare(p)) && p.ends_with(":4k") == is_half;
            Some(Part { name, die: *die, package: packages(*die).into_iter().find(fits) })
        }).next()
    }

    /// Takes the package that pads with these numbers fit best, if the name doesn't tell.
    pub fn with(mut self, numbers: &[&str]) -> Part {
        if self.package.is_none() {
            let chip = Chip::of(self.die);
            let missing = |p: &&str| {
                let pins = chip.list(&format!("pins {p}"));
                let has = |n: &str| pins.iter().any(|r| r[0] == n);
                (pins.iter().filter(|r| !numbers.contains(&r[0].as_str())).count(), numbers.iter().filter(|n| !has(n)).count())
            };
            self.package = packages(self.die).into_iter().filter(|p| missing(p).0 == 0).min_by_key(missing);
        }
        self
    }

    pub fn package(&self) -> Option<&'static str> {
        self.package
    }

    fn rows(&self) -> &'static [Vec<String>] {
        self.package.map_or(&[], |p| Chip::of(self.die).list(&format!("pins {p}")))
    }

    fn place(row: &[String]) -> Option<(usize, usize, usize)> {
        Some((row.get(1)?.parse().ok()?, row.get(2)?.parse().ok()?, row.get(3)?.parse().ok()?))
    }

    /// The pins that a design can use, each by its name and by the count of the chip, as in [`crate::design::Pad`].
    pub fn pins(&self) -> Vec<(&'static str, usize)> {
        let chip = Chip::of(self.die);
        let of = |row: &'static Vec<String>| {
            let (x, y, k) = Self::place(row).unwrap_or_default();
            (row[0].as_str(), pad(chip, x, y, k))
        };
        self.rows().iter().map(of).collect()
    }

    /// What a pad is, by its number and by what it is called, if that is written at it.
    pub fn leg(&self, number: &str, name: &str) -> Option<Use> {
        let fixed = FIXED.iter().find(|f| Some(f.0) == self.package);
        if name.contains("CRESET") || fixed.is_some_and(|f| f.2 == number) {
            return Some(Use::Reset);
        }
        if name.contains("CDONE") || fixed.is_some_and(|f| f.1 == number) {
            return Some(Use::Done);
        }
        self.rows().iter().position(|r| r[0] == number).map(Use::Pin)
    }

    /// The bank of a pin, whose supply it gets.
    pub fn bank(&self, pin: usize) -> Option<usize> {
        let (x, y, _) = Self::place(self.rows().get(pin)?)?;
        let chip = Chip::of(self.die);
        Some(match self.die {
            _ if y + 1 == chip.height => 0,
            // These have pins only above and below.
            Die::D5k | Die::U4k if x >= 15 => 1,
            _ if y == 0 => 2,
            _ if x == 0 => 3,
            _ => 1,
        })
    }

    /// The bank that a pad brings the supply of.
    pub fn supplies(&self, number: &str, name: &str) -> Option<usize> {
        let fixed = FIXED.iter().find(|f| Some(f.0) == self.package);
        let told = name.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').find(|w| w.contains("VCCIO"));
        let by_name = told.and_then(|w| {
            let digit = w.split_once("VCCIO").and_then(|(_, b)| b.chars().find(char::is_ascii_digit));
            Some(digit.or(w.contains("SPI").then_some('2'))? as usize - '0' as usize)
        });
        by_name.or_else(|| fixed?.3.iter().find(|s| s.0 == number).map(|s| s.1))
    }

    /// The pins at the flash.
    pub fn loads(&self) -> Option<Loads> {
        let (first, second) = match self.die {
            Die::D1k => (11, 12),
            Die::D8k => (30, 31),
            Die::D5k | Die::U4k => (23, 24),
            // Nobody has written down where they are.
            Die::D384 | Die::Lm4k => return None,
        };
        let at = |x: usize, k: usize| self.rows().iter().position(|r| Self::place(r) == Some((x, 0, k)));
        Some(Loads { out: at(first, 0)?, into: at(first, 1)?, clock: at(second, 0)?, select: at(second, 1)? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tell_chip_and_package() {
        let is = |names: &str, name: &str, package: Option<&str>| {
            let part = Part::of(names).unwrap_or_else(|| panic!("{names}"));
            assert_eq!((part.name, part.package), (name, package), "{names}");
        };
        is("ICE40UP5K-SG48ITR QFN-48-1EP_7X7MM", "iCE40UP5K", Some("sg48"));
        is("ICE40-LP8K-CM81", "iCE40LP8K", Some("cm81"));
        is("ICE40HX4K-TQ144", "iCE40HX4K", Some("tq144:4k"));
        is("ICE40HX8K-CT256", "iCE40HX8K", Some("ct256"));
        is("ICE40LP1K-SWG16TR", "iCE40LP1K", Some("swg16tr"));
        is("ICE5LP4K-SG48ITR50", "iCE5LP4K", Some("sg48"));
        is("ICE40HX1K", "iCE40HX1K", None);
        assert!(Part::of("ICE40UL1K-SWG16").is_none());
        assert!(Part::of("SERVICE 40").is_none());
    }

    #[test]
    fn pads_tell_the_package_and_what_pins_are_for() {
        let numbers: Vec<String> = (1..=144).map(|n| n.to_string()).collect();
        let numbers: Vec<&str> = numbers.iter().map(String::as_str).collect();
        let part = Part::of("ICE40HX1K").map(|p| p.with(&numbers)).expect("a chip");
        assert_eq!(part.package, Some("tq144"));
        assert_eq!(part.leg("66", ""), Some(Use::Reset));
        assert_eq!(part.leg("65", ""), Some(Use::Done));
        assert_eq!(part.leg("1", "VCCIO"), part.leg("1", ""));
        let loads = part.loads().expect("pins at the flash");
        let names = part.pins();
        assert_eq!([loads.out, loads.into, loads.clock, loads.select].map(|k| names[k].0), ["67", "68", "70", "71"]);
        // The iCEBreaker: button, lamp and its serial line.
        let part = Part::of("ICE40UP5K-SG48").expect("a chip");
        let bank = |n: &str| match part.leg(n, "") {
            Some(Use::Pin(k)) => part.bank(k),
            _ => None,
        };
        assert_eq!(["37", "35", "9", "14", "6", "2"].map(bank), [0, 0, 1, 1, 2, 2].map(Some));
        assert_eq!(part.supplies("22", "SPI_VCCIO1"), Some(1));
        assert_eq!(part.supplies("1", ""), Some(2));
        assert_eq!(part.leg("5", "VCC"), None);
    }
}
