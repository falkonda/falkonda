//! The symbols of a schematic. The library of the file has drawings with numbered terminals, and
//! the parts say what each terminal is. Here both are one, with the gates of a part as its units.

use ecad_say::word;
use super::drawing::{figures, is_aslant, round, step, text};
use super::Design;
use crate::attributes::bars;
use crate::path::{Frame, Shape, turn};
use crate::pins::{self, Pin};
use crate::tree::Node;
use ecad_geom::{Nm, Pt, pt};
use ecad_import::letters::plain;
use ecad_import::schematic::{
    self, Direction, Field, Mirror, PinKind, PinShape, Power, Symbol, SymbolItem, SymbolThing,
    TextStyle, Turn, Way,
};
use ecad_import::{Level, Report, Symbols, file_name};
use std::collections::{BTreeMap, HashMap};

/// From the end of a pin to its name.
const NAME_OFFSET: Nm = 508_000;

/// The symbol of a part.
#[derive(Clone, Debug)]
pub struct Stand {
    pub symbol: usize,
    pub unit: u32,
    pub turn: Turn,
    /// The number of the pin at each terminal.
    pub numbers: BTreeMap<i64, String>,
}

pub struct Shelf {
    pub symbols: Symbols,
    /// By the ids of what stands on the sheets.
    pub stands: HashMap<String, Stand>,
}

/// What stands on a sheet and is no part.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign<'a> {
    /// Names its net everywhere, as ground does.
    Global(&'a str),
    /// Leads to other sheets.
    Reference,
}

pub fn sign(s: &Node) -> Option<Sign<'_>> {
    let v = s.get("SYMBOLVARIANT")?;
    if v.has("SIGNALREF") {
        return Some(Sign::Reference);
    }
    v.get("GLOBALSIGNAL").map(|g| Sign::Global(g.text(0).trim()))
}

/// How a drawing is changed before it is turned by quarters: by some angle, and larger.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Warp {
    /// In degrees, against the clock.
    angle: f64,
    scale: f64,
}

impl Warp {
    fn is_none(self) -> bool {
        self.angle == 0.0 && self.scale == 1.0
    }

    fn point(self, p: Pt) -> Pt {
        if self.is_none() {
            return p;
        }
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (x, y) = (f64::from(p.x) * self.scale, f64::from(p.y) * self.scale);
        round(pt((x * cos + y * sin).round() as Nm, (y * cos - x * sin).round() as Nm))
    }
}

/// The turn of something on a sheet, and what a turn can't do.
fn placed(s: &Node, version: i64) -> (Turn, Warp) {
    let angle = s.get("ORIENT").map_or(0.0, |o| turn(o.int(0), version).0);
    let is_mirrored = s.has("MIRROR");
    let quarters = (angle / 90.0).floor();
    let rest = angle - quarters * 90.0;
    let own = Turn::new(quarters as i32 * 90, None);
    // Theirs are turned over before they are turned.
    let own = if is_mirrored { Turn::new(0, Some(Mirror::LeftRight)).then(own) } else { own };
    let scale = s.get("SCALE").map_or(1.0, |s| s.int(0).max(1) as f64 / s.int(1).max(1) as f64);
    (own, Warp { angle: if is_mirrored { -rest } else { rest }, scale })
}

/// The turn of something on a sheet by the ways of its drawing, for signs.
pub fn turn_of(s: &Node, version: i64) -> Turn {
    placed(s, version).0
}

/// A drawing that is no part, where it is on the sheet.
pub fn loose(d: &Design, s: &Node, symbol: &Node) -> Vec<SymbolThing> {
    let (turn, warp) = placed(s, d.version);
    let at = round(Frame::default().of(s));
    let mut things = things(d, symbol, warp);
    for t in &mut things {
        match t {
            SymbolThing::Figure(f) => f.shape.map(|p| at + turn.apply(p)),
            SymbolThing::Text(t) => {
                t.at = at + turn.apply(t.at);
                let (h, v) = (t.style.h_align, t.style.v_align);
                let angle = match Way::of(turn.apply(if t.vertical { pt(0, -1) } else { pt(1, 0) })) {
                    Way::Right => 0.0,
                    Way::Up => 90.0,
                    Way::Left => 180.0,
                    Way::Down => 270.0,
                };
                let (vertical, h, v) = super::drawing::upright(ecad_geom::Angle(angle), h, v);
                t.vertical = vertical;
                (t.style.h_align, t.style.v_align) = (h, v);
            }
            _ => {}
        }
    }
    things
}

