//! What the datasheets say about the chips of the ready supplies. Nothing here is a guess: a chip whose figures are
//! not surely known is not in this list. Each sheet is named with its date, and was read for this list.

use ecad_say::word;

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
    /// Switches up or down with one coil, as its input is below or above its output. Four switches are in the chip.
    Both,
}

/// What a pin of a chip is connected to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Net {
    In,
    Out,
    Ground,
    /// Between the switches and the coil.
    Switch,
    /// The other end of the coil, at the switches of the output, of one that switches up and down.
    Switch2,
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
    /// The end of its amplifier, whose parts make the control loop calm.
    Compare,
    /// Between the two parts there. It is at no pin.
    Middle,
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

/// What a sheet says of the control loop.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Loop {
    /// The parts of its amplifier are beside the chip: amperes for each volt and the most that it amplifies, the amperes in the coil for
    /// each volt at its end, and the current in the coil at which the chip usually stops. The ramp that it adds follows
    /// from the last: see `control.rs`.
    Open { siemens: f64, most: f64, gain: f64, stops: f64 },
    /// It is in the chip. Its sheet says only at which frequency it crosses: this divided by the output in volts and farads.
    Crossing(f64),
    /// It is in the chip, and its sheet says nothing.
    Silent,
}

/// What a plot of the maker shows when the load jumps, as nearly the same circuit.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Jumps {
    pub amps: f64,
    /// By which the output falls, and the output itself.
    pub volts: f64,
    pub output: f64,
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
    /// Ohms of a third switch that stays on all the time. Zero if there is none.
    pub through: f64,
    pub control: Loop,
    pub jumps: Option<Jumps>,
    /// Why the ripple of the maker's plot is more than a third off from what is worked out here. Empty if it is not.
    pub plot: &'static str,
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
    /// The resistor that sets how often it switches, in ohms, and the milliseconds in which it starts with 10 nF. Zero if there is none.
    pub rate: f64,
    pub slow: f64,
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

