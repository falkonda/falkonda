//! Reads ODB++ after its official description, versions 7 and 8: layers, holes, nets, parts and
//! the edge of the board.
//!
//! All of it becomes the same [`Set`] that Gerber files become, only that nothing has to be
//! guessed: the matrix names the layers, and the list of nets names the owner of each feature.

use ecad_say::say;
use crate::drill::{Drills, Form, Hole, Zeros};
use crate::job::Job;
use crate::model::{ERROR, Motion, Object, Part, Path, Plot, Shape, Stamp, Step, Tag, What};
use crate::names::{Level, Role};
use crate::set::{Bore, Remark, Set, Sheet};
use ecad_geom::{Angle, Nm, Pt, Vec2, pt, round};
use ecad_poly::{Corners, PolySet, Polygon, Ring};
use rayon::prelude::*;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;

const MATRIX: &str = "matrix/matrix";

/// The folders that hold a job, as they stand in front of the names of its files.
fn roots(files: &[(String, Vec<u8>)]) -> Vec<String> {
    let of = |name: &str| {
        let own = name.to_ascii_lowercase();
        let end = own.strip_suffix(MATRIX)?.len();
        (end == 0 || own.as_bytes()[end - 1] == b'/').then(|| name[..end].to_owned())
    };
    files.iter().filter_map(|f| of(&f.0)).collect()
}

/// Whether a job of ODB++ is among these names of files.
pub fn is_among<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
    names.any(|n| {
        let n = n.to_ascii_lowercase();
        n == MATRIX || n.ends_with("/matrix/matrix")
    })
}

/// The boards of every job among the files, and all files that belong to none.
pub fn read<'a>(name: &str, files: &'a [(String, Vec<u8>)]) -> (Vec<Set>, Vec<&'a (String, Vec<u8>)>) {
    let roots = roots(files);
    let mut out = Vec::new();
    for root in &roots {
        let mut own: HashMap<String, &[u8]> = HashMap::new();
        for (n, data) in files.iter().filter_map(|f| Some((f.0.strip_prefix(root.as_str())?, &f.1))) {
            own.insert(n.to_ascii_lowercase(), data);
        }
        let label = root.trim_end_matches('/').rsplit('/').next().filter(|r| !r.is_empty()).unwrap_or(name);
        out.extend(Odb { files: own }.boards(label));
    }
    let rest = files.iter().filter(|f| !roots.iter().any(|r| f.0.starts_with(r.as_str()))).collect();
    (out, rest)
}

struct Odb<'a> {
    /// By their names in small letters.
    files: HashMap<String, &'a [u8]>,
}

/// `NAME { KEY=VALUE … }`, and what stands outside of all of them under an empty name.
type Blocks = Vec<(String, HashMap<String, String>)>;

fn blocks(text: &str) -> Blocks {
    let mut out: Blocks = vec![(String::new(), HashMap::new())];
    let mut now = 0;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_suffix('{') {
            now = out.len();
            out.push((name.trim().to_uppercase(), HashMap::new()));
        } else if line == "}" {
            now = 0;
        } else if let Some((key, value)) = line.split_once('=') {
            out[now].1.insert(key.trim().to_uppercase(), value.trim().to_owned());
        }
    }
    out
}

fn get<'m>(block: &'m HashMap<String, String>, key: &str) -> &'m str {
    block.get(key).map_or("", String::as_str)
}

/// How long the numbers in a file are.
#[derive(Clone, Copy, PartialEq)]
struct Unit {
    is_metric: bool,
}

impl Unit {
    fn of(word: &str) -> Option<Unit> {
        match word.trim().to_ascii_uppercase().as_str() {
            "MM" => Some(Unit { is_metric: true }),
            "INCH" => Some(Unit { is_metric: false }),
            _ => None,
        }
    }

    /// Places and lengths.
    fn long(self, v: f64) -> f64 {
        v * if self.is_metric { 1e6 } else { 25.4e6 }
    }

    /// Sizes of symbols: thousandths.
    fn small(self, v: f64) -> f64 {
        self.long(v) / 1e3
    }

    fn at(self, x: f64, y: f64) -> Option<Pt> {
        let (x, y) = (self.long(x), -self.long(y));
        (x.abs() < 2e9 && y.abs() < 2e9).then(|| Vec2::new(x, y).round())
    }
}

/// Turned first and then mirrored, clockwise. Says how it is done here.
fn motion(turn: f64, is_mirrored: bool) -> Motion {
    let turn = if is_mirrored { turn } else { -turn };
    Motion { mirror_x: is_mirrored, turn: turn.rem_euclid(360.0), ..Motion::default() }
}

/// What a file of features holds.
#[derive(Default)]
struct Features {
    plot: Plot,
    /// The objects that each record became.
    of_record: Vec<Range<usize>>,
    /// The attribute `.drill` of each object: 0 plated, 1 not plated, 2 a via.
    drill: Vec<Option<u32>>,
}

/// The numbers and words of a record. What comes after `;` are its attributes.
struct Words<'t> {
    all: std::str::SplitAsciiWhitespace<'t>,
}

impl<'t> Words<'t> {
    fn next(&mut self) -> &'t str {
        self.all.next().unwrap_or("")
    }

    fn number(&mut self) -> Option<f64> {
        self.all.next()?.parse().ok().filter(|v: &f64| v.is_finite())
    }

    fn at(&mut self, unit: Unit) -> Option<Pt> {
        unit.at(self.number()?, self.number()?)
    }

    /// How something is turned: one number, or two if the first is 8 or 9.
    fn motion(&mut self) -> Motion {
        match self.number().unwrap_or(0.0) as i32 {
            n @ 8..=9 => motion(self.number().unwrap_or(0.0), n == 9),
            n => motion(f64::from(n.rem_euclid(4)) * 90.0, n > 3),
        }
    }
}

