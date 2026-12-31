//! What a supply loses, and how much its output and its input move: the formulas that all datasheets have, with what is
//! measured of real switches where sheets are silent.

use super::chips::{Chip, Switches, Way};

/// Volts that a Schottky diode takes at the current of these supplies.
pub const DIODE: f64 = 0.45;
/// How much more a switch resists for each degree that it is warmer.
const WARMER: f64 = 0.004;
/// Ohms and henries of a ceramic capacitor with its way to the ground, for one of them.
pub const ESR: f64 = 0.004;
pub const ESL: f64 = 0.5e-9;
/// What a ceramic capacitor has for a few millivolts, of what it has at the volt with which makers measure it. From two sheets that say
/// what is left of theirs: 126.8 of 188 µF at 1.8 V (SGM61184), and 148 of 235 µF at 1.2 V (SGM61060).
pub const FEW_MILLIVOLTS: f64 = 0.68;
/// Seconds in which a current jumps from one switch to the next, as the plots of the makers show it.
pub const EDGE: f64 = 70e-9;

/// What a supply does at one input and its full current.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Point {
    /// What of the power it takes comes out, 0 to 1.
    pub efficiency: f64,
    /// Watts that the chip turns into heat, and those of coil and diode.
    pub chip: f64,
    pub beside: f64,
    /// Amperes in the coil: on average, and from its lowest to its highest.
    pub coil: f64,
    pub swing: f64,
    /// The part of the time in which the main switch is on.
    pub on: f64,
    /// How many of its turns it needs. Below 1 the current in the coil falls to zero in between.
    pub busy: f64,
    /// Whether it steps up here.
    pub up: bool,
}

impl Point {
    pub fn peak(&self) -> f64 {
        self.coil + self.swing / 2.0
    }
}

/// Whether one of this kind steps up from this input.
pub fn steps_up(way: Way, input: f64, output: f64) -> bool {
    way == Way::Up || way == Way::Both && input < output
}

/// `ohms`: what the coil resists. `ambient` in °C.
pub fn point(chip: &Chip, input: f64, output: f64, current: f64, (henries, ohms): (f64, f64), ambient: f64) -> Point {
    let gives = output * current;
    let is_up = steps_up(chip.way, input, output);
    let done = |chip: f64, beside: f64, coil, swing, on, busy| Point {
        up: is_up,
        efficiency: gives / (gives + chip + beside),
        chip,
        beside,
        coil,
        swing,
        on,
        busy,
    };
    let Some(s) = &chip.switches else {
        return done((input - output) * current + input * chip.idle, 0.0, 0.0, 0.0, 1.0, 1.0);
    };
    let has_diode = chip.way == Way::DownWithDiode;
    // Without losses first: they make the switch stay on a little longer.
    let ideal = if is_up { 1.0 - input / output } else { (output / input).min(1.0) };
    let (mut heat, mut out) = (0.0, Point::default());
    for _ in 0..30 {
        let more = if out.efficiency > 0.0 { 1.0 / out.efficiency } else { 1.0 };
        let on = match is_up {
            true => 1.0 - (1.0 - ideal) / more,
            false => (ideal * more).min(1.0),
        };
        let coil = if is_up { current / (1.0 - on) } else { current };
        let across = if is_up { input } else { input - output };
        let swing = across * on / (henries * s.hertz);
        let busy = (2.0 * coil / swing).min(1.0);
        let square = if busy < 1.0 { 2.0 / 3.0 * coil * swing } else { coil * coil + swing * swing / 12.0 };
        let warm = 1.0 + WARMER * (ambient + heat * chip.thermal - 25.0).clamp(-65.0, 150.0);
        let (main, other) = if is_up { (s.lower, s.upper) } else { (s.upper, s.lower) };
        let resists = square * warm * (on * main + (1.0 - on) * other + s.through);
        heat = resists + busy * turning(s, input.max(output), coil.max(swing / 2.0)) + input * chip.idle;
        let diode = if has_diode { (1.0 - on) * coil * DIODE } else { 0.0 };
        out = done(heat, square * ohms + diode, coil, swing, on, busy);
    }
    out
}

