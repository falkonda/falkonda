//! What the datasheets say about the chips of the ready supplies. Nothing here is a guess: a chip whose figures are
//! not surely known is not in this list. Each sheet is named with its date, and was read for this list.

/// How a chip makes its voltage.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// Turns what is too much into heat.
    Linear,
    /// Switches down with a coil. Both switches are in the chip.
    Down,
    /// Switches down with a coil and a diode beside the chip.
    DownWithDiode,
    /// Switches up with a coil. Both switches are in the chip.
    Up,
}

/// What a pin of a chip is connected to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Net {
    In,
    Out,
    Ground,
    /// Between the switches and the coil.
    Switch,
    /// Lifts the drive of the upper switch above the input.
    Boost,
    Feedback,
    Enable,
    /// The supply that the chip makes for itself.
    Own,
    /// A resistor sets how often it switches.
    Rate,
    /// A capacitor sets how slowly it starts.
    Slow,
    /// Stays open.
    Open,
}

/// A pin of the symbol in the built-in library: its net, its numbers, and where its end is, in steps of 1.27 mm from the middle,
/// down and to the right.
pub struct Pin {
    pub net: Net,
    pub numbers: &'static [&'static str],
    pub at: (i32, i32),
}

/// A line of the table of recommended parts.
pub struct Row {
    /// Up to this output.
    pub volts: f64,
    pub henries: f64,
    /// How many output capacitors, and what each has.
    pub out: (usize, f64),
    /// The lower resistor of the divider. Zero if there is none.
    pub lower: f64,
    /// Beside the upper resistor. Zero if there is none.
    pub forward: f64,
}

/// Where a chip begins to limit the current in the coil, at least.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Limit {
    /// The highest that it lets the coil reach.
    Peak(f64),
    /// What the coil has to fall to before it is filled again.
    Valley(f64),
}

/// What a chip with switches says of them.
pub struct Switches {
    pub hertz: f64,
    /// The shortest time that the upper switch can be on, and off.
    pub on_time: f64,
    pub off_time: f64,
    pub limit: Limit,
    /// Ohms of the upper and the lower switch, usually, at 25 °C.
    pub upper: f64,
    pub lower: f64,
    /// Seconds that turning costs at full voltage and current, and the capacitance that each turn charges to the higher
    /// voltage. No sheet says them. They are found from two points of the maker's curves of efficiency, and tried at
    /// others: see the test in `power.rs`.
    pub turns: f64,
    pub farads: f64,
    /// Whether these two come from the curves of this chip.
    pub from_curves: bool,
    /// From the switched pin to the boost pin. Zero if there is none.
    pub boost: f64,
    /// For one that steps up: what part of its output its input may reach at most.
    pub near: f64,
}

pub struct Chip {
    pub name: &'static str,
    pub symbol: &'static str,
    pub footprint: &'static str,
    /// Length and width of its courtyard, in millimetres.
    pub size: (f64, f64),
    pub source: &'static str,
    pub way: Way,
    pub input: (f64, f64),
    pub output: (f64, f64),
    pub amps: f64,
    /// Lowest, usual and highest voltage of the feedback pin, or of the output if that is fixed.
    pub feedback: (f64, f64, f64),
    pub fixed: Option<f64>,
    /// What it takes for itself, in amperes.
    pub idle: f64,
    /// Kelvin per watt from the chip to the air, on the board of the datasheet.
    pub thermal: f64,
    pub switches: Option<Switches>,
    /// Currents, and the most that a linear one loses between input and output at each.
    pub dropout: &'static [(f64, f64)],
    /// How many input capacitors, and what each has.
    pub at_input: (usize, f64),
    pub rows: &'static [Row],
    /// Between the input and the enable pin. Zero if that goes straight to it.
    pub enable: f64,
    pub pins: &'static [Pin],
    /// 1 to 3, by what it is: small and simple, or for much voltage or current. Nobody's price.
    pub price: u8,
}

const fn row(volts: f64, micro: f64, out: (usize, f64), kilo: f64, pico: f64) -> Row {
    Row { volts, henries: micro * 1e-6, out: (out.0, out.1 * 1e-6), lower: kilo * 1e3, forward: pico * 1e-12 }
}

const fn pin(net: Net, numbers: &'static [&'static str], x: i32, y: i32) -> Pin {
    Pin { net, numbers, at: (x, y) }
}