/// The lines and texts of a symbol.
fn things(d: &Design, symbol: &Node, warp: Warp) -> Vec<SymbolThing> {
    let frame = Frame::at(symbol.get("PT"));
    let mut out = Vec::new();
    for f in symbol.all("FIGURE") {
        let Some(shape) = Shape::of(f, frame) else { continue };
        for mut f in figures(&shape, d.pen(f.text(1))) {
            if !warp.is_none() {
                if let schematic::Shape::Rect { a, b, .. } = f.shape {
                    f.shape = schematic::Shape::Lines(vec![a, pt(b.x, a.y), b, pt(a.x, b.y), a]);
                }
                f.shape.map(|p| warp.point(p));
                if let schematic::Shape::Circle { radius, .. } = &mut f.shape {
                    *radius = step((f64::from(*radius) * warp.scale) as Nm);
                }
            }
            out.push(SymbolThing::Figure(f));
        }
    }
    for t in symbol.all("TEXT") {
        let mut made = text(t.text(1), t, &d.letters(t.text(2)), frame, d.version);
        if made.text.trim().is_empty() {
            continue;
        }
        made.at = warp.point(made.at);
        if warp.scale != 1.0 {
            made.style.size = round(pt((f64::from(made.style.size.x) * warp.scale) as Nm, (f64::from(made.style.size.y) * warp.scale) as Nm));
        }
        out.push(SymbolThing::Text(made.centered()));
    }
    out
}

/// Takes the line that a terminal is the end of out of the drawing. It is the pin.
fn take_line(things: &mut Vec<SymbolThing>, at: Pt) -> Option<(Way, Nm)> {
    let mut best: Option<(usize, Pt)> = None;
    for (i, t) in things.iter().enumerate() {
        let SymbolThing::Figure(f) = t else { continue };
        let schematic::Shape::Lines(all) = &f.shape else { continue };
        let [a, b] = all[..] else { continue };
        let other = if a == at { b } else if b == at { a } else { continue };
        if (a.x == b.x) != (a.y == b.y) && f.pen.style == Default::default() && best.is_none() {
            best = Some((i, other));
        }
    }
    let (i, other) = best?;
    things.remove(i);
    let d = other - at;
    Some((Way::of(d), d.x.abs() + d.y.abs()))
}

fn kind(word: &str) -> PinKind {
    match word {
        "INPUT" => PinKind::Input,
        "OUTPUT_OR" => PinKind::OpenCollector,
        "BIDIRECTIONAL" => PinKind::Bidirectional,
        "TRISTATE_OUTPUT" | "TRISTATE" => PinKind::TriState,
        "TRISTATE_INPUT" => PinKind::Input,
        "TRISTATE_BIDIR" => PinKind::Bidirectional,
        "GROUND" | "POWER" => PinKind::PowerIn,
        _ if word.starts_with("OUTPUT") => PinKind::Output,
        _ => PinKind::Passive,
    }
}

/// A part as it stands on a sheet, or a gate of it that does not.
struct Gate<'a> {
    letter: &'a str,
    symbol: Option<&'a Node>,
    on_sheet: Option<&'a Node>,
}

/// The name of a drawing in the library.
pub fn drawing_name(s: &Node) -> String {
    let (name, other) = (s.text(1).trim(), s.text(2).trim());
    if other.is_empty() { name.to_owned() } else { format!("{name} ({other})") }
}

/// The letters that all designators of a kind begin with.
fn letters_of(name: &str) -> &str {
    let own = name.trim().trim_end_matches(|c: char| !c.is_alphabetic());
    let end = own.find(|c: char| !c.is_alphabetic()).unwrap_or(own.len());
    if end == 0 { "U" } else { &own[..end] }
}

impl Shelf {
    pub fn new(d: &Design, all: &[&Node], report: &mut Report) -> Shelf {
        let mut out = Shelf { symbols: Symbols::default(), stands: HashMap::new() };
        let mut order: Vec<(&str, &str)> = Vec::new();
        let mut groups: HashMap<(&str, &str), Vec<&Node>> = HashMap::new();
        for s in all {
            if !d.symbols.contains_key(s.text(1)) {
                report.item(Level::Lost, word!("Parts whose symbol is not in the file"), d.name_of(s));
                continue;
            }
            if let Some(sign) = sign(s) {
                if let Sign::Global(name) = sign {
                    out.power(d, s, name);
                }
                continue;
            }
            let key = (s.get("COMP").map_or("", |c| c.text(0)), s.get("PARTREF").map_or("", |p| p.text(0)));
            groups.entry(key).or_insert_with(|| {
                order.push(key);
                Vec::new()
            }).push(s);
        }
        for key in order {
            out.part(d, &groups[&key], report);
        }
        out
    }

