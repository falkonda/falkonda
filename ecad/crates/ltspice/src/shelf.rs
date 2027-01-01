//! The symbols of a design: those beside it, those of LTspice on this computer, or ours.

use ecad_say::word;
use crate::asc::Sheet;
use crate::asy::{self, Drawing, Pin};
use crate::text::{self, Stand, shown};
use crate::usual;
use ecad_geom::{HAlign, Nm, Pt, VAlign, pt};
use ecad_import::letters;
use ecad_import::schematic::{Field, PinKind, PinShape, Symbol, SymbolItem, SymbolThing, Turn, Way};
use ecad_import::{Level, Report, Symbols, file_name};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

/// The files that a design can use.
pub struct Files<'a> {
    /// One beside the design, by its path from there.
    pub beside: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// The folders of LTspice's own library.
    pub homes: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Beside,
    Installed,
    Usual,
    /// Its symbol is nowhere.
    Unknown,
}

/// A symbol that the design uses.
#[derive(Clone, Debug)]
pub struct Known {
    /// Its name without a folder.
    pub title: String,
    pub drawing: Drawing,
    pub about: String,
    pub origin: Origin,
    pub symbol: usize,
    /// The number of each pin, as SPICE counts them.
    pub numbers: Vec<String>,
}

#[derive(Default)]
pub struct Shelf {
    pub symbols: Symbols,
    pub known: HashMap<String, Known>,
}

pub fn title(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

impl Files<'_> {
    pub fn symbol(&self, name: &str) -> Option<(Drawing, Origin)> {
        let read = |data: Vec<u8>| asy::read(&text::read(&data));
        let beside = [format!("{name}.asy"), format!("{}.asy", title(name))];
        if let Some(data) = beside.iter().find_map(|n| (self.beside)(n)) {
            return Some((read(data), Origin::Beside));
        }
        let data = self.homes.iter().find_map(|home| std::fs::read(find(&home.join("sym"), &format!("{name}.asy"))?).ok())?;
        Some((read(data), Origin::Installed))
    }
}

/// A file below a folder, where capital letters make no difference.
pub fn find(folder: &std::path::Path, path: &str) -> Option<PathBuf> {
    let mut at = folder.to_owned();
    for part in path.split(['/', '\\']).filter(|p| !p.is_empty()) {
        let exact = at.join(part);
        at = match exact.exists() {
            true => exact,
            false => {
                let all = std::fs::read_dir(&at).ok()?.flatten().map(|f| f.path());
                all.into_iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(part)))?
            }
        };
    }
    at.is_file().then_some(at)
}

impl Shelf {
    /// Finds all symbols of these pages.
    pub fn new(sheets: &[&Sheet], files: &Files, report: &mut Report) -> Shelf {
        let mut out = Shelf::default();
        let mut names: Vec<&str> = sheets.iter().flat_map(|s| s.parts.iter().map(|p| p.name.as_str())).collect();
        names.sort_unstable();
        names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        let mut found: BTreeMap<String, (String, Drawing, &str, Origin)> = BTreeMap::new();
        for name in names {
            let lower = name.to_lowercase();
            let (drawing, about, origin) = match (files.symbol(name), usual::find(&lower)) {
                (Some((drawing, origin)), usual) => (drawing, usual.map_or("", |u| u.about), origin),
                (None, Some(u)) => (u.drawing.clone(), u.about, Origin::Usual),
                (None, None) => (Drawing::default(), "", Origin::Unknown),
            };
            found.insert(lower, (name.to_owned(), drawing, about, origin));
        }
        for (name, (_, drawing, about, origin)) in &mut found {
            if *origin == Origin::Usual && name.contains('/') && usual::find(name) == usual::find(usual::AMPLIFIERS[0]) {
                match amplifier(name, sheets) {
                    Some(d) => *drawing = d,
                    None => (*drawing, *about, *origin) = (Drawing::default(), "", Origin::Unknown),
                }
            }
        }
        let mut wanting: Vec<String> = Vec::new();
        for (name, places) in guesses(&found, sheets) {
            let Some((title, drawing, _, _)) = found.get_mut(&name) else { continue };
            wanting.push(self::title(title).to_owned());
            draw_box(drawing, &places);
        }
        for name in wanting {
            let text = word!("Symbols that are neither beside the file nor known here. They are boxes with pins where wires end, so check them. With LTspice on this computer, or the .asy file beside the schematic, they come in as they are");
            report.item(Level::Changed, text, name);
        }
        let mut ours = 0;
        for (lower, (name, drawing, about, origin)) in found {
            ours += usize::from(origin == Origin::Usual);
            let about = match drawing.attribute("Description") {
                "" => about.to_owned(),
                own => own.to_owned(),
            };
            let numbers = numbers(&drawing);
            let symbol = out.symbols.add(symbol(title(&name), &drawing, &about, &numbers));
            out.known.insert(lower, Known { title: title(&name).to_owned(), drawing, about, origin, symbol, numbers });
        }
        if ours > 0 {
            report.add(Level::Info, word!("LTspice is not on this computer, so its own symbols are drawn as they are here, with their pins in the same places"));
        }
        out
    }

