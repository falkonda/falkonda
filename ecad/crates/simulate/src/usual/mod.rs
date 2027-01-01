//! Usual models for parts that nobody gave one, so that a circuit can be tried out without any setup. KiCad
//! leaves such parts out. Who asks for these is told which parts got one.

mod fitted;
mod logic;
mod package;
mod power;

use crate::fields::{DEVICE, LIBRARY, NAME, PARAMS, PINS, SUBTYPE, UNITS};
use ecad_roles::amps::{self, Amplifier};
use ecad_roles::names::{ZENER, has, is_schottky, light, zener_volts};
use ecad_library::Facts;
use ecad_library::facts::{FIELD, facts_of};
use ecad_roles::value;
use ecad_schematic::{Design, LibPin, LibSymbol, PinKind};
use std::borrow::Cow;

/// A model for a part, and what it is in words.
pub(crate) struct StandIn {
    pub fields: Vec<(&'static str, String)>,
    pub says: String,
}

/// The libraries that are made here have names that start with this.
pub(crate) const MADE: &str = "falkonda/";

/// How a common silicon diode, a Schottky diode and a Zener diode conduct. The simulation of boards has the same.
const SILICON: &str = "is=4n n=1.8 rs=0.05";
const SCHOTTKY: &str = "is=1u n=1.05 rs=0.05";
const BIPOLAR: &str = "is=1e-14 bf=200 vaf=100 rb=10 rc=0.2";

/// What the name and the description of a part say, in capitals.
struct About {
    /// The symbol and the value.
    name: String,
    /// The description too.
    all: String,
    value: String,
    reference: String,
    /// What its data sheet says in numbers.
    facts: Option<Cow<'static, Facts>>,
}

impl About {
    /// Whether one of these is a word of the text, not only a part of one.
    fn is_called(&self, words: &[&str]) -> bool {
        self.all.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| words.contains(&w))
    }

    /// Whether the first of two is meant. What the symbol says goes before its description.
    fn is_first(&self, a: &[&str], b: &[&str], lists: [&[&str]; 2]) -> Option<bool> {
        let of = |text: &str, a: &[&str], b: &[&str]| match (has(text, a), has(text, b)) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        };
        of(&self.name, a, b).or_else(|| of(&self.all, a, b)).or_else(|| {
            // The lists have starts of names, and one that says more goes first.
            match (has(&self.name, lists[0]), has(&self.name, lists[1])) {
                (true, _) => Some(true),
                (_, true) => Some(false),
                _ => None,
            }
        })
    }
}

fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-')).collect::<String>().to_uppercase()
}

fn number_of(pins: &[&LibPin], names: &[&str]) -> Option<String> {
    pins.iter().find(|p| names.contains(&&*plain(&p.name))).map(|p| p.number.clone())
}

fn told(pins: &[(&str, &str)]) -> String {
    let all: Vec<String> = pins.iter().map(|(name, number)| format!("{number}={name}")).collect();
    all.join(" ")
}

/// A model for a part, if it is of a kind that has a usual one.
pub(crate) fn of(design: &Design, part: usize) -> Option<StandIn> {
    let part = &design.parts[part];
    let symbol = design.symbol(part);
    let lib = design.page(part.sheet).lib(symbol)?;
    let own: Vec<&LibPin> = design.pins(part).map(|p| p.pin).collect();
    let others = design.parts.iter().filter(|p| p.reference == part.reference);
    let is_drawn = |number: &str| others.clone().any(|p| design.pins(p).any(|pin| pin.pin.number == number));
    of_symbol(&symbol.lib_id, lib, [&part.reference, &part.value], symbol.field(FIELD), own, &is_drawn)
}

