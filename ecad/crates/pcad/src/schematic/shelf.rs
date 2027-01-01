//! The symbols of a schematic. The library of the file has drawings with numbered pins, and the
//! components say what each pin is. Here both are one, with the parts of a component as its units.

use ecad_say::word;
use super::drawing::{self, figure, letters, round, sign, step, text};
use crate::names::{bars, original};
use crate::text::Letters;
use crate::tree::Node;
use ecad_geom::{HAlign, Nm, Pt, VAlign, pt};
use ecad_import::letters::plain;
use ecad_import::schematic::{
    self, Field, Figure, Paint, Pen, PinKind, PinShape, Power, Shape, Symbol, SymbolItem, SymbolThing, TextStyle, Turn, Way,
};
use ecad_import::{Level, Report, Symbols, file_name};
use std::collections::{BTreeMap, HashMap};

/// From the end of a pin to its name.
const NAME_OFFSET: Nm = 508_000;

/// How long pins are that do not say it.
const USUAL_PIN: Nm = 7_620_000;

/// The distance of pins in boxes made here.
const GRID: Nm = 2_540_000;

/// The distance of supply pins, with room for the names of their nets.
pub const PITCH: Nm = 2 * GRID;

/// The components and drawings of a file.
pub struct Shop<'a> {
    drawings: HashMap<&'a str, &'a Node>,
    /// By the names that they had in their libraries.
    originals: HashMap<&'a str, &'a Node>,
    components: HashMap<&'a str, &'a Node>,
    aliases: HashMap<String, String>,
    pub letters: HashMap<String, Letters>,
}

/// Which of the drawings of a part.
fn alternative(n: &Node) -> String {
    let word = n.word("alttype").to_ascii_lowercase();
    if word.is_empty() { "normal".to_owned() } else { word }
}

impl<'a> Shop<'a> {
    pub fn new(root: &'a Node) -> Shop<'a> {
        let library = |name: &'static str| root.all("library").flat_map(move |l| l.all(name));
        let mut originals = HashMap::new();
        for s in library("symboldef") {
            originals.entry(original(s)).or_insert(s);
        }
        Shop {
            drawings: library("symboldef").map(|s| (s.text(0), s)).collect(),
            originals,
            components: library("compdef").map(|c| (c.text(0), c)).collect(),
            aliases: library("compalias").map(|a| a.pair()).collect(),
            letters: crate::text::letters(root),
        }
    }

    pub fn drawing(&self, name: &str) -> Option<&'a Node> {
        self.drawings.get(name).or_else(|| self.originals.get(name)).copied()
    }

    pub fn component(&self, name: &str) -> Option<&'a Node> {
        let own = self.components.get(name);
        own.or_else(|| self.components.get(self.aliases.get(name)?.as_str())).copied()
    }
}

/// What the numbered pin of a drawing is.
#[derive(Clone, Debug)]
pub struct Meaning {
    pub number: String,
    pub name: String,
    pub kind: PinKind,
}

fn kind(word: &str) -> PinKind {
    match word.to_ascii_lowercase().as_str() {
        "input" => PinKind::Input,
        "output" => PinKind::Output,
        "bidirectional" => PinKind::Bidirectional,
        "openl" => PinKind::OpenCollector,
        "openh" => PinKind::OpenEmitter,
        "threestate" => PinKind::TriState,
        "power" => PinKind::PowerIn,
        _ => PinKind::Passive,
    }
}

fn meaning(p: &Node) -> Meaning {
    Meaning { number: p.text(0).trim().to_owned(), name: p.word("pinname").trim().to_owned(), kind: kind(p.word("pintype")) }
}

/// Which way a pin leads away from the drawing.
fn outward(p: &Node) -> Way {
    Way::of(drawing::near_turn(p).apply(pt(1, 0)))
}

/// Where wires connect to a pin.
fn end(p: &Node) -> Pt {
    round(p.place() + outward(p).point(p.length("pinlength").unwrap_or(USUAL_PIN)))
}

fn number(p: &Node) -> i64 {
    p.get("pinnum").map_or(0, |n| n.int(0))
}

/// What the drawing itself says about a pin.
fn drawn_meaning(p: &Node) -> Meaning {
    let shown = |word: &str| p.at(&[word, "text"]).map_or("", |t| t.text(0)).trim();
    let own = [p.word("defaultpindes").trim(), shown("pindes")].into_iter().find(|n| !n.is_empty());
    let number = own.map_or_else(|| number(p).to_string(), str::to_owned);
    Meaning { number, name: shown("pinname").to_owned(), kind: PinKind::Passive }
}

