//! Works out a supply that makes one voltage out of another, with each chip that can do it.

use ecad_say::{Said, say, word};
use super::Ready;
use super::calm::{CALM, Circuit, Curves, Steady, ceramics};
use super::pair::{AND, behind};
use super::chips::{CHIPS, Chip, Limit, Loop, Net, Row, Way};
use super::control::Parts;
use super::power::{Coil, FEW_MILLIVOLTS, Point, SIZES, input_ripple, left, point, ripple};
use super::sketch::{Bit, sketch};
use super::values::{divider, rating, single, text};

/// What is asked about a supply. Volts, amperes and degrees Celsius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Supply {
    /// The lowest and the highest input.
    pub input: (f64, f64),
    pub output: f64,
    /// The most that is drawn from it all the time.
    pub current: f64,
    /// The warmest air around the board, inside its case.
    pub ambient: f64,
}

/// What a supply does, by calculation, at its full current.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Figures {
    /// What comes out of what it takes, at the lowest and at the highest input. 0 to 1.
    pub efficiency: (f64, f64),
    /// The most that it turns into heat, in watts, all its parts together.
    pub loss: f64,
    /// How hot the chip gets then, in °C.
    pub hot: f64,
    /// Volts from the lowest to the highest at the output and at the input, with the spikes of the switches. Zero if nothing switches.
    pub ripple: f64,
    pub input_ripple: f64,
    /// How often it switches. Zero if it does not.
    pub hertz: f64,
    /// Amperes in the coil from its lowest to its highest, and its peak.
    pub swing: f64,
    pub peak: f64,
    /// Whether its control loop is calm, and by how many volts the output dips if half of its current is asked for at once. Zero: not known.
    pub steady: Steady,
    pub dips: f64,
    /// What the capacitors at the input and the output still have at their voltage, in farads. At the output for a wave of a few millivolts.
    pub at_input: f64,
    pub at_output: f64,
    /// Square millimetres on the board, about.
    pub area: f64,
    pub parts: usize,
    /// 1 low, 2 medium, 3 high: by the kind and the number of its parts, nobody's price.
    pub price: u8,
    /// Whether the losses go by curves of this very chip.
    pub from_curves: bool,
}

/// What a chip should not get hotter than. The makers allow more only for a short time.
pub const HOTTEST: f64 = 125.0;

/// Why a chip cannot do it, and how far it came: who came furthest has the best reason.
type No = (f64, Said);

/// A supply that was worked out with one chip.
pub(super) struct Worked {
    /// Of its chip or chips.
    pub name: String,
    /// How it works, in a word or two.
    pub kind: &'static str,
    pub figures: Figures,
    /// What comes out of it: its voltage, its bounds and its current.
    pub gives: Said,
    pub ready: Ready,
}

pub(super) fn check(ask: &Supply) -> Result<(), Said> {
    let Supply { input: (low, high), output, current, ambient } = *ask;
    let all = [low, high, output, current, ambient];
    if all.iter().any(|v| !v.is_finite()) || low <= 0.0 || output <= 0.0 || current <= 0.0 {
        return Err(say!("the voltages and the current must be more than zero"));
    }
    if low > high {
        return Err(say!("the lowest input is above the highest"));
    }
    if !(-40.0..=85.0).contains(&ambient) {
        return Err(say!("the chips known here work from -40 to 85 °C"));
    }
    Ok(())
}

/// With each chip that can do it. The error is that of the one that came closest.
pub(super) fn work_out(ask: &Supply) -> Result<Vec<Worked>, Said> {
    check(ask)?;
    let mut all = Vec::new();
    let mut best: No = (0.0, say!("no chip is known for this"));
    for chip in CHIPS {
        match with(chip, ask, false, false) {
            Ok(w) => all.push(w),
            Err(no) if no.0 > best.0 => best = (no.0, say!("{}: {}", chip.name, no.1)),
            Err(_) => {}
        }
    }
    if !all.is_empty() {
        return Ok(all);
    }
    // A smaller current may be all that it takes.
    let works = |part: &f64| CHIPS.iter().any(|c| with(c, &Supply { current: part * ask.current, ..*ask }, false, false).is_ok());
    let less = (1..20).rev().map(|n| 0.05 * f64::from(n)).find(works);
    Err(match less {
        Some(part) => say!("{}. {} would work", best.1, told((part * ask.current * 100.0).round() / 100.0, "A")),
        None => best.1,
    })
}