fn turning(s: &Switches, volts: f64, amps: f64) -> f64 {
    volts * s.hertz * (amps * s.turns + s.farads * volts)
}

/// Ceramic capacitors by their size in inches, with the room inside in cubic millimetres, the largest value that is
/// sold everywhere for 6 V, and the length and width of the room they take on the board in millimetres.
pub const SIZES: [(&str, f64, f64, (f64, f64)); 5] = [
    ("C_0402_1005Metric", 0.25, 4.7e-6, (1.9, 1.0)),
    ("C_0603_1608Metric", 1.02, 1e-5, (3.0, 1.5)),
    ("C_0805_2012Metric", 3.1, 2.2e-5, (3.4, 2.0)),
    ("C_1206_3216Metric", 8.2, 4.7e-5, (4.6, 2.3)),
    ("C_1210_3225Metric", 20.0, 1e-4, (4.6, 3.0)),
];

/// What is left of a ceramic capacitor at a voltage, as `ecad-bench` has it: at 12 V one of 1 µF in a cubic millimetre
/// has half of it.
pub fn left(farads: f64, room: f64, volts: f64) -> f64 {
    let half = 12.0 * (room / (farads * 1e6)).sqrt();
    farads * (0.05 + 0.95 / (1.0 + (volts / half).powi(2)))
}

/// Volts from the lowest to the highest at the output with the spikes of its switches, as a scope for up to 20 MHz shows it. It has `count`
/// equal capacitors with `farads` left altogether for a wave as small as this.
pub fn ripple(chip: &Chip, p: &Point, current: f64, farads: f64, count: usize) -> f64 {
    let Some(s) = &chip.switches else { return 0.0 };
    if p.swing <= 0.0 {
        return 0.0;
    }
    let n = count.max(1) as f64;
    let (esr, esl) = (ESR / n, ESL / n);
    let period = 1.0 / s.hertz;
    const STEPS: usize = 500;
    let step = period / STEPS as f64;
    // The coil is filled, emptied, and at a small load it rests after that.
    let (fills, ends) = (p.on * p.busy, p.busy);
    let lowest = if p.busy < 1.0 { 0.0 } else { p.coil - p.swing / 2.0 };
    let (rise, fall) = (p.swing / (fills * period), p.swing / ((ends - fills).max(1e-3) * period));
    let (mut charge, mut low, mut high) = (0.0, f64::MAX, f64::MIN);
    for i in 0..STEPS {
        let part = (i as f64 + 0.5) / STEPS as f64;
        let (coil, slope) = match part {
            t if t < fills => (lowest + rise * t * period, rise),
            t if t < ends => (lowest + p.swing - fall * (t - fills) * period, -fall),
            _ => (0.0, 0.0),
        };
        // One that steps up lets go of the output while it fills its coil.
        let (into, slope) = if p.up && part < fills { (0.0, 0.0) } else { (coil, slope) };
        charge += (into - current) * step;
        let volts = charge / farads + (into - current) * esr + slope * esl;
        (low, high) = (low.min(volts), high.max(volts));
    }
    let spike = if p.up { p.peak() * esl / EDGE } else { 0.0 };
    high - low + spike
}

/// The same at the input, if nothing but these capacitors feeds the switches.
pub fn input_ripple(chip: &Chip, p: &Point, current: f64, farads: f64, count: usize) -> f64 {
    let Some(s) = &chip.switches else { return 0.0 };
    let esr = ESR / count.max(1) as f64;
    match p.up {
        true => p.swing / (8.0 * farads * s.hertz) + p.swing * esr,
        false => current * p.on * (1.0 - p.on) / (farads * s.hertz) + p.peak() * esr,
    }
}