/// Symbols that a file has read already, by name, unit and depth.
struct Reader<'a> {
    odb: &'a Odb<'a>,
    known: RefCell<HashMap<(String, bool), Option<Arc<Stamp>>>>,
    /// Names of symbols nobody knows.
    unknown: RefCell<BTreeSet<String>>,
    fonts: RefCell<HashMap<String, Arc<Font>>>,
}

impl<'a> Reader<'a> {
    fn new(odb: &'a Odb<'a>) -> Reader<'a> {
        Reader { odb, known: RefCell::default(), unknown: RefCell::default(), fonts: RefCell::default() }
    }

    fn symbol(&self, name: &str, unit: Unit, depth: u32) -> Option<Arc<Stamp>> {
        let key = (name.to_ascii_lowercase(), unit.is_metric);
        if let Some(s) = self.known.borrow().get(&key) {
            return s.clone();
        }
        let own = self.odb.files.get(&format!("symbols/{}/features", key.0));
        let made = match own {
            Some(data) if depth < 6 => {
                let inner = self.features(&String::from_utf8_lossy(data), depth + 1);
                Some(Shape::Free(inner.plot.picture()))
            }
            Some(_) => None,
            None => standard(&key.0, unit),
        };
        if made.is_none() {
            self.unknown.borrow_mut().insert(name.to_owned());
        }
        let made = made.map(Stamp::new);
        self.known.borrow_mut().insert(key, made.clone());
        made
    }

    fn features(&self, text: &str, depth: u32) -> Features {
        let mut out = Features::default();
        let mut unit = self.odb.unit();
        let mut symbols: HashMap<u32, (String, Unit)> = HashMap::new();
        let mut drill: Option<u32> = None;
        let mut bad = 0;
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            let line = line.trim();
            let Some(first) = line.chars().next() else { continue };
            if let Some(u) = line.strip_prefix("UNITS=").and_then(Unit::of).or_else(|| Unit::of(line.strip_prefix("U ")?)) {
                unit = u;
                continue;
            }
            let (body, more) = match first {
                // Texts may have a `;` in them.
                'T' | 'B' => line.rsplit_once(';').map_or((line, ""), |(a, b)| if b.contains('\'') { (line, "") } else { (a, b) }),
                _ => line.split_once(';').unwrap_or((line, "")),
            };
            let mut w = Words { all: body.split_ascii_whitespace() };
            let from = out.plot.objects.len();
            match first {
                '#' => continue,
                '$' => {
                    let index = w.next()[1..].parse().ok();
                    let name = w.next().to_owned();
                    let own = match w.next() {
                        "M" => Unit { is_metric: true },
                        "I" => Unit { is_metric: false },
                        _ => unit,
                    };
                    symbols.extend(index.map(|i| (i, (name, own))));
                    continue;
                }
                '@' => {
                    if body.split_ascii_whitespace().nth(1) == Some(".drill") {
                        drill = w.next()[1..].parse().ok();
                    }
                    continue;
                }
                '&' | 'F' => continue,
                'L' | 'A' | 'P' | 'S' | 'T' | 'B' => {
                    _ = w.next();
                    let done = match first {
                        'S' => {
                            let dark = w.next() != "N";
                            let area = surface(&mut lines, unit);
                            area.map(|what| out.plot.objects.push(Object { what, dark, tag: Tag::default() }))
                        }
                        'T' => self.text(body, &mut w, unit, &mut out.plot),
                        'B' => None,
                        _ => self.stroke(first, &mut w, unit, &symbols, depth, &mut out.plot),
                    };
                    bad += usize::from(done.is_none());
                }
                _ => continue,
            }
            let own = drill.and_then(|n| {
                let value = more.split([',', ';']).find_map(|a| a.trim().strip_prefix(&format!("{n}=")))?;
                value.trim().parse().ok()
            });
            out.drill.resize(out.plot.objects.len(), own);
            out.of_record.push(from..out.plot.objects.len());
        }
        if bad > 0 {
            out.plot.faults.push(say!("{bad} features could not be read"));
        }
        out
    }

    /// Lines, arcs and pads.
    fn stroke(&self, kind: char, w: &mut Words, unit: Unit, symbols: &HashMap<u32, (String, Unit)>, depth: u32, out: &mut Plot) -> Option<()> {
        let at = w.at(unit)?;
        let to = if kind == 'P' { at } else { w.at(unit)? };
        let center = if kind == 'A' { Some((unit.long(w.number()?), -unit.long(w.number()?))) } else { None };
        let mut index = w.number()?;
        let mut grow = 0.0;
        if index < 0.0 {
            index = w.number()?;
            grow = w.number()?;
        }
        let (name, own) = symbols.get(&(index as u32))?;
        let mut stamp = self.symbol(name, *own, depth)?;
        if grow != 0.0 {
            stamp = grown(&stamp, round(own.small(grow)));
        }
        let dark = w.next() != "N";
        _ = w.next();
        let what = if kind == 'P' {
            let m = w.motion();
            let stamp = if m.is_none() || matches!(stamp.shape, Shape::Circle(_)) { stamp } else { Stamp::new(stamp.shape.moved(&m)) };
            What::Flash(at, stamp)
        } else {
            let arc = center.map(|(x, y)| (Vec2::new(x, y), !w.next().eq_ignore_ascii_case("N")));
            let path = Path { start: at, steps: vec![Step { to, arc }] };
            match &stamp.shape {
                Shape::Circle(d) => What::Line(*d, path),
                _ => What::Shape(Arc::new(crate::plot::swept(&stamp, &path))),
            }
        };
        out.objects.push(Object { what, dark, tag: Tag::default() });
        Some(())
    }

    fn text(&self, line: &str, w: &mut Words, unit: Unit, out: &mut Plot) -> Option<()> {
        let at = w.at(unit)?;
        let font = w.next().to_ascii_lowercase();
        let dark = w.next() != "N";
        let m = w.motion();
        let size = (unit.long(w.number()?), unit.long(w.number()?));
        // In units of 12 mil.
        let pen = round(w.number()? * 12.0 * 25_400.0);
        let from = line.find(['\'', '"', '“'])?;
        let quote = line[from..].chars().next()?;
        let text = &line[from + quote.len_utf8()..];
        let text = &text[..text.rfind(['\'', '"', '”']).unwrap_or(text.len())];
        let font = self.fonts.borrow_mut().entry(font).or_insert_with_key(|f| Arc::new(self.odb.font(f))).clone();
        let mut x = 0.0;
        for c in text.chars() {
            for (a, b) in font.letters.get(&c).into_iter().flatten() {
                let place = |p: &[f64; 2]| at + m.point(Vec2::new(x + p[0] * size.0, -p[1] * size.1).round());
                let path = Path { start: place(a), steps: vec![Step { to: place(b), arc: None }] };
                out.objects.push(Object { what: What::Line(pen, path), dark, tag: Tag::default() });
            }
            x += size.0;
        }
        Some(())
    }
}

