//! Works out a supply that makes one voltage out of another, with each chip that can do it.

use ecad_say::{Said, say, word};
use super::Ready;
use super::chips::{CHIPS, Chip, Limit, Net, Row, Way};
use super::power::{Coil, Point, SIZES, input_ripple, left, point, ripple};
use super::sketch::{Bit, sketch};
use super::values::{divider, of_hundred, rating, single, text};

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
    /// Volts from the lowest to the highest at the output and at the input. Zero if nothing switches.
    pub ripple: f64,
    pub input_ripple: f64,
    /// How often it switches. Zero if it does not.
    pub hertz: f64,
    /// Amperes in the coil from its lowest to its highest, and its peak.
    pub swing: f64,
    pub peak: f64,
    /// What the capacitors at the input and the output still have at their voltage, in farads.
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
    pub chip: &'static Chip,
    pub figures: Figures,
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
    if low <= output && high >= output {
        return Err(say!(
            "the input can be below and above {}: that needs a converter that steps up and down, which is not there yet",
            volts(output)
        ));
    }
    Ok(())
}

/// With each chip that can do it. The error is that of the one that came closest.
pub(super) fn work_out(ask: &Supply) -> Result<Vec<Worked>, Said> {
    check(ask)?;
    let mut all = Vec::new();
    let mut best: No = (0.0, say!("no chip is known for this"));
    for chip in CHIPS {
        match with(chip, ask, false) {
            Ok(w) => all.push(w),
            Err(no) if no.0 > best.0 => best = (no.0, say!("{}: {}", chip.name, no.1)),
            Err(_) => {}
        }
    }
    if !all.is_empty() {
        return Ok(all);
    }
    // A smaller current may be all that it takes.
    let works = |part: &f64| CHIPS.iter().any(|c| with(c, &Supply { current: part * ask.current, ..*ask }, false).is_ok());
    let less = (1..20).rev().map(|n| 0.05 * f64::from(n)).find(works);
    Err(match less {
        Some(part) => say!("{}. {} would work", best.1, told((part * ask.current * 100.0).round() / 100.0, "A")),
        None => best.1,
    })
}

/// With the chip that a person names, also if it would get too hot, which is said then.
pub(super) fn work_out_with(ask: &Supply, name: &str) -> Result<Worked, Said> {
    check(ask)?;
    let chip = CHIPS.iter().find(|c| c.name.eq_ignore_ascii_case(name)).ok_or_else(|| {
        let all: Vec<&str> = CHIPS.iter().map(|c| c.name).collect();
        say!("'{name}' is not among the chips with known figures: {}", all.join(", "))
    })?;
    with(chip, ask, true).map_err(|no| say!("{name}: {}", no.1))
}

fn volts(v: f64) -> Said {
    Said::measure(format!("{} V", (v * 1000.0).round() / 1000.0))
}

/// The same as [`text`], for a sentence.
fn told(value: f64, unit: &str) -> Said {
    Said::measure(text(value, unit))
}

fn range((low, high): (f64, f64)) -> Said {
    if low == high { volts(low) } else { say!("{} to {}", (low * 1000.0).round() / 1000.0, volts(high)) }
}

const RESISTOR: &str = "Resistor_SMD:R_0603_1608Metric";
const SMALL: &str = "Capacitor_SMD:C_0603_1608Metric";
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
}

