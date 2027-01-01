//! Which pin of a part means the same as which one of another.

use crate::note::{Note, Reason, Refused, Topic};
use ecad_schematic::{LibSymbol, PinKind, stacked_numbers};
use std::collections::BTreeMap;

/// One pin, by its number.
#[derive(Clone, PartialEq, Debug)]
pub struct Leg {
    pub name: String,
    pub kind: PinKind,
    /// 0 stands for all of them.
    pub unit: u32,
    /// Nothing is connected to it on this board.
    pub is_open: bool,
    /// What it is on, where the board is known.
    pub net: Option<String>,
}

impl Leg {
    pub fn is_feedback(&self) -> bool {
        meaning(&self.name) == "FB"
    }

    pub fn is_sense(&self) -> bool {
        meaning(&self.name) == "SNS"
    }

    pub fn is_ground(&self) -> bool {
        meaning(&self.name) == "GND"
    }

    pub fn is_none(&self) -> bool {
        self.kind == PinKind::NoConnect || meaning(&self.name) == "NC"
    }
}

/// A pin of a stand-in, and where it goes.
#[derive(Clone, PartialEq, Debug)]
pub struct Wire {
    /// Its own number.
    pub pin: String,
    pub name: String,
    pub kind: PinKind,
    /// The pin of the old part whose net it takes, or nothing if it stays open.
    pub to: Option<String>,
}

impl Wire {
    pub(crate) fn of(pin: &str, leg: &Leg, to: Option<String>) -> Wire {
        Wire { pin: pin.to_owned(), name: leg.name.clone(), kind: leg.kind, to }
    }

    /// What it is for, in one word for all makers: `IN`, `OUT`, `EN`, `FB`, `GND`, `VCC`.
    pub fn means(&self) -> String {
        meaning(&self.name)
    }
}

/// `net` tells the net of a pin and whether nothing else is on it.
pub fn legs(symbol: &LibSymbol, net: &dyn Fn(&str) -> (Option<String>, bool)) -> BTreeMap<String, Leg> {
    let mut all = BTreeMap::new();
    for pin in symbol.pins.iter().filter(|p| p.body < 2) {
        for number in stacked_numbers(&pin.number) {
            let (net, is_open) = net(&number);
            all.insert(number, Leg { name: pin.name.clone(), kind: pin.kind, unit: pin.unit, is_open, net });
        }
    }
    all
}

/// Names of pins that mean the same.
pub(crate) fn meaning(name: &str) -> String {
    let name = name.to_uppercase().replace(['{', '}', '_', ' '], "");
    let (name, is_low) = match name.strip_prefix('~') {
        Some(rest) => (rest.to_owned(), true),
        None => (name, false),
    };
    // No supply is active low, whatever a drawing says.
    let is_low = is_low && !["IN", "VIN", "OUT", "VOUT"].contains(&&*name);
    let same = [
        ("VCC", &["VDD", "V+", "VS", "VS+", "VCC+", "VDD+", "VSUP", "+VS", "+VCC"][..]),
        ("GND", &["PGND", "GNDPAD", "VSS", "V-", "VEE", "VS-", "GNDA", "AGND", "0V", "-VS", "COM"][..]),
        ("IN", &["VIN", "VI", "INPUT", "PVIN", "AVIN"][..]),
        ("SW", &["LX", "PH", "PHASE"][..]),
        ("BST", &["BOOT", "CB", "BS", "VBST", "CBOOT"][..]),
        ("PG", &["PGOOD", "POK", "PWRGD"][..]),
        ("SNS", &["SENSE", "OUTS", "VOS", "VSENSE", "VOSNS"][..]),
        ("OUT", &["VOUT", "VO", "OUTPUT", "Q"][..]),
        ("FB", &["ADJ", "VFB", "ADJUST"][..]),
        ("EN", &["ENABLE", "ON", "CE", "ON/OFF"][..]),
        ("BYP", &["BP", "NR", "BYPASS", "CBYP"][..]),
        ("CS", &["SS", "NSS", "S#", "CS#", "CE#"][..]),
        ("CLK", &["SCK", "SCLK", "SCL", "C"][..]),
        ("SDA", &["SDI/SDA"][..]),
        ("TXD", &["TX", "D", "DI"][..]),
        ("RXD", &["RX", "R", "RO"][..]),
        ("C1+", &["CAP+", "CP", "C+", "CFLY+", "C1P", "CFLYP", "CP+"][..]),
        ("C1-", &["CAP-", "CN", "C-", "CFLY-", "C1N", "CFLYN", "CP-"][..]),
        ("NC", &["N.C.", "NIC", "DNC", "N/C"][..]),
        ("EP", &["PAD", "EPAD", "THERMAL"][..]),
    ];
    // A switch that is off when low is one that is on when high.
    let name = if is_low && ["SHDN", "SD", "SHUTDOWN", "OFF"].contains(&&*name) { return "EN".to_owned() } else { name };
    let find = |name: &str| same.iter().find(|(own, others)| *own == name || others.contains(&name)).map(|f| f.0);
    // `SENSE/ADJ` and `NC/FB` are drawn for two versions in one.
    let of_two = || name.split('/').filter_map(find).find(|n| matches!(*n, "FB" | "EN"));
    let name = find(&name).or_else(of_two).map_or(name.clone(), str::to_owned);
    if is_low && name != "CS" { format!("~{name}") } else { name }
}

