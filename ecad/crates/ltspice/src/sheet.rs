//! Makes one of our schematics out of a page of LTspice and those below it.

use ecad_say::word;
use crate::PROGRAM;
use crate::asc::{self, Part, Sheet};
use crate::commands;
use crate::library::Libraries;
use crate::model::{About, Models, PARTS};
use crate::nets::{Nets, is_ground};
use crate::shelf::{self, Files, Known, Shelf, field, title};
use crate::text::{self, shown};
use ecad_geom::{HAlign, Pt, VAlign, pt};
use ecad_import::letters;
use ecad_import::schematic::{
    self, Direction, Field, LabelKind, Page, Pen, PinKind, PinShape, Power, Schematic, Symbol, SymbolItem, SymbolThing, TextStyle, Turn, Way, Wire,
};
use ecad_import::{Builder, FrameLook, Import, KnownPin, Level, PageNames, Placed, Port, Report, Severity, compare_nets, frame, labels};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// How deep pages may lie below each other.
const DEEPEST: usize = 20;

/// A page with what it is called.
struct Leaf {
    sheet: Sheet,
    /// Its path without the ending, in small letters. The first page has none.
    path: String,
    title: String,
    /// The names of the ports that the symbol for it has.
    ports: HashSet<String>,
    /// For each of its parts, the page that it stands for.
    below: Vec<Option<usize>>,
}

pub fn convert(name: &str, data: &[u8], files: &Files) -> Import {
    let mut report = Report::default();
    let leaves = pages(name, data, files);
    let sheets: Vec<&Sheet> = leaves.iter().map(|l| &l.sheet).collect();
    let mut shelf = Shelf::new(&sheets, files, &mut report);
    let ground = shelf.symbols.add(ground());
    let mut models = Models { files, libraries: Libraries::default(), made: BTreeMap::new(), file: format!("{}-models.lib", ecad_import::file_name(name)), params: HashSet::new(), report: &mut report };
    for t in sheets.iter().flat_map(|s| &s.texts).filter(|t| t.is_command) {
        models.libraries.learn(&t.note.text);
        models.params.extend(commands::params(&t.note.text));
    }
    // Commands first: they name the files with the models that parts use.
    let texts: Vec<Vec<(usize, String, bool)>> = sheets.iter().map(|s| {
        s.texts.iter().enumerate().map(|(i, t)| match t.is_command {
            true => {
                let said = commands::convert(&t.note.text, &mut models);
                (i, said.text, said.is_command)
            }
            false => (i, commands::harmless(&t.note.text), false),
        }).collect()
    }).collect();
    let mut names: Vec<String> = Vec::new();
    let mut known: Vec<KnownPin> = Vec::new();
    let mut common: HashMap<(Option<usize>, String), usize> = HashMap::new();
    let mut out: Vec<Page> = Vec::new();
    for (i, leaf) in leaves.iter().enumerate() {
        let mut nets = Nets::new(&leaf.sheet);
        let mut drawer = Drawer { leaf, index: i, shelf: &shelf, ground, fields: Vec::new(), connected: Vec::new(), looped: HashSet::new() };
        drawer.look(&mut nets);
        drawer.model(&mut models);
        let mut own = Own { names: &mut names, known: &mut known, by_net: HashMap::new(), common: &mut common };
        out.push(drawer.draw(&mut nets, &texts[i], &leaves, &mut own, models.report));
    }
    let Models { libraries, made, file, .. } = models;
    let mut done = Import { name: name.to_owned(), source: PROGRAM.to_owned(), ..Import::default() };
    done.files = libraries.files;
    if !made.is_empty() {
        let text = made.into_values().collect::<Vec<_>>().join("\n");
        done.files.push((file, text.into_bytes()));
    }
    untold(&sheets, &mut report);
    let symbols = std::mem::take(&mut shelf.symbols.all);
    let mut schematic = Schematic { tops: vec![0], pages: out, symbols, ..Schematic::default() };
    schematic.frame = Some(frame(FrameLook { border: false, title: false, margin: 0 }));
    schematic.number_power();
    rename(&mut schematic, &mut report);
    schematic.settle_grid();
    // An ideal circuit has no supplies in the sense of a board.
    for kind in ["power_pin_not_driven", "pin_not_driven", "single_global_label", "isolated_pin_label", "footprint_link_issues"] {
        done.schematic_severities.push((kind.to_owned(), Severity::Ignore));
    }
    report.add(Level::Info, word!("LTspice knows no footprints, so parts have none yet. Sources are not for the board"));
    let once: HashSet<usize> = {
        let mut count: HashMap<usize, usize> = HashMap::new();
        schematic.uses().iter().for_each(|u| *count.entry(u.page).or_default() += 1);
        count.into_iter().filter(|c| c.1 == 1).map(|c| c.0).collect()
    };
    known.retain(|p| once.contains(&p.page));
    done.schematic = Some(schematic);
    done.report = report;
    compare_nets(&mut done, &names, &known);
    done
}

