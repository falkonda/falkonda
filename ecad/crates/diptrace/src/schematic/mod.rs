//! Turns a schematic of DipTrace into one of ours.

mod drawing;
mod marks;
mod nets;
mod shelf;
mod sheet;

pub use drawing::Drawing;

use crate::PROGRAM;
use crate::binary::bytes::Row;
use crate::binary::schematic::{Net, Part, Schematic as File};
use crate::board::parts::field_name;
use crate::design::{barred, net_names, nm};
use crate::pattern::Letters;
use drawing::{figures, here, raws, step};
use ecad_geom::{Color, Nm, Pt, Rect, pt};
use ecad_import::letters::plain;
use ecad_import::lines::{segments, touches};
use ecad_import::schematic::{
    Direction, Field, Label, LabelKind, Paint, Pen, Schematic, TextStyle, Way, Wire,
};
use ecad_import::{
    Builder, FrameLook, Import, Level, PageNames, Placed, Port, Report, Severity, file_name, frame,
    labels,
};
use marks::Shown;
use shelf::Shelf;
use std::collections::BTreeMap;

/// What the end of a wire is at: a bus.
const BUS: i64 = 3;

/// The names of nets beside buses and pins, in points.
const NAMES: f64 = 5.0;

/// A schematic. Its footprints come along, as they are in the file.
pub fn convert(name: &str, file: &File) -> Import {
    let mut report = Report::default();
    let shelf = Shelf::new(file, &mut report);
    let names = net_names(file.nets.iter().map(|n| n.row.text(8)));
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
        let mut d = Drawer { file, sheet: i as i64, names: &names, shelf: &shelf, to, keys: &mut keys };
        d.draw();
        let mut page = d.to.page;
        sheet::settle(&mut page, file.pages.get(i).map(|p| &p.row), &shelf.symbols.all);
        page.name = title;
        page.number = (i + 1).to_string();
        pages.push(page);
    }
    labels::spread(&mut pages, &shelf.symbols.all);
    pages.iter_mut().for_each(|p| labels::move_to_ends(p, &shelf.symbols.all));
    let mut out = Import { name: name.to_owned(), source: PROGRAM.to_owned(), ..Import::default() };
    let text = "DipTrace does not tell pins that give power from those that take it, so the check for power inputs without a supply is off";
    report.add(Level::Info, text);
    out.schematic_severities.push(("power_pin_not_driven".to_owned(), Severity::Ignore));
    let mut schematic = Schematic {
        tops: (0..pages.len()).collect(),
        pages,
        symbols: shelf.symbols.all,
        ..Schematic::default()
    };
    for b in &file.buses {
        let nets = b.nets.iter().filter_map(|n| names.get(usize::try_from(n.int(0)).ok()?).cloned());
        schematic.aliases.push((bus_name(b.row.text(7)), nets.collect()));
    }
    schematic.frame = Some(frame(FrameLook { border: false, title: false, margin: 0 }));
    schematic.number_power();
    said(file, &mut report);
    out.schematic = Some(schematic);
    out.report = report;
    nets::check(&mut out, file, &names, &keys);
    out
}

