//! The symbols of a design.

use ecad_say::say;
use super::draw::{self, MIL, long, unit};
use super::file::{self, Look, Note, Object, Part, Sheet, Thing};
use super::home::Places;
use super::usual;
use crate::PROGRAM;
use ecad_geom::{HAlign, Nm, Pt, VAlign, pt};
use ecad_import::schematic::{self, Field, Figure, Paint, Pen, PinKind, PinShape, Power, Shape, Symbol, SymbolItem, SymbolThing, Turn, Way};
use ecad_import::{Level, Report, file_name, letters};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// KiCad's grid.
const GRID: Nm = 50 * MIL;
/// How far supply pins are from each other, with room for the names of their nets.
pub const PITCH: Nm = 200 * MIL;

/// How far a text begins behind the inner end of a pin, in mils.
fn gap(n: &Note, at: Pt, end: Pt) -> i32 {
    let way = end - at;
    let along = |p: Pt| {
        let d = p - at;
        if way.x.abs() >= way.y.abs() { d.x * way.x.signum() } else { d.y * way.y.signum() }
    };
    let (wide, high) = (n.shown().chars().count() as i32 * n.size * 10, n.size * 13);
    let turned = |x: i32, y: i32| match n.angle.rem_euclid(360) {
        90 => pt(-y, x),
        180 => pt(-x, -y),
        270 => pt(y, -x),
        _ => pt(x, y),
    };
    let from = n.at - turned(wide * (n.align / 3) / 2, high * (n.align % 3) / 2);
    along(from).min(along(from + turned(wide, high))) - along(end)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub at: Pt,
    pub end: Pt,
    pub number: String,
    /// Its place in the list of each slot, from 1.
    pub place: usize,
    pub label: String,
    pub kind: PinKind,
    pub is_clock: bool,
    /// How large its name and number are written, if they are.
    label_size: Option<i32>,
    number_size: Option<i32>,
    /// Its number stands inside, where others have the name.
    is_inside: bool,
    /// How far what stands inside is from the pin.
    gap: Option<i32>,
}

/// A symbol as its file has it.
#[derive(Clone, Debug, Default)]
pub struct Drawing {
    pub objects: Vec<Object>,
    pub pins: Vec<Pin>,
    /// What belongs to the whole symbol.
    pub notes: Vec<Note>,
    /// The numbers of the pins for each of the equal parts in a package.
    pub slots: BTreeMap<u32, Vec<String>>,
    /// Nets that pins have without a wire.
    pub nets: Vec<(String, Vec<String>)>,
    pub is_graphical: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Inside,
    Beside,
    Installed,
    Usual,
    Unknown,
}

/// `GND:7,14`
pub fn nets<'a>(notes: impl IntoIterator<Item = &'a Note>) -> Vec<(String, Vec<String>)> {
    let all = notes.into_iter().filter_map(Note::pair).filter(|p| p.0 == "net");
    all.filter_map(|(_, v)| {
        let (name, pins) = v.split_once(':')?;
        let pins: Vec<String> = pins.split(',').map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()).collect();
        (!name.trim().is_empty() && !pins.is_empty()).then(|| (name.trim().to_owned(), pins))
    })
    .collect()
}

fn kind(word: &str) -> PinKind {
    match word {
        "in" | "clk" => PinKind::Input,
        "out" | "tp" => PinKind::Output,
        "io" => PinKind::Bidirectional,
        "oc" => PinKind::OpenCollector,
        "oe" => PinKind::OpenEmitter,
        "tri" => PinKind::TriState,
        "pwr" => PinKind::PowerIn,
        _ => PinKind::Passive,
    }
}