/// The same for a symbol of a library. `own` are the pins of the unit, and `is_drawn` says whether a pin of the
/// package is on any page.
fn of_symbol(
    id: &str,
    lib: &LibSymbol,
    [reference, value]: [&str; 2],
    figures: Option<&str>,
    mut own: Vec<&LibPin>,
    is_drawn: &dyn Fn(&str) -> bool,
) -> Option<StandIn> {
    own.retain(|p| p.kind != PinKind::NoConnect);
    let name = format!("{id} {value}").to_uppercase();
    let about = About {
        all: format!("{name} {} {}", lib.description, lib.keywords).to_uppercase(),
        value: value.to_uppercase(),
        reference: reference.to_uppercase(),
        // Its own number goes before what the symbol is called.
        facts: facts_of(figures, value).or_else(|| facts_of(None, id.rsplit(':').next().unwrap_or(id))),
        name,
    };
    let is_whole = lib.units <= 1;
    let whole = || {
        power::supply(&about, &own)
            .or_else(|| diode(&about, &own))
            .or_else(|| two_pins(&about, &own))
            .or_else(|| potentiometer(&about, &own))
    };
    // What sits in one package together is one model, whatever unit is asked.
    let together = package::drivers(&about, lib)
        .or_else(|| package::diodes(&about, lib))
        .or_else(|| package::transistors(&about, lib))
        .or_else(|| package::resistors(&about, lib))
        .or_else(|| logic::logic(&about, lib, is_drawn));
    if together.is_some() {
        return together;
    }
    amplifier(&about, &own, is_whole).or_else(|| is_whole.then(whole)?)
}

/// The usual model of a symbol.
#[derive(Clone, Debug)]
pub struct Usual {
    /// What it is, in words.
    pub says: String,
    /// The subcircuit if it is one, which has its own lines.
    pub subcircuit: Option<String>,
    /// Its pins, as `number=name of the pin in the model`.
    pub pins: String,
}

/// The usual model of a symbol of a library. None if it has none.
pub fn usual(id: &str, lib: &LibSymbol) -> Option<Usual> {
    let value = id.rsplit(':').next()?;
    let unit = |unit: u32| lib.pins.iter().filter(move |p| p.unit == 0 || p.unit == unit).filter(|p| p.body <= 1);
    let own = (1..=lib.units.max(1)).find_map(|u| of_symbol(id, lib, [&lib.reference, value], None, unit(u).collect(), &|_| true))?;
    let made = own.fields.iter().find(|f| f.0 == LIBRARY).and_then(|f| f.1.strip_prefix(MADE));
    let pins = own.fields.iter().find(|f| f.0 == PINS).map(|f| f.1.clone()).unwrap_or_default();
    Some(Usual { subcircuit: made.and_then(library), says: own.says, pins })
}

fn device(device: &str, subtype: &str, pins: String, params: String, says: String) -> StandIn {
    let mut fields = vec![(DEVICE, device.to_owned()), (PINS, pins), (PARAMS, params)];
    if !subtype.is_empty() {
        fields.push((SUBTYPE, subtype.to_owned()));
    }
    StandIn { fields, says }
}

fn diode(about: &About, pins: &[&LibPin]) -> Option<StandIn> {
    let [_, _] = pins else { return None };
    let anode = number_of(pins, &["A", "ANODE", "+"])?;
    let cathode = number_of(pins, &["K", "C", "CATHODE", "KATHODE", "-"])?;
    let is_light = about.is_called(&["LED", "LEDS", "EMITTING"]) || about.name.contains(":LED");
    let is_diode = is_light || about.reference.starts_with('D') || has(&about.all, &["DIODE", "SCHOTTKY", "ZENER"]);
    // One that only guards against surges conducts nothing in normal use.
    if !is_diode || about.is_called(&["TVS", "SURGE", "ESD"]) {
        return None;
    }
    let (params, says) = if is_light {
        let (volts, _) = light(&format!("{} {}", about.name, about.all));
        // Two times the voltage of heat, and 5 ohms.
        let start = 0.01 / ((volts - 0.05) / 0.0517).exp();
        (format!("is={start:e} n=2 rs=5"), format!("a common LED of {volts} V"))
    } else if has(&about.name, &ZENER) || about.all.contains("ZENER") {
        let volts = zener_volts(&about.value).or_else(|| zener_volts(&about.all))?;
        (format!("is=4n n=1.8 rs=1 bv={volts} ibv=5m"), format!("a common diode that holds {volts} V"))
    } else if is_schottky(&about.name) || about.all.contains("SCHOTTKY") {
        (SCHOTTKY.to_owned(), "a common Schottky diode".to_owned())
    } else {
        (SILICON.to_owned(), "a common silicon diode".to_owned())
    };
    Some(device("D", "", told(&[("A", &anode), ("K", &cathode)]), params, says))
}

