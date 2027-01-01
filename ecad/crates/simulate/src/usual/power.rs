//! Regulators, converters with a coil, supply modules and references of voltage. How they behave comes from the
//! tables of the simulation of boards, or else from what the library says of the part.
//!
//! The library of each has a name such as `power/buck/pins=in.sw.gnd.fb/v=0.8/hz=500000`, from which its lines
//! are written.

use ecad_say::{Said, say};
use super::{About, StandIn, made};
use ecad_bench::known::{self, Holds, Way};
use ecad_bench::module::{Number, numbers, supplies};
use ecad_roles::names::has;
use ecad_roles::supply::volts_of_name;
use ecad_schematic::{LibPin, PinKind};
use std::collections::BTreeMap;
use std::fmt::Write;

/// What a pin of a regulator is for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Role {
    In,
    Out,
    Ground,
    Coil,
    Feedback,
    /// Where a current sets the voltage.
    Set,
    /// It works while this is high, or low.
    On(bool),
    /// Pulls down while the output is too low.
    Good,
    /// Something that this model leaves out.
    Other,
    Nothing,
}

fn role(pin: &LibPin) -> Role {
    let bare: String =
        pin.name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '/' | '~')).collect();
    let bare = bare.to_uppercase();
    let is_barred = bare.starts_with('~');
    let whole = bare.replace('~', "");
    match whole.as_str() {
        _ if pin.kind == PinKind::NoConnect => Role::Nothing,
        "NC" | "DNC" | "N/C" | "" => Role::Nothing,
        "IN" | "VIN" | "VI" | "INPUT" | "I" | "+VIN" | "PVIN" | "AVIN" | "SVIN" | "VINA" | "VINP" | "VS" | "+VS"
        | "VCC" | "VDD" | "V+" | "INS" => Role::In,
        "OUT" | "VOUT" | "VO" | "OUTPUT" | "Q" | "+VOUT" | "OUTF" | "VREF" | "OUTS" => Role::Out,
        "GND" | "VSS" | "AGND" | "PGND" | "SGND" | "DGND" | "GND/HS" | "GND/PAD" | "GND/EP" | "EP" | "EPAD" | "PAD" | "GNDPAD"
        | "GNDF" | "GNDS" | "-VIN" | "-VOUT" | "HS" | "THERMALPAD" | "POWERPAD" | "GNDA" | "GNDP" => Role::Ground,
        "SW" | "LX" | "PH" | "SWITCH" | "PHASE" | "SWN" | "SW1" | "VSW" | "L" => Role::Coil,
        "FB" | "VFB" | "ADJ" | "VOS" | "SENSE" | "SNS" | "VSENSE" | "FB/VOUT" | "VOUT/FB" | "SENSE/ADJ" | "ADJ/SENSE" | "FB/SENSE"
        | "SENSE/FB" | "NR/FB" | "FB/NC" | "ADJ/GND" | "GND/ADJ" | "OUT/SENSE" | "ADJUST" => Role::Feedback,
        "SET" => Role::Set,
        "EN" | "ENABLE" | "CE" | "CTRL" | "EN/UVLO" | "UVLO/EN" | "EN/SYNC" | "EN/UV" | "EN/SS" | "EN/MODE" | "ENA" | "EN1" => {
            Role::On(!is_barred)
        }
        "ON" | "RUN" | "ON/OFF" | "CONTROL" | "VEN" | "REMOTE" => Role::On(!is_barred),
        "SHDN" | "SD" | "SHUTDOWN" | "STBY" | "OFF" | "INH" | "INHIBIT" | "SHUT" | "SHND" | "SHTD" | "EN/SHDN" | "SHDN/SS" => Role::On(is_barred),
        "PG" | "PGOOD" | "ERROR" | "ERR" | "FLAG" | "POK" | "PWRGD" | "RESET" | "RST" | "POR" | "PWROK" | "LBO" => Role::Good,
        _ => Role::Other,
    }
}

/// The pins of a part by what they are for, and the names of those that aren't looked at.
struct Pins {
    all: BTreeMap<Role, Vec<String>>,
    /// Their numbers and names.
    others: Vec<(String, String)>,
}

impl Pins {
    fn new(own: &[&LibPin]) -> Pins {
        let mut pins = Pins { all: BTreeMap::new(), others: Vec::new() };
        for pin in own {
            match role(pin) {
                Role::Nothing => {}
                Role::Other => pins.others.push((pin.number.clone(), pin.name.replace(['~', '{', '}'], ""))),
                role => pins.all.entry(role).or_default().push(pin.number.clone()),
            }
        }
        pins
    }

    fn has(&self, role: Role) -> bool {
        self.all.contains_key(&role)
    }