impl Drawing {
    pub fn new(objects: Vec<Object>) -> Drawing {
        let mut out = Drawing::default();
        for o in &objects {
            match &o.thing {
                Thing::Text(n) if n.pair().is_some() => out.notes.push(n.clone()),
                Thing::Pin(at, end) => {
                    // Old ones say `pin3=5`: the third pin is number 5.
                    let old = o.notes.iter().filter_map(Note::pair).find_map(|(n, v)| Some((n.strip_prefix("pin")?.parse::<usize>().ok()?, v.to_owned())));
                    let seen = |name: &str| o.note(name).filter(|n| n.visible).map(|n| n.size);
                    let place = o.value("pinseq").and_then(|v| v.trim().parse().ok()).or(old.as_ref().map(|o| o.0)).unwrap_or(out.pins.len() + 1);
                    let number = o.value("pinnumber").map(|v| v.trim().to_owned()).or(old.map(|o| o.1)).filter(|n| !n.is_empty() && n != "?").unwrap_or_else(|| place.to_string());
                    let word = o.value("pintype").unwrap_or_default().trim().to_ascii_lowercase();
                    let shown = |name: &str| o.note(name).filter(|n| n.visible).map(|n| gap(n, *at, *end));
                    let (name, inside) = (shown("pinlabel"), shown("pinnumber").filter(|g| *g >= 0));
                    out.pins.push(Pin {
                        is_inside: name.is_none() && inside.is_some(),
                        gap: name.or(inside),
                        at: *at,
                        end: *end,
                        number,
                        place,
                        label: o.value("pinlabel").unwrap_or_default().trim().to_owned(),
                        kind: kind(&word),
                        is_clock: word == "clk",
                        label_size: seen("pinlabel"),
                        number_size: seen("pinnumber").or(o.notes.iter().find(|n| n.visible && n.pair().is_some_and(|p| p.0.starts_with("pin") && p.0.len() > 3 && p.0.as_bytes()[3].is_ascii_digit())).map(|n| n.size)),
                    });
                }
                _ => {}
            }
        }
        for (name, value) in out.notes.iter().filter_map(Note::pair) {
            // Old ones say `slot2=4,5,6`.
            let said = match (name, name.strip_prefix("slot").and_then(|n| n.parse::<u32>().ok())) {
                ("slotdef", _) => value.split_once(':').and_then(|(n, all)| Some((n.trim().parse::<u32>().ok()?, all))),
                (_, Some(n)) => Some((n, value)),
                _ => None,
            };
            if let Some((n, all)) = said.filter(|s| (1..=1000).contains(&s.0)) {
                out.slots.insert(n, all.split(',').map(|p| p.trim().to_owned()).collect());
            }
        }
        out.nets = nets(&out.notes);
        out.is_graphical = file::value(&out.notes, "graphical").is_some_and(|v| v.trim() == "1");
        out.objects = objects;
        out
    }

    pub fn value(&self, name: &str) -> &str {
        file::value(&self.notes, name).unwrap_or_default()
    }

    /// The numbers of its pins where it stands for this slot.
    pub fn numbers(&self, slot: u32) -> Vec<String> {
        let own = self.slots.get(&slot);
        self.pins.iter().map(|p| own.and_then(|s| s.get(p.place.wrapping_sub(1))).filter(|n| !n.is_empty()).unwrap_or(&p.number).clone()).collect()
    }

    /// Marks that a pin is open on purpose.
    pub fn is_open_mark(&self, name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        let is_named = name == "nc" || ["nc-", "nc_", "noconnect", "no_connect", "no-connect"].iter().any(|s| name.starts_with(s));
        !self.pins.is_empty() && (self.value("device") == "DRC_Directive" && self.value("value") == "NoConnection" || is_named && self.pins.len() == 1)
    }
}

/// From a pin to its body.
pub fn way(p: &Pin, middle: Pt) -> Way {
    if p.at == p.end { Way::of(middle - p.at) } else { Way::of(p.end - p.at) }
}

/// What stands for a name in a design, in its order.
#[derive(Clone, Debug)]
pub struct Kind {
    pub name: String,
    pub drawing: Drawing,
    pub origin: Origin,
}

/// All symbols that pages use.
#[derive(Default)]
pub struct Shelf {
    pub kinds: Vec<Kind>,
    found: HashMap<(String, Option<u64>), usize>,
}

fn print(all: &[Object]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    format!("{all:?}").hash(&mut h);
    h.finish()
}