/// The name of a model as SPICE takes it.
fn called(name: &str) -> String {
    name.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
}

fn made(name: &str, pins: String, says: String) -> StandIn {
    let fields = vec![(LIBRARY, format!("{MADE}{name}")), (NAME, called(name)), (PINS, pins)];
    StandIn { fields, says }
}

/// Operational amplifiers and comparators, whose units each have one. The supply can be a unit of its own.
fn amplifier(about: &About, pins: &[&LibPin], is_whole: bool) -> Option<StandIn> {
    let known = amps::AMPLIFIERS.iter().filter(|a| about.name.contains(a.0)).max_by_key(|a| a.0.len());
    let is_comparator = about.all.contains("COMPARATOR");
    let is_amplifier = has(&about.all, &["OPERATIONAL", "OPAMP", "OP AMP", "OP-AMP"]) || known.is_some();
    if !is_comparator && !is_amplifier {
        return None;
    }
    let of = |names: &[&str]| number_of(pins, names);
    let high = of(&["V+", "VCC", "VDD", "VS+", "+VS", "VCC+", "VDD+", "VS"]);
    let low = of(&["V-", "VEE", "VSS", "GND", "VS-", "-VS", "VCC-", "VSS-"]);
    let output = pins.iter().find(|p| matches!(p.kind, PinKind::Output | PinKind::OpenCollector));
    let plus = of(&["+", "IN+", "+IN", "INP", "VIN+", "+INPUT"]);
    let minus = of(&["-", "IN-", "-IN", "INN", "INM", "VIN-", "-INPUT"]);
    let ends = [("plus", plus), ("minus", minus), ("out", output.map(|p| p.number.clone())), ("high", high), ("low", low)];
    let there: Vec<(&str, &str)> = ends.iter().filter_map(|(n, p)| Some((*n, p.as_deref()?))).collect();
    if is_whole && there.len() < 5 || there.is_empty() {
        return None;
    }
    let is_open = output.is_some_and(|p| p.kind == PinKind::OpenCollector) || about.all.contains("OPEN COLLECTOR");
    let pins = told(&there);
    let mut out = match (is_comparator, known) {
        (true, _) if is_open || has(&about.name, &["LM393", "LM339", "LM311", "LM2903", "LM2901"]) => {
            made("comparator/open", pins, "a common comparator with an open output".to_owned())
        }
        (true, _) => made("comparator/driven", pins, "a common comparator".to_owned()),
        (_, Some((name, own))) => {
            let says = format!("an operational amplifier of {} MHz, as the data sheet of {name} says", own.speed / 1e6);
            made(&format!("amplifier/{name}"), pins, says)
        }
        _ => made("amplifier/usual", pins, "a common operational amplifier of 1 MHz".to_owned()),
    };
    if !is_whole {
        out.fields.push((UNITS, "mode=repeat shared=high,low".to_owned()));
    }
    Some(out)
}