/// With the chip that a person names, also if it would get too hot, which is said then.
pub(super) fn work_out_with(ask: &Supply, name: &str) -> Result<Worked, Said> {
    check(ask)?;
    let find = |name: &str| CHIPS.iter().find(|c| c.name.eq_ignore_ascii_case(name.trim()));
    if let Some((first, last)) = name.split_once(AND.trim())
        && let (Some(first), Some(last)) = (find(first), find(last))
    {
        let why = || say!("{name}: together they cannot do it");
        return behind(ask, last, Some(first.name)).ok_or_else(why);
    }
    let chip = find(name).ok_or_else(|| {
        let all: Vec<&str> = CHIPS.iter().map(|c| c.name).collect();
        say!("'{name}' is not among the chips with known figures: {}", all.join(", "))
    })?;
    with(chip, ask, true, false).map_err(|no| say!("{name}: {}", no.1))
}

pub(super) fn volts(v: f64) -> Said {
    Said::measure(format!("{} V", (v * 1000.0).round() / 1000.0))
}

/// The same as [`text`], for a sentence.
pub(super) fn told(value: f64, unit: &str) -> Said {
    Said::measure(text(value, unit))
}

pub(super) fn range((low, high): (f64, f64)) -> Said {
    if low == high { volts(low) } else { say!("{} to {}", (low * 1000.0).round() / 1000.0, volts(high)) }
}

const RESISTOR: &str = "Resistor_SMD:R_0603_1608Metric";
const SMALL: &str = "Capacitor_SMD:C_0603_1608Metric";
/// At the output of one that takes ripple away.
const FILTERS: f64 = 10e-6;
/// The room of a small resistor or capacitor on the board, in square millimetres.
const SMALL_ROOM: f64 = 3.0 * 1.5;

/// One of several equal ceramic capacitors.
struct Ceramic {
    farads: f64,
    rated: f64,
    size: &'static str,
    room: f64,
    on_board: f64,
}

impl Ceramic {
    /// The smallest that is sold with this value for `rated` volts or more.
    fn new(farads: f64, needs: f64) -> Option<Ceramic> {
        let rated = rating(needs)?;
        let fits = |s: &&(&str, f64, f64, (f64, f64))| 1.02 * s.2 * (6.3 / rated).min(1.0) >= farads;
        let &(size, room, _, (long, wide)) = SIZES[1..].iter().find(fits)?;
        Some(Ceramic { farads, rated, size, room, on_board: long * wide })
    }

    /// As many of the same or the next smaller value as give what is asked for.
    fn some(count: usize, farads: f64, needs: f64) -> Option<(usize, Ceramic)> {
        let steps = [farads, farads / 2.13, farads / 4.7, farads / 10.0];
        let one = steps.into_iter().zip([1, 2, 4, 9]).find_map(|(f, times)| Some((count * times, Ceramic::new(single(f), needs)?)))?;
        Some(one).filter(|o| o.0 <= 6)
    }

    fn left(&self, volts: f64) -> f64 {
        left(self.farads, self.room, volts)
    }

    fn bit(&self, between: (Net, Net), role: &'static str, why: Said) -> Bit {
        let kind = if self.farads < 9e-9 { "C0G" } else if self.farads > 15e-6 { "X5R" } else { "X7R" };
        Bit {
            symbol: "Device:C",
            between,
            value: format!("{} {}V {kind}", text(self.farads, "F"), self.rated),
            footprint: format!("Capacitor_SMD:{}", self.size),
            role,
            why,
        }
    }
}

/// Values of coils that all makers have.
const COILS: [f64; 13] = [0.47e-6, 0.68e-6, 1e-6, 1.5e-6, 2.2e-6, 3.3e-6, 4.7e-6, 6.8e-6, 8.2e-6, 10e-6, 15e-6, 22e-6, 33e-6];

/// All that is known of a supply before it is drawn.
struct Plan<'a> {
    chip: &'static Chip,
    ask: &'a Supply,
    row: &'static Row,
    bits: Vec<Bit>,
    check: Vec<Said>,
    figures: Figures,
    /// Of its parts, in square millimetres.
    room: f64,
    price: f64,
    /// What its control loop sees.
    circuit: Option<Circuit>,
    /// Capacitors at the output.
    count: usize,
    /// Takes the ripple of another supply away.
    is_filter: bool,
}