/// A shielded coil that several makers have in this size.
pub struct Coil {
    pub footprint: &'static str,
    /// The room it takes on the board, in millimetres.
    pub size: (f64, f64),
    /// What it can hold before it saturates, in joules.
    energy: f64,
    /// Ohms at 1 µH. More turns of a thinner wire resist more.
    ohms: f64,
    /// Watts that warm it by 40 °C.
    watts: f64,
}

pub const COILS: [Coil; 6] = [
    Coil { footprint: "Inductor_SMD:L_Sunlord_SWPA3015S", size: (3.7, 3.7), energy: 3e-6, ohms: 0.040, watts: 0.25 },
    Coil { footprint: "Inductor_SMD:L_Sunlord_SWPA4030S", size: (4.7, 4.7), energy: 13e-6, ohms: 0.018, watts: 0.35 },
    Coil { footprint: "Inductor_SMD:L_Sunlord_SWPA5040S", size: (5.7, 5.7), energy: 30e-6, ohms: 0.013, watts: 0.45 },
    Coil { footprint: "Inductor_SMD:L_Sunlord_SWPA6045S", size: (6.7, 6.7), energy: 50e-6, ohms: 0.010, watts: 0.55 },
    Coil { footprint: "Inductor_SMD:L_Sunlord_SWPA8040S", size: (8.7, 8.7), energy: 85e-6, ohms: 0.008, watts: 0.7 },
    Coil { footprint: "Inductor_SMD:L_10.4x10.4_H4.8", size: (11.4, 11.4), energy: 200e-6, ohms: 0.006, watts: 1.0 },
];

impl Coil {
    /// What one of a middle size resists, as long as the size is not known.
    pub fn usual_ohms(henries: f64) -> f64 {
        COILS[2].ohms(henries)
    }

    /// The most that one of this size and value may resist.
    pub fn ohms(&self, henries: f64) -> f64 {
        self.ohms * (henries * 1e6).powf(0.7)
    }

    /// The smallest one that does not saturate at `peak` amperes, nor gets hot from `current` all the time.
    pub fn smallest(henries: f64, peak: f64, current: f64) -> Option<&'static Coil> {
        COILS.iter().find(|c| 0.5 * henries * peak * peak <= c.energy && c.ohms(henries) * current * current <= c.watts)
    }
}

#[cfg(test)]
mod tests {
    use super::super::chips::CHIPS;
    use super::*;

