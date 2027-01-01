//! The switched supplies that stand in a schematic already: what their control loops do, and which parts would make one calm.
//!
//! A supply is seen from its nets: a chip with a pin for a coil, the coil, and the parts at its other end. What the loop needs to
//! know of the chip is in `chips.rs`, in the short table here, or a person reads it off the sheet and types it ([`Told::own`]).

use super::calm::{CALM, Circuit, Curves, Steady};
use super::chips::{CHIPS, Limit, Loop, Net as Of, Way};
use super::control::{Bank, Parts};
use super::power::{Coil, ESL, ESR, FEW_MILLIVOLTS, SIZES, left};
use super::values::text;
use ecad_edit::EditError;
use ecad_say::{Said, say, word};
use ecad_roles::value::number;
use ecad_schematic::{Design, Nets};
use std::collections::{BTreeMap, HashMap};

/// What the data sheet of a chip says of its loop, for one whose amplifier has its parts beside the chip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Own {
    /// Of its amplifier, in amperes for each volt ("error amplifier transconductance").
    pub siemens: f64,
    /// Amperes in the coil for each volt at the end of the amplifier ("COMP to switch current transconductance").
    pub gain: f64,
    /// The current in the coil at which it usually stops ("peak current limit").
    pub stops: f64,
    pub hertz: f64,
    /// Volts at its feedback pin.
    pub reference: f64,
}

/// What a person says about a supply, as the page does not.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Told {
    /// The lowest and the highest input.
    pub input: Option<(f64, f64)>,
    pub amps: Option<f64>,
    pub own: Option<Own>,
}

/// A chip of which only the loop is known. Its frequency goes by the resistor at RT: hertz with 100 kohm.
struct Known {
    name: &'static str,
    siemens: f64,
    gain: f64,
    stops: f64,
    hertz: f64,
    reference: f64,
    input: (f64, f64),
    amps: f64,
}

const fn known(name: &'static str, [siemens, gain, stops]: [f64; 3], hertz: f64, reference: f64, amps: f64) -> Known {
    Known { name, siemens, gain, stops, hertz, reference, input: (4.5, 18.0), amps }
}

/// By their data sheets, all of SG Micro.
const KNOWN: [Known; 4] = [
    known("SGM61184", [1160e-6, 17.0, 14.5], 500e3, 0.6, 8.0),
    known("SGM61163", [1450e-6, 16.0, 11.5], 480e3, 0.6, 6.0),
    known("SGM61164", [1450e-6, 16.0, 11.5], 480e3, 0.8, 6.0),
    known("SGM61130", [1450e-6, 15.0, 7.1], 480e3, 0.8, 4.0),
];

/// The value of a part that is to be changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub reference: String,
    pub from: String,
    pub to: String,
    /// What it is for.
    pub role: &'static str,
}

/// A switched supply on a page.
#[derive(Clone, Debug)]
pub struct Looked {
    /// Of its chip.
    pub reference: String,
    pub chip: String,
    /// The net that it makes.
    pub net: String,
    pub circuit: Circuit,
    pub steady: Steady,
    pub curves: Option<Curves>,
    /// What is counted with, and where it is from.
    pub counts: Vec<Said>,
    /// What to look at.
    pub check: Vec<Said>,
    /// What makes it calm, and what its loop does then. Empty if it is calm, or if nothing here would help.
    pub changes: Vec<Change>,
    pub then: Option<(Steady, Curves)>,
}

const SWITCH: &[&str] = &["SW", "LX", "PH", "SW1", "LX1", "L1", "PHASE", "SWITCH", "VSW", "L"];
const SWITCH_2: &[&str] = &["SW2", "LX2", "L2"];
const FEEDBACK: &[&str] = &["FB", "VFB", "VSENSE", "ADJ", "FEEDBACK", "FBX", "INV"];
const COMPARE: &[&str] = &["COMP", "ITH", "VC", "EAOUT", "COMP/EN"];
const INPUT: &[&str] = &["VIN", "PVIN", "IN", "VCC", "VDD", "VINA", "AVIN", "VIN1", "PVCC", "V+"];
const GROUND: &[&str] = &["GND", "PGND", "AGND", "VSS", "EP", "GNDA", "GND1"];
const RATE: &[&str] = &["RT", "RT/CLK", "FSW", "ROSC", "RT/SYNC", "FREQ"];

