//! Makes one of our schematics out of an archive.

mod blocks;
pub mod drawing;
mod nets;
pub mod shelf;
mod variants;

use ecad_say::word;
use crate::PROGRAM;
use crate::attributes::{self, attribute_names, bars};
use crate::board::version;
use crate::path::{Frame, Shape};
use crate::text::{self, Letters};
use crate::tree::Node;
use drawing::{figures, is_aslant, pens, round, text};
use ecad_geom::{Pt, Rect};
use ecad_import::letters::plain;
use ecad_import::schematic::{
    Field, LabelKind, Page, Pen, Schematic, SymbolThing, Way,
};
use ecad_import::{
    Builder, FrameLook, Import, Level, PageNames, Placed, Port, Report, Severity,
    compare_nets, file_name, frame, labels,
};
use shelf::{Shelf, Sign, sign};
use std::collections::{HashMap, HashSet};

/// What the program shows of all parts.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub names: bool,
    pub parts: bool,
    pub numbers: bool,
    pub labels: bool,
}

/// What the whole file is about.
pub struct Design<'a> {
    pub root: &'a Node,
    pub version: i64,
    /// The drawings of the library by their ids.
    pub symbols: HashMap<&'a str, &'a Node>,
    pub parts: HashMap<&'a str, &'a Node>,
    pub attributes: HashMap<&'a str, &'a str>,
    letters: HashMap<String, Letters>,
    pens: HashMap<&'a str, Pen>,
    pub shown: Shown,
    /// Attributes that are not shown, by their ids. The empty one stands for the usual ones.
    hidden: HashSet<&'a str>,
}

impl<'a> Design<'a> {
    pub fn new(root: &'a Node) -> Design<'a> {
        static NONE: Node = Node { name: String::new(), atoms: Vec::new(), nodes: Vec::new() };
        let codes = root.at(&["ASSIGNMENTS", "CODEDEFS"]).unwrap_or(&NONE);
        let symbols = root.get("LIBRARY").into_iter().flat_map(|l| l.all("SYMDEF"));
        let parts = root.all("PARTS").flat_map(|p| p.all("PART"));
        let own = root.at(&["DISPLAY", "SCMITEMCOLORS", "SYMCOL"]);
        let shows = |word: &str| own.and_then(|o| o.get(word)).is_none_or(|n| !n.has("INVISIBLE"));
        let colors = root.at(&["DISPLAY", "ATTRCOLORS"]);
        let is_hidden = |n: &&Node| n.has("INVISIBLE");
        let mut hidden: HashSet<&str> = HashSet::new();
        if let Some(c) = colors {
            hidden.extend(c.all("ATTRCOL").filter(is_hidden).map(|a| a.text(0)));
            if is_hidden(&c) {
                hidden.insert("");
            }
            // The rule for all others, which only those without one of their own go by.
            if c.get("DFLTSETTINGS").is_some_and(|d| d.has("INVISIBLE")) {
                let own: HashSet<&str> = c.all("ATTRCOL").map(|a| a.text(0)).collect();
                hidden.extend(codes.all("ATTRNAME").map(|a| a.text(0)).filter(|a| !own.contains(a)));
            }
        }
        Design {
            root,
            version: version(root),
            symbols: symbols.map(|s| (s.text(0), s)).collect(),
            parts: parts.map(|p| (p.text(0), p)).collect(),
            attributes: attribute_names(root),
            letters: text::letters(codes),
            pens: pens(codes),
            shown: Shown {
                names: shows("NAMECOL"),
                parts: shows("PARTNAMECOL"),
                numbers: shows("PINNOCOL"),
                labels: shows("PINLABELCOL"),
            },
            hidden,
        }
    }

    pub fn letters(&self, code: &str) -> Letters {
        self.letters.get(code).cloned().unwrap_or_default()
    }

    pub fn pen(&self, code: &str) -> Pen {
        self.pens.get(code).copied().unwrap_or_default()
    }

    fn sheet(&self) -> impl Iterator<Item = &'a Node> {
        self.root.all("SCHEMATIC").flat_map(|s| &s.nodes)
    }

