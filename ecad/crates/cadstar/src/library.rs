//! Libraries. CADSTAR keeps drawings of symbols (`.csa`), footprints (`.cpa`) and the parts that tie them
//! (`.lib`, lines of text) in files of their own.

use ecad_say::word;
use crate::attributes::{bars, field_name};
use crate::board::{Converter, parts::library_footprint};
use crate::schematic::shelf::{self, Terminal, drawing_name};
use crate::schematic::Design;
use crate::tree::Node;
use crate::{FileKind, PROGRAM, kind};
use ecad_geom::{HAlign, Nm, Pt, VAlign, pt};
use ecad_import::letters::{latin, plain};
use ecad_import::schematic::{Figure, Paint, Pen, PinKind, Power, Shape, Symbol, SymbolItem, SymbolThing, Way};
use ecad_import::{Level, Library, Report, Symbols, file_name};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Half of the grid of schematics.
const GRID: Nm = 1_270_000;

/// A part of a parts library.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub name: String,
    pub number: String,
    pub description: String,
    pub footprint: String,
    /// The letters of its designators.
    pub stem: String,
    pub fields: Vec<(String, String)>,
    labels: HashMap<i64, String>,
    names: HashMap<i64, String>,
    pub gates: Vec<Gate>,
    /// Pins that no symbol shows, with the net that they are on.
    hidden: Vec<(String, i64)>,
}

/// A symbol of a part, with its pins in the order of the terminals.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gate {
    pub symbol: String,
    pub pins: Vec<(i64, char)>,
}

/// Lines, where one that ends in `&` goes on in the next.
fn lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut goes_on = false;
    for l in text.lines() {
        let l = l.trim_end_matches('\r');
        let (own, more) = l.strip_suffix('&').map_or((l, false), |l| (l, true));
        match out.last_mut() {
            Some(last) if goes_on => last.push_str(own),
            _ => out.push(own.to_owned()),
        }
        goes_on = more;
    }
    out
}

/// `NAME (OTHER)`, with the name in quotes if it has blanks.
fn with_other(l: &str) -> (String, String) {
    let l = l.trim();
    let (name, rest) = match l.strip_prefix('"').and_then(|r| r.split_once('"')) {
        Some((name, rest)) => (name, rest),
        None => l.find('(').map_or((l, ""), |i| l.split_at(i)),
    };
    let rest = rest.trim();
    let other = rest.strip_prefix('(').map_or("", |r| r.strip_suffix(')').unwrap_or(r));
    (name.trim().to_owned(), other.trim().to_owned())
}

/// What a drawing or a footprint is called with its other form.
fn full(l: &str) -> String {
    let (name, other) = with_other(l);
    if other.is_empty() { name } else { format!("{name} ({other})") }
}

/// `1="A" 2="B"`, or without quotes.
fn assigned(text: &str) -> HashMap<i64, String> {
    let mut out = HashMap::new();
    let mut rest = text.trim_start();
    while let Some((number, after)) = rest.split_once('=') {
        let (value, next) = match after.strip_prefix('"').and_then(|a| a.split_once('"')) {
            Some(v) => v,
            None => after.split_once(char::is_whitespace).unwrap_or((after, "")),
        };
        if let Ok(n) = number.trim().parse() {
            out.insert(n, value.to_owned());
        }
        rest = next.trim_start();
    }
    out
}

/// `1.0 2.1!U`: the pin, its position and what it is. `None` if the line is something else.
fn pins(l: &str) -> Option<Vec<(i64, char)>> {
    let one = |w: &str| {
        let end = w.find(|c: char| !c.is_ascii_digit()).unwrap_or(w.len());
        let kind = w.split_once('!').and_then(|k| k.1.chars().next()).unwrap_or('U');
        let is_pin = w[end..].is_empty() || w[end..].starts_with(['.', '!']);
        w[..end].parse().ok().filter(|_| is_pin).map(|n| (n, kind))
    };
    let all: Option<Vec<(i64, char)>> = l.split_whitespace().map(one).collect();
    all.filter(|a| !a.is_empty())
}

