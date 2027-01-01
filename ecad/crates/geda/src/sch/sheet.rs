//! Makes one of our schematics out of the pages of a design.

use ecad_say::{say, word};
use super::draw::{self, MIL, long, unit};
use super::file::{self, Look, Note, Object, Part, Sheet, Thing};
use super::home::{self, Places};
use super::nets::{self, Nets};
use super::shelf::{self, Kind, Made, PITCH, Shelf, field, put};
use super::usual;
use crate::PROGRAM;
use ecad_geom::{HAlign, Nm, Pt, Rect, VAlign, pt};
use ecad_import::schematic::{self, Direction, Field, Label, LabelKind, Page, Pen, PinKind, Schematic, SymbolThing, TextStyle, Turn, Way, Wire};
use ecad_import::{Builder, FrameLook, Import, KnownPin, Level, PageNames, Placed, Port, Report, Severity, Symbols, compare_nets, frame, labels, letters};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

/// How deep pages may lie below each other, and how many.
const DEEPEST: usize = 20;
const MOST: usize = 2_000;

/// A page with what it is called.
struct Leaf {
    sheet: Sheet,
    title: String,
    /// The files it is made of. The first pages have none.
    source: String,
    /// For each of its things, the page that it stands for.
    below: HashMap<usize, usize>,
    /// How many uses it has.
    uses: usize,
    is_top: bool,
}

/// What something on a page is for.
#[derive(Clone, Debug, PartialEq)]
enum Role {
    /// Only lines and texts.
    Drawing,
    /// The line from a wire to a bus.
    Ripper,
    /// Marks that its pins are open.
    Open,
    /// Leads to the page above.
    Port(String, Direction),
    /// Gives a net its name.
    Sign(String),
    Block(usize),
    /// A part: which one, which of its drawings, and its slot.
    Real(usize, usize, u32),
}

/// A part with all its drawings.
#[derive(Default)]
struct Real {
    name: String,
    kinds: Vec<usize>,
    /// Nets for pins that are in no drawing, and for those that are.
    nets: BTreeMap<String, String>,
    /// What the first of its drawings says: its value and its footprint.
    value: String,
    footprint: String,
    /// The page where its supply pins go.
    page: usize,
}

fn notes_of(o: &Object) -> impl Iterator<Item = &Note> {
    o.notes.iter()
}

fn reference(o: &Object) -> &str {
    o.value("refdes").or_else(|| o.value("uref")).unwrap_or_default().trim()
}

/// What a schematic calls its parts and nets.
pub fn names(data: &[u8]) -> ecad_import::pair::Names {
    let sheet = file::read(data);
    let mut parts = Vec::new();
    let mut nets = Vec::new();
    for o in &sheet.objects {
        match &o.thing {
            Thing::Part(_) => {
                parts.extend(Some(reference(o).to_owned()).filter(|r| !r.is_empty() && !r.contains('?')));
                nets.extend(shelf::nets(&o.notes).into_iter().map(|n| n.0));
            }
            Thing::Net(..) => nets.extend(o.value("netname").or_else(|| o.value("label")).map(str::to_owned)),
            _ => {}
        }
    }
    ecad_import::pair::Names::new(false, parts.iter().map(String::as_str), nets.iter().map(String::as_str))
}

const DAMAGED: &str = word!("The file is damaged or ends too early, so these lines are missing");

/// A symbol as a library of one part.
pub fn library(name: &str, data: &[u8]) -> ecad_import::Library {
    let sheet = file::read(data);
    let drawing = shelf::Drawing::new(sheet.objects);
    let own = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let own = own.strip_suffix(".sym").unwrap_or(own).to_owned();
    let mut out = ecad_import::Library { source: PROGRAM.to_owned(), ..ecad_import::Library::default() };
    if sheet.damaged > 0 {
        out.report.item(Level::Lost, DAMAGED, say!("{} lines", sheet.damaged));
    }
    for (kind, count) in sheet.unknown {
        out.report.item(Level::Lost, word!("Things of a kind that is not known here"), format!("{kind} ({count})"));
    }
    let kind = Kind { name: own, drawing, origin: shelf::Origin::Beside };
    let net = kind.drawing.nets.first().filter(|n| is_sign(&kind) && n.1.len() == 1).map(|n| n.0.clone());
    let symbol = match net {
        Some(net) => shelf::sign(&kind, &net),
        None => {
            let drawn: HashSet<&String> = kind.drawing.pins.iter().map(|p| &p.number).chain(kind.drawing.slots.values().flatten()).collect();
            let hidden: Vec<(String, String)> = kind.drawing.nets.iter().flat_map(|(net, pins)| pins.iter().map(move |p| (p.clone(), net.clone()))).filter(|(p, _)| !drawn.contains(p)).collect();
            let mut made = shelf::symbol(&[&kind], &hidden).symbol;
            for n in kind.drawing.notes.iter().filter_map(Note::pair).filter(|n| !shelf::is_noise(n.0) && n.0 != "device") {
                made.fields.push(field(n.0, &draw::words(n.1), true));
            }
            made
        }
    };
    out.symbols.push(symbol);
    out
}

fn is_sign(k: &Kind) -> bool {
    k.drawing.pins.len() == 1 && !k.drawing.is_graphical && k.drawing.value("refdes").is_empty() && k.drawing.value("uref").is_empty()
}

/// A schematic with the pages that belong to it, and what its board calls parts that have another
/// name here. `path` is where it is.
pub fn import(name: &str, data: &[u8], path: Option<&Path>) -> Option<(Import, HashMap<String, String>)> {
    file::is_one(data).then(|| convert(name, data, path))
}

/// The files of the pages below.
fn sources<'a>(notes: impl Iterator<Item = &'a Note>) -> Vec<String> {
    let all = notes.filter_map(Note::pair).filter(|p| p.0 == "source");
    all.flat_map(|p| p.1.split(',').map(|f| f.trim().to_owned())).filter(|f| !f.is_empty()).collect()
}

/// Those that count if the part itself names none.
fn symbol_sources(p: &file::Part, places: &Places) -> Vec<String> {
    let of = |all: &[Object]| sources(all.iter().filter_map(|o| if let Thing::Text(n) = &o.thing { Some(n) } else { None }));
    match &p.inside {
        Some(all) => of(all),
        None => places.symbol(&p.name).map(|(data, _)| of(&file::read(&data).objects)).unwrap_or_default(),
    }
}