    fn every(&self, word: &'a str) -> impl Iterator<Item = &'a Node> {
        self.sheet().filter(move |n| n.name == word)
    }

    /// What a part is called, for the report.
    pub fn name_of(&self, s: &Node) -> String {
        let name = s.get("COMP").map_or("", |c| c.text(0));
        if name.is_empty() { s.text(0).to_owned() } else { name.to_owned() }
    }

    fn shows(&self, attribute: &str) -> bool {
        !self.hidden.contains("") && !self.hidden.contains(attribute)
    }
}

/// A schematic.
pub fn convert(name: &str, root: &Node) -> Import {
    let d = Design::new(root);
    let mut report = Report::default();
    let main = variants::main(&d);
    let parts: Vec<&Node> = d.every("SYMBOL").filter(|s| variants::is_main(s, main)).collect();
    let shelf = Shelf::new(&d, &parts, &mut report);
    let nets = nets::Nets::new(&d, &shelf);
    let sheets: Vec<&Node> = root.all("SHEETS").flat_map(|s| s.all("SHEET")).collect();
    let used = |id: &str| d.sheet().any(|n| on(n) == id);
    let mut ids: Vec<(&str, &str)> = sheets.iter().map(|s| (s.text(0), s.text(1).trim())).collect();
    if ids.is_empty() {
        ids = vec![("SH0", "")];
    }
    if ids.len() == 1 && !used(ids[0].0) && nets.sheet_of_first().is_some() {
        ids[0].0 = nets.sheet_of_first().unwrap_or("SH0");
    }
    let tree = blocks::Tree::new(&d, &ids);
    let mut titles = PageNames::default();
    let names: Vec<String> = ids.iter().enumerate().map(|(i, (_, title))| {
        let title = text::plain(title);
        titles.take(&match title.trim() {
            _ if ids.len() == 1 => plain(name),
            "" => format!("Sheet {}", i + 1),
            title => title.to_owned(),
        })
    }).collect();
    let mut pages = Vec::new();
    let mut keys: HashMap<&str, (usize, String)> = HashMap::new();
    for (i, (id, _)) in ids.iter().enumerate() {
        let to = Builder::new(&names[i], &shelf.symbols.all, &mut report);
        let own = |n: &&Node| on(n) == *id || on(n) == "ALL_SHEETS";
        let mut drawer = Drawer { d: &d, id, index: i, nets: &nets, shelf: &shelf, tree: &tree, names: &names, to, keys: &mut keys };
        drawer.parts(&parts);
        drawer.lines();
        drawer.graphics(own);
        let mut page = drawer.to.finish(None);
        let space = page.bounds(&shelf.symbols.all);
        let all = space.size();
        // Something as large as the sheet is its frame, and needs no other edge around it.
        let is_frame = |r: Rect| r.size().0 * 5 > all.0 * 4 && r.size().1 * 5 > all.1 * 4;
        if page.figures.iter().any(|f| is_frame(f.shape.bounds())) {
            page.fit(space, true);
        }
        page.name.clone_from(&names[i]);
        page.number = (i + 1).to_string();
        pages.push(page);
    }
    let shared = tree.shared(&nets, &pages);
    pages.iter_mut().for_each(|p| {
        labels::raise(p, &shelf.symbols.all, &shared, LabelKind::Global);
        labels::move_to_ends(p, &shelf.symbols.all);
    });
    title(&d, &mut pages);
    let mut out = Import { name: name.to_owned(), source: PROGRAM.to_owned(), ..Import::default() };
    let words = word!("CADSTAR does not say which pins give power to others, so the check for power inputs without a supply is off");
    report.add(Level::Info, words);
    out.schematic_severities.push(("power_pin_not_driven".to_owned(), Severity::Ignore));
    let mut schematic = Schematic { tops: tree.tops(), pages, symbols: shelf.symbols.all.clone(), ..Schematic::default() };
    schematic.variants = variants::add(&d, main, &keys, &mut schematic.pages, &mut report);
    schematic.frame = Some(frame(FrameLook { border: false, title: false, margin: 0 }));
    schematic.number_power();
    schematic.settle_grid();
    untold(&d, &mut report);
    out.schematic = Some(schematic);
    out.report = report;
    let known = nets.pins(&keys, &shelf);
    compare_nets(&mut out, &nets.names, &known);
    out
}

/// The sheet that something stands on.
fn on(n: &Node) -> &str {
    let i = match n.name.as_str() {
        "SYMBOL" | "FIGURE" | "DOCSYMBOL" | "BUS" => 2,
        "TEXT" => 3,
        "BLOCK" => 1,
        _ => return "",
    };
    n.text(i)
}

/// The title of the design, on all pages.
fn title(d: &Design, pages: &mut [Page]) {
    let title = d.root.at(&["HEADER", "JOBTITLE"]).map_or("", |t| t.text(0));
    for p in pages {
        p.title.title = plain(&text::plain(title)).trim().replace('\n', " ");
        if let Some(t) = d.root.at(&["HEADER", "TIMESTAMP"]) {
            p.title.date = format!("{:04}-{:02}-{:02}", t.int(0), t.int(1), t.int(2));
        }
    }
}

/// What the file holds that has no place here.
fn untold(d: &Design, report: &mut Report) {
    let codes = d.root.at(&["ASSIGNMENTS", "CODEDEFS"]);
    for c in codes.into_iter().flat_map(|c| c.all("NETCLASS").chain(c.all("SPCCLASSNAME"))) {
        let used = |n: &Node| ["NETCLASSREF", "SPACINGCLASS"].iter().any(|w| n.get(w).is_some_and(|r| r.text(0) == c.text(0)));
        if d.every("NET").any(used) {
            let text = word!("Net classes of a schematic. The board has its own, which come along with it");
            report.item(Level::Lost, text, c.text(1));
        }
    }
    let links = d.every("TEXT").flat_map(|t| text::links(t.text(1)));
    for l in links.filter(|l| !l.starts_with("http")) {
        report.item(Level::Info, word!("Texts that link to files on another computer"), l);
    }
    let aslant = d.every("TEXT").filter(|t| is_aslant(t, d.version)).count();
    let aslant = aslant + d.symbols.values().filter(|s| shelf::has_aslant(s, d.version)).count();
    if aslant > 0 {
        report.item(Level::Changed, word!("Texts at an angle, which are level or upright now"), aslant.to_string());
    }
    let kinds = ["SYMBOL", "FIGURE", "DOCSYMBOL", "BUS", "TEXT", "BLOCK", "NET", "GROUP", "VHIERARCHY"];
    let mut other: Vec<&str> = d.sheet().map(|n| n.name.as_str()).filter(|n| !kinds.contains(n)).collect();
    other.sort_unstable();
    other.dedup();
    for o in other {
        report.item(Level::Lost, word!("Things of a kind that is not known here"), o);
    }
}

struct Drawer<'a, 'b> {
    d: &'b Design<'a>,
    /// The sheet by its id, and which page it is.
    id: &'a str,
    index: usize,
    nets: &'b nets::Nets<'a>,
    shelf: &'b Shelf,
    tree: &'b blocks::Tree<'a>,
    names: &'b [String],
    to: Builder<'b>,
    /// The page of each part and its key there.
    keys: &'b mut HashMap<&'a str, (usize, String)>,
}

impl<'a> Drawer<'a, '_> {
    fn parts(&mut self, all: &[&'a Node]) {
        let id = self.id;
        for s in all.iter().filter(|s| s.text(2) == id) {
            let Some(symbol) = self.d.symbols.get(s.text(1)) else { continue };
            let at = round(Frame::default().of(s));
            if sign(s) == Some(Sign::Reference) {
                self.reference(s, symbol, at);
                continue;
            }
            let Some(stand) = self.shelf.stands.get(s.text(0)) else { continue };
            let power = sign(s);
            let fields = match power {
                Some(Sign::Global(name)) => self.sign_fields(s, name, at),
                _ => self.fields(s, at),
            };
            let placed = Placed { symbol: stand.symbol, unit: stand.unit, style: 1, at, turn: stand.turn };
            let name = s.get("COMP").map_or("", |c| c.text(0).trim());
            let has_pins = !stand.numbers.is_empty();
            let part = self.to.add(if name.is_empty() { "sign" } else { name }, placed, fields);
            part.not_on_board = power.is_some() || !has_pins;
            part.not_in_bom = power.is_some();
            self.keys.insert(s.text(0), (self.index, part.key.clone()));
        }
    }

    /// A sign that leads to other sheets is a label with its name.
    fn reference(&mut self, s: &'a Node, symbol: &'a Node, at: Pt) {
        let Some((net, term)) = self.nets.at_first_pin(s.text(0)) else {
            let text = word!("Signs that lead to other sheets, but are at no net");
            return self.to.report.item(Level::Info, text, self.to.title);
        };
        let turn = shelf::turn_of(s, self.d.version);
        let local = symbol.get("TERMINAL").map_or(Pt::default(), |t| Frame::at(symbol.get("PT")).of(t));
        let letters = term.get("SIGLOC").map(|l| self.d.letters(l.text(0))).unwrap_or_default();
        let way = shelf::way_of(self.d, s, symbol);
        let style = ecad_import::schematic::TextStyle { size: round(letters.size), ..Default::default() };
        self.to.port(&Port {
            kind: LabelKind::Global,
            name: self.nets.names[net].clone(),
            at: at + turn.apply(round(local)),
            way,
            direction: shelf::direction(symbol),
            style,
        });
    }

    /// The name that a sign gives its net.
    fn sign_fields(&mut self, s: &'a Node, name: &str, at: Pt) -> Vec<Field> {
        let known = self.nets.at_first_pin(s.text(0));
        let own = ecad_import::letters::net(&bars(name));
        let value = known.map_or_else(|| own.clone(), |(n, _)| self.nets.names[n].clone());
        if value != own {
            let text = word!("Signs that show another name than that of their net show the net now");
            self.to.report.item(Level::Changed, text, format!("{own}: {value}"));
        }
        let mut out = vec![shelf::field("Reference", "#PWR", true), shelf::field("Value", &value, true)];
        out.iter_mut().for_each(|f| f.at = at);
        if let Some(l) = known.and_then(|(_, t)| t.get("SIGLOC")) {
            self.show(&mut out[1], l);
        }
        out
    }

    /// Shows a field at a place of the file.
    fn show(&self, f: &mut Field, l: &Node) {
        let made = text("", l, &self.d.letters(l.text(0)), Frame::default(), self.d.version);
        (f.at, f.vertical, f.style, f.hidden) = (made.at, made.vertical, made.style, false);
    }

    /// What is written beside a part and in its list.
    fn fields(&self, s: &'a Node, at: Pt) -> Vec<Field> {
        let d = self.d;
        let part = s.get("PARTREF").and_then(|p| d.parts.get(p.text(0))).copied();
        let attributes = attributes::fields(&d.attributes, s, part);
        let part_name = part.map_or("", |p| p.text(1)).trim();
        let value = attributes.iter().find(|a| a.0 == "Value").map_or(part_name, |a| &a.1);
        let reference = s.get("COMP").map_or("", |c| c.text(0).trim());
        let mut out: Vec<Field> = [
            ("Reference", plain(if reference.is_empty() { "?" } else { reference })),
            ("Value", plain(value)),
            ("Footprint", part.map(|p| self.footprint(p)).unwrap_or_default()),
            ("Datasheet", String::new()),
            ("Description", String::new()),
        ].into_iter().map(|(name, value)| shelf::field(name, &value, true)).collect();
        if !part_name.is_empty() && value != part_name {
            out.push(shelf::field("Part", &plain(part_name), true));
        }
        for (name, text) in &attributes {
            match out.iter_mut().find(|f| f.name.eq_ignore_ascii_case(name)) {
                Some(known) if known.value.is_empty() && known.name != "Footprint" => known.value = plain(text),
                Some(_) => {}
                None => out.push(shelf::field(name, &plain(text), true)),
            }
        }
        out.iter_mut().for_each(|f| f.at = at);
        if let Some(l) = s.at(&["COMP", "ATTRLOC"]).filter(|_| d.shown.names) {
            self.show(&mut out[0], l);
        }
        let is_visible = d.shown.parts && !s.has("PARTNAMENOTVISIBLE");
        if let Some(l) = s.at(&["PARTREF", "ATTRLOC"]).filter(|_| is_visible) {
            let i = out.iter().position(|f| f.name == "Part").unwrap_or(1);
            self.show(&mut out[i], l);
        }
        for a in s.all("ATTR") {
            let Some(l) = a.get("ATTRLOC").filter(|_| d.shows(a.text(0))) else { continue };
            let name = d.attributes.get(a.text(0)).and_then(|n| attributes::field_name(n));
            if let Some(f) = out.iter_mut().find(|f| Some(&f.name) == name.as_ref() && !f.value.is_empty()) {
                self.show(f, l);
            }
        }
        out
    }

    /// The footprint of a part, which another file has.
    fn footprint(&self, part: &Node) -> String {
        let definition = part.get("PARTDEFINITION");
        let find = |word: &str| {
            let is_it = |a: &&Node| self.d.attributes.get(a.text(0)) == Some(&word);
            definition.into_iter().flat_map(|p| p.all("ATTR")).find(is_it).map_or("", |a| a.text(1).trim())
        };
        let (name, other) = (find("(PartDefinitionReferenceName)"), find("(PartDefinitionAlternateName)"));
        file_name(&if other.is_empty() { name.to_owned() } else { format!("{name} ({other})") })
    }

    fn graphics(&mut self, own: impl Fn(&&Node) -> bool) {
        let d = self.d;
        for n in d.sheet().filter(|n| own(n)) {
            match n.name.as_str() {
                "FIGURE" => {
                    if let Some(shape) = Shape::of(n, Frame::default()) {
                        self.to.page.figures.extend(figures(&shape, d.pen(n.text(1))));
                    }
                }
                "TEXT" => {
                    let made = text(n.text(1), n, &d.letters(n.text(2)), Frame::default(), d.version);
                    if !made.text.trim().is_empty() {
                        self.to.page.texts.push(made);
                    }
                }
                "DOCSYMBOL" => {
                    let Some(symbol) = d.symbols.get(n.text(1)) else { continue };
                    for t in shelf::loose(d, n, symbol) {
                        match t {
                            SymbolThing::Figure(f) => self.to.page.figures.push(f),
                            SymbolThing::Text(t) => self.to.page.texts.push(t),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// The way that a text goes from its place, for a label there.
fn way_of_text(l: &Node, version: i64) -> Way {
    let (h, v) = crate::path::alignment(l);
    let (vertical, h, _) = drawing::upright(crate::path::angle(l, version), h, v);
    match (vertical, h) {
        (false, ecad_geom::HAlign::Right) => Way::Left,
        (false, _) => Way::Right,
        (true, ecad_geom::HAlign::Right) => Way::Down,
        (true, _) => Way::Up,
    }
}

/// The space that a box of a block takes.
fn space_of(shape: &Shape) -> Rect {
    Rect::of(std::iter::once(shape.path.start).chain(shape.path.parts.iter().map(|p| p.1)))
}

/// How the name at an end of a net is written.
fn label_style_of(d: &Design, end: &Node) -> ecad_import::schematic::TextStyle {
    let letters = end.get("SIGLOC").map(|l| d.letters(l.text(0)));
    letters.map(|l| drawing::style(&l, ecad_geom::HAlign::Left, ecad_geom::VAlign::Bottom)).unwrap_or_default()
}