impl Shelf {
    pub fn new(sheets: &[&Sheet], places: &Places, report: &mut Report) -> Shelf {
        let mut out = Shelf::default();
        let parts = || sheets.iter().flat_map(|s| &s.objects).filter_map(|o| if let Thing::Part(p) = &o.thing { Some((p, o)) } else { None });
        for (p, _) in parts() {
            let inside = p.drawing();
            let key = (p.name.clone(), inside.as_deref().map(print));
            if out.found.contains_key(&key) {
                continue;
            }
            let (drawing, origin) = match inside {
                Some(all) => (Drawing::new(all), Origin::Inside),
                None => match places.symbol(&p.name).filter(|(data, _)| file::is_one(data)) {
                    Some((data, is_beside)) => (Drawing::new(file::read(&data).objects), if is_beside { Origin::Beside } else { Origin::Installed }),
                    None => usual::find(&p.name).map_or_else(|| (Drawing::default(), Origin::Unknown), |d| (d, Origin::Usual)),
                },
            };
            out.found.insert(key, out.kinds.len());
            out.kinds.push(Kind { name: p.name.clone(), drawing, origin });
        }
        let guessed = guesses(&out, sheets);
        // Under which names each symbol stands, with its slots.
        let mut uses: HashMap<String, BTreeSet<(usize, u32)>> = HashMap::new();
        for (p, o) in parts() {
            let slot = o.value("slot").and_then(|s| s.trim().parse().ok()).filter(|s| (1..=100).contains(s)).unwrap_or(0);
            let name = o.value("refdes").unwrap_or_default();
            uses.entry(name.to_owned()).or_default().insert((out.of(p), slot));
        }
        for (i, places) in guessed {
            let k = &mut out.kinds[i];
            if usual::is_title(&k.name) {
                k.drawing.is_graphical = true;
                let text = say!("Frames of pages that are not beside the file. With {PROGRAM} on this computer, or the .sym file beside the schematic, they come in too");
                report.item(Level::Lost, text, &k.name);
                continue;
            }
            k.drawing = boxed(&k.name, &places);
            number(k, i, &uses);
            let text = say!("Symbols that are neither in the file, beside it nor known here. They are boxes with pins where wires end, so check them. With {PROGRAM} or Lepton EDA on this computer, or the .sym file beside the schematic, they come in as they are");
            report.item(Level::Changed, text, &k.name);
        }
        for k in out.kinds.iter().filter(|k| k.origin == Origin::Usual) {
            let text = say!("Common symbols of {PROGRAM} that are neither beside the file nor on this computer. They are drawn as they are known here, with their pins in the same places");
            report.item(Level::Info, text, &k.name);
        }
        out
    }

    pub fn of(&self, p: &Part) -> usize {
        let inside = p.drawing();
        self.found[&(p.name.clone(), inside.as_deref().map(print))]
    }
}

/// Gives the pins of a symbol that nobody has numbers that no other drawing of the same part has.
fn number(k: &mut Kind, own: usize, uses: &HashMap<String, BTreeSet<(usize, u32)>>) {
    let with: Vec<&BTreeSet<(usize, u32)>> = uses.iter().filter(|(name, u)| !name.is_empty() && !name.contains('?') && u.iter().any(|u| u.0 == own)).map(|u| u.1).collect();
    let others: BTreeSet<usize> = with.iter().flat_map(|u| u.iter().map(|u| u.0)).collect();
    let letter = if others.len() > 1 {
        let place = others.iter().position(|o| *o == own).unwrap_or(0);
        char::from(b'A' + (place % 26) as u8).to_string()
    } else {
        String::new()
    };
    let count = k.drawing.pins.len();
    let slots: BTreeSet<u32> = with.iter().flat_map(|u| u.iter().filter(|u| u.0 == own && u.1 > 0).map(|u| u.1)).collect();
    for s in slots {
        let first = (s as usize - 1) * count;
        k.drawing.slots.insert(s, (1..=count).map(|i| format!("{letter}{}", first + i)).collect());
    }
    for (i, p) in k.drawing.pins.iter_mut().enumerate() {
        p.number = format!("{letter}{}", i + 1);
        p.place = i + 1;
    }
}