/// `VIN_2` and `VIN` are the same.
fn is_one_of(pin: &str, names: &[&str]) -> bool {
    let pin = pin.trim_matches(['~', '{', '}', ' ']).to_ascii_uppercase();
    names.contains(&pin.split('_').next().unwrap_or(&pin)) || names.contains(&pin.as_str())
}

struct Piece {
    /// Index among the parts of the design.
    part: usize,
    ends: [usize; 2],
    value: f64,
}

struct Page<'a> {
    design: &'a Design,
    nets: &'a Nets,
    /// The nets of the pins of a part, by its reference.
    pins: BTreeMap<&'a str, Vec<(&'a str, &'a str, usize)>>,
    pieces: Vec<Piece>,
}

impl<'a> Page<'a> {
    fn new(design: &'a Design, nets: &'a Nets) -> Page<'a> {
        let mut pins: BTreeMap<&str, Vec<(&str, &str, usize)>> = BTreeMap::new();
        for (i, net) in nets.all.iter().enumerate() {
            for n in &net.nodes {
                pins.entry(&n.reference).or_default().push((&n.pin, &n.name, i));
            }
        }
        let first: HashMap<&str, usize> = design.parts.iter().enumerate().rev().map(|(i, p)| (p.reference.as_str(), i)).collect();
        let piece = |(reference, pins): (&&str, &Vec<(&str, &str, usize)>)| {
            let [a, b] = pins[..] else { return None };
            let part = *first.get(reference)?;
            let is_passive = matches!(letters(reference), "R" | "C" | "L");
            // One that is not put on the board does nothing.
            let is_there = !design.symbol(&design.parts[part]).dnp;
            let value = number(&design.parts[part].value).filter(|v| *v > 0.0 && is_passive && is_there)?;
            Some(Piece { part, ends: [a.2, b.2], value })
        };
        let pieces = pins.iter().filter_map(piece).collect();
        Page { design, nets, pins, pieces }
    }

    fn reference(&self, p: &Piece) -> &'a str {
        &self.design.parts[p.part].reference
    }

    /// Of one kind and between these two.
    fn between(&self, kind: &'a str, a: usize, b: usize) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().filter(move |p| letters(self.reference(p)) == kind && (p.ends == [a, b] || p.ends == [b, a]))
    }

    /// Of one kind at this net, with the net at the other end.
    fn at(&self, kind: &'a str, net: usize) -> impl Iterator<Item = (&Piece, usize)> {
        let far = move |p: &Piece| if p.ends[0] == net { Some(p.ends[1]) } else { (p.ends[1] == net).then_some(p.ends[0]) };
        self.pieces.iter().filter(move |p| letters(self.reference(p)) == kind).filter_map(move |p| Some((p, far(p)?)))
    }

    fn footprint(&self, p: &Piece) -> &str {
        let symbol = self.design.symbol(&self.design.parts[p.part]);
        symbol.fields.iter().find(|f| f.name == "Footprint").map_or("", |f| &f.value)
    }

    fn is_polar(&self, p: &Piece) -> bool {
        self.design.symbol(&self.design.parts[p.part]).lib_id.contains("Polarized") || self.footprint(p).contains(":CP_")
    }

    /// What this capacitor has at so many volts, for a wave of a few millivolts. Says if it had to guess.
    fn bank(&self, p: &Piece, volts: f64, counts: &mut Vec<Said>) -> Bank {
        if self.is_polar(p) {
            // As those with a liquid inside usually have it. Its own sheet knows better.
            let ohms = (30e-6 / p.value).clamp(0.01, 1.0);
            let own = [self.design.parts[p.part].value.as_str(), self.footprint(p)].concat();
            let told = own.split_whitespace().find_map(|w| w.strip_suffix("mohm").or(w.strip_suffix("mΩ")).and_then(|w| w.parse::<f64>().ok()));
            let ohms = told.map_or(ohms, |m| m / 1000.0);
            if told.is_none() {
                counts.push(say!("{} with {:.0} mohm, a guess for one that is not ceramic; write it behind the value, as 20mohm", self.reference(p), 1e3 * ohms));
            }
            return Bank { count: 1, farads: p.value, ohms, henries: 5e-9 };
        }
        let size = SIZES.iter().find(|s| self.footprint(p).contains(&s.0[2..6])).unwrap_or(&SIZES[2]);
        Bank { count: 1, farads: FEW_MILLIVOLTS * left(p.value, size.1, volts), ohms: ESR, henries: ESL }
    }
}