/// Letters as lines, in parts of their size.
#[derive(Default)]
struct Font {
    letters: HashMap<char, Vec<([f64; 2], [f64; 2])>>,
}

fn grown(stamp: &Stamp, by: Nm) -> Arc<Stamp> {
    let wider = |p: Pt| pt(p.x + by, p.y + by);
    Stamp::new(match &stamp.shape {
        Shape::Circle(d) => Shape::Circle(d + by),
        Shape::Rect(p, t) => Shape::Rect(wider(*p), *t),
        Shape::Oval(p, t) => Shape::Oval(wider(*p), *t),
        Shape::RoundRect(p, r, t) => Shape::RoundRect(wider(*p), (r + by / 2).max(0), *t),
        Shape::Free(set) => {
            let mut set = set.clone();
            set.inflate(by / 2, Corners::AllowAcute, ERROR as Nm);
            Shape::Free(set)
        }
    })
}

/// The rings up to `SE`.
fn surface(lines: &mut std::str::Lines, unit: Unit) -> Option<What> {
    let mut rings: Vec<(Path, bool)> = Vec::new();
    let mut is_whole = true;
    for line in lines.by_ref() {
        let mut w = Words { all: line.split_ascii_whitespace() };
        let done = match w.next() {
            "OB" => w.at(unit).map(|start| {
                let is_hole = w.next().eq_ignore_ascii_case("H");
                rings.push((Path { start, steps: Vec::new() }, is_hole));
            }),
            "OS" => w.at(unit).and_then(|to| {
                rings.last_mut()?.0.steps.push(Step { to, arc: None });
                Some(())
            }),
            "OC" => w.at(unit).and_then(|to| {
                let center = Vec2::new(unit.long(w.number()?), -unit.long(w.number()?));
                let clockwise = !w.next().eq_ignore_ascii_case("N");
                rings.last_mut()?.0.steps.push(Step { to, arc: Some((center, clockwise)) });
                Some(())
            }),
            "SE" => break,
            _ => Some(()),
        };
        is_whole &= done.is_some();
    }
    rings.retain(|r| !r.0.steps.is_empty());
    if !is_whole {
        return None;
    }
    if rings.len() == 1 {
        return rings.pop().map(|r| What::Area(r.0));
    }
    let mut set = PolySet::new();
    for (path, is_hole) in rings {
        match set.polygons.last_mut() {
            Some(p) if is_hole => p.holes.push(path.ring()),
            _ => set.polygons.push(Polygon::new(path.ring())),
        }
    }
    (!set.is_empty()).then(|| What::Shape(Arc::new(set)))
}

/// Points around the middle, with y up.
fn ring_of(points: &[(f64, f64)]) -> Ring {
    points.iter().map(|(x, y)| Vec2::new(*x, -*y).round()).collect()
}

fn free(points: &[(f64, f64)]) -> PolySet {
    let mut set = PolySet::from(Polygon::new(ring_of(points)));
    set.simplify();
    set
}

fn area(shape: Shape) -> PolySet {
    Stamp::new(shape).area().clone()
}

fn without(mut a: PolySet, b: &PolySet) -> PolySet {
    a.subtract(b);
    a
}