pub fn pin(at: Pt, way: Way, length: Nm, m: &Meaning) -> schematic::Pin {
    let size = TextStyle::default().size.x;
    schematic::Pin {
        name: plain(&bars(&m.name)),
        number: plain(&bars(&m.number)),
        kind: m.kind,
        shape: PinShape::Line,
        at,
        way,
        length,
        hidden: false,
        name_size: size,
        number_size: size,
    }
}

fn shape_of(p: &Node) -> PinShape {
    let clock = p.word("insideedgestyle").eq_ignore_ascii_case("clock");
    match (p.word("outsideedgestyle").to_ascii_lowercase().as_str(), clock) {
        ("dot", false) => PinShape::Inverted,
        ("dot", true) => PinShape::InvertedClock,
        ("polarityin", false) => PinShape::InputLow,
        ("polarityin", true) => PinShape::ClockLow,
        ("polarityout", _) => PinShape::OutputLow,
        (_, true) => PinShape::Clock,
        _ if p.word("outsidestyle").eq_ignore_ascii_case("nonlogic") => PinShape::NonLogic,
        _ => PinShape::Line,
    }
}

/// Everything in a drawing, with the pins by their numbers.
pub fn things(shop: &Shop, symbol: &Node, of: impl Fn(i64) -> Option<Meaning>) -> (Vec<SymbolThing>, BTreeMap<i64, String>) {
    let (mut out, mut numbers) = (Vec::new(), BTreeMap::new());
    for n in &symbol.nodes {
        match n.name.as_str() {
            "pin" => {
                let own = of(number(n)).unwrap_or_else(|| drawn_meaning(n));
                let length = step(n.length("pinlength").unwrap_or(USUAL_PIN));
                let mut p = pin(end(n), outward(n).back(), length, &own);
                p.shape = shape_of(n);
                let shows = |word: &str, usual: bool| n.at(&["pindisplay", word]).map_or(usual, |d| d.text(0).eq_ignore_ascii_case("true"));
                let size = |word: &str| {
                    let t = n.at(&[word, "text"]);
                    letters(&shop.letters, t, "(PinStyle)").size.x.clamp(500_000, 1_270_000) / 100 * 100
                };
                p.name_size = if shows("disppinname", false) { size("pinname") } else { 0 };
                p.number_size = if shows("disppindes", true) { size("pindes") } else { 0 };
                numbers.insert(number(n), p.number.clone());
                out.push(SymbolThing::Pin(p));
            }
            "text" => {
                let words = plain(n.text(0));
                if !words.trim().is_empty() {
                    out.push(SymbolThing::Text(text(&words, n, &letters(&shop.letters, Some(n), "(Default)"), n.place(), Turn::NONE).centered()));
                }
            }
            "ieeesymbol" => {
                let (lines, word) = sign(n);
                out.extend(lines.into_iter().map(SymbolThing::Figure));
                out.extend(word.map(SymbolThing::Text));
            }
            _ => out.extend(figure(n).map(SymbolThing::Figure)),
        }
    }
    (out, numbers)
}

pub fn field(name: &str, value: &str, hidden: bool) -> Field {
    Field { name: name.to_owned(), value: value.to_owned(), hidden, ..Field::default() }
}

/// Where the drawing has the names of the part.
fn place_fields(shop: &Shop, symbol: &Node, fields: &mut [Field]) {
    for a in symbol.all("attr") {
        let i = match a.pair().0.to_ascii_lowercase().as_str() {
            "refdes" => 0,
            "value" => 1,
            _ => continue,
        };
        let Some(f) = fields.get_mut(i).filter(|_| a.has("pt")) else { continue };
        let made = text("", a, &letters(&shop.letters, Some(a), "(PartStyle)"), a.place(), Turn::NONE);
        (f.at, f.vertical, f.style, f.hidden) = (made.at, made.vertical, made.style, !a.is("isvisible"));
    }
}

/// A box for supply pins that no drawing has.
fn supply(pins: &[Meaning]) -> Vec<SymbolThing> {
    let longest = pins.iter().map(|p| p.name.chars().count()).max().unwrap_or(0) as Nm;
    let wide = ((longest * 1_270_000 + 2 * NAME_OFFSET) / GRID + 1) * GRID;
    let high = pins.len() as Nm * PITCH - GRID;
    let shape = Shape::Rect { a: pt(GRID, -GRID), b: pt(GRID + wide, high), radius: 0 };
    let mut out = vec![SymbolThing::Figure(Figure { shape, pen: Pen { width: 254_000, ..Pen::default() }, paint: Paint::Body })];
    out.extend(pins.iter().zip(0..).map(|(m, i)| SymbolThing::Pin(pin(pt(0, i * PITCH), Way::Right, GRID, m))));
    out
}

