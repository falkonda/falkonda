//! Kinds of parts that could be fewer: the same value written in two ways, and resistors near each other whose exact
//! value nothing depends on.

use ecad_bench::all_pins;
use ecad_board::{Board, Footprint};
use ecad_fab::parts_lines;
use ecad_roles::value::number;
use ecad_roles::{Drawn, Kind, NetKind, PadRef, Roles};
use ecad_schematic::{Design, PinKind};
use ecad_say::{Said, say};
use ecad_table::short;
use std::collections::BTreeMap;

/// Parts that get the value of others, so that they become one kind.
#[derive(Clone, PartialEq, Debug)]
pub struct Join {
    /// Their places in the board.
    pub parts: Vec<usize>,
    pub names: Vec<String>,
    pub from: String,
    pub to: String,
    /// Other parts that have that value already.
    pub like: Vec<String>,
    /// Fields that change with it, such as the order number.
    pub fields: Vec<(String, String)>,
    /// It was only written differently.
    pub is_same: bool,
}

impl Join {
    /// What happens to these parts, in one line.
    pub fn words(&self) -> Said {
        let (names, like) = (short(&self.names), short(&self.like));
        if self.from != self.to {
            // Whoever sees the order number notices a dear part.
            let first = self.fields.iter().find(|f| !f.1.trim().is_empty());
            let words = say!("{names}: {} becomes {}, as {like}", self.from, self.to);
            return match first {
                Some((name, value)) => words.then(Said::name(format!("{name} {}", value.trim())), ", "),
                None => words,
            };
        }
        let fields: Vec<&str> = self.fields.iter().map(|f| f.0.as_str()).collect();
        say!("{names}: {}, gets the {} of {like}", self.from, fields.join(", "))
    }
}

/// One line of the parts list, as far as its value is clear.
struct Sort {
    parts: Vec<usize>,
    names: Vec<String>,
    text: String,
    package: String,
    kind: Kind,
    value: f64,
    more: Vec<String>,
}

/// The value if nothing else stands beside it. `100n 50V` asks for more than a value.
fn pure(kind: Kind, text: &str) -> Option<f64> {
    let text = text.trim().replace(['Ω', 'Ω'], "R").replace(['µ', 'μ'], "u");
    let text = text.replace("ohms", "R").replace("ohm", "R").replace("Ohm", "R");
    let letters: String = text.chars().filter(|c| !c.is_ascii_digit() && !matches!(c, '.' | ',' | ' ')).collect();
    let is_clear = match kind {
        Kind::Resistor => matches!(&*letters, "" | "R" | "r" | "k" | "K" | "M" | "kR" | "KR" | "MR"),
        Kind::Capacitor => matches!(&*letters, "p" | "n" | "u" | "pF" | "nF" | "uF" | "PF" | "NF" | "UF"),
        Kind::Inductor => matches!(&*letters, "n" | "u" | "m" | "nH" | "uH" | "mH"),
        _ => false,
    };
    // Digits after a unit of two letters or after a space are something else.
    let ends = text.trim_end_matches(|c: char| c.is_ascii_digit());
    let is_odd = ends.len() < text.len() && ends.ends_with(['F', 'H', ' ']);
    let value = number(&text).filter(|v| *v > 0.0 && v.is_finite());
    value.filter(|_| is_clear && !is_odd && text.split(' ').filter(|w| w.starts_with(|c: char| c.is_ascii_digit())).count() == 1)
}

/// The package of a part without what only its pads are about. The same part fits on all of them.
fn body(name: &str) -> &str {
    let end = ["_Pad", "_HandSolder"].iter().filter_map(|w| name.find(w)).min();
    &name[..end.unwrap_or(name.len())]
}

/// What sort of part it is by the name of its package: `C` or `CP`. `None` for several in one.
fn family(package: &str) -> Option<&str> {
    (!package.contains("Array")).then(|| package.split('_').next().unwrap_or(package))
}

fn sorts<'a>(board: &'a Board, roles: &Roles) -> (Vec<&'a str>, Vec<Sort>) {
    let (fields, lines) = parts_lines(board);
    let sort = |l: ecad_fab::PartsLine<'_>| {
        let kind = roles.parts[*l.of.first()?].kind;
        let value = pure(kind, &l.value)?;
        let package = body(l.package).to_owned();
        Some(Sort { value, parts: l.of, names: l.references, text: l.value, package, kind, more: l.more })
    };
    (fields, lines.into_iter().filter_map(sort).collect())
}

