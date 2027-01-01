//! What a part is for the simulation, in the fields that ours and that of KiCad read.

use ecad_say::word;
use crate::library::{Libraries, Place};
use crate::made;
use crate::shelf::{Files, Known, Origin, field};
use crate::text;
use ecad_import::schematic::Field;
use ecad_import::{Level, Report};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// The attributes that go into a netlist, in their order there.
pub const PARTS: [&str; 5] = ["SpiceModel", "Value", "Value2", "SpiceLine", "SpiceLine2"];

/// A part with all that is said about it.
pub struct About<'a> {
    pub name: &'a str,
    pub known: &'a Known,
    /// For [`PARTS`].
    pub values: [String; 5],
    /// Those of its pins that go anywhere, by their numbers.
    pub connected: BTreeSet<String>,
    /// Whether it is a coil in a loop without any resistance.
    pub in_loop: bool,
}

/// The models of a design.
pub struct Models<'a> {
    pub files: &'a Files<'a>,
    pub libraries: Libraries,
    /// Those that are made here, by their names.
    pub made: BTreeMap<String, String>,
    /// The file for them.
    pub file: String,
    /// The parameters that have a value, in small letters.
    pub params: HashSet<String>,
    pub report: &'a mut Report,
}

/// A text between quotes in the field `Sim.Params`.
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Says that SPICE gets a line with this text.
fn line(letter: char, model: &str, numbers: &[&str], library: Option<&str>) -> Vec<Field> {
    let library = library.map_or(String::new(), |l| format!(" lib={}", quoted(l)));
    let model = &text::micro(model);
    let pins: Vec<String> = numbers.iter().enumerate().map(|(i, n)| format!("{n}={}", i + 1)).collect();
    vec![
        field("Sim.Device", "SPICE", true),
        field("Sim.Params", &format!("type={} model={}{library}", quoted(&letter.to_string()), quoted(model)), true),
        field("Sim.Pins", &pins.join(" "), true),
    ]
}

fn native(device: &str, kind: &str, params: &str, pins: &[(&str, &str)]) -> Vec<Field> {
    let pins: Vec<String> = pins.iter().map(|(number, name)| format!("{number}={name}")).collect();
    let mut out = vec![field("Sim.Device", device, true)];
    if !kind.is_empty() {
        out.push(field("Sim.Type", kind, true));
    }
    out.push(field("Sim.Pins", &pins.join(" "), true));
    if !params.is_empty() {
        out.push(field("Sim.Params", params, true));
    }
    out
}

/// What makers write about a capacitor or coil that changes nothing in a circuit.
fn is_only_said(name: &str) -> bool {
    const NAMES: [&str; 14] = ["tol", "pwr", "mfg", "mfr", "pn", "type", "v", "vrms", "irms", "ipk", "vmax", "imax", "dcr", "part"];
    NAMES.iter().any(|n| n.eq_ignore_ascii_case(name))
}

