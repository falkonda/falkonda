//! Makes one of our schematics out of the text file of one.

pub mod drawing;
mod nets;
pub mod shelf;
mod sheet;

use ecad_say::word;
use crate::PROGRAM;
use crate::names::{original, plain};
use crate::tree::Node;
use drawing::{letters, round, text};
use ecad_geom::{Pt, pt};
use ecad_import::schematic::{Field, LabelKind, Schematic, Turn, Way};
use ecad_import::{
    Builder, FrameLook, Import, Level, PageNames, Placed, Port, Report, Severity, compare_nets, file_name, frame, labels,
};
use nets::Nets;
use shelf::{Item, Shelf, Shop, Stand, field};
use std::collections::{HashMap, HashSet};

/// Attributes that say nothing outside of P-CAD.
pub fn is_noise(name: &str) -> bool {
    name.trim().is_empty() || name.starts_with("$$") || ["CompCopy", "RefDes", "Type", "Value"].iter().any(|n| n.eq_ignore_ascii_case(name.trim()))
}

/// What the whole file is about.
pub struct Design<'a> {
    pub root: &'a Node,
    pub shop: Shop<'a>,
    pub sheets: Vec<&'a Node>,
    /// The list of parts by their names.
    pub listed: HashMap<&'a str, &'a Node>,
}

