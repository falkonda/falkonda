//! Libraries: parts with their footprints, or footprints alone.

use ecad_say::word;
use crate::binary::library::{Part, Parts, Patterns};
use crate::pattern::{Pens, footprint};
use crate::schematic::drawing::{Drawing, has_sign, join};
use crate::schematic::shelf::{self, PORT};
use crate::{PROGRAM, design, rows};
use ecad_geom::{HAlign, VAlign, pt};
use ecad_import::board::{Board, Field, Footprint, LayerSet, Text};
use ecad_import::letters::plain;
use ecad_import::schematic as to;
use ecad_import::{Level, Library, Models, Report, file_name};
use std::collections::HashMap;

/// Half of the grid of schematics, 1.27 mm, in the unit of the file.
const GRID: i32 = 38_100;

fn empty() -> Library {
    Library { source: PROGRAM.to_owned(), ..Library::default() }
}

/// Footprints with the names that they have here.
#[derive(Default)]
pub struct Footprints {
    pub board: Board,
    pub report: Report,
    /// Where those of a name are.
    known: HashMap<String, Vec<usize>>,
}

impl Footprints {
    /// The name that a pattern has here. Those that are the same are there once.
    pub fn add(&mut self, p: &design::Pattern) -> String {
        let mut f = footprint(p, false, LayerSet::default(), Pens::default(), &mut self.report);
        marks(&mut f, p);
        let key = f.name.to_lowercase();
        let same = self.known.entry(key.clone()).or_default();
        let is_like = |i: &&usize| {
            let known = &self.board.footprints[**i];
            Footprint { name: f.name.clone(), ..known.clone() } == f
        };
        if let Some(i) = same.iter().find(is_like) {
            return self.board.footprints[*i].name.clone();
        }
        let index = self.board.footprints.len();
        same.push(index);
        if same.len() > 1 {
            let base = f.name.clone();
            let is_free = |n: &String| !self.known.contains_key(&n.to_lowercase());
            f.name = (2..).map(|i| format!("{base}_{i}")).find(is_free).unwrap_or(base);
            self.known.insert(f.name.to_lowercase(), Vec::new());
            let text = word!("Several footprints have the same name and are not the same, so some got another one");
            self.report.item(Level::Changed, text, f.name.as_str());
        }
        let name = f.name.clone();
        self.board.footprints.push(f);
        name
    }

    fn finish(self, out: &mut Library) {
        out.board = self.board;
        out.models = Models::default();
        out.report.append(self.report);
    }
}

/// The designator over the part, its name below it, and what else is known.
fn marks(f: &mut Footprint, p: &design::Pattern) {
    let prefix = if p.prefix.is_empty() { "REF" } else { &p.prefix };
    let mut all = vec![("Reference".to_owned(), format!("{prefix}**")), ("Value".to_owned(), f.name.clone())];
    all.push(("Pattern value".to_owned(), p.value.clone()));
    all.extend(p.fields.iter().cloned());
    for (name, text) in all {
        let text = plain(text.trim());
        if !text.is_empty() && !f.fields.iter().any(|f| f.name.eq_ignore_ascii_case(&name)) {
            f.fields.push(Field { name, text: Text::hidden(text, false) });
        }
    }
    f.place_texts();
}

/// A library of footprints alone, `.lib`.
pub fn patterns(file: &Patterns) -> Library {
    let mut out = empty();
    let mut all = Footprints::default();
    for a in &file.all {
        let p = rows::alone(a);
        if p.pads.is_empty() && p.shapes.is_empty() && p.bores.is_empty() {
            let text = word!("Footprints with nothing in them are left out");
            out.report.item(Level::Info, text, p.name.as_str());
            continue;
        }
        all.add(&p);
    }
    all.finish(&mut out);
    out
}

/// A library of parts, `.eli`.
pub fn parts(file: &Parts) -> Library {
    let mut out = empty();
    let mut all = Footprints::default();
    let mut symbols = ecad_import::Symbols::default();
    for units in file.all.iter().filter(|u| !u.is_empty()) {
        let with_pattern = units.iter().find(|u| !u.pattern.pads.is_empty());
        let name = with_pattern.map(|u| {
            let mut p = rows::pattern(&u.pattern);
            p.prefix = u.row.text(10).trim().to_owned();
            if p.name.is_empty() {
                p.name = u.row.text(9).trim().to_owned();
            }
            all.add(&p)
        });
        symbols.add(symbol(units, name, &mut out.report));
    }
    out.symbols = symbols.all;
    all.finish(&mut out);
    out
}