/// The page and all that it stands on.
fn pages(name: &str, data: &[u8], files: &Files) -> Vec<Leaf> {
    let mut titles = PageNames::default();
    let sheet = asc::read(&text::read(data));
    let mut out = vec![Leaf { below: vec![None; sheet.parts.len()], sheet, path: String::new(), title: titles.take(name), ports: HashSet::new() }];
    let mut depth = vec![0];
    let mut i = 0;
    while i < out.len() {
        for k in 0..out[i].sheet.parts.len() {
            let part = out[i].sheet.parts[k].name.clone();
            let path = part.to_lowercase();
            if let Some(there) = out.iter().position(|l| l.path == path) {
                out[i].below[k] = Some(there);
                continue;
            }
            if depth[i] >= DEEPEST {
                continue;
            }
            // Only a symbol without a letter for SPICE stands for a page.
            let Some((drawing, shelf::Origin::Beside)) = files.symbol(&part) else { continue };
            let is_page = drawing.attribute("Prefix").trim().is_empty() && out[i].sheet.parts[k].attribute("Prefix").is_none();
            let paths = [format!("{part}.asc"), format!("{}.asc", title(&part))];
            let data = paths.iter().filter(|_| is_page).find_map(|p| (files.beside)(p));
            let Some(data) = data.filter(|d| asc::is_one(d)) else { continue };
            let sheet = asc::read(&text::read(&data));
            let ports = drawing.pins.iter().map(|p| p.name.to_lowercase()).collect();
            out[i].below[k] = Some(out.len());
            out.push(Leaf { below: vec![None; sheet.parts.len()], sheet, path, title: titles.take(title(&part)), ports });
            depth.push(depth[i] + 1);
        }
        i += 1;
    }
    out
}

/// Gives parts on pages below names that no other part has.
fn rename(schematic: &mut Schematic, report: &mut Report) {
    let uses = schematic.uses();
    let mut taken: HashSet<String> = HashSet::new();
    let mut count: HashMap<usize, usize> = HashMap::new();
    uses.iter().for_each(|u| *count.entry(u.page).or_default() += 1);
    for u in uses {
        for k in 0..schematic.pages[u.page].parts.len() {
            let part = &mut schematic.pages[u.page].parts[k];
            let own = part.field("Reference").to_owned();
            if own.starts_with('#') {
                if count[&u.page] > 1 {
                    part.references.push((u.path.clone(), own));
                }
                continue;
            }
            let start = own.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned();
            let mut name = own.clone();
            for n in 1.. {
                if taken.insert(name.to_lowercase()) {
                    break;
                }
                name = format!("{start}{n}");
            }
            if name != own {
                let text = word!("Parts on pages below that have another name now, because a name can be there only once here");
                report.item(Level::Changed, text, format!("{own}: {name}"));
            }
            if count[&u.page] > 1 {
                part.references.push((u.path.clone(), name));
            } else {
                part.set("Reference", name);
            }
        }
    }
}

fn untold(sheets: &[&Sheet], report: &mut Report) {
    for (kind, count) in sheets.iter().flat_map(|s| &s.unknown) {
        report.item(Level::Lost, word!("Things of a kind that is not known here"), format!("{kind} ({count})"));
    }
    for what in sheets.iter().flat_map(|s| &s.readings) {
        let what = if what.trim().is_empty() { "$" } else { what };
        report.item(Level::Lost, word!("Places that show a voltage or a current of the last run. The simulation here shows voltages on the page by itself"), what);
    }
}