/// The pages and all that they stand on.
fn pages(name: &str, own: &str, data: &[u8], places: &Places, report: &mut Report) -> Vec<Leaf> {
    let mut titles = PageNames::default();
    let mut leaf = |sheet: Sheet, name: &str, source: &str| Leaf { sheet, title: titles.take(name), source: source.to_owned(), below: HashMap::new(), uses: 1, is_top: source.is_empty() };
    let mut tops: Vec<(String, Sheet)> = Vec::new();
    let first = file::read(data);
    if let Some((names, is_said)) = places.folder.as_deref().and_then(|f| home::pages(f, own)) {
        let refs = |s: &Sheet| s.objects.iter().filter(|o| matches!(o.thing, Thing::Part(_))).map(|o| reference(o).to_owned()).filter(|r| !r.is_empty() && !r.contains('?')).collect::<HashSet<String>>();
        let nets = |s: &Sheet| s.objects.iter().filter_map(|o| o.value("netname").map(str::to_owned)).collect::<HashSet<String>>();
        let (parts, signals) = (refs(&first), nets(&first));
        for n in names {
            if n == own {
                tops.push((name.to_owned(), first.clone()));
                continue;
            }
            let Some(sheet) = places.page(&n).filter(|d| file::is_one(d)).map(|d| file::read(&d)) else {
                report.item(Level::Lost, word!("Pages that are not beside the file"), n);
                continue;
            };
            // Those that are only named in a row have to fit together.
            if is_said || refs(&sheet).is_disjoint(&parts) && !nets(&sheet).is_disjoint(&signals) {
                tops.push((n.strip_suffix(".sch").unwrap_or(&n).to_owned(), sheet));
            }
        }
    }
    if tops.len() < 2 {
        tops = vec![(name.to_owned(), first)];
    }
    let mut out: Vec<Leaf> = tops.into_iter().map(|(name, sheet)| leaf(sheet, &name, "")).collect();
    let mut depth = vec![0; out.len()];
    let mut i = 0;
    // The pages below that symbols name by themselves.
    let mut said: HashMap<String, Vec<String>> = HashMap::new();
    while i < out.len() {
        for k in 0..out[i].sheet.objects.len() {
            let o = &out[i].sheet.objects[k];
            let Thing::Part(p) = &o.thing else { continue };
            let mut files = sources(notes_of(o));
            if files.is_empty() {
                files = said.entry(p.name.clone()).or_insert_with(|| symbol_sources(p, places)).clone();
            }
            if files.is_empty() {
                continue;
            }
            let source = files.join(", ");
            if let Some(there) = out.iter().position(|l| l.source == source) {
                out[there].uses += 1;
                out[i].below.insert(k, there);
                continue;
            }
            let mut sheet = Sheet::default();
            for f in &files {
                let Some(data) = places.page(f).filter(|d| file::is_one(d) && depth[i] < DEEPEST && out.len() < MOST) else {
                    report.item(Level::Lost, word!("Pages that are not beside the file"), f);
                    continue;
                };
                add(&mut sheet, file::read(&data));
            }
            if sheet.objects.is_empty() {
                continue;
            }
            if files.len() > 1 {
                report.item(Level::Changed, word!("Several pages that are behind one symbol are side by side on one page now"), &source);
            }
            let title = files[0].rsplit('/').next().unwrap_or(&files[0]);
            out[i].below.insert(k, depth.len());
            out.push(leaf(sheet, title.strip_suffix(".sch").unwrap_or(title), &source));
            depth.push(depth[i] + 1);
        }
        i += 1;
    }
    out
}

/// Puts a page to the right of another.
fn add(to: &mut Sheet, mut other: Sheet) {
    if let (Some((_, b)), Some((a, _))) = (file::bounds(&to.objects), file::bounds(&other.objects)) {
        // A part's own size is not known here, so there is much room.
        let by = pt((b.x - a.x + 20_000) / 100 * 100, 0);
        other.objects.iter_mut().for_each(|o| shift(o, by));
    }
    to.objects.extend(other.objects);
    to.damaged += other.damaged;
    other.unknown.into_iter().for_each(|(k, n)| *to.unknown.entry(k).or_default() += n);
}

fn shift(o: &mut Object, by: Pt) {
    o.notes.iter_mut().for_each(|n| n.at += by);
    match &mut o.thing {
        Thing::Line(a, b, _) | Thing::Box(a, b, _) | Thing::Net(a, b) | Thing::Bus(a, b) | Thing::Pin(a, b) => {
            *a += by;
            *b += by;
        }
        Thing::Circle(c, ..) | Thing::Arc(c, ..) | Thing::Picture(c, ..) => *c += by,
        Thing::Path(all, _) => all.iter_mut().flatten().for_each(|p| *p += by),
        Thing::Text(n) => n.at += by,
        Thing::Part(p) => {
            p.at += by;
            p.inside.iter_mut().flatten().for_each(|o| shift(o, by));
        }
    }
}

/// The files of all pages that come along with a schematic.
pub fn others(name: &str, data: &[u8], path: &Path) -> Vec<std::path::PathBuf> {
    let places = Places::new(Some(path.parent().filter(|f| !f.as_os_str().is_empty()).unwrap_or(Path::new("."))));
    let own = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let leaves = pages(name, &own, data, &places, &mut Report::default());
    let tops = leaves.iter().filter(|l| l.is_top && l.title != name).map(|l| format!("{}.sch", l.title));
    let below = leaves.iter().filter(|l| !l.is_top).flat_map(|l| l.source.split(", ").map(str::to_owned));
    tops.chain(below).filter_map(|f| places.page_file(&f)).collect()
}

struct Design<'a> {
    leaves: &'a [Leaf],
    shelf: &'a Shelf,
    /// For each page, what its things are for.
    roles: Vec<BTreeMap<usize, Role>>,
    reals: Vec<Real>,
    nets: Nets,
    /// Parts that had the name of another one, with the name they have now.
    twins: Vec<(String, String)>,
    /// Whether the names of nets of a page below are its own.
    own_names: bool,
}

/// The net names of a part: those of its symbol, where the part itself says nothing else.
fn nets_of(o: &Object, k: &Kind) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for (net, pins) in shelf::nets(&o.notes).into_iter().chain(k.drawing.nets.iter().cloned()) {
        for p in pins {
            out.entry(p).or_insert_with(|| net.clone());
        }
    }
    out
}

fn slot_of(o: &Object, k: &Kind) -> u32 {
    let own = o.value("slot").unwrap_or_else(|| k.drawing.value("slot")).trim().parse().ok();
    own.filter(|s| k.drawing.slots.contains_key(s)).or_else(|| k.drawing.slots.keys().next().copied()).unwrap_or(1)
}

fn direction(k: &Kind, o: &Object) -> Direction {
    let device = o.value("device").unwrap_or_else(|| k.drawing.value("device")).to_ascii_uppercase();
    let name = k.name.to_ascii_lowercase();
    match () {
        () if device == "INPUT" || device == "IPAD" || name.starts_with("in-") || name.starts_with("input-") => Direction::Input,
        () if device == "OUTPUT" || device == "OPAD" || name.starts_with("out-") || name.starts_with("output-") => Direction::Output,
        () if device == "IO" || device == "IOPAD" || name.starts_with("io-") => Direction::Bidirectional,
        () => Direction::Passive,
    }
}

