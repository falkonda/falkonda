//! Turns a schematic of DipTrace into one of ours.

pub mod drawing;
mod marks;
mod nets;
pub mod shelf;
mod sheet;

pub use drawing::Drawing;

use ecad_say::word;
use crate::PROGRAM;
use crate::binary::bytes::Row;
use crate::binary::schematic::{Net, Part, Schematic as File};
use crate::library::Footprints;
use crate::rows::{self, field_name};
use crate::design::{barred, nm};
use crate::pattern::Letters;
use drawing::{figures, here, raws, step};
use ecad_geom::{Color, Nm, Pt, Rect, pt};
use ecad_import::apart::{Segment, keep_apart};
use ecad_import::letters::plain;
use ecad_import::lines::{segments, touches};
use ecad_import::schematic::{
    Direction, Field, Label, LabelKind, Page, Paint, Pen, Schematic, Symbol, TextStyle, Way, Wire,
};
use ecad_import::{
    Builder, FrameLook, Import, Level, PageNames, Placed, Port, Report, Severity, file_name, frame,
    labels,
};
use marks::Shown;
use shelf::Shelf;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What the end of a wire is at: a bus.
const BUS: i64 = 3;

/// The kind of drawings that are texts.
const TEXT: i64 = 10;

/// The names of nets beside buses and pins, in points.
const NAMES: f64 = 5.0;

/// A schematic. Its footprints come along, as they are in the file.
pub fn convert(name: &str, file: &File) -> Import {
    let mut report = Report::default();
    let shelf = Shelf::new(file, &mut report);
    let names = nets::names(file, &mut report);
    let nets: HashMap<i64, usize> = file.nets.iter().enumerate().map(|(i, n)| (n.row.int(6), i)).collect();
    let mut footprints = Footprints::default();
    let links: Vec<String> = file.parts.iter().map(|p| link(name, p, &mut footprints)).collect();
    let mut titles = PageNames::default();
    let (mut pages, mut keys) = (Vec::new(), vec![None; file.parts.len()]);
    let count = file.pages.len().max(1);
    for i in 0..count {
        let title = match file.sheets.get(i).map_or("", |s| s.text(0)).trim() {
            _ if count == 1 => plain(name),
            "" => format!("Sheet {}", i + 1),
            name => name.to_owned(),
        };
        let title = titles.take(&title);
        let to = Builder::new(&title, &shelf.symbols.all, &mut report);
        let mut d = Drawer { file, sheet: i as i64, names: &names, nets: &nets, shelf: &shelf, links: &links, to, keys: &mut keys };
        d.draw();
        let mut page = d.to.page;
        sheet::settle(&mut page, file.pages.get(i).map(|p| &p.row), &shelf.symbols.all);
        page.name = title;
        page.number = (i + 1).to_string();
        pages.push(page);
    }
    spread(file, &names, &mut pages, &shelf.symbols.all);
    pages.iter_mut().for_each(|p| labels::move_to_ends(p, &shelf.symbols.all));
    let mut out = Import { name: name.to_owned(), source: PROGRAM.to_owned(), ..Import::default() };
    let text = word!("DipTrace does not tell pins that give power from those that take it, so the check for power inputs without a supply is off");
    report.add(Level::Info, text);
    out.schematic_severities.push(("power_pin_not_driven".to_owned(), Severity::Ignore));
    let mut schematic = Schematic {
        tops: (0..pages.len()).collect(),
        pages,
        symbols: shelf.symbols.all,
        ..Schematic::default()
    };
    for b in &file.buses {
        let nets = b.nets.iter().filter_map(|n| names.get(*nets.get(&n.int(0))?).cloned());
        schematic.aliases.push((bus_name(b.row.text(7)), nets.collect()));
    }
    schematic.frame = Some(frame(FrameLook { border: false, title: false, margin: 0 }));
    schematic.number_power();
    schematic.settle_grid();
    said(file, &mut report);
    if !footprints.board.footprints.is_empty() {
        footprints.board.footprints.iter_mut().for_each(|f| f.library = name.to_owned());
        report.append(footprints.report);
        out.footprints = Some(footprints.board);
    }
    out.schematic = Some(schematic);
    out.report = report;
    nets::check(&mut out, file, &names, &keys);
    out
}