/// What the file holds that has no place here.
fn said(file: &File, report: &mut Report) {
    for p in &file.parts {
        if !p.spice.is_empty() || !p.sheet_of_data.text(0).trim().is_empty() {
            let text = "Simulation models of parts are not taken over";
            report.item(Level::Lost, text, p.row.text(14));
        }
        if p.row.int(22) == shelf::BLOCK {
            let text = "Blocks that stand for a sheet are parts here, and are not joined with their sheet";
            report.item(Level::Lost, text, p.row.text(14));
        }
    }
    for c in &file.classes {
        let own = [2, 3].into_iter().any(|i| c.int(i) > 0);
        if own {
            let text = "Net classes of a schematic. The board has its own, which come along with it";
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
    to: Builder<'b>,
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
        let i = usize::try_from(i).ok()?;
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
            let fields = if is_sign { self.sign_fields(p, at) } else { fields(self.file, p, at) };
            let placed = Placed { symbol: stand.symbol, unit: stand.unit, style: 1, at, turn: stand.turn };
            let part = self.to.add(if name.is_empty() { "part" } else { name }, placed, fields);
            // A part without a pattern is on no board.
            let has_pattern = p.pattern.pads.iter().any(|p| p.row.int(6) > 0 || p.row.int(7) > 0)
                || !p.pattern.name.text(0).trim().is_empty();
            part.not_on_board = !is_sign && !has_pattern && p.row.int(22) != shelf::POWER;
            part.not_in_bom = p.row.int(22) >= shelf::PORT;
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
                let text = "Signs that show another name than that of their net show the net now";
                self.to.report.item(Level::Changed, text, format!("{shown}: {}", fields[1].value));
            }
            mark.show(&mut fields[1], at, &shelf::drawing(p), (p.row.int(11), p.row.int(12)));
        }
        fields
    }

    /// The wires of each net that are drawn.
    fn lines(&mut self) -> BTreeMap<usize, Vec<Wire>> {
        let mut all = Vec::new();
        for (_, points) in self.file.buses.iter().flat_map(|b| &b.wires).filter(|w| w.0.int(6) == self.sheet) {
            let corners: Vec<Pt> = raws(points).into_iter().map(|p| self.to.snap(here(p))).collect();
            all.extend(segments(&corners, true, Pen::default()));
        }
        let buses = all.clone();
        let mut out = Vec::new();
        let mut nets: BTreeMap<usize, Vec<Wire>> = BTreeMap::new();
        for (i, net) in self.file.nets.iter().enumerate() {
            for (row, points) in net.wires.iter().filter(|w| w.0.int(6) == self.sheet) {
                let mut corners: Vec<Pt> = raws(points).into_iter().map(|p| self.to.snap(here(p))).collect();
                for (end, first) in [(7, true), (8, false)] {
                    if row.int(end) != BUS {
                        continue;
                    }
                    if !first {
                        corners.reverse();
                    }
                    out.extend(lead_out(&mut corners, &buses).map(|(w, at, way)| (w, label(self.names[i].clone(), at, way))));
                    if !first {
                        corners.reverse();
                    }
                }
                let own: Vec<Wire> = segments(&corners, false, Pen::default()).collect();
                nets.entry(i).or_default().extend(&own);
                all.extend(own);
            }
        }
        for (entry, label) in out {
            self.to.page.entries.push(entry);
            self.to.page.labels.push(label);
        }
        self.to.join(all, &[]);
        nets
    }

    fn names(&mut self, wires: BTreeMap<usize, Vec<Wire>>) {
        let mut shown = Vec::new();
        // Labels at buses were put there before the wires were joined.
        shown.append(&mut self.to.page.labels);
        for (row, points, more) in self.file.shapes.iter().filter(|s| s.0.int(9) == self.sheet) {
            let (Some(net), [a, b]) = (usize::try_from(more.int(0)).ok(), &raws(points)[..]) else { continue };
            let (Some(own), true) = (wires.get(&net), row.int(3) == 10) else { continue };
            let (a, b) = (here(*a), here(*b));
            let upright = (b.y - a.y).abs() > (b.x - a.x).abs() && row.text(13).chars().count() > 1;
            let from = if upright { pt((a.x + b.x) / 2, a.y.max(b.y)) } else { pt(a.x.min(b.x), (a.y + b.y) / 2) };
            let near = |w: &Wire| {
                let inside = |v: i32, a: i32, b: i32| v.clamp(a.min(b), a.max(b));
                pt(inside(from.x, w.from.x, w.to.x), inside(from.y, w.from.y, w.to.y))
            };
            let at = own.iter().map(near).min_by_key(|p| p.distance_sq(from));
            let Some(at) = at else { continue };
            shown.push(label(self.names[net].clone(), at, if upright { Way::Up } else { Way::Right }));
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
        let mut unseen = Vec::new();
        let mut whole = Vec::new();
        for (i, name) in self.names.iter().enumerate() {
            let own = wires.get(&i).cloned().unwrap_or_default();
            let open = self.unreached(i, &own);
            let sheets = self.file.nets[i].pins.iter().filter_map(|p| self.part(p.int(0))).map(|p| p.row.int(5));
            let is_elsewhere = sheets.into_iter().any(|s| s != self.sheet);
            let list = if !open.is_empty() || is_elsewhere { &mut unseen } else { &mut whole };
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

    fn part(&self, i: i64) -> Option<&'a Part> {
        self.file.parts.get(usize::try_from(i).ok()?)
    }

    /// The pins of a net on this page that no wire leads to, although the net has more pins.
    fn unreached(&self, net: usize, wires: &[Wire]) -> Vec<(Pt, Way)> {
        let net = &self.file.nets[net];
        if net.pins.len() < 2 {
            return Vec::new();
        }
        let mut out: Vec<(Pt, Way)> = Vec::new();
        for p in &net.pins {
            let Some(part) = self.part(p.int(0)).filter(|p| p.row.int(5) == self.sheet && !shelf::is_sign(p)) else { continue };
            let Some(pin) = usize::try_from(p.int(1)).ok().and_then(|i| part.pins.get(i)) else { continue };
            let own = Drawing::of_part(std::slice::from_ref(pin), &[]);
            let at = here(pt_of(&part.row, 9) + own.pins[0].end());
            let near = |w: &Wire| [w.from, w.to].iter().any(|e| (e.x - at.x).abs() + (e.y - at.y).abs() <= 1_000) || touches(w, at);
            if !wires.iter().any(near) && !out.iter().any(|o| o.0 == at) {
                let way = [Way::Left, Way::Up, Way::Right, Way::Down][own.pins[0].way.rem_euclid(4) as usize];
                out.push((at, way));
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
                10 => {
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
                    let text = "Pictures, which the file only names";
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
fn fields(file: &File, p: &Part, at: Pt) -> Vec<Field> {
    let hidden = |name: &str, value: String| Field {
        name: name.to_owned(),
        value,
        at,
        hidden: true,
        ..Field::default()
    };
    let (name, value) = (p.row.text(13).trim(), p.row.text(15).trim());
    let reference = p.row.text(14).trim();
    let pattern = file_name(p.pattern.name.text(0).trim());
    let mut out = vec![
        hidden("Reference", if reference.is_empty() { "?" } else { reference }.to_owned()),
        hidden("Value", plain(if value.is_empty() { name } else { value })),
        hidden("Footprint", pattern),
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