const fn jumps(amps: f64, volts: f64, output: f64) -> Option<Jumps> {
    Some(Jumps { amps, volts, output })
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
        rate: 0.0,
        slow: 0.0,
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
            through: 0.0,
            control: Loop::Silent,
            jumps: None,
            plot: "",
        }),
        dropout: &[],
        at_input: (1, 10e-6),
        rows,
        enable: 0.0,
        rate: 0.0,
        slow: 0.0,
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
        rate: 0.0,
        slow: 0.0,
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
            through: 0.0,
            control: Loop::Silent,
            jumps: jumps(2.9, 0.1, 1.8),
            plot: "",
        }),
        dropout: &[],
        at_input: (1, 10e-6),
        rows: &[row(5.0, 1.0, (1, 22.0), 100.0, 10.0)],
        enable: 0.0,
        rate: 0.0,
        slow: 0.0,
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
            through: 0.0,
            control: Loop::Silent,
            jumps: jumps(3.0, 0.07, 3.3),
            plot: "",
        }),
        dropout: &[],
        at_input: (2, 10e-6),
        rows: &[row(1.0, 0.68, (2, 22.0), 10.0, 15.0), row(1.5, 1.0, (2, 22.0), 10.0, 15.0), row(3.3, 1.5, (2, 22.0), 10.0, 15.0), row(7.0, 2.2, (2, 22.0), 10.0, 15.0)],
        enable: 0.0,
        rate: 0.0,
        slow: 0.0,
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
            through: 0.0,
            control: Loop::Silent,
            jumps: jumps(0.55, 0.27, 5.0),
            plot: "",
        }),
        dropout: &[],
        at_input: (1, 10e-6),
        rows: &[row(3.3, 10.0, (1, 10.0), 10.0, 330.0), row(5.0, 22.0, (1, 22.0), 10.0, 330.0), row(12.0, 47.0, (1, 47.0), 10.0, 330.0)],
        enable: 10e3,
        rate: 0.0,
        slow: 0.0,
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
            through: 0.0,
            control: Loop::Crossing(8.32),
            jumps: jumps(2.7, 0.285, 5.0),
            plot: "",
        }),
        dropout: &[],
        at_input: (2, 10e-6),
        rows: &[row(3.3, 6.8, (3, 47.0), 14.3, 75.0), row(5.0, 10.0, (2, 47.0), 14.3, 56.0), row(12.0, 15.0, (2, 47.0), 14.3, 0.0)],
        enable: 402e3,
        rate: 0.0,
        slow: 0.0,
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
            through: 0.0,
            control: Loop::Silent,
            jumps: jumps(1.8, 0.2, 5.0),
            plot: word!("the maker's plot shows 11.6 mV where this gives 4.7: its wave has a step at each turn of the switch, as 5 nH of tracks between its \
                   capacitors and its probe make. With a short way to the ground that part goes."),
        }),
        dropout: &[],
        at_input: (2, 4.7e-6),
        rows: &[row(3.3, 8.2, (2, 47.0), 10.2, 0.0), row(5.0, 10.0, (2, 47.0), 10.2, 0.0), row(12.0, 22.0, (2, 47.0), 10.2, 0.0)],
        enable: 0.0,
        rate: 48.7e3,
        slow: 2.5,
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
            through: 0.0,
            control: Loop::Silent,
            jumps: jumps(0.06, 0.08, 3.3),
            plot: "",
        }),
        dropout: &[],
        at_input: (1, 10e-6),
        rows: &[row(5.5, 4.7, (1, 10.0), 100.0, 0.0)],
        enable: 0.0,
        rate: 0.0,
        slow: 0.0,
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
            through: 0.0,
            control: Loop::Silent,
            jumps: jumps(0.6, 0.3, 5.0),
            plot: "",
        }),
        dropout: &[],
        at_input: (1, 10e-6),
        rows: &[row(5.1, 2.2, (1, 22.0), 110.0, 0.0)],
        enable: 0.0,
        rate: 0.0,
        slow: 0.0,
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
    Chip {
        name: "SGM61060",
        symbol: "SGMicro_DC-DC_Converters:SGM61060",
        footprint: "Sheet_Packages:TQFN-16-1EP_3x3mm_P0.5mm_EP1.65x1.65mm",
        size: (4.2, 4.2),
        source: "SG Micro SGM61060 datasheet, January 2024, pages 2 to 10 and 19 to 24",
        way: Way::Down,
        input: (2.9, 6.0),
        output: (0.6, 5.0),
        amps: 6.0,
        feedback: (0.585, 0.6, 0.615),
        fixed: None,
        idle: 930e-6,
        thermal: 42.0,
        switches: Some(Switches {
            hertz: 500e3,
            on_time: 85e-9,
            off_time: 70e-9,
            limit: Limit::Peak(7.0),
            upper: 0.0112,
            lower: 0.0112,
            turns: 20e-9,
            farads: 2750e-12,
            from_curves: true,
            boost: 100e-9,
            near: 0.0,
            through: 0.0,
            // What its amplifier gains at most is not said; it only moves what is far below the crossing.
            control: Loop::Open { siemens: 265e-6, most: 3000.0, gain: 19.0, stops: 12.0 },
            jumps: jumps(3.0, 0.058, 1.2),
            plot: word!("the maker's plot shows 3.9 mV at 3 V where this gives 2.5: a step of its scope is 0.6 mV there, and its line is 1 mV thick."),
        }),
        dropout: &[],
        at_input: (3, 22e-6),
        rows: &[row(1.3, 1.0, (5, 47.0), 20.0, 0.0), row(1.9, 1.5, (4, 47.0), 20.0, 0.0), row(5.0, 1.5, (3, 47.0), 20.0, 0.0)],
        enable: 0.0,
        rate: 82.5e3,
        slow: 3.3,
        pins: &[
            // It turns on by itself if this pin is left alone.
            pin(Net::Open, &["15"], -12, -6),
            pin(Net::Rate, &["8"], -12, -2),
            pin(Net::Slow, &["9"], -12, 0),
            pin(Net::Switch, &["10"], -12, 2),
            pin(Net::Switch, &["11"], -12, 4),
            pin(Net::Switch, &["12"], -12, 6),
            pin(Net::Feedback, &["6"], 12, -4),
            pin(Net::Compare, &["7"], 12, -2),
            pin(Net::Open, &["14"], 12, 0),
            pin(Net::Boost, &["13"], 12, 4),
            pin(Net::In, &["1", "2", "16"], 0, -10),
            pin(Net::Ground, &["3", "4", "17"], -2, 10),
            pin(Net::Ground, &["5"], 0, 10),
        ],
        price: 2,
    },
    Chip {
        name: "SGM61162",
        symbol: "SGMicro_DC-DC_Converters:SGM61162",
        footprint: "Sheet_Packages:SOT-23-6_1.6x2.9mm_P0.95mm_3",
        size: (4.1, 3.4),
        source: "SG Micro SGM61162 datasheet, January 2026, pages 2 to 7 and 14 to 16",
        way: Way::Down,
        input: (4.5, 18.0),
        output: (0.604, 11.0),
        amps: 6.0,
        feedback: (0.589, 0.604, 0.619),
        fixed: None,
        idle: 170e-6,
        thermal: 99.9,
        switches: Some(Switches {
            hertz: 420e3,
            on_time: 65e-9,
            off_time: 120e-9,
            limit: Limit::Valley(5.8),
            upper: 0.032,
            lower: 0.020,
            turns: 5e-9,
            farads: 1320e-12,
            from_curves: true,
            boost: 100e-9,
            near: 0.0,
            through: 0.0,
            control: Loop::Silent,
            jumps: jumps(3.0, 0.11, 3.3),
            plot: "",
        }),
        dropout: &[],
        at_input: (2, 22e-6),
        rows: &[
            row(1.0, 1.2, (2, 22.0), 22.1, 56.0),
            row(1.9, 2.2, (2, 22.0), 22.1, 56.0),
            row(3.4, 3.3, (2, 22.0), 22.1, 56.0),
            row(5.1, 4.7, (2, 22.0), 20.0, 56.0),
            row(11.0, 6.8, (2, 22.0), 20.0, 56.0),
        ],
        enable: 0.0,
        rate: 0.0,
        slow: 0.0,
        pins: &[
            pin(Net::Enable, &["2"], -8, -2),
            pin(Net::Boost, &["6"], -8, 0),
            pin(Net::Feedback, &["1"], 8, -2),
            pin(Net::Switch, &["5"], 8, 0),
            pin(Net::In, &["4"], 0, -8),
            pin(Net::Ground, &["3"], 0, 6),
        ],
        price: 2,
    },
    Chip {
        name: "SGM62112-ADJ",
        symbol: "SGMicro_DC-DC_Converters:SGM62112",
        footprint: "Sheet_Packages:TDFN-10-1EP_3x3mm_P0.5mm_EP1.65x2.45mm",
        size: (4.2, 3.6),
        source: "SG Micro SGM62112 datasheet, March 2025, pages 1 to 7 and 11",
        way: Way::Both,
        input: (1.9, 5.5),
        output: (1.2, 5.5),
        amps: 1.2,
        feedback: (0.49, 0.5, 0.51),
        fixed: None,
        idle: 39e-6,
        thermal: 62.0,
        switches: Some(Switches {
            hertz: 1.4e6,
            on_time: 0.0,
            off_time: 0.0,
            // It says only that it usually stops at 2.4 A. The sheet promises 0.8 A from 2.5 V and 1.2 A from 3.8 V, and this is what
            // the coil carries then.
            limit: Limit::Peak(1.45),
            upper: 0.090,
            lower: 0.058,
            turns: 15e-9,
            farads: 0.0,
            from_curves: true,
            boost: 0.0,
            near: 0.0,
            through: 0.090,
            control: Loop::Silent,
            jumps: jumps(0.4, 0.1, 3.3),
            plot: word!("the maker's plot shows 25 mV from 2.4 V and 4.5 mV from 4.2 V, up to twice what this gives: its capacitors are of size 0603, \
                   which have half as much left at 3.3 V as the larger ones here."),
        }),
        dropout: &[],
        at_input: (1, 10e-6),
        rows: &[
            row(1.9, 2.2, (2, 10.0), 383.0, 2.2),
            row(2.6, 2.2, (2, 10.0), 249.0, 2.2),
            row(3.4, 2.2, (2, 10.0), 178.0, 2.2),
            row(5.5, 2.2, (2, 10.0), 110.0, 2.2),
        ],
        enable: 0.0,
        rate: 0.0,
        slow: 0.0,
        pins: &[
            pin(Net::Enable, &["6"], -14, -4),
            // To the ground: it leaves out pulses at a small load, which saves the battery.
            pin(Net::Ground, &["7"], -14, 0),
            pin(Net::In, &["8"], -14, 2),
            pin(Net::Out, &["1"], 14, -4),
            pin(Net::Feedback, &["10"], 14, -2),
            pin(Net::Switch, &["4"], 14, 2),
            pin(Net::Switch2, &["2"], 14, 4),
            pin(Net::In, &["5"], 2, -8),
            pin(Net::Ground, &["3"], 0, 8),
            pin(Net::Ground, &["9", "11"], 2, 8),
        ],
        price: 2,
    },
];