/// Where the pins of symbols are that nobody has: where wires end beside them.
fn guesses(shelf: &Shelf, sheets: &[&Sheet]) -> BTreeMap<usize, Vec<Pt>> {
    const NEAR: i64 = 1_500;
    const FAR: i64 = 4_000;
    /// A symbol on a page with the space that it takes as far as that is known.
    struct Use<'a> {
        part: &'a Part,
        kind: usize,
        page: usize,
        space: (Pt, Pt),
        pins: Vec<Pt>,
    }
    let grown = |(a, b): (Pt, Pt), q: Pt| (pt(a.x.min(q.x), a.y.min(q.y)), pt(b.x.max(q.x), b.y.max(q.y)));
    let mut uses: Vec<Use> = Vec::new();
    let mut ends: Vec<(usize, Pt)> = Vec::new();
    for (page, sheet) in sheets.iter().enumerate() {
        let mut pins: HashSet<Pt> = HashSet::new();
        let before = uses.len();
        for o in &sheet.objects {
            let Thing::Part(part) = &o.thing else { continue };
            let kind = shelf.of(part);
            match shelf.kinds[kind].origin {
                Origin::Unknown if usual::is_title(&part.name) => {}
                Origin::Unknown => {
                    // The drawing is mostly between its place and its names.
                    let space = o.notes.iter().filter(|n| n.visible).fold((part.at, part.at), |s, n| grown(s, n.at));
                    uses.push(Use { part, kind, page, space, pins: Vec::new() });
                }
                _ => pins.extend(shelf.kinds[kind].drawing.pins.iter().map(|pin| part.place(pin.at))),
            }
        }
        if uses.len() == before {
            continue;
        }
        let of = |is_bus: bool| -> Vec<(Pt, Pt)> {
            let all = sheet.objects.iter().filter_map(|o| match o.thing {
                Thing::Net(a, b) if !is_bus => Some((a, b)),
                Thing::Bus(a, b) if is_bus => Some((a, b)),
                _ => None,
            });
            all.collect()
        };
        let (wires, buses) = (of(false), of(true));
        for end in wires.iter().flat_map(|w| [w.0, w.1]).filter(|p| !pins.contains(p)) {
            // A bus that ends at the same place is drawn over the wire.
            let is_loose = wires.iter().filter(|w| super::nets::is_on(end, **w)).count() == 1 && !buses.iter().any(|w| super::nets::is_on(end, *w) && end != w.0 && end != w.1);
            if is_loose && !ends.contains(&(page, end)) {
                ends.push((page, end));
            }
        }
    }
    let own = |u: &Use, end: Pt| u.part.turn().back().apply(end - u.part.at);
    let to = |d: Pt| i64::from(d.x.abs()) + i64::from(d.y.abs());
    // What stands often has wires at the same places nearly each time. The most common come first.
    let mut kinds: BTreeMap<usize, usize> = BTreeMap::new();
    uses.iter().for_each(|u| *kinds.entry(u.kind).or_default() += 1);
    let mut order: Vec<(usize, usize)> = kinds.iter().map(|(k, n)| (*n, *k)).filter(|o| o.0 >= 3).collect();
    order.sort_by_key(|o| std::cmp::Reverse(*o));
    for (count, kind) in order {
        let mut votes: BTreeMap<(i32, i32), usize> = BTreeMap::new();
        for u in uses.iter().filter(|u| u.kind == kind) {
            for (_, end) in ends.iter().filter(|e| e.0 == u.page && to(e.1 - u.part.at) <= NEAR) {
                let p = own(u, *end);
                *votes.entry((p.x, p.y)).or_default() += 1;
            }
        }
        votes.retain(|_, n| *n >= 3 && *n * 3 >= count);
        for u in uses.iter_mut().filter(|u| u.kind == kind) {
            ends.retain(|(page, end)| {
                let p = own(u, *end);
                let is_own = *page == u.page && votes.contains_key(&(p.x, p.y));
                if is_own {
                    u.space = grown(u.space, *end);
                    u.pins.push(*end);
                }
                !is_own
            });
        }
    }
    // The rest goes to the nearest, which grows with each.
    loop {
        let far = |u: &Use, end: Pt| (to(end - pt(end.x.clamp(u.space.0.x, u.space.1.x), end.y.clamp(u.space.0.y, u.space.1.y))), to(end - u.part.at));
        let all = ends.iter().enumerate().flat_map(|(e, (page, end))| uses.iter().enumerate().filter(move |(_, u)| u.page == *page).map(move |(i, u)| (far(u, *end), e, i)));
        let Some((_, e, i)) = all.min().filter(|m| m.0.0 <= FAR) else { break };
        let (_, end) = ends.swap_remove(e);
        uses[i].space = grown(uses[i].space, end);
        uses[i].pins.push(end);
    }
    let mut found: BTreeMap<usize, BTreeMap<(i32, i32), usize>> = kinds.keys().map(|k| (*k, BTreeMap::new())).collect();
    for u in &uses {
        for end in &u.pins {
            let p = own(u, *end);
            *found.entry(u.kind).or_default().entry((p.x, p.y)).or_default() += 1;
        }
    }
    // Of several uses, some have to agree.
    let most = |kind: usize, places: BTreeMap<(i32, i32), usize>| places.into_iter().filter(|(_, n)| n * 3 >= kinds[&kind]).map(|((x, y), _)| pt(x, y)).collect();
    found.into_iter().map(|(kind, places)| (kind, most(kind, places))).collect()
}

