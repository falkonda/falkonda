//! What memories ask of the lines at their pins, by kind and speed, from data sheets that anybody can read.
//!
//! - DDR3 at 1.5 V: Micron, 2Gb DDR3 SDRAM, Rev. K 04/10, tables 56 and 57. For 2133: Alliance, AS4C256M16D3C.
//! - DDR3L at 1.35 V: Micron, 4Gb DDR3L SDRAM, Rev. H 4/13, table 20.
//! - DDR4: Micron, 8Gb DDR4 SDRAM, Rev. N.
//! - LPDDR4: Intelligent Memory, IMAG32L4KBB.
//! - The error of the reference: Micron, TN-41-13 (30 mV, constant and noise together). It is the same as what the
//!   sheets of DDR3 allow, 1 % of the supply for each of the two.
//!
//! Numbers of memories hold at their balls, so the way inside of their case is in them.

use ecad_intent::MemoryKind;

/// A signal is so far from the reference for at least so long, in volts and picoseconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Level {
    pub volts: f64,
    pub ps: f64,
}

/// What a receiver asks for around the edge that it reads a line with.
#[derive(Clone, PartialEq, Debug)]
pub struct Takes {
    /// Before it. Some memories leave a choice. All levels of one of them have to be kept.
    pub before: Vec<Vec<Level>>,
    pub after: Vec<Level>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Numbers {
    /// The column of the data sheet, in millions of bits per second.
    pub column: f64,
    pub data: Takes,
    pub commands: Takes,
    /// Where the memory sends: how long after its strobe the last line has its bit, and how long before the next edge of
    /// the strobe the first line loses it, in picoseconds.
    pub sends: [f64; 2],
    /// How far off the reference of its receivers is, in volts.
    pub reference: f64,
    /// Strobes come with the clock, but for so much of a clock.
    pub strobe: Option<f64>,
    /// Whether the standard wants the controller to look for the best moment by itself.
    pub is_trained: bool,
    pub from: &'static str,
}

/// The error of a reference that is made by resistors on the board.
const REFERENCE: f64 = 0.030;
/// Of one that the memory makes by itself and that is searched in steps: half a step of 0.65 % and 0.15 % of 1.2 V.
const SEARCHED: f64 = 0.006;

/// Setup: volts of the level, the time there, and the time from the reference on at 1 V/ns.
struct Old {
    speed: f64,
    data: &'static [[f64; 3]],
    data_after: [f64; 3],
    commands: &'static [[f64; 3]],
    commands_after: [f64; 3],
    skew: f64,
}

const DDR3: [Old; 6] = [
    Old {
        speed: 800.0,
        data: &[[175.0, 75.0, 250.0], [150.0, 125.0, 275.0]],
        data_after: [100.0, 150.0, 250.0],
        commands: &[[175.0, 200.0, 375.0], [150.0, 350.0, 500.0]],
        commands_after: [100.0, 275.0, 375.0],
        skew: 200.0,
    },
    Old {
        speed: 1066.0,
        data: &[[175.0, 25.0, 200.0], [150.0, 75.0, 250.0]],
        data_after: [100.0, 100.0, 200.0],
        commands: &[[175.0, 125.0, 300.0], [150.0, 275.0, 425.0]],
        commands_after: [100.0, 200.0, 300.0],
        skew: 150.0,
    },
    Old {
        speed: 1333.0,
        data: &[[150.0, 30.0, 180.0]],
        data_after: [100.0, 65.0, 165.0],
        commands: &[[175.0, 65.0, 240.0], [150.0, 190.0, 340.0]],
        commands_after: [100.0, 140.0, 240.0],
        skew: 125.0,
    },
    Old {
        speed: 1600.0,
        data: &[[150.0, 10.0, 160.0]],
        data_after: [100.0, 45.0, 145.0],
        commands: &[[175.0, 45.0, 220.0], [150.0, 170.0, 320.0]],
        commands_after: [100.0, 120.0, 220.0],
        skew: 100.0,
    },
    // From here on for edges of data with 2 V/ns.
    Old {
        speed: 1866.0,
        data: &[[135.0, 68.0, 135.5]],
        data_after: [100.0, 70.0, 120.0],
        commands: &[[135.0, 65.0, 200.0], [125.0, 150.0, 275.0]],
        commands_after: [100.0, 100.0, 200.0],
        skew: 85.0,
    },
    Old {
        speed: 2133.0,
        data: &[[135.0, 53.0, 120.5]],
        data_after: [100.0, 55.0, 105.0],
        commands: &[[135.0, 60.0, 195.0], [125.0, 135.0, 260.0]],
        commands_after: [100.0, 95.0, 195.0],
        skew: 75.0,
    },
];

const DDR3L: [Old; 5] = [
    Old {
        speed: 800.0,
        data: &[[160.0, 90.0, 250.0], [135.0, 140.0, 275.0]],
        data_after: [90.0, 160.0, 250.0],
        commands: &[[160.0, 215.0, 375.0], [135.0, 365.0, 500.0]],
        commands_after: [90.0, 285.0, 375.0],
        skew: 200.0,
    },
    Old {
        speed: 1066.0,
        data: &[[160.0, 40.0, 200.0], [135.0, 90.0, 225.0]],
        data_after: [90.0, 110.0, 200.0],
        commands: &[[160.0, 140.0, 300.0], [135.0, 290.0, 425.0]],
        commands_after: [90.0, 210.0, 300.0],
        skew: 150.0,
    },
    Old {
        speed: 1333.0,
        data: &[[135.0, 45.0, 180.0]],
        data_after: [90.0, 75.0, 165.0],
        commands: &[[160.0, 80.0, 240.0], [135.0, 205.0, 340.0]],
        commands_after: [90.0, 150.0, 240.0],
        skew: 125.0,
    },
    Old {
        speed: 1600.0,
        data: &[[135.0, 25.0, 160.0]],
        data_after: [90.0, 55.0, 145.0],
        commands: &[[160.0, 60.0, 220.0], [135.0, 185.0, 320.0]],
        commands_after: [90.0, 130.0, 220.0],
        skew: 100.0,
    },
    Old {
        speed: 1866.0,
        data: &[[130.0, 70.0, 135.0]],
        data_after: [90.0, 75.0, 110.0],
        commands: &[[135.0, 65.0, 200.0], [125.0, 150.0, 275.0]],
        commands_after: [90.0, 110.0, 200.0],
        skew: 85.0,
    },
];

/// The mask of data: height in millivolts, width in bits, and how far pins of a byte are apart inside, in bits. How data
/// that the memory sends comes after its strobe and how long it stays, in bits. Commands: millivolts and picoseconds
/// before and after the clock, and from the reference on.
struct New {
    speed: f64,
    mask: [f64; 3],
    sends: [f64; 2],
    before: [f64; 2],
    after: [f64; 2],
    reference: f64,
}

const DDR4: [New; 7] = [
    New { speed: 1600.0, mask: [136.0, 0.2, 0.1], sends: [0.16, 0.76], before: [100.0, 115.0], after: [75.0, 140.0], reference: 215.0 },
    New { speed: 1866.0, mask: [136.0, 0.2, 0.1], sends: [0.16, 0.76], before: [100.0, 100.0], after: [75.0, 125.0], reference: 200.0 },
    New { speed: 2133.0, mask: [136.0, 0.2, 0.1], sends: [0.16, 0.76], before: [100.0, 80.0], after: [75.0, 105.0], reference: 180.0 },
    New { speed: 2400.0, mask: [130.0, 0.2, 0.1], sends: [0.17, 0.74], before: [100.0, 62.0], after: [75.0, 87.0], reference: 162.0 },
    New { speed: 2666.0, mask: [120.0, 0.22, 0.105], sends: [0.18, 0.74], before: [90.0, 55.0], after: [65.0, 80.0], reference: 145.0 },
    New { speed: 2933.0, mask: [115.0, 0.23, 0.115], sends: [0.19, 0.74], before: [90.0, 48.0], after: [65.0, 73.0], reference: 138.0 },
    New { speed: 3200.0, mask: [110.0, 0.23, 0.125], sends: [0.22, 0.74], before: [90.0, 40.0], after: [65.0, 65.0], reference: 130.0 },
];

fn at(millivolts: f64, ps: f64) -> Level {
    Level { volts: millivolts * 1e-3, ps }
}

/// Below this supply it is the kind for 1.35 V.
const LOW: f64 = 1.45;

/// `speed` is in millions of bits per second, `volts` the supply of the lines. `None` where no public numbers are known
/// here.
pub fn numbers(kind: MemoryKind, speed: f64, volts: f64) -> Option<Numbers> {
    let bit = 1e6 / speed;
    // A little over the speed of a column is still that column, as 1066 stands for 1066.67.
    let fits = |column: f64| speed <= column * 1.005;
    match kind {
        MemoryKind::Ddr3 => {
            let (all, from): (&[Old], _) = match volts < LOW {
                true => (&DDR3L, "Micron, 4Gb DDR3L SDRAM, table 20"),
                false => (&DDR3, "Micron, 2Gb DDR3 SDRAM, tables 56 and 57"),
            };
            let o = all.iter().find(|o| fits(o.speed))?;
            let from = if o.speed > 2000.0 { "Alliance, AS4C256M16D3C" } else { from };
            let levels = |[volts, ps, whole]: [f64; 3]| vec![at(0.0, whole), at(volts, ps)];
            let takes = |before: &[[f64; 3]], after: [f64; 3]| Takes {
                before: before.iter().map(|b| levels(*b)).collect(),
                after: levels(after),
            };
            Some(Numbers {
                column: o.speed,
                data: takes(o.data, o.data_after),
                commands: takes(o.commands, o.commands_after),
                // It stays for 0.38 of a clock, which has two bits.
                sends: [o.skew, bit * (1.0 - 0.76)],
                reference: REFERENCE,
                strobe: Some(if o.speed > 1700.0 { 0.27 } else { 0.25 }),
                is_trained: false,
                from,
            })
        }
        MemoryKind::Ddr4 => {
            let n = DDR4.iter().find(|n| fits(n.speed))?;
            let [height, width, apart] = n.mask;
            // All pins of a byte are read with one strobe, so what they are apart inside is lost on both sides.
            let half = vec![at(height / 2.0, (width + apart) / 2.0 * bit)];
            let levels = |[volts, ps]: [f64; 2]| vec![at(0.0, n.reference), at(volts, ps)];
            Some(Numbers {
                column: n.speed,
                data: Takes { before: vec![half.clone()], after: half },
                commands: Takes { before: vec![levels(n.before)], after: levels(n.after) },
                sends: [n.sends[0] * bit, (1.0 - n.sends[1]) * bit],
                reference: SEARCHED,
                strobe: Some(0.27),
                is_trained: true,
                from: "Micron, 8Gb DDR4 SDRAM, Rev. N",
            })
        }
        MemoryKind::Lpddr4 => {
            // Slower ones ask for the same height and, in bits, for no more.
            let (column, data, command) = if fits(3733.0) { (3733.0, 140.0, 155.0) } else { (4266.0, 120.0, 145.0) };
            if !fits(column) {
                return None;
            }
            let half = vec![at(data / 2.0, 0.25 / 2.0 * bit + 30.0 / 2.0)];
            // Commands come once for each clock, which is two bits of data long.
            let whole = vec![at(command / 2.0, 0.3 / 2.0 * 2.0 * bit)];
            Some(Numbers {
                column,
                data: Takes { before: vec![half.clone()], after: half },
                commands: Takes { before: vec![whole.clone()], after: whole },
                sends: [0.18 * bit, (1.0 - 0.18 - 0.7) * bit],
                reference: SEARCHED,
                strobe: None,
                is_trained: true,
                from: "Intelligent Memory, IMAG32L4KBB",
            })
        }
        _ => None,
    }
}