/// Names that are on several sheets connect them. A net that a bus brings to all of its sheets needs
/// no more than its plain name at the bus.
fn spread(file: &File, names: &[String], pages: &mut [Page], symbols: &[Symbol]) {
    let mut sheets: HashMap<i64, BTreeSet<i64>> = HashMap::new();
    for p in &file.parts {
        for q in &p.pins {
            sheets.entry(q.int(4)).or_default().insert(p.row.int(5));
        }
    }
    let mut users: BTreeMap<&str, usize> = BTreeMap::new();
    let mut fixed: BTreeSet<&str> = BTreeSet::new();
    for page in pages.iter() {
        let own: BTreeSet<&str> = page.labels.iter().map(|l| l.name.as_str()).collect();
        own.into_iter().for_each(|n| *users.entry(n).or_default() += 1);
        let global = page.labels.iter().filter(|l| l.kind == LabelKind::Global);
        fixed.extend(global.map(|l| l.name.as_str()));
    }
    let mut shared: HashSet<String> =
        users.into_iter().filter(|(_, n)| *n > 1).map(|(n, _)| n.to_owned()).collect();
    for (net, name) in file.nets.iter().zip(names).filter(|(_, n)| !fixed.contains(n.as_str())) {
        let mut by_bus: HashMap<i64, BTreeSet<i64>> = HashMap::new();
        for (w, _) in &net.wires {
            for (end, bus) in [(7, 4), (8, 5)] {
                if w.int(end) == BUS {
                    by_bus.entry(w.int(bus)).or_default().insert(w.int(6));
                }
            }
        }
        let own = sheets.get(&net.row.int(6));
        if own.is_some_and(|own| by_bus.values().any(|on| own.is_subset(on))) {
            shared.remove(name);
        }
    }
    pages.iter_mut().for_each(|p| labels::raise(p, symbols, &shared, LabelKind::Global));
}

/// The footprint of a part, which comes along.
fn link(library: &str, p: &Part, all: &mut Footprints) -> String {
    let mut pattern = rows::pattern(&p.pattern);
    if pattern.pads.is_empty() {
        return file_name(&pattern.name);
    }
    if pattern.name.is_empty() {
        pattern.name = p.row.text(13).trim().to_owned();
    }
    pattern.prefix = p.row.text(16).trim().to_owned();
    // What belongs to the part and not to its footprint.
    pattern.fields.clear();
    format!("{library}:{}", all.add(&pattern))
}

/// What the file holds that has no place here.
fn said(file: &File, report: &mut Report) {
    for p in &file.parts {
        if !p.spice.is_empty() || !p.sheet_of_data.text(0).trim().is_empty() {
            let text = word!("Simulation models of parts are not taken over");
            report.item(Level::Lost, text, p.row.text(14));
        }
        if p.row.int(22) == shelf::BLOCK {
            let text = word!("Blocks that stand for a sheet are parts here, and are not joined with their sheet");
            report.item(Level::Lost, text, p.row.text(14));
        }
    }
    for c in &file.classes {
        let own = [2, 3].into_iter().any(|i| c.int(i) > 0);
        if own {
            let text = word!("Net classes of a schematic. The board has its own, which come along with it");
            report.item(Level::Lost, text, c.text(0));
        }
    }
}

/// A name for a group of nets, which can't have blanks or brackets.
fn bus_name(name: &str) -> String {
    let clean = |c: char| if c.is_whitespace() || "{}[]/\\".contains(c) { '_' } else { c };
    let name: String = name.trim().chars().map(clean).collect();
    if name.is_empty() { "Bus".to_owned() } else { name }
}