/// The sign for ground.
fn ground() -> Symbol {
    let unit = |x, y| text::place(pt(x, y));
    let lines = schematic::Figure {
        shape: schematic::Shape::Lines(vec![unit(0, 0), unit(-16, 0), unit(0, 16), unit(16, 0), unit(0, 0)]),
        pen: Pen { width: 152_400, ..Pen::default() },
        paint: schematic::Paint::None,
    };
    let pin = schematic::Pin {
        name: "GND".to_owned(),
        number: "1".to_owned(),
        kind: PinKind::PowerIn,
        shape: PinShape::Line,
        at: Pt::default(),
        way: Way::Down,
        length: 0,
        hidden: false,
        name_size: 0,
        number_size: 0,
    };
    let mut value = field("Value", "GND", false);
    (value.at, value.style.h_align, value.style.v_align) = (unit(0, 18), HAlign::Center, VAlign::Top);
    let things = [SymbolThing::Figure(lines), SymbolThing::Pin(pin)];
    let mut out = Symbol {
        name: "GND".to_owned(),
        description: "Ground".to_owned(),
        power: Power::Global,
        fields: vec![field("Reference", "#PWR", true), value, field("Footprint", "", true), field("Datasheet", "", true), field("Description", "Ground", true)],
        units: 1,
        items: things.into_iter().map(|thing| SymbolItem { unit: 1, style: 1, thing }).collect(),
        ..Symbol::default()
    };
    out.hide_together();
    out
}

/// What the page connects, for the comparison at the end.
struct Own<'a> {
    names: &'a mut Vec<String>,
    known: &'a mut Vec<KnownPin>,
    by_net: HashMap<usize, usize>,
    /// Those that pages share: names that are the same on all, and what leads to the page.
    common: &'a mut HashMap<(Option<usize>, String), usize>,
}

impl Own<'_> {
    fn index(&mut self, net: usize, name: impl FnOnce() -> String) -> usize {
        *self.by_net.entry(net).or_insert_with(|| {
            self.names.push(name());
            self.names.len() - 1
        })
    }

    /// Finds the nets of this page that come from other pages.
    fn begin(&mut self, leaf: &Leaf, index: usize, nets: &mut Nets) {
        for f in &leaf.sheet.flags {
            let name = f.name.to_lowercase();
            let key = match () {
                () if is_ground(&f.name) => (None, "0".to_owned()),
                () if name.starts_with("$g_") => (None, name),
                () if leaf.ports.contains(&name) => (Some(index), name),
                () => continue,
            };
            let net = nets.at(f.at);
            let found = match (self.common.get(&key), self.by_net.get(&net)) {
                (Some(i), _) | (None, Some(i)) => *i,
                (None, None) => {
                    self.names.push(f.name.clone());
                    self.names.len() - 1
                }
            };
            self.by_net.entry(net).or_insert(found);
            self.common.entry(key).or_insert(found);
        }
    }
}

struct Drawer<'a> {
    leaf: &'a Leaf,
    index: usize,
    shelf: &'a Shelf,
    ground: usize,
    /// The fields of each part.
    fields: Vec<Vec<Field>>,
    /// The numbers of its pins that go anywhere.
    connected: Vec<BTreeSet<String>>,
    /// Coils that close a loop without any resistance.
    looped: HashSet<usize>,
}