/// The parts of a library. `None` if it is something else.
pub fn read_parts(text: &str, report: &mut Report) -> Option<Vec<Part>> {
    let all = lines(text);
    if !is_parts(text) {
        return None;
    }
    let mut out: Vec<Part> = Vec::new();
    let mut has_footprint = false;
    for l in &all {
        let l = l.trim_end();
        if let Some(head) = l.strip_prefix('.') {
            if head.eq_ignore_ascii_case("END") {
                break;
            }
            let (head, description) = head.split_once(';').unwrap_or((head, ""));
            let head = head.rsplit_once(':').filter(|v| v.1.trim().bytes().all(|b| b.is_ascii_digit())).map_or(head, |v| v.0);
            let (name, number) = with_other(head);
            out.push(Part { name, number, description: description.trim().to_owned(), ..Part::default() });
            has_footprint = false;
            continue;
        }
        let Some(part) = out.last_mut() else { continue };
        if l.trim().is_empty() {
            continue;
        }
        if !has_footprint {
            part.footprint = full(l);
            has_footprint = true;
            continue;
        }
        match l.as_bytes()[0] {
            b'*' => directive(part, &l[1..], report),
            // Attributes of schematics, of boards, of the part and of both. `!` is for those that
            // can't be changed.
            b'$' | b'%' | b'~' | b'@' => {
                let own = l[1..].trim_start_matches('!');
                let (name, value) = with_other(own);
                if let Some(name) = field_name(&name).filter(|_| !value.is_empty() && value != "-") {
                    part.fields.push((name, value));
                }
            }
            b'/' => {
                let (net, rest) = l[1..].split_once(char::is_whitespace).unwrap_or((&l[1..], ""));
                for (pin, _) in pins(rest).unwrap_or_default() {
                    part.hidden.push((net.trim_matches('"').to_owned(), pin));
                }
            }
            _ => match (pins(l), part.gates.last_mut()) {
                (Some(pins), Some(gate)) => gate.pins.extend(pins),
                _ => part.gates.push(Gate { symbol: full(l), pins: Vec::new() }),
            },
        }
    }
    Some(out)
}

fn directive(part: &mut Part, l: &str, report: &mut Report) {
    let (word, rest) = match l.strip_prefix('"').and_then(|r| r.split_once('"')) {
        Some((word, rest)) => (word, rest.trim()),
        None => l.split_once(char::is_whitespace).unwrap_or((l, "")),
    };
    let mut add = |name: &str, value: &str| {
        if !value.is_empty() {
            part.fields.push((name.to_owned(), value.to_owned()));
        }
    };
    match word {
        "STM" => part.stem = rest.trim().to_owned(),
        "PLB" => part.labels.extend(assigned(rest)),
        "PNM" => part.names.extend(assigned(rest)),
        "VALUE" => add("Value", rest.trim()),
        "SPI" => {
            let text = word!("Simulation models of parts are not taken over");
            report.item(Level::Lost, text, part.name.as_str());
        }
        // Its own name, how many pins there are, and how it is shown.
        "DFN" | "MXP" | "NGS" | "NPV" | "EQU" | "SYM" | "INT" | "EXT" => {}
        "PAC" => add("Acceptance", rest.rsplit(')').next().unwrap_or_default().trim()),
        _ => {
            if let Some(name) = field_name(word.strip_prefix("UserField").filter(|w| !w.is_empty()).unwrap_or(word)) {
                add(&name, rest.trim());
            }
        }
    }
}

/// Whether a text begins like a parts library.
pub fn is_parts(text: &str) -> bool {
    let mut all = text.lines().map(str::trim_end).filter(|l| !l.is_empty());
    let Some(first) = all.next() else { return false };
    if first.starts_with("# FORMAT ") {
        return true;
    }
    // Those that other programs make begin with a part at once.
    let version = first.split(';').next().and_then(|h| h.rsplit_once(':')).map(|v| v.1.trim());
    let is_part = first.starts_with('.') && version.is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()));
    is_part && all.take(3).any(|l| l.starts_with('*'))
}

