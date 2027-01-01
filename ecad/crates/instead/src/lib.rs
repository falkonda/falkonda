//! Parts that can stand in for another one, when that is sold out or too dear.
//!
//! A stand-in does the same. Best is one with the same package and the same pins, then one on the same
//! pads whose pins mean something else, then one in another package. Its figures are compared as far as
//! descriptions and data sheets tell them. What they don't tell is not known here either, so a person
//! still compares the two data sheets. Whether it does on one board is the matter of `ecad-trade`.

mod legs;
mod makers;
mod nature;
mod note;
mod package;
mod shelf;
mod words;

pub use legs::Wire;
pub use makers::{Named, all as named_by_makers, is_of, named_by};
pub use note::{Limits, Note, Range, Reason, Refused, Topic};
pub use package::is_same as is_same_package;
pub use shelf::Shelf;
pub use words::{Unit, written};

use ecad_library::{Facts, SymbolInfo, facts};
use ecad_schematic::{Edit, EditError, NewPin};
use ecad_sexpr::{Doc, NodeId};
use legs::Leg;
use nature::Nature;
use std::collections::BTreeMap;

/// The part that something else is wanted for.
#[derive(Clone, Debug)]
pub struct Original {
    /// Its value or name.
    pub name: String,
    /// `Library:Name` of its symbol.
    pub id: String,
    /// Its reference in the design, or nothing.
    pub reference: String,
    pub package: String,
    info: SymbolInfo,
    legs: BTreeMap<String, Leg>,
}

/// How a part comes into the place of another one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Way {
    /// The same pads, each pin where it was.
    Same,
    /// The same pads, but some pins are on other nets.
    Pins,
    /// Another package: its tracks are laid anew.
    Package,
}

/// A part that can stand in.
#[derive(Clone, Debug)]
pub struct StandIn {
    /// `Library:Name`.
    pub id: String,
    /// What to order, as far as the library knows it.
    pub name: String,
    pub description: String,
    pub datasheet: String,
    /// The library draws both from the same symbol, so they belong to one family.
    pub is_family: bool,
    pub notes: Vec<Note>,
    /// How much of the original's ratings it reaches, at the worst: 0.8 for 800 mA instead of 1 A.
    pub share: f64,
    pub way: Way,
    pub footprint: String,
    /// Each of its pins, with the one of the old part whose net it takes.
    pub wires: Vec<Wire>,
    /// What it needs and bears.
    pub limits: Limits,
    /// The maker who names it as a replacement.
    pub named_by: Option<&'static Named>,
}

impl StandIn {
    /// Nothing that is known speaks against it.
    pub fn is_good(&self) -> bool {
        !self.notes.iter().any(|n| n.is_less)
    }
}

/// Puts a stand-in into the place of a symbol on a page. `source` is its symbol, which is drawn if
/// all pins are where they were. Else the old drawing stays, with the pins of the new part on the old
/// wires. What the old one was ordered by, in the fields `ordered`, goes.
pub fn put(
    page: &mut Edit,
    node: NodeId,
    new: &StandIn,
    source: &Doc,
    ordered: &[String],
) -> Result<(), EditError> {
    let is_drawn = page.exchange_symbol(node, source, &new.id)?;
    if !is_drawn && new.way != Way::Same {
        let pin = |w: &Wire| NewPin { number: w.pin.clone(), name: w.name.clone(), kind: w.kind, at: w.to.clone() };
        page.exchange_pins(node, &new.id, &new.wires.iter().map(pin).collect::<Vec<_>>())?;
    }
    page.set_field(node, "Value", &new.name)?;
    if new.way == Way::Package {
        page.set_field(node, "Footprint", &new.footprint)?;
    }
    let has = |page: &Edit, name: &str| {
        let symbol = page.page().symbols.iter().find(|s| s.node == node);
        symbol.and_then(|s| s.fields.iter().find(|f| f.name == name)).map(|f| f.node)
    };
    for (name, value) in [("Datasheet", &new.datasheet), ("Description", &new.description)] {
        if has(page, name).is_some() {
            page.set_field(node, name, value)?;
        }
    }
    let old: Vec<NodeId> = ordered.iter().filter_map(|name| has(page, name)).collect();
    if old.is_empty() { Ok(()) } else { page.delete(&old) }
}