/// `C` of `C12`.
fn letters(reference: &str) -> &str {
    &reference[..reference.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(reference.len())]
}

/// What a net is called at its end, without the page.
fn short(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// The voltage in the name of a net: `+12V`, `5V0`, `+3V3`, `VBUS`.
fn volts_of(name: &str) -> Option<f64> {
    let name = short(name).to_ascii_uppercase();
    if name.contains("VBUS") || name.contains("USB") {
        return Some(5.0);
    }
    let word = name.trim_start_matches(['+', 'V']).split(['_', '-', ' ']).next()?;
    let end = word.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    let rest = word[end..].strip_prefix('V')?;
    let whole: f64 = word[..end].parse().ok()?;
    match rest.parse::<u32>() {
        Ok(part) => Some(whole + f64::from(part) / 10f64.powi(rest.len() as i32)),
        Err(_) => rest.is_empty().then_some(whole),
    }
}

/// All switched supplies whose chip and coil are found, with what is told of each by the reference of its chip.
pub fn look(design: &Design, nets: &Nets, told: &dyn Fn(&str) -> Told) -> Vec<Looked> {
    let page = Page::new(design, nets);
    page.pins.iter().filter(|(_, pins)| pins.len() > 3).filter_map(|(reference, _)| page.supply(reference, &told(reference))).collect()
}

impl Page<'_> {
    fn supply(&self, reference: &str, told: &Told) -> Option<Looked> {
        let part = self.design.parts.iter().find(|p| p.reference == reference)?;
        let symbol = self.design.symbol(part);
        let name = part.value.to_ascii_uppercase();
        let lib = symbol.lib_id.rsplit(':').next().unwrap_or("").to_ascii_uppercase();
        let is_called = |own: &str| name.starts_with(own) || lib.starts_with(own);
        let chip = CHIPS.iter().find(|c| c.switches.is_some() && is_called(c.name.trim_end_matches("-ADJ")));
        let known = KNOWN.iter().find(|k| is_called(k.name));
        // The pins of a known chip by their numbers, of others by their names.
        let pins = &self.pins[reference];
        let net = |of: Of, names: &[&str]| {
            let numbers = |c: &super::chips::Chip| c.pins.iter().filter(|p| p.net == of).flat_map(|p| p.numbers).copied().collect::<Vec<_>>();
            let by_number = chip.map(numbers).unwrap_or_default();
            pins.iter().find(|p| if by_number.is_empty() { is_one_of(p.1, names) } else { by_number.contains(&p.0) }).map(|p| p.2)
        };
        let (switch, ground, input) = (net(Of::Switch, SWITCH)?, net(Of::Ground, GROUND)?, net(Of::In, INPUT)?);
        let feedback = net(Of::Feedback, FEEDBACK)?;
        let (coil, far) = self.at("L", switch).find(|(_, far)| *far != ground)?;
        // Of a known chip that has none, a pin with this name is something else.
        let compare = net(Of::Compare, COMPARE).filter(|c| *c != ground);
        let second = net(Of::Switch2, SWITCH_2).filter(|s| *s == far);
        // The output is where the upper resistor of the divider leads, or the feedback pin itself.
        let is_other = |n: usize| n != ground && Some(n) != compare && n != switch;
        let upper = self.at("R", feedback).find(|(_, n)| is_other(*n) && (*n == far || far == input || second.is_some()));
        let output = match upper {
            Some((_, n)) => n,
            None if far != input && second.is_none() => far,
            None => feedback,
        };
        let way = match (second, far == input) {
            (Some(_), _) => Way::Both,
            (_, true) => Way::Up,
            _ => Way::Down,
        };
        let lower = self.between("R", feedback, ground).next();

        let (mut counts, mut check) = (Vec::new(), Vec::new());
        let own = told.own;
        let reference_volts = own.map(|o| o.reference).or(chip.map(|c| c.feedback.1)).or(known.map(|k| k.reference));
        let by_divider = match (upper, lower, reference_volts) {
            (Some((u, _)), Some(l), Some(v)) => Some(v * (1.0 + u.value / l.value)),
            (None, None, _) => chip.and_then(|c| c.fixed),
            _ => None,
        };
        let volts = by_divider.or_else(|| volts_of(&self.nets.all[output].name))?;
        let sheet = chip.map(|c| (c.input, c.amps)).or(known.map(|k| (k.input, k.amps)));
        let amps = told.amps.or(sheet.map(|s| s.1)).or(own.map(|o| 0.6 * o.stops)).unwrap_or(1.0);
        if told.amps.is_none() {
            counts.push(say!("{} at the output, {}", super::supply::told(amps, "A"), if sheet.is_some() { say!("all that the chip gives") } else { say!("a guess") }));
        }
        let by_name = volts_of(&self.nets.all[input].name).map(|v| (v, v));
        let range = told.input.or(by_name).unwrap_or_else(|| {
            let (low, high) = sheet.map_or((volts, 4.0 * volts), |s| s.0);
            match way {
                Way::Up => (low.max(0.5 * volts), (0.9 * volts).min(high)),
                Way::Both => (low, high),
                _ => (low.max(1.2 * volts).min(high), high),
            }
        });
        if told.input.is_none() {
            let from = if by_name.is_some() { say!("by the name of its net") } else { say!("as its chip allows, since the page does not say it") };
            counts.push(say!("{} at the input, {from}", super::supply::range(range)));
        }
        let rate = net(Of::Rate, RATE).and_then(|r| self.between("R", r, ground).next()).map(|r| r.value);
        let hertz = own.map(|o| o.hertz).or_else(|| {
            let of = |hertz: f64, ohms: f64| rate.filter(|_| ohms > 0.0).map_or(hertz, |r| hertz * ohms / r);
            chip.and_then(|c| Some(of(c.switches.as_ref()?.hertz, c.rate))).or(known.map(|k| of(k.hertz, 100e3)))
        });
        let control = match (own, chip.and_then(|c| c.switches.as_ref()), known) {
            (Some(o), _, _) => Loop::Open { siemens: o.siemens, most: 3000.0, gain: o.gain, stops: o.stops },
            (_, Some(s), _) => s.control,
            (_, _, Some(k)) => Loop::Open { siemens: k.siemens, most: 10e3, gain: k.gain, stops: k.stops },
            _ => Loop::Silent,
        };
        let banks: Vec<Bank> = self.between("C", output, ground).map(|p| self.bank(p, volts, &mut counts)).collect();
        // Each kind once, as its count goes into the loop.
        let mut some: Vec<Bank> = Vec::new();
        for b in banks {
            match some.iter_mut().find(|s| Bank { count: 1, ..**s } == b) {
                Some(s) => s.count += 1,
                None => some.push(b),
            }
        }
        if some.is_empty() {
            check.push(say!("There is no capacitor from {} to ground.", short(&self.nets.all[output].name).to_owned()));
        }

        // The parts of the amplifier: a resistor and a capacitor in series to ground, and a small one beside both.
        let chain = compare.and_then(|c| {
            let of = |(r, middle): (&Piece, usize)| self.between("C", middle, ground).next().map(|h| (r.part, r.value, h.part, h.value));
            // Either of the two can be the upper one.
            let turned = |(h, middle): (&Piece, usize)| self.between("R", middle, ground).next().map(|r| (r.part, r.value, h.part, h.value));
            self.at("R", c).filter(|(_, m)| *m != ground).find_map(of).or_else(|| self.at("C", c).filter(|(_, m)| *m != ground).find_map(turned))
        });
        let small = compare.and_then(|c| self.between("C", c, ground).next());
        let forward = self.between("C", feedback, output).next();
        let parts = Parts {
            upper: upper.map_or(0.0, |u| u.0.value),
            lower: lower.map_or(0.0, |l| l.value),
            forward: (forward.map_or(0.0, |f| f.value), 0.0),
            ohms: chain.map_or(0.0, |c| c.1),
            farads: chain.map_or(0.0, |c| c.3),
            small: small.map_or(0.0, |s| s.value),
        };
        let resists = chip.and_then(|c| c.switches.as_ref()).map_or(0.02, |s| if way == Way::Up { s.lower } else { s.upper });
        let circuit = Circuit {
            way,
            control,
            hertz: hertz.unwrap_or(500e3),
            input: range,
            output: volts,
            amps,
            henries: coil.value,
            ohms: Coil::usual_ohms(coil.value) + resists,
            banks: some,
            parts,
        };
        if circuit.banks.is_empty() || circuit.henries <= 0.0 {
            return Some(self.silent(reference, part.value.clone(), output, circuit, counts, check));
        }
        let is_open = matches!(control, Loop::Open { .. });
        if is_open && chain.is_none() {
            check.push(say!("The resistor and the capacitor from its amplifier to ground are missing, or not found."));
            return Some(self.silent(reference, part.value.clone(), output, circuit, counts, check));
        }
        if !is_open && chip.is_none() {
            check.push(match compare {
                Some(_) => say!("What its data sheet says of the loop is not known here. Type it in: the transconductance of the amplifier, that from COMP to \
                            the current, the peak current limit, the frequency and the feedback voltage."),
                None => say!("Its control loop is in the chip, and nothing is known here of it."),
            });
        }
        if let Some(chip) = chip.filter(|_| !is_open) {
            self.like_sheet(chip, &circuit, coil, &mut check);
        }
        if way == Way::Both || is_open && chip.is_none() && known.is_none() && own.is_none() {
            return Some(self.silent(reference, part.value.clone(), output, circuit, counts, check));
        }
        let steady = circuit.steady();
        let curves = circuit.curves();
        let (mut changes, mut then) = (Vec::new(), None);
        if steady.is_calm() == Some(false) {
            let better = circuit.calmed([small.is_some(), forward.is_some()]).map(|parts| Circuit { parts, ..circuit.clone() });
            let gains = |c: &Circuit| matches!((c.steady(), steady), (Steady::Known { least: a, .. }, Steady::Known { least: b, .. }) if a > b + 3.0);
            if let (Some(better), Some((r, _, h, _))) = (better.filter(gains), chain) {
                let mut change = |part: usize, was: f64, value: f64, unit: &str, role: &'static str| {
                    let p = &self.design.parts[part];
                    if value > 0.0 && (value / was - 1.0).abs() > 0.005 {
                        changes.push(Change { reference: p.reference.clone(), from: p.value.clone(), to: renewed(&p.value, value, unit), role });
                    }
                };
                change(r, parts.ohms, better.parts.ohms, "", word!("Loop resistor"));
                change(h, parts.farads, better.parts.farads, "F", word!("Loop capacitor"));
                if let Some(s) = small {
                    change(s.part, parts.small, better.parts.small, "F", word!("Loop filter capacitor"));
                }
                if let Some(f) = forward {
                    change(f.part, parts.forward.0, better.parts.forward.0, "F", word!("Feed-forward capacitor"));
                }
                let now = better.steady();
                if now.is_calm() == Some(false) {
                    check.push(say!("These parts help, but it is not calm yet: it needs more capacitors at its output."));
                }
                then = better.curves().map(|c| (now, c));
            } else {
                check.push(say!("Other parts at its amplifier would not help: it needs more capacitors at its output, or a smaller coil."));
            }
        }
        Some(Looked {
            reference: reference.to_owned(),
            chip: part.value.clone(),
            net: short(&self.nets.all[output].name).to_owned(),
            circuit,
            steady,
            curves,
            counts,
            check,
            changes,
            then,
        })
    }

    fn silent(&self, reference: &str, chip: String, output: usize, circuit: Circuit, counts: Vec<Said>, check: Vec<Said>) -> Looked {
        let net = short(&self.nets.all[output].name).to_owned();
        Looked { reference: reference.to_owned(), chip, net, circuit, steady: Steady::Silent, curves: None, counts, check, changes: Vec::new(), then: None }
    }

    /// A loop in the chip was made for the coil and capacitors of the sheet.
    fn like_sheet(&self, chip: &super::chips::Chip, c: &Circuit, coil: &Piece, check: &mut Vec<Said>) {
        let Some(row) = chip.rows.iter().find(|r| c.output <= 1.05 * r.volts).or(chip.rows.last()) else { return };
        let (count, each) = row.out;
        let wanted = FEW_MILLIVOLTS * count as f64 * left(each, SIZES[2].1, c.output);
        let has: f64 = c.banks.iter().map(|b| b.count as f64 * b.farads).sum();
        let sheet = say!("The loop in the chip was made for what its data sheet shows, {} and {count} x {}", super::supply::told(row.henries, "H"), super::supply::told(each, "F"));
        if has < 0.6 * wanted {
            check.push(say!("{sheet}. The capacitors here have {:.0}% of that: it can swing. Add some.", 100.0 * has / wanted));
        }
        if !(0.55..=1.9).contains(&(coil.value / row.henries)) {
            check.push(say!("{sheet}. {} has {}: take one near that.", self.reference(coil), super::supply::told(coil.value, "H")));
        }
        if let Some(Limit::Peak(most)) = chip.switches.as_ref().map(|s| s.limit).filter(|_| c.amps > chip.amps) {
            check.push(say!("It gives {} at most and stops at {most} A in the coil.", super::supply::told(chip.amps, "A")));
        }
    }
}