impl<'a> Design<'a> {
    fn new(leaves: &'a [Leaf], shelf: &'a Shelf, places: &Places) -> Design<'a> {
        let mut out = Design { leaves, shelf, roles: Vec::new(), reals: Vec::new(), nets: Nets::default(), twins: Vec::new(), own_names: places.said.own_names.unwrap_or(true) };
        let own_references = places.said.own_references.unwrap_or(true);
        // The names that each page below can have as its pins.
        let mut pins: HashMap<usize, HashSet<String>> = HashMap::new();
        for l in leaves {
            for (k, below) in &l.below {
                let Thing::Part(p) = &l.sheet.objects[*k].thing else { continue };
                pins.entry(*below).or_default().extend(shelf.kinds[shelf.of(p)].drawing.pins.iter().map(|p| p.label.clone()));
            }
        }
        let mut known: HashMap<(Option<usize>, String), usize> = HashMap::new();
        for (i, l) in leaves.iter().enumerate() {
            let mut roles = BTreeMap::new();
            for (k, o) in l.sheet.objects.iter().enumerate() {
                let Thing::Part(p) = &o.thing else { continue };
                let index = shelf.of(p);
                let kind = &shelf.kinds[index];
                let d = &kind.drawing;
                let name = reference(o);
                let is_graphical = d.is_graphical || o.value("graphical") == Some("1");
                let nets = nets_of(o, kind);
                let role = match () {
                    () if let Some(below) = l.below.get(&k) => Role::Block(*below),
                    () if d.is_open_mark(&kind.name) => Role::Open,
                    () if kind.name.starts_with("busripper") || is_graphical && d.pins.len() == 1 && d.value("device") == "none" => Role::Ripper,
                    () if is_graphical || d.pins.is_empty() && name.is_empty() => Role::Drawing,
                    () if !l.is_top && d.pins.len() == 1 && !name.is_empty() && (direction(kind, o) != Direction::Passive || pins.get(&i).is_some_and(|p| p.contains(name))) => Role::Port(name.to_owned(), direction(kind, o)),
                    () if name.is_empty() && d.pins.len() == 1 && nets.len() == 1 => Role::Sign(nets.into_values().next().unwrap_or_default()),
                    () => {
                        let slot = slot_of(o, kind);
                        let scope = (!l.is_top && own_references).then_some(i);
                        let key = (scope, name.to_owned());
                        // Parts without a number yet are all different.
                        let there = known.get(&key).copied().filter(|_| !name.is_empty() && !name.contains('?'));
                        let at = there.unwrap_or_else(|| {
                            out.reals.push(Real { name: name.to_owned(), page: i, ..Real::default() });
                            out.reals.len() - 1
                        });
                        known.insert(key, at);
                        let real = &mut out.reals[at];
                        let which = real.kinds.iter().position(|n| *n == index).unwrap_or_else(|| {
                            real.kinds.push(index);
                            real.kinds.len() - 1
                        });
                        if !name.is_empty() {
                            let say = |to: &mut String, name: &str| {
                                if to.is_empty() {
                                    o.value(name).unwrap_or_default().trim().clone_into(to);
                                }
                            };
                            say(&mut real.value, "value");
                            say(&mut real.footprint, "footprint");
                        }
                        // What the part says goes before what its symbol does.
                        for (net, pins) in shelf::nets(&o.notes) {
                            pins.into_iter().for_each(|p| _ = real.nets.insert(p, net.clone()));
                        }
                        for (pin, net) in nets {
                            real.nets.entry(pin).or_insert(net);
                        }
                        Role::Real(at, which, slot)
                    }
                };
                roles.insert(k, role);
            }
            out.roles.push(roles);
        }
        out.connect();
        out.part_twins();
        out
    }

    /// Whether wires or pins of a page lie on a bus without an entry between them.
    fn touches_bus(&self, page: usize) -> bool {
        let of = |is_bus: bool| {
            self.leaves[page].sheet.objects.iter().filter_map(move |o| match o.thing {
                Thing::Bus(a, b) if is_bus => Some((a, b)),
                Thing::Net(a, b) if !is_bus => Some((a, b)),
                _ => None,
            })
        };
        let pins = self.roles[page].iter().filter(|(_, r)| !matches!(r, Role::Ripper)).flat_map(|(k, _)| {
            let (_, p, kind) = self.part(page, *k);
            kind.drawing.pins.iter().map(move |pin| p.place(pin.at))
        });
        let ends: Vec<Pt> = of(false).flat_map(|w| [w.0, w.1]).chain(pins).collect();
        of(true).any(|bus| ends.iter().any(|p| nets::is_on(*p, bus)) || of(false).any(|w| nets::is_on(bus.0, w) || nets::is_on(bus.1, w)))
    }

    /// Takes apart what has the same name, the same drawing and the same slot, but other nets.
    fn part_twins(&mut self) {
        let mut seen: HashMap<(usize, usize, u32), Vec<usize>> = HashMap::new();
        for page in 0..self.roles.len() {
            for (k, role) in self.roles[page].clone() {
                let Role::Real(real, which, slot) = role else { continue };
                let (_, p, kind) = self.part(page, k);
                if self.reals[real].name.is_empty() || kind.drawing.pins.is_empty() {
                    continue;
                }
                let own: Vec<usize> = kind.drawing.pins.iter().map(|pin| self.nets.at(page, p.place(pin.at))).collect();
                let first = seen.entry((real, which, slot)).or_insert_with(|| own.clone());
                if *first == own {
                    continue;
                }
                let first = &self.reals[real];
                let (name, kinds, nets) = (first.name.clone(), vec![first.kinds[which]], first.nets.clone());
                let (value, footprint) = (first.value.clone(), first.footprint.clone());
                let start = name.trim_end_matches(|c: char| c.is_ascii_digit());
                let free = |n: &String| !self.reals.iter().any(|r| r.name.eq_ignore_ascii_case(n));
                let new = (1..).map(|n| format!("{start}{n}")).find(free).unwrap_or_default();
                self.twins.push((name, new.clone()));
                self.reals.push(Real { name: new, kinds, nets, value, footprint, page });
                self.roles[page].insert(k, Role::Real(self.reals.len() - 1, 0, slot));
            }
        }
    }

    fn part(&self, page: usize, k: usize) -> (&'a Object, &'a Part, &'a Kind) {
        let o = &self.leaves[page].sheet.objects[k];
        let Thing::Part(p) = &o.thing else { unreachable!("only parts have a role") };
        (o, p, &self.shelf.kinds[self.shelf.of(p)])
    }

    /// The pages that share the names of nets with this one: all, or only itself.
    fn scope(&self, page: usize) -> Option<usize> {
        (self.own_names && !self.leaves[page].is_top).then_some(page)
    }

    fn connect(&mut self) {
        for l in self.leaves {
            let wires: Vec<(Pt, Pt)> = l.sheet.objects.iter().filter_map(|o| if let Thing::Net(a, b) = o.thing { Some((a, b)) } else { None }).collect();
            self.nets.page(&wires);
        }
        for (i, l) in self.leaves.iter().enumerate() {
            for (wire, o) in l.sheet.objects.iter().filter(|o| matches!(o.thing, Thing::Net(..))).enumerate() {
                for name in o.notes.iter().filter_map(Note::pair).filter(|p| p.0 == "netname" || p.0 == "label").map(|p| p.1.trim()) {
                    let net = self.nets.of_wire(i, wire);
                    self.nets.name(net, self.scope(i), name);
                }
            }
            for (k, role) in self.roles[i].clone() {
                let (_, p, kind) = self.part(i, k);
                let pins = &kind.drawing.pins;
                match role {
                    Role::Sign(name) => {
                        let net = self.nets.at(i, p.place(pins[0].at));
                        self.nets.name(net, None, &name);
                    }
                    Role::Port(name, _) if l.uses == 1 => {
                        let net = self.nets.at(i, p.place(pins[0].at));
                        self.nets.name(net, Some(self.leaves.len() + i), &name);
                    }
                    Role::Block(below) if self.leaves[below].uses == 1 => {
                        for pin in pins {
                            let net = self.nets.at(i, p.place(pin.at));
                            self.nets.name(net, Some(self.leaves.len() + below), &pin.label);
                        }
                    }
                    Role::Real(real, _, slot) => {
                        for (pin, number) in pins.iter().zip(kind.drawing.numbers(slot)) {
                            let net = self.nets.at(i, p.place(pin.at));
                            if let Some(name) = self.reals[real].nets.get(&number) {
                                let name = name.clone();
                                self.nets.name(net, None, &name);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

fn convert(name: &str, data: &[u8], path: Option<&Path>) -> (Import, HashMap<String, String>) {
    let mut report = Report::default();
    let places = Places::new(path.map(|p| p.parent().filter(|f| !f.as_os_str().is_empty()).unwrap_or(Path::new("."))));
    let own = path.and_then(Path::file_name).map_or_else(|| format!("{name}.sch"), |n| n.to_string_lossy().into_owned());
    let mut leaves = pages(name, &own, data, &places, &mut report);
    for o in leaves.iter_mut().flat_map(|l| &mut l.sheet.objects) {
        if let Thing::Picture(.., file, data) = &mut o.thing
            && data.is_empty()
        {
            *data = places.page(file).unwrap_or_default();
        }
    }
    let sheets: Vec<&Sheet> = leaves.iter().map(|l| &l.sheet).collect();
    let shelf = Shelf::new(&sheets, &places, &mut report);
    let mut design = Design::new(&leaves, &shelf, &places);
    let mut symbols = Symbols::default();
    let mut made: Vec<(usize, Made)> = Vec::new();
    for r in &design.reals {
        let kinds: Vec<&Kind> = r.kinds.iter().map(|k| &shelf.kinds[*k]).collect();
        let drawn: HashSet<String> = kinds.iter().flat_map(|k| if k.drawing.slots.is_empty() { k.drawing.numbers(1) } else { k.drawing.slots.keys().flat_map(|s| k.drawing.numbers(*s)).collect() }).collect();
        let hidden: Vec<(String, String)> = r.nets.iter().filter(|(p, _)| !drawn.contains(*p)).map(|(p, n)| (p.clone(), n.clone())).collect();
        let one = shelf::symbol(&kinds, &hidden);
        made.push((symbols.add(one.symbol.clone()), one));
    }
    let mut signs: HashMap<(usize, String), usize> = HashMap::new();
    for (i, roles) in design.roles.iter().enumerate() {
        for (k, role) in roles {
            let Role::Sign(net) = role else { continue };
            let (_, p, kind) = design.part(i, *k);
            signs.entry((shelf.of(p), net.clone())).or_insert_with(|| symbols.add(shelf::sign(kind, net)));
        }
    }
    let named = design.nets.named();
    let mut names: Vec<String> = Vec::new();
    let mut by_net: HashMap<usize, usize> = HashMap::new();
    let mut known: Vec<KnownPin> = Vec::new();
    let mut out: Vec<Page> = Vec::new();
    for i in 0..leaves.len() {
        let mut drawer = Drawer::new(&mut design, i, &symbols, &made, &signs, &mut report);
        drawer.draw(&named);
        for (net, mut pin) in std::mem::take(&mut drawer.pins) {
            pin.net = net.map(|n| {
                *by_net.entry(n).or_insert_with(|| {
                    names.push(named.get(&n).cloned().unwrap_or_else(|| format!("net of {}.{}", pin.part, pin.number)));
                    names.len() - 1
                })
            });
            known.push(pin);
        }
        out.push(drawer.finish());
    }
    untold(&leaves, &design, &places, &mut report);
    let mut done = Import { name: name.to_owned(), source: PROGRAM.to_owned(), ..Import::default() };
    let tops: Vec<usize> = (0..leaves.len()).filter(|i| leaves[*i].is_top).collect();
    let mut schematic = Schematic { tops, pages: out, symbols: symbols.all, ..Schematic::default() };
    schematic.frame = Some(frame(FrameLook { border: false, title: false, margin: 0 }));
    schematic.number_power();
    let renamed = rename(&mut schematic, places.said.own_references.unwrap_or(true), &mut report);
    labels::spread(&mut schematic.pages, &schematic.symbols);
    schematic.settle_grid();
    for kind in ["power_pin_not_driven", "pin_not_driven", "single_global_label", "isolated_pin_label", "footprint_link_issues"] {
        done.schematic_severities.push((kind.to_owned(), Severity::Ignore));
    }
    report.add(Level::Info, say!("{PROGRAM} does not tell pins that give power from those that take it, so the check for power inputs without a supply is off"));
    let once: HashSet<usize> = (0..leaves.len()).filter(|i| leaves[*i].uses == 1).collect();
    known.retain(|p| once.contains(&p.page));
    done.schematic = Some(schematic);
    done.report = report;
    compare_nets(&mut done, &names, &known);
    (done, renamed)
}

fn untold(leaves: &[Leaf], design: &Design, places: &Places, report: &mut Report) {
    for l in leaves {
        if l.sheet.damaged > 0 {
            report.item(Level::Lost, DAMAGED, say!("{} on {}", l.sheet.damaged, l.title));
        }
        for (kind, count) in &l.sheet.unknown {
            report.item(Level::Lost, word!("Things of a kind that is not known here"), say!("{kind} ({count}) on {}", l.title));
        }
        let hatched = l.sheet.objects.iter().filter(|o| matches!(o.thing, Thing::Box(.., k) | Thing::Circle(.., k) | Thing::Path(_, k) if k.fill > 1)).count();
        if hatched > 0 {
            report.item(Level::Changed, word!("Shapes with a pattern of lines inside have only their outline now"), say!("{hatched} on {}", l.title));
        }
    }
    if leaves.iter().any(|l| !l.is_top) && places.said.own_names.is_none() {
        report.add(Level::Info, word!("Names of nets on pages below are those of their page only, as the files of the design say nothing else. Ground and supplies are the same on all pages"));
    }
    for (old, new) in &design.twins {
        report.item(Level::Changed, word!("Several parts had the same name, which gEDA takes for one part. All but the first have a name of their own now"), format!("{old}: {new}"));
    }
}

/// Gives parts on pages that are there several times, or that keep their names for themselves,
/// names that no other part has.
fn rename(schematic: &mut Schematic, own_references: bool, report: &mut Report) -> HashMap<String, String> {
    let uses = schematic.uses();
    // The boxes on the way to each use.
    let mut ways: Vec<String> = Vec::new();
    for u in &uses {
        let way = u.parent.map_or_else(String::new, |(above, i)| format!("{}{}/", ways[above], schematic.pages[uses[above].page].sheets[i].name.value));
        ways.push(way);
    }
    let mut out = HashMap::new();
    let mut taken: HashMap<String, String> = HashMap::new();
    let mut count: HashMap<usize, usize> = HashMap::new();
    uses.iter().for_each(|u| *count.entry(u.page).or_default() += 1);
    let tops: HashSet<usize> = schematic.tops.iter().copied().collect();
    for (u, way) in uses.iter().zip(&ways) {
        // All first pages are one. If names are not those of a page alone, so are all pages.
        let place = if tops.contains(&u.page) || !own_references && count[&u.page] == 1 { String::new() } else { u.path.clone() };
        let mut here: HashMap<String, String> = HashMap::new();
        for k in 0..schematic.pages[u.page].parts.len() {
            let part = &mut schematic.pages[u.page].parts[k];
            let own = part.field("Reference").to_owned();
            if own.starts_with('#') || own.contains('?') {
                if count[&u.page] > 1 {
                    part.references.push((u.path.clone(), own));
                }
                continue;
            }
            let name = here.entry(own.clone()).or_insert_with(|| {
                let start = own.trim_end_matches(|c: char| c.is_ascii_digit());
                let free = |n: &String| taken.get(&n.to_lowercase()).is_none_or(|p| *p == place);
                let name = std::iter::once(own.clone()).chain((1..).map(|n| format!("{start}{n}"))).find(free).expect("there are enough numbers");
                taken.insert(name.to_lowercase(), place.clone());
                name
            });
            if *name != own {
                let text = word!("Parts on pages below that have another name now, because a name can be there only once here");
                report.item(Level::Changed, text, format!("{own}: {name}"));
            }
            let name = name.clone();
            if own_references && !way.is_empty() {
                out.insert(format!("{way}{own}"), name.clone());
            }
            if count[&u.page] > 1 {
                part.references.push((u.path.clone(), name));
            } else {
                part.set("Reference", name);
            }
        }
    }
    out
}

struct Drawer<'a, 'b> {
    d: &'b mut Design<'a>,
    index: usize,
    base: Pt,
    to: Builder<'b>,
    made: &'b [(usize, Made)],
    signs: &'b HashMap<(usize, String), usize>,
    wires: Vec<Wire>,
    /// Pins of parts with their nets, for the comparison at the end.
    pins: Vec<(Option<usize>, KnownPin)>,
    has_frame: bool,
}

/// `D[0:7]` as its name and its two ends.
fn bus(name: &str) -> Option<(&str, u32, u32)> {
    let open = name.find(['[', '<', '('])?;
    let inside = name[open + 1..].strip_suffix([']', '>', ')'])?;
    let (a, b) = inside.split_once([':', '.', '-'])?;
    Some((&name[..open], a.trim().parse().ok()?, b.trim_start_matches('.').trim().parse().ok()?))
}

/// The name of a net as it is written here.
fn net_name(name: &str) -> String {
    letters::net(&draw::bars(name)).replace(' ', "_")
}

impl<'a, 'b> Drawer<'a, 'b> {
    fn new(d: &'b mut Design<'a>, index: usize, symbols: &'b Symbols, made: &'b [(usize, Made)], signs: &'b HashMap<(usize, String), usize>, report: &'b mut Report) -> Drawer<'a, 'b> {
        let leaves = d.leaves;
        let low = file::bounds(&leaves[index].sheet.objects).map_or(Pt::default(), |b| b.0);
        let base = pt(low.x.div_euclid(100) * 100, low.y.div_euclid(100) * 100);
        Drawer { d, index, base, to: Builder::new(&leaves[index].title, &symbols.all, report), made, signs, wires: Vec::new(), pins: Vec::new(), has_frame: false }
    }

    fn at(&self, p: Pt) -> Pt {
        unit(p - self.base)
    }

    /// The way from a place that has no wire or part.
    fn away(&self, at: Pt, part: Option<Way>) -> Way {
        let mut ways: Vec<Way> = part.into_iter().collect();
        for o in &self.d.leaves[self.index].sheet.objects {
            let Thing::Net(a, b) = o.thing else { continue };
            if a == at {
                ways.push(Way::of(b - at));
            } else if b == at {
                ways.push(Way::of(a - at));
            } else if nets::is_on(at, (a, b)) {
                ways.extend([Way::of(a - at), Way::of(b - at)]);
            }
        }
        let first = ways.first().map_or(Way::Right, |w| w.back());
        std::iter::once(first).chain([Way::Down, Way::Right, Way::Left, Way::Up]).find(|w| !ways.contains(w)).unwrap_or(first)
    }

    /// The lines and texts of a symbol that is nothing but a drawing.
    fn plain(&mut self, o: &Object, p: &Part, kind: &Kind) {
        let base = self.base;
        let place = |q: Pt| unit(p.place(q) - base);
        let turn = p.turn();
        for thing in &kind.drawing.objects {
            match &thing.thing {
                Thing::Text(n) => {
                    // What the part says itself is shown from there.
                    let is_said = n.pair().is_some_and(|(name, _)| o.note(name).is_some());
                    if n.visible && !is_said && !n.shown().trim().is_empty() {
                        self.to.page.texts.push(draw::text(n, &place, turn));
                    }
                }
                Thing::Picture(..) => self.picture(thing, &place),
                _ => self.to.page.figures.extend(draw::figures(thing, &place, turn)),
            }
        }
        for n in o.notes.iter().filter(|n| n.visible && !n.shown().trim().is_empty()) {
            self.to.page.texts.push(draw::text(n, &|q| unit(q - base), Turn::NONE));
        }
    }

    fn picture(&mut self, o: &Object, place: &dyn Fn(Pt) -> Pt) {
        let Thing::Picture(at, size, angle, name, data) = &o.thing else { return };
        if data.is_empty() {
            self.to.report.item(Level::Lost, word!("Pictures that are not beside the file"), name);
            return;
        }
        let corner = place(*at + pt(0, -size.y));
        self.to.image(corner, (long(size.x), long(size.y)), data, *angle != 0);
    }

    /// What is written beside a part and in its list.
    fn fields(&self, real: &Real, o: &Object, p: &Part, kind: &Kind) -> Vec<Field> {
        let d = &kind.drawing;
        let name = real.name.as_str();
        let of = |name: &str| {
            // Other drawings of the same part may say what this one doesn't.
            let shared = match name {
                "value" => real.value.as_str(),
                "footprint" => real.footprint.as_str(),
                _ => "",
            };
            o.value(name).or(Some(shared).filter(|s| !s.is_empty())).unwrap_or_else(|| d.value(name)).trim()
        };
        let name = match name {
            "" => format!("{}?", d.value("refdes").trim_end_matches(['?', ' ']).split(|c: char| c.is_ascii_digit()).next().filter(|s| !s.is_empty()).unwrap_or("U")),
            name => name.to_owned(),
        };
        let device = Some(of("device")).filter(|d| *d != "none").unwrap_or_default();
        let value = [of("value"), device, &kind.name].into_iter().find(|v| !v.is_empty()).unwrap_or_default();
        let mut out = vec![
            field("Reference", &letters::plain(&draw::bars(&name)), false),
            field("Value", &draw::words(value), true),
            field("Footprint", &shelf::footprint(of("footprint")), true),
            field("Datasheet", &letters::plain(shelf::sheet_of(of("documentation"))), true),
            field("Description", &draw::words(of("description")), true),
        ];
        let base = self.base;
        let own = |q: Pt| unit(q - base);
        let symbol = |q: Pt| unit(p.place(q) - base);
        let middle = own(p.at);
        out.iter_mut().for_each(|f| f.at = middle);
        // First those of the symbol, then those of the part, which go before them.
        let inside = d.notes.iter().map(|n| (n, false));
        for (n, is_own) in inside.chain(o.notes.iter().map(|n| (n, true))) {
            let Some((name, value)) = n.pair() else { continue };
            let target = match name {
                "refdes" | "uref" => "Reference",
                "value" => "Value",
                "footprint" => "Footprint",
                "documentation" => "Datasheet",
                "description" => "Description",
                "device" if of("value").is_empty() => "Value",
                _ if shelf::is_noise(name) => continue,
                _ => name,
            };
            if !is_own && o.note(name).is_some() {
                continue;
            }
            let i = out.iter().position(|f| f.name.eq_ignore_ascii_case(target)).unwrap_or_else(|| {
                out.push(field(&letters::plain(target), &draw::words(value), true));
                out.len() - 1
            });
            match is_own {
                true => put(&mut out[i], n, &own, Turn::NONE),
                // gEDA takes what a symbol says over to the part, or doesn't show it.
                false => {
                    put(&mut out[i], n, &symbol, p.turn());
                    out[i].hidden = true;
                }
            }
            if i < 5 {
                out[i].show_name = false;
            }
        }
        // The symbols of KiCad show the name of each part.
        if out[0].at == middle {
            out[0].hidden = true;
        }
        out
    }

    fn draw(&mut self, named: &HashMap<usize, String>) {
        let page = self.index;
        let sheet = &self.d.leaves[page].sheet;
        let base = self.base;
        let own = |q: Pt| unit(q - base);
        let is_drawn = self.d.touches_bus(page);
        if is_drawn {
            self.to.report.item(Level::Changed, word!("Buses that wires run into without an entry. They connect nothing in gEDA, so they are thick lines now"), &self.d.leaves[page].title);
        }
        for o in &sheet.objects {
            match &o.thing {
                Thing::Bus(a, b) if is_drawn => {
                    let line = Object { thing: Thing::Line(*a, *b, Look { width: 30, ..Look::default() }), notes: Vec::new() };
                    self.to.page.figures.extend(draw::figures(&line, &own, Turn::NONE));
                }
                Thing::Net(a, b) | Thing::Bus(a, b) => {
                    let bus = matches!(o.thing, Thing::Bus(..));
                    let (from, to) = (self.to.snap(own(*a)), self.to.snap(own(*b)));
                    if from != to {
                        self.wires.push(Wire { from, to, bus, pen: Pen::default() });
                    }
                }
                Thing::Text(n) if n.visible && !n.shown().trim().is_empty() => self.to.page.texts.push(draw::text(n, &own, Turn::NONE)),
                Thing::Text(n) => {
                    // Of the whole page, such as a title. They are in no place that shows.
                    if let Some((name, value)) = n.pair() {
                        self.about(name, value);
                    }
                }
                Thing::Picture(..) => self.picture(o, &own),
                Thing::Part(_) | Thing::Pin(..) => {}
                _ => self.to.page.figures.extend(draw::figures(o, &own, Turn::NONE)),
            }
        }
        let mut open: Vec<Pt> = Vec::new();
        for (k, role) in self.d.roles[page].clone() {
            let (o, p, kind) = self.d.part(page, k);
            let middle = file::bounds(&kind.drawing.objects).map_or(Pt::default(), |(a, b)| pt((a.x + b.x) / 2, (a.y + b.y) / 2));
            match role {
                Role::Drawing => {
                    self.has_frame |= usual::is_title(&kind.name);
                    self.plain(o, p, kind);
                }
                // Beside buses that are only drawn, an entry would connect wires.
                Role::Ripper if is_drawn => self.plain(o, p, kind),
                Role::Ripper => {
                    let (from, ends) = (kind.drawing.pins.first().map(|p| p.at), file::bounds(&kind.drawing.objects));
                    let (Some(from), Some((a, b))) = (from, ends) else { continue };
                    // The corner farthest from the pin is on the bus.
                    let far = [a, b, pt(a.x, b.y), pt(b.x, a.y)].into_iter().max_by_key(|q| i64::from((q.x - from.x).abs()) + i64::from((q.y - from.y).abs())).unwrap_or(from);
                    let (from, to) = (own(p.place(from)), own(p.place(far)));
                    self.to.page.entries.push(Wire { from, to, bus: false, pen: Pen::default() });
                }
                Role::Open => open.extend(kind.drawing.pins.iter().map(|q| p.place(q.at))),
                Role::Port(name, direction) => {
                    let pin = &kind.drawing.pins[0];
                    let at = p.place(pin.at);
                    let way = shelf::way(pin, middle).turned(p.turn());
                    self.port(LabelKind::Hierarchical, &name, at, way, direction);
                }
                Role::Sign(net) => {
                    let symbol = self.signs[&(self.d.shelf.of(p), net.clone())];
                    let mut fields = self.to.symbols[symbol].fields.clone();
                    let turn = p.turn();
                    for f in &mut fields {
                        f.at = own(p.at) + turn.apply(f.at);
                    }
                    fields[1].vertical = turn.x.0 == 0;
                    if let Some(n) = o.note("net").filter(|n| n.visible) {
                        put(&mut fields[1], n, &own, Turn::NONE);
                        fields[1].show_name = false;
                    }
                    self.to.add(&net, Placed { symbol, unit: 1, style: 1, at: own(p.at), turn }, fields);
                }
                Role::Block(below) => self.block(o, p, kind, below),
                Role::Real(real, which, slot) => self.real((real, which, slot), o, p, kind, middle),
            }
        }
        self.supplies();
        let wires = std::mem::take(&mut self.wires);
        self.to.join(wires, &[]);
        self.label(named);
        let open: Vec<Pt> = open.into_iter().map(own).collect();
        self.to.leave_open(&open);
    }

    /// What a page says about itself.
    fn about(&mut self, name: &str, value: &str) {
        let title = &mut self.to.page.title;
        let value = draw::words(value);
        match name.to_ascii_lowercase().as_str() {
            "title" | "name" => title.title = value,
            "revision" | "rev" => title.revision = value,
            "date" => title.date = value,
            "company" => title.company = value,
            _ if title.comments.len() < 9 => title.comments.push(format!("{name}: {value}")),
            _ => {}
        }
    }

    fn port(&mut self, kind: LabelKind, name: &str, at: Pt, way: Way, direction: Direction) {
        let style = TextStyle::default();
        let at = self.at(at);
        self.to.port(&Port { kind, name: net_name(name), at, way, direction, style });
    }

    fn real(&mut self, (real, which, slot): (usize, usize, u32), o: &Object, p: &Part, kind: &Kind, middle: Pt) {
        let (symbol, made) = &self.made[real];
        let unit = made.units[which].get(&slot).copied().unwrap_or(1);
        let name = self.d.reals[real].name.clone();
        let fields = self.fields(&self.d.reals[real], o, p, kind);
        let id = if name.is_empty() { "part" } else { &name };
        let placed = Placed { symbol: *symbol, unit, style: 1, at: self.at(p.at), turn: p.turn() };
        let part = self.to.add(id, placed, fields);
        // Sources, directives and the like have no place on a board.
        part.not_on_board = kind.drawing.pins.is_empty() && !kind.name.contains("hole") && o.value("footprint").is_none() && kind.drawing.value("footprint").is_empty();
        part.not_in_bom = part.not_on_board;
        let key = part.key.clone();
        for (pin, number) in kind.drawing.pins.iter().zip(kind.drawing.numbers(slot)) {
            let at = p.place(pin.at);
            let net = self.d.nets.at(self.index, at);
            if let Some(net) = self.d.reals[real].nets.get(&number).cloned() {
                let way = self.away(at, Some(shelf::way(pin, middle).turned(p.turn())));
                self.port(LabelKind::Global, &net, at, way, Direction::Passive);
            }
            self.pins.push((Some(net), KnownPin { net: None, page: self.index, key: key.clone(), number: letters::plain(&number), part: name.clone() }));
        }
    }

    /// Supply pins that are in no drawing, below all others.
    fn supplies(&mut self) {
        let all: Vec<(usize, u32)> = self.made.iter().enumerate().filter(|(i, _)| self.d.reals[*i].page == self.index).filter_map(|(i, m)| Some((i, m.1.supply?))).collect();
        if all.is_empty() {
            return;
        }
        let mut space = self.to.page.bounds(self.to.symbols);
        self.wires.iter().for_each(|w| space = space.union(Rect::of([w.from, w.to])));
        const GRID: Nm = 100 * MIL;
        let left = space.min.x.div_euclid(GRID) * GRID + 10 * GRID;
        let (mut x, mut y, mut row) = (left, (space.max.y.div_euclid(GRID) + 6) * GRID, 0);
        let mut told = Vec::new();
        for (i, unit) in all {
            let symbol = self.made[i].0;
            let pins: Vec<(Pt, String, String)> = self.to.symbols[symbol].items.iter().filter(|t| t.unit == unit || self.to.symbols[symbol].units == 1).filter_map(|t| match &t.thing {
                SymbolThing::Pin(p) if p.kind == PinKind::PowerIn => Some((p.at, p.name.clone(), p.number.clone())),
                _ => None,
            }).collect();
            if x > left && x + 12 * GRID > space.max.x {
                (x, y, row) = (left, y + row + 4 * GRID, 0);
            }
            let at = pt(x, y);
            let name = self.d.reals[i].name.clone();
            let mut fields = vec![field("Reference", &letters::plain(&name), false), field("Value", "", true), field("Footprint", "", true), field("Datasheet", "", true), field("Description", "", true)];
            // All units of a part say the same.
            if let Some(other) = self.to.page.parts.iter().find(|p| p.symbol == symbol && p.field("Reference") == fields[0].value) {
                for f in &mut fields[1..] {
                    f.value = other.field(&f.name).to_owned();
                }
                let more: Vec<Field> = other.fields[5..].iter().map(|f| Field { hidden: true, ..f.clone() }).collect();
                fields.extend(more);
            }
            for f in &mut fields {
                f.at = at + pt(PITCH, -GRID);
                f.vertical = false;
                (f.style.h_align, f.style.v_align) = (HAlign::Left, VAlign::Bottom);
                f.style.size = pt(draw::size(8), draw::size(8));
            }
            let placed = Placed { symbol, unit, style: 1, at, turn: Turn::NONE };
            let key = self.to.add(if name.is_empty() { "part" } else { &name }, placed, fields).key.clone();
            for (k, (by, net, number)) in pins.iter().enumerate() {
                let style = TextStyle { size: pt(draw::size(8), draw::size(8)), ..TextStyle::default() };
                self.to.port(&Port { kind: LabelKind::Global, name: net_name(net), at: at + *by, way: Way::Left, direction: Direction::Passive, style });
                row = row.max((k as Nm + 1) * shelf::PITCH);
                let _ = (&key, number);
            }
            x += 14 * GRID;
            told.push(name);
        }
        let text = say!("Supply pins that {PROGRAM} connects without showing them are now below the drawing, each with the name of its net");
        for name in told {
            self.to.report.item(Level::Changed, text.clone(), name);
        }
    }

    /// The names of nets, where the page shows them or where there is room.
    fn label(&mut self, _named: &HashMap<usize, String>) {
        let page = self.index;
        let is_open = self.d.scope(page).is_none() && !self.d.leaves[page].is_top;
        let is_drawn = self.d.touches_bus(page);
        let mut shown: Vec<Label> = Vec::new();
        let mut unseen: Vec<(String, Vec<Wire>)> = Vec::new();
        for o in &self.d.leaves[page].sheet.objects {
            let (a, b, is_bus) = match o.thing {
                Thing::Net(a, b) => (a, b, false),
                Thing::Bus(a, b) => (a, b, true),
                _ => continue,
            };
            for n in &o.notes {
                let Some((name, value)) = n.pair() else { continue };
                if name != "netname" && name != "label" {
                    if n.visible {
                        let text = draw::text(n, &|q| self.at(q), Turn::NONE);
                        self.to.page.texts.push(text);
                    } else {
                        self.to.report.item(Level::Lost, word!("Things that are said about wires and do not show"), say!("{} on {}", n.text, self.to.title));
                    }
                    continue;
                }
                let name = match (is_bus, bus(value).filter(|_| !is_drawn)) {
                    (true, Some((name, a, b))) => format!("{}[{a}..{b}]", net_name(name)),
                    (true, None) => {
                        // Names of buses connect nothing, and ours need their members.
                        self.to.page.texts.push(draw::text(n, &|q| self.at(q), Turn::NONE));
                        continue;
                    }
                    _ => net_name(value),
                };
                let (from, to) = (self.at(a), self.at(b));
                let kind = if is_open { LabelKind::Global } else { LabelKind::Local };
                let is_level = (b.x - a.x).abs() >= (b.y - a.y).abs();
                if !n.visible {
                    unseen.push((name, vec![Wire { from, to, bus: is_bus, pen: Pen::default() }]));
                    continue;
                }
                // The place on the wire that is nearest to where its name stands.
                let (_, mut style) = draw::style(n, Turn::NONE);
                let near = |v: i32, p: i32, q: i32| v.clamp(p.min(q), p.max(q));
                let (x, y) = (n.at.x, n.at.y);
                let at = if is_level { pt(near(x, a.x, b.x), if a.y == b.y { a.y } else { a.y }) } else { pt(a.x, near(y, a.y, b.y)) };
                let at = if a.x == b.x || a.y == b.y { self.at(at) } else { from };
                let back = style.h_align == HAlign::Right;
                (style.h_align, style.v_align) = (HAlign::Left, VAlign::Bottom);

                let way = match (is_level, back) {
                    (true, false) => Way::Right,
                    (true, true) => Way::Left,
                    (false, false) => Way::Up,
                    (false, true) => Way::Down,
                };
                shown.push(Label { kind, name, at, way, direction: Direction::Passive, style });
            }
        }
        self.to.name(shown);
        // Joining cut the wires, so their parts are those that lie on the old ones.
        for (_, own) in &mut unseen {
            let old = own[0];
            let is_in = |w: &&Wire| nets::is_on(w.from, (old.from, old.to)) && nets::is_on(w.to, (old.from, old.to));
            *own = self.to.page.wires.iter().filter(is_in).copied().collect();
        }
        self.to.name_unseen(unseen);
    }

    /// A box for a page below.
    fn block(&mut self, o: &Object, p: &Part, kind: &Kind, below: usize) {
        let d = &kind.drawing;
        let size = |(a, b): &(Pt, Pt)| i64::from((b.x - a.x).abs()) * i64::from((b.y - a.y).abs());
        let boxes = d.objects.iter().filter_map(|o| if let Thing::Box(a, b, _) = o.thing { Some((a, b)) } else { None });
        let lines = || d.objects.iter().filter(|o| !matches!(o.thing, Thing::Pin(..)));
        let (a, b) = boxes.max_by_key(size).or_else(|| file::bounds(lines())).unwrap_or((pt(-500, -500), pt(500, 500)));
        let (a, b) = (p.place(a), p.place(b));
        let step = |v: i32, up: bool| (if up { v + 99 } else { v }).div_euclid(100) * 100;
        let (low, high) = (pt(step(a.x.min(b.x), false), step(a.y.min(b.y), false)), pt(step(a.x.max(b.x), true), step(a.y.max(b.y), true)));
        let leaf = &self.d.leaves[below];
        let key = format!("{} {}", reference(o), self.to.page.sheets.len());
        let mut out = schematic::Sheet { key, page: below, at: self.at(low), size: unit(high - low), ..schematic::Sheet::default() };
        let name = Some(reference(o)).filter(|n| !n.is_empty()).unwrap_or(&kind.name);
        out.name = field("Sheetname", &letters::plain(name), false);
        out.file = field("Sheetfile", &letters::plain(&leaf.title), false);
        out.name.at = self.at(low) + pt(0, -200_000);
        out.file.at = self.at(pt(low.x, high.y)) + pt(0, 200_000);
        out.file.style.v_align = VAlign::Top;
        let ports: HashMap<String, Direction> = self.d.roles[below].values().filter_map(|r| if let Role::Port(name, direction) = r { Some((name.clone(), *direction)) } else { None }).collect();
        let mut seen: HashSet<&str> = HashSet::new();
        for pin in &d.pins {
            let at = p.place(pin.at);
            let Some(direction) = ports.get(&pin.label) else {
                let text = word!("Pins of a box that nothing on the page behind it has");
                self.to.report.item(Level::Changed, text, say!("{} of {name}", pin.label));
                continue;
            };
            let edges = [(Way::Left, (at.x - low.x).abs()), (Way::Right, (at.x - high.x).abs()), (Way::Up, (at.y - low.y).abs()), (Way::Down, (at.y - high.y).abs())];
            let fits = |w: Way| if w.is_vertical() { at.x >= low.x && at.x <= high.x } else { at.y >= low.y && at.y <= high.y };
            let side = edges.iter().filter(|(w, _)| fits(*w)).min_by_key(|e| e.1).map_or(Way::Left, |e| e.0);
            let edge = match side {
                Way::Left => pt(low.x, at.y),
                Way::Right => pt(high.x, at.y),
                Way::Up => pt(at.x, low.y),
                Way::Down => pt(at.x, high.y),
            };
            if edge != at {
                let (from, to) = (self.at(edge), self.at(at));
                self.wires.push(Wire { from, to, bus: false, pen: Pen::default() });
            }
            let place = self.at(edge);
            self.to.pin(place);
            seen.insert(&pin.label);
            out.pins.push(schematic::SheetPin { name: net_name(&pin.label), at: place, side, direction: *direction, style: TextStyle::default() });
        }
        for name in ports.keys().filter(|n| !seen.contains(n.as_str())).collect::<BTreeSet<_>>() {
            self.to.report.item(Level::Info, word!("Ports of a page that its box has no pin for"), format!("{name} on {}", leaf.title));
        }
        self.to.page.sheets.push(out);
    }

    fn finish(self) -> Page {
        let (symbols, index, has_frame) = (self.to.symbols, self.index, self.has_frame);
        let title = self.d.leaves[index].title.clone();
        let mut page = self.to.finish(None);
        if has_frame {
            page.fit(page.bounds(symbols), true);
        }
        labels::move_to_ends(&mut page, symbols);
        page.name = title;
        page.number = (index + 1).to_string();
        page
    }
}
