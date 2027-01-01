//! What a part says about its pins, and which pad each of them is.

use crate::tree::Node;
use std::collections::HashMap;

/// A pin of a part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin<'a> {
    /// The number of its pad in the footprint. It need not be the number of the pin.
    pub pad: i64,
    /// What its pad is called, if not by its number.
    pub name: Option<&'a str>,
    /// What is written beside it on the sheet.
    pub shown: &'a str,
    /// What it does.
    pub label: &'a str,
    pub kind: &'a str,
    /// The gate it is of, and the number of the terminal there.
    pub gate: &'a str,
    pub terminal: i64,
}

/// All pins of a part.
pub fn pins(part: &Node) -> Vec<Pin<'_>> {
    let mut out: Vec<Pin> = Vec::new();
    // The part can have pins of its own beside those of its definition.
    for (from, name) in [(part.get("PARTDEFINITION"), "PARTDEFINITIONPIN"), (Some(part), "PARTPIN")] {
        for p in from.into_iter().flat_map(|n| n.all(name)) {
            let get = |k: &str| p.get(k).map(|n| n.text(0).trim()).filter(|n| !n.is_empty());
            let identifier = get("PINIDENTIFIER");
            let term = p.get("PINTERM");
            let pin = Pin {
                pad: identifier.and_then(|i| i.parse().ok()).unwrap_or(p.int(0)),
                name: get("PINNAME").or(identifier.filter(|i| !is_number(i))),
                shown: get("PINNAME").or(identifier).unwrap_or(p.text(0)),
                label: get("PINLABEL").unwrap_or_default(),
                kind: get("PINTYPE").unwrap_or_default(),
                gate: term.map_or("", |t| t.text(0)),
                terminal: term.map_or(p.int(0), |t| t.int(1)),
            };
            match out.iter_mut().find(|o| o.pad == pin.pad) {
                Some(known) if name == "PARTPIN" => {
                    known.name = pin.name.or(known.name);
                }
                Some(_) => {}
                None => out.push(pin),
            }
        }
    }
    out
}

/// The names of pads that are not called by their number.
pub fn pad_names(part: Option<&Node>) -> HashMap<i64, String> {
    let pins = part.map(pins).unwrap_or_default();
    pins.into_iter().filter_map(|p| Some((p.pad, p.name?.to_owned()))).collect()
}

pub fn is_number(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_digit())
}