/// A color that can be read on white.
fn color(row: &Row, i: usize) -> Option<Color> {
    let Some(crate::binary::bytes::Value::Color(c)) = row.0.get(i) else { return None };
    let [_, r, g, b] = c.to_be_bytes();
    let light = 0.3 * f64::from(r) + 0.59 * f64::from(g) + 0.11 * f64::from(b);
    (*c != 0 && light < 200.0).then_some(Color([r, g, b, 255]))
}

struct Drawer<'a, 'b> {
    file: &'a File,
    sheet: i64,
    names: &'a [String],
    shelf: &'b Shelf,
    /// The footprint of each part.
    links: &'b [String],
    to: Builder<'b>,
    /// Where each net is in the list. The rest of the file calls it by a number.
    nets: &'b HashMap<i64, usize>,
    /// Those of the parts, once they are on a page.
    keys: &'b mut Vec<Option<(usize, String)>>,
}

impl<'a> Drawer<'a, '_> {
    fn draw(&mut self) {
        self.parts();
        let wires = self.lines();
        self.names(wires);
        self.graphics();
        sheet::draw(&mut self.to.page, self.file, self.sheet);
    }

    fn net(&self, i: i64) -> Option<(&'a Net, &'a str)> {
        let i = *self.nets.get(&i)?;
        Some((self.file.nets.get(i)?, self.names.get(i)?))
    }

    fn parts(&mut self) {
        for (i, p) in self.file.parts.iter().enumerate() {
            if p.row.int(5) != self.sheet {
                continue;
            }
            let stand = self.shelf.stands[i];
            let at = here(pt_of(&p.row, 9));
            let name = p.row.text(14).trim();
            let is_sign = shelf::is_sign(p);
            let fields = if is_sign { self.sign_fields(p, at) } else { fields(self.file, p, &self.links[i], at) };
            let placed = Placed { symbol: stand.symbol, unit: stand.unit, style: 1, at, turn: stand.turn };
            let part = self.to.add(if name.is_empty() { "part" } else { name }, placed, fields);
            let is_drawing = p.row.int(22) >= shelf::PORT;
            part.not_on_board = is_drawing;
            part.not_in_bom = is_drawing;
            self.keys[i] = Some((self.sheet as usize, part.key.clone()));
        }
    }

    /// A sign gives its net the name.
    fn sign_fields(&mut self, p: &Part, at: Pt) -> Vec<Field> {
        let of_net = p.pins.first().and_then(|q| self.net(q.int(4))).map(|n| n.1.to_owned());
        let shown = barred(p.row.text(13).trim());
        let value = of_net.clone().unwrap_or_else(|| shown.clone());
        let hidden = |name: &str, value: String| Field {
            name: name.to_owned(),
            value,
            at,
            hidden: true,
            ..Field::default()
        };
        let mut fields = vec![hidden("Reference", "#PWR".to_owned()), hidden("Value", value)];
        let [mark, _] = marks::marks(&self.file.settings, p);
        if mark.shown == Shown::Name && !shown.is_empty() {
            if of_net.is_some_and(|n| n != shown) {
                let text = word!("Signs that show another name than that of their net show the net now");
                self.to.report.item(Level::Changed, text, format!("{shown}: {}", fields[1].value));
            }
            mark.show(&mut fields[1], at, &shelf::drawing(p), (p.row.int(11), p.row.int(12)));
        }
        fields
    }

    /// The wires of each net that are drawn.
    fn lines(&mut self) -> BTreeMap<usize, Vec<Wire>> {
        let on_sheet = |w: &&(Row, Vec<Row>)| w.0.int(6) == self.sheet;
        let mut buses = Vec::new();
        for (_, points) in self.file.buses.iter().flat_map(|b| b.wires.iter().filter(on_sheet)) {
            let corners: Vec<Pt> = raws(points).into_iter().map(|p| self.to.snap(here(p))).collect();
            buses.extend(segments(&corners, true, Pen::default()));
        }
        let mut open = Vec::new();
        let mut own: Vec<Segment> =
            self.names.iter().map(|n| Segment { net: n.clone(), ..Segment::default() }).collect();
        for p in self.file.parts.iter().filter(|p| p.row.int(5) == self.sheet) {
            let ends = Drawing::of_part(&p.pins, &[]).pins.into_iter().map(|q| here(pt_of(&p.row, 9) + q.end()));
            for (q, at) in p.pins.iter().zip(ends) {
                let list = self.nets.get(&q.int(4)).and_then(|i| own.get_mut(*i));
                list.map_or(&mut open, |s| &mut s.pins).push(self.to.snap(at));
            }
        }
        for (i, net) in self.file.nets.iter().enumerate() {
            for (row, points) in net.wires.iter().filter(on_sheet) {
                let mut corners: Vec<Pt> = raws(points).into_iter().map(|p| self.to.snap(here(p))).collect();
                for (end, first) in [(7, true), (8, false)] {
                    if row.int(end) != BUS {
                        continue;
                    }
                    if !first {
                        corners.reverse();
                    }
                    if let Some((entry, at, way)) = lead_out(&mut corners, &buses) {
                        self.to.page.entries.push(entry);
                        self.to.page.labels.push(label(self.names[i].clone(), at, way));
                        own[i].pins.push(at);
                    }
                    if !first {
                        corners.reverse();
                    }
                }
                own[i].wires.extend(segments(&corners, false, Pen::default()));
            }
        }
        let places = self.to.page.places(&self.shelf.symbols.all);
        let changed = keep_apart(&mut own, &open, &places);
        let shorter = word!("Wires that end where something else is without being connected to it now end a little earlier, because here they would connect");
        let around = word!("Wires that ran over something without being connected to it now lead around it, because here they would connect");
        let touching = word!("Wires that touch something without being connected to it in the original, but are here. Please move them apart");
        for (level, text, nets) in [
            (Level::Changed, shorter, changed.shorter),
            (Level::Changed, around, changed.around),
            (Level::Lost, touching, changed.touching),
        ] {
            nets.into_iter().for_each(|n| self.to.report.item(level, text, n));
        }
        let mut all = buses;
        all.extend(own.iter().flat_map(|s| &s.wires));
        self.to.join(all, &[]);
        own.into_iter().enumerate().filter(|(_, s)| !s.wires.is_empty()).map(|(i, s)| (i, s.wires)).collect()
    }

    fn names(&mut self, wires: BTreeMap<usize, Vec<Wire>>) {
        let mut shown = Vec::new();
        // Labels at buses were put there before the wires were joined.
        shown.append(&mut self.to.page.labels);
        for (row, points, more) in self.file.shapes.iter().filter(|s| s.0.int(9) == self.sheet) {
            let (Some(net), [a, b]) = (self.nets.get(&more.int(0)), &raws(points)[..]) else { continue };
            let (Some(own), true) = (wires.get(net), row.int(3) == TEXT) else { continue };
            let (a, b) = (here(*a), here(*b));
            let upright = (b.y - a.y).abs() > (b.x - a.x).abs() && row.text(13).chars().count() > 1;
            let from = if upright { pt((a.x + b.x) / 2, a.y.max(b.y)) } else { pt(a.x.min(b.x), (a.y + b.y) / 2) };
            let near = |w: &Wire| {
                let inside = |v: i32, a: i32, b: i32| v.clamp(a.min(b), a.max(b));
                pt(inside(from.x, w.from.x, w.to.x), inside(from.y, w.from.y, w.to.y))
            };
            let at = own.iter().map(near).min_by_key(|p| p.distance_sq(from));
            let Some(at) = at else { continue };
            shown.push(label(self.names[*net].clone(), at, if upright { Way::Up } else { Way::Right }));
        }
        for b in &self.file.buses {
            let name = format!("{{{}}}", bus_name(b.row.text(7)));
            let own = b.wires.iter().filter(|w| w.0.int(6) == self.sheet);
            for (_, points) in own {
                let [a, c, ..] = raws(points)[..] else { continue };
                if a != c {
                    let (a, c) = (here(a), here(c));
                    shown.push(label(name.clone(), self.to.snap(a), Way::of(c - a)));
                }
            }
        }
        self.to.name(shown);
        let mut pins: Vec<Vec<(usize, usize)>> = vec![Vec::new(); self.names.len()];
        for (i, p) in self.file.parts.iter().enumerate() {
            for (k, q) in p.pins.iter().enumerate() {
                if let Some(net) = self.nets.get(&q.int(4)) {
                    pins[*net].push((i, k));
                }
            }
        }
        let mut unseen = Vec::new();
        let mut whole = Vec::new();
        for (i, name) in self.names.iter().enumerate() {
            let own = wires.get(&i).cloned().unwrap_or_default();
            let open = self.unreached(&pins[i], &own);
            let is_elsewhere = pins[i].iter().any(|(p, _)| self.file.parts[*p].row.int(5) != self.sheet);
            // DipTrace calls them so by itself. Any other name was given by somebody.
            let is_plain = name.strip_prefix("Net ").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
            let list = if !open.is_empty() || is_elsewhere || !is_plain { &mut unseen } else { &mut whole };
            if !own.is_empty() {
                list.push((name.clone(), own));
            }
            for (at, way) in open {
                let style = TextStyle { ..label_style() };
                let direction = Direction::Bidirectional;
                self.to.port(&Port { kind: LabelKind::Global, name: name.clone(), at, way, direction, style });
            }
        }
        self.to.name_unseen(unseen);
        self.to.hold_together(&whole);
    }

    /// The pins of a net on this page that no wire leads to, although the net has more pins.
    fn unreached(&mut self, pins: &[(usize, usize)], wires: &[Wire]) -> Vec<(Pt, Way)> {
        let on_sheet = pins.iter().map(|(part, pin)| (&self.file.parts[*part], *pin));
        let on_sheet = on_sheet.filter(|(p, _)| p.row.int(5) == self.sheet).map(|(part, pin)| {
            let own = Drawing::of_part(&part.pins[pin..=pin], &[]);
            let at = self.to.snap(here(pt_of(&part.row, 9) + own.pins[0].end()));
            (at, own.pins[0].way(), shelf::is_sign(part))
        });
        let on_sheet: Vec<(Pt, Way, bool)> = on_sheet.collect();
        let Some(first) = on_sheet.first() else { return Vec::new() };
        // Pins that touch each other are connected without a wire.
        if on_sheet.len() == pins.len() && on_sheet.iter().all(|p| p.0 == first.0) {
            return Vec::new();
        }
        let mut out: Vec<(Pt, Way)> = Vec::new();
        for (at, way, _) in &on_sheet {
            let is_named = on_sheet.iter().any(|p| p.2 && p.0 == *at);
            if !is_named && !wires.iter().any(|w| touches(w, *at)) && !out.iter().any(|o| o.0 == *at) {
                out.push((*at, *way));
            }
        }
        out
    }

    fn graphics(&mut self) {
        for (row, points, more) in self.file.shapes.iter().filter(|s| s.0.int(9) == self.sheet) {
            let kind = row.int(3);
            let at: Vec<Pt> = raws(points).into_iter().map(here).collect();
            let text = row.text(13);
            match kind {
                TEXT => {
                    if more.int(0) >= 0 || more.int(1) >= 0 {
                        continue;
                    }
                    let [a, b] = at[..] else { continue };
                    if !text.trim().is_empty() {
                        let mut text = Letters::new(row.int(4) as f64).text(text, a, b, false);
                        text.style.color = color(row, 5);
                        self.to.page.texts.push(text);
                    }
                }
                11 => {
                    let text = word!("Pictures, which the file only names");
                    self.to.report.item(Level::Lost, text, row.text(13));
                }
                0..=9 => {
                    let pen = Pen { width: step(nm(row.int(8).max(0))), color: color(row, 5), ..Pen::default() };
                    self.to.page.figures.extend(figures(kind, &at, pen, Paint::Outline));
                }
                _ => self.to.unknown("drawing"),
            }
        }
        let open: Vec<Pt> = self.file.parts.iter().filter(|p| p.row.int(5) == self.sheet).flat_map(|p| {
            let marked = p.pins.iter().filter(|q| q.flag(10));
            let own = Drawing::of_part(&marked.cloned().collect::<Vec<Row>>(), &[]);
            let at = pt_of(&p.row, 9);
            own.pins.into_iter().map(move |q| here(at + q.end()))
        }).collect();
        self.to.leave_open(&open);
    }
}