    pub fn of(&self, name: &str) -> &Known {
        &self.known[&name.to_lowercase()]
    }
}

/// Places where something can be connected.
fn ends(sheet: &Sheet) -> HashSet<Pt> {
    sheet.wires.iter().flat_map(|w| [w.0, w.1]).chain(sheet.flags.iter().map(|f| f.at)).collect()
}

/// Amplifiers are drawn in two ways. The one whose pins meet more wires is it. `None` if neither
/// fits: some chips in that folder are something else.
fn amplifier(name: &str, sheets: &[&Sheet]) -> Option<Drawing> {
    let hits = |d: &Drawing| -> usize {
        let of = |s: &&Sheet| {
            let ends = ends(s);
            let parts = s.parts.iter().filter(|p| p.name.eq_ignore_ascii_case(name));
            parts.map(|p| d.pins.iter().filter(|pin| ends.contains(&p.place(pin.at))).count()).sum::<usize>()
        };
        sheets.iter().map(of).sum()
    };
    let both = usual::AMPLIFIERS.map(|n| usual::find(n).map(|u| u.drawing.clone()).unwrap_or_default());
    let [a, b] = both;
    let uses = sheets.iter().flat_map(|s| &s.parts).filter(|p| p.name.eq_ignore_ascii_case(name)).count();
    let best = if hits(&b) > hits(&a) { b } else { a };
    (hits(&best) * 5 > uses * best.pins.len() * 2).then_some(best)
}

/// Where the pins of symbols are that nobody has: where wires end beside them.
fn guesses(found: &BTreeMap<String, (String, Drawing, &str, Origin)>, sheets: &[&Sheet]) -> BTreeMap<String, Vec<Pt>> {
    const FAR: i64 = 320;
    let mut all: BTreeMap<String, (usize, BTreeMap<(i32, i32), usize>)> = BTreeMap::new();
    for sheet in sheets {
        let of = |name: &str| found.get(&name.to_lowercase()).map(|f| &f.1);
        let mut pins: HashSet<Pt> = HashSet::new();
        let mut unknown = Vec::new();
        for p in &sheet.parts {
            match of(&p.name) {
                Some(d) if !d.pins.is_empty() || !d.lines.is_empty() => pins.extend(d.pins.iter().map(|pin| p.place(pin.at))),
                _ => unknown.push(p),
            }
        }
        if unknown.is_empty() {
            continue;
        }
        unknown.iter().for_each(|p| all.entry(p.name.to_lowercase()).or_default().0 += 1);
        for end in crate::nets::Nets::new(sheet).loose_ends(&pins) {
            let far = |p: &&&crate::asc::Part| {
                let d = end - p.at;
                i64::from(d.x.abs()).max(i64::from(d.y.abs()))
            };
            let Some(p) = unknown.iter().min_by_key(far).filter(|p| far(p) <= FAR) else { continue };
            let own = p.turn.back().apply(end - p.at);
            *all.get_mut(&p.name.to_lowercase()).expect("it was just added").1.entry((own.x, own.y)).or_default() += 1;
        }
    }
    // Of several uses, most have to agree.
    let most = |(uses, places): (usize, BTreeMap<(i32, i32), usize>)| {
        places.into_iter().filter(|(_, n)| n * 3 >= uses).map(|((x, y), _)| pt(x, y)).collect()
    };
    all.into_iter().map(|(name, found)| (name, most(found))).collect()
}