/// `anyway`: also if it gets too hot. `is_filter`: a linear one that takes the ripple of another supply away.
pub(super) fn with(chip: &'static Chip, ask: &Supply, anyway: bool, is_filter: bool) -> Result<Worked, No> {
    let Supply { input: (low, high), output, current, ambient } = *ask;
    let crosses = low < 1.05 * output && high > 0.95 * output;
    match chip.way {
        // With an input that is far from the output all the time, half of its switches would only be in the way.
        Way::Both if !crosses && !anyway => return Err((0.0, say!("it is made for an input that can be below and above the output"))),
        Way::Both => {}
        way => {
            let is_up = way == Way::Up;
            if is_up != (output > high) || !is_up && low <= output {
                return Err((0.0, match (crosses, is_up) {
                    (true, true) => say!("the input can be below and above the output, and it steps only up"),
                    (true, false) => say!("the input can be below and above the output, and it steps only down"),
                    (false, true) => say!("it steps up"),
                    (false, false) => say!("it steps down"),
                }));
            }
        }
    }
    if output < chip.output.0 - 1e-6 || output > chip.output.1 + 1e-6 {
        return Err((1.0, say!("it makes {} only", range(chip.output))));
    }
    if low < chip.input.0 - 1e-9 || high > chip.input.1 + 1e-9 {
        let off = (chip.input.0 - low).max(0.0) + (high - chip.input.1).max(0.0);
        return Err((2.0 + 0.5 / (1.0 + off), say!("its input must be {}", range(chip.input))));
    }
    if current > chip.amps + 1e-9 {
        return Err((3.0 + 0.01 * chip.amps, say!("it gives {} at most", told(chip.amps, "A"))));
    }
    let row = chip.rows.iter().find(|r| output <= r.volts + 1e-6).or(chip.rows.last()).ok_or((0.0, Said::default()))?;
    let mut plan = Plan {
        chip,
        ask,
        row,
        bits: Vec::new(),
        check: Vec::new(),
        figures: Figures::default(),
        room: chip.size.0 * chip.size.1,
        price: f64::from(chip.price),
        circuit: None,
        count: 0,
        is_filter,
    };
    let points = match chip.way {
        Way::Linear => plan.linear()?,
        _ => plan.switching()?,
    };
    let bounds = plan.divider();
    plan.help();
    let curves = plan.calm();

    let worst = points.iter().map(|p| p.chip).fold(0.0, f64::max);
    let hot = ambient + worst * chip.thermal;
    if hot > HOTTEST {
        let why = say!("it would turn {} into heat and reach {hot:.0} °C", told(worst, "W"));
        if !anyway {
            return Err((7.0, why));
        }
        plan.check.insert(0, say!("Too hot: {why}. It needs more copper than the board of the datasheet, or moving air."));
    }
    let f = &mut plan.figures;
    f.efficiency = (points[0].efficiency, points[1].efficiency);
    f.loss = points.iter().map(|p| p.chip + p.beside).fold(0.0, f64::max);
    f.hot = hot;
    f.parts = plan.bits.len() + 1;
    // Between parts there is about as much room again as a third of them.
    f.area = (1.35 * plan.room).round();
    f.price = if plan.price < 2.6 { 1 } else if plan.price < 4.4 { 2 } else { 3 };
    f.from_curves = chip.switches.as_ref().is_none_or(|s| s.from_curves);
    let figures = plan.figures;

    let kind = match chip.way {
        Way::Linear => say!("linear"),
        Way::Up => say!("switching up"),
        Way::Both => say!("switching up and down"),
        _ => say!("switching"),
    };
    let summary = say!(
        "{} ({:.2} to {:.2} V), {} from {}, {kind}: {} efficient",
        volts(output),
        bounds.0,
        bounds.1,
        told(current, "A"),
        range(ask.input),
        figures.percent(),
    );
    let gives = say!("{} ({:.2} to {:.2} V), {}", volts(output), bounds.0, bounds.1, told(current, "A"));
    let mut why = say!("{hot:.0} °C hot in air of {ambient} °C, as it turns up to {} into heat", told(worst, "W"));
    if figures.hertz > 0.0 {
        why = say!("{why}; switches at {}", told(figures.hertz, "Hz"));
    }
    let why = say!("{why} ({})", chip.source);
    let (drawing, words) = sketch(chip, why, &plan.bits);
    let mut ready = Ready::new(say!("{} supply", volts(output)), summary, plan.check, drawing, words);
    ready.figures = Some(figures);
    ready.curves = curves;
    Ok(Worked { name: chip.name.to_owned(), kind: super::offers::kind(chip.way), figures, gives, ready })
}