/// A rectangle with some of its corners round or cut. They count from the upper right one against
/// the clock.
fn cornered(w: f64, h: f64, r: f64, is_round: bool, corners: &str) -> Shape {
    let r = r.min(w / 2.0).min(h / 2.0);
    let is_all = corners.is_empty() || "1234".chars().all(|c| corners.contains(c));
    if is_round && is_all {
        return Shape::RoundRect(pt(round(w), round(h)), round(r), 0.0);
    }
    let mut points = Vec::new();
    for (n, (x, y)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].into_iter().enumerate() {
        if !is_all && !corners.contains(char::from(b'1' + n as u8)) {
            points.push((x * w / 2.0, y * h / 2.0));
            continue;
        }
        let middle = (x * (w / 2.0 - r), y * (h / 2.0 - r));
        let steps = if is_round { 16 } else { 1 };
        for s in 0..=steps {
            let (sin, cos) = ((n as f64 + f64::from(s) / f64::from(steps)) * std::f64::consts::FRAC_PI_2).sin_cos();
            points.push((middle.0 + r * cos, middle.1 + r * sin));
        }
    }
    Shape::Free(free(&points))
}

/// Cuts a ring into spokes: `gap` wide, the first at `turn`.
fn spokes(ring: PolySet, reach: f64, turn: f64, count: f64, gap: f64) -> Shape {
    let mut bars = PolySet::new();
    let count = count.clamp(0.0, 64.0) as u32;
    for i in 0..count {
        let a = turn + 360.0 * f64::from(i) / f64::from(count);
        let mut bar = free(&[(0.0, -gap / 2.0), (reach, -gap / 2.0), (reach, gap / 2.0), (0.0, gap / 2.0)]);
        bar.rotate(Angle(a));
        bars.append(bar);
    }
    bars.simplify();
    Shape::Free(if bars.is_empty() { ring } else { without(ring, &bars) })
}