/// Why there is nothing to look for.
#[derive(Clone, PartialEq, Debug)]
pub enum Unknown {
    /// The design or the libraries have no such part.
    Missing,
    /// Resistors, connectors and the like: any of the same value and size will do.
    Plain,
    /// Nothing says what it does.
    NoWords,
    /// It gives a voltage, or keeps data, and nothing says how much.
    NoFigure,
    NoPackage,
}

impl std::fmt::Display for Unknown {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Unknown::Missing => "there is no such part",
            Unknown::Plain => "any part of the same value and size will do",
            Unknown::NoWords => "no library says what this part does",
            Unknown::NoFigure => "no library says its voltage or size, so nothing can be compared",
            Unknown::NoPackage => "this part has no footprint yet",
        })
    }
}

impl Original {
    /// What its data sheet tells in numbers.
    fn facts(&self) -> Option<&'static Facts> {
        facts(&format!("{} {}", self.name, self.info.name))
    }

    fn nature(&self) -> Nature {
        Nature::of(&self.id, &self.info, &self.name, self.facts())
    }

    /// What it needs and bears.
    pub fn limits(&self) -> Limits {
        self.nature().limits(self.facts())
    }

    /// Whether it does this, such as `linear regulator`, `step down`, `MOSFET` or `Schottky`.
    pub fn does(&self, job: &str) -> bool {
        self.nature().does(job)
    }

    /// Whether it is a single transistor or diode.
    pub fn is_single(&self) -> bool {
        self.nature().is_single()
    }

    /// Whether it makes a supply.
    pub fn is_supply(&self) -> bool {
        self.nature().is_supply()
    }

    /// The numbers of its pins, with [what each is for](Wire::means).
    pub fn pins(&self) -> impl Iterator<Item = (&str, String)> {
        self.legs.iter().map(|(n, l)| (n.as_str(), legs::meaning(&l.name)))
    }

    /// What only the data sheets tell, and matters for a part of this kind.
    pub fn to_compare(&self) -> &'static str {
        let nature = Nature::of(&self.id, &self.info, &self.name, self.facts());
        let all = [
            ("MOSFET", "the gate voltage it needs, and its resistance when on"),
            ("NPN", "its gain, and how it bears heat"),
            ("PNP", "its gain, and how it bears heat"),
            ("Zener", "its tolerance and power"),
            ("Schottky", "the voltage it loses, its leakage and how fast it is"),
            ("rectifier", "the voltage it loses, its leakage and how fast it is"),
            ("switching diode", "the voltage it loses, its leakage and how fast it is"),
            ("protection", "its clamping voltage and capacitance"),
            ("reference", "its tolerance"),
            ("linear regulator", "the voltage it loses, and the capacitors it needs"),
            ("step down", "its coil, capacitors and compensation"),
            ("step up", "its coil, capacitors and compensation"),
            ("operational amplifier", "its supply, and how near its inputs and outputs come to it"),
            ("comparator", "its supply and kind of output"),
            ("CAN", "its supply and the voltage of its logic pins"),
            ("RS-485", "its supply and speed"),
            ("flash", "its commands and speed"),
            ("processor", "its memory, and whether your program must be built again"),
        ];
        let known = all.iter().find(|(job, _)| nature.does(job)).map(|a| a.1);
        known.unwrap_or("its supply, limits and timing")
    }

    /// Looks for another package than the usual one of the library.
    pub fn in_package(self, package: &str) -> Original {
        Original { package: package.to_owned(), ..self }
    }
}
