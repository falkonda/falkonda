//! The symbols of a design.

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
pub const PITCH: Nm = 100 * MIL;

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
                    out.pins.push(Pin {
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
                let text = format!("Frames of pages that are not beside the file. With {PROGRAM} on this computer, or the .sym file beside the schematic, they come in too");
                report.item(Level::Lost, text, &k.name);
                continue;
            }
            k.drawing = boxed(&k.name, &places);
            number(k, i, &uses);
            let text = format!("Symbols that are neither in the file, beside it nor known here. They are boxes with pins where wires end, so check them. With {PROGRAM} or Lepton EDA on this computer, or the .sym file beside the schematic, they come in as they are");
            report.item(Level::Changed, text, &k.name);
        }
        if out.kinds.iter().any(|k| k.origin == Origin::Usual) {
            report.add(Level::Info, format!("{PROGRAM} is not on this computer, so its most common symbols are drawn as they are here, with their pins in the same places"));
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
    const FAR: i64 = 2_500;
    let mut all: BTreeMap<usize, (usize, BTreeMap<(i32, i32), usize>)> = BTreeMap::new();
    for sheet in sheets {
        let mut pins: HashSet<Pt> = HashSet::new();
        let mut unknown: Vec<(&Part, usize)> = Vec::new();
        for o in &sheet.objects {
            let Thing::Part(p) = &o.thing else { continue };
            let i = shelf.of(p);
            match shelf.kinds[i].origin {
                Origin::Unknown => unknown.push((p, i)),
                _ => pins.extend(shelf.kinds[i].drawing.pins.iter().map(|pin| p.place(pin.at))),
            }
        }
        unknown.iter().for_each(|(_, i)| all.entry(*i).or_default().0 += 1);
        unknown.retain(|(p, _)| !usual::is_title(&p.name));
        if unknown.is_empty() {
            continue;
        }
        let wires: Vec<(Pt, Pt)> = sheet.objects.iter().filter_map(|o| if let Thing::Net(a, b) = o.thing { Some((a, b)) } else { None }).collect();
        let buses: Vec<(Pt, Pt)> = sheet.objects.iter().filter_map(|o| if let Thing::Bus(a, b) = o.thing { Some((a, b)) } else { None }).collect();
        for end in wires.iter().flat_map(|w| [w.0, w.1]).filter(|p| !pins.contains(p)) {
            // A bus that ends at the same place is drawn over the wire.
            let is_loose = wires.iter().filter(|w| super::nets::is_on(end, **w)).count() == 1 && !buses.iter().any(|w| super::nets::is_on(end, *w) && end != w.0 && end != w.1);
            if !is_loose {
                continue;
            }
            let far = |p: &Part| {
                let d = end - p.at;
                i64::from(d.x.abs()).max(i64::from(d.y.abs()))
            };
            let Some((p, i)) = unknown.iter().min_by_key(|u| far(u.0)).filter(|u| far(u.0) <= FAR) else { continue };
            let own = p.turn().back().apply(end - p.at);
            *all.get_mut(i).expect("it was just added").1.entry((own.x, own.y)).or_default() += 1;
        }
    }
    // Of several uses, some have to agree.
    let most = |(uses, places): (usize, BTreeMap<(i32, i32), usize>)| places.into_iter().filter(|(_, n)| n * 3 >= uses).map(|((x, y), _)| pt(x, y)).collect();
    all.into_iter().map(|(i, found)| (i, most(found))).collect()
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
    let mut out = vec![Object { thing: Thing::Box(a, b, Look { width: 10, ..Look::default() }), notes: Vec::new() }];
    for (i, p) in places.iter().enumerate() {
        let near = pt(p.x.clamp(a.x, b.x), p.y.clamp(a.y, b.y));
        let number = Note { visible: true, show: 1, size: 8, text: format!("pinnumber={}", i + 1), at: *p, ..Note::default() };
        out.push(Object { thing: Thing::Pin(*p, near), notes: vec![number] });
    }
    if let (Some(net), 1) = (usual::sign(name), places.len()) {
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
        let name = draw::words(&p.label);
        out.push(SymbolThing::Pin(schematic::Pin {
            name: if name.is_empty() { number.clone() } else { name },
            number: letters::plain(&number),
            kind: p.kind,
            shape: if p.is_clock { PinShape::Clock } else { PinShape::Line },
            at: unit(p.at),
            way,
            length: if is_straight { long(line.x.abs().max(line.y.abs())) } else { 0 },
            hidden: false,
            name_size: p.label_size.filter(|_| !p.label.is_empty()).map_or(0, draw::size),
            number_size: p.number_size.map_or(0, draw::size),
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
    let mut out = Symbol { name: file_name(&name), units: count.max(1), name_offset: Some(40 * MIL), unit_names: names, items, ..Symbol::default() };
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