/// The shapes that need no file of their own.
fn standard(name: &str, unit: Unit) -> Option<Shape> {
    let digit = name.find(|c: char| c.is_ascii_digit() || c == '.')?;
    let (kind, rest) = name.split_at(digit);
    let parts: Vec<&str> = rest.split('x').collect();
    let raw = |i: usize| parts.get(i)?.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
    let n = |i: usize| raw(i).map(|v| unit.small(v)).filter(|v| *v < 1e9);
    let size = |w: f64, h: f64| pt(round(w), round(h));
    let round_ = |d: f64| area(Shape::Circle(round(d)));
    let square = |s: f64| area(Shape::Rect(size(s, s), 0.0));
    let rect = |w: f64, h: f64| area(Shape::Rect(size(w, h), 0.0));
    let oval = |w: f64, h: f64| area(Shape::Oval(size(w, h), 0.0));
    // The radius of corners, written `r5` or `c5`, and which of them.
    let corner = |from: usize| {
        let i = (from..parts.len()).find(|i| parts[*i].starts_with(['r', 'c']))?;
        let r = parts[i][1..].parse::<f64>().ok()?;
        Some((unit.small(r), parts[i].starts_with('r'), parts.get(i + 1).copied().unwrap_or("")))
    };
    let with_corners = |w: f64, h: f64, from: usize, shrink: f64| match corner(from) {
        Some((r, is_round, which)) => area(cornered(w, h, (r - shrink).max(0.0), is_round, which)),
        None => rect(w, h),
    };
    Some(match kind {
        "r" if parts.len() == 1 => Shape::Circle(round(n(0)?)),
        "s" if parts.len() == 1 => Shape::Rect(size(n(0)?, n(0)?), 0.0),
        "rect" => match corner(2) {
            Some((r, is_round, which)) => cornered(n(0)?, n(1)?, r, is_round, which),
            None => Shape::Rect(size(n(0)?, n(1)?), 0.0),
        },
        "oval" => Shape::Oval(size(n(0)?, n(1)?), 0.0),
        "di" => {
            let (w, h) = (n(0)? / 2.0, n(1)? / 2.0);
            Shape::Free(free(&[(w, 0.0), (0.0, h), (-w, 0.0), (0.0, -h)]))
        }
        "oct" => cornered(n(0)?, n(1)?, n(2)?, false, ""),
        "donut_r" => Shape::Free(without(round_(n(0)?), &round_(n(1)?))),
        "donut_s" => {
            let (outer, inner) = (n(0)?, n(1)?);
            Shape::Free(without(with_corners(outer, outer, 2, 0.0), &with_corners(inner, inner, 2, (outer - inner) / 2.0)))
        }
        "donut_sr" => Shape::Free(without(square(n(0)?), &round_(n(1)?))),
        "donut_rc" => {
            let (w, h, line) = (n(0)?, n(1)?, n(2)?);
            Shape::Free(without(with_corners(w, h, 3, 0.0), &with_corners(w - 2.0 * line, h - 2.0 * line, 3, line)))
        }
        "donut_o" => Shape::Free(without(oval(n(0)?, n(1)?), &oval(n(0)? - 2.0 * n(2)?, n(1)? - 2.0 * n(2)?))),
        "hex_l" => {
            let (w, h, r) = (n(0)? / 2.0, n(1)? / 2.0, n(2)?);
            Shape::Free(free(&[(w, 0.0), (w - r, h), (r - w, h), (-w, 0.0), (r - w, -h), (w - r, -h)]))
        }
        "hex_s" => {
            let (w, h, r) = (n(0)? / 2.0, n(1)? / 2.0, n(2)?);
            Shape::Free(free(&[(w, h - r), (0.0, h), (-w, h - r), (-w, r - h), (0.0, -h), (w, r - h)]))
        }
        "bfr" | "bfs" => {
            let d = n(0)?;
            let whole = if kind == "bfr" { round_(d) } else { square(d) };
            let corner = |x: f64, y: f64| free(&[(0.0, 0.0), (x * d, 0.0), (x * d, y * d), (0.0, y * d)]);
            Shape::Free(without(without(whole, &corner(1.0, 1.0)), &corner(-1.0, -1.0)))
        }
        "tri" => {
            let (w, h) = (n(0)? / 2.0, n(1)? / 2.0);
            Shape::Free(free(&[(-w, -h), (w, -h), (0.0, h)]))
        }
        "oval_h" => {
            let (w, h) = (n(0)?, n(1)?);
            // The end of an oval that is twice as long as what is left of its middle.
            let mut whole = oval(2.0 * w, h);
            whole.shift(pt(round(-w / 2.0), 0));
            whole.intersect(&rect(w, h));
            Shape::Free(whole)
        }
        "el" => {
            let (w, h) = (n(0)? / 2.0, n(1)? / 2.0);
            let points: Vec<_> = (0..96).map(|i| (f64::from(i) * std::f64::consts::TAU / 96.0).sin_cos()).map(|(s, c)| (w * c, h * s)).collect();
            Shape::Free(free(&points))
        }
        "thr" => {
            // Arcs drawn with a round pen.
            let (outer, inner, turn, count, gap) = (n(0)?, n(1)?, raw(2)?, raw(3)?.clamp(0.0, 64.0), n(4)?);
            let (pen, r) = ((outer - inner) / 2.0, (outer + inner) / 4.0);
            let mut all = PolySet::new();
            if count < 1.0 || r <= 0.0 {
                return Some(Shape::Free(without(round_(outer), &round_(inner))));
            }
            let half = ((gap + pen) / 2.0 / r).min(1.0).asin().to_degrees();
            let step = 360.0 / count;
            for i in 0..count as u32 {
                let place = |a: f64| Vec2::new(r * a.to_radians().cos(), -r * a.to_radians().sin()).round();
                let from = turn + step * f64::from(i) + half;
                let to = turn + step * f64::from(i + 1) - half;
                if to > from {
                    let path = Path { start: place(from), steps: vec![Step { to: place(to), arc: Some((Vec2::default(), false)) }] };
                    all.append(What::Line(round(pen), path).area());
                }
            }
            all.simplify();
            Shape::Free(all)
        }
        "ths" => spokes(without(round_(n(0)?), &round_(n(1)?)), n(0)?, raw(2)?, raw(3)?, n(4)?),
        "s_ths" | "s_tho" | "s_thr" => {
            let (outer, inner) = (n(0)?, n(1)?);
            let ring = without(with_corners(outer, outer, 5, 0.0), &with_corners(inner, inner, 5, (outer - inner) / 2.0));
            spokes(ring, 2.0 * outer, raw(2)?, raw(3)?, n(4)?)
        }
        "sr_ths" => spokes(without(square(n(0)?), &round_(n(1)?)), 2.0 * n(0)?, raw(2)?, raw(3)?, n(4)?),
        "rc_ths" | "rc_tho" | "o_ths" | "oblong_ths" => {
            let (w, h, line) = (n(0)?, n(1)?, n(5)?);
            let (iw, ih) = (w - 2.0 * line, h - 2.0 * line);
            let ring = if kind.starts_with('o') {
                without(oval(w, h), &oval(iw, ih))
            } else {
                without(with_corners(w, h, 6, 0.0), &with_corners(iw, ih, 6, line))
            };
            spokes(ring, 2.0 * w.max(h), raw(2)?, raw(3)?, n(4)?)
        }
        "moire" => {
            let (wide, gap, count, line, long, turn) = (n(0)?, n(1)?, raw(2)?.min(100.0), n(3)?, n(4)?, raw(5)?);
            let mut all = rect(long, line);
            all.append(rect(line, long));
            all.rotate(Angle(turn));
            for i in 0..count as u32 {
                // The innermost is a disc.
                let r = wide + f64::from(i) * (wide + gap);
                all.append(without(round_(2.0 * r), &round_(2.0 * (r - wide))));
            }
            all.simplify();
            Shape::Free(all)
        }
        "hole" => Shape::Circle(round(n(0)?)),
        "hplate" => {
            let (w, h, c) = (n(0)? / 2.0, n(1)? / 2.0, n(2)?);
            Shape::Free(free(&[(-w, -h), (w - c, -h), (w, 0.0), (w - c, h), (-w, h)]))
        }
        "rhplate" => {
            let (w, h, c) = (n(0)? / 2.0, n(1)? / 2.0, n(2)?);
            Shape::Free(free(&[(-w, -h), (w, -h), (w - c, 0.0), (w, h), (-w, h)]))
        }
        "fhplate" => {
            let (w, h, vc, hc) = (n(0)? / 2.0, n(1)? / 2.0, n(2)?, n(3)?);
            Shape::Free(free(&[(-w, -h), (w - hc, -h), (w, vc - h), (w, h - vc), (w - hc, h), (-w, h)]))
        }
        _ if kind == "null" => Shape::Circle(0),
        _ => return None,
    })
}

/// The owner of a feature.
#[derive(Default)]
struct Owners {
    /// By layer and number of the record: the net, and the part with its pin.
    of: HashMap<(String, usize), (Arc<str>, Option<(bool, usize, usize)>)>,
    /// The same for holes.
    packages: Vec<String>,
}

struct Component {
    name: Arc<str>,
    facts: Part,
    pins: HashMap<usize, Arc<str>>,
}

impl<'a> Odb<'a> {
    fn text(&self, name: &str) -> Option<String> {
        let name = name.to_ascii_lowercase();
        self.files.get(&name).map(|d| String::from_utf8_lossy(d).into_owned())
    }