fn symbol(units: &[Part], footprint: Option<String>, report: &mut Report) -> to::Symbol {
    let first = &units[0];
    let text = |i: usize| units.iter().map(|u| u.row.text(i).trim()).find(|t| !t.is_empty()).unwrap_or_default();
    let is_sign = first.row.int(3) == PORT && units.len() == 1 && first.pins.iter().filter(|p| p.flag(0)).count() == 1;
    let name = Some(file_name(text(9))).filter(|n| !n.is_empty()).unwrap_or_else(|| "Part".to_owned());
    for p in units.iter().flat_map(|u| &u.pins).filter(|p| p.flag(0) && !has_sign(p.int(1))) {
        let what = word!("Signs of pins that we don't have, such as the one for hysteresis, are left out");
        report.item(Level::Lost, what, format!("{name} pin {}", p.text(8)));
    }
    let mut drawings: Vec<Drawing> = units.iter().map(drawing).collect();
    let pads = units.iter().flat_map(|u| &u.pattern.pads).map(|p| (p.row.int(1), p.row.text(4).trim())).collect();
    join(&mut drawings, units.iter().flat_map(|u| &u.joined), &pads);
    let mut out = shelf::symbol(shelf::Look {
        name: &name,
        prefix: Some(text(10)).filter(|p| !p.is_empty()).unwrap_or("U"),
        value: Some(text(9)).filter(|n| !n.is_empty()).unwrap_or(&name),
        numbers_hidden: is_sign,
        is_sign,
        units: drawings.iter().zip(1..).collect(),
    });
    let mut add = |name: &str, value: &str| {
        let value = plain(value.trim());
        match out.fields.iter_mut().find(|f| f.name.eq_ignore_ascii_case(name)) {
            Some(f) if f.value.is_empty() => f.value = value,
            Some(_) => {}
            None => out.fields.push(to::Field { name: name.to_owned(), value, hidden: true, ..to::Field::default() }),
        }
    };
    add("Footprint", &footprint.unwrap_or_default());
    add("Datasheet", units.iter().map(|u| u.source.text(0)).find(|t| !t.is_empty()).unwrap_or_default());
    let known = |i: usize| units.iter().map(move |u| u.source.text(i)).find(|t| !t.is_empty());
    let own = units.iter().flat_map(|u| u.fields.iter().enumerate().map(|(i, f)| (rows::field_name(f.text(0), i), f.text(1))));
    let more = [("Manufacturer".to_owned(), known(1).unwrap_or_default()), ("Type".to_owned(), text(11))];
    for (name, value) in more.into_iter().chain(own).filter(|f| !f.1.trim().is_empty()) {
        add(&name, value);
    }
    if let Some(f) = out.fields.iter().find(|f| f.name == "Description") {
        out.description.clone_from(&f.value);
    }
    let words = units.iter().flat_map(|u| &u.other_names).map(|n| n.text(0).trim());
    out.keywords = words.filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    if units.iter().any(|u| u.spice.int(0) != 0) {
        let what = word!("Models for the simulation in DipTrace are left out");
        report.item(Level::Lost, what, name.as_str());
    }
    let around = out.bounds();
    let gap = 1_270_000;
    for (name, y, v_align) in [("Reference", around.min.y - gap, VAlign::Bottom), ("Value", around.max.y + gap, VAlign::Top)] {
        if let Some(f) = out.fields.iter_mut().find(|f| f.name == name) {
            f.at = pt(around.min.x, y);
            (f.style.h_align, f.style.v_align) = (HAlign::Left, v_align);
        }
    }
    out
}

/// The drawing of a part, moved so that wires reach its pins on the grid.
fn drawing(p: &Part) -> Drawing {
    let mut out = Drawing::of_library(&p.pins, &p.shapes);
    let mut votes: HashMap<(i32, i32), usize> = HashMap::new();
    for p in &out.pins {
        let end = p.end();
        *votes.entry((end.x.rem_euclid(GRID), end.y.rem_euclid(GRID))).or_default() += 1;
    }
    let best = votes.into_iter().max_by_key(|((x, y), n)| (*n, -x, -y));
    let near = |v: i32| if v > GRID / 2 { GRID - v } else { -v };
    if let Some(((x, y), _)) = best {
        out.shift(pt(near(x), near(y)));
    }
    out
}