impl<'a> Design<'a> {
    fn new(root: &'a Node) -> Design<'a> {
        let mut sheets: Vec<&Node> = root.all("schematicdesign").flat_map(|d| d.all("sheet")).collect();
        let order = |s: &&Node| s.get("sheetordernum").or(s.get("sheetnum")).map_or(0, |n| n.int(0));
        sheets.sort_by_key(order);
        let listed = root.all("netlist").flat_map(|l| l.all("compinst")).map(|c| (c.text(0), c)).collect();
        Design { root, shop: Shop::new(root), sheets, listed }
    }

    fn item(&self, node: &'a Node) -> Item<'a> {
        let part = self.listed.get(node.word("refdesref"));
        Item { node, component: part.and_then(|p| self.shop.component(p.word("compref"))) }
    }
}

/// A schematic.
pub fn convert(name: &str, root: &Node) -> Import {
    let d = Design::new(root);
    let mut report = Report::default();
    let nets = Nets::new(&d);
    let items: Vec<(usize, Item)> = d.sheets.iter().enumerate().flat_map(|(i, s)| s.all("symbol").map(move |n| (i, n))).map(|(i, n)| (i, d.item(n))).collect();
    let all: Vec<Item> = items.iter().map(|i| i.1).collect();
    let shelf = Shelf::new(&d.shop, &all, |part, pin| nets.of(part, pin).is_some(), &mut report);
    let mut titles = PageNames::default();
    let names: Vec<String> = d.sheets.iter().enumerate().map(|(i, s)| {
        let title = plain(s.text(0));
        titles.take(&match title.trim() {
            _ if d.sheets.len() == 1 => plain(name),
            "" => format!("Sheet {}", i + 1),
            title => title.to_owned(),
        })
    }).collect();
    let mut pages = Vec::new();
    let mut known = Vec::new();
    for (i, sheet) in d.sheets.iter().enumerate() {
        let own: Vec<(&Item, &Stand)> = items.iter().zip(&shelf.stands).filter(|(item, _)| item.0 == i).filter_map(|(item, s)| Some((&item.1, s.as_ref()?))).collect();
        let to = Builder::new(&names[i], &shelf.symbols.all, &mut report);
        let mut drawer = Drawer { d: &d, sheet, index: i, nets: &nets, shelf: &shelf, own, to, ends: Vec::new(), open: Vec::new(), known: &mut known };
        drawer.graphics();
        drawer.parts();
        drawer.lines();
        let mut page = drawer.to.finish(None);
        drawer_frame(&mut page, &shelf);
        page.title = crate::board::title(root, root.get("schematicdesign").and_then(|s| s.get("schdesignheader")));
        page.name.clone_from(&names[i]);
        page.number = (i + 1).to_string();
        pages.push(page);
    }
    let mut users: HashMap<String, usize> = HashMap::new();
    for page in &pages {
        let own: HashSet<&String> = page.labels.iter().map(|l| &l.name).collect();
        own.into_iter().for_each(|n| *users.entry(n.clone()).or_default() += 1);
    }
    let shared: HashSet<String> = users.into_iter().filter(|u| u.1 > 1 && !u.0.starts_with('{')).map(|u| u.0).collect();
    pages.iter_mut().for_each(|p| {
        labels::raise(p, &shelf.symbols.all, &shared, LabelKind::Global);
        labels::move_to_ends(p, &shelf.symbols.all);
    });
    let mut out = Import { name: name.to_owned(), source: PROGRAM.to_owned(), ..Import::default() };
    let words = word!("P-CAD does not tell pins that give power from those that take it, so the check for power inputs without a supply is off");
    report.add(Level::Info, words);
    out.schematic_severities.push(("power_pin_not_driven".to_owned(), Severity::Ignore));
    let mut schematic = Schematic { tops: (0..pages.len()).collect(), pages, symbols: shelf.symbols.all.clone(), aliases: nets.aliases(), ..Schematic::default() };
    schematic.frame = Some(frame(FrameLook { border: false, title: false, margin: 0 }));
    schematic.number_power();
    schematic.settle_grid();
    untold(&d, &mut report);
    out.schematic = Some(schematic);
    out.report = report;
    compare_nets(&mut out, &nets.names, &known);
    out
}

/// Something as large as the sheet is its frame, and needs no other edge around it.
fn drawer_frame(page: &mut ecad_import::schematic::Page, shelf: &Shelf) {
    let space = page.bounds(&shelf.symbols.all);
    let all = space.size();
    let is_frame = |r: ecad_geom::Rect| r.size().0 * 5 > all.0 * 4 && r.size().1 * 5 > all.1 * 4;
    let lines = page.figures.iter().map(|f| f.shape.bounds());
    let around = lines.reduce(ecad_geom::Rect::union);
    if around.is_some_and(is_frame) {
        page.fit(space, true);
    }
}

/// What the file holds that has no place here.
fn untold(d: &Design, report: &mut Report) {
    const DONE: [&str; 30] = [
        "sheetnum", "titlesheet", "fieldsetref", "field", "junction", "wire", "bus", "busentry", "port", "symbol", "text", "line", "arc",
        "triplepointarc", "poly", "ieeesymbol", "drawborder", "entiredesign", "isrotated", "pagesize", "scalefactor", "offset", "printregion",
        "sheetordernum", "refpoint", "infopoint", "attr", "printsettings", "isvisible", "gridstate",
    ];
    let mut other: HashMap<&str, usize> = HashMap::new();
    for n in d.sheets.iter().flat_map(|s| &s.nodes).filter(|n| !DONE.contains(&n.name.as_str())) {
        *other.entry(&n.name).or_default() += 1;
    }
    let mut other: Vec<(&str, usize)> = other.into_iter().collect();
    other.sort_unstable();
    for (name, count) in other {
        let text = if ["table", "metafile", "diagram"].contains(&name) { word!("Tables and pictures") } else { word!("Things of a kind that is not known here") };
        report.item(Level::Lost, text, format!("{name} ({count})"));
    }
    let nets = d.root.all("netlist").flat_map(|l| &l.nodes);
    for c in nets.filter(|n| n.name == "netclass" && n.nodes.iter().any(|a| a.name == "attr")) {
        let text = word!("Net classes of a schematic. The board has its own, which come along with it");
        report.item(Level::Lost, text, c.text(0));
    }
    let aslant = |n: &&Node| drawing::turn(n).is_none();
    let texts = d.sheets.iter().flat_map(|s| s.nodes.iter()).filter(|n| matches!(n.name.as_str(), "text" | "symbol" | "field")).filter(aslant).count();
    if texts > 0 {
        report.item(Level::Changed, word!("Things at an angle, which are level or upright now"), texts.to_string());
    }
}

pub struct Drawer<'a, 'b> {
    d: &'b Design<'a>,
    sheet: &'a Node,
    index: usize,
    nets: &'b Nets<'a>,
    shelf: &'b Shelf,
    own: Vec<(&'b Item<'a>, &'b Stand)>,
    to: Builder<'b>,
    /// All pins at a net, with the way to their drawing and whether it is a sign that names it.
    ends: Vec<nets::End>,
    /// Pins at no net.
    open: Vec<Pt>,
    known: &'b mut Vec<ecad_import::KnownPin>,
}

impl<'a> Drawer<'a, '_> {
    fn letters(&self, n: Option<&Node>, usual: &str) -> crate::text::Letters {
        letters(&self.d.shop.letters, n, usual)
    }

    fn parts(&mut self) {
        for i in 0..self.own.len() {
            let (item, stand) = self.own[i];
            let name = item.node.word("refdesref").trim();
            let at = round(item.node.place());
            let fields = if stand.is_power { self.sign_fields(item, stand, at) } else { self.fields(item, stand, at) };
            let placed = Placed { symbol: stand.symbol, unit: stand.unit, style: 1, at, turn: stand.turn };
            let is_part = !stand.is_power && !stand.numbers.is_empty() && !shelf::is_connector(item.component);
            let part = self.to.add(if name.is_empty() { "sign" } else { name }, placed, fields);
            (part.not_on_board, part.not_in_bom) = (!is_part, !is_part);
            let key = part.key.clone();
            for (n, p, way) in shelf::ends(&self.d.shop, item.node) {
                let Some(pin) = stand.numbers.get(&n) else { continue };
                self.connect(item.node.word("refdesref"), pin, p, way, stand.is_power, &key);
            }
        }
        self.supplies();
    }

    /// Notes what net a pin is at.
    fn connect(&mut self, part: &str, pin: &str, at: Pt, way: Way, is_power: bool, key: &str) {
        let at = self.to.snap(at);
        let net = self.nets.of(part, pin);
        match net {
            Some(net) => self.ends.push(nets::End { net, at, way, is_power }),
            None => self.open.push(at),
        }
        if !is_power {
            let known = ecad_import::KnownPin { net, page: self.index, key: key.to_owned(), number: pin.to_owned(), part: part.to_owned() };
            self.known.push(known);
        }
    }

    /// Supply pins that are in no drawing, below all others.
    fn supplies(&mut self) {
        let is_here = |reference: &str| self.own.iter().position(|o| o.0.node.word("refdesref") == reference);
        // On the first sheet that has something of the part.
        let before: HashSet<&str> = self.d.sheets[..self.index].iter().flat_map(|s| s.all("symbol")).map(|s| s.word("refdesref")).collect();
        let shelf = self.shelf;
        let all: Vec<_> = shelf.supplies.iter().filter(|s| !before.contains(s.reference.as_str())).filter_map(|s| Some((s, is_here(&s.reference)?))).collect();
        if all.is_empty() {
            return;
        }
        let mut space = self.to.page.bounds(&shelf.symbols.all);
        for p in self.sheet.nodes.iter().filter(|n| matches!(n.name.as_str(), "wire" | "bus" | "port")).flat_map(|n| n.nodes.iter().chain(std::iter::once(n))).flat_map(|n| n.all("pt")) {
            space = space.union(ecad_geom::Rect::of([p.point()]));
        }
        const GRID: i32 = 2_540_000;
        let left = space.min.x.div_euclid(GRID) * GRID + 10 * GRID;
        let (mut x, mut y, mut row) = (left, (space.max.y.div_euclid(GRID) + 6) * GRID, 0);
        for (s, i) in all {
            let item = self.own[i].0;
            let own = shelf.symbols.all[s.symbol].items.iter().filter(|i| i.unit == s.unit).filter_map(|i| match &i.thing {
                ecad_import::schematic::SymbolThing::Figure(f) => Some(f.shape.bounds()),
                _ => None,
            });
            let size = own.reduce(ecad_geom::Rect::union).map_or((0, 0), |r| r.size());
            if x > left && x + size.0 as i32 > space.max.x.max(left + 60 * GRID) {
                (x, y, row) = (left, y + row + 4 * GRID, 0);
            }
            let at = pt(x, y);
            let mut fields = self.fields(item, self.own[i].1, at);
            for (f, up) in fields.iter_mut().zip([4_000_000, 0]) {
                (f.at, f.vertical, f.hidden) = (pt(x + GRID, y - up), false, up == 0);
                (f.style.h_align, f.style.v_align) = Default::default();
            }
            let placed = Placed { symbol: s.symbol, unit: s.unit, style: 1, at, turn: Turn::NONE };
            let key = self.to.add(&s.reference, placed, fields).key.clone();
            for (k, pin) in s.pins.iter().enumerate() {
                self.connect(&s.reference, pin, pt(x, y + k as i32 * shelf::PITCH), Way::Right, false, &key);
            }
            x += size.0 as i32 + 10 * GRID;
            row = row.max(size.1 as i32);
        }
        let text = word!("Supply pins that P-CAD connects without showing them are now below the drawing, each with the name of its net");
        self.to.report.item(Level::Changed, text, self.to.title);
    }

    /// The name that a sign gives its net.
    fn sign_fields(&mut self, item: &Item, stand: &Stand, at: Pt) -> Vec<Field> {
        let name = item.node.word("refdesref");
        let net = stand.numbers.values().find_map(|pin| self.nets.of(name, pin));
        let value = net.map_or_else(|| self.shelf.symbols.all[stand.symbol].fields[1].value.clone(), |n| self.nets.names[n].clone());
        let mut out = vec![field("Reference", "#PWR", true), field("Value", &value, false)];
        self.place(&mut out, item, stand, at);
        out[0].hidden = true;
        out
    }

    /// Puts the names of a part where its drawing has them, or where the part itself says.
    fn place(&self, fields: &mut [Field], item: &Item, stand: &Stand, at: Pt) {
        for f in fields.iter_mut() {
            // Names that the drawing has no place for are not shown.
            (f.at, f.hidden) = (at, f.hidden || !stand.is_power);
        }
        let drawing = self.d.shop.drawing(item.node.word("symbolref"));
        let size = drawing.map_or(0, |d| d.nodes.iter().flat_map(|n| n.all("pt")).map(|p| p.point()).map(|p| p.x.abs().max(p.y.abs())).max().unwrap_or(0));
        for (a, is_own) in drawing.into_iter().flat_map(|d| d.all("attr")).map(|a| (a, false)).chain(item.node.all("attr").map(|a| (a, true))) {
            let name = a.pair().0;
            let name = match name.to_ascii_lowercase().as_str() {
                "refdes" => "Reference",
                "value" => "Value",
                "type" => "Part",
                _ => name.as_str(),
            };
            let Some(f) = fields.iter_mut().find(|f| f.name.eq_ignore_ascii_case(name)) else { continue };
            if !a.has("pt") {
                f.hidden = f.hidden || !a.is("isvisible");
                continue;
            }
            let (place, turn) = match is_own {
                // Where it is on the sheet. Some give the way from the part instead.
                true if near(a.place(), at, size) => (a.place(), Turn::NONE),
                true => (at + a.place(), Turn::NONE),
                false => (at + stand.turn.apply(a.place()), stand.turn),
            };
            let made = text("", a, &self.letters(Some(a), "(PartStyle)"), place, turn);
            (f.at, f.vertical, f.style, f.hidden) = (made.at, made.vertical, made.style, !a.is("isvisible"));
        }
    }

    /// What is written beside a part and in its list.
    fn fields(&self, item: &Item, stand: &Stand, at: Pt) -> Vec<Field> {
        let name = item.node.word("refdesref").trim();
        let part = self.d.listed.get(name).copied();
        let given: Vec<(String, String)> = [Some(item.node), part, item.component].into_iter().flatten().flat_map(|n| n.all("attr")).map(Node::pair).collect();
        let find = |name: &str| given.iter().find(|a| a.0.eq_ignore_ascii_case(name) && !a.1.is_empty()).map_or("", |a| a.1.as_str());
        let kind = item.component.map_or(find("Type"), original).trim();
        let value = [part.map_or("", |p| p.word("compvalue")).trim(), find("Value"), kind].into_iter().find(|v| !v.is_empty()).unwrap_or_default();
        let pattern = part.map_or("", |p| p.word("patternname")).trim();
        let usual = item.component.and_then(|c| c.get("attachedpattern")).map_or("", |a| a.word("patternname")).trim();
        let mut out = vec![
            field("Reference", &plain(if name.is_empty() { "?" } else { name }), false),
            field("Value", &plain(value), false),
            field("Footprint", &file_name(if pattern.is_empty() { usual } else { pattern }), true),
            field("Datasheet", given.iter().find(|a| a.1.contains("://")).map_or("", |a| &a.1), true),
            field("Description", &plain(find("Description")), true),
        ];
        if !kind.is_empty() && kind != value {
            out.push(field("Part", &plain(kind), true));
        }
        for (name, value) in &given {
            if !is_noise(name) && !value.trim().is_empty() && !out.iter().any(|f| f.name.eq_ignore_ascii_case(name)) {
                out.push(field(name, &plain(value), true));
            }
        }
        self.place(&mut out, item, stand, at);
        out
    }

    /// A net with its name in a box.
    fn port(&mut self, net: usize, at: Pt, way: Way) {
        let (kind, direction) = (LabelKind::Global, ecad_import::schematic::Direction::Bidirectional);
        let style = drawing::style(&self.letters(None, "(PortStyle)"));
        self.to.port(&Port { kind, name: self.nets.names[net].clone(), at, way, direction, style });
    }

    fn graphics(&mut self) {
        sheet::title(self);
        for n in &self.sheet.nodes {
            self.draw(n);
        }
    }

    /// Something that has no other meaning than its looks.
    fn draw(&mut self, n: &Node) {
        match n.name.as_str() {
            "text" => {
                let words = plain(n.text(0));
                if !words.trim().is_empty() {
                    let made = text(&words, n, &self.letters(Some(n), "(Default)"), n.place(), Turn::NONE);
                    self.to.page.texts.push(made);
                }
            }
            "field" => sheet::field(self, n),
            "ieeesymbol" => {
                let (lines, word) = drawing::sign(n);
                self.to.page.figures.extend(lines);
                self.to.page.texts.extend(word);
            }
            _ => self.to.page.figures.extend(drawing::figure(n)),
        }
    }
}

/// Whether a place is beside a part of this size.
fn near(p: Pt, at: Pt, size: i32) -> bool {
    let d = |a: Pt, b: Pt| (f64::from(a.x) - f64::from(b.x)).hypot(f64::from(a.y) - f64::from(b.y));
    d(p, at) < f64::from(size) + 50e6 || d(p, at) < d(p, Pt::default())
}