impl Models<'_> {
    /// The value of a part to show, if it has another way of writing here, and its fields for the
    /// simulation.
    pub fn of(&mut self, a: &About) -> (Option<String>, Vec<Field>) {
        let prefix = a.known.drawing.attribute("Prefix").trim().to_owned();
        let Some(letter) = prefix.chars().next().map(|c| c.to_ascii_uppercase()) else { return (None, Vec::new()) };
        if prefix == "jumper" {
            return (None, native("R", "", "r=1u", &[("1", "+"), ("2", "-")]));
        }
        if a.known.drawing.pins.iter().any(|p| p.guessed) {
            // Which pin is which is not known.
            let text = word!("Parts without a model for the simulation, as nobody knows here which of their pins is which");
            self.report.item(Level::Lost, text, format!("{} ({})", a.name, a.known.title));
            return (None, Vec::new());
        }
        let mut numbers: Vec<&str> = a.known.numbers.iter().map(String::as_str).collect();
        numbers.sort_by_key(|n| n.parse::<u32>().unwrap_or(u32::MAX));
        match letter {
            'R' | 'C' | 'L' | 'V' | 'I' => self.simple(a, letter, &numbers),
            'D' | 'Q' | 'J' | 'M' | 'Z' => (None, self.device(a, letter, &prefix, &numbers)),
            'X' => (None, self.subcircuit(a, &numbers)),
            'A' => (None, self.logic(a)),
            _ => {
                let model = self.joined(a);
                if model.to_ascii_lowercase().contains("laplace") {
                    let text = word!("Sources with a formula of Laplace, which the simulation does not know here. A run stops there and says so");
                    self.report.item(Level::Lost, text, a.name);
                }
                (None, if model.is_empty() { Vec::new() } else { line(letter, &model, &numbers, None) })
            }
        }
    }

    /// All that LTspice would write behind the nodes.
    fn joined(&self, a: &About) -> String {
        a.values.iter().map(|v| v.trim()).filter(|v| !v.is_empty() && *v != "\"\"").collect::<Vec<_>>().join(" ")
    }

    /// Resistors, capacitors, coils and sources.
    fn simple(&mut self, a: &About, letter: char, numbers: &[&str]) -> (Option<String>, Vec<Field>) {
        let value = a.values[1].trim();
        let more: Vec<(String, String)> = a.values[2..].iter().flat_map(|v| made::values(v)).filter(|(n, _)| !is_only_said(n)).collect();
        let number = text::number(value);
        let is_named_so = a.name.to_ascii_uppercase().starts_with(letter);
        if letter == 'L' && a.in_loop && !self.joined(a).to_ascii_lowercase().contains("rser") {
            let text = word!("Coils in a loop without any resistance. They have a milliohm for the simulation, as LTspice gives to each");
            self.report.item(Level::Info, text, a.name);
            return (None, line(letter, &format!("{} Rser=1m", self.joined(a)), numbers, None));
        }
        if let Some(number) = number.filter(|_| more.is_empty() && a.values[0].is_empty()) {
            let shown = text::value(number);
            let ends = [(numbers[0], "+"), (numbers[numbers.len() - 1], "-")];
            let fields = match letter {
                _ if is_named_so => Vec::new(),
                'V' | 'I' => native(&letter.to_string(), "DC", "", &ends),
                _ => native(&letter.to_string(), "", "", &ends),
            };
            // People write `10Meg` in LTspice where a value has `10M` here.
            return ((letter != 'V' && letter != 'I' || value != shown).then_some(shown), fields);
        }
        if value.is_empty() && more.is_empty() || value.eq_ignore_ascii_case(&letter.to_string()) {
            let text = word!("Parts without a value, in LTspice too");
            self.report.item(Level::Info, text, a.name);
            return (None, Vec::new());
        }
        let mut model = self.joined(a);
        if letter == 'V' || letter == 'I' {
            // The usual name for a sine is a shorter one.
            let at = model.to_ascii_lowercase().find("sine(").or_else(|| model.to_ascii_lowercase().find("sine ("));
            if let Some(at) = at {
                model.replace_range(at..at + 4, "SIN");
            }
            if model.to_ascii_lowercase().contains("wavefile") {
                let text = word!("Sources that play a sound file, which the simulation can't do here");
                self.report.item(Level::Lost, text, a.name);
                model = "0".to_owned();
            }
        }
        if model.to_ascii_lowercase().contains("hc=") {
            let text = word!("Coils with a core that saturates by the model of Chan, which the simulation does not know here");
            self.report.item(Level::Lost, text, a.name);
        }
        (None, line(letter, &model, numbers, None))
    }

    /// Diodes and transistors.
    fn device(&mut self, a: &About, letter: char, prefix: &str, numbers: &[&str]) -> Vec<Field> {
        let model = self.joined(a);
        let name = model.split_whitespace().next().unwrap_or("").to_owned();
        let known = self.libraries.models.get(&name.to_lowercase()).cloned();
        let (kind, library) = match known {
            Some(kind) => (kind, None),
            None => match self.libraries.standard(&name, self.files) {
                Some((file, kind)) => (kind, Some(file)),
                None => return self.usual(a, letter, prefix, &name),
            },
        };
        if letter == 'M' && numbers.len() == 3 && kind != "vdmos" && kind != "subckt" {
            // LTspice ties the body to the source.
            let mut four = numbers.to_vec();
            four.push(numbers[2]);
            return line(letter, &model, &four, library.as_deref());
        }
        // Some take a whole circuit for one transistor.
        let letter = if kind == "subckt" { 'X' } else { letter };
        line(letter, &model, numbers, library.as_deref())
    }

    /// A model that neither the design nor LTspice on this computer has.
    fn usual(&mut self, a: &About, letter: char, prefix: &str, name: &str) -> Vec<Field> {
        let is = |names: &[&str]| names.iter().any(|n| n.eq_ignore_ascii_case(name));
        let number = |i: usize| a.known.numbers.iter().find(|n| **n == (i + 1).to_string()).map_or("", String::as_str);
        // Those that LTspice makes up by itself have the values that SPICE has.
        match letter {
            'D' if is(&["D", ""]) => native("D", "", "", &[(number(0), "A"), (number(1), "K")]),
            'Q' if is(&["NPN", "PNP"]) => native(&name.to_ascii_uppercase(), "GUMMELPOON", "", &[(number(0), "C"), (number(1), "B"), (number(2), "E")]),
            'J' if is(&["NJF", "PJF"]) => {
                let device = if is(&["NJF"]) { "NJFET" } else { "PJFET" };
                native(device, "SHICHMANHODGES", "", &[(number(0), "D"), (number(1), "G"), (number(2), "S")])
            }
            'M' if is(&["NMOS", "PMOS"]) => {
                let body = if a.known.numbers.len() > 3 { number(3) } else { number(2) };
                native(&name.to_ascii_uppercase(), "MOS1", "", &[(number(0), "D"), (number(1), "G"), (number(2), "S"), (body, "B")])
            }
            _ => {
                let _ = prefix;
                let text = word!("Parts whose model comes with LTspice, which is not on this computer. The simulation takes a usual model for each of them");
                self.report.item(Level::Changed, text, format!("{} ({name})", a.name));
                Vec::new()
            }
        }
    }

    fn subcircuit(&mut self, a: &About, numbers: &[&str]) -> Vec<Field> {
        let is_file = |v: &str| {
            let v = v.to_ascii_lowercase();
            [".lib", ".sub", ".mod", ".cir", ".inc", ".txt", ".sub", ".ckt", ".spi"].iter().any(|e| v.ends_with(e))
        };
        let [first, value, second, ..] = &a.values;
        let mut words: Vec<&str> = Vec::new();
        let mut library = None;
        let of_symbol = a.known.drawing.attribute("ModelFile");
        let file = if is_file(first) { first.as_str() } else { of_symbol };
        if !file.is_empty()
            && let Place::Here(name) | Place::There(name) = self.libraries.bring(file, self.files, self.report)
        {
            library = Some(name);
        }
        if is_file(first) {
            // The second value is the name of the model then, and the first one only shown.
            words.push(if second.trim().is_empty() { value } else { second });
        } else {
            words.extend([first.as_str(), value, second]);
        }
        words.extend(a.values[3..].iter().map(String::as_str));
        let words: Vec<&str> = words.into_iter().map(str::trim).filter(|w| !w.is_empty() && *w != "\"\"").collect();
        let model = words.join(" ");
        let name = model.split_whitespace().next().unwrap_or("").to_owned();
        if self.libraries.models.contains_key(&name.to_lowercase()) {
            return line('X', &model, numbers, library.as_deref());
        }
        let given = model.as_str();
        let title = a.known.title.to_lowercase();
        let own = match title.as_str() {
            "opamp" => Some(made::ideal as fn(&str, &str) -> String),
            t if t.starts_with("universalopamp") => Some(made::amplifier as fn(&str, &str) -> String),
            "ne555" => Some((|name, _| made::timer(name)) as fn(&str, &str) -> String),
            _ => None,
        };
        if let Some(make) = own {
            let base = if title == "opamp" { "ideal_amplifier" } else if title == "ne555" { "timer_555" } else { "amplifier" };
            let mut pins: Vec<&str> = numbers.to_vec();
            pins.truncate(if title == "opamp" { 3 } else { 8 });
            let model = self.make(base, |name| make(name, given));
            let text = word!("Parts that LTspice has its own models for. Here they have models that do the same, written anew, in a file beside the schematic");
            self.report.item(Level::Changed, text, format!("{} ({})", a.name, a.known.title));
            return line('X', &model, &pins, Some(&self.file));
        }
        let text = match a.known.origin {
            Origin::Beside if a.known.drawing.attribute("ModelFile").is_empty() && first.is_empty() => {
                word!("Parts whose model is in no file here")
            }
            Origin::Beside => word!("Parts whose file with the model is not beside the schematic"),
            _ => word!("Chips whose model comes with LTspice. Amplifiers and other usual parts get a usual model in the simulation, others none"),
        };
        self.report.item(Level::Changed, text, format!("{} ({})", a.name, if name.is_empty() { &a.known.title } else { &name }));
        Vec::new()
    }

    /// The name of a model that is made here. Equal ones are there once.
    fn make(&mut self, base: &str, text: impl Fn(&str) -> String) -> String {
        for i in 1.. {
            let name = if i == 1 { base.to_owned() } else { format!("{base}_{i}") };
            let own = text(&name);
            match self.made.get(&name) {
                Some(other) if *other != own => {}
                _ => {
                    self.made.insert(name.clone(), own);
                    return name;
                }
            }
        }
        String::new()
    }

    fn logic(&mut self, a: &About) -> Vec<Field> {
        let pins = a.known.drawing.pins.iter().zip(&a.known.numbers).filter(|(_, n)| a.connected.contains(*n));
        // LTspice's own symbols have other names for the outputs.
        let name = |p: &crate::asy::Pin| match (p.order, p.name.as_str()) {
            (_, "~Q" | "Q" | "COM" | "D" | "S" | "R" | "CLK" | "PRE" | "CLR") => p.name.clone(),
            (Some(6), _) => "~Q".to_owned(),
            (Some(7), _) => "Q".to_owned(),
            (Some(8), _) => "COM".to_owned(),
            (_, name) => name.to_uppercase(),
        };
        let (ends, numbers): (Vec<String>, Vec<&str>) = pins.map(|(p, n)| (name(p), n.as_str())).unzip();
        let kind = a.known.title.to_lowercase();
        // The name of the kind is a value too, where nobody changed it.
        let given: Vec<String> = a.values.iter().flat_map(|v| made::values(v)).filter(|(_, v)| !v.is_empty()).map(|(n, v)| format!("{n}={v}")).collect();
        let given = given.join(" ");
        if made::logic("x", &kind, &given, &ends).is_none() {
            let text = word!("Logic of LTspice that has no model here, so the simulation leaves it out");
            self.report.item(Level::Lost, text, format!("{} ({})", a.name, a.known.title));
            return Vec::new();
        }
        let model = self.make(&format!("logic_{kind}"), |name| made::logic(name, &kind, &given, &ends).unwrap_or_default());
        let text = word!("Logic of LTspice. It has models that do the same here, written anew, in a file beside the schematic");
        self.report.item(Level::Changed, text, format!("{} ({})", a.name, a.known.title));
        line('X', &model, &numbers, Some(&self.file))
    }
}