    /// A sign that gives its net a name.
    fn power(&mut self, d: &Design, s: &Node, name: &str) {
        let (symbol, (turn, warp)) = (d.symbols[s.text(1)], placed(s, d.version));
        let mut things = things(d, symbol, warp);
        let mut numbers = BTreeMap::new();
        for (i, t) in symbol.all("TERMINAL").enumerate() {
            let at = warp.point(round(Frame::at(symbol.get("PT")).of(t)));
            let (way, length) = take_line(&mut things, at).unwrap_or((Way::Up, 0));
            let number = (i + 1).to_string();
            numbers.insert(t.int(0), number.clone());
            // Only these give their net the name.
            let kind = PinKind::PowerIn;
            things.push(pin(at, way, length, number, String::new(), kind));
        }
        let own = symbol.text(2).trim();
        let label = file_name(if own.is_empty() { name } else { own });
        let mut made = Symbol {
            name: if label.is_empty() { "Power".to_owned() } else { label },
            units: 1,
            power: Power::Global,
            names_hidden: true,
            numbers_hidden: true,
            items: things.into_iter().map(|thing| SymbolItem { unit: 0, style: 0, thing }).collect(),
            ..Symbol::default()
        };
        made.fields = vec![field("Reference", "#PWR", true), field("Value", &plain(&bars(name)), false)];
        let symbol = self.symbols.add(made);
        self.stands.insert(s.text(0).to_owned(), Stand { symbol, unit: 1, turn, numbers });
    }

    /// A part with all its gates.
    fn part(&mut self, d: &Design, all: &[&Node], report: &mut Report) {
        let part = all[0].get("PARTREF").and_then(|p| d.parts.get(p.text(0))).copied();
        let gates = gates(d, all, part, report);
        let known = part.map(pins::pins).unwrap_or_default();
        let count = gates.len().max(1) as u32;
        let first = gates.iter().find_map(|g| g.symbol);
        let name = part.map(|p| p.text(1).trim()).filter(|n| !n.is_empty()).map(str::to_owned);
        let name = name.unwrap_or_else(|| first.map(drawing_name).unwrap_or_default());
        let label = file_name(&name);
        let mut made = Symbol {
            name: if label.is_empty() { "Part".to_owned() } else { label },
            units: count,
            name_offset: Some(NAME_OFFSET),
            ..Symbol::default()
        };
        let mut stands = Vec::new();
        for (i, g) in gates.iter().enumerate() {
            let Some(symbol) = g.symbol else { continue };
            let (turn, warp) = g.on_sheet.map_or((Turn::NONE, Warp { angle: 0.0, scale: 1.0 }), |s| placed(s, d.version));
            let mut things = things(d, symbol, warp);
            let mut numbers = BTreeMap::new();
            for t in symbol.all("TERMINAL") {
                let at = warp.point(round(Frame::at(symbol.get("PT")).of(t)));
                let (way, length) = take_line(&mut things, at).unwrap_or((Way::Up, 0));
                let own = Terminal::of(t.int(0), g, symbol, &known, d);
                numbers.insert(t.int(0), own.number.clone());
                things.push(pin(at, way, length, own.number, own.name, own.kind));
            }
            let unit = i as u32 + 1;
            let own = if count > 1 { unit } else { 0 };
            made.items.extend(things.into_iter().map(|thing| SymbolItem { unit: own, style: 0, thing }));
            if let Some(s) = g.on_sheet {
                stands.push((s.text(0).to_owned(), unit, turn, numbers));
            }
        }
        // CADSTAR has a switch for each part.
        let is_hidden = |n: &Node| n.has("HIDEPINNAMES");
        made.numbers_hidden = !d.shown.numbers || part.is_some_and(|p| is_hidden(p) || p.get("PARTDEFINITION").is_some_and(is_hidden));
        made.names_hidden = made.items.iter().all(|i| !matches!(&i.thing, SymbolThing::Pin(p) if !p.name.is_empty()));
        let prefix = letters_of(all[0].get("COMP").map_or("", |c| c.text(0)));
        made.fields = vec![field("Reference", prefix, false), field("Value", &plain(&name), false)];
        if let Some(symbol) = first {
            place_fields(d, symbol, &mut made.fields);
        }
        let symbol = self.symbols.add(made);
        for (id, unit, turn, numbers) in stands {
            self.stands.insert(id, Stand { symbol, unit, turn, numbers });
        }
    }
}

