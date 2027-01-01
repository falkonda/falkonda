//! How fast a memory runs on a board: what the memory can do, by its part number, and what its controller can do.

use ecad_intent::MemoryKind;

/// Who says how fast it is.
#[derive(Clone, PartialEq, Debug)]
pub enum Because {
    /// The part number of the memory, which stands here.
    Memory(String),
    /// The controller can do no more.
    Controller(&'static str),
    Told,
    /// Nothing is known, so it is what is usual for the kind.
    Usual,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Speed {
    /// Millions of bits per second on each data line.
    pub rate: f64,
    pub because: Because,
    /// What the memory alone could do, if its part number tells.
    pub memory: Option<f64>,
}

/// What a controller says about itself, for the time of a bit or a clock in picoseconds.
#[derive(Clone, Copy, Debug)]
pub struct Own {
    /// How much less than half a bit its data is there before and after its strobe.
    pub data: fn(bit: f64) -> [f64; 2],
    /// The same for commands and half a clock.
    pub commands: fn(clock: f64) -> [f64; 2],
    /// How long it needs data before and after the middle of the bit where it reads.
    pub hears: fn(bit: f64) -> [f64; 2],
}

/// A processor or other chip that memories are connected to.
#[derive(Clone, Copy, Debug)]
pub struct Controller {
    pub name: &'static str,
    /// How its part numbers begin.
    starts: &'static [&'static str],
    /// The most that it can do: for a kind of memory, and if something else stands in its part number.
    most: &'static [(MemoryKind, &'static str, f64)],
    pub own: Option<Own>,
    /// It looks for the best moment to read and write each byte, when it is switched on.
    pub is_trained: bool,
    pub from: &'static str,
}

use MemoryKind::{Ddr3, Ddr4, Lpddr4};

const CONTROLLERS: [Controller; 5] = [
    Controller {
        name: "AM335x",
        starts: &["AM335", "XAM335"],
        most: &[(Ddr3, "", 800.0)],
        own: None,
        is_trained: false,
        from: "BeagleBone Black, System Reference Manual: a clock of 400 MHz",
    },
    Controller {
        name: "AM57x",
        starts: &["AM57", "XAM57"],
        most: &[(Ddr3, "", 1066.0)],
        own: None,
        is_trained: false,
        from: "BeagleBone AI, System Reference Manual, 3.3.1: a clock of up to 533 MHz",
    },
    Controller {
        name: "i.MX 6Dual/6Quad",
        starts: &["MCIMX6Q", "MCIMX6D"],
        most: &[(Ddr3, "", 1066.0)],
        // Its table is for a clock of 528 MHz. Data is good for 240 ps on both sides of the strobe, commands for 500 ps
        // before and 400 ps after the clock, and it has to see data for 450 ps.
        own: Some(Own {
            data: |_| [469.0 - 240.0; 2],
            commands: |_| [938.0 - 500.0, 938.0 - 400.0],
            hears: |_| [225.0; 2],
        }),
        is_trained: true,
        from: "i.MX 6Dual/6Quad data sheet, DDR SDRAM specific parameters",
    },
    Controller {
        name: "Zynq UltraScale+",
        starts: &["XCZU"],
        most: &[
            (Ddr4, "SFVA625", 2133.0),
            (Ddr4, "SBVA484", 1866.0),
            (Ddr4, "", 2400.0),
            (Ddr3, "SFVA625", 1866.0),
            (Ddr3, "SBVA484", 1066.0),
            (Ddr3, "", 2133.0),
            (Lpddr4, "SFVA625", 2133.0),
            (Lpddr4, "SBVA484", 1866.0),
            (Lpddr4, "", 2400.0),
        ],
        own: None,
        is_trained: true,
        from: "AMD DS925, table 3",
    },
    Controller {
        name: "ECP5",
        starts: &["LFE5U"],
        most: &[(Ddr3, "-6", 624.0), (Ddr3, "-7", 700.0), (Ddr3, "", 800.0)],
        own: Some(Own {
            data: |bit| [0.25 * bit; 2],
            commands: |clock| [0.25 * clock; 2],
            hears: |_| [260.0; 2],
        }),
        is_trained: false,
        from: "Lattice FPGA-DS-02012, table 3.22",
    },
];

/// A part number without what people put between its letters.
fn plain(name: &str) -> String {
    name.to_uppercase().chars().filter(|c| !c.is_whitespace()).collect()
}

impl Controller {
    /// By its part number.
    pub fn named(name: &str) -> Option<&'static Controller> {
        let name = plain(name);
        CONTROLLERS.iter().find(|c| c.starts.iter().any(|s| name.starts_with(s)))
    }

    /// The most bits on a line in a second with a kind of memory, in millions.
    pub fn most(&self, name: &str, kind: MemoryKind) -> Option<f64> {
        let name = plain(name);
        self.most.iter().find(|m| m.0 == kind && name.contains(m.1)).map(|m| m.2)
    }
}