    /// The unit of all files that say nothing.
    fn unit(&self) -> Unit {
        let info = self.text("misc/info").unwrap_or_default();
        Unit::of(get(&blocks(&info)[0].1, "UNITS")).unwrap_or(Unit { is_metric: false })
    }

    fn font(&self, name: &str) -> Font {
        let text = self.text(&format!("fonts/{name}")).or_else(|| self.text("fonts/standard")).unwrap_or_default();
        let mut font = Font::default();
        let mut size = [1.0, 1.0];
        let mut now = None;
        for line in text.lines().map(str::trim) {
            let mut w = Words { all: line.split_ascii_whitespace() };
            match w.next() {
                "XSIZE" => size[0] = w.number().filter(|v| *v > 0.0).unwrap_or(1.0),
                "YSIZE" => size[1] = w.number().filter(|v| *v > 0.0).unwrap_or(1.0),
                "LINE" => {
                    let (Some(now), [Some(a), Some(b), Some(c), Some(d)]) = (now, [(); 4].map(|()| w.number())) else { continue };
                    let own: &mut Vec<_> = font.letters.entry(now).or_default();
                    own.push(([a / size[0], b / size[1]], [c / size[0], d / size[1]]));
                }
                word if word.starts_with("CHAR") => now = line[4..].trim_start().chars().next(),
                "ECHAR" => now = None,
                _ => {}
            }
        }
        font
    }

    /// One set for each step that is a board, the largest first. Panels made of other steps are none.
    fn boards(&self, name: &str) -> Vec<Set> {
        let matrix = blocks(&self.text(MATRIX).unwrap_or_default());
        let steps: Vec<&str> = matrix.iter().filter(|b| b.0 == "STEP").map(|b| get(&b.1, "NAME")).filter(|n| !n.is_empty()).collect();
        let repeats = |step: &str| {
            let head = self.text(&format!("steps/{step}/stephdr")).unwrap_or_default();
            blocks(&head).iter().any(|b| b.0 == "STEP-REPEAT")
        };
        let mut rows: Vec<&HashMap<String, String>> = matrix.iter().filter(|b| b.0 == "LAYER").map(|b| &b.1).collect();
        rows.sort_by_key(|r| get(r, "ROW").parse::<u32>().unwrap_or(u32::MAX));
        let plain: Vec<&str> = steps.iter().copied().filter(|s| !repeats(s)).collect();
        let mut out: Vec<(usize, Set)> = Vec::new();
        for step in if plain.is_empty() { &steps } else { &plain } {
            let label = if plain.len() > 1 { format!("{name} {step}") } else { name.to_owned() };
            let set = self.board(&label, step, &rows);
            let weight = set.sheets.iter().filter(|s| matches!(s.role, Some(Role::Copper(_)))).map(|s| s.plot.objects.len()).sum();
            out.push((weight, set));
        }
        out.sort_by_key(|(w, _)| std::cmp::Reverse(*w));
        // Coupons and marks of a panel are no boards.
        let least = out.first().map_or(0, |o| o.0 / 20);
        let mut n = 0;
        out.retain(|(w, _)| {
            n += 1;
            n == 1 || *w > least.max(10)
        });
        out.into_iter().map(|o| o.1).collect()
    }