/// Whether a leg of a stand-in can be where this one is.
pub fn fits(ours: &Leg, theirs: &Leg, is_family: bool) -> bool {
    let is_none = Leg::is_none;
    if ours.is_open && (is_none(ours) || is_none(theirs)) {
        return true;
    }
    if is_none(ours) || is_none(theirs) {
        return is_none(ours) && is_none(theirs);
    }
    let nameless = |l: &Leg| matches!(&*l.name, "" | "~");
    if nameless(ours) && nameless(theirs) {
        use PinKind::{Input, Output, PowerIn, PowerOut};
        let is_apart = |a, b| matches!((a, b), (Input | PowerIn, Output | PowerOut) | (Output | PowerOut, Input | PowerIn) | (Input, PowerIn) | (PowerIn, Input));
        return is_family || !is_apart(ours.kind, theirs.kind);
    }
    // Some libraries leave out what others write: the output of an amplifier.
    if nameless(ours) || nameless(theirs) {
        let is_out = |l: &Leg| l.kind == PinKind::Output || meaning(&l.name).starts_with("OUT");
        return is_out(ours) && is_out(theirs);
    }
    // `OUTA`, `1OUT` and `OUT1` of the same place.
    let (a, b) = (meaning(&ours.name), meaning(&theirs.name));
    let sorted = |s: &str| {
        let mut all: Vec<char> = s.chars().map(|c| match c {
            'A' if s.len() > 3 => '1',
            'B' if s.len() > 3 => '2',
            c => c,
        }).collect();
        all.sort_unstable();
        all
    };
    a == b || sorted(&a) == sorted(&b) || is_input_of_amplifier(&a, &b)
}

/// `+` and `+IN1` or `IN1+`.
fn is_input_of_amplifier(a: &str, b: &str) -> bool {
    let sign = |s: &str| {
        let is_input = s.len() == 1 || s.contains("IN");
        is_input.then(|| s.chars().find(|c| matches!(c, '+' | '-'))).flatten()
    };
    sign(a).is_some() && sign(a) == sign(b)
}