/// A box with a line to each pin. Signs for ground and the like are known by their names.
fn boxed(name: &str, places: &[Pt]) -> Drawing {
    const LEG: i32 = 200;
    let text = |t: String, at: Pt| Object { thing: Thing::Text(Note { at, size: 10, text: t, ..Note::default() }), notes: Vec::new() };
    let first = places.first().copied().unwrap_or_default();
    let (mut a, mut b) = places.iter().fold((first, first), |(a, b), p| (pt(a.x.min(p.x), a.y.min(p.y)), pt(b.x.max(p.x), b.y.max(p.y))));
    let (is_wide, is_high) = (b.x - a.x >= 500, b.y - a.y >= 500);
    if is_wide || !is_high {
        (a.x, b.x) = (a.x + LEG, b.x - LEG);
        let inside = is_wide && places.iter().any(|p| p.x > a.x && p.x < b.x);
        (a.y, b.y) = if inside && is_high { (a.y + LEG, b.y - LEG) } else { (a.y - LEG, b.y + LEG) };
    } else {
        (a.x, b.x) = (a.x - LEG, b.x + LEG);
        (a.y, b.y) = (a.y + LEG, b.y - LEG);
    }
    if b.x - a.x < 200 {
        (a.x, b.x) = ((a.x + b.x) / 2 - 100, (a.x + b.x) / 2 + 100);
    }
    if b.y - a.y < 200 {
        (a.y, b.y) = ((a.y + b.y) / 2 - 100, (a.y + b.y) / 2 + 100);
    }
    let sign = usual::sign(name).filter(|_| places.len() == 1);
    let look = Look { width: 10, ..Look::default() };
    let line = |from: Pt, to: Pt| Object { thing: Thing::Line(from, to, look), notes: Vec::new() };
    let mut out = match &sign {
        // Ground hangs below its pin and supplies stand above it.
        Some(net) if net.to_ascii_uppercase().contains("GND") => {
            [(100, 100), (60, 140), (20, 180)].map(|(half, down)| line(pt(first.x - half, first.y + down), pt(first.x + half, first.y + down))).into()
        }
        Some(net) => vec![line(pt(first.x - 100, first.y - 100), pt(first.x + 100, first.y - 100)), text(net.to_string(), pt(first.x - 100, first.y - 120))],
        None => vec![Object { thing: Thing::Box(a, b, look), notes: Vec::new() }],
    };
    for (i, p) in places.iter().enumerate() {
        let near = match &sign {
            Some(net) => *p + pt(0, if net.to_ascii_uppercase().contains("GND") { 100 } else { -100 }),
            None => pt(p.x.clamp(a.x, b.x), p.y.clamp(a.y, b.y)),
        };
        let number = Note { visible: sign.is_none(), show: 1, size: 8, text: format!("pinnumber={}", i + 1), at: *p, ..Note::default() };
        out.push(Object { thing: Thing::Pin(*p, near), notes: vec![number] });
    }
    if let Some(net) = sign {
        out.push(text(format!("net={net}:1"), a));
    }
    Drawing::new(out)
}

pub fn field(name: &str, value: &str, hidden: bool) -> Field {
    Field { name: name.to_owned(), value: value.to_owned(), hidden, ..Field::default() }
}

/// Puts a field where a note is.
pub fn put(f: &mut Field, n: &Note, place: &dyn Fn(Pt) -> Pt, turn: Turn) {
    (f.vertical, f.style) = draw::style(n, turn);
    f.at = place(n.at);
    f.hidden = !n.visible;
    f.show_name = n.visible && n.show != 1;
}

/// What only its own program needs to know.
pub fn is_noise(name: &str) -> bool {
    const NOISE: [&str; 20] = [
        "net", "slot", "slotdef", "numslots", "pins", "graphical", "symversion", "author", "email", "dist-license", "use-license", "class", "pinseq", "refdes", "uref", "value", "footprint", "source", "documentation", "description",
    ];
    NOISE.contains(&name) || name.starts_with("slot") && name[4..].bytes().all(|b| b.is_ascii_digit())
}

/// A web address or a file as the data sheet.
pub fn sheet_of(text: &str) -> &str {
    if text.trim().is_empty() || text == "unknown" || text == "none" { "" } else { text.trim() }
}