    /// Read off the curves in the datasheets, by eye on a large print, so to about half a percent: the chip, volts in and out,
    /// amperes, percent, the coil, and whether the two numbers for its turning were found with it.
    const CURVES: &[(&str, f64, f64, f64, f64, (f64, f64), bool)] = &[
        ("SGM61137A", 17.0, 3.3, 1.0, 91.2, (1.5, 12.0), true),
        ("SGM61137A", 17.0, 3.3, 3.0, 89.4, (1.5, 12.0), true),
        ("SGM61137A", 12.0, 3.3, 1.0, 92.9, (1.5, 12.0), false),
        ("SGM61137A", 12.0, 3.3, 3.0, 90.5, (1.5, 12.0), false),
        ("SGM61137A", 5.0, 3.3, 1.0, 96.0, (1.5, 12.0), false),
        ("SGM61137A", 5.0, 3.3, 3.0, 91.2, (1.5, 12.0), false),
        ("SGM61137A", 12.0, 5.0, 1.0, 95.0, (2.2, 15.0), false),
        ("SGM61137A", 12.0, 5.0, 3.0, 93.0, (2.2, 15.0), false),
        // The sheet names this coil and its 8.6 milliohms.
        ("SGM61032A", 5.0, 1.2, 1.0, 91.8, (1.0, 8.6), true),
        ("SGM61032A", 5.0, 1.2, 3.0, 84.7, (1.0, 8.6), true),
        ("SGM61032A", 5.0, 1.8, 1.0, 93.8, (1.0, 8.6), false),
        ("SGM61032A", 5.0, 1.8, 3.0, 88.4, (1.0, 8.6), false),
        ("SGM61032A", 3.3, 1.8, 3.0, 85.2, (1.0, 8.6), false),
        ("SGM61032A", 5.0, 3.3, 1.0, 96.2, (1.0, 8.6), false),
        ("SGM61032A", 5.0, 3.3, 3.0, 92.5, (1.0, 8.6), false),
        ("SGM61430", 36.0, 5.0, 1.0, 88.5, (10.0, 30.0), true),
        ("SGM61430", 36.0, 5.0, 3.0, 86.3, (10.0, 30.0), true),
        ("SGM61430", 12.0, 5.0, 1.0, 94.5, (10.0, 30.0), false),
        ("SGM61430", 12.0, 5.0, 3.0, 90.0, (10.0, 30.0), false),
        ("SGM61430", 24.0, 5.0, 1.0, 91.0, (10.0, 30.0), false),
        ("SGM61430", 24.0, 5.0, 3.0, 88.3, (10.0, 30.0), false),
        ("SGM61410", 36.0, 5.0, 0.3, 83.5, (22.0, 150.0), true),
        ("SGM61410", 36.0, 5.0, 0.6, 85.2, (22.0, 150.0), true),
        ("SGM61410", 12.0, 5.0, 0.3, 92.7, (22.0, 150.0), false),
        ("SGM61410", 12.0, 5.0, 0.6, 91.0, (22.0, 150.0), false),
        ("SGM61410", 24.0, 5.0, 0.3, 88.3, (22.0, 150.0), false),
        ("SGM61410", 24.0, 5.0, 0.6, 88.8, (22.0, 150.0), false),
        ("SGM61410", 12.0, 3.3, 0.6, 88.0, (22.0, 150.0), false),
        ("SGM61410", 18.0, 12.0, 0.6, 94.6, (22.0, 150.0), false),
        ("SGM61410", 24.0, 12.0, 0.6, 94.2, (22.0, 150.0), false),
        ("SGM61410", 36.0, 12.0, 0.6, 92.3, (22.0, 150.0), false),
        ("SGM61630A", 24.0, 5.0, 1.0, 87.9, (10.0, 30.0), true),
        ("SGM61630A", 24.0, 5.0, 3.0, 87.1, (10.0, 30.0), true),
        ("SGM61630A", 12.0, 5.0, 1.0, 91.9, (10.0, 30.0), false),
        ("SGM61630A", 12.0, 5.0, 3.0, 88.7, (10.0, 30.0), false),
        ("SGM61630A", 48.0, 5.0, 1.0, 79.5, (10.0, 30.0), false),
        ("SGM61630A", 48.0, 5.0, 3.0, 82.5, (10.0, 30.0), false),
        ("SGM6603-ADJ", 1.7, 3.3, 0.1, 88.7, (4.7, 50.0), true),
        ("SGM6603-ADJ", 2.7, 5.0, 0.06, 91.5, (4.7, 50.0), true),
        ("SGM6603-ADJ", 1.3, 3.3, 0.1, 82.0, (4.7, 50.0), false),
        ("SGM6603-ADJ", 2.4, 3.3, 0.1, 93.0, (4.7, 50.0), false),
        ("SGM6603-ADJ", 3.6, 5.0, 0.06, 92.7, (4.7, 50.0), false),
        ("SGM66051-ADJ", 2.7, 5.0, 0.2, 95.0, (2.2, 20.0), true),
        ("SGM66051-ADJ", 4.2, 5.0, 0.2, 97.2, (2.2, 20.0), true),
        ("SGM66051-ADJ", 3.6, 5.0, 0.2, 96.3, (2.2, 20.0), false),
        ("SGM66051-ADJ", 3.6, 5.0, 1.0, 93.0, (2.2, 20.0), false),
        // The sheet names the 5.5 milliohms of this coil.
        ("SGM61060", 5.0, 1.2, 1.0, 91.5, (1.0, 5.5), true),
        ("SGM61060", 5.0, 1.2, 6.0, 87.8, (1.0, 5.5), true),
        ("SGM61060", 5.0, 1.2, 3.0, 91.9, (1.0, 5.5), false),
        ("SGM61060", 3.0, 1.2, 1.0, 93.6, (1.0, 5.5), false),
        ("SGM61060", 3.0, 1.2, 3.0, 92.1, (1.0, 5.5), false),
        ("SGM61060", 3.0, 1.2, 6.0, 87.3, (1.0, 5.5), false),
        ("SGM61060", 6.0, 1.2, 1.0, 90.5, (1.0, 5.5), false),
        ("SGM61060", 6.0, 1.2, 6.0, 87.5, (1.0, 5.5), false),
        // Read from a curve that goes from 0 to 100 %, so to about a point. And the coil is named with 14.9 milliohms.
        ("SGM61162", 18.0, 3.3, 1.0, 92.5, (3.3, 14.9), true),
        ("SGM61162", 18.0, 3.3, 3.0, 93.5, (3.3, 14.9), true),
        ("SGM61162", 12.0, 3.3, 1.0, 94.2, (3.3, 14.9), false),
        ("SGM61162", 12.0, 3.3, 3.0, 94.5, (3.3, 14.9), false),
        ("SGM61162", 12.0, 3.3, 6.0, 91.0, (3.3, 14.9), false),
        ("SGM61162", 5.0, 3.3, 3.0, 95.5, (3.3, 14.9), false),
        ("SGM62112-ADJ", 4.2, 3.3, 0.5, 94.4, (2.2, 60.0), true),
        ("SGM62112-ADJ", 3.0, 3.3, 0.5, 92.5, (2.2, 60.0), true),
        ("SGM62112-ADJ", 5.0, 3.3, 0.5, 93.8, (2.2, 60.0), false),
        ("SGM62112-ADJ", 2.6, 3.3, 0.5, 89.6, (2.2, 60.0), false),
        ("SGM62112-ADJ", 4.2, 3.3, 1.0, 90.0, (2.2, 60.0), false),
        ("SGM62112-ADJ", 3.6, 5.0, 0.5, 92.3, (2.2, 60.0), false),
        ("SGM62112-ADJ", 3.0, 5.0, 0.5, 88.9, (2.2, 60.0), false),
        ("SGM62112-ADJ", 4.2, 5.0, 0.5, 94.8, (2.2, 60.0), false),
    ];