/// Whether a file is a library, or belongs to one.
pub fn is_one(name: &str, data: &[u8]) -> bool {
    match kind(data) {
        Some(FileKind::Footprints | FileKind::Symbols) => true,
        Some(_) => false,
        None => name.to_lowercase().ends_with(".lib") && is_parts(&latin(&data[..data.len().min(20_000)])),
    }
}

/// What several files hold together.
#[derive(Default)]
struct Shelf {
    parts: Vec<Part>,
    symbols: Vec<Node>,
    footprints: Vec<Node>,
    report: Report,
}

fn stem(path: &str) -> String {
    let end = path.rfind('.').filter(|i| !path[*i..].contains(['/', '\\'])).unwrap_or(path.len());
    path[..end].to_lowercase()
}

fn folder(path: &str) -> &str {
    path.rfind(['/', '\\']).map_or("", |i| &path[..i])
}

fn definitions(root: &Node) -> impl Iterator<Item = &Node> {
    root.get("LIBRARY").into_iter().flat_map(|l| l.all("SYMDEF"))
}

impl Shelf {
    fn add(&mut self, name: &str, data: &[u8]) -> Option<()> {
        match kind(data) {
            Some(FileKind::Footprints) => self.footprints.push(crate::read(data)?),
            Some(FileKind::Symbols) => self.symbols.push(crate::read(data)?),
            Some(_) => return None,
            None if is_one(name, data) => self.parts.extend(read_parts(&latin(data), &mut self.report)?),
            None => return None,
        }
        Some(())
    }

    fn drawings(&self) -> HashSet<String> {
        self.symbols.iter().flat_map(definitions).map(|s| drawing_name(s).to_lowercase()).collect()
    }

    fn footprint_names(&self) -> HashSet<String> {
        self.footprints.iter().flat_map(definitions).map(|s| drawing_name(s).to_lowercase()).collect()
    }

    /// Whether everything that its parts name is there.
    fn is_whole(&self) -> bool {
        let (drawings, footprints) = (self.drawings(), self.footprint_names());
        self.parts.iter().all(|p| {
            footprints.contains(&p.footprint.to_lowercase())
                && p.gates.iter().all(|g| drawings.contains(&g.symbol.to_lowercase()))
        })
    }

    fn library(mut self) -> Library {
        let mut out = Library { source: PROGRAM.to_owned(), report: std::mem::take(&mut self.report), ..Library::default() };
        self.add_footprints(&mut out);
        let designs: Vec<Design> = self.symbols.iter().map(Design::new).collect();
        let mut drawings: HashMap<String, (&Design, &Node)> = HashMap::new();
        for d in &designs {
            for s in definitions(d.root) {
                drawings.entry(drawing_name(s).to_lowercase()).or_insert((d, s));
            }
        }
        let mut symbols = Symbols::default();
        let mut used = HashSet::new();
        for p in &self.parts {
            p.gates.iter().for_each(|g| _ = used.insert(g.symbol.to_lowercase()));
            symbols.add(part(p, &drawings, &mut out.report));
        }
        let mut left: Vec<(&String, &(&Design, &Node))> = drawings.iter().filter(|d| !used.contains(d.0)).collect();
        left.sort_by_key(|l| l.0);
        for (_, (d, s)) in left {
            match s.text(1) {
                "SIGNALREF" => {
                    let text = word!("Signs that lead to other sheets are labels here, which need no symbol");
                    out.report.item(Level::Info, text, s.text(2));
                }
                _ => _ = symbols.add(alone(d, s)),
            }
        }
        out.symbols = symbols.all;
        out
    }

    fn add_footprints(&self, out: &mut Library) {
        let kinds: HashMap<String, &Part> = self.parts.iter().map(|p| (p.footprint.to_lowercase(), p)).collect();
        for root in &self.footprints {
            let mut c = Converter::new(root);
            let mut all = Vec::new();
            for s in definitions(root) {
                let names = kinds.get(&drawing_name(s).to_lowercase()).map(|p| p.names.clone()).unwrap_or_default();
                all.push(library_footprint(&mut c, s, names));
            }
            let (mut board, report) = c.finish();
            board.footprints = all;
            out.report.append(report);
            for name in board.repair_courtyards() {
                let text = word!("Lines in courtyards that enclose nothing moved to the fabrication layer");
                out.report.item(Level::Info, text, name);
            }
            out.add_footprints(board, Default::default());
        }
    }
}