/// A box with a line to each pin.
fn draw_box(d: &mut Drawing, places: &[Pt]) {
    const LEG: i32 = 16;
    let first = places.first().copied().unwrap_or_default();
    let (mut a, mut b) = places.iter().fold((first, first), |(a, b), p| (pt(a.x.min(p.x), a.y.min(p.y)), pt(b.x.max(p.x), b.y.max(p.y))));
    // Pins at the sides have legs. In a box without width they are above and below.
    let is_wide = b.x - a.x >= 64;
    let is_high = b.y - a.y >= 64;
    if is_wide || !is_high {
        (a.x, b.x) = (a.x + LEG, b.x - LEG);
        (a.y, b.y) = if is_wide && places.iter().any(|p| p.x > a.x && p.x < b.x) { (a.y + LEG, b.y - LEG) } else { (a.y - LEG, b.y + LEG) };
    } else {
        (a.x, b.x) = (a.x - LEG, b.x + LEG);
        (a.y, b.y) = (a.y + LEG, b.y - LEG);
    }
    if b.x - a.x < 32 {
        (a.x, b.x) = ((a.x + b.x) / 2 - 16, (a.x + b.x) / 2 + 16);
    }
    if b.y - a.y < 32 {
        (a.y, b.y) = ((a.y + b.y) / 2 - 16, (a.y + b.y) / 2 + 16);
    }
    let line = |shape| asy::Line { shape, wide: false, style: 0 };
    d.lines.push(line(asy::Drawn::Rect(a, b)));
    for (i, p) in places.iter().enumerate() {
        let near = pt(p.x.clamp(a.x, b.x), p.y.clamp(a.y, b.y));
        if near != *p {
            d.lines.push(line(asy::Drawn::Line(*p, near)));
        }
        let side = Stand { hidden: true, ..Stand::read("none") };
        d.pins.push(Pin { at: *p, name: (i + 1).to_string(), order: None, side, offset: 0, guessed: true });
    }
    let window = |at, word| asy::Window { at, stand: Stand::read(word), size: 2 };
    d.windows.insert(0, window(pt((a.x + b.x) / 2, a.y - 4), "Bottom"));
    d.windows.insert(3, window(pt((a.x + b.x) / 2, b.y + 4), "Top"));
}

/// The numbers of the pins: their places in a netlist where they have some.
pub fn numbers(d: &Drawing) -> Vec<String> {
    let mut taken: HashSet<u32> = HashSet::new();
    let own: Vec<Option<u32>> = d.pins.iter().map(|p| p.order.filter(|n| taken.insert(*n))).collect();
    let mut free = (1u32..).filter(|n| !taken.contains(n));
    own.into_iter().map(|n| n.or_else(|| free.next()).unwrap_or(0).to_string()).collect()
}

pub fn field(name: &str, value: &str, hidden: bool) -> Field {
    Field { name: name.to_owned(), value: value.to_owned(), hidden, ..Field::default() }
}

/// The first letter of the names of such parts.
pub fn letter(d: &Drawing) -> String {
    let prefix = d.attribute("Prefix").trim();
    let own = d.attribute("InstName").trim_end_matches(|c: char| c.is_ascii_digit() || c == '?');
    match prefix.chars().next().filter(char::is_ascii_alphabetic) {
        _ if !own.is_empty() => own.to_owned(),
        Some('X' | 'x') | None => "U".to_owned(),
        Some(c) => c.to_ascii_uppercase().to_string(),
    }
}