const AP2112_ROWS: &[Row] = &[row(6.0, 0.0, (1, 1.0), 0.0, 0.0)];
const AP2112_PINS: &[Pin] = &[
    pin(Net::In, &["1"], -6, -2),
    pin(Net::Enable, &["3"], -6, 0),
    pin(Net::Ground, &["2"], 0, 6),
    pin(Net::Out, &["5"], 6, -2),
];

const fn ap2112(name: &'static str, symbol: &'static str, volts: f64, dropout: &'static [(f64, f64)]) -> Chip {
    Chip {
        name,
        symbol,
        footprint: "Package_TO_SOT_SMD:SOT-23-5",
        size: (4.1, 3.4),
        source: "Diodes AP2112 datasheet, DS39724 Rev. 2",
        way: Way::Linear,
        input: (2.5, 6.0),
        output: (volts, volts),
        amps: 0.6,
        feedback: (0.985 * volts, volts, 1.015 * volts),
        fixed: Some(volts),
        idle: 55e-6,
        thermal: 184.0,
        switches: None,
        dropout,
        at_input: (1, 1e-6),
        rows: AP2112_ROWS,
        enable: 0.0,
        pins: AP2112_PINS,
        price: 1,
    }
}

const LOW: &[(f64, f64)] = &[(0.01, 0.008), (0.3, 0.2), (0.6, 0.4)];

const AP6320_PINS: &[Pin] = &[
    pin(Net::In, &["3"], -8, -2),
    pin(Net::Enable, &["2"], -8, 2),
    pin(Net::Ground, &["4"], 0, 6),
    pin(Net::Switch, &["5"], 8, -2),
    pin(Net::Boost, &["6"], 8, 0),
    pin(Net::Feedback, &["1"], 8, 2),
];

const fn ap6320(name: &'static str, symbol: &'static str, volts: Option<f64>, hertz: f64, feedback: (f64, f64, f64), rows: &'static [Row]) -> Chip {
    Chip {
        name,
        symbol,
        footprint: "Package_TO_SOT_SMD:TSOT-23-6",
        size: (4.1, 3.4),
        source: "Diodes AP63200/1/3/5 datasheet, DS41326 Rev. 2",
        way: Way::Down,
        input: (3.8, 32.0),
        output: match volts {
            Some(v) => (v, v),
            None => (1.2, 12.0),
        },
        amps: 2.0,
        feedback,
        fixed: volts,
        idle: 22e-6,
        thermal: 89.0,
        switches: Some(Switches {
            hertz,
            on_time: 80e-9,
            off_time: 80e-9,
            limit: Limit::Peak(2.5),
            upper: 0.125,
            lower: 0.068,
            // As the others in this list have on average.
            turns: 8e-9,
            farads: 420e-12,
            from_curves: false,
            boost: 100e-9,
            near: 0.0,
        }),
        dropout: &[],
        at_input: (1, 10e-6),
        rows,
        enable: 0.0,
        pins: AP6320_PINS,
        price: 2,
    }
}

const SOT_563: &str = "Sheet_Packages:SOT-563-6_1.2x1.6mm_P0.5mm";
const SOT_23_6: &str = "Sheet_Packages:SOT-23-6_1.6x2.92mm_P0.95mm";
const SOIC_8: &str = "Sheet_Packages:SOIC-8-1EP_3.9x4.9mm_P1.27mm_EP2.33x3.22mm";