fn type_of(letter: char) -> PinKind {
    match letter.to_ascii_uppercase() {
        'I' => PinKind::Input,
        'N' => PinKind::Output,
        'O' => PinKind::OpenCollector,
        'B' => PinKind::Bidirectional,
        'T' => PinKind::TriState,
        'P' | 'G' => PinKind::PowerIn,
        _ => PinKind::Passive,
    }
}

/// The symbol of a part.
fn part(p: &Part, drawings: &HashMap<String, (&Design, &Node)>, report: &mut Report) -> Symbol {
    let label = file_name(&p.name);
    let gates: Vec<&Gate> = p.gates.iter().filter(|g| !g.pins.is_empty() || p.gates.len() == 1).collect();
    let mut out = Symbol {
        name: if label.is_empty() { "Part".to_owned() } else { label },
        description: plain(&p.description),
        units: gates.len().max(1) as u32,
        name_offset: Some(508_000),
        ..Symbol::default()
    };
    let count = gates.len();
    for (i, g) in gates.iter().enumerate() {
        let terminals: BTreeMap<i64, Terminal> = g.pins.iter().zip(1..).map(|((pin, letter), t)| {
            let number = p.names.get(pin).cloned().unwrap_or_else(|| pin.to_string());
            let name = p.labels.get(pin).map(|l| plain(&bars(l))).unwrap_or_default();
            (t, Terminal { number: plain(&bars(&number)), name, kind: type_of(*letter) })
        }).collect();
        let things = match drawings.get(&g.symbol.to_lowercase()) {
            Some((d, s)) => {
                if s.all("TERMINAL").count() != terminals.len() {
                    let text = word!("Symbols with another number of pins than their part says");
                    report.item(Level::Lost, text, p.name.as_str());
                }
                on_grid(shelf::drawn(d, s, |t| terminals.get(&t).cloned()))
            }
            None => {
                let text = word!("Parts whose symbol is in another file got a box with their pins. The file has to be next to this one (.csa)");
                report.item(Level::Changed, text, p.name.as_str());
                boxed(terminals.into_values().collect())
            }
        };
        let unit = if count > 1 { i as u32 + 1 } else { 0 };
        out.items.extend(things.into_iter().map(|thing| SymbolItem { unit, style: 0, thing }));
    }
    for (net, pin) in &p.hidden {
        let mut thing = shelf::pin(pt(0, 0), Way::Up, 0, pin.to_string(), plain(&bars(net)), PinKind::PowerIn);
        if let SymbolThing::Pin(p) = &mut thing {
            p.hidden = true;
        }
        out.items.push(SymbolItem { unit: u32::from(count > 1), style: 0, thing });
    }
    let value = p.fields.iter().find(|f| f.0 == "Value").map_or(p.name.as_str(), |f| &f.1);
    let prefix = if p.stem.is_empty() { "U" } else { &p.stem };
    out.fields = vec![shelf::field("Reference", prefix, false), shelf::field("Value", &plain(value), false)];
    place_fields(&mut out);
    out.fields.push(shelf::field("Footprint", &file_name(&p.footprint), true));
    let is_link = |f: &&(String, String)| f.0.to_lowercase().contains("datasheet") && f.1.contains("://");
    out.fields.push(shelf::field("Datasheet", p.fields.iter().find(is_link).map_or("", |f| &f.1), true));
    let more = [("Part Number".to_owned(), p.number.clone())].into_iter().filter(|n| !n.1.is_empty());
    for (name, value) in more.chain(p.fields.iter().filter(|f| !is_link(f)).cloned()) {
        if !out.fields.iter().any(|f| f.name.eq_ignore_ascii_case(&name)) {
            out.fields.push(shelf::field(&name, &plain(&value), true));
        }
    }
    out.names_hidden = out.items.iter().all(|i| !matches!(&i.thing, SymbolThing::Pin(p) if !p.name.is_empty() && !p.hidden));
    out
}