/// What the makers write at the end of their part numbers, and what it stands for. Micron and others write the time of a
/// clock, so `-125` is 1.25 ns, or 1600 Mbit/s. Each line says how the part number begins.
const GRADES: [(&str, &[(&str, f64)]); 7] = [
    // Micron: part numbering of DDR3, DDR4 and LPDDR4.
    ("MT41", &[("-25", 800.0), ("-187", 1066.0), ("-15", 1333.0), ("-125", 1600.0), ("-107", 1866.0), ("-093", 2133.0)]),
    (
        "MT40",
        &[("-125", 1600.0), ("-107", 1866.0), ("-093", 2133.0), ("-083", 2400.0), ("-075", 2666.0), ("-068", 2933.0), ("-062", 3200.0)],
    ),
    ("MT53", &[("-062", 3200.0), ("-053", 3733.0), ("-046", 4266.0)]),
    // Kingston: D2516ECMDXGJD and others.
    ("D", &[("XGGB", 1600.0), ("XGJD", 1866.0), ("XGME", 2133.0)]),
    // Alliance: AS4C256M16D3.
    ("AS4C", &[("-15", 1333.0), ("-12", 1600.0), ("-10", 1866.0), ("-93", 2133.0), ("-83", 2400.0), ("-75", 2666.0), ("-62", 3200.0)]),
    // Intelligent Memory.
    ("IM", &[("-15", 1333.0), ("-125", 1600.0), ("-107", 1866.0), ("-093", 2133.0), ("-075", 2666.0), ("-062", 3200.0), ("-046", 4266.0)]),
    // ISSI writes what Micron does.
    (
        "IS4",
        &[("-187", 1066.0), ("-15", 1333.0), ("-125", 1600.0), ("-107", 1866.0), ("-093", 2133.0), ("-083", 2400.0), ("-075", 2666.0), ("-062", 3200.0)],
    ),
];

/// What a memory can do by its part number, or by a value such as `DDR3L-1600`.
pub fn grade(name: &str) -> Option<f64> {
    let name = plain(name);
    if let Some((_, grades)) = GRADES.iter().find(|g| name.starts_with(g.0)) {
        // The longest one counts, as `-125` begins like `-12`.
        let found = grades.iter().filter(|g| has_grade(&name, g.0)).max_by_key(|g| g.0.len());
        if let Some(found) = found {
            return Some(found.1);
        }
    }
    let at = name.find("DDR")?;
    let number: String = name[at + 4..].chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    number.parse().ok().filter(|n| (800.0..=10_000.0).contains(n))
}

/// Whether it stands there and no other digit comes after it.
fn has_grade(name: &str, grade: &str) -> bool {
    name.match_indices(grade).any(|(at, _)| !name[at + grade.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

/// What is usual where nobody says more.
fn usual(kind: MemoryKind) -> f64 {
    match kind {
        Ddr4 => 2666.0,
        Lpddr4 => 3200.0,
        _ => 1600.0,
    }
}

/// `memory` and `controller` are part numbers. `told` is what the person says.
pub fn speed(kind: MemoryKind, memory: &str, controller: Option<&str>, told: Option<f64>) -> Speed {
    let own = grade(memory);
    let most = controller.and_then(|n| Controller::named(n).and_then(|c| Some((c.name, c.most(n, kind)?))));
    let (rate, because) = match (told, own, most) {
        (Some(told), ..) => (told, Because::Told),
        (_, own, Some((name, most))) if own.is_none_or(|own| most <= own) => (most, Because::Controller(name)),
        (_, Some(own), _) => (own, Because::Memory(memory.to_owned())),
        _ => (usual(kind), Because::Usual),
    };
    Speed { rate, because, memory: own }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_numbers_tell_the_speed() {
        for (name, rate) in [
            ("MT41J128M16HA-15E_D_TR", Some(1333.0)),
            ("MT41K256M16TW-107:P", Some(1866.0)),
            ("MT41K256M16HA-125 IT:E", Some(1600.0)),
            ("MT40A512M16LY-075-E", Some(2666.0)),
            ("MT40A512M16LY-062E:E", Some(3200.0)),
            ("D2516ECMDXGJD-U", Some(1866.0)),
            ("D2516EC4BXGGB", Some(1600.0)),
            ("AS4C256M16D3LC-12BCN", Some(1600.0)),
            ("IS43TR16256A-125KBL", Some(1600.0)),
            ("DDR3L-1600", Some(1600.0)),
            ("LPDDR4 3200", Some(3200.0)),
            ("DDR3", None),
            ("MT41K256M16", None),
        ] {
            assert_eq!(grade(name), rate, "{name}");
        }
    }

    #[test]
    fn the_slower_one_says_how_fast_it_goes() {
        let s = speed(Ddr4, "MT40A512M16LY-075-E", Some("XCZU4CG-1SFVC784E"), None);
        assert_eq!((s.rate, s.because, s.memory), (2400.0, Because::Controller("Zynq UltraScale+"), Some(2666.0)));
        let s = speed(Ddr3, "MT41K256M16TW-187E", Some("XCZU4CG-1SFVC784E"), None);
        assert_eq!((s.rate, s.because), (1066.0, Because::Memory("MT41K256M16TW-187E".to_owned())));
        assert_eq!(speed(Ddr3, "RAM", Some("SOMETHING"), None).because, Because::Usual);
        assert_eq!(speed(Ddr3, "RAM", None, Some(1333.0)).rate, 1333.0);
    }
}