impl Plan<'_> {
    fn add(&mut self, bit: Bit, room: f64, price: f64) {
        self.bits.push(bit);
        self.room += room;
        self.price += price;
    }

    /// Several equal ones.
    fn add_all(&mut self, count: usize, c: &Ceramic, between: (Net, Net), role: &'static str, why: &Said) {
        for _ in 0..count {
            self.add(c.bit(between, role, why.clone()), c.on_board, if c.on_board > 10.0 { 0.3 } else { 0.1 });
        }
    }

    fn linear(&mut self) -> Result<[Point; 2], No> {
        let Supply { input: (low, high), output, current, ambient } = *self.ask;
        let chip = self.chip;
        let lost = chip.dropout.iter().find(|(amps, _)| current <= amps + 1e-9).or(chip.dropout.last());
        let needs = output * chip.feedback.2 / chip.feedback.1 + lost.map_or(0.0, |l| l.1);
        if low < needs {
            return Err((4.0, say!("it needs {needs:.2} V at its input for this current")));
        }
        let why = say!("the value of the datasheet; rated for twice the voltage, as ceramic capacitors lose value near their limit");
        for (volts, between, role) in [(high, (Net::In, Net::Ground), word!("Input capacitor")), (output, (Net::Out, Net::Ground), word!("Output capacitor"))] {
            let is_input = role.starts_with("In");
            let is_larger = self.is_filter && !is_input;
            let farads = if is_larger { chip.at_input.1.max(FILTERS) } else { chip.at_input.1 };
            let why = if is_larger { say!("larger than in the datasheet, as it is what holds the ripple back at the speed of the first supply") } else { why.clone() };
            let c = Ceramic::new(farads, (2.0 * volts).clamp(10.0, 50.0)).ok_or((6.0, say!("no capacitor is rated for this")))?;
            *(if is_input { &mut self.figures.at_input } else { &mut self.figures.at_output }) = c.left(volts);
            self.add_all(1, &c, between, role, &why);
        }
        let thermal = chip.thermal;
        self.check.push(match chip.fixed.is_some() {
            true => say!("The heat is worked out with {thermal} K/W, the value of the datasheet for a small board without a heat sink. Copper at its ground pin helps."),
            false => say!("The heat is worked out with {thermal} K/W, the value of the datasheet for a small board without a heat sink. Copper at its large pad, which is the output, helps."),
        });
        Ok([low, high].map(|v| point(chip, v, output, current, (0.0, 0.0), ambient)))
    }

    fn switching(&mut self) -> Result<[Point; 2], No> {
        let Supply { input: (low, high), output, current, ambient } = *self.ask;
        let (chip, row) = (self.chip, self.row);
        let s = chip.switches.as_ref().ok_or((0.0, Said::default()))?;
        let is_up = chip.way == Way::Up;
        let is_both = chip.way == Way::Both;
        if is_both {
            // It does without its first two switches or its last two, as it needs.
        } else if is_up {
            if high > s.near * output {
                return Err((4.0, say!("its input must stay below {:.0}% of the output, {:.2} V", 100.0 * s.near, s.near * output)));
            }
        } else {
            let on = output / high / s.hertz;
            if on < s.on_time {
                return Err((
                    4.0,
                    say!("from {} its switch would have to be on for {:.0} ns only, and it cannot do less than {:.0} ns", volts(high), on * 1e9, s.on_time * 1e9),
                ));
            }
            if on < 1.25 * s.on_time {
                self.check.push(say!("At {} the switch is on for {:.0} ns, close to its shortest time of {:.0} ns.", volts(high), on * 1e9, s.on_time * 1e9));
            }
        }
        // Half of the largest current is the most that sheets want in the coil from its lowest to its highest.
        let at = |henries: f64, volts: f64| point(chip, volts, output, current, (henries, Coil::usual_ohms(henries)), ambient);
        let is_low = |p: &Point| match s.limit {
            Limit::Peak(most) => p.peak() <= most,
            Limit::Valley(_) => true,
        };
        let is_calm = |henries: f64| {
            let p = at(henries, high);
            chip.fixed.is_some() || is_up || is_both || p.swing <= 0.5 * chip.amps && is_low(&p)
        };
        let larger = COILS.into_iter().filter(|l| *l >= 0.999 * row.henries && *l <= 1.55 * row.henries);
        let henries = [row.henries].into_iter().chain(larger.clone()).find(|l| is_calm(*l)).or(larger.last()).unwrap_or(row.henries);

        let first = [low, high].map(|v| at(henries, v));
        let highest = first.iter().map(Point::peak).fold(0.0, f64::max);
        let steady = first.iter().map(|p| p.coil).fold(0.0, f64::max);
        if !is_up && !is_both {
            // Both switches when warm, and the time in which the upper one has to be off.
            let resists = 1.4 * s.upper + Coil::usual_ohms(henries);
            let needs = (output + current * resists) / (1.0 - s.off_time * s.hertz);
            if low < needs {
                return Err((5.0, say!("it needs about {needs:.2} V at its input for this current")));
            }
        }
        let stops = match s.limit {
            Limit::Peak(most) => (highest > most).then(|| say!("the current in its coil would reach {highest:.2} A, and it may stop at {most} A")),
            Limit::Valley(most) => {
                let lowest = first.iter().map(|p| p.coil - p.swing / 2.0).fold(0.0, f64::max);
                (lowest > most).then(|| say!("the current in its coil would stay above {lowest:.2} A, and it may stop at {most} A"))
            }
        };
        if let Some(why) = stops {
            return Err((6.0, why));
        }
        let saturates = 1.15 * highest;
        let coil = Coil::smallest(henries, saturates, steady)
            .ok_or_else(|| (6.0, say!("no usual coil of {} carries {saturates:.1} A", told(henries, "H"))))?;
        let ohms = coil.ohms(henries);
        let points = [low, high].map(|v| point(chip, v, output, current, (henries, ohms), ambient));
        let swing = points.iter().map(|p| p.swing).fold(0.0, f64::max);
        let (f, share) = (&mut self.figures, 100.0 * swing / steady);
        (f.hertz, f.swing, f.peak) = (s.hertz, swing, points.iter().map(Point::peak).fold(0.0, f64::max));

        self.at_input(&points)?;
        self.boost(s.boost);
        let across = match chip.way {
            Way::Up => (Net::In, Net::Switch),
            Way::Both => (Net::Switch, Net::Switch2),
            _ => (Net::Switch, Net::Out),
        };
        let bit = Bit {
            symbol: "Device:L",
            between: across,
            value: format!("{} {}A", text(henries, "H"), digits(saturates)),
            footprint: coil.footprint.to_owned(),
            role: word!("Inductor"),
            why: say!(
                "swings by {}, {share:.0}% of what flows in it, and peaks at {highest:.2} A; {} at most, for {} all the time",
                told(swing, "A"),
                told(ohms, "ohm"),
                told(steady, "A")
            ),
        };
        self.add(bit, coil.size.0 * coil.size.1, if coil.size.0 > 5.0 { 1.0 } else { 0.5 });
        if chip.way == Way::DownWithDiode {
            let rated = [40.0, 60.0, 100.0].into_iter().find(|r| *r >= 1.2 * high).unwrap_or(100.0);
            let on = output / high;
            let bit = Bit {
                symbol: "Device:D_Schottky",
                between: (Net::Switch, Net::Ground),
                value: format!("{rated}V 3A"),
                footprint: "Diode_SMD:D_SMB".into(),
                role: word!("Diode"),
                why: say!("carries the coil while the switch is off, {} on average; a Schottky one with 0.5 V or less", told(current * (1.0 - on), "A")),
            };
            self.add(bit, 7.3 * 4.6, 0.6);
        }
        self.at_output(&points, is_up)?;
        let (count, farads) = (self.count, self.figures.at_output);
        self.circuit = Some(Circuit {
            way: chip.way,
            control: s.control,
            hertz: s.hertz,
            input: (low, high),
            output,
            amps: current,
            henries,
            ohms: ohms + if is_up { s.lower } else { s.upper },
            banks: vec![ceramics(count, farads)],
            parts: Parts::default(),
        });
        self.check.push(say!(
            "Inductor: take a shielded one that does not saturate at {} A and resists {} at most. That is usual for this size; all figures here count on it.",
            digits(saturates),
            told(ohms, "ohm")
        ));
        self.check.push(say!("At a small load it leaves out pulses to save power. The output then moves by 20 to 50 mV, more slowly."));
        if share > 60.0 && !is_up && !is_both {
            self.check.push(say!("The coil swings by {share:.0}% of the current: more than usual, as this chip is made for {}.", told(chip.amps, "A")));
        }
        if !s.from_curves {
            self.check.push(say!("The losses are worked out from the resistance of its switches; what turning them costs is only what is usual."));
        }
        if chip.way == Way::DownWithDiode && (output - 5.0).abs() > 0.01 {
            self.check.push(say!("The datasheet has an example for 5 V only. The coil and the capacitors here follow from its formulas."));
        }
        Ok(points)
    }

    fn at_input(&mut self, points: &[Point; 2]) -> Result<(), No> {
        let Supply { input: (low, high), current, .. } = *self.ask;
        let chip = self.chip;
        // Three times the voltage would be too large to be sold, so it is half above.
        let (mut count, c) = Ceramic::some(chip.at_input.0, chip.at_input.1, 1.5 * high).ok_or((6.0, say!("no capacitor is rated for this input")))?;
        let moves = |count: usize| {
            let one = |p: &Point, v: f64| input_ripple(chip, p, current, count as f64 * c.left(v), count);
            one(&points[0], low).max(one(&points[1], high))
        };
        while count < 4 && moves(count) > 0.03 * low {
            count += 1;
        }
        self.figures.input_ripple = moves(count);
        self.figures.at_input = count as f64 * c.left(high);
        let rms = points.iter().map(|p| if p.up { p.swing / 12f64.sqrt() } else { current * (p.on * (1.0 - p.on)).sqrt() }).fold(0.0, f64::max);
        let why = say!("carries {} of ripple and lets the input move by {}; rated for 1.5 times the input", told(rms / count as f64, "A"), told(moves(count), "V"));
        if chip.way != Way::Up {
            self.fast((Net::In, Net::Ground), high);
        }
        self.add_all(count, &c, (Net::In, Net::Ground), word!("Input capacitor"), &why);
        Ok(())
    }

    /// The small one that takes the quick edges, closest to the chip.
    fn fast(&mut self, between: (Net, Net), volts: f64) {
        let rated = rating(1.5 * volts).unwrap_or(100.0).max(50.0);
        let bit = Bit {
            symbol: "Device:C",
            between,
            value: format!("100nF {rated}V X7R"),
            footprint: SMALL.into(),
            role: word!("Fast capacitor"),
            why: say!("takes the quick edges of the switches, so it is the closest to the chip"),
        };
        self.add(bit, SMALL_ROOM, 0.1);
    }

    fn boost(&mut self, farads: f64) {
        if farads > 0.0 {
            let bit = Bit {
                symbol: "Device:C",
                between: (Net::Boost, Net::Switch),
                value: format!("{} 25V X7R", text(farads, "F")),
                footprint: SMALL.into(),
                role: word!("Boost capacitor"),
                why: say!("drives the upper switch, the value of the datasheet"),
            };
            self.add(bit, SMALL_ROOM, 0.1);
        }
    }

    fn at_output(&mut self, points: &[Point; 2], is_up: bool) -> Result<(), No> {
        let Supply { output, current, .. } = *self.ask;
        let (chip, row) = (self.chip, self.row);
        let (count, c) = Ceramic::some(row.out.0, row.out.1, 1.9 * output).ok_or((6.0, say!("no capacitor is rated for this output")))?;
        // Of a wave as small as this.
        let farads = count as f64 * FEW_MILLIVOLTS * c.left(output);
        self.count = count;
        let moves = points.iter().map(|p| ripple(chip, p, current, farads, count)).fold(0.0, f64::max);
        (self.figures.ripple, self.figures.at_output) = (moves, farads);
        let why = say!(
            "as many as in the datasheet; for small waves {} are left of them at {}, so the output moves by {}",
            told(farads, "F"),
            volts(output),
            told(moves, "V")
        );
        if is_up {
            self.fast((Net::Out, Net::Ground), output);
        }
        self.add_all(count, &c, (Net::Out, Net::Ground), word!("Output capacitor"), &why);
        Ok(())
    }

    /// The resistors that set the output. Gives the lowest and the highest that it can be.
    fn divider(&mut self) -> (f64, f64) {
        let (lowest, usual, highest) = self.chip.feedback;
        if self.chip.fixed.is_some() {
            return (lowest, highest);
        }
        let row = self.row;
        let (upper, lower) = divider(self.ask.output / usual - 1.0, row.lower);
        let really = usual * (1.0 + upper / lower);
        let mut resistor = |ohms: f64, between, role, why| {
            let bit = Bit { symbol: "Device:R", between, value: format!("{} 1%", text(ohms, "")), footprint: RESISTOR.into(), role, why };
            self.add(bit, SMALL_ROOM, 0.05);
        };
        // The sheets have them at the reference itself too: then nothing has to be divided.
        let upper = upper.max(0.0);
        let why = say!("{really:.3} V, as the chip holds the middle at {usual} V");
        resistor(upper, (Net::Out, Net::Feedback), word!("Upper divider resistor"), why);
        resistor(lower, (Net::Feedback, Net::Ground), word!("Lower divider resistor"), say!("near the {} of the datasheet", told(row.lower, "")));
        if row.forward > 0.0 {
            let bit = Bit {
                symbol: "Device:C",
                between: (Net::Out, Net::Feedback),
                value: format!("{} 50V C0G", text(row.forward, "F")),
                footprint: SMALL.into(),
                role: word!("Feed-forward capacitor"),
                why: say!("answers faster when the load changes, the value of the datasheet"),
            };
            self.add(bit, SMALL_ROOM, 0.05);
        }
        (lowest * (1.0 + upper * 0.99 / (lower * 1.01)), highest * (1.0 + upper * 1.01 / (lower * 0.99)))
    }

    /// What its control loop does, and the parts that make it calm. Gives its curves.
    fn calm(&mut self) -> Option<Curves> {
        let jumps = self.chip.switches.as_ref().and_then(|s| s.jumps);
        let mut circuit = self.circuit.take()?;
        if matches!(circuit.control, Loop::Open { .. }) {
            let of = |role: &str| self.bits.iter().find(|b| b.role == role).and_then(|b| ohms_of(&b.value)).unwrap_or(0.0);
            circuit.parts = Parts { upper: of(word!("Upper divider resistor")), lower: of(word!("Lower divider resistor")), ..Parts::default() };
            circuit.parts = circuit.calmed([true, true])?;
        }
        let steady = circuit.steady();
        let curves = circuit.curves();
        // A supply that reacts at the same speed dips as much more as its current jumps higher, and its output is higher.
        let by_plot = |j: super::chips::Jumps| j.volts * (0.5 * circuit.amps / j.amps) * (circuit.output / j.output);
        self.figures.steady = steady;
        self.figures.dips = curves.as_ref().map(|c| c.jump.volts).or(jumps.map(by_plot)).unwrap_or(0.0);
        match steady {
            Steady::Known { usual, least } => {
                self.at_amplifier(&circuit.parts, usual.crossing);
                let (crosses, degrees) = (told(usual.crossing.round(), "Hz"), usual.degrees);
                self.check.push(if least >= CALM {
                    say!(
                        "Its control loop is calm: it crosses at {crosses} with a margin of {degrees:.0}°, and {least:.0}° at worst, with its parts cold, hot and old, at each \
                         input and load. Against seven measured loops this was off by 6° on average and 11° at most."
                    )
                } else {
                    say!(
                        "Its control loop is NOT calm: it crosses at {crosses} with a margin of {degrees:.0}°, and {least:.0}° at worst, with its parts cold, hot and old, at each \
                         input and load. Against seven measured loops this was off by 6° on average and 11° at most."
                    )
                });
            }
            Steady::Crossing(hertz) => self.check.push(say!(
                "Its control loop is in the chip. By its datasheet it crosses at about {}, but the margin to swinging is not said, so nobody knows it. \
                 It rests on staying near the coil and capacitors of the datasheet.",
                told((hertz / 100.0).round() * 100.0, "Hz")
            )),
            Steady::Silent => self.check.push(say!(
                "Its control loop is in the chip, and its datasheet does not say how far it is from swinging, so its margin is not known. It rests on staying near \
                 the coil and capacitors of the datasheet."
            )),
            Steady::Linear => {}
        }
        if let Some(why) = self.chip.switches.as_ref().map(|s| s.plot).filter(|w| !w.is_empty()) {
            self.check.push(say!("Ripple: {}", Said::known(why)));
        }
        curves
    }

    /// The parts at the end of the amplifier.
    fn at_amplifier(&mut self, p: &Parts, crossing: f64) {
        let slow = 1.0 / (std::f64::consts::TAU * p.ohms * p.farads);
        let fast = 1.0 / (std::f64::consts::TAU * p.ohms * p.small);
        let mut all = vec![
            ("Device:R", (Net::Compare, Net::Middle), format!("{} 1%", text(p.ohms, "")), word!("Loop resistor"), say!("sets how fast it answers: it crosses at {}", told(crossing.round(), "Hz"))),
            ("Device:C", (Net::Middle, Net::Ground), format!("{} 50V X7R", text(p.farads, "F")), word!("Loop capacitor"), say!("holds the output exactly; it works below {}", told(slow.round(), "Hz"))),
        ];
        if p.small > 0.0 {
            all.push(("Device:C", (Net::Compare, Net::Ground), format!("{} 50V C0G", text(p.small, "F")), word!("Loop filter capacitor"), say!("keeps the steps of the switches out, above {}", told(fast.round(), "Hz"))));
        }
        if p.forward.0 > 0.0 {
            all.push(("Device:C", (Net::Out, Net::Feedback), format!("{} 50V C0G", text(p.forward.0, "F")), word!("Feed-forward capacitor"), say!("brings the correction earlier, so more is left until it swings")));
        }
        for (symbol, between, value, role, why) in all {
            let footprint = if symbol.ends_with('R') { RESISTOR } else { SMALL }.to_owned();
            self.add(Bit { symbol, between, value, footprint, role, why }, SMALL_ROOM, 0.05);
        }
    }

    /// What only the chip itself needs.
    fn help(&mut self) {
        let has = |net: Net| self.chip.pins.iter().any(|p| p.net == net);
        let mut more = Vec::new();
        if self.chip.enable > 0.0 {
            more.push(("Device:R", (Net::In, Net::Enable), format!("{} 1%", text(self.chip.enable, "")), word!("Enable resistor"), say!("turns the chip on with its input, the value of the datasheet")));
        }
        if has(Net::Own) {
            more.push(("Device:C", (Net::Own, Net::Ground), "2.2uF 16V X7R".into(), word!("Capacitor of its own supply"), say!("holds the 5 V that the chip makes for itself, the value of the datasheet")));
        }
        if has(Net::Rate) {
            let hertz = self.figures.hertz;
            more.push(("Device:R", (Net::Rate, Net::Ground), format!("{} 1%", text(self.chip.rate, "")), word!("Frequency resistor"), say!("makes it switch at {}", text(hertz, "Hz"))));
        }
        if has(Net::Slow) {
            more.push(("Device:C", (Net::Slow, Net::Ground), "10nF 50V X7R".into(), word!("Soft start capacitor"), say!("brings the output up in {} ms, so that the input is not pulled down", self.chip.slow)));
        }
        for (symbol, between, value, role, why) in more {
            let footprint = if symbol.ends_with('R') { RESISTOR } else { SMALL }.to_owned();
            self.add(Bit { symbol, between, value, footprint, role, why }, SMALL_ROOM, 0.05);
        }
    }
}

/// `45.3k 1%`.
fn ohms_of(value: &str) -> Option<f64> {
    let word = value.split_whitespace().next()?;
    let end = word.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(word.len());
    let size = match &word[end..] {
        "" => 1.0,
        "k" => 1e3,
        "M" => 1e6,
        _ => return None,
    };
    word[..end].parse::<f64>().ok().map(|v| v * size)
}

/// Two digits, for what a coil has to carry.
fn digits(amps: f64) -> String {
    format!("{amps:.1}")
}