pub fn footprint(text: &str) -> String {
    match text.trim() {
        "none" | "unknown" | "?" | "" => String::new(),
        t => file_name(t),
    }
}

/// The first letters of the names of such parts.
fn prefix(d: &Drawing) -> String {
    let own = Some(d.value("refdes")).filter(|v| !v.is_empty()).unwrap_or_else(|| d.value("uref"));
    let own = own.trim_end_matches(|c: char| c == '?' || c.is_ascii_digit());
    if own.is_empty() || own == "pinlabel" { "U".to_owned() } else { letters::plain(own) }
}

/// The pins and lines of one slot of a drawing.
fn things(d: &Drawing, slot: u32) -> Vec<SymbolThing> {
    let place = |p: Pt| unit(p);
    let mut out = Vec::new();
    for o in &d.objects {
        match &o.thing {
            Thing::Text(n) if n.pair().is_none() && n.visible => out.push(SymbolThing::Text(draw::text(n, &place, Turn::NONE).centered())),
            Thing::Pin(..) | Thing::Text(_) => {}
            _ => out.extend(draw::figures(o, &place, Turn::NONE).into_iter().map(SymbolThing::Figure)),
        }
    }
    let middle = file::bounds(&d.objects).map_or(Pt::default(), |(a, b)| pt((a.x + b.x) / 2, (a.y + b.y) / 2));
    for (p, number) in d.pins.iter().zip(d.numbers(slot)) {
        let way = way(p, middle);
        let line = p.end - p.at;
        let is_straight = line.x == 0 || line.y == 0;
        if !is_straight {
            out.push(SymbolThing::Figure(Figure { shape: Shape::Lines(vec![unit(p.at), unit(p.end)]), pen: Pen::default(), paint: Paint::None }));
        }
        let name = if p.is_inside { String::new() } else { draw::words(&p.label) };
        let number_size = p.number_size.map_or(0, draw::size);
        out.push(SymbolThing::Pin(schematic::Pin {
            name: if name.is_empty() { number.clone() } else { name },
            number: letters::plain(&number),
            kind: p.kind,
            shape: if p.is_clock { PinShape::Clock } else { PinShape::Line },
            at: unit(p.at),
            way,
            length: if is_straight { long(line.x.abs().max(line.y.abs())) } else { 0 },
            hidden: false,
            name_size: if p.is_inside { number_size } else { p.label_size.filter(|_| !p.label.is_empty()).map_or(0, draw::size) },
            number_size: if p.is_inside { 0 } else { number_size },
        }));
    }
    out
}

/// A box for pins that only have the name of a net.
fn supply(pins: &[(String, String)]) -> Vec<SymbolThing> {
    let high = pins.len() as Nm * PITCH - GRID;
    let shape = Shape::Rect { a: pt(PITCH, -GRID), b: pt(PITCH * 4, high), radius: 0 };
    let mut out = vec![SymbolThing::Figure(Figure { shape, pen: Pen { width: 10 * MIL, ..Pen::default() }, paint: Paint::Body })];
    out.extend(pins.iter().zip(0..).map(|((number, net), i)| {
        SymbolThing::Pin(schematic::Pin {
            name: letters::plain(net),
            number: letters::plain(number),
            kind: PinKind::PowerIn,
            shape: PinShape::Line,
            at: pt(0, i * PITCH),
            way: Way::Right,
            length: PITCH,
            hidden: false,
            name_size: draw::size(8),
            number_size: draw::size(8),
        })
    }));
    out
}

/// What a part is made of.
pub struct Made {
    pub symbol: Symbol,
    /// The first unit of each of its drawings, before its slot is added.
    pub units: Vec<BTreeMap<u32, u32>>,
    /// The unit with the supply pins.
    pub supply: Option<u32>,
}

