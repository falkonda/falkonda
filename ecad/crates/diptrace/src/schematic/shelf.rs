//! The symbols of a schematic. A file holds every part drawn out as it is turned; here parts that
//! look the same get one symbol, and parts of one component are its units.

use ecad_say::word;
use super::drawing::{Drawing, has_sign, join};
use crate::binary::schematic::{Part, Schematic};
use ecad_import::letters::plain;
use ecad_import::schematic::{
    Field, Mirror, PinKind, Power, Symbol, SymbolItem, SymbolThing, Turn,
};
use ecad_import::{Level, Report, Symbols, file_name};
use std::collections::HashMap;

/// What a part is.
pub const PORT: i64 = 2;
pub const CONNECTOR: i64 = 3;
pub const BLOCK: i64 = 4;

/// Numbers of pins are not shown.
const HIDE: i64 = 2;

/// A component, or one of several that share a name and look different.
struct Kind {
    name: String,
    units: Vec<Unit>,
    prefix: String,
    value: String,
    numbers_hidden: bool,
    is_sign: bool,
}

#[derive(Clone)]
struct Unit {
    /// Its number, or no number for the one with the supply.
    label: String,
    name: String,
    drawing: Drawing,
}

#[derive(Clone, Copy, Debug)]
pub struct Stand {
    pub symbol: usize,
    pub unit: u32,
    pub turn: Turn,
}

pub struct Shelf {
    pub symbols: Symbols,
    /// Of each part.
    pub stands: Vec<Stand>,
}

/// Whether a part is only a sign for its net. Such a sign has one pin.
pub fn is_sign(p: &Part) -> bool {
    matches!(p.row.int(22), PORT | CONNECTOR) && p.pins.len() == 1
}

pub fn drawing(p: &Part) -> Drawing {
    Drawing::of_part(&p.pins, &p.shapes)
}

/// Those of all units of a component.
fn drawings(parts: &[&Part]) -> Vec<Drawing> {
    let mut all: Vec<Drawing> = parts.iter().map(|p| drawing(p)).collect();
    let pads = parts.iter().flat_map(|p| &p.pattern.pads).map(|p| (p.row.int(1), p.row.text(4).trim())).collect();
    join(&mut all, parts.iter().flat_map(|p| &p.joined), &pads);
    all
}

/// The letters of a designator.
fn letters_of(name: &str) -> &str {
    name.trim().trim_end_matches(|c: char| !c.is_alphabetic())
}

impl Shelf {
    pub fn new(file: &Schematic, report: &mut Report) -> Shelf {
        // Parts with one designator and one name are units of one component.
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut known: HashMap<(String, &str), usize> = HashMap::new();
        for (i, p) in file.parts.iter().enumerate() {
            let name = p.row.text(14).trim().to_lowercase();
            if name.is_empty() || is_sign(p) {
                groups.push(vec![i]);
                continue;
            }
            let group = *known.entry((name, p.row.text(17))).or_insert(groups.len());
            if group == groups.len() {
                groups.push(Vec::new());
            }
            groups[group].push(i);
        }
        let mut kinds: Vec<Kind> = Vec::new();
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        let mut found: Vec<(usize, usize, Turn)> = vec![(0, 0, Turn::NONE); file.parts.len()];
        for group in &groups {
            let parts: Vec<&Part> = group.iter().map(|i| &file.parts[*i]).collect();
            let key = symbol_name(parts[0]).to_lowercase();
            let same = by_name.entry(key).or_default();
            let fit = same.iter().find_map(|k| Some((*k, fit(&kinds[*k].units, &parts)?)));
            let (kind, (units, places)) = fit.unwrap_or_else(|| {
                same.push(kinds.len());
                kinds.push(Kind::of(parts[0]));
                (kinds.len() - 1, fit_new(&parts))
            });
            kinds[kind].units = units;
            for (i, (unit, turn)) in group.iter().zip(places) {
                found[*i] = (kind, unit, turn);
            }
        }
        let mut symbols = Symbols::default();
        let mut made: Vec<(usize, Vec<u32>)> = Vec::new();
        for k in &kinds {
            for u in &k.units {
                for p in u.drawing.pins.iter().filter(|p| !has_sign(p.look)) {
                    let text = word!("Signs of pins that we don't have, such as the one for hysteresis, are left out");
                    report.item(Level::Lost, text, format!("{} pin {}", k.name, p.number));
                }
            }
            let numbers = k.numbers();
            made.push((symbols.add(k.symbol(&numbers)), numbers));
        }
        let stands = found.into_iter().map(|(kind, unit, turn)| {
            let (symbol, numbers) = &made[kind];
            Stand { symbol: *symbol, unit: numbers[unit], turn }
        });
        Shelf { stands: stands.collect(), symbols }
    }
}

type Fit = (Vec<Unit>, Vec<(usize, Turn)>);

fn turn_of(p: &Part) -> i32 {
    (p.source.int(3) / 10_000) as i32
}

/// The turns that a part may have, the one that is written in the file first.
fn turns(p: &Part) -> impl Iterator<Item = Turn> {
    let own = turn_of(p);
    let all = [None, Some(Mirror::LeftRight)].into_iter();
    all.flat_map(move |m| [0, 90, 180, 270].map(|a| Turn::new(own + a, m)))
}