    /// The sheet says 25 °C around the chip. Its board is made to be cool, not the one for the figure of its package.
    fn efficiency(chip: &Chip, (input, output, amps): (f64, f64, f64), (micro, milli): (f64, f64)) -> f64 {
        100.0 * point(chip, input, output, amps, (micro * 1e-6, milli * 1e-3), 25.0).efficiency
    }

    #[test]
    fn losses_are_those_of_the_curves() {
        let (mut sum, mut count) = (0.0, 0.0);
        for &(name, input, output, amps, told, coil, is_fitted) in CURVES {
            let chip = CHIPS.iter().find(|c| c.name == name).unwrap();
            let got = efficiency(chip, (input, output, amps), coil);
            println!("{name:<13} {input:>4} V to {output:>3} V {amps:>4} A: sheet {told:.1}%, here {got:.1}%{}", if is_fitted { " (fitted)" } else { "" });
            assert!((got - told).abs() < 3.0, "{name} {input} V to {output} V at {amps} A: {got:.1}, not {told}");
            if !is_fitted {
                sum += (got - told).abs();
                count += 1.0;
            }
        }
        println!("{count} points that nothing was fitted to: off by {:.2} on average", sum / count);
        assert!(sum / count < 1.0);
    }

    /// Read by a program from the plots in the data sheets, on a print of 400 dots an inch: the chip, volts in and out, amperes, the capacitors
    /// of the maker with their micro and the room inside, micro of the coil, and millivolts from the lowest to the highest with spikes.
    type Plot = (&'static str, [f64; 3], (usize, f64, f64), f64, f64);
    const PLOTS: &[Plot] = &[
        ("SGM61137A", [12.0, 3.3, 3.0], (2, 22.0, 3.1), 1.5, 7.6),
        ("SGM61032A", [5.0, 1.8, 3.0], (1, 22.0, 3.1), 1.0, 5.8),
        ("SGM61430", [12.0, 5.0, 3.0], (2, 47.0, 8.2), 10.0, 6.2),
        ("SGM61630A", [12.0, 5.0, 3.0], (2, 47.0, 8.2), 10.0, 11.6),
        ("SGM61060", [3.0, 1.2, 6.0], (5, 47.0, 8.2), 1.0, 3.9),
        ("SGM61060", [6.0, 1.2, 6.0], (5, 47.0, 8.2), 1.0, 4.5),
        ("SGM61162", [12.0, 3.3, 6.0], (2, 22.0, 3.1), 3.3, 27.2),
        ("SGM62112-ADJ", [4.2, 3.3, 0.5], (2, 10.0, 1.02), 2.2, 4.5),
        ("SGM62112-ADJ", [2.4, 3.3, 0.5], (2, 10.0, 1.02), 2.2, 25.2),
        ("SGM66051-ADJ", [3.6, 5.0, 0.5], (1, 22.0, 3.1), 2.2, 31.5),
        ("SGM6603-ADJ", [1.2, 3.3, 0.1], (1, 10.0, 3.1), 4.7, 14.0),
        ("SGM6603-ADJ", [3.6, 5.0, 0.2], (1, 10.0, 3.1), 4.7, 14.2),
    ];

    #[test]
    fn ripple_is_that_of_the_plots() {
        let mut is_off = false;
        for &(name, [input, output, amps], (count, micro, room), coil, told) in PLOTS {
            let chip = CHIPS.iter().find(|c| c.name == name).unwrap();
            let p = point(chip, input, output, amps, (coil * 1e-6, Coil::usual_ohms(coil * 1e-6)), 25.0);
            let farads = count as f64 * FEW_MILLIVOLTS * left(micro * 1e-6, room, output);
            let got = 1e3 * ripple(chip, &p, amps, farads, count);
            let off = got / told - 1.0;
            println!("{name:<13} {input:>4} V to {output:>3} V {amps:>4} A: plot {told:>4.1} mV, here {got:>4.1} ({:+.0}%)", 100.0 * off);
            let says_why = !chip.switches.as_ref().unwrap().plot.is_empty();
            is_off |= off.abs() > 0.3 && !says_why;
        }
        assert!(!is_off);
    }

    /// Finds the two numbers for each chip. `cargo test -p ecad-blocks --lib find_turning -- --ignored --nocapture`
    #[test]
    #[ignore = "finds numbers for the table"]
    fn find_turning() {
        for own in CHIPS {
            let points: Vec<_> = CURVES.iter().filter(|c| c.0 == own.name && c.6).collect();
            let Some(s) = own.switches.as_ref().filter(|_| !points.is_empty()) else { continue };
            let mut best = (f64::MAX, 0.0, 0.0);
            for turns in (0..=40).map(|n| f64::from(n) * 1e-9) {
                for farads in (0..=800).map(|n| f64::from(n) * 10e-12) {
                    let chip = Chip { switches: Some(Switches { turns, farads, ..*s }), ..*own };
                    let off = |c: &&(&str, f64, f64, f64, f64, (f64, f64), bool)| (efficiency(&chip, (c.1, c.2, c.3), c.5) - c.4).powi(2);
                    let off: f64 = points.iter().map(|c| off(c)).sum();
                    if off < best.0 {
                        best = (off, turns, farads);
                    }
                }
            }
            println!("{}: turns {:.0} ns, {:.0} pF, off by {:.2}", own.name, best.1 * 1e9, best.2 * 1e12, best.0.sqrt());
        }
    }
}