impl Drawer<'_> {
    fn parts(&self) -> impl Iterator<Item = (usize, &Part, &Known)> {
        self.leaf.sheet.parts.iter().enumerate().map(|(i, p)| (i, p, self.shelf.of(&p.name)))
    }

    /// Notes which pins are connected.
    fn look(&mut self, nets: &mut Nets) {
        let mut looped = HashSet::new();
        let mut count: HashMap<usize, usize> = HashMap::new();
        let mut all = Vec::new();
        for (_, p, known) in self.parts() {
            let own: Vec<usize> = known.drawing.pins.iter().map(|pin| nets.at(p.place(pin.at))).collect();
            all.push(own);
        }
        let all: Vec<Vec<usize>> = all.into_iter().map(|own| own.into_iter().map(|n| nets.root_of(n)).collect()).collect();
        all.iter().flatten().for_each(|n| *count.entry(*n).or_default() += 1);
        let named = nets.named();
        let is_used = |n: &usize| count[n] > 1 || named.contains_key(n);
        let connected = all.iter().zip(self.parts()).map(|(own, (_, _, known))| {
            own.iter().zip(&known.numbers).filter(|(n, _)| is_used(n)).map(|(_, number)| number.clone()).collect()
        });
        self.connected = connected.collect();
        // LTspice gives each coil a milliohm, and those in a loop of nothing but coils and voltages need it.
        let mut whole: HashMap<usize, usize> = HashMap::new();
        fn root(whole: &HashMap<usize, usize>, mut n: usize) -> usize {
            while let Some(next) = whole.get(&n) {
                n = *next;
            }
            n
        }
        let ground = named.iter().filter(|(_, n)| is_ground(n)).map(|(n, _)| *n).collect::<Vec<_>>();
        ground.windows(2).for_each(|w| _ = whole.insert(w[1], w[0]));
        for letter in ['V', 'L'] {
            for (i, p, known) in self.parts() {
                let prefix = p.attribute("Prefix").unwrap_or(known.drawing.attribute("Prefix"));
                let ends = (all[i].first().copied(), all[i].last().copied());
                let (true, (Some(a), Some(b))) = (prefix.trim().to_uppercase().starts_with(letter), ends) else { continue };
                let (a, b) = (root(&whole, a), root(&whole, b));
                if a != b {
                    whole.insert(a, b);
                } else if letter == 'L' {
                    looped.insert(i);
                }
            }
        }
        self.looped = looped;
    }

    /// The fields of all parts, with what they are in the simulation.
    fn model(&mut self, models: &mut Models) {
        let mut out = Vec::new();
        for (i, p, known) in self.parts() {
            if self.leaf.below[i].is_some() {
                out.push(Vec::new());
                continue;
            }
            let of = |name: &str| p.attribute(name).unwrap_or(known.drawing.attribute(name)).trim();
            let name = of("InstName");
            let about = About { name, known, values: PARTS.map(|n| of(n).to_owned()), connected: self.connected[i].clone(), in_loop: self.looped.contains(&i) };
            let (value, more) = models.of(&about);
            let mut fields = self.words(p, known, value);
            fields.extend(more);
            out.push(fields);
        }
        self.fields = out;
    }

    /// What is written beside a part.
    fn words(&self, p: &Part, known: &Known, value: Option<String>) -> Vec<Field> {
        let of = |name: &str| p.attribute(name).unwrap_or(known.drawing.attribute(name)).trim();
        let name = match of("InstName") {
            "" => format!("{}?", shelf::letter(&known.drawing)),
            name => name.to_owned(),
        };
        let own = match value {
            Some(v) => v,
            None if of("Value").is_empty() => known.title.clone(),
            None => of("Value").to_owned(),
        };
        let mut out = vec![
            field("Reference", &letters::plain(&name), false),
            field("Value", &shown(&own), of("Value").is_empty() && of("Prefix").is_empty()),
            field("Footprint", "", true),
            field("Datasheet", "", true),
            field("Description", &shown(&known.about), true),
        ];
        let window = |n: i32| p.windows.get(&n).or_else(|| known.drawing.windows.get(&n));
        for (i, n) in [(0, 0), (1, 3)] {
            shelf::place(&mut out[i], window(n), p.at, p.turn);
        }
        for (name, n) in [("SpiceModel", 38), ("SpiceLine", 39), ("SpiceLine2", 40), ("Value2", 123)] {
            let value = of(name);
            if value.is_empty() || value == "\"\"" {
                continue;
            }
            let mut f = field(name, &shown(value), false);
            shelf::place(&mut f, window(n), p.at, p.turn);
            out.push(f);
        }
        let done = ["InstName", "Value", "SpiceModel", "SpiceLine", "SpiceLine2", "Value2", "Description", "Prefix", "ModelFile"];
        for (name, value) in p.attributes.iter().filter(|(n, v)| !v.trim().is_empty() && !done.iter().any(|d| d.eq_ignore_ascii_case(n))) {
            let mut f = field(name, &shown(value), true);
            f.at = text::place(p.at);
            out.push(f);
        }
        out
    }

    fn draw(self, nets: &mut Nets, texts: &[(usize, String, bool)], leaves: &[Leaf], own: &mut Own, report: &mut Report) -> Page {
        let sheet = &self.leaf.sheet;
        let mut to = Builder::new(&self.leaf.title, &self.shelf.symbols.all, report);
        let named = nets.named();
        let buses: HashSet<usize> = sheet.flags.iter().filter(|f| is_bus(&f.name)).map(|f| nets.at(f.at)).collect();
        let mut wires: Vec<Wire> = Vec::new();
        for (i, (a, b)) in sheet.wires.iter().enumerate() {
            let bus = buses.contains(&nets.of_wire(i));
            wires.push(Wire { from: to.snap(text::place(*a)), to: to.snap(text::place(*b)), bus, pen: Pen::default() });
        }
        for l in &sheet.lines {
            to.page.figures.push(l.figure());
        }
        for (i, words, is_command) in texts {
            let n = &sheet.texts[*i].note;
            if words.trim().is_empty() || n.stand.hidden && !is_command {
                continue;
            }
            to.page.texts.push(text::text(&shown(words), n.at, n.stand, n.size, Turn::NONE));
        }
        let mut open: Vec<Pt> = Vec::new();
        own.begin(self.leaf, self.index, nets);
        for ((i, p, known), fields) in self.parts().zip(self.fields.iter()) {
            if let Some(page) = self.leaf.below[i] {
                for pin in &known.drawing.pins {
                    let net = nets.at(p.place(pin.at));
                    let index = own.index(net, || named.get(&net).cloned().unwrap_or_else(|| pin.name.clone()));
                    own.common.entry((Some(page), pin.name.to_lowercase())).or_insert(index);
                }
                block(&mut to.page, p, known, page, &leaves[page], &mut wires, &format!("{} {i}", p.attribute("InstName").unwrap_or("")));
                continue;
            }
            let name = p.attribute("InstName").unwrap_or("").to_owned();
            let placed = Placed { symbol: known.symbol, unit: 1, style: 1, at: text::place(p.at), turn: p.turn };
            let part = to.add(if name.is_empty() { "part" } else { &name }, placed, fields.clone());
            let prefix = p.attribute("Prefix").unwrap_or(known.drawing.attribute("Prefix"));
            part.not_on_board = !shelf::is_real(prefix);
            part.not_in_bom = part.not_on_board;
            let key = part.key.clone();
            for (pin, number) in known.drawing.pins.iter().zip(&known.numbers) {
                let at = p.place(pin.at);
                let is_used = self.connected[i].contains(number);
                let net = is_used.then(|| {
                    let net = nets.at(at);
                    own.index(net, || named.get(&net).cloned().unwrap_or_else(|| format!("net of {name}.{number}")))
                });
                if net.is_none() {
                    open.push(to.snap(text::place(at)));
                }
                own.known.push(KnownPin { net, page: self.index, key: key.clone(), number: number.clone(), part: name.clone() });
            }
        }
        self.flags(&mut to, nets);
        for (a, b) in &sheet.taps {
            to.page.entries.push(Wire { from: text::place(*a), to: text::place(*b), bus: false, pen: Pen::default() });
        }
        // Parts that are not on the board give their nets no names, and a net without a name is none.
        let mut nameless: BTreeMap<usize, (bool, Pt)> = BTreeMap::new();
        for (i, p, known) in self.parts() {
            let prefix = p.attribute("Prefix").unwrap_or(known.drawing.attribute("Prefix"));
            let is_real = shelf::is_real(prefix) && self.leaf.below[i].is_none();
            for (pin, _) in known.drawing.pins.iter().zip(&known.numbers).filter(|(_, n)| self.connected[i].contains(*n)) {
                let at = p.place(pin.at);
                nameless.entry(nets.at(at)).or_insert((false, at)).0 |= is_real;
            }
        }
        nameless.retain(|net, (is_real, _)| !*is_real && !named.contains_key(net));
        let taken: HashSet<String> = sheet.flags.iter().map(|f| f.name.to_lowercase()).collect();
        let mut free = (1..).map(|n| format!("N{n:03}")).filter(|n| !taken.contains(&n.to_lowercase()));
        let mut to_name: Vec<(String, Vec<Wire>)> = Vec::new();
        for (net, (_, at)) in nameless {
            let name = free.next().unwrap_or_default();
            let own: Vec<Wire> = (0..sheet.wires.len()).filter(|i| nets.of_wire(*i) == net).map(|i| wires[i].clone()).collect();
            if own.is_empty() {
                let style = TextStyle::default();
                to.port(&Port { kind: LabelKind::Local, name, at: text::place(at), way: self.away(at).unwrap_or(Way::Right), direction: Direction::Passive, style });
            } else {
                to_name.push((name, own));
            }
        }
        to.join(wires, &[]);
        // Joining cuts wires where others meet them.
        for (_, own) in &mut to_name {
            let old = std::mem::take(own);
            let is_in = |w: &Wire| old.iter().any(|o| crate::nets::is_on(w.from, (o.from, o.to)) && crate::nets::is_on(w.to, (o.from, o.to)));
            own.extend(to.page.wires.iter().filter(|w| is_in(w)).cloned());
        }
        labels::name_wires(&mut to.page, &self.shelf.symbols.all, &to_name);
        to.leave_open(&open);
        let mut page = to.finish(None);
        labels::move_to_ends(&mut page, &self.shelf.symbols.all);
        page.name.clone_from(&self.leaf.title);
        page.number = (self.index + 1).to_string();
        page
    }

    /// Names of nets and signs for ground.
    fn flags(&self, to: &mut Builder, nets: &mut Nets) {
        let sheet = &self.leaf.sheet;
        let _ = nets;
        let mut done: HashSet<(Pt, &str)> = HashSet::new();
        for f in sheet.flags.iter().filter(|f| !f.name.is_empty()) {
            if !done.insert((f.at, &f.name)) {
                continue;
            }
            let away = self.away(f.at);
            if is_ground(&f.name) {
                let turn = match away {
                    Some(Way::Left) => Turn::new(270, None),
                    Some(Way::Right) => Turn::new(90, None),
                    Some(Way::Up) => Turn::new(180, None),
                    _ => Turn::NONE,
                };
                let at = text::place(f.at);
                let mut fields = self.shelf.symbols.all[self.ground].fields.clone();
                fields.iter_mut().for_each(|f| f.at = at);
                let end = Way::Down.turned(turn).point(text::length(18));
                fields[1].at = at + end;
                // Most pages are full of them, and the sign says enough.
                fields[1].hidden = true;
                to.add("ground", Placed { symbol: self.ground, unit: 1, style: 1, at, turn }, fields);
                continue;
            }
            let name = net_name(&f.name);
            let is_port = self.leaf.ports.contains(&f.name.to_lowercase());
            let kind = match () {
                () if is_port => LabelKind::Hierarchical,
                // Commands name nets as they are, so those of the first page have no path before them.
                () if self.index == 0 || f.name.to_lowercase().starts_with("$g_") => LabelKind::Global,
                () => LabelKind::Local,
            };
            let direction = match f.port.to_ascii_lowercase().as_str() {
                "in" => Direction::Input,
                "out" => Direction::Output,
                "bidir" => Direction::Bidirectional,
                _ => Direction::Passive,
            };
            let style = TextStyle { size: pt(text::size(2), text::size(2)), ..TextStyle::default() };
            to.port(&Port { kind, name, at: text::place(f.at), way: away.unwrap_or(Way::Right), direction, style });
        }
    }

    /// The way from a place that has no wire or part.
    fn away(&self, at: Pt) -> Option<Way> {
        let sheet = &self.leaf.sheet;
        let mut ways: Vec<Way> = Vec::new();
        for (a, b) in &sheet.wires {
            if *a == at {
                ways.push(Way::of(*b - at));
            } else if *b == at {
                ways.push(Way::of(*a - at));
            } else if crate::nets::is_on(at, (*a, *b)) {
                ways.extend([Way::of(*a - at), Way::of(*b - at)]);
            }
        }
        if ways.is_empty() {
            for (_, p, known) in self.parts() {
                let Some((a, b)) = known.drawing.bounds() else { continue };
                if known.drawing.pins.iter().any(|pin| p.place(pin.at) == at) {
                    let middle = p.place(pt((a.x + b.x) / 2, (a.y + b.y) / 2));
                    ways.push(Way::of(middle - at));
                }
            }
        }
        let first = ways.first()?.back();
        std::iter::once(first).chain([Way::Down, Way::Right, Way::Left, Way::Up]).find(|w| !ways.contains(w))
    }
}