/// `anyway`: also if it gets too hot.
fn with(chip: &'static Chip, ask: &Supply, anyway: bool) -> Result<Worked, No> {
    let Supply { input: (low, high), output, current, ambient } = *ask;
    let is_up = chip.way == Way::Up;
    if is_up != (output > high) {
        return Err((0.0, if is_up { say!("it steps up") } else { say!("it steps down") }));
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
    };
    let points = match chip.way {
        Way::Linear => plan.linear()?,
        _ => plan.switching()?,
    };
    let bounds = plan.divider();
    plan.help();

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
        _ => say!("switching"),
    };
    let (least, most) = (figures.efficiency.0.min(figures.efficiency.1), figures.efficiency.0.max(figures.efficiency.1));
    let percent = match (100.0 * least).round() == (100.0 * most).round() {
        true => Said::measure(format!("{:.0}%", 100.0 * most)),
        false => say!("{:.0} to {:.0}%", 100.0 * least, 100.0 * most),
    };
    let summary = say!(
        "{} ({:.2} to {:.2} V), {} from {}, {kind}: {percent} efficient",
        volts(output),
        bounds.0,
        bounds.1,
        told(current, "A"),
        range(ask.input),
    );
    let mut why = say!("{hot:.0} °C hot in air of {ambient} °C, as it turns up to {} into heat", told(worst, "W"));
    if figures.hertz > 0.0 {
        why = say!("{why}; switches at {}", told(figures.hertz, "Hz"));
    }
    let why = say!("{why} ({})", chip.source);
    let (drawing, words) = sketch(chip, why, &plan.bits);
    let mut ready = Ready::new(say!("{} supply", volts(output)), summary, plan.check, drawing, words);
    ready.figures = Some(figures);
    Ok(Worked { chip, figures, ready })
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
            let c = Ceramic::new(chip.at_input.1, (2.0 * volts).clamp(10.0, 50.0)).ok_or((6.0, say!("no capacitor is rated for this")))?;
            let is_input = role.starts_with("In");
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
        if is_up {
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
        let is_calm = |henries: f64| chip.fixed.is_some() || is_up || at(henries, high).swing <= 0.5 * chip.amps;
        let larger = COILS.into_iter().filter(|l| *l >= 0.999 * row.henries && *l <= 1.55 * row.henries);
        let henries = [row.henries].into_iter().chain(larger.clone()).find(|l| is_calm(*l)).or(larger.last()).unwrap_or(row.henries);

        let first = [low, high].map(|v| at(henries, v));
        let highest = first.iter().map(Point::peak).fold(0.0, f64::max);
        let steady = first.iter().map(|p| p.coil).fold(0.0, f64::max);
        if !is_up {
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

        self.at_input(&points, is_up)?;
        self.boost(s.boost);
        let across = if is_up { (Net::In, Net::Switch) } else { (Net::Switch, Net::Out) };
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
        self.check.push(say!(
            "Inductor: take a shielded one that does not saturate at {} A and resists {} at most. That is usual for this size; all figures here count on it.",
            digits(saturates),
            told(ohms, "ohm")
        ));
        self.check.push(say!("At a small load it leaves out pulses to save power. The output then moves by 20 to 50 mV, more slowly."));
        if share > 60.0 && !is_up {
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

    fn at_input(&mut self, points: &[Point; 2], is_up: bool) -> Result<(), No> {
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
        let rms = points.iter().map(|p| if is_up { p.swing / 12f64.sqrt() } else { current * (p.on * (1.0 - p.on)).sqrt() }).fold(0.0, f64::max);
        let why = say!("carries {} of ripple and lets the input move by {}; rated for 1.5 times the input", told(rms / count as f64, "A"), told(moves(count), "V"));
        if !is_up {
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
        let farads = count as f64 * c.left(output);
        let moves = points.iter().map(|p| ripple(chip, p, current, farads, count)).fold(0.0, f64::max);
        (self.figures.ripple, self.figures.at_output) = (moves, farads);
        let why = say!(
            "as many as in the datasheet; {} are left of them at {}, so the output moves by {}",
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
            let kilo = (17700.0 / (hertz / 1000.0)).powf(1.0 / 0.918);
            more.push(("Device:R", (Net::Rate, Net::Ground), format!("{} 1%", text(of_hundred(1000.0 * kilo), "")), word!("Frequency resistor"), say!("makes it switch at {}", text(hertz, "Hz"))));
        }
        if has(Net::Slow) {
            more.push(("Device:C", (Net::Slow, Net::Ground), "10nF 50V X7R".into(), word!("Soft start capacitor"), say!("brings the output up in 2.5 ms, so that the input is not pulled down")));
        }
        for (symbol, between, value, role, why) in more {
            let footprint = if symbol.ends_with('R') { RESISTOR } else { SMALL }.to_owned();
            self.add(Bit { symbol, between, value, footprint, role, why }, SMALL_ROOM, 0.05);
        }
    }
}

/// Two digits, for what a coil has to carry.
fn digits(amps: f64) -> String {
    format!("{amps:.1}")
}