/// Names go above and below the drawing.
fn place_fields(out: &mut Symbol) {
    let around = out.bounds();
    let places = [(around.min.y - GRID, VAlign::Bottom), (around.max.y + GRID, VAlign::Top)];
    for (f, (y, v_align)) in out.fields.iter_mut().zip(places) {
        f.at = pt(around.min.x, y);
        (f.style.h_align, f.style.v_align) = (HAlign::Left, v_align);
    }
}

/// A drawing that no part has.
fn alone(d: &Design, s: &Node) -> Symbol {
    let is_power = s.text(1) == "GLOBALSIGNAL";
    let kind = if is_power { PinKind::PowerIn } else { PinKind::Passive };
    let things = shelf::drawn(d, s, |t| Some(Terminal { number: t.to_string(), name: String::new(), kind }));
    let name = if is_power && !s.text(2).trim().is_empty() { s.text(2).trim().to_owned() } else { drawing_name(s) };
    let label = file_name(&name);
    let mut out = Symbol {
        name: if label.is_empty() { "Symbol".to_owned() } else { label },
        units: 1,
        power: if is_power { Power::Global } else { Power::No },
        names_hidden: true,
        numbers_hidden: is_power,
        items: on_grid(things).into_iter().map(|thing| SymbolItem { unit: 0, style: 0, thing }).collect(),
        ..Symbol::default()
    };
    out.fields = vec![
        shelf::field("Reference", if is_power { "#PWR" } else { "U" }, is_power),
        shelf::field("Value", &plain(&bars(&name)), false),
    ];
    place_fields(&mut out);
    out
}

/// Moves a drawing so that wires reach its pins on the grid.
fn on_grid(mut things: Vec<SymbolThing>) -> Vec<SymbolThing> {
    let mut votes: BTreeMap<(i32, i32), usize> = BTreeMap::new();
    for t in &things {
        if let SymbolThing::Pin(p) = t {
            *votes.entry((p.at.x.rem_euclid(GRID), p.at.y.rem_euclid(GRID))).or_default() += 1;
        }
    }
    let near = |v: Nm| if v > GRID / 2 { GRID - v } else { -v };
    let Some(((x, y), _)) = votes.into_iter().max_by_key(|((x, y), n)| (*n, -x, -y)) else { return things };
    let by = pt(near(x), near(y));
    for t in &mut things {
        match t {
            SymbolThing::Pin(p) => p.at += by,
            SymbolThing::Figure(f) => f.shape.map(|p| p + by),
            SymbolThing::Text(t) => t.at += by,
            SymbolThing::Box(b) => b.at += by,
        }
    }
    things
}

/// A box with pins on two sides, for a part without a drawing.
pub fn boxed(pins: Vec<Terminal>) -> Vec<SymbolThing> {
    const STEP: Nm = 2_540_000;
    let rows = pins.len().div_ceil(2).max(1) as Nm;
    let longest = |all: &[Terminal]| all.iter().map(|p| p.name.chars().count()).max().unwrap_or(0) as Nm;
    let (left, right) = pins.split_at(pins.len().div_ceil(2));
    let steps = ((longest(left) + longest(right)) * 1_270_000 + STEP * 4 - 1) / (STEP * 2);
    let wide = steps.max(2) * STEP * 2;
    let top = -(rows / 2) * STEP;
    let shape = Shape::Rect { a: pt(-wide / 2, top - STEP), b: pt(wide / 2, top + rows * STEP), radius: 0 };
    let mut out = vec![SymbolThing::Figure(Figure { shape, pen: Pen { width: 254_000, ..Pen::default() }, paint: Paint::Body })];
    let count = pins.len();
    for (i, p) in pins.into_iter().enumerate() {
        let half = count.div_ceil(2);
        let is_left = i < half;
        // Round the chip, as the numbers go.
        let row = if is_left { i } else { count - 1 - i } as Nm;
        let at: Pt = pt(if is_left { -wide / 2 - STEP } else { wide / 2 + STEP }, top + row * STEP);
        out.push(shelf::pin(at, if is_left { Way::Right } else { Way::Left }, STEP, p.number, p.name, p.kind));
    }
    out
}