fn is_bus(name: &str) -> bool {
    bus(name).is_some()
}

/// `D[0:7]` as its name and its two ends.
fn bus(name: &str) -> Option<(&str, u32, u32)> {
    let open = name.find(['[', '<'])?;
    let inside = name[open + 1..].strip_suffix([']', '>'])?;
    let (a, b) = inside.split_once([':', '.'])?;
    Some((&name[..open], a.parse().ok()?, b.trim_start_matches('.').parse().ok()?))
}

/// The name of a net as it is written here.
fn net_name(name: &str) -> String {
    if let Some((name, a, b)) = bus(name) {
        return format!("{}[{a}..{b}]", letters::net(name));
    }
    // One of a bus, `D[3]`.
    let one = name.strip_suffix([']', '>']).and_then(|n| n.split_once(['[', '<'])).filter(|(n, i)| !n.is_empty() && !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit()));
    match one {
        Some((name, i)) => format!("{}{i}", letters::net(name)),
        None => letters::net(name).replace(' ', "_"),
    }
}

/// A box for a page below.
fn block(page: &mut Page, p: &Part, known: &Known, below: usize, leaf: &Leaf, wires: &mut Vec<Wire>, key: &str) {
    let d = &known.drawing;
    let pins: Vec<Pt> = d.pins.iter().map(|pin| p.place(pin.at)).collect();
    // The largest rectangle is its body, or all that is drawn.
    let rects = d.lines.iter().filter_map(|l| match l.shape {
        crate::asy::Drawn::Rect(a, b) => Some((a, b)),
        _ => None,
    });
    let size = |(a, b): &(Pt, Pt)| i64::from((b.x - a.x).abs()) * i64::from((b.y - a.y).abs());
    let (a, b) = rects.max_by_key(size).or_else(|| d.bounds()).unwrap_or((pt(-32, -32), pt(32, 32)));
    let (a, b) = (p.place(a), p.place(b));
    let step = |v: i32, up: bool| (if up { v + 15 } else { v }).div_euclid(16) * 16;
    let (low, high) = (pt(step(a.x.min(b.x), false), step(a.y.min(b.y), false)), pt(step(a.x.max(b.x), true), step(a.y.max(b.y), true)));
    // Pins inside of it would have no edge to stand on.
    let mut out = schematic::Sheet { key: key.to_owned(), page: below, at: text::place(low), size: text::place(high - low), ..schematic::Sheet::default() };
    let name = p.attribute("InstName").filter(|n| !n.is_empty()).unwrap_or(&known.title);
    out.name = field("Sheetname", &letters::plain(name), false);
    out.file = field("Sheetfile", &letters::plain(&leaf.title), false);
    out.name.at = text::place(low) + pt(0, -200_000);
    out.file.at = text::place(pt(low.x, high.y)) + pt(0, 200_000);
    out.file.style.v_align = VAlign::Top;
    for (pin, at) in d.pins.iter().zip(pins) {
        let edges = [(Way::Left, (at.x - low.x).abs()), (Way::Right, (at.x - high.x).abs()), (Way::Up, (at.y - low.y).abs()), (Way::Down, (at.y - high.y).abs())];
        // The nearest edge, but not one that it is beyond in the other direction.
        let fits = |w: Way| if w.is_vertical() { at.x >= low.x && at.x <= high.x } else { at.y >= low.y && at.y <= high.y };
        let side = edges.iter().filter(|(w, _)| fits(*w)).min_by_key(|e| e.1).map_or(Way::Left, |e| e.0);
        let edge = match side {
            Way::Left => pt(low.x, at.y),
            Way::Right => pt(high.x, at.y),
            Way::Up => pt(at.x, low.y),
            Way::Down => pt(at.x, high.y),
        };
        if edge != at {
            wires.push(Wire { from: text::place(edge), to: text::place(at), bus: is_bus(&pin.name), pen: Pen::default() });
        }
        let same = leaf.sheet.flags.iter().find(|f| f.name.eq_ignore_ascii_case(&pin.name));
        let direction = match same.map(|f| f.port.to_ascii_lowercase()).as_deref() {
            Some("in") => Direction::Input,
            Some("out") => Direction::Output,
            Some("bidir") => Direction::Bidirectional,
            _ => Direction::Passive,
        };
        let style = TextStyle { size: pt(text::size(2), text::size(2)), ..TextStyle::default() };
        out.pins.push(schematic::SheetPin { name: net_name(same.map_or(&pin.name, |f| &f.name)), at: text::place(edge), side, direction, style });
    }
    page.sheets.push(out);
}