/// Finds the units that these parts are, and adds those that are not there yet. `None` if one of
/// them looks different.
fn fit(known: &[Unit], parts: &[&Part]) -> Option<Fit> {
    let mut units = known.to_vec();
    let mut places = Vec::new();
    for (p, own) in parts.iter().zip(drawings(parts)) {
        let label = p.row.text(24).trim();
        let name = p.row.text(23).trim();
        match units.iter().position(|u| u.label == label && u.name == name) {
            Some(i) => {
                let turn = turns(p).find(|t| units[i].drawing.turned(*t).is_like(&own))?;
                places.push((i, turn));
            }
            None => {
                let turn = Turn::new(turn_of(p), None);
                let drawing = own.turned(turn.back());
                units.push(Unit { label: label.to_owned(), name: name.to_owned(), drawing });
                places.push((units.len() - 1, turn));
            }
        }
    }
    Some((units, places))
}

/// Parts of one component that look different although they should not each get a unit.
fn fit_new(parts: &[&Part]) -> Fit {
    if let Some(fit) = fit(&[], parts) {
        return fit;
    }
    let one = |(p, own): (&&Part, Drawing)| {
        let turn = Turn::new(turn_of(p), None);
        let drawing = own.turned(turn.back());
        (Unit { label: String::new(), name: p.row.text(23).trim().to_owned(), drawing }, turn)
    };
    let (units, turns): (Vec<Unit>, Vec<Turn>) = parts.iter().zip(drawings(parts)).map(one).unzip();
    (units, turns.into_iter().enumerate().collect())
}

fn symbol_name(p: &Part) -> String {
    let names = [p.row.text(17), p.row.text(13), p.row.text(15), p.pattern.name.text(0)];
    let name = names.into_iter().map(str::trim).find(|n| !n.is_empty());
    let name = file_name(name.unwrap_or(if is_sign(p) { "Net port" } else { "Part" }));
    if name.is_empty() { "Part".to_owned() } else { name }
}

impl Kind {
    fn of(p: &Part) -> Kind {
        let prefix = [p.row.text(16).trim(), letters_of(p.row.text(14))];
        let prefix = prefix.into_iter().find(|n| !n.is_empty()).unwrap_or("U");
        let name = symbol_name(p);
        Kind {
            units: Vec::new(),
            prefix: prefix.to_owned(),
            value: Some(p.row.text(13).trim()).filter(|n| !n.is_empty()).unwrap_or(&name).to_owned(),
            numbers_hidden: p.row.int(28) == HIDE,
            is_sign: is_sign(p),
            name,
        }
    }

    /// The number that each unit has here. Those without one of their own come last.
    fn numbers(&self) -> Vec<u32> {
        let own = |u: &Unit| u.label.parse::<u32>().ok().filter(|n| (1..=1_000).contains(n));
        let mut last = self.units.iter().filter_map(own).max().unwrap_or(0);
        let mut taken = Vec::new();
        self.units
            .iter()
            .map(|u| {
                let number = own(u).filter(|n| !taken.contains(n)).unwrap_or_else(|| {
                    last += 1;
                    last
                });
                taken.push(number);
                number
            })
            .collect()
    }

    fn symbol(&self, numbers: &[u32]) -> Symbol {
        symbol(Look {
            name: &self.name,
            prefix: &self.prefix,
            value: &self.value,
            numbers_hidden: self.numbers_hidden,
            is_sign: self.is_sign,
            units: self.units.iter().map(|u| &u.drawing).zip(numbers.iter().copied()).collect(),
        })
    }
}

/// What a symbol is made of.
pub struct Look<'a> {
    pub name: &'a str,
    pub prefix: &'a str,
    pub value: &'a str,
    pub numbers_hidden: bool,
    /// Whether it only names its net.
    pub is_sign: bool,
    /// Each with its number.
    pub units: Vec<(&'a Drawing, u32)>,
}

pub fn symbol(look: Look) -> Symbol {
    let count = look.units.iter().map(|u| u.1).max().unwrap_or(1).max(1);
    let mut out = Symbol {
        name: look.name.to_owned(),
        units: count,
        names_hidden: look.is_sign,
        numbers_hidden: look.numbers_hidden,
        power: if look.is_sign { Power::Global } else { Power::No },
        name_offset: Some(NAME_OFFSET),
        ..Symbol::default()
    };
    for (drawing, number) in look.units {
        let own = if count > 1 { number } else { 0 };
        out.items.extend(drawing.things().into_iter().map(|mut thing| {
            if let (true, SymbolThing::Pin(p)) = (look.is_sign, &mut thing) {
                // Only these give their net the name.
                p.kind = PinKind::PowerIn;
            }
            SymbolItem { unit: own, style: 0, thing }
        }));
    }
    let field = |name: &str, value: &str, hidden: bool| Field {
        name: name.to_owned(),
        value: value.to_owned(),
        hidden,
        ..Field::default()
    };
    let prefix = if look.is_sign { "#PWR" } else { look.prefix };
    out.fields = vec![field("Reference", prefix, look.is_sign), field("Value", &plain(look.value), false)];
    out.hide_together();
    out
}

/// From the end of a pin to its name.
const NAME_OFFSET: i32 = 508_000;

/// The numbers of the pins of a unit, in the order of the file.
pub fn numbers(symbol: &Symbol, unit: u32) -> impl Iterator<Item = &str> {
    let own = move |i: &&SymbolItem| i.unit == 0 || i.unit == unit;
    symbol.items.iter().filter(own).filter_map(|i| match &i.thing {
        SymbolThing::Pin(p) => Some(p.number.as_str()),
        _ => None,
    })
}