/// How the pins of another part, or of another package, come to the nets of this one: by what they
/// mean. Also tells what changes by that, or why it can't be done.
pub fn lay(
    ours: &BTreeMap<String, Leg>,
    theirs: &BTreeMap<String, Leg>,
    is_supply: bool,
) -> Result<(Vec<Wire>, Vec<Note>), Refused> {
    let refuse = |text: String| Err(Refused::new(Reason::Pins, text));
    let key = |l: &Leg| -> (u32, String) {
        let name = meaning(&l.name);
        let is_nameless = matches!(&*l.name, "" | "~");
        // The pins of gates and amplifiers often have no names, but a direction.
        let name = match l.kind {
            PinKind::Output if is_nameless => "OUT".to_owned(),
            _ if is_nameless => "~".to_owned(),
            _ => name,
        };
        (l.unit, name)
    };
    let is_none = Leg::is_none;
    // Two pins of one name on different nets, such as the inputs of a gate without names.
    let same_net = |a: &Leg, b: &Leg| a.net.is_some() && a.net == b.net;
    let of = |all: &'_ BTreeMap<String, Leg>, want: &(u32, String)| -> Vec<String> {
        let mut out: Vec<String> = all.iter().filter(|(_, l)| !is_none(l) && key(l) == *want).map(|(n, _)| n.clone()).collect();
        out.sort_by_key(|n| (n.len(), n.clone()));
        out
    };
    let is_rail = |name: &str| matches!(name, "GND" | "EP" | "IN" | "OUT" | "VCC" | "SW" | "D" | "S");
    let (mut wires, mut notes, mut used) = (Vec::new(), Vec::new(), Vec::<String>::new());
    let named = |want: &[&str]| {
        let found = ours.iter().filter(|(_, l)| !is_none(l)).find(|(_, l)| want.contains(&&*meaning(&l.name)));
        found.map(|(n, _)| n.clone())
    };
    for (number, leg) in theirs {
        let mut wire = |to: Option<String>| wires.push(Wire::of(number, leg, to));
        if is_none(leg) {
            wire(None);
            continue;
        }
        let want = key(leg);
        let mut same = of(ours, &want);
        // One library has units, the other one draws it whole.
        if same.is_empty() {
            let name = |l: &Leg| key(l).1;
            same = ours.iter().filter(|(_, l)| !is_none(l) && name(l) == want.1).map(|(n, _)| n.clone()).collect();
            if same.len() > 1 && !is_rail(&want.1) && !same.iter().all(|n| same_net(&ours[n], &ours[&same[0]])) {
                return refuse(format!("nobody can tell which pin its pin {number} ({}) is", leg.name));
            }
        }
        if same.is_empty() {
            let amplifier = ours.iter().filter(|(_, l)| l.unit == leg.unit && is_input_of_amplifier(&meaning(&l.name), &want.1));
            same = amplifier.map(|(n, _)| n.clone()).collect();
        }
        if let Some(first) = same.first() {
            let group = of(theirs, &want);
            let at = group.iter().position(|n| n == number).unwrap_or(0);
            let is_alike = is_rail(&want.1) || same.iter().all(|n| same_net(&ours[n], &ours[first]));
            let to = if same.len() == 1 {
                if group.len() > 1 && !is_rail(&want.1) {
                    return refuse(format!("it has {} pins {} and yours has one", group.len(), leg.name));
                }
                first.clone()
            } else if group.len() == same.len() {
                same[at].clone()
            } else if is_alike {
                same[at.min(same.len() - 1)].clone()
            } else {
                return refuse(format!("nobody can tell which pin its pin {number} ({}) is", leg.name));
            };
            if group.len() < same.len() {
                used.extend(same.iter().cloned());
            }
            used.push(to.clone());
            wire(Some(to));
            continue;
        }
        // It has something that the old one lacks.
        let name = leg.name.replace(['{', '}'], "");
        match &*want.1 {
            "GND" | "EP" if named(&["GND"]).is_some() => {
                let ground = named(&["GND"]);
                if want.1 == "EP" {
                    notes.push(Note::other(Topic::Pins, "its pad below goes to ground, which also cools it"));
                }
                wire(ground);
            }
            "EN" if is_supply && named(&["IN"]).is_some() => {
                notes.push(Note::other(Topic::Pins, format!("its pin {name} goes to the input, so that it is always on")));
                wire(named(&["IN"]));
            }
            "SNS" if named(&["OUT"]).is_some() => {
                notes.push(Note::other(Topic::Pins, format!("its pin {name} goes to the output")));
                wire(named(&["OUT"]));
            }
            "BYP" | "PG" | "SS" | "SS/TR" | "CSS" => {
                let what = if want.1 == "BYP" { "a capacitor there would only make it quieter" } else { "your circuit doesn't need it" };
                notes.push(Note::other(Topic::Pins, format!("its pin {name} stays open: {what}")));
                wire(None);
            }
            "CS" if is_supply && leg.name.to_uppercase().contains("SS") => {
                notes.push(Note::other(Topic::Pins, format!("its pin {name} stays open: it then starts as fast as it can")));
                wire(None);
            }
            _ if matches!(leg.kind, PinKind::OpenCollector) => {
                notes.push(Note::other(Topic::Pins, format!("its pin {name} stays open: your circuit doesn't need it")));
                wire(None);
            }
            _ => return refuse(format!("it has a pin {name} ({number}) that your circuit has nothing for")),
        }
    }
    for (number, leg) in ours {
        if leg.is_open || is_none(leg) || used.contains(number) || used.iter().any(|n| same_net(&ours[n], leg)) {
            continue;
        }
        let name = leg.name.replace(['{', '}'], "");
        match &*meaning(&leg.name) {
            "GND" | "EP" => {}
            "BYP" | "SS" => notes.push(Note::other(Topic::Pins, format!("what hangs on {name} ({number}) is not needed any more"))),
            "CS" if is_supply => notes.push(Note::other(Topic::Pins, format!("what hangs on {name} ({number}) is not needed any more"))),
            "EN" if is_supply && leg.net.is_none() => {
                notes.push(Note::less(Topic::Pins, "it has no pin to switch it off"));
            }
            "EN" if is_supply => return refuse("it has no pin to switch it off, and your circuit does that".to_owned()),
            _ => return refuse(format!("it has nothing like pin {name} ({number}), which your circuit uses")),
        }
    }
    Ok((wires, notes))
}