/// Where the names stand in a new part.
pub fn place_fields(d: &Design, symbol: &Node, fields: &mut [Field]) {
    let frame = Frame::at(symbol.get("PT"));
    for l in symbol.all("TEXTLOC") {
        let of = l.get("ATTRREF").and_then(|a| d.attributes.get(a.text(0)).copied());
        let (i, code) = match (l.text(0), of) {
            ("SYMBOL_NAME", _) => (0, l.text(1)),
            (code, Some("Value")) => (1, code),
            _ => continue,
        };
        let made = text("", l, &d.letters(code), frame, d.version);
        let f = &mut fields[i];
        (f.at, f.vertical, f.style) = (made.at, made.vertical, made.style);
    }
}

pub fn field(name: &str, value: &str, hidden: bool) -> Field {
    Field { name: name.to_owned(), value: value.to_owned(), hidden, ..Field::default() }
}

pub fn pin(at: Pt, way: Way, length: Nm, number: String, name: String, kind: PinKind) -> SymbolThing {
    let size = TextStyle::default().size.x;
    SymbolThing::Pin(schematic::Pin {
        name,
        number,
        kind,
        shape: PinShape::Line,
        at,
        way,
        length,
        hidden: false,
        name_size: size,
        number_size: size,
    })
}

/// A drawing of a library with its pins.
pub fn drawn(d: &Design, symbol: &Node, of: impl Fn(i64) -> Option<Terminal>) -> Vec<SymbolThing> {
    let mut things = things(d, symbol, Warp { angle: 0.0, scale: 1.0 });
    for t in symbol.all("TERMINAL") {
        let at = round(Frame::at(symbol.get("PT")).of(t));
        let (way, length) = take_line(&mut things, at).unwrap_or((Way::Up, 0));
        let own = of(t.int(0)).unwrap_or(Terminal { number: t.text(0).to_owned(), name: String::new(), kind: PinKind::Passive });
        things.push(pin(at, way, length, own.number, own.name, own.kind));
    }
    things
}

/// The gates of a part in their order, with what stands on the sheets for them.
fn gates<'a>(d: &Design<'a>, all: &[&'a Node], part: Option<&'a Node>, report: &mut Report) -> Vec<Gate<'a>> {
    let defined = part.and_then(|p| p.get("PARTDEFINITION")).into_iter().flat_map(|p| p.all("GATEDEFINITION"));
    // Gates without pins only hold a place.
    let defined: Vec<&Node> = defined.filter(|g| g.int(3) > 0).collect();
    let find = |g: &Node| {
        let same = |s: &&&'a Node| s.text(1) == g.text(1) && s.text(2) == g.text(2);
        d.symbols.values().filter(same).min_by_key(|s| s.text(0)).copied()
    };
    let mut out: Vec<Gate> = defined.iter().map(|g| Gate { letter: g.text(0), symbol: find(g), on_sheet: None }).collect();
    let mut sorted = all.to_vec();
    sorted.sort_by_key(|s| s.get("GATE").map_or("", |g| g.text(0)));
    for s in sorted {
        let symbol = d.symbols.get(s.text(1)).copied();
        let letter = s.get("GATE").map(|g| g.text(0));
        let is_free = |g: &Gate| g.on_sheet.is_none();
        let place = match letter {
            Some(l) => out.iter().position(|g| g.letter == l && is_free(g)),
            None => {
                let same = |g: &Gate| is_free(g) && symbol.is_some() && g.symbol.map(|s| s.text(0)) == symbol.map(|s| s.text(0));
                out.iter().position(same).or_else(|| out.iter().position(is_free))
            }
        };
        match place {
            Some(i) => (out[i].symbol, out[i].on_sheet) = (symbol, Some(s)),
            None => {
                // Each pin of a connector can stand by itself.
                let own: Vec<&str> = shown_pins(s).collect();
                let is_twice = |g: &Gate| g.on_sheet.is_some_and(|s| shown_pins(s).any(|p| own.contains(&p)));
                if out.iter().any(is_twice) {
                    let text = word!("Parts that stand on the sheets twice under the same name. Please check them");
                    report.item(Level::Changed, text, d.name_of(s));
                }
                out.push(Gate { letter: letter.unwrap_or("A"), symbol, on_sheet: Some(s) });
            }
        }
    }
    for g in out.iter().filter(|g| g.on_sheet.is_none()) {
        report.item(Level::Info, word!("Gates of parts that stand on no sheet"), format!("{} gate {}", d.name_of(all[0]), g.letter));
    }
    out
}

