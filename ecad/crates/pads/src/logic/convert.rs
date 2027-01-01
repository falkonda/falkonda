//! Turns a schematic of PADS Logic into one of ours.

use ecad_say::{say, word};
use super::design::*;
use super::symbol::{self, Maker, figures, length, place, style};
use super::nets;
use crate::PROGRAM;
use ecad_geom::{Pt, Rect, pt};
use ecad_import::letters::{self, plain};
use ecad_import::lines::{segments, touches};
use ecad_import::schematic::{
    self as to, Direction, Field, Label as Sign, LabelKind, Page, Pen, PinKind, Schematic, Symbol,
    SymbolThing, TextStyle, Way, Wire,
};
use ecad_import::{
    Builder, FrameLook, Import, Level, PageNames, Placed, Port, Report, Severity, Symbols, frame,
    labels,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Width and height of the paper in mils, by its name.
fn paper(name: &str) -> Option<Pt> {
    let metric = |w: f64, h: f64| pt((w / 0.0254).round() as i32, (h / 0.0254).round() as i32);
    Some(match name.trim().to_uppercase().as_str() {
        "A" => pt(11_000, 8_500),
        "B" => pt(17_000, 11_000),
        "C" => pt(22_000, 17_000),
        "D" => pt(34_000, 22_000),
        "E" => pt(44_000, 34_000),
        "A4" => metric(297.0, 210.0),
        "A3" => metric(420.0, 297.0),
        "A2" => metric(594.0, 420.0),
        "A1" => metric(841.0, 594.0),
        "A0" => metric(1_189.0, 841.0),
        _ => return None,
    })
}

/// The symbols of all parts, by what makes them differ.
struct Shelf {
    symbols: Symbols,
    parts: HashMap<String, usize>,
    supplies: HashMap<(String, usize), usize>,
    missing: BTreeSet<String>,
}

impl Shelf {
    fn new(design: &Design) -> Shelf {
        let mut out = Shelf {
            symbols: Symbols::default(),
            parts: HashMap::new(),
            supplies: HashMap::new(),
            missing: BTreeSet::new(),
        };
        // The first part of a type says what all of them show.
        for p in design.sheets.iter().flat_map(|s| &s.parts) {
            let Some(kind) = design.types.get(&p.kind) else { continue };
            if out.parts.contains_key(&kind.name) {
                continue;
            }
            let reference = p.reference(kind).trim_end_matches(|c: char| !c.is_alphabetic());
            let reference = if reference.is_empty() { "U" } else { reference };
            let mut m = Maker::new(design);
            let symbol = symbol::part(kind, &mut m, reference, Some(p.hidden));
            out.missing.extend(m.missing);
            out.parts.insert(kind.name.clone(), out.symbols.add(symbol));
        }
        for l in design.sheets.iter().flat_map(|s| &s.links) {
            let LinkKind::Sign(kind, i) = &l.kind else { continue };
            let Some(v) = design.sign(kind, *i) else { continue };
            let key = (kind.clone(), *i);
            if design.is_supply(kind) && !out.supplies.contains_key(&key) {
                let mut m = Maker::new(design);
                let symbol = symbol::supply(v, &mut m, &letters::net(&l.net));
                out.missing.extend(m.missing);
                out.supplies.insert(key, out.symbols.add(symbol));
            }
        }
        out
    }
}

impl Design {
    fn sign(&self, kind: &str, index: usize) -> Option<&Variant> {
        self.types.get(kind)?.gates.first()?.variants.get(index)
    }

    fn is_supply(&self, kind: &str) -> bool {
        self.types.get(kind).is_some_and(|t| matches!(t.role, Role::Ground | Role::Power))
    }
}

/// A schematic. `None` if there is nothing in it.
pub fn convert(name: &str, design: &Design) -> Import {
    let mut report = Report::default();
    let shelf = Shelf::new(design);
    for name in &shelf.missing {
        let text = word!("Drawings of symbols that are not in the file, so something is missing there");
        report.item(Level::Lost, text, name.as_str());
    }
    let mut titles = PageNames::default();
    let mut pages = Vec::new();
    let mut keys = Vec::new();
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    let count = design.sheets.len();
    let mut framed = false;
    for (i, sheet) in design.sheets.iter().enumerate() {
        let title = match sheet.name.trim() {
            "" if count == 1 => letters::plain(name),
            "" => format!("Sheet {}", i + 1),
            name => name.to_owned(),
        };
        let title = titles.take(&title);
        let to = Builder::new(&title, &shelf.symbols.all, &mut report);
        let mut d = Drawer {
            design,
            sheet,
            shelf: &shelf,
            to,
            values: &mut values,
            wires: BTreeMap::new(),
            keys: Vec::new(),
        };
        d.draw();
        let own = std::mem::take(&mut d.keys);
        let mut page = d.to.page;
        framed |= settle(&mut page, sheet, design, &shelf.symbols.all);
        page.name = title;
        page.number = (i + 1).to_string();
        page.title.title = design.field("Title").to_owned();
        page.title.revision = design.field("Revision").to_owned();
        page.title.company = design.field("Company Name").to_owned();
        page.title.date = design.field("Drawn Date").to_owned();
        pages.push(page);
        keys.push(own);
    }
    labels::spread(&mut pages, &shelf.symbols.all);
    pages.iter_mut().for_each(|p| labels::move_to_ends(p, &shelf.symbols.all));
    let mut out = Import { name: name.to_owned(), source: PROGRAM.to_owned(), ..Import::default() };
    let supply = |s: &Symbol| {
        s.items.iter().any(|i| matches!(&i.thing, SymbolThing::Pin(p) if p.kind == PinKind::PowerIn))
    };
    if shelf.symbols.all.iter().any(supply) {
        let text = word!("PADS does not tell pins that give power from those that take it, so the check for power inputs without a supply is off");
        report.add(Level::Info, text);
        out.schematic_severities.push(("power_pin_not_driven".to_owned(), Severity::Ignore));
    }
    for (what, count) in design.skipped.values() {
        let text = word!("Things in the file that could not be read");
        report.item(Level::Lost, text, say!("{what} ({count})"));
    }
    let mut schematic = Schematic {
        grid: None,
        tops: (0..pages.len()).collect(),
        pages,
        symbols: shelf.symbols.all,
        ..Schematic::default()
    };
    for (name, nets) in &design.groups {
        let nets = nets.iter().map(|n| letters::net(n)).collect();
        schematic.aliases.push((letters::net(name), nets));
    }
    schematic.frame = Some(frame(FrameLook { border: !framed, title: false, margin: 0 }));
    schematic.number_power();
    out.variables = values.into_iter().collect();
    out.schematic = Some(schematic);
    out.report = report;
    nets::check(&mut out, design, &keys);
    out
}

/// Gives the page its paper. Says if the file has drawn a frame of its own.
fn settle(page: &mut Page, sheet: &Sheet, design: &Design, symbols: &[Symbol]) -> bool {
    let size = paper(&design.paper);
    // Our smallest and largest pages say how large a frame can be if the paper is not known.
    let framed = sheet.items.iter().any(|i| {
        let space = Rect::of(i.pieces.iter().flat_map(|p| &p.corners).map(|c| c.at));
        let (w, h) = space.size();
        let paper = size.unwrap_or(pt(10_000, 7_000));
        !i.pieces.is_empty()
            && w >= i64::from(paper.x) * 8 / 10
            && h >= i64::from(paper.y) * 8 / 10
    });
    let space = page.bounds(symbols);
    let Some(size) = size else {
        page.fit(space, framed);
        return framed;
    };
    let size = pt(length(size.x), length(size.y));
    let paper = Rect::of([pt(0, -size.y), pt(size.x, 0)]);
    // Texts are never measured quite as the other program does.
    let edge = paper.grown(length(200));
    if space.is_empty() || (edge.contains(space.min) && edge.contains(space.max)) {
        // Wires stay on their grid.
        let grid = length(100);
        page.shift(pt(0, (size.y + grid / 2) / grid * grid));
        let round = |v: i32| (v + 50) / 100 * 100;
        page.size = pt(round(size.x), round(size.y));
    } else {
        page.fit(space, framed);
    }
    framed
}

struct Drawer<'a, 'b> {
    design: &'a Design,
    sheet: &'a Sheet,
    shelf: &'b Shelf,
    to: Builder<'b>,
    values: &'b mut BTreeMap<String, String>,
    wires: BTreeMap<&'a str, Vec<Wire>>,
    /// Those of the parts, in their order.
    keys: Vec<Option<String>>,
}

impl Drawer<'_, '_> {
    fn draw(&mut self) {
        self.parts();
        self.links();
        self.lines();
        self.names();
        self.graphics();
        let title = self.to.title;
        for p in &self.sheet.pictures {
            let (a, b) = (place(p.from), place(p.to));
            let at = pt(a.x.min(b.x), a.y.min(b.y));
            let size = ((a.x - b.x).abs(), (a.y - b.y).abs());
            if p.data.is_empty() || size.0 == 0 || size.1 == 0 {
                let text = word!("Things of other programs in the drawing, such as pictures, without a preview that can be read");
                self.to.report.item(Level::Lost, text, title);
            } else {
                self.to.image(at, size, &p.data, false);
            }
        }
    }

    fn parts(&mut self) {
        for p in &self.sheet.parts {
            let kind = self.design.types.get(&p.kind);
            let found = kind.zip(self.shelf.parts.get(&p.kind)).zip(self.design.unit(p));
            let Some(((kind, index), unit)) = found else {
                let text = word!("Parts whose type is not in the file");
                self.to.report.item(Level::Lost, text, format!("{} ({})", p.name, p.kind));
                self.keys.push(None);
                continue;
            };
            let fields = self.fields(p, kind);
            let styles = self.to.symbols[*index].styles.len();
            let placed = Placed {
                symbol: *index,
                unit,
                style: if styles > 0 { p.variant.min(styles - 1) as u32 + 1 } else { 1 },
                at: place(p.stand.at),
                turn: p.stand.turn_here(),
            };
            let key = self.to.add(&p.name, placed, fields).key.clone();
            self.keys.push(Some(key));
        }
    }

    fn fields(&self, p: &Part, kind: &Type) -> Vec<Field> {
        let label = |key: &str| p.labels.iter().find(|l| l.name.eq_ignore_ascii_case(key));
        let field = |name: &str, value: &str, key: &str, bit: i32| {
            let label = label(key);
            let look = label.map(|l| l.look.clone()).unwrap_or_default();
            let (vertical, style) = style(&look, p.stand);
            Field {
                name: name.to_owned(),
                value: value.to_owned(),
                at: place(p.stand.apply(look.at)),
                vertical,
                style,
                hidden: label.is_none_or(|l| l.hidden) || p.hidden & bit != 0,
                show_name: false,
            }
        };
        let values = || {
            let own = |name: &str| p.values.iter().any(|v| v.0.eq_ignore_ascii_case(name));
            p.values.iter().chain(kind.values.iter().filter(move |v| !own(&v.0)))
        };
        let get = |name: &str| {
            let found = values().find(|v| v.0.eq_ignore_ascii_case(name) && !v.1.trim().is_empty());
            found.map(|v| (v.0.as_str(), v.1.trim()))
        };
        let value = get("Value");
        let reference = field("Reference", p.reference(kind), "REF-DES", hide::REFERENCE);
        let of_type = |name: &str| field(name, &plain(&kind.name), "PART-TYPE", hide::TYPE);
        let footprint = get("PCB DECAL").map_or("", |v| v.1);
        let mut out = vec![
            if reference.value.is_empty() { Field { value: "?".to_owned(), ..reference } } else { reference },
            value.map_or_else(|| of_type("Value"), |(name, v)| field("Value", &plain(v), name, 0)),
            field("Footprint", footprint, "PCB DECAL", 0),
            field("Datasheet", get("Datasheet").map_or("", |v| v.1), "Datasheet", 0),
            field("Description", &plain(get("Description").map_or("", |v| v.1)), "Description", 0),
        ];
        out.push(match value {
            Some(_) => of_type("Part Type"),
            None => Field { hidden: true, ..of_type("Part Type") },
        });
        for (name, v) in values() {
            let known = |f: &Field| f.name.eq_ignore_ascii_case(name);
            if name != "PCB DECAL" && !v.is_empty() && !name.is_empty() && !out.iter().any(known) {
                out.push(field(name, &plain(v), name, 0));
            }
        }
        out
    }

    fn links(&mut self) {
        for l in &self.sheet.links {
            let LinkKind::Sign(kind, index) = &l.kind else { continue };
            let name = letters::net(&l.net);
            let at = place(l.stand.at);
            if let Some(symbol) = self.shelf.supplies.get(&(kind.clone(), *index)) {
                let field = |name: &str, value: &str| Field {
                    name: name.to_owned(),
                    value: value.to_owned(),
                    at,
                    hidden: true,
                    ..Field::default()
                };
                let shown = self.sheet.names.iter().find(|n| n.beside == l.key);
                let mut value = field("Value", &name);
                if let Some(n) = shown {
                    let (vertical, style) = style(&n.look, l.stand);
                    let own = place(l.stand.apply(n.look.at));
                    value = Field { at: own, vertical, style, hidden: false, ..value };
                }
                let fields = vec![field("Reference", "#PWR"), value];
                let placed = Placed { symbol: *symbol, unit: 1, style: 1, at, turn: l.stand.turn_here() };
                self.to.add(&l.key, placed, fields);
                continue;
            }
            let variant = self.design.sign(kind, *index);
            let direction = match variant.and_then(|v| v.kind) {
                Some('S') => Direction::Input,
                Some('L') => Direction::Output,
                Some('T') => Direction::TriState,
                _ => Direction::Bidirectional,
            };
            let drawing = variant.and_then(|v| self.design.drawings.get(&v.drawing));
            let port = Port {
                kind: LabelKind::Global,
                name,
                at,
                way: self.way(l, drawing),
                direction,
                style: self.name_style(&l.key),
            };
            self.to.port(&port);
        }
    }

    /// Where a sign goes from the end of its wire.
    fn way(&self, l: &Link, drawing: Option<&Drawing>) -> Way {
        let corners = drawing.iter().flat_map(|d| &d.pieces).flat_map(|p| &p.corners);
        let space = Rect::of(corners.map(|c| l.stand.turn(c.at)));
        let middle = space.min.vec() + space.max.vec();
        if !space.is_empty() && middle.length() > 20.0 {
            return Way::of(place(middle.round()));
        }
        // Away from the wire.
        let ways = self.sheet.nets.iter().filter(|n| n.name == l.net).flat_map(|n| &n.ways);
        let next = ways.filter_map(|w| match &w.corners[..] {
            [a, b, ..] if *a == l.stand.at => Some(*b),
            [.., b, a] if *a == l.stand.at => Some(*b),
            _ => None,
        });
        next.map(|p| Way::of(place(l.stand.at - p))).next().unwrap_or_default()
    }

    fn name_style(&self, beside: &str) -> TextStyle {
        let own = self.sheet.names.iter().find(|n| n.beside == beside);
        let look = own.map(|n| n.look.clone()).unwrap_or_default();
        let (_, style) = style(&look, Stand::default());
        TextStyle { size: style.size, ..TextStyle::default() }
    }

    fn lines(&mut self) {
        const STEP: i32 = 100;
        let mut all = Vec::new();
        for b in &self.sheet.buses {
            let corners: Vec<Pt> = b.corners.iter().map(|p| self.to.snap(place(*p))).collect();
            all.extend(segments(&corners, true, Pen::default()));
        }
        let buses = all.clone();
        for net in &self.sheet.nets {
            for way in &net.ways {
                let mut corners: Vec<Pt> = way.corners.iter().map(|p| place(*p)).collect();
                // A short slanted line leads out of a bus.
                for (end, first) in [(&way.ends[0], true), (&way.ends[1], false)] {
                    let link = self.sheet.links.iter().find(|l| l.key == *end);
                    if !link.is_some_and(|l| matches!(l.kind, LinkKind::Bus(_))) {
                        continue;
                    }
                    if !first {
                        corners.reverse();
                    }
                    if let [end, next, ..] = corners[..] {
                        let d = next - end;
                        let far = d.x.abs().max(d.y.abs());
                        let by = length(STEP).min(far / 2);
                        let start = end + Way::of(d).point(by);
                        let aside = Way::of(d).left();
                        let ends = [aside, aside.back()].map(|w| end + w.point(by));
                        let on = |p: &Pt| buses.iter().any(|b| touches(b, *p));
                        if let Some(to) = ends.into_iter().find(on)
                            && (d.x == 0 || d.y == 0)
                        {
                            let entry = Wire { from: start, to, bus: false, pen: Pen::default() };
                            self.to.page.entries.push(entry);
                            corners[0] = start;
                        } else if on(&end) && d.x.abs() == d.y.abs() {
                            // It is slanted already.
                            let to = end + pt(d.x.signum() * by, d.y.signum() * by);
                            let entry = Wire { from: to, to: end, bus: false, pen: Pen::default() };
                            self.to.page.entries.push(entry);
                            corners[0] = to;
                        }
                    }
                    if !first {
                        corners.reverse();
                    }
                }
                let corners: Vec<Pt> = corners.into_iter().map(|p| self.to.snap(p)).collect();
                let own: Vec<Wire> = segments(&corners, false, Pen::default()).collect();
                self.wires.entry(&net.name).or_default().extend(&own);
                all.extend(own);
            }
        }
        let dots: Vec<Pt> = self.sheet.dots.iter().map(|d| place(d.1)).collect();
        self.to.join(all, &dots);
    }

    fn names(&mut self) {
        let mut shown = Vec::new();
        for n in &self.sheet.names {
            let link = self.sheet.links.iter().find(|l| l.key == n.beside);
            if link.is_some_and(|l| matches!(l.kind, LinkKind::Sign(..))) {
                continue;
            }
            let base = link.map(|l| l.stand).or_else(|| {
                let dot = self.sheet.dots.iter().find(|d| d.0 == n.beside);
                let pin = || self.design.find_pin(self.sheet, &n.beside);
                dot.map(|d| d.1).or_else(|| pin().map(|(p, t)| p.stand.apply(t.stand.at))).map(
                    |at| Stand { at, ..Stand::default() },
                )
            });
            let Some(base) = base else { continue };
            let text = place(base.at + n.look.at);
            // The wire it is written beside.
            let own = self.wires.get(n.net.as_str()).into_iter().flatten();
            let near = own.map(|w| {
                let inside = |v: i32, a: i32, b: i32| v.clamp(a.min(b), a.max(b));
                pt(inside(text.x, w.from.x, w.to.x), inside(text.y, w.from.y, w.to.y))
            });
            let near = near.min_by_key(|p| p.distance_sq(text));
            let Some(at) = near.filter(|p| p.distance(text) < f64::from(length(400))) else {
                continue;
            };
            let on = self.wires[n.net.as_str()].iter().find(|w| touches(w, at));
            let Some(on) = on.filter(|w| w.from.x == w.to.x || w.from.y == w.to.y) else {
                continue;
            };
            let way = if on.from.x == on.to.x { Way::Up } else { Way::Right };
            shown.push(Sign {
                kind: LabelKind::Local,
                name: letters::net(&n.net),
                at,
                way,
                direction: Direction::Bidirectional,
                style: self.name_style(&n.beside),
            });
        }
        for b in &self.sheet.buses {
            let name = letters::net(&b.name);
            let is_group = self.design.groups.contains_key(&b.name);
            let name = if is_group { format!("{{{name}}}") } else { range(&name) };
            let [a, c, ..] = b.corners[..] else { continue };
            shown.push(Sign {
                kind: LabelKind::Local,
                name,
                at: place(a),
                way: Way::of(place(c - a)),
                direction: Direction::Bidirectional,
                style: TextStyle::default(),
            });
        }
        self.to.name(shown);
        let mut named: BTreeMap<&str, (bool, Vec<Wire>)> = BTreeMap::new();
        for net in &self.sheet.nets {
            let wires = self.wires.get(net.name.as_str()).cloned().unwrap_or_default();
            named.insert(&net.name, (net.made_up, wires));
        }
        let of_sheets = |name: &str| {
            let has = |s: &&Sheet| s.nets.iter().any(|n| n.name == name);
            self.design.sheets.iter().filter(has).count()
        };
        let (unseen, all): (Vec<_>, Vec<_>) = named
            .into_iter()
            .map(|(name, (made_up, wires))| {
                let seen = !made_up || of_sheets(name) > 1;
                (seen, (letters::net(name), wires))
            })
            .partition(|n| n.0);
        let own = |all: Vec<(bool, (String, Vec<Wire>))>| all.into_iter().map(|n| n.1).collect();
        let unseen: Vec<(String, Vec<Wire>)> = own(unseen);
        self.to.name_unseen(unseen);
        let all: Vec<(String, Vec<Wire>)> = own(all);
        self.to.hold_together(&all);
    }

    fn graphics(&mut self) {
        for t in &self.sheet.texts {
            self.text(t, Pt::default());
        }
        for i in &self.sheet.items {
            for p in &i.pieces {
                let own = figures(p, &|p| place(i.at + p), false);
                self.to.page.figures.extend(own);
            }
            for t in &i.texts {
                self.text(t, i.at);
            }
        }
    }

    fn text(&mut self, t: &Text, from: Pt) {
        let text = match t.is_field {
            true => self.field(t.text.trim()),
            false => plain(t.text.trim_end()),
        };
        if text.trim().is_empty() {
            return;
        }
        let (vertical, style) = style(&t.look, Stand::default());
        let at = place(from + t.look.at);
        self.to.page.texts.push(to::Text { text, at, vertical, style });
    }

    /// A text that shows a value of the design.
    fn field(&mut self, name: &str) -> String {
        let usual = match name.to_lowercase().as_str() {
            "sheet number" => "#",
            "number of sheets" => "##",
            "sheet name" => "SHEETNAME",
            "sheet size" => "PAPER",
            "file name" => "FILENAME",
            "title" => "TITLE",
            "revision" => "REVISION",
            "company name" => "COMPANY",
            "drawn date" => "ISSUE_DATE",
            _ => "",
        };
        if !usual.is_empty() {
            // Without a value of their own, texts on a sheet would show the name.
            let own = match usual {
                "PAPER" => Some(self.design.paper.as_str()),
                "TITLE" | "REVISION" | "COMPANY" | "ISSUE_DATE" => Some(self.design.field(name)).filter(|v| v.is_empty()),
                _ => None,
            };
            if let Some(own) = own {
                self.values.insert(usual.to_owned(), own.to_owned());
            }
            return format!("${{{usual}}}");
        }
        if !self.design.fields.iter().any(|f| f.0.eq_ignore_ascii_case(name)) {
            return plain(name);
        }
        let value = self.design.field(name);
        self.values.insert(name.to_uppercase(), value.to_owned());
        format!("${{{}}}", name.to_uppercase())
    }
}

/// `D[0:7]` is `D[0..7]` here.
fn range(name: &str) -> String {
    match name.split_once('[') {
        Some((base, rest)) if !rest.contains("..") => {
            format!("{base}[{}", rest.replacen([':', '-'], "..", 1))
        }
        _ => name.to_owned(),
    }
}