/// One part of a component, as it stands on a sheet or not.
struct Gate<'a> {
    drawing: Option<&'a Node>,
    on_sheet: Option<&'a Node>,
    number: i64,
}

/// What stands on a sheet for a part of a component.
#[derive(Clone, Debug)]
pub struct Stand {
    pub symbol: usize,
    pub unit: u32,
    pub turn: Turn,
    /// The names of the pins by their numbers in the drawing.
    pub numbers: BTreeMap<i64, String>,
    /// It only names a net.
    pub is_power: bool,
}

/// Supply pins of a part that are in no drawing. They stand below the sheet of the part.
#[derive(Clone, Debug)]
pub struct Supply {
    pub reference: String,
    pub symbol: usize,
    pub unit: u32,
    pub pins: Vec<String>,
}

#[derive(Default)]
pub struct Shelf {
    pub symbols: Symbols,
    /// For each symbol of the sheets, in the order in which they were given.
    pub stands: Vec<Option<Stand>>,
    pub supplies: Vec<Supply>,
}

/// A symbol on a sheet with what the list of parts says about it.
#[derive(Clone, Copy)]
pub struct Item<'a> {
    pub node: &'a Node,
    pub component: Option<&'a Node>,
}

pub fn is_power(component: Option<&Node>) -> bool {
    component.and_then(|c| c.get("compheader")).is_some_and(|h| h.word("comptype").eq_ignore_ascii_case("power"))
}

/// A sign that leads to other sheets. It is no part of the board.
pub fn is_connector(component: Option<&Node>) -> bool {
    component.and_then(|c| c.get("compheader")).is_some_and(|h| h.word("comptype").eq_ignore_ascii_case("sheetconnector"))
}

fn component_name<'a>(component: Option<&'a Node>, drawing: Option<&'a Node>) -> &'a str {
    let name = component.or(drawing).map_or("Part", original);
    if name.trim().is_empty() { "Part" } else { name.trim() }
}

/// The part of a component that a drawing stands for.
fn part_of(n: &Node) -> i64 {
    n.get("partnum").map_or(1, |p| p.int(0)).max(1)
}

impl Shelf {
    pub fn new(shop: &Shop, all: &[Item], nets: impl Fn(&str, &str) -> bool, report: &mut Report) -> Shelf {
        let mut out = Shelf { stands: vec![None; all.len()], ..Shelf::default() };
        let mut order: Vec<&str> = Vec::new();
        let mut groups: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, item) in all.iter().enumerate() {
            let name = item.node.word("refdesref");
            if shop.drawing(item.node.word("symbolref")).is_none() {
                report.item(Level::Lost, word!("Parts whose symbol is not in the file"), name);
                continue;
            }
            if is_power(item.component) {
                if let Some(d) = shop.drawing(item.node.word("symbolref")) {
                    let (made, numbers) = power(shop, item.component, d);
                    let symbol = out.symbols.add(made);
                    out.stands[i] = Some(Stand { symbol, unit: 1, turn: drawing::near_turn(item.node), numbers, is_power: true });
                }
                continue;
            }
            groups.entry(name).or_insert_with(|| {
                order.push(name);
                Vec::new()
            }).push(i);
        }
        for name in order {
            out.part(shop, name, &groups[name], all, &nets, report);
        }
        out
    }


    fn part(&mut self, shop: &Shop, name: &str, own: &[usize], all: &[Item], nets: &impl Fn(&str, &str) -> bool, report: &mut Report) {
        let component = all[own[0]].component;
        let mut gates = gates(shop, component);
        let mut units = Vec::new();
        for i in own {
            let node = all[*i].node;
            let drawing = shop.drawing(node.word("symbolref"));
            let part = part_of(node);
            let free = gates.iter().position(|g| g.number == part && g.on_sheet.is_none());
            let unit = free.unwrap_or_else(|| {
                if component.is_some() {
                    let text = word!("Parts that stand on the sheets twice under the same name. Please check them");
                    report.item(Level::Changed, text, name);
                }
                gates.push(Gate { drawing, on_sheet: None, number: part });
                gates.len() - 1
            });
            (gates[unit].drawing, gates[unit].on_sheet) = (drawing, Some(node));
            units.push(unit);
        }
        for g in gates.iter().filter(|g| g.on_sheet.is_none()) {
            report.item(Level::Info, word!("Gates of parts that stand on no sheet"), format!("{name} gate {}", g.number));
        }
        let hidden = hidden_pins(component);
        let pins: Vec<String> = hidden.iter().map(|p| plain(&bars(&p.number))).collect();
        let has_supply = pins.iter().any(|p| nets(name, p));
        let count = gates.len() as u32 + u32::from(!hidden.is_empty());
        let (mut made, numbers) = symbol_of(shop, component, &gates, &hidden, count);
        let first = gates.iter().find_map(|g| g.on_sheet.and(g.drawing));
        if let Some(d) = first {
            place_fields(shop, d, &mut made.fields);
        }
        let symbol = self.symbols.add(made);
        for (i, unit) in own.iter().zip(units) {
            let turn = drawing::near_turn(all[*i].node);
            self.stands[*i] = Some(Stand { symbol, unit: unit as u32 + 1, turn, numbers: numbers[unit].clone(), is_power: false });
        }
        if has_supply {

            self.supplies.push(Supply { reference: name.to_owned(), symbol, unit: count, pins });
        } else if !hidden.is_empty() {
            report.item(Level::Info, word!("Supply pins that no drawing shows and that are at no net"), name);
        }
    }
}