/// The new value, with all words that stood behind the old one: `10k 1%` becomes `4.7k 1%`.
fn renewed(old: &str, value: f64, unit: &str) -> String {
    let (first, rest) = old.split_once(' ').map_or((old, String::new()), |(a, b)| (a, format!(" {b}")));
    let unit = if unit.is_empty() || first.ends_with(unit) { unit } else { "" };
    format!("{}{rest}", text(value, unit))
}

/// Gives the parts their new values, in one step to undo.
pub fn make_calm(design: &mut Design, looked: &Looked) -> Result<(), EditError> {
    let nodes: Vec<_> = looked.changes.iter().flat_map(|c| {
        let own = design.parts.iter().filter(|p| p.reference == c.reference);
        own.map(|p| (design.sheets[p.sheet].page, design.symbol(p).node, c.to.clone())).collect::<Vec<_>>()
    }).collect();
    design.edit_all(word!("Make the supply calm"), |all| {
        for (page, node, value) in &nodes {
            all.page(*page).set_field(*node, "Value", value)?;
        }
        Ok(())
    })
}

impl Looked {
    /// What is known of its loop, in a sentence.
    pub fn says(&self) -> Said {
        match self.steady {
            Steady::Known { usual, least } => {
                let word = if least >= CALM { say!("Calm") } else if least >= super::calm::SWINGS { say!("Not calm") } else if least > 0.0 { say!("It can swing") } else { say!("It swings") };
                say!("{word}: it crosses at {} with a margin of {:.0}°, and {least:.0}° at worst", super::supply::told(usual.crossing.round(), "Hz"), usual.degrees)
            }
            Steady::Crossing(hertz) => say!("It crosses at about {}; its data sheet does not say the margin", super::supply::told((hertz / 100.0).round() * 100.0, "Hz")),
            Steady::Silent => say!("Its margin is not known"),
            Steady::Linear => say!("Nothing switches"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_nets_tell_volts() {
        for (name, volts) in [("+12V", 12.0), ("/Power/+3V3", 3.3), ("5V0", 5.0), ("V24V", 24.0), ("+1V25", 1.25), ("VBUS", 5.0), ("+3.3V", 3.3)] {
            assert_eq!(volts_of(name), Some(volts), "{name}");
        }
        for name in ["VIN", "SW", "Net-(U1-FB)", "+BATT", "12"] {
            assert_eq!(volts_of(name), None, "{name}");
        }
    }

    #[test]
    fn a_new_value_keeps_its_words() {
        assert_eq!(renewed("10k 1%", 4750.0, ""), "4.75k 1%");
        assert_eq!(renewed("4n7", 10e-9, "F"), "10n");
        assert_eq!(renewed("4.7nF 50V X7R", 10e-9, "F"), "10nF 50V X7R");
    }
}