    fn board(&self, name: &str, step: &str, rows: &[&HashMap<String, String>]) -> Set {
        let mut set = Set { name: name.to_owned(), ..Set::default() };
        let base = format!("steps/{step}");
        let label = |r: &HashMap<String, String>| get(r, "NAME").to_ascii_lowercase();
        let is_board = |r: &HashMap<String, String>| get(r, "CONTEXT").eq_ignore_ascii_case("BOARD");
        let kind = |r: &HashMap<String, String>| get(r, "TYPE").to_ascii_uppercase();
        let is_copper = |r: &&HashMap<String, String>| is_board(r) && matches!(kind(r).as_str(), "SIGNAL" | "POWER_GROUND" | "MIXED");
        let copper: Vec<(usize, String)> = rows.iter().enumerate().filter(|(_, r)| is_copper(r)).map(|(i, r)| (i, label(r))).collect();
        let depth = |name: &str| copper.iter().position(|c| c.1 == name.to_ascii_lowercase()).map(|i| i as u32 + 1);
        let middle = copper.len() / 2;
        // A layer lies on the side whose copper is nearer.
        let is_back = |row: usize| copper.get(middle).is_some_and(|c| row >= c.0);

        let parts = [false, true].map(|back| self.components(&base, back));
        let owners = self.owners(&base);
        let unknown: std::sync::Mutex<BTreeSet<String>> = std::sync::Mutex::default();
        let made: Vec<Option<(Role, Features)>> = rows
            .par_iter()
            .enumerate()
            .map(|(i, r)| {
                let role = match kind(r).as_str() {
                    _ if is_copper(r) => match copper.iter().position(|c| c.0 == i)? {
                        0 => Role::Copper(Level::Front),
                        n if n + 1 == copper.len() => Role::Copper(Level::Back),
                        n => Role::Copper(Level::Number(n as u32 + 1)),
                    },
                    "SOLDER_MASK" => Role::Mask(is_back(i)),
                    "SOLDER_PASTE" => Role::Paste(is_back(i)),
                    "SILK_SCREEN" => Role::Silk(is_back(i)),
                    "DRILL" | "ROUT" | "DOCUMENT" => Role::Drawing,
                    _ => return None,
                };
                let text = self.text(&format!("{base}/layers/{}/features", label(r)))?;
                let reader = Reader::new(self);
                let mut f = reader.features(&text, 0);
                unknown.lock().expect("no reader panics").append(&mut reader.unknown.borrow_mut());
                f.plot.negative = get(r, "POLARITY").eq_ignore_ascii_case("NEGATIVE");
                let own = label(r);
                for (n, range) in f.of_record.iter().enumerate() {
                    let Some((net, pin)) = owners.of.get(&(own.clone(), n)) else { continue };
                    let pad = pin.and_then(|(back, part, pin)| {
                        let c = parts[usize::from(back)].get(&part)?;
                        Some((c.name.clone(), c.pins.get(&pin)?.clone()))
                    });
                    for o in &mut f.plot.objects[range.clone()] {
                        o.tag.net = Some(net.clone());
                        o.tag.pad.clone_from(&pad);
                        if pad.is_none() && matches!(o.what, What::Flash(..)) {
                            o.tag.function = None;
                        }
                    }
                }
                Some((role, f))
            })
            .collect();
        for (r, made) in rows.iter().zip(made) {
            let Some((role, mut f)) = made else { continue };
            let file = label(r);
            set.remarks.extend(f.plot.faults.iter().map(|x| (Remark::Odd, say!("{file}: {x}"))));
            let is_drill = matches!(kind(r).as_str(), "DRILL" | "ROUT") && is_board(r);
            if !is_drill {
                if role == Role::Copper(Level::Front) {
                    f.plot.parts = parts
                        .iter()
                        .flat_map(HashMap::values)
                        .map(|c| {
                            let package = c.facts.package.parse().ok().and_then(|i: usize| owners.packages.get(i));
                            (c.name.clone(), Part { package: package.cloned().unwrap_or_default(), ..c.facts.clone() })
                        })
                        .collect();
                }
                let mut plot = f.plot;
                plot.keep_near();
                set.sheets.push(Sheet { file, role: Some(role), plot });
                continue;
            }
            let holes = f.plot.objects.iter().zip(&f.drill).filter_map(|(o, d)| hole(o, *d)).filter(Hole::is_near).collect::<Vec<_>>();
            let span = depth(get(r, "START_NAME")).zip(depth(get(r, "END_NAME"))).map(|(a, b)| (a.min(b), a.max(b)));
            let form = Form { inches: false, whole: 4, after: 6, zeros: Zeros::WithoutLeading };
            let is_rout = kind(r) == "ROUT";
            let drills = Drills {
                holes: holes.into_iter().map(|h| Hole { plated: h.plated.or(is_rout.then_some(false)), ..h }).collect(),
                span,
                remarks: Vec::new(),
                program: None,
                faults: Vec::new(),
                form,
                is_sure: true,
                has_points: true,
            };
            set.bores.push(Bore { file, drills });
        }
        if let Some(mut edge) = self.profile(&base) {
            edge.keep_near();
            // A tool that goes all around cuts out the board itself.
            let around = edge.objects.iter().map(|o| o.what.bounds()).reduce(|a, b| a.union(b));
            if let Some(around) = around {
                let is_edge = |h: &Hole| h.way.as_ref().is_some_and(|w| {
                    let b = What::Line(0, w.clone()).bounds();
                    let is_long = |a: i32, b: i32| i64::from(a) * 10 > i64::from(b) * 7;
                    is_long(b.max.x - b.min.x, around.max.x - around.min.x) || is_long(b.max.y - b.min.y, around.max.y - around.min.y)
                });
                set.bores.iter_mut().for_each(|b| b.drills.holes.retain(|h| h.plated == Some(true) || !is_edge(h)));
            }
            set.sheets.push(Sheet { file: "profile".to_owned(), role: Some(Role::Outline), plot: edge });
        }
        set.bores.retain(|b| !b.drills.holes.is_empty());
        let unknown = unknown.into_inner().expect("no reader panics");
        set.remarks.extend(unknown.into_iter().map(|n| (Remark::Odd, say!("nobody described the shape {n}, so it is missing"))));
        set.job = self.job(&base);
        set
    }

    fn job(&self, base: &str) -> Option<Job> {
        let of = |name: String| {
            let text = self.text(&name)?;
            let all = &blocks(&text)[0].1;
            let value: f64 = get(all, ".BOARD_THICKNESS").parse().ok().filter(|v| *v > 0.0)?;
            let unit = Unit::of(get(all, "UNITS")).unwrap_or(self.unit());
            // It is said in thousandths, but some write whole millimetres or inches.
            let thick = [unit.small(value), unit.long(value)].into_iter().find(|t| (50_000.0..20_000_000.0).contains(t))?;
            Some(round(thick))
        };
        let thickness = of(format!("{base}/attrlist")).or_else(|| of("misc/attrlist".to_owned()))?;
        Some(Job { thickness: Some(thickness), ..Job::default() })
    }