/// A sign that gives its net a name, with its pins.
fn power(shop: &Shop, component: Option<&Node>, drawing: &Node) -> (Symbol, BTreeMap<i64, String>) {
    let (mut things, numbers) = things(shop, drawing, |n| find(component, 1, n));
    for t in &mut things {
        if let SymbolThing::Pin(p) = t {
            (p.kind, p.name_size, p.number_size) = (PinKind::PowerIn, 1_270_000, 1_270_000);
        }
    }
    let name = component_name(component, Some(drawing));
    let mut made = Symbol {
        name: named(name),
        units: 1,
        power: Power::Global,
        names_hidden: true,
        numbers_hidden: true,
        items: things.into_iter().map(|thing| SymbolItem { unit: 0, style: 0, thing }).collect(),
        ..Symbol::default()
    };
    made.fields = vec![field("Reference", "#PWR", true), field("Value", &plain(&bars(name)), false)];
    place_fields(shop, drawing, &mut made.fields);
    (made.fields[0].hidden, made.fields[1].hidden) = (true, false);
    (made, numbers)
}

fn named(name: &str) -> String {
    let label = file_name(name);
    if label.is_empty() { "Part".to_owned() } else { label }
}

/// A pin of a component by the number that it has in the drawing of a part.
fn find(component: Option<&Node>, part: i64, number: i64) -> Option<Meaning> {
    let all = || component.into_iter().flat_map(|c| c.all("comppin"));
    let is = |p: &Node, part: i64| p.get("sympinnum").is_some_and(|n| n.int(0) == number) && p.get("partnum").map_or(1, |n| n.int(0)) == part;
    // Those of part 0 are in all of them.
    let own = all().find(|p| is(p, part)).or_else(|| all().find(|p| number > 0 && is(p, 0)));
    own.map(meaning)
}

fn hidden_pins(component: Option<&Node>) -> Vec<Meaning> {
    let all = component.into_iter().flat_map(|c| c.all("comppin"));
    all.filter(|p| p.get("sympinnum").is_some_and(|n| n.int(0) == 0)).map(meaning).collect()
}

/// The parts of a component in their order.
fn gates<'a>(shop: &Shop<'a>, component: Option<&'a Node>) -> Vec<Gate<'a>> {
    let Some(c) = component else { return Vec::new() };
    let count = c.at(&["compheader", "numparts"]).map_or(1, |n| n.int(0)).clamp(1, 1_000);
    let drawing = |part: i64| {
        let all = || c.all("attachedsymbol").filter(move |a| part_of(a) == part);
        let own = all().find(|a| alternative(a) == "normal").or_else(|| all().next());
        own.and_then(|a| shop.drawing(a.word("symbolname")))
    };
    (1..=count).map(|number| Gate { drawing: drawing(number), on_sheet: None, number }).collect()
}