pub const CHIPS: &[Chip] = &[
    ap2112("AP2112K-1.2", "Regulator_Linear:AP2112K-1.2", 1.2, &[(0.6, 1.3)]),
    ap2112("AP2112K-1.8", "Regulator_Linear:AP2112K-1.8", 1.8, &[(0.6, 0.7)]),
    ap2112("AP2112K-2.5", "Regulator_Linear:AP2112K-2.5", 2.5, LOW),
    ap2112("AP2112K-2.6", "Regulator_Linear:AP2112K-2.6", 2.6, LOW),
    ap2112("AP2112K-3.3", "Regulator_Linear:AP2112K-3.3", 3.3, LOW),
    Chip {
        name: "SGM2212",
        symbol: "SGMicro_Linear_Regulators:SGM2212",
        footprint: "Sheet_Packages:TDFN-8-1EP_3x3mm_P0.65mm_EP1.5x2.3mm_2",
        size: (4.0, 3.6),
        source: "SG Micro SGM2212 datasheet, July 2023, pages 3 to 6",
        way: Way::Linear,
        input: (2.7, 20.0),
        output: (1.25, 15.0),
        amps: 0.8,
        feedback: (1.232, 1.25, 1.268),
        fixed: None,
        idle: 80e-6,
        thermal: 82.0,
        switches: None,
        dropout: &[(0.1, 0.055), (0.5, 0.275), (0.8, 0.45)],
        at_input: (1, 2.2e-6),
        rows: &[row(15.0, 0.0, (1, 2.2), 10.0, 0.0)],
        enable: 0.0,
        pins: &[
            pin(Net::Feedback, &["8"], -10, -2),
            pin(Net::In, &["2", "3", "4"], 0, -8),
            pin(Net::Ground, &["1"], 0, 6),
            pin(Net::Out, &["5"], 10, -4),
            pin(Net::Out, &["6"], 10, -2),
            pin(Net::Out, &["7"], 10, 0),
            pin(Net::Out, &["9"], 10, 2),
        ],
        price: 1,
    },
    ap6320("AP63203WU", "Regulator_Switching:AP63203WU", Some(3.3), 1.1e6, (3.27, 3.3, 3.33), &[row(3.3, 3.9, (2, 22.0), 0.0, 0.0)]),
    ap6320("AP63205WU", "Regulator_Switching:AP63205WU", Some(5.0), 1.1e6, (4.95, 5.0, 5.05), &[row(5.0, 4.7, (2, 22.0), 0.0, 0.0)]),
    ap6320(
        "AP63200WU",
        "Regulator_Switching:AP63200WU",
        None,
        500e3,
        (0.792, 0.8, 0.808),
        &[
            row(1.5, 2.2, (2, 22.0), 62.0, 100.0),
            row(2.5, 3.3, (2, 22.0), 62.0, 100.0),
            row(3.3, 6.8, (2, 22.0), 62.0, 100.0),
            row(5.0, 10.0, (2, 22.0), 30.0, 100.0),
            row(12.0, 10.0, (2, 22.0), 18.0, 56.0),
        ],
    ),
    Chip {
        name: "SGM61032A",
        symbol: "SGMicro_DC-DC_Converters:SGM61032A",
        footprint: SOT_563,
        size: (2.6, 2.2),
        source: "SG Micro SGM61032 datasheet, October 2022, pages 3 to 6 and 11",
        way: Way::Down,
        input: (2.5, 5.5),
        output: (0.6, 5.0),
        amps: 3.0,
        feedback: (0.594, 0.6, 0.606),
        fixed: None,
        idle: 45e-6,
        thermal: 169.0,
        switches: Some(Switches {
            hertz: 1.5e6,
            // The sheet does not say it. This is the shortest that its curves show.
            on_time: 60e-9,
            // It can stay on.
            off_time: 0.0,
            limit: Limit::Peak(3.8),
            upper: 0.058,
            lower: 0.027,
            turns: 4e-9,
            farads: 790e-12,
            from_curves: true,
            boost: 0.0,
            near: 0.0,
        }),
        dropout: &[],
        at_input: (1, 10e-6),
        rows: &[row(5.0, 1.0, (1, 22.0), 100.0, 10.0)],
        enable: 0.0,
        pins: &[
            pin(Net::Enable, &["4"], -8, -2),
            pin(Net::Switch, &["2"], -8, 0),
            pin(Net::Feedback, &["5"], 8, -2),
            pin(Net::In, &["3"], 0, -8),
            pin(Net::Ground, &["1"], 0, 6),
            pin(Net::Open, &["6"], 6, -4),
        ],
        price: 1,
    },
    Chip {
        name: "SGM61137A",
        symbol: "SGMicro_DC-DC_Converters:SGM61137",
        footprint: SOT_563,
        size: (2.6, 2.2),
        source: "SG Micro SGM61137 datasheet, March 2026, pages 3 to 9 and 16 to 19",
        way: Way::Down,
        input: (4.5, 17.0),
        output: (0.6, 7.0),
        amps: 3.0,
        feedback: (0.588, 0.6015, 0.616),
        fixed: None,
        idle: 340e-6,
        thermal: 122.2,
        switches: Some(Switches {
            hertz: 1.2e6,
            // The sheet does not say it. This is the shortest that its curves show, 1 V from 17 V.
            on_time: 60e-9,
            off_time: 150e-9,
            limit: Limit::Valley(2.6),
            upper: 0.056,
            lower: 0.035,
            turns: 6e-9,
            farads: 350e-12,
            from_curves: true,
            boost: 100e-9,
            near: 0.0,
        }),
        dropout: &[],
        at_input: (2, 10e-6),
        rows: &[row(1.0, 0.68, (2, 22.0), 10.0, 15.0), row(1.5, 1.0, (2, 22.0), 10.0, 15.0), row(3.3, 1.5, (2, 22.0), 10.0, 15.0), row(7.0, 2.2, (2, 22.0), 10.0, 15.0)],
        enable: 0.0,
        pins: &[
            pin(Net::Enable, &["5"], -8, -2),
            pin(Net::Boost, &["4"], -8, 0),
            pin(Net::Feedback, &["6"], 8, -2),
            pin(Net::Switch, &["2"], 8, 0),
            pin(Net::In, &["1"], 0, -8),
            pin(Net::Ground, &["3"], 0, 6),
        ],
        price: 1,
    },
    Chip {
        name: "SGM61410",
        symbol: "SGMicro_DC-DC_Converters:SGM61410",
        footprint: SOT_23_6,
        size: (4.1, 3.4),
        source: "SG Micro SGM61410 datasheet, August 2024, pages 1 to 7 and 12",
        way: Way::Down,
        input: (5.0, 42.0),
        output: (0.8, 12.0),
        amps: 0.6,
        feedback: (0.777, 0.8, 0.823),
        fixed: None,
        idle: 14e-6,
        thermal: 168.0,
        switches: Some(Switches {
            hertz: 1.2e6,
            on_time: 100e-9,
            off_time: 100e-9,
            limit: Limit::Peak(0.9),
            upper: 0.7,
            lower: 0.3,
            turns: 4e-9,
            farads: 120e-12,
            from_curves: true,
            boost: 470e-9,
            near: 0.0,
        }),
        dropout: &[],
        at_input: (1, 10e-6),
        rows: &[row(3.3, 10.0, (1, 10.0), 10.0, 330.0), row(5.0, 22.0, (1, 22.0), 10.0, 330.0), row(12.0, 47.0, (1, 47.0), 10.0, 330.0)],
        enable: 10e3,
        pins: &[
            pin(Net::Enable, &["4"], -8, -2),
            pin(Net::Boost, &["1"], -8, 0),
            pin(Net::Feedback, &["3"], 8, -2),
            pin(Net::Switch, &["6"], 8, 0),
            pin(Net::In, &["5"], 0, -8),
            pin(Net::Ground, &["2"], 0, 6),
        ],
        price: 1,
    },
    Chip {
        name: "SGM61430",
        symbol: "SGMicro_DC-DC_Converters:SGM61430",
        footprint: SOIC_8,
        size: (7.4, 5.4),
        source: "SG Micro SGM61430 datasheet, May 2025, pages 3 to 7 and 16",
        way: Way::Down,
        input: (4.5, 36.0),
        output: (0.804, 12.0),
        amps: 3.0,
        feedback: (0.780, 0.804, 0.826),
        fixed: None,
        idle: 64e-6,
        thermal: 41.0,
        switches: Some(Switches {
            hertz: 390e3,
            on_time: 110e-9,
            off_time: 80e-9,
            limit: Limit::Peak(4.2),
            upper: 0.115,
            lower: 0.090,
            turns: 16e-9,
            farads: 540e-12,
            from_curves: true,
            boost: 470e-9,
            near: 0.0,
        }),
        dropout: &[],
        at_input: (2, 10e-6),
        rows: &[row(3.3, 6.8, (3, 47.0), 14.3, 75.0), row(5.0, 10.0, (2, 47.0), 14.3, 56.0), row(12.0, 15.0, (2, 47.0), 14.3, 0.0)],
        enable: 402e3,
        pins: &[
            pin(Net::Switch, &["1"], -14, -2),
            pin(Net::Feedback, &["4"], -14, 0),
            pin(Net::Enable, &["5"], -14, 2),
            pin(Net::Boost, &["2"], 14, 0),
            pin(Net::Own, &["3"], 0, -8),
            pin(Net::In, &["7"], 2, -8),
            pin(Net::Ground, &["6"], 0, 8),
            pin(Net::Ground, &["8"], 2, 8),
            pin(Net::Ground, &["9"], 4, 8),
        ],
        price: 2,
    },
    Chip {
        name: "SGM61630A",
        symbol: "SGMicro_DC-DC_Converters:SGM61630A",
        footprint: SOIC_8,
        size: (7.4, 5.4),
        source: "SG Micro SGM61630 datasheet, August 2026, pages 3 to 9 and 13 to 20",
        way: Way::DownWithDiode,
        input: (4.3, 60.0),
        output: (0.75, 12.0),
        amps: 3.0,
        feedback: (0.741, 0.750, 0.765),
        fixed: None,
        idle: 50e-6,
        thermal: 37.5,
        switches: Some(Switches {
            hertz: 500e3,
            on_time: 100e-9,
            off_time: 40e-9,
            limit: Limit::Peak(3.5),
            upper: 0.140,
            lower: 0.0,
            turns: 13e-9,
            farads: 410e-12,
            from_curves: true,
            boost: 100e-9,
            near: 0.0,
        }),
        dropout: &[],
        at_input: (2, 4.7e-6),
        rows: &[row(3.3, 8.2, (2, 47.0), 10.2, 0.0), row(5.0, 10.0, (2, 47.0), 10.2, 0.0), row(12.0, 22.0, (2, 47.0), 10.2, 0.0)],
        enable: 0.0,
        pins: &[
            pin(Net::Enable, &["3"], -12, -4),
            pin(Net::Rate, &["4"], -12, -2),
            pin(Net::Slow, &["6"], -12, 0),
            pin(Net::Feedback, &["5"], 12, -4),
            pin(Net::Boost, &["1"], 12, -2),
            pin(Net::Switch, &["8"], 12, 0),
            pin(Net::In, &["2"], 2, -8),
            pin(Net::Ground, &["7", "9"], 2, 6),
        ],
        price: 3,
    },
    Chip {
        name: "SGM6603-ADJ",
        symbol: "SGMicro_DC-DC_Converters:SGM6603",
        footprint: SOT_23_6,
        size: (4.1, 3.4),
        source: "SG Micro SGM6603 datasheet, May 2022, pages 3 to 11",
        way: Way::Up,
        input: (0.9, 5.0),
        output: (2.5, 5.5),
        amps: 0.75,
        feedback: (0.485, 0.5, 0.519),
        fixed: None,
        idle: 30e-6,
        thermal: 150.0,
        switches: Some(Switches {
            hertz: 1.2e6,
            on_time: 0.0,
            off_time: 0.0,
            limit: Limit::Peak(0.75),
            upper: 0.6,
            lower: 0.48,
            turns: 9e-9,
            farads: 320e-12,
            from_curves: true,
            boost: 0.0,
            near: 0.94,
        }),
        dropout: &[],
        at_input: (1, 10e-6),
        rows: &[row(5.5, 4.7, (1, 10.0), 100.0, 0.0)],
        enable: 0.0,
        pins: &[
            pin(Net::Enable, &["3"], -10, -4),
            pin(Net::Switch, &["1"], -10, 0),
            pin(Net::Feedback, &["4"], -10, 2),
            pin(Net::Out, &["5"], 10, -2),
            pin(Net::In, &["6"], 0, -8),
            pin(Net::Ground, &["2"], 0, 6),
        ],
        price: 1,
    },
    Chip {
        name: "SGM66051-ADJ",
        symbol: "SGMicro_DC-DC_Converters:SGM66051",
        footprint: "Sheet_Packages:SOT-23-6_1.625x2.935mm_P0.95mm",
        size: (4.1, 3.4),
        source: "SG Micro SGM66051 datasheet, July 2023, pages 2 to 9",
        way: Way::Up,
        input: (2.2, 5.1),
        output: (3.0, 5.1),
        amps: 2.0,
        feedback: (0.478, 0.495, 0.510),
        fixed: None,
        idle: 20e-6,
        thermal: 50.0,
        switches: Some(Switches {
            hertz: 1.1e6,
            on_time: 0.0,
            off_time: 0.0,
            limit: Limit::Peak(2.15),
            upper: 0.110,
            lower: 0.100,
            turns: 13e-9,
            farads: 90e-12,
            from_curves: true,
            boost: 0.0,
            near: 0.9,
        }),
        dropout: &[],
        at_input: (1, 10e-6),
        rows: &[row(5.1, 2.2, (1, 22.0), 110.0, 0.0)],
        enable: 0.0,
        pins: &[
            pin(Net::Enable, &["3"], -8, -2),
            pin(Net::Switch, &["1"], -8, 0),
            pin(Net::Feedback, &["4"], 8, -2),
            pin(Net::Out, &["5"], 8, 0),
            pin(Net::In, &["6"], 0, -8),
            pin(Net::Ground, &["2"], 0, 6),
        ],
        price: 2,
    },
];