/// A wire that begins at a bus leaves it with a short slanted line, and with its name.
fn lead_out(corners: &mut [Pt], buses: &[Wire]) -> Option<(Wire, Pt, Way)> {
    const LONG: Nm = 1_270_000;
    let [end, next, ..] = *corners else { return None };
    let d = next - end;
    if (d.x == 0) == (d.y == 0) {
        return None;
    }
    let way = Way::of(d);
    let by = LONG.min((d.x.abs() + d.y.abs()) / 2 / 100 * 100);
    let start = end + way.point(by);
    let sides = [way.left().back(), way.left()].map(|w| end + w.point(by));
    let on = |p: &Pt| buses.iter().any(|b| touches(b, *p));
    let to = sides.into_iter().find(on)?;
    corners[0] = start;
    Some((Wire { from: start, to, bus: false, pen: Pen::default() }, start, way))
}

fn pt_of(row: &Row, i: usize) -> Pt {
    raws(&[Row(row.0[i..i + 2].to_vec())])[0]
}

fn label_style() -> TextStyle {
    let high = step(Letters::new(NAMES).high);
    TextStyle { size: pt(high, high), ..TextStyle::default() }
}

fn label(name: String, at: Pt, way: Way) -> Label {
    let (kind, direction) = (LabelKind::Local, Direction::Bidirectional);
    Label { kind, name, at, way, direction, style: label_style() }
}