/// A component as a symbol, with the names of the pins of each of its parts.
fn symbol_of(shop: &Shop, component: Option<&Node>, gates: &[Gate], hidden: &[Meaning], count: u32) -> (Symbol, Vec<BTreeMap<i64, String>>) {
    let name = component_name(component, gates.iter().find_map(|g| g.drawing));
    let mut made = Symbol { name: named(name), units: count.max(1), name_offset: Some(NAME_OFFSET), ..Symbol::default() };
    let mut numbers = Vec::new();
    for (i, g) in gates.iter().enumerate() {
        let unit = if count > 1 { i as u32 + 1 } else { 0 };
        let Some(d) = g.drawing else {
            numbers.push(BTreeMap::new());
            continue;
        };
        let (things, own) = things(shop, d, |n| find(component, g.number, n));
        made.items.extend(things.into_iter().map(|thing| SymbolItem { unit, style: 0, thing }));
        numbers.push(own);
    }
    if !hidden.is_empty() {
        made.items.extend(supply(hidden).into_iter().map(|thing| SymbolItem { unit: count, style: 0, thing }));
        if count > 1 {
            made.unit_names.push((count, "Supply".to_owned()));
        }
    }
    made.hide_together();
    let prefix = component.and_then(|c| c.at(&["compheader", "refdesprefix"])).map_or("", |p| p.text(0).trim());
    made.fields = vec![field("Reference", if prefix.is_empty() { "U" } else { prefix }, false), field("Value", &plain(name), false)];
    (made, numbers)
}

/// The symbol of a component for a library, whose fields say all that is known.
pub fn library_symbol(shop: &Shop, component: &Node) -> Symbol {
    let gates = gates(shop, Some(component));
    let hidden = hidden_pins(Some(component));
    let count = gates.len() as u32 + u32::from(!hidden.is_empty());
    if is_power(Some(component)) && hidden.is_empty() && count == 1 {
        if let Some(d) = gates[0].drawing {
            let mut made = power(shop, Some(component), d).0;
            around(&mut made);
            return made;
        }
    }
    let (mut made, _) = symbol_of(shop, Some(component), &gates, &hidden, count);
    if let Some(d) = gates.iter().find_map(|g| g.drawing) {
        place_fields(shop, d, &mut made.fields);
    }
    around(&mut made);
    let given: Vec<(String, String)> = component.all("attr").map(Node::pair).collect();
    let find = |name: &str| given.iter().find(|a| a.0.eq_ignore_ascii_case(name)).map_or("", |a| a.1.trim());
    if !find("Value").is_empty() {
        made.fields[1].value = plain(find("Value"));
    }
    made.description = plain(find("Description"));
    let footprint = component.get("attachedpattern").map_or("", |p| p.word("patternname"));
    made.fields.push(field("Footprint", &file_name(footprint), true));
    made.fields.push(field("Datasheet", given.iter().find(|a| a.1.contains("://")).map_or("", |a| &a.1), true));
    for (name, value) in &given {
        let is_there = made.fields.iter().any(|f| f.name.eq_ignore_ascii_case(name)) || name.eq_ignore_ascii_case("Description");
        if !is_there && !super::is_noise(name) && !value.trim().is_empty() {
            made.fields.push(field(name, &plain(value), true));
        }
    }
    made
}


/// Fields that have no place yet go above and below the drawing.
pub fn around(made: &mut Symbol) {
    let space = made.bounds();
    let places = [(space.min.y - GRID / 2, VAlign::Bottom), (space.max.y + GRID / 2, VAlign::Top)];
    for (f, (y, v_align)) in made.fields.iter_mut().zip(places).filter(|(f, _)| f.at == Pt::default() && !f.hidden) {
        f.at = round(pt(space.min.x, y));
        (f.style.h_align, f.style.v_align) = (HAlign::Left, v_align);
    }
}

/// Where the pins of a symbol are on its sheet, with the way from each to the drawing.
pub fn ends(shop: &Shop, node: &Node) -> Vec<(i64, Pt, Way)> {
    let Some(drawing) = shop.drawing(node.word("symbolref")) else { return Vec::new() };
    let (turn, at) = (drawing::near_turn(node), round(node.place()));
    drawing.all("pin").map(|p| (number(p), at + turn.apply(end(p)), outward(p).back().turned(turn))).collect()
}

/// A drawing that no component has.
pub fn alone(shop: &Shop, drawing: &Node) -> Symbol {
    let (things, _) = things(shop, drawing, |_| None);
    let mut made = Symbol {
        name: named(original(drawing)),
        units: 1,
        items: things.into_iter().map(|thing| SymbolItem { unit: 0, style: 0, thing }).collect(),
        ..Symbol::default()
    };
    made.hide_together();
    made.fields = vec![field("Reference", "U", false), field("Value", &plain(original(drawing)), false)];
    place_fields(shop, drawing, &mut made.fields);
    around(&mut made);
    made
}