/// Parts that pass current from one pin to the other, but have letters that SPICE knows nothing of.
fn two_pins(about: &About, pins: &[&LibPin]) -> Option<StandIn> {
    let [a, b] = pins else { return None };
    if about.is_called(&["BATTERY", "CELL"]) || about.reference.starts_with("BT") {
        let plus = number_of(pins, &["+"]).unwrap_or(a.number.clone());
        let minus = if plus == a.number { &b.number } else { &a.number };
        let (volts, ohms) = battery(&about.value)?;
        let says = format!("a battery of {volts} V with {ohms} Ω inside");
        return Some(made(&format!("battery/{volts}/{ohms}"), told(&[("plus", &plus), ("minus", minus)]), says));
    }
    let resistor = |ohms: f64, says: String| {
        device("R", "", told(&[("+", &a.number), ("-", &b.number)]), format!("r={ohms}"), says)
    };
    if about.is_called(&["FUSE", "POLYFUSE"]) {
        return Some(resistor(0.05, "a fuse that is whole, of 50 mΩ".to_owned()));
    }
    if has(&about.all, &["FERRITE BEAD", "FERRITEBEAD"]) {
        return Some(resistor(0.1, "a ferrite bead of 0.1 Ω, without what it does to noise".to_owned()));
    }
    if about.is_called(&["THERMISTOR", "NTC", "PTC"]) {
        let ohms = value::number(&about.value).filter(|v| *v > 0.0)?;
        return Some(resistor(ohms, format!("a resistor of {ohms} Ω, as it is at 25 °C")));
    }
    let by_light = BY_LIGHT.iter().find(|l| about.value.strip_prefix("GL").is_some_and(|v| v.starts_with(l.0)));
    if by_light.is_some() || about.is_called(&["LDR", "PHOTORESISTOR"]) || about.all.contains("LIGHT DEPENDENT") {
        let ohms = by_light.map(|l| l.1).or(value::number(&about.value).filter(|v| *v > 0.0)).unwrap_or(15e3);
        return Some(resistor(ohms, format!("a resistor of {} kΩ, as it is in dim light of ten lux", ohms / 1e3)));
    }
    None
}

/// The voltage of a battery and the resistance inside of a fresh one, by its usual name or the voltage that its
/// value says. One that says nothing is taken for a lithium cell, as when a board is simulated.
fn battery(value: &str) -> Option<(f64, f64)> {
    const KINDS: [(&[&str], f64, f64); 9] = [
        (&["CR123", "CR2"], 3.0, 0.3),
        (&["CR", "ML", "VL", "BR"], 3.0, 12.0),
        (&["LR44", "AG13", "SR44", "LR41"], 1.5, 5.0),
        (&["6LR61", "PP3", "9V"], 9.0, 1.7),
        (&["LR6", "LR03", "AAA", "AA", "MIGNON", "ALKALI"], 1.5, 0.15),
        (&["LIFEPO"], 3.2, 0.05),
        (&["NIMH", "NICD"], 1.2, 0.05),
        (&["LIPO", "LI-PO", "LI-ION", "LIION", "18650", "21700", "14500", "16340", "LP"], 3.7, 0.05),
        (&["BATTERY", "CELL"], 3.7, 0.05),
    ];
    // `2xAA` are two in a row.
    let several = value.split_once('X').and_then(|(n, rest)| Some((n.trim().parse::<u32>().ok()?, rest.trim())));
    let (count, value) = several.filter(|s| (1..=24).contains(&s.0)).unwrap_or((1, value));
    let count = f64::from(count);
    // `CR20…` are flat cells, and a `CR2` is a thick one.
    let is_flat = value.starts_with("CR2") && value.as_bytes().get(3).is_some_and(u8::is_ascii_digit);
    let kinds = KINDS.iter().filter(|k| !(is_flat && k.1 == 3.0 && k.2 < 1.0 && !value.starts_with("CR123")));
    let named = kinds.clone().find(|k| k.0.iter().any(|n| value.split_whitespace().any(|w| w.starts_with(n))));
    let volts = value::number(value).filter(|v| *v > 0.0 && *v < 1000.0);
    match (named, volts) {
        (Some(k), _) => Some((count * k.1, count * k.2)),
        (None, Some(v)) => Some((v, 0.05)),
        _ => None,
    }
}

/// Light dependent resistors in dim light, ten lux, from the middle of what their data sheet allows.
const BY_LIGHT: [(&str, f64); 6] =
    [("5506", 3.5e3), ("5516", 7.5e3), ("5528", 15e3), ("5537", 25e3), ("5539", 75e3), ("5549", 150e3)];