    /// What is told of the pins and the nodes of the model, whose names are given by role.
    fn told(&self, names: &[(Role, &str)]) -> (String, String) {
        let (mut told, mut nodes) = (Vec::new(), Vec::new());
        for (role, name) in names {
            for (at, number) in self.all.get(role).into_iter().flatten().enumerate() {
                let node = if at == 0 { (*name).to_owned() } else { format!("{name}_{}", at + 1) };
                told.push(format!("{number}={node}"));
                nodes.push(node);
            }
        }
        // A capacitor alone at a pin that is left out would hang in the air.
        for (at, (number, _)) in self.others.iter().enumerate() {
            told.push(format!("{number}=rest{at}"));
            nodes.push(format!("rest{at}"));
        }
        (told.join(" "), nodes.join("."))
    }

    /// Ends what is said of a part with what is not simulated of it.
    fn left_out(&self, says: Said) -> Said {
        if self.others.is_empty() {
            return says;
        }
        let mut names: Vec<&str> = self.others.iter().map(|o| o.1.as_str()).collect();
        names.sort();
        names.dedup();
        say!("{says}. What its pins {} do is left out", names.join(", "))
    }
}

/// Everything here for a part with one unit.
pub(super) fn supply(about: &About, own: &[&LibPin]) -> Option<StandIn> {
    reference(about, own).or_else(|| isolated(about, own)).or_else(|| regulator(about, own))
}

/// What holds a voltage between two pins, as a TL431 does.
fn reference(about: &About, own: &[&LibPin]) -> Option<StandIn> {
    let known = known::reference(&about.value).or_else(|| known::reference(&about.name))?;
    let number = |names: &[&str]| super::number_of(own, names);
    let (k, a) = (number(&["K", "C", "CATHODE", "+"])?, number(&["A", "ANODE", "-"])?);
    let sense = number(&["REF", "R", "FB", "ADJ"]);
    let (kind, volts) = (known.way, known.volts);
    let mut pins = format!("{k}=k {a}=a");
    let name = match (kind, sense) {
        (Holds::Adjust | Holds::Upper, Some(sense)) => {
            let _ = write!(pins, " {sense}=fb");
            if kind == Holds::Adjust { "adjust" } else { "upper" }
        }
        _ => "fixed",
    };
    let says = match name {
        "fixed" => say!("a reference that holds {volts} V"),
        _ => say!("a reference that holds {volts} V at its third pin"),
    };
    Some(made(&format!("power/shunt/kind={name}/v={volts}/least={}", known.drop), pins, says))
}

/// Modules whose output has a ground of its own.
fn isolated(about: &About, own: &[&LibPin]) -> Option<StandIn> {
    let pins: Vec<(String, Option<PinKind>)> = own.iter().map(|p| (p.name.to_uppercase(), Some(p.kind))).collect();
    let is_mains = pins.iter().any(|p| matches!(p.0.as_str(), "AC" | "AC/L" | "AC(L)" | "L" | "AC1"));
    if is_mains {
        return None;
    }
    let (told, input, outs, efficiency) = supplies(&about.name, &about.all, &pins)?;
    let mut said = vec![format!("{}=in {}=back", own[input[0]].number, own[input[1]].number)];
    let mut nodes: Vec<(usize, String)> = Vec::new();
    let mut text = String::new();
    for (out, low, volts) in &outs {
        for at in [out, low] {
            if !nodes.iter().any(|n| n.0 == *at) {
                let node = format!("o{}", nodes.len());
                said.push(format!("{}={node}", own[*at].number));
                nodes.push((*at, node));
            }
        }
        let node = |at: &usize| nodes.iter().find(|n| n.0 == *at).map_or("", |n| &n.1);
        let _ = write!(text, "{}{}.{}.{volts}", if text.is_empty() { "" } else { "+" }, node(out), node(low));
    }
    let usual = told.takes.usual();
    let volts = outs.iter().map(|o| Said::measure(format!("{} V", o.2)));
    let volts = volts.reduce(|a, b| say!("{a} and {b}")).unwrap_or_default();
    let mut says = say!("a module that makes {volts} of up to {} A out of {usual} V, apart from its input", three(told.amps));
    if told.is_loose {
        says = say!("{says}, without regulation");
    }
    let loose = u8::from(told.is_loose);
    let name = format!("power/apart/outs={text}/amps={}/from={usual}/part={efficiency}/loose={loose}", told.amps);
    Some(made(&name, said.join(" "), says))
}

fn three(value: f64) -> String {
    format!("{}", format!("{value:.2e}").parse::<f64>().unwrap_or(value))
}

/// What the description says, behind the name of the part, with `500-mA` as others write it.
fn described(about: &About) -> String {
    about.all.get(about.name.len()..).unwrap_or("").replace("-MA", "MA").replace("-A ", "A ").replace("-V ", "V ")
}