/// One of our symbols that looks like this one.
pub fn symbol(name: &str, d: &Drawing, about: &str, numbers: &[String]) -> Symbol {
    let mut items: Vec<SymbolItem> = Vec::new();
    let mut add = |thing| items.push(SymbolItem { unit: 1, style: 1, thing });
    d.lines.iter().for_each(|l| add(SymbolThing::Figure(l.figure())));
    for n in d.notes.iter().filter(|n| !n.stand.hidden && !n.text.trim().is_empty()) {
        add(SymbolThing::Text(text::text(&shown(&n.text), n.at, n.stand, n.size, Turn::NONE).centered()));
    }
    let middle = d.bounds().map_or(Pt::default(), |(a, b)| pt((a.x + b.x) / 2, (a.y + b.y) / 2));
    let mut offset: Option<Nm> = None;
    for (p, number) in d.pins.iter().zip(numbers) {
        let s = p.side;
        let way = match (s.hidden, s.h, s.v) {
            (true, ..) | (_, HAlign::Center, VAlign::Center) => Way::of(middle - p.at),
            (_, HAlign::Left, _) => Way::Right,
            (_, HAlign::Right, _) => Way::Left,
            (_, _, VAlign::Top) => Way::Down,
            _ => Way::Up,
        };
        // LTspice shows a name only where it says on which side.
        let is_named = !s.hidden && s != Stand::read("none") && !p.name.trim().is_empty();
        if is_named {
            offset.get_or_insert(text::length(p.offset.max(2)));
        }
        add(SymbolThing::Pin(ecad_import::schematic::Pin {
            name: match p.name.trim() {
                "" => number.clone(),
                name => letters::plain(name),
            },
            number: number.clone(),
            kind: PinKind::Passive,
            shape: PinShape::Line,
            at: text::place(p.at),
            way,
            length: 0,
            hidden: false,
            name_size: if is_named { text::size(2) } else { 0 },
            number_size: 0,
        }));
    }
    let mut out = Symbol {
        name: file_name(name),
        description: about.to_owned(),
        fields: fields(d, name, about),
        units: 1,
        name_offset: offset,
        items,
        ..Symbol::default()
    };
    out.not_on_board = !is_real(d.attribute("Prefix"));
    out.not_in_bom = out.not_on_board;
    out.hide_together();
    out
}

/// Whether something with this letter for SPICE can be a part on a board. Gates and blocks can.
pub fn is_real(prefix: &str) -> bool {
    let first = prefix.trim().chars().next().map(|c| c.to_ascii_uppercase());
    matches!(first, None | Some('A' | 'R' | 'C' | 'L' | 'D' | 'Q' | 'M' | 'J' | 'Z' | 'X'))
}

fn fields(d: &Drawing, name: &str, about: &str) -> Vec<Field> {
    let value = match d.attribute("Value") {
        "" => name,
        value => value,
    };
    let mut out = vec![
        field("Reference", &letter(d), false),
        field("Value", &shown(value), false),
        field("Footprint", "", true),
        field("Datasheet", "", true),
        field("Description", &shown(about), true),
    ];
    for (f, number) in out.iter_mut().zip([0, 3]) {
        place(f, d.windows.get(&number), Pt::default(), Turn::NONE);
    }
    out
}

/// Puts a field where a window says.
pub fn place(f: &mut Field, window: Option<&asy::Window>, at: Pt, turn: Turn) {
    match window {
        Some(w) => {
            let made = text::text("", at + turn.apply(w.at), w.stand, w.size, turn);
            (f.at, f.vertical, f.style) = (made.at, made.vertical, made.style);
            f.hidden = f.hidden || w.stand.hidden;
        }
        None => (f.at, f.hidden) = (text::place(at), true),
    }
}