fn potentiometer(about: &About, pins: &[&LibPin]) -> Option<StandIn> {
    let [_, _, _] = pins else { return None };
    if !about.is_called(&["POT", "POTENTIOMETER", "TRIMMER", "TRIMPOT"]) && !about.reference.starts_with("RV") {
        return None;
    }
    let ohms = value::number(&about.value).filter(|v| *v > 0.0)?;
    let wiper = pins.iter().find(|p| matches!(&*plain(&p.name), "W" | "WIPER")).or(pins.iter().find(|p| p.number == "2"))?;
    let mut ends = pins.iter().filter(|p| p.number != wiper.number);
    let (a, b) = (ends.next()?, ends.next()?);
    let pins = told(&[("a", &a.number), ("wiper", &wiper.number), ("b", &b.number)]);
    Some(made(&format!("potentiometer/{ohms}"), pins, format!("{} set to the middle", about.value)))
}

/// The file with the models that symbols of KiCad's call built in.
pub(crate) const KICADS: &str = "Simulation_SPICE.sp";

/// A library that is made here, by its name behind [`MADE`].
pub(crate) fn library(name: &str) -> Option<String> {
    if name == KICADS {
        return Some(include_str!("built_in.sp").to_owned());
    }
    let words: Vec<&str> = name.split('/').collect();
    let called = called(name);
    let (pins, body) = match words[..] {
        ["amplifier", kind] => {
            let known = amps::AMPLIFIERS.iter().find(|a| a.0 == kind).map(|a| a.1);
            let own: Amplifier = known.unwrap_or(amps::USUAL);
            let mut body = String::new();
            own.write("", ["plus", "minus", "out", "high", "low"], &mut body);
            ("plus minus out high low", body)
        }
        ["comparator", "open"] => {
            ("plus minus out high low", "B1 out low I=v(out,low)/40*(1-tanh(1e4*v(plus,minus)))\n".to_owned())
        }
        ["comparator", "driven"] => {
            let body = "B1 x 0 V=v(low)+v(high,low)*(0.5+0.5*tanh(1e4*v(plus,minus)))\nR1 x out 50\n";
            ("plus minus out high low", body.to_owned())
        }
        ["battery", volts, ohms] => ("plus minus", format!("V1 x minus {volts}\nR1 plus x {ohms}\n")),
        ["potentiometer", ohms] => {
            let half = ohms.parse::<f64>().ok()? / 2.0;
            ("a wiper b", format!("R1 a wiper {half}\nR2 wiper b {half}\n"))
        }
        ["package", words] => {
            let (pins, body) = package::body(words)?;
            return Some(format!(".subckt {called} {pins}\n{body}.ends\n"));
        }
        ["logic", name, ends] => {
            let (pins, body) = logic::body(name, ends)?;
            return Some(format!(".subckt {called} {pins}\n{body}.ends\n"));
        }
        ["power", kind, ref words @ ..] => {
            let (pins, body) = power::body(kind, words)?;
            return Some(format!(".subckt {called} {pins}\n{body}.ends\n"));
        }
        _ => return None,
    };
    Some(format!(".subckt {called} {pins}\n{body}.ends\n"))
}

#[cfg(test)]
mod tests {
    use super::battery;

    #[test]
    fn batteries_are_known_by_their_names() {
        for (name, wanted) in [
            ("CR2032", Some((3.0, 12.0))),
            ("CR2", Some((3.0, 0.3))),
            ("CR123A", Some((3.0, 0.3))),
            ("ML2020", Some((3.0, 12.0))),
            ("2X AA", Some((3.0, 0.3))),
            ("9V", Some((9.0, 1.7))),
            ("18650", Some((3.7, 0.05))),
            ("LIPO 500MAH", Some((3.7, 0.05))),
            ("BATTERY_CELL", Some((3.7, 0.05))),
            ("12V", Some((12.0, 0.05))),
            ("KEYSTONE", None),
        ] {
            assert_eq!(battery(name), wanted, "{name}");
        }
    }
}