/// Words in the name of a pin or net that mean that a resistor there sets something, or carries a bus whose speed
/// depends on it.
const SETS: [&str; 41] = [
    "SDA", "SCL", "I2C", "SMB", "WIRE", "DQ", "CC", "SET", "PROG", "ADJ", "FB", "SENSE", "SNS", "COMP", "ILIM", "LIM", "REF", "REXT",
    "BIAS", "OSC", "FREQ", "RT", "NTC", "TS", "TEMP", "VID", "ADDR", "AIN", "ADC_", "OVP", "UVLO", "TRIP", "GAIN", "RG", "TIMER", "USB",
    "ID", "MODE", "DIV", "RSET", "IMON",
];
/// Names of pins that only know high and low.
const LEVELS: [&str; 30] = [
    "GPIO", "RESET", "RST", "NRST", "BOOT", "CS", "NCS", "CSN", "SS", "WP", "HOLD", "INT", "IRQ", "TDI", "TDO", "TMS", "TCK", "TRST", "SWDIO", "SWCLK",
    "OE", "WE", "CE", "EN", "TX", "RX", "TXD", "RXD", "SHDN", "WAKE",
];

fn words(name: &str) -> Vec<String> {
    let split = name.to_uppercase().replace("RESET", "RST");
    split.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

fn sets(name: &str) -> bool {
    words(name).iter().any(|w| {
        let w = w.trim_end_matches(|c: char| c.is_ascii_digit());
        SETS.iter().any(|s| if s.len() > 2 { w.contains(s.trim_end_matches('_')) } else { w == *s || w.trim_start_matches('V') == *s })
    })
}

/// A pin of a processor such as `PA3`, `P0.12` or `IO7`, or one that only knows high and low.
fn is_level(name: &str) -> bool {
    words(name).iter().any(|w| {
        let digits = w.chars().rev().take_while(char::is_ascii_digit).count();
        let (head, number) = w.split_at(w.len() - digits);
        let is_port = !number.is_empty() && (matches!(head, "IO" | "P" | "GP" | "GPIO") || head.len() == 2 && head.starts_with('P') && head.as_bytes()[1].is_ascii_alphabetic());
        is_port || LEVELS.contains(&head) || LEVELS.contains(&head.trim_start_matches('N'))
    })
}

/// What a resistor does, if its exact value is not what matters.
enum Role {
    /// Holds a pin high or low.
    Holds,
    /// Limits the current of a light.
    Light,
}

fn role(board: &Board, roles: &Roles, part: usize) -> Option<Role> {
    let own = &roles.parts[part];
    let [a, b] = own.pads.as_slice() else { return None };
    if [a.net, b.net].iter().any(|n| roles.kind(*n) == NetKind::None) || a.net == b.net {
        return None;
    }
    let others = |net: ecad_board::NetId| -> Vec<PadRef> {
        roles.nets[net.0 as usize].pads.iter().copied().filter(|r| r.part as usize != part).collect()
    };
    for (here, far) in [(a, b), (b, a)] {
        // Alone with a light: nothing else can measure the voltage between them.
        if let [one] = others(here.net)[..]
            && roles.part(one).kind == Kind::Led
            && roles.part(one).pads.len() == 2
            && roles.nets[far.net.0 as usize].pads.iter().all(|r| roles.part(*r).kind != Kind::Resistor || roles.kind(far.net) != NetKind::Signal || r.part as usize == part)
        {
            return Some(Role::Light);
        }
    }
    let (held, _) = match (roles.kind(a.net), roles.kind(b.net)) {
        (NetKind::Signal, NetKind::Supply | NetKind::Ground) => (a, b),
        (NetKind::Supply | NetKind::Ground, NetKind::Signal) => (b, a),
        _ => return None,
    };
    if sets(&board.nets[held.net.0 as usize]) {
        return None;
    }
    let mut chips = 0;
    for r in others(held.net) {
        let (part, pad) = (roles.part(r), roles.pad(r));
        match part.kind {
            Kind::Chip => {
                let is_digital = matches!(pad.pin, Some(PinKind::Input | PinKind::Output | PinKind::Bidirectional | PinKind::TriState | PinKind::OpenCollector));
                // One that is called after all it can do is a pin of a processor, which measures only where a voltage is divided.
                if !is_digital || !is_level(&pad.function) || (sets(&pad.function) && !is_port(&pad.function)) {
                    return None;
                }
                chips += 1;
            }
            Kind::Connector | Kind::Switch | Kind::TestPoint => {}
            _ => return None,
        }
    }
    (chips > 0).then_some(Role::Holds)
}

/// Whether the name begins with a port, as in `PA3/ADC_IN3`.
fn is_port(name: &str) -> bool {
    let first = name.split(['/', '_', ' ']).next().unwrap_or("");
    first.starts_with(['P', 'G', 'I']) && first.ends_with(|c: char| c.is_ascii_digit()) && is_level(first)
}

/// Whether a resistor with this role may get that value.
fn may(role: &Role, from: f64, to: f64) -> bool {
    let by = to / from;
    match role {
        // Chips have weak ones of their own, which a strong one overcomes and a weak one may not.
        Role::Holds => from >= 1e3 && to >= 1e3 && (0.45..=2.2).contains(&by) && (to <= 1.01e4 || to <= from),
        // A little darker, never much brighter.
        Role::Light => from >= 20.0 && (0.95..=1.5).contains(&by),
    }
}

fn is_exact(f: &Footprint) -> bool {
    f.field("Tolerance").is_some_and(|t| {
        let percent = t.trim().trim_start_matches(['±', '+', '-', '/']).trim_end_matches('%').trim().parse::<f64>();
        percent.is_ok_and(|p| p < 1.0)
    })
}

/// Fields that the parts of a line need to become like those of another, or `None` if the two ask for different things.
fn fields_to(fields: &[&str], from: &Sort, to: &Sort, is_same: bool) -> Option<Vec<(String, String)>> {
    let mut out = Vec::new();
    for ((name, a), b) in fields.iter().zip(&from.more).zip(&to.more).filter(|((_, a), b)| a != b) {
        let is_limit = ["toleran", "volt", "power", "watt", "dielectric", "temp", "rating"].iter().any(|w| name.to_lowercase().contains(w));
        if !a.is_empty() && (is_same || is_limit) || a.is_empty() && is_limit {
            return None;
        }
        out.push(((*name).to_owned(), b.clone()));
    }
    Some(out)
}

/// The parts of a value with the same package.
pub(crate) struct Packed {
    pub package: String,
    pub names: Vec<String>,
    pub parts: Vec<usize>,
}

/// A value that is there in several packages.
pub(crate) struct InPackages {
    pub value: String,
    pub each: Vec<Packed>,
}

pub(crate) struct Joins {
    /// Written differently, but the same.
    pub same: Vec<Join>,
    pub near: Vec<Join>,
    pub packages: Vec<InPackages>,
    /// How many kinds of parts there are.
    pub kinds: usize,
}

pub(crate) fn joins(board: &Board, design: Option<&Design>) -> Joins {
    let roles = Roles::with_pins(board, &Drawn::default(), &all_pins(board, design));
    let (fields, mut all) = sorts(board, &roles);
    let kinds = parts_lines(board).1.len();
    let near_by = |a: f64, b: f64| (a / b - 1.0).abs() < 1e-6;
    let mut same: Vec<Join> = Vec::new();
    // The most parts stay as they are, and of two with as many the one that says more.
    all.sort_by_key(|s| std::cmp::Reverse((s.parts.len(), s.more.iter().filter(|m| !m.is_empty()).count())));
    let join = |from: &Sort, to: &Sort, fields: Vec<(String, String)>, is_same: bool| Join {
        parts: from.parts.clone(),
        names: from.names.clone(),
        from: from.text.clone(),
        to: to.text.clone(),
        like: to.names.clone(),
        fields,
        is_same,
    };
    let mut kept: Vec<Sort> = Vec::new();
    for s in all {
        let into = kept.iter().find_map(|k| {
            let fits = k.kind == s.kind && k.package == s.package && near_by(k.value, s.value);
            fits.then(|| fields_to(&fields, &s, k, true)).flatten().map(|f| (k, f))
        });
        match into {
            // Only their pads differ: one part for whoever buys it.
            Some((k, f)) if f.is_empty() && k.text == s.text => {
                let at = kept.iter().position(|o| std::ptr::eq(o, k)).unwrap_or_default();
                kept[at].parts.extend(&s.parts);
                kept[at].names.extend(s.names);
            }
            Some((k, f)) => same.push(join(&s, k, f, true)),
            None => kept.push(s),
        }
    }
    let mut packages: BTreeMap<(String, String), Vec<&Sort>> = BTreeMap::new();
    for s in &kept {
        let Some(family) = family(&s.package) else { continue };
        packages.entry((format!("{:?} {family}", s.kind), format!("{:.4e}", s.value))).or_default().push(s);
    }
    let packages = packages.into_values().filter_map(|all| {
        let mut each: Vec<Packed> = Vec::new();
        for s in &all {
            match each.iter_mut().find(|e| e.package == s.package) {
                Some(e) => {
                    e.names.extend(s.names.iter().cloned());
                    e.parts.extend(&s.parts);
                }
                None => each.push(Packed { package: s.package.clone(), names: s.names.clone(), parts: s.parts.clone() }),
            }
        }
        (each.len() > 1).then(|| InPackages { value: all[0].text.clone(), each })
    });
    let packages = packages.collect();

    // Kinds with few parts go first. One that others were joined to stays.
    let resistors: Vec<&Sort> = kept.iter().filter(|s| s.kind == Kind::Resistor).collect();
    let mut near: Vec<Join> = Vec::new();
    for from in resistors.iter().rev() {
        let is_target = |s: &Sort| near.iter().chain(&same).any(|j| j.like == s.names);
        if is_target(from) || from.parts.iter().any(|&p| is_exact(&board.footprints[p])) {
            continue;
        }
        let own: Option<Vec<Role>> = from.parts.iter().map(|&p| role(board, &roles, p)).collect();
        let Some(own) = own else { continue };
        let to = resistors.iter().filter(|to| {
            to.package == from.package && !to.parts.iter().any(|&p| is_exact(&board.footprints[p])) && !near_by(to.value, from.value) && near.iter().all(|j| j.names != to.names)
                && own.iter().all(|r| may(r, from.value, to.value))
        });
        let to = to.filter_map(|to| Some((to, fields_to(&fields, from, to, false)?)));
        if let Some((to, f)) = to.min_by_key(|(to, _)| std::cmp::Reverse(to.parts.len())) {
            near.push(join(from, to, f, false));
        }
    }
    Joins { same, near, packages, kinds }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_with_something_beside_it_is_not_clear() {
        for (text, ohms) in [("10k", 1e4), ("10K", 1e4), ("4k7", 4700.0), ("4.7 kΩ", 4700.0), ("330", 330.0), ("0R1", 0.1), ("1M", 1e6)] {
            let is = pure(Kind::Resistor, text).expect(text);
            assert!((is / ohms - 1.0).abs() < 1e-9, "{text} {is}");
        }
        for text in ["10k 0.1%", "10m", "NTC 10k", "R_US", "", "0", "10k/1W", "2x10k"] {
            assert_eq!(pure(Kind::Resistor, text), None, "{text}");
        }
        assert!((pure(Kind::Capacitor, "0.1uF").unwrap() / 1e-7 - 1.0).abs() < 1e-9);
        for text in ["100n 50V", "100nF/16V", "22", "10uF25V", "100n X7R"] {
            assert_eq!(pure(Kind::Capacitor, text), None, "{text}");
        }
    }

    #[test]
    fn pins_that_measure_are_left_alone() {
        for name in ["PA3", "P0.12", "IO7", "GPIO4", "~{RESET}", "NRST", "EN", "PA3/ADC_IN3"] {
            assert!(is_level(name), "{name}");
        }
        for name in ["ISET", "RT", "FB", "VREF", "COMP", "CC1", "SDA", "PROG", "ILIM", "TS", "MODE0", "VSENSE"] {
            assert!(sets(name), "{name}");
        }
        assert!(!sets("RESET") || is_level("RESET"));
    }
}