/// The least that an adjustable part can make, where its description says it: this is what it holds at its
/// feedback pin, or close to it.
fn least(about: &About) -> Option<f64> {
    let text = described(about);
    let all: Vec<Number> = numbers(&text).into_iter().filter(|n| n.unit == "V" || n.unit == "TO").collect();
    let is_output = |n: &&Number| {
        let after = text[n.end..].split([',', ';']).next().unwrap_or("");
        let before = text[..n.start].rsplit([',', ';']).next().unwrap_or("");
        !has(&format!("{before} {after}"), &["INPUT", "VIN"]) && has(&format!("{before} {after}"), &["OUTPUT", "VOUT", "ADJ"])
    };
    let own = all.iter().find(|n| is_output(n) && (n.most > n.least || text[n.end..].trim_start().starts_with("TO ") || n.unit == "TO"))?;
    Some(own.least).filter(|v| (0.3..=2.6).contains(v))
}

/// The voltage of a part that makes only one, as its description says it, or else its name.
fn fixed(about: &About) -> Option<f64> {
    let text = described(about);
    let all: Vec<Number> = numbers(&text).into_iter().filter(|n| n.unit == "V" && n.least == n.most).collect();
    let near = |n: &Number| {
        let before = text[..n.start].rsplit([',', ';', '(']).next().unwrap_or("");
        // Between this number and the one before it.
        let before = before.rsplit(|c: char| c.is_ascii_digit()).next().unwrap_or("");
        let after = text[n.end..].split([',', ';', ')']).next().unwrap_or("");
        let after = after.split(|c: char| c.is_ascii_digit()).next().unwrap_or("");
        let is_input = |t: &str| has(t, &["INPUT", "VIN", "UP TO", "MAX", "OVERVOLT", "SWITCH", "INTERNAL"]);
        let is_output = |t: &str| has(t, &["OUTPUT", "VOUT", "FIXED", " OUT"]);
        let is_most = has(before, &["UP TO", "MAX"]);
        !is_most && is_output(before) && !is_input(before) || !is_most && is_output(after) && !is_input(after)
    };
    let named = volts_of_name(&about.value).or_else(|| volts_of_name(&about.name)).map(f64::abs);
    // The name says more than the description, which some parts share with others.
    let said = all.iter().find(|n| near(n)).map(|n| n.least.abs());
    // The only voltage there is, if the name has its digits too: `TPS7A0518` and 1.8 V.
    let only = || match all[..] {
        [one] if !is_adjustable(about) => {
            let tenths = (one.least * 10.0).round();
            let digits = [format!("{:.1}", one.least), format!("{tenths}"), format!("-{}", one.least), format!("{:.2}", one.least)];
            digits.iter().any(|d| about.value.contains(d.as_str())).then_some(one.least)
        }
        _ => None,
    };
    let same = said.filter(|v| named.is_none_or(|n| (n - v).abs() < 0.051 * v));
    same.or(if all.iter().any(|n| Some(n.least) == named) { named } else { None })
        .or(said)
        .or(named)
        .or_else(only)
        .filter(|v| (0.4..=60.0).contains(v))
}

/// The amperes that a part gives at most.
fn most_amps(about: &About) -> Option<f64> {
    let text = described(about);
    let all = numbers(&text);
    let of = |n: &Number| match n.unit {
        "A" => Some(n.most),
        "MA" => Some(n.most / 1e3),
        _ => None,
    };
    all.iter().find_map(of).filter(|a| (0.005..=100.0).contains(a))
}

fn regulator(about: &About, own: &[&LibPin]) -> Option<StandIn> {
    let text = &about.all;
    if has(text, &["REGULATOR", "LDO", "CONVERTER", "STEP-DOWN", "STEP DOWN", "STEP-UP", "BUCK", "BOOST", "REFERENCE", "LOW DROP"]).eq(&false) {
        return None;
    }
    let left_out = [
        "CONTROLLER", "FLYBACK", "SEPIC", "INVERTING", "BUCK-BOOST", "BUCK/BOOST", "CHARGER", "LED DRIVER", "SMPS", "DUAL", "TRIPLE", "QUAD",
        "MULTI", "OFFLINE", "CHARGE PUMP", "CURRENT REGULATOR", "EXTERNAL SWITCH", "EXTERNAL FET", "EXTERNAL MOSFET", "STEP-UP/DOWN",
        "UP/STEP", "UP/DOWN", "HOT SWAP", "TRACKING", "LEVEL",
    ];
    if has(text, &left_out) || about.is_called(&["LINKSWITCH", "TINYSWITCH", "TOPSWITCH"]) {
        return None;
    }
    let mut pins = Pins::new(own);
    // The third pin of one with a fixed voltage is its ground.
    if !pins.has(Role::Ground) && !is_adjustable(about) && fixed(about).is_some() && let Some(own) = pins.all.remove(&Role::Feedback) {
        pins.all.insert(Role::Ground, own);
    }
    let known = known::regulator(&about.value).or_else(|| known::regulator(&about.name));
    let is_up = has(text, &["STEP-UP", "STEP UP", "BOOST"]);
    let is_down = has(text, &["STEP-DOWN", "STEP DOWN", "STEPDOWN", "BUCK"]);
    if pins.has(Role::Coil) && !is_up && !is_down || is_up && is_down {
        return None;
    }
    let is_switching = is_up || is_down || has(text, &["SWITCHING", "DC-DC", "DC/DC"]) || known.is_some_and(|k| k.way == Way::Switching);
    // `OUT` of an LM2596 is where its coil begins.
    if is_down && !pins.has(Role::Coil) && pins.has(Role::Feedback) && about.name.contains("LM25") {
        let coil = pins.all.remove(&Role::Out)?;
        pins.all.insert(Role::Coil, coil);
    }
    if !pins.has(Role::In) {
        return None;
    }
    if is_switching {
        if pins.has(Role::Coil) { switching(about, &pins, is_up) } else { inside(about, &pins, known.and_then(|k| k.feedback)) }
    } else {
        linear(about, &pins, known)
    }
}