/// The library that one file is.
pub fn import_one(name: &str, data: &[u8]) -> Option<Library> {
    let mut shelf = Shelf::default();
    shelf.add(name, data)?;
    Some(shelf.library())
}

/// The libraries in these files, each with the path of its first file. Files of the same name make
/// up one. What its parts name but it does not have comes from the others in its folder. `only`
/// is the path of a file whose library is wanted alone.
pub fn import(files: &[(&str, &[u8])], only: Option<&str>) -> Vec<(String, Library)> {
    let mut families: Vec<(String, &str)> = Vec::new();
    for (path, _) in files.iter().filter(|(p, d)| is_one(p, d)) {
        let own = stem(path);
        if !families.iter().any(|f| f.0 == own) {
            families.push((own, path));
        }
    }
    let read = |own: &dyn Fn(&str) -> bool| {
        let mut shelf = Shelf::default();
        for (path, data) in files.iter().filter(|f| own(f.0)) {
            shelf.add(path, data);
        }
        shelf
    };
    let mut out = Vec::new();
    // Parts take along what is only there for them.
    let mut taken: HashSet<String> = HashSet::new();
    let own: Vec<(&(String, &str), Shelf)> = families.iter().map(|f| (f, read(&|p| stem(p) == f.0))).collect();
    let has_parts = |f: &str| own.iter().any(|(k, s)| folder(k.1) == folder(f) && !s.parts.is_empty());
    for ((family, path), shelf) in &own {
        if only.is_some_and(|o| stem(o) != *family) || shelf.parts.is_empty() {
            continue;
        }
        let mut whole = read(&|p| folder(p) == folder(path) && (stem(p) == *family || !p.to_lowercase().ends_with(".lib")));
        whole.keep_named(shelf);
        taken.extend(whole.drawings().into_iter().chain(whole.footprint_names()));
        out.push(((*path).to_owned(), whole.library()));
    }
    for ((family, path), mut shelf) in own.iter().map(|(f, _)| (f, read(&|p| stem(p) == f.0))) {
        if only.is_some_and(|o| stem(o) != *family) || !shelf.parts.is_empty() {
            continue;
        }
        if only.is_none() && has_parts(path) {
            shelf.drop_named(&taken);
        }
        if shelf.drawings().is_empty() && shelf.footprint_names().is_empty() {
            continue;
        }
        out.push(((*path).to_owned(), shelf.library()));
    }
    out
}

impl Shelf {
    /// Leaves out drawings and footprints of other files that its parts don't name.
    fn keep_named(&mut self, own: &Shelf) {
        let mut names: HashSet<String> = own.drawings().into_iter().chain(own.footprint_names()).collect();
        for p in &self.parts {
            names.insert(p.footprint.to_lowercase());
            names.extend(p.gates.iter().map(|g| g.symbol.to_lowercase()));
        }
        self.retain(|n| names.contains(n));
    }

    fn drop_named(&mut self, names: &HashSet<String>) {
        self.retain(|n| !names.contains(n));
    }

    fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        for root in self.symbols.iter_mut().chain(&mut self.footprints) {
            for l in root.nodes.iter_mut().filter(|n| n.name == "LIBRARY") {
                l.nodes.retain(|s| s.name != "SYMDEF" || keep(&drawing_name(s).to_lowercase()));
            }
        }
    }
}

/// The one library that all these files are, whatever they are called.
pub fn import_as_one(files: &[(&str, &[u8])]) -> Option<Library> {
    let mut shelf = Shelf::default();
    let added = files.iter().filter(|(path, data)| shelf.add(path, data).is_some()).count();
    (added > 0).then(|| shelf.library())
}

/// Whether the library of this file has all that it names, without others in its folder.
pub fn is_whole(files: &[(&str, &[u8])], only: &str) -> bool {
    let own = stem(only);
    let mut shelf = Shelf::default();
    for (path, data) in files.iter().filter(|f| stem(f.0) == own) {
        shelf.add(path, data);
    }
    shelf.is_whole()
}
