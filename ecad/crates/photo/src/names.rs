//! What parts and nets are called.

use crate::board::{Named, Names};
use crate::nets::Nets;
use crate::parts::Part;
use crate::pieces::Pieces;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What a part is, as far as its form tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Resistor,
    Capacitor,
    Inductor,
    Diode,
    Led,
    Crystal,
    Transistor,
    Fuse,
    Switch,
    Connector,
    Chip,
    /// Two pads that a resistor, a capacitor or a coil could stand on.
    TwoPads,
}

impl Kind {
    pub fn letters(self) -> &'static str {
        match self {
            Kind::Resistor => "R",
            Kind::Capacitor => "C",
            Kind::Inductor => "L",
            Kind::Diode | Kind::Led => "D",
            Kind::Crystal => "Y",
            Kind::Transistor => "Q",
            Kind::Fuse => "F",
            Kind::Switch => "SW",
            Kind::Connector => "J",
            Kind::Chip => "U",
            Kind::TwoPads => "Z",
        }
    }

    /// By the letters that boards have printed beside parts.
    pub fn of_reference(reference: &str) -> Option<Kind> {
        let letters: String = reference.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        Some(match letters.to_ascii_uppercase().as_str() {
            "R" | "RN" | "RV" | "VR" => Kind::Resistor,
            "C" | "CP" => Kind::Capacitor,
            "L" | "FB" => Kind::Inductor,
            "LED" => Kind::Led,
            "D" | "ZD" => Kind::Diode,
            "Y" | "X" | "XTAL" => Kind::Crystal,
            "Q" | "T" | "TR" => Kind::Transistor,
            "F" => Kind::Fuse,
            "S" | "SW" | "K" => Kind::Switch,
            "J" | "P" | "CN" | "CON" | "H" | "JP" => Kind::Connector,
            "U" | "IC" => Kind::Chip,
            _ => return None,
        })
    }

    fn of_id(id: &str) -> Option<Kind> {
        let (library, name) = id.split_once(':')?;
        let starts = |all: &[&str]| all.iter().any(|s| library.starts_with(s));
        Some(if starts(&["Resistor", "Potentiometer", "Varistor"]) {
            Kind::Resistor
        } else if starts(&["Capacitor"]) {
            Kind::Capacitor
        } else if starts(&["Inductor", "Ferrite"]) {
            Kind::Inductor
        } else if starts(&["Diode"]) {
            Kind::Diode
        } else if starts(&["LED"]) {
            Kind::Led
        } else if starts(&["Crystal"]) {
            Kind::Crystal
        } else if starts(&["Fuse"]) {
            Kind::Fuse
        } else if starts(&["Button"]) {
            Kind::Switch
        } else if starts(&["Connector", "TerminalBlock", "Jumper", "Battery", "Socket"]) {
            Kind::Connector
        } else if starts(&["Package_TO"]) && ["SOT-23", "SOT-323", "SOT-223", "SC-59", "SC-70", "SOT-523", "TO-92", "TO-126", "TO-220-3", "TO-252", "TO-247"].iter().any(|s| name.starts_with(s)) && !["-5", "-6", "-8"].iter().any(|s| name.contains(s)) {
            Kind::Transistor
        } else {
            Kind::Chip
        })
    }

    pub fn of(part: &Part) -> Kind {
        if part.id.is_empty() {
            return if part.pads.len() == 2 { Kind::TwoPads } else { Kind::Connector };
        }
        let first = Kind::of_id(&part.id).unwrap_or(Kind::Chip);
        // Footprints for resistors, capacitors and coils of one size have the same pads.
        let small = [Kind::Resistor, Kind::Capacitor, Kind::Inductor, Kind::Fuse];
        let others: HashSet<Kind> = part.alike.iter().filter_map(|i| Kind::of_id(i)).chain([first]).collect();
        if part.pads.len() == 2 && small.contains(&first) && others.iter().filter(|k| small.contains(k)).count() > 1 { Kind::TwoPads } else { first }
    }
}

/// Names for all nets and parts. `read` has what the print beside a part says, by its index.
pub fn give(pieces: &Pieces, parts: &[Part], read: &HashMap<usize, String>) -> (Names, Vec<Kind>, Option<u32>) {
    let mut out = Names::default();
    // Copper of a net, and how many pads it has.
    let mut of: BTreeMap<u32, (f64, usize)> = BTreeMap::new();
    for a in pieces.areas.iter().filter(|a| a.net != Nets::NONE) {
        of.entry(a.net).or_default().0 += a.size;
    }
    for p in pieces.pads.iter().filter(|p| p.net != Nets::NONE) {
        of.entry(p.net).or_default().1 += 1;
    }
    let board = pieces.wide * pieces.high;
    // Ground is on nearly each board the largest area, with many pads on it.
    let most = of.values().map(|v| v.1).max().unwrap_or(0);
    let ground = of.iter().filter(|(_, v)| v.0 > board * 0.15 && v.1 * 2 >= most && v.1 > 2).max_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|(n, _)| *n);
    let mut count = 0;
    for (n, (_, pads)) in &of {
        if Some(*n) == ground {
            out.nets.insert(*n, "GND".into());
        } else if *pads > 0 {
            count += 1;
            out.nets.insert(*n, format!("N{count}"));
        }
    }
    let mut kinds: Vec<Kind> = parts.iter().map(Kind::of).collect();
    let mut used: HashSet<String> = HashSet::new();
    out.parts = vec![Named::default(); parts.len()];
    for (k, text) in (0..parts.len()).filter_map(|k| Some((k, read.get(&k)?))) {
        if used.insert(text.to_uppercase()) {
            out.parts[k] = Named { reference: text.clone(), value: String::new(), is_read: true };
            if let Some(kind) = Kind::of_reference(text) {
                // The print knows better than the pads, but two pads are no chip.
                kinds[k] = match (kind, kinds[k]) {
                    (Kind::Diode, Kind::Led) => Kind::Led,
                    (Kind::Transistor, _) if parts[k].pads.len() == 2 => kinds[k],
                    (Kind::Chip, _) if parts[k].pads.len() == 2 => kinds[k],
                    _ => kind,
                };
            }
        }
    }
    // The rest from the top left on, as people number parts.
    let mut order: Vec<usize> = (0..parts.len()).filter(|k| out.parts[*k].reference.is_empty()).collect();
    order.sort_by(|a, b| {
        let key = |k: usize| (parts[k].back, (parts[k].at.1 / 5.0) as i32);
        key(*a).cmp(&key(*b)).then(parts[*a].at.0.total_cmp(&parts[*b].at.0))
    });
    let mut next: HashMap<&str, u32> = HashMap::new();
    for k in order {
        let letters = kinds[k].letters();
        let n = next.entry(letters).or_insert(1);
        while used.contains(&format!("{letters}{n}")) {
            *n += 1;
        }
        let name = format!("{letters}{n}");
        used.insert(name.clone());
        out.parts[k].reference = name;
    }
    for (k, p) in parts.iter().enumerate() {
        let size = p.id.split_once(':').map_or("", |i| i.1);
        out.parts[k].value = match kinds[k] {
            Kind::TwoPads => "R, C or L?".into(),
            Kind::Chip | Kind::Connector | Kind::Transistor if !size.is_empty() => size.split('_').next().unwrap_or(size).to_owned(),
            _ => "?".into(),
        };
    }
    (out, kinds, ground)
}