/// One symbol for all that has the same name on the pages. `hidden` are its supply pins with the
/// nets they have.
pub fn symbol(kinds: &[&Kind], hidden: &[(String, String)]) -> Made {
    let first = kinds[0];
    let slots: Vec<Vec<u32>> = kinds.iter().map(|k| if k.drawing.slots.len() > 1 { k.drawing.slots.keys().copied().collect() } else { vec![1] }).collect();
    let count = slots.iter().map(Vec::len).sum::<usize>() as u32 + u32::from(!hidden.is_empty());
    let mut items: Vec<SymbolItem> = Vec::new();
    let mut units = Vec::new();
    let mut names = Vec::new();
    let mut unit = 0;
    for (k, slots) in kinds.iter().zip(&slots) {
        let mut own = BTreeMap::new();
        for s in slots {
            unit += 1;
            own.insert(*s, unit);
            items.extend(things(&k.drawing, *s).into_iter().map(|thing| SymbolItem { unit: if count > 1 { unit } else { 0 }, style: 0, thing }));
        }
        units.push(own);
    }
    if !hidden.is_empty() {
        items.extend(supply(hidden).into_iter().map(|thing| SymbolItem { unit: count, style: 0, thing }));
        names.push((count, "Supply".to_owned()));
    }
    let d = &first.drawing;
    let name = kinds.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join("+");
    // KiCad has one distance for all pins.
    let mut gaps: Vec<i32> = kinds.iter().flat_map(|k| k.drawing.pins.iter().filter_map(|p| p.gap)).collect();
    gaps.sort_unstable();
    let gap = gaps.get(gaps.len() / 2).map_or(40, |g| (*g).clamp(10, 2_000) / 10 * 10);
    let mut out = Symbol { name: file_name(&name), units: count.max(1), name_offset: Some(gap * MIL), unit_names: names, items, ..Symbol::default() };
    let value = [d.value("value"), d.value("device"), &first.name].into_iter().find(|v| !v.trim().is_empty() && *v != "none").unwrap_or_default();
    out.description = draw::words(d.value("description"));
    out.fields = vec![
        field("Reference", &prefix(d), false),
        field("Value", &draw::words(value), true),
        field("Footprint", &footprint(d.value("footprint")), true),
        field("Datasheet", &letters::plain(sheet_of(d.value("documentation"))), true),
        field("Description", &out.description, true),
    ];
    let place = |p: Pt| self::unit(p);
    for n in &d.notes {
        let at = match n.pair().map(|p| p.0) {
            Some("refdes" | "uref") => 0,
            Some("value") => 1,
            Some("device") if d.value("value").is_empty() => 1,
            _ => continue,
        };
        put(&mut out.fields[at], n, &place, Turn::NONE);
        out.fields[at].show_name = false;
    }
    out.fields[0].hidden = false;
    if out.fields[1].hidden && out.fields[1].at == Pt::default() {
        let room = out.bounds();
        (out.fields[1].at, out.fields[1].style.h_align, out.fields[1].style.v_align) = (pt(room.min.x, room.max.y + GRID / 2), HAlign::Left, VAlign::Top);
    }
    out.hide_together();
    Made { symbol: out, units, supply: (!hidden.is_empty()).then_some(count) }
}

/// A sign that gives a net its name on all pages.
pub fn sign(k: &Kind, net: &str) -> Symbol {
    let mut items: Vec<SymbolItem> = things(&k.drawing, 1).into_iter().map(|thing| SymbolItem { unit: 1, style: 1, thing }).collect();
    let has_words = items.iter().any(|i| matches!(i.thing, SymbolThing::Text(_)));
    for i in &mut items {
        if let SymbolThing::Pin(p) = &mut i.thing {
            (p.kind, p.name, p.name_size, p.number_size) = (PinKind::PowerIn, draw::words(net), 0, 0);
        }
    }
    let is_ground = usual::is_ground(net);
    let mut value = field("Value", &draw::words(net), has_words || is_ground);
    let pin = k.drawing.pins.first().map_or(Pt::default(), |p| unit(p.at));
    value.at = pin;
    let mut out = Symbol {
        name: file_name(net),
        description: format!("Gives a net the name {}", draw::words(net)),
        power: Power::Global,
        units: 1,
        items,
        ..Symbol::default()
    };
    let room = out.bounds();
    if !value.hidden {
        // Beside the sign, away from its pin.
        let is_up = pin.y > room.min.y + (room.max.y - room.min.y) / 2;
        value.at = pt((room.min.x + room.max.x) / 2, if is_up { room.min.y - GRID / 2 } else { room.max.y + GRID / 2 });
        (value.style.h_align, value.style.v_align) = (HAlign::Center, if is_up { VAlign::Bottom } else { VAlign::Top });
    }
    out.fields = vec![field("Reference", "#PWR", true), value, field("Footprint", "", true), field("Datasheet", "", true), field("Description", &out.description, true)];
    out.hide_together();
    out
}