    /// The edge of the board, as lines.
    fn profile(&self, base: &str) -> Option<Plot> {
        let text = self.text(&format!("{base}/profile"))?;
        let mut unit = self.unit();
        let mut out = Plot::default();
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            if let Some(u) = line.trim().strip_prefix("UNITS=").and_then(Unit::of).or_else(|| Unit::of(line.trim().strip_prefix("U ")?)) {
                unit = u;
            }
            if !line.starts_with("S ") {
                continue;
            }
            let mut own: Vec<Path> = Vec::new();
            match surface(&mut lines, unit)? {
                What::Area(path) => own.push(path),
                What::Shape(set) => {
                    let path = |r: &Ring| Some(Path { start: *r.first()?, steps: r.iter().skip(1).chain(r.first()).map(|p| Step { to: *p, arc: None }).collect() });
                    own.extend(set.rings().filter_map(path));
                }
                _ => {}
            }
            for mut path in own {
                if path.end() != path.start {
                    path.steps.push(Step { to: path.start, arc: None });
                }
                out.objects.push(Object { what: What::Line(100_000, path), dark: true, tag: Tag::default() });
            }
        }
        (!out.objects.is_empty()).then_some(out)
    }

    /// Whom each feature belongs to.
    fn owners(&self, base: &str) -> Owners {
        let mut out = Owners::default();
        let Some(text) = self.text(&format!("{base}/eda/data")) else { return out };
        let mut layers: Vec<String> = Vec::new();
        let mut net: Arc<str> = "".into();
        let mut pin = None;
        for line in text.lines() {
            let line = line.split(';').next().unwrap_or("");
            let mut w = line.split_ascii_whitespace();
            match w.next() {
                Some("LYR") => layers = w.map(str::to_ascii_lowercase).collect(),
                Some("NET") => {
                    let name = w.next().unwrap_or("");
                    net = if name.eq_ignore_ascii_case("$NONE$") { "" } else { name }.into();
                    pin = None;
                }
                Some("SNT") => {
                    pin = if w.next() == Some("TOP") {
                        let back = w.next() == Some("B");
                        let mut number = || w.next()?.parse::<usize>().ok();
                        number().zip(number()).map(|(part, pin)| (back, part, pin))
                    } else {
                        None
                    };
                }
                Some("FID") => {
                    _ = w.next();
                    let layer = w.next().and_then(|n| layers.get(n.parse::<usize>().ok()?));
                    if let (Some(layer), Some(n)) = (layer, w.next().and_then(|n| n.parse().ok())) {
                        out.of.insert((layer.clone(), n), (net.clone(), pin));
                    }
                }
                Some("PKG") => out.packages.push(w.next().unwrap_or("").to_owned()),
                _ => {}
            }
        }
        out
    }

    /// The parts of a side by their numbers. The package is still a number.
    fn components(&self, base: &str, back: bool) -> HashMap<usize, Component> {
        let side = if back { "comp_+_bot" } else { "comp_+_top" };
        let text = self.text(&format!("{base}/layers/{side}/components")).unwrap_or_default();
        let mut unit = self.unit();
        let mut out: HashMap<usize, Component> = HashMap::new();
        let mut count = 0;
        for line in text.lines().map(str::trim) {
            if let Some(u) = line.strip_prefix("UNITS=").and_then(Unit::of).or_else(|| Unit::of(line.strip_prefix("U ")?)) {
                unit = u;
            }
            let body = line.split(';').next().unwrap_or("");
            let mut w = Words { all: body.split_ascii_whitespace() };
            let now = out.get_mut(&(count.max(1) - 1));
            match w.next() {
                "CMP" => {
                    let package = w.next().to_owned();
                    let at = w.at(unit);
                    let turn = w.number().unwrap_or(0.0);
                    let is_mirrored = w.next() == "M";
                    let name = w.next().into();
                    let order_number = w.next().to_owned();
                    // Mirrored after it was turned.
                    let turn = if is_mirrored { 180.0 + turn } else { -turn }.rem_euclid(360.0);
                    let facts = Part { package, order_number, at, turn: Some(turn), back: Some(back), ..Part::default() };
                    out.insert(count, Component { name, facts, pins: HashMap::new() });
                    count += 1;
                }
                "TOP" => {
                    let pin = w.next().parse::<usize>().ok();
                    if let (Some(c), Some(pin), Some(name)) = (now, pin, w.all.nth(6)) {
                        c.pins.insert(pin, name.into());
                    }
                }
                "PRP" => {
                    let key = w.next().to_ascii_lowercase();
                    let value = body.split_once('\'').map_or("", |v| v.1.trim_end().trim_end_matches('\''));
                    if let (Some(c), "value" | "comp_value" | "val") = (now, key.as_str()) {
                        value.clone_into(&mut c.facts.value);
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// A feature of a drill layer as a hole.
fn hole(o: &Object, drill: Option<u32>) -> Option<Hole> {
    let plated = drill.map(|d| d != 1);
    let function = match drill {
        Some(2) => Some("ViaDrill".into()),
        Some(0) => Some("ComponentDrill".into()),
        _ => None,
    };
    let one = |at, way, size| Some(Hole { at, way, size, plated, function: function.clone() });
    match &o.what {
        What::Flash(at, s) => match s.shape {
            Shape::Circle(d) => one(*at, None, d),
            Shape::Oval(size, turn) => {
                let half = f64::from((size.x - size.y).abs()) / 2.0;
                let way = if size.x > size.y { Vec2::new(half, 0.0) } else { Vec2::new(0.0, half) };
                let way = way.rotated(Angle(turn)).round();
                let path = Path { start: *at - way, steps: vec![Step { to: *at + way, arc: None }] };
                one(path.start, Some(path), size.x.min(size.y))
            }
            _ => None,
        },
        What::Line(w, path) if path.end() == path.start && path.steps.iter().all(|s| s.arc.is_none()) => one(path.start, None, *w),
        What::Line(w, path) => one(path.start, Some(path.clone()), *w),
        _ => None,
    }
}