fn is_adjustable(about: &About) -> bool {
    let told = about.all.split([' ', ',']).any(|w| w.starts_with("ADJ") || w == "VARIABLE");
    let is_fixed = about.all.contains("FIXED");
    told && !is_fixed || has(&about.value, &["-ADJ", "ADJ", "-A-"])
}

/// The nodes that say whether it is on.
const ON: [(Role, &str); 3] = [(Role::On(true), "on"), (Role::On(false), "off"), (Role::Good, "good")];

/// Ends what is said of a part that can be switched off.
fn switched(pins: &Pins, says: Said) -> Said {
    let is_on = pins.has(Role::On(true)) || pins.has(Role::On(false));
    if is_on { say!("{says}, switched on and off by its own pin") } else { says }
}

fn linear(about: &About, pins: &Pins, known: Option<known::Regulator>) -> Option<StandIn> {
    let text = &about.all;
    if !pins.has(Role::Out) {
        return None;
    }
    let is_below = about.is_called(&["NEGATIVE"]) || volts_of_name(&about.value).is_some_and(|v| v < 0.0);
    let is_low = has(text, &["LOW DROP", "LOW-DROP", "LDO", "ULTRA LOW DROPOUT", "ULTRA-LOW DROPOUT"]);
    let is_reference = known::reference(&about.value).is_some() || text.contains("REFERENCE");
    let way = known.map(|k| k.way);
    let mut loses = known.and_then(|k| k.drop).unwrap_or(match () {
        () if text.contains("1117") => 1.1,
        () if is_reference => 0.2,
        () if is_low => 0.3,
        () => 2.0,
    });
    let ohms = known.and_then(|k| k.ohms).unwrap_or(0.0);
    if ohms > 0.0 {
        loses = 0.02;
    }
    let amps = most_amps(about).unwrap_or(if is_reference { 0.02 } else { 1.0 });
    let has_ground = pins.has(Role::Ground);
    let own = is_reference.then(|| known::reference(&about.value).or_else(|| known::reference(&about.name))).flatten();
    let (kind, volts, says) = match way {
        Some(Way::Set) if pins.has(Role::Set) => {
            let amps = known?.feedback?;
            ("set", amps, say!("a regulator that makes what {} µA drop at its resistor", three(amps * 1e6)))
        }
        _ if pins.has(Role::Feedback) && (is_adjustable(about) || !has_ground) => {
            // Without a ground of its own it holds the voltage between its output and that pin.
            let volts = known.and_then(|k| k.feedback).or((!has_ground).then_some(1.25)).or_else(|| least(about))?;
            let kind = if has_ground { "feedback" } else { "adjust" };
            (kind, volts, say!("a regulator that holds {volts} V at the pin that sets its voltage"))
        }
        _ if has_ground => {
            let volts = own.map(|o| o.volts).or_else(|| fixed(about));
            match (volts, known.and_then(|k| k.feedback)) {
                (Some(volts), _) => ("fixed", volts, say!("a common regulator that makes {} V", if is_below { -volts } else { volts })),
                (_, Some(volts)) if pins.has(Role::Feedback) => {
                    ("feedback", volts, say!("a regulator that holds {volts} V at the pin that sets its voltage"))
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    let says = match ohms > 0.0 {
        true => say!("{says} and resists {} Ω, for {} A", three(ohms), three(amps)),
        false => say!("{says} and needs {loses} V more, for {} A", three(amps)),
    };
    let says = pins.left_out(switched(pins, says));
    let names = [(Role::In, "in"), (Role::Out, "out"), (Role::Ground, "gnd"), (Role::Feedback, "fb"), (Role::Set, "set")];
    let (told, nodes) = pins.told(&[&names[..], &ON].concat());
    let takes = if is_low || is_reference { 1e-4 } else { 5e-3 };
    let sign = if is_below { -1 } else { 1 };
    let name = format!(
        "power/linear/pins={nodes}/kind={kind}/v={volts}/loses={loses}/ohms={ohms}/amps={}/takes={takes}/sign={sign}",
        1.5 * amps
    );
    Some(made(&name, told, says))
}

/// The voltage that a converter holds at its feedback pin, and whether that is what it makes.
fn held(about: &About, known: Option<f64>, is_up: bool) -> Option<(f64, bool)> {
    let own = if is_adjustable(about) { None } else { fixed(about) };
    match (own, known) {
        (Some(volts), None) => Some((volts, true)),
        (Some(volts), Some(_)) if about.all.contains("FIXED") || volts_of_name(&about.value).is_some() => Some((volts, true)),
        (_, Some(volts)) => Some((volts, false)),
        // One that steps up can't make as little as it holds at that pin.
        _ if is_up => None,
        _ => least(about).map(|volts| (volts, false)),
    }
}

/// How often a converter switches, and whether this is only a guess.
fn hertz(about: &About) -> (f64, bool) {
    let known = known::switches(&about.value).or_else(|| known::switches(&about.name));
    let told = || {
        let text = about.all.get(about.name.len()..)?;
        numbers(text).iter().find_map(|n| match n.unit {
            "KHZ" => Some(n.most * 1e3),
            "MHZ" => Some(n.most * 1e6),
            _ => None,
        })
    };
    known.or_else(told).filter(|f| (2e4..1e7).contains(f)).map_or((5e5, true), |f| (f, false))
}

/// A converter whose coil is outside.
fn switching(about: &About, pins: &Pins, is_up: bool) -> Option<StandIn> {
    if !pins.has(Role::Ground) || !pins.has(Role::Feedback) && !pins.has(Role::Out) {
        return None;
    }
    let known = known::regulator(&about.value).or_else(|| known::regulator(&about.name));
    let (volts, is_whole) = held(about, known.and_then(|k| k.feedback), is_up)?;
    let (hertz, is_guess) = hertz(about);
    let amps = most_amps(about).unwrap_or(1.0);
    // Those whose low side is a diode of their own say nothing of being synchronous.
    let is_double = about.all.contains("SYNCHRONOUS") && !has(&about.all, &["NONSYNCHRONOUS", "NON-SYNCHRONOUS", "ASYNCHRONOUS"]);
    let start = known::limits(&about.value).start.unwrap_or(1e-3).clamp(1e-4, 5e-3);
    let says = match (is_up, is_whole) {
        (true, true) => say!("a common step-up converter that makes {volts} V at its output"),
        (true, false) => say!("a common step-up converter that holds {volts} V at its feedback pin"),
        (false, true) => say!("a common step-down converter that makes {volts} V at its output"),
        (false, false) => say!("a common step-down converter that holds {volts} V at its feedback pin"),
    };
    let (often, most) = (three(hertz / 1e3), three(amps));
    let says = match is_guess {
        true => say!("{says}, switches at {often} kHz, which is a guess, and gives {most} A"),
        false => say!("{says}, switches at {often} kHz and gives {most} A"),
    };
    let mut says = switched(pins, says);
    if is_up {
        says = say!("{says}. It starts from zero, so it needs a transient analysis");
    }
    let says = pins.left_out(says);
    let names = [(Role::In, "in"), (Role::Coil, "sw"), (Role::Ground, "gnd"), (Role::Feedback, "fb"), (Role::Out, "out")];
    let (told, nodes) = pins.told(&[&names[..], &ON].concat());
    let kind = if is_up { "up" } else { "down" };
    let both = u8::from(is_double);
    let name = format!("power/{kind}/pins={nodes}/v={volts}/hz={hertz}/amps={amps}/both={both}/start={start}");
    Some(made(&name, told, says))
}

/// A converter with its coil inside: what comes out is even, and what goes in has the same power.
fn inside(about: &About, pins: &Pins, feedback: Option<f64>) -> Option<StandIn> {
    if !pins.has(Role::Ground) || !pins.has(Role::Out) {
        return None;
    }
    let (volts, is_whole) = held(about, feedback, has(&about.all, &["STEP-UP", "BOOST"]))?;
    if !is_whole && !pins.has(Role::Feedback) {
        return None;
    }
    let amps = most_amps(about).unwrap_or(1.0);
    let most = three(amps);
    let says = match is_whole {
        true => say!("a converter that makes {volts} V of up to {most} A, without the ripple of its switching"),
        false => say!("a converter that holds {volts} V at its feedback pin, of up to {most} A, without the ripple of its switching"),
    };
    let says = pins.left_out(switched(pins, says));
    let names = [(Role::In, "in"), (Role::Out, "out"), (Role::Ground, "gnd"), (Role::Feedback, "fb")];
    let (told, nodes) = pins.told(&[&names[..], &ON].concat());
    let kind = if is_whole { "fixed" } else { "feedback" };
    let is_up = u8::from(has(&about.all, &["STEP-UP", "BOOST"]));
    Some(made(&format!("power/inside/pins={nodes}/kind={kind}/v={volts}/amps={}/up={is_up}", 1.5 * amps), told, says))
}

/// The values in the name of a library.
struct Told<'a>(BTreeMap<&'a str, &'a str>);

impl Told<'_> {
    fn number(&self, name: &str) -> f64 {
        self.0.get(name).and_then(|v| v.parse().ok()).unwrap_or(0.0)
    }

    fn word(&self, name: &str) -> &str {
        self.0.get(name).copied().unwrap_or("")
    }

    fn nodes(&self) -> Vec<&str> {
        self.word("pins").split('.').filter(|p| !p.is_empty()).collect()
    }

    fn has(&self, node: &str) -> bool {
        self.nodes().contains(&node)
    }
}

/// The pins and the lines of the subcircuit of a library.
pub(super) fn body(kind: &str, words: &[&str]) -> Option<(String, String)> {
    let told = Told(words.iter().filter_map(|w| w.split_once('=')).collect());
    let mut text = String::new();
    let nodes = told.nodes();
    // Pins that belong together.
    for node in nodes.iter().filter(|n| n.contains('_')) {
        let _ = writeln!(text, "Rpin_{node} {node} {} 1m", node.split('_').next()?);
    }
    for node in nodes.iter().filter(|n| n.starts_with("rest")) {
        let _ = writeln!(text, "R{node} {node} {} 10meg", if told.has("gnd") { "gnd" } else { "0" });
    }
    let mut pins = nodes.join(" ");
    match kind {
        "linear" => linear_body(&told, &mut text),
        "inside" => inside_body(&told, &mut text),
        "down" | "up" => switching_body(&told, kind == "up", &mut text),
        "shunt" => pins = shunt_body(&told, &mut text),
        "apart" => pins = apart_body(&told, &mut text)?,
        _ => return None,
    }
    Some((pins, text))
}

/// The node `runs`, which is 1 while the part is on. What isn't connected leaves it on.
fn runs(told: &Told, ground: &str, least: f64, text: &mut String) {
    let mut terms = vec![format!("(0.5+0.5*tanh(5*(abs(v(in,{ground}))-{least})))")];
    if told.has("on") {
        terms.push(format!("(0.5+0.5*tanh(20*(abs(v(on,{ground}))-1)))"));
        text.push_str("Ron on in 10meg\n");
    }
    if told.has("off") {
        terms.push(format!("(0.5-0.5*tanh(20*(abs(v(off,{ground}))-1)))"));
        let _ = writeln!(text, "Roff off {ground} 10meg");
    }
    let _ = writeln!(text, "Bruns runs 0 V={}", terms.join("*"));
}

/// Pulls the pin that says so down while the output isn't what it should be.
fn good(told: &Told, ground: &str, part: &str, text: &mut String) {
    if told.has("good") {
        let _ = writeln!(text, "Bgood good {ground} I=v(good,{ground})*(1e-8+0.02*(0.5-0.5*tanh(100*({part}-0.92))))");
    }
}

/// The node `c`, which goes to where the feedback pin says what it should.
fn follows(told: &Told, sign: f64, text: &mut String) {
    let volts = told.number("v");
    let _ = writeln!(
        text,
        "Bc 0 c I=1m*tanh(20*(1-({sign})*v(fb,gnd)/{volts}))-10m*max(0,v(c)-1.5*abs(v(in,gnd))-1)-10m*min(0,v(c))\n\
         Rc c 0 1meg\nCc c 0 22n\nRfb fb gnd 100meg"
    );
}

fn linear_body(told: &Told, text: &mut String) {
    let [volts, loses, ohms, amps, takes, sign] = ["v", "loses", "ohms", "amps", "takes", "sign"].map(|n| told.number(n));
    let kind = told.word("kind");
    // One that has no ground is seen from the ground of the circuit, where nothing of it flows.
    let ground = if told.has("gnd") { "gnd" } else { "0" };
    runs(told, ground, if kind == "adjust" { 0.5 } else { 0.8 }, text);
    let wanted = match kind {
        "adjust" => {
            // What flows out of that pin.
            text.push_str(if sign < 0.0 { "Bfb fb in I=50u*v(runs)\n" } else { "Bfb in fb I=50u*v(runs)\n" });
            format!("({sign})*v(fb)+{volts}")
        }
        "set" => {
            let _ = writeln!(text, "Bset in set I={volts}*v(runs)*(0.5+0.5*tanh(5*(v(in,set)-0.3)))\nRset set {ground} 1g");
            format!("v(set,{ground})")
        }
        "feedback" => {
            follows(told, sign, text);
            "v(c)".to_owned()
        }
        _ => {
            if told.has("fb") {
                let _ = writeln!(text, "Rfb fb out 1meg");
            }
            format!("{volts}")
        }
    };
    let (from, to) = if sign < 0.0 { ("out", "in") } else { ("in", "out") };
    let (seen, over) = (format!("({sign})*v(out,{ground})"), format!("({sign})*v(in,{ground})"));
    let mut current = format!("(v(runs)*min({wanted},{over}-{loses})-{seen})/2m");
    if ohms > 0.0 {
        current = format!("min({current},({over}-{seen})/{ohms})");
    }
    let _ = writeln!(text, "Bpass {from} {to} I=min({amps},max(0,{current}))\nRout out {ground} 1meg");
    if told.has("gnd") {
        let _ = writeln!(text, "Bown in gnd I={takes}*v(runs)*tanh(v(in,gnd))");
    }
    let part = match kind {
        "feedback" => format!("({sign})*v(fb,gnd)/{volts}"),
        _ => format!("{seen}/max(0.1,{wanted})"),
    };
    good(told, ground, &part, text);
}

fn inside_body(told: &Told, text: &mut String) {
    let (volts, amps) = (told.number("v"), told.number("amps"));
    let is_fed = told.word("kind") == "feedback";
    runs(told, "gnd", 2.0_f64.min(volts), text);
    let wanted = if is_fed {
        follows(told, 1.0, text);
        "v(c)".to_owned()
    } else {
        if told.has("fb") {
            text.push_str("Rfb fb out 1meg\n");
        }
        format!("{volts}")
    };
    // One that steps down can't give more than it gets.
    let most = if told.number("up") > 0.0 { wanted } else { format!("min({wanted},v(in,gnd)-0.3)") };
    let _ = writeln!(
        text,
        "Bout gnd out I=min({amps},max(0,(v(runs)*{most}-v(out,gnd))/5m))\nRout out gnd 1meg\n\
         Bin in gnd I=max(0,v(out,gnd))*min({amps},max(0,(v(runs)*{most}-v(out,gnd))/5m))/(0.9*max(1,v(in,gnd)))+2m*v(runs)"
    );
    let part = if is_fed { format!("v(fb,gnd)/{volts}") } else { format!("v(out,gnd)/{volts}") };
    good(told, "gnd", &part, text);
}

/// Each clock switches on, and the current that the output asks for switches off.
fn switching_body(told: &Told, is_up: bool, text: &mut String) {
    let [volts, hertz, amps, both, start] = ["v", "hz", "amps", "both", "start"].map(|n| told.number(n));
    let sense = if told.has("fb") { "fb" } else { "out" };
    let period = 1.0 / hertz;
    let most = 1.6 * amps;
    // How many amperes the whole voltage asks for, and how long it takes to add as many again.
    let (gain, again) = if is_up { (3.0 * amps, 100.0 * period) } else { (10.0 * amps, 40.0 * period) };
    runs(told, "gnd", if is_up { 0.8 } else { 2.2 }, text);
    let from = if is_up { "if(time>0,v(runs),0)" } else { "v(runs)" };
    let _ = writeln!(text, "Bsoft s0 0 V={from}\nRsoft s0 soft 1k\nCsoft soft 0 {:e}", start / 3e3);
    let _ = writeln!(
        text,
        "Rfb {sense} gnd 100meg\nBe e 0 V=v(soft)-v({sense},gnd)/{volts}\n\
         Bi 0 ci I={:e}*v(e)-10m*max(0,v(ci)-{most})-10m*min(0,v(ci))\nRi ci 0 1g\nCi ci 0 1n\n\
         Bask ask 0 V=max(0,min({most},{gain}*v(e)+v(ci)))*v(runs)",
        1e-9 * gain / again
    );
    let ohms = 0.12 / amps;
    let (high, low) = if is_up { ("sense", "gnd") } else { ("in", "sense") };
    let _ = writeln!(
        text,
        "Vramp ramp 0 PULSE(0 1 0 {:e} {:e} 0 {period:e})\n\
         Vclock clock 0 PULSE(0 1 {:e} 1n 1n {:e} {period:e})\n\
         Vlong long 0 PULSE(0 1 {:e} 1n 1n {:e} {period:e})",
        0.98 * period,
        0.01 * period,
        0.01 * period,
        0.2 * period,
        0.92 * period,
        0.06 * period
    );
    // The current through the switch, or through the coil, which is the same while the switch is on.
    let sensed = if is_up { "Vsense sw sense 0" } else { "Vsense sense sw 0" };
    let _ = writeln!(
        text,
        "{sensed}\nSmain {high} {low} gate 0 main\n.model main vswitch ron={ohms} roff=10meg von=0.9 voff=0.1\n\
         Btrip trip 0 V=0.5+0.5*tanh(50*(i(Vsense)/{amps}+0.3*v(ramp)-v(ask)/{amps}))\n\
         Bskip skip 0 V=0.5+0.5*tanh(50*(0.04-v(ask)/{amps}))\n\
         .model sees doutput s0name=0 s0vlo=-1k s0vhi=0.5 s1name=1 s1vlo=0.5 s1vhi=1k\n\
         .model opens dinput s0name=0 s0tsw=2n s0rlo=1 s0rhi=1g s1name=1 s1tsw=2n s1rlo=1g s1rhi=1\n\
         + s2name=x s2tsw=2n s2rlo=1 s2rhi=1g s3name=z s3tsw=2n s3rlo=1 s3rhi=1g\n\
         .model io uio\n.model takes ueff starts=0 tpclkqlhty=5n tpclkqhlty=5n tppcqlhty=5n tppcqhlty=5n\n.model quick ugate\n\
         Oclock clock 0 sees dgtlnet=dclock\nOlong long 0 sees dgtlnet=dlong\nOtrip trip 0 sees dgtlnet=dtrip\nOskip skip 0 sees dgtlnet=dskip\n\
         Vone one 0 1\nUends nor(2) one 0 dtrip dlong dgoes quick io\nUgo inv one 0 dskip dgo quick io\n\
         Umain dff(1) one 0 $d_hi dgoes dclock dgo dgate $d_nc takes io\nNgate gate 0 one opens dgtlnet=dgate"
    );
    // The other side. Where nothing says that there is a transistor, the current goes through a diode outside,
    // or if there is none, with more loss through the one in the chip.
    if !is_up || told.has("out") {
        let ends = if is_up { "sw out" } else { "gnd sense" };
        let over = if both > 0.0 || is_up { 0.03 } else { 0.6 };
        let _ = writeln!(text, "Dlow {ends} even\n.model even d(ron={ohms} roff=10meg vfwd={over})");
    }
    if !is_up {
        // At rest there is no switching: what the coil carries is what the output asks for.
        let asks = "v(ask)*(0.5+0.5*tanh(20*(v(in,sw)-0.1)))";
        let _ = writeln!(
            text,
            "Brest gnd sw I=if(time>0,0,{asks})\n\
             Bfeeds in gnd I=if(time>0,0,max(0,v(sw,gnd))*{asks}/(0.9*max(1,v(in,gnd))))"
        );
    }
    let _ = writeln!(text, "Bown in gnd I=1m*v(runs)");
    good(told, "gnd", &format!("v({sense},gnd)/{volts}"), text);
}

fn shunt_body(told: &Told, text: &mut String) -> String {
    let (volts, least) = (told.number("v"), told.number("least"));
    let own = match told.word("kind") {
        "adjust" => "v(fb,a)",
        "upper" => "v(k,fb)",
        _ => "v(k,a)",
    };
    let least = if own == "v(k,a)" { 0.0 } else { least.min(volts) };
    // It takes a hundred kilohertz to follow, and conducts the other way as a diode does.
    let _ = writeln!(
        text,
        "Bsees s0 0 V={own}\nRsees s0 s 1k\nCsees s 0 1.6n\n\
         Bholds k a I=min(0.15,max(0,min(5*(v(s)-{volts}),0.5*(v(k,a)-{least}))))\n\
         Dback a k back\n.model back d is=1e-14\nRleak k a 10meg"
    );
    if told.word("kind") == "fixed" {
        return "k a".to_owned();
    }
    text.push_str("Rfb fb a 10meg\n");
    "k a fb".to_owned()
}

/// What each output takes from the input is its power. Nothing but a gigaohm joins the two sides.
fn apart_body(told: &Told, text: &mut String) -> Option<String> {
    let [amps, from, part, loose] = ["amps", "from", "part", "loose"].map(|n| told.number(n));
    let mut pins = vec!["in", "back"];
    let mut takes = Vec::new();
    let _ = writeln!(text, "Bruns runs 0 V=0.5+0.5*tanh(5*(v(in,back)/{from}-0.4))");
    for (at, one) in told.word("outs").split('+').enumerate() {
        let mut words = one.splitn(3, '.');
        let (out, low, volts) = (words.next()?, words.next()?, words.next()?.parse::<f64>().ok()?);
        for pin in [out, low] {
            if !pins.contains(&pin) {
                pins.push(pin);
            }
        }
        // One without regulation follows its input, and loses a tenth on the way to its full load.
        let (makes, ohms) = if loose > 0.0 {
            (format!("{}*v(in,back)/{from}", 1.1 * volts), 0.1 * volts.abs() / amps)
        } else {
            (format!("{volts}"), 0.005)
        };
        let most = 1.5 * amps;
        let current = format!("max(-{most},min({most},(v(runs)*{makes}-v({out},{low}))/{ohms}))");
        let current = if volts < 0.0 { format!("min(0,{current})") } else { format!("max(0,{current})") };
        let _ = writeln!(text, "Bout{at} {low} {out} I={current}\nRout{at} {out} {low} 1meg");
        takes.push(format!("v({out},{low})*{current}"));
    }
    let _ = writeln!(
        text,
        "Bin in back I=max(0,{})/({part}*max(1,v(in,back)))+{:e}*v(runs)\nRapart back {} 1g",
        takes.join("+"),
        0.05 * amps * 5.0 / from,
        pins[3]
    );
    Some(pins.join(" "))
}