/// The pins that are written beside a symbol.
fn shown_pins(s: &Node) -> impl Iterator<Item = &str> {
    s.nodes.iter().filter(|n| matches!(n.name.as_str(), "SYMPINNAME" | "PINNUM")).map(|n| n.text(1).trim())
}

/// What a terminal of a symbol is.
#[derive(Clone, Debug)]
pub struct Terminal {
    pub number: String,
    pub name: String,
    pub kind: PinKind,
}

impl Terminal {
    fn of(t: i64, g: &Gate, symbol: &Node, known: &[Pin], d: &Design) -> Terminal {
        let find = |s: &Node, word: &str| s.all(word).find(|n| n.int(0) == t).map(|n| n.text(1).trim().to_owned());
        let shown = g.on_sheet.and_then(|s| find(s, "SYMPINNAME").or_else(|| find(s, "PINNUM")));
        let own = known.iter().find(|p| p.gate == g.letter && p.terminal == t);
        // Pins of equal gates can be swapped, and then others are shown than the part has there.
        let pin = match &shown {
            Some(s) if own.is_none_or(|p| p.shown != s) => known.iter().find(|p| p.shown == s),
            _ => own,
        };
        let number = match (pin, shown) {
            (Some(p), _) => p.name.map_or_else(|| p.pad.to_string(), |n| plain(&bars(n))),
            (None, Some(s)) => plain(&bars(&s)),
            (None, None) => t.to_string(),
        };
        let written = g.on_sheet.and_then(|s| find(s, "SYMPINLABEL"));
        let has_place = written.is_some() || symbol.all("PINLABELLOC").any(|l| l.int(0) == t);
        let label = written.or_else(|| pin.or(own).map(|p| p.label.to_owned())).filter(|_| has_place && d.shown.labels);
        let kind = pin.or(own).map_or(PinKind::Passive, |p| kind(p.kind));
        Terminal { number, name: plain(&bars(&label.unwrap_or_default())), kind }
    }
}

/// What the name of a sign says about where its signal goes.
pub fn direction(symbol: &Node) -> Direction {
    let name = symbol.text(2).to_lowercase();
    if name.contains("out") {
        Direction::Output
    } else if name.contains("bi") {
        Direction::Bidirectional
    } else if name.contains("in") {
        Direction::Input
    } else {
        Direction::Bidirectional
    }
}

/// The way from the terminal of a sign to its drawing.
pub fn way_of(d: &Design, s: &Node, symbol: &Node) -> Way {
    let (turn, warp) = placed(s, d.version);
    let frame = Frame::at(symbol.get("PT"));
    let at = symbol.get("TERMINAL").map_or(pt(0, 0), |t| frame.of(t));
    let mut space = ecad_geom::Rect::of([at]);
    for t in things(d, symbol, warp) {
        if let SymbolThing::Figure(f) = t {
            space = space.union(f.shape.bounds());
        }
    }
    let middle = pt((space.min.x + space.max.x) / 2, (space.min.y + space.max.y) / 2);
    if middle == at { Way::Right } else { Way::of(turn.apply(middle - at)) }
}

/// Whether a drawing has texts that can't be turned as they are there.
pub fn has_aslant(symbol: &Node, version: i64) -> bool {
    symbol.all("TEXT").any(|t| is_aslant(t, version))
}

/// Where the terminals of a symbol are on its sheet, with the way from each to the drawing.
pub fn terminals(d: &Design, s: &Node, symbol: &Node) -> Vec<(i64, Pt, Way)> {
    let (turn, warp) = placed(s, d.version);
    let at = round(Frame::default().of(s));
    let frame = Frame::at(symbol.get("PT"));
    let mut things = things(d, symbol, warp);
    let one = |t: &Node| {
        let own = warp.point(round(frame.of(t)));
        let way = take_line(&mut things, own).map_or(Way::Up, |l| l.0);
        (t.int(0), at + turn.apply(own), way.turned(turn))
    };
    symbol.all("TERMINAL").map(one).collect()
}