/// What is written beside a part and in its list.
fn fields(file: &File, p: &Part, link: &str, at: Pt) -> Vec<Field> {
    let hidden = |name: &str, value: String| Field {
        name: name.to_owned(),
        value,
        at,
        hidden: true,
        ..Field::default()
    };
    let (name, value) = (p.row.text(13).trim(), p.row.text(15).trim());
    let reference = p.row.text(14).trim();
    let mut out = vec![
        hidden("Reference", if reference.is_empty() { "?" } else { reference }.to_owned()),
        hidden("Value", plain(if value.is_empty() { name } else { value })),
        hidden("Footprint", link.to_owned()),
        hidden("Datasheet", p.sheet_of_data.text(1).trim().to_owned()),
        hidden("Description", String::new()),
    ];
    if !name.is_empty() && !value.is_empty() && name != value {
        out.push(hidden("Name", plain(name)));
    }
    for (i, f) in p.fields.iter().enumerate() {
        let (name, text) = (field_name(f.text(0), i), plain(f.text(1).trim()));
        match out.iter_mut().find(|o| o.name.eq_ignore_ascii_case(&name)) {
            Some(known) if known.value.is_empty() => known.value = text,
            Some(_) => {}
            None if text.is_empty() => {}
            None => out.push(hidden(&name, text)),
        }
    }
    let drawing = shelf::drawing(p);
    let size = (p.row.int(11), p.row.int(12));
    let has_name = out.iter().any(|f| f.name == "Name");
    for (i, mark) in marks::marks(&file.settings, p).iter().enumerate() {
        let field = match mark.shown {
            Shown::First if i == 0 => "Reference",
            Shown::First | Shown::Unknown => continue,
            Shown::Name if has_name => "Name",
            Shown::Name => "Value",
            Shown::Value if value.is_empty() => continue,
            Shown::Value => "Value",
        };
        if let Some(f) = out.iter_mut().find(|f| f.name == field) {
            mark.show(f, at, &drawing, size);
        }
    }
    out
}

/// Where the paper of a page is, around the middle of the drawing.
pub fn paper(row: &Row) -> Rect {
    let (w, h) = (nm(row.int(0)).max(10_000_000), nm(row.int(1)).max(10_000_000));
    Rect::of([pt(-w / 2, -h / 2), pt(w / 2, h / 2)])
}
