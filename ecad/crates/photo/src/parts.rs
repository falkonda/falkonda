//! Which parts stand on the pads: footprints of the libraries are laid over them, and the print
//! around them says which one it is and where its first pin is.

use crate::nets::Nets;
use crate::pieces::{Form, P, Pieces};
use ecad_board::{Footprint, Layer, PadKind, PadShape};
use ecad_scene::path as line_path;
use rayon::prelude::*;
use std::collections::HashMap;

const MM: f64 = 1e6;

/// A footprint of a library as far as a picture shows it, in millimetres.
#[derive(Clone, Debug)]
pub struct Shape {
    /// `Library:Name`.
    pub id: String,
    /// Others with the same pads.
    pub alike: Vec<String>,
    pub pads: Vec<ShapePad>,
    /// Points along the print, one each tenth of a millimetre.
    pub print: Vec<P>,
    /// Where its name is printed, if nobody moves it.
    pub label: Option<P>,
    /// How seldom it is used: 0 is a usual one.
    pub rare: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapePad {
    pub number: String,
    pub at: P,
    /// As it lies when the footprint is not turned.
    pub size: P,
    pub angle: f64,
    pub round: bool,
    /// Whether it has corners, and is not round or oval.
    pub corners: bool,
    pub hole: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Part {
    pub id: String,
    pub alike: Vec<String>,
    pub back: bool,
    pub at: P,
    /// In degrees, counter-clockwise on screen. On the back as KiCad counts it.
    pub angle: f64,
    /// The index in [`Pieces::pads`] and the number of the pin.
    pub pads: Vec<(usize, String)>,
    /// How much better this is than single pads.
    pub gain: f64,
    /// Share of its print that was found on the board, from -1 up to 1. `None` if it has none.
    pub print: Option<f64>,
    /// Where its name would be printed, seen from the front, either way round.
    pub label: Vec<P>,
    /// Whether it could stand the other way round just as well.
    pub turns: bool,
    /// Its pads are not quite those of the footprint, or no library has it.
    pub loose: bool,
}

pub fn turned(p: P, degrees: f64) -> P {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (p.0 * cos + p.1 * sin, -p.0 * sin + p.1 * cos)
}

fn mm(p: ecad_geom::Pt) -> P {
    (p.x as f64 / MM, p.y as f64 / MM)
}

impl Shape {
    pub fn of(id: &str, f: &Footprint) -> Option<Shape> {
        let mut pads: Vec<ShapePad> = Vec::new();
        let (side, silk) = if f.side == Layer::B_CU { (Layer::B_CU, Layer::B_SILK) } else { (Layer::F_CU, Layer::F_SILK) };
        for p in &f.pads {
            let holed = p.kind == PadKind::ThroughHole;
            if p.kind == PadKind::Mechanical || !holed && !p.layers.contains(side) || holed && !p.layers.contains(Layer::F_MASK) && !p.layers.contains(Layer::B_MASK) {
                continue;
            }
            let c = p.stack.on(side);
            let angle = p.angle.0;
            let at = (mm(p.position), turned(mm(c.offset), angle));
            let mut size = mm(c.size);
            let mut middle = (0.0, 0.0);
            if let PadShape::Custom { shapes, .. } = &c.shape {
                let mut lo = (-size.0 / 2.0, -size.1 / 2.0);
                let mut hi = (size.0 / 2.0, size.1 / 2.0);
                for s in shapes {
                    let half = s.width as f64 / MM / 2.0;
                    for q in line_path(&s.geometry).0.iter().map(|q| mm(*q)) {
                        lo = (lo.0.min(q.0 - half), lo.1.min(q.1 - half));
                        hi = (hi.0.max(q.0 + half), hi.1.max(q.1 + half));
                    }
                }
                size = (hi.0 - lo.0, hi.1 - lo.1);
                middle = turned(((hi.0 + lo.0) / 2.0, (hi.1 + lo.1) / 2.0), angle);
            }
            pads.push(ShapePad {
                number: p.number.clone(),
                at: (at.0.0 + at.1.0 + middle.0, at.0.1 + at.1.1 + middle.1),
                size,
                angle,
                round: matches!(c.shape, PadShape::Circle),
                corners: !matches!(c.shape, PadShape::Circle | PadShape::Oval),
                hole: p.drill.map(|d| (d.size.x.min(d.size.y)) as f64 / MM),
            });
        }
        // Holes for heat and pieces of a large pad are seen as that pad.
        let whole = pads.clone();
        pads.retain(|p| {
            !whole.iter().any(|q| {
                let d = turned((p.at.0 - q.at.0, p.at.1 - q.at.1), -q.angle);
                let big = q.size.0 * q.size.1;
                big > p.size.0 * p.size.1 * 1.5 && d.0.abs() < q.size.0 / 2.0 && d.1.abs() < q.size.1 / 2.0
            })
        });
        if pads.len() < 2 || pads.iter().any(|p| p.size.0 < 0.05 || p.size.1 < 0.05) {
            return None;
        }
        let mut print = Vec::new();
        for s in f.shapes.iter().filter(|s| s.layers.contains(silk)) {
            let (line, closed) = line_path(&s.geometry);
            let mut points: Vec<P> = line.iter().map(|q| mm(*q)).collect();
            if closed && points.first() != points.last() {
                points.extend(points.first().copied());
            }
            for w in points.windows(2) {
                let long = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
                let n = (long / 0.1).ceil().max(1.0);
                print.extend((0..n as usize).map(|k| {
                    let t = (k as f64 + 0.5) / n;
                    (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t)
                }));
            }
        }
        let label = f.texts.iter().find(|t| t.field.as_deref() == Some("Reference") && t.layer == silk).map(|t| mm(t.position));
        Some(Shape { id: id.to_owned(), alike: Vec::new(), rare: rare(id), pads, print, label })
    }
}

/// What is on most boards comes first where several fit.
fn rare(id: &str) -> f64 {
    let (library, name) = id.split_once(':').unwrap_or(("", id));
    let usual = ["Resistor_SMD", "Capacitor_SMD", "Package_SO", "Package_TO_SOT_SMD", "Package_DIP", "Package_QFP", "Package_DFN_QFN", "Connector_PinHeader_2.54mm", "Diode_SMD", "LED_SMD", "Resistor_THT", "Capacitor_THT", "Diode_THT", "LED_THT", "Package_TO_SOT_THT"];
    let seldom = ["Sheet_Packages", "Symbol", "Calibration_Scale", "Fiducial", "Panelization", "Heatsink", "Valve", "RF_Shielding", "NetTie", "TestPoint", "MountingHole", "Mounting_Wuerth"];
    let base = if usual.contains(&library) { 0.0 } else if seldom.contains(&library) { 0.6 } else if library.starts_with("Connector_Pin") { 0.1 } else if library == "Crystal" { 0.7 } else if ["Oscillator", "RF_", "Opto", "Audio", "Filter", "Converter", "Sensor", "Display", "Transformer"].iter().any(|s| library.starts_with(s)) { 1.1 } else { 0.35 };
    let base = if library.starts_with("Diode") || library.starts_with("LED") { base + 0.15 } else { base };
    let special = ["HandSolder", "ThermalVias", "Socket", "LongPads", "Clearance", "Array", "_Pad"];
    let words = special.iter().filter(|s| name.contains(*s)).count();
    base + 0.05 * words as f64 + 0.0005 * name.len() as f64
}

/// All footprints of the libraries in the program, those with the same pads and print as one.
pub fn shapes() -> Vec<Shape> {
    let pack = ecad_library::pack::built_in();
    let all: Vec<Shape> = pack
        .footprints
        .par_iter()
        .filter(|l| !["Symbol", "Calibration_Scale", "Fiducial", "Panelization", "TestPoint", "MountingHole", "Mounting_Wuerth"].contains(&l.name.as_str()))
        .filter_map(|l| Some((l, pack.texts(l).ok()?)))
        .flat_map_iter(|(l, texts)| {
            l.parts.iter().zip(texts).filter_map(move |(p, text)| {
                let doc = ecad_sexpr::Doc::parse(text).ok()?;
                Shape::of(&format!("{}:{}", l.name, p.name), &Footprint::of_library(&doc))
            })
        })
        .collect();
    merged(all)
}

fn merged(mut all: Vec<Shape>) -> Vec<Shape> {
    all.sort_by(|a, b| a.rare.total_cmp(&b.rare).then_with(|| a.id.cmp(&b.id)));
    let round = |v: f64| (v * 50.0).round() as i32;
    let mut by: HashMap<Vec<i32>, usize> = HashMap::new();
    let mut out: Vec<Shape> = Vec::new();
    for s in all {
        let mut key: Vec<[i32; 5]> = s.pads.iter().map(|p| [round(p.at.0), round(p.at.1), round(p.size.0), round(p.size.1), round(p.hole.unwrap_or(0.0))]).collect();
        key.sort_unstable();
        let box_of = s.print.iter().fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |b, p| [b[0].min(round(p.0)), b[1].min(round(p.1)), b[2].max(round(p.0)), b[3].max(round(p.1))]);
        let key: Vec<i32> = key.into_iter().flatten().chain(box_of).chain([s.print.len() as i32 / 4]).collect();
        match by.get(&key) {
            Some(n) => out[*n].alike.push(s.id),
            None => {
                by.insert(key, out.len());
                out.push(s);
            }
        }
    }
    out
}

/// The pads of one side, as seen from that side.
struct Seen {
    /// Index in [`Pieces::pads`].
    of: Vec<usize>,
    at: Vec<P>,
    size: Vec<P>,
    angle: Vec<f64>,
    hole: Vec<Option<f64>>,
    corners: Vec<bool>,
    net: Vec<u32>,
    cells: HashMap<(i32, i32), Vec<usize>>,
    print: Print,
}

const CELL: f64 = 1.0;

/// Where print is, a little wider than it is, in tenths of a millimetre.
struct Print {
    w: i32,
    h: i32,
    is: Vec<bool>,
    share: f64,
}

impl Print {
    const PER: f64 = 10.0;

    fn of(pieces: &Pieces, back: bool) -> Print {
        let (w, h) = ((pieces.wide * Print::PER) as i32 + 1, (pieces.high * Print::PER) as i32 + 1);
        let mut is = vec![false; (w * h) as usize];
        // Even-odd along each line, over all outlines at once.
        let mut cuts: Vec<Vec<f64>> = vec![Vec::new(); h as usize];
        for a in &pieces.print[usize::from(back)] {
            for ring in std::iter::once(&a.outline).chain(&a.holes) {
                for i in 0..ring.len() {
                    let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
                    let (lo, hi) = (p.1.min(q.1) * Print::PER, p.1.max(q.1) * Print::PER);
                    for y in (lo - 0.5).ceil().max(0.0) as i32..((hi - 0.5).ceil() as i32).min(h) {
                        let t = (f64::from(y) + 0.5) / Print::PER;
                        cuts[y as usize].push(p.0 + (q.0 - p.0) * (t - p.1) / (q.1 - p.1));
                    }
                }
            }
        }
        for (y, row) in cuts.iter_mut().enumerate() {
            row.sort_by(f64::total_cmp);
            for c in row.chunks_exact(2) {
                for x in (c[0] * Print::PER).floor().max(0.0) as i32..((c[1] * Print::PER).ceil() as i32).min(w) {
                    let x = if back { w - 1 - x } else { x };
                    is[y * w as usize + x as usize] = true;
                }
            }
        }
        let wide: Vec<bool> = (0..w * h).map(|i| {
            let (x, y) = (i % w, i / w);
            (-1..=1).any(|dy| (-1..=1).any(|dx| {
                let (x, y) = (x + dx, y + dy);
                x >= 0 && y >= 0 && x < w && y < h && is[(y * w + x) as usize]
            }))
        }).collect();
        let share = wide.iter().filter(|v| **v).count() as f64 / wide.len().max(1) as f64;
        Print { w, h, is: wide, share }
    }

    fn at(&self, p: P) -> bool {
        let (x, y) = ((p.0 * Print::PER).floor() as i32, (p.1 * Print::PER).floor() as i32);
        x >= 0 && y >= 0 && x < self.w && y < self.h && self.is[(y * self.w + x) as usize]
    }
}

impl Seen {
    fn of(pieces: &Pieces, back: bool) -> Seen {
        let of: Vec<usize> = (0..pieces.pads.len()).filter(|n| pieces.pads[*n].sides[usize::from(back)]).collect();
        let pads = || of.iter().map(|n| &pieces.pads[*n]);
        let at: Vec<P> = pads().map(|p| if back { (pieces.wide - p.at.0, p.at.1) } else { p.at }).collect();
        let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (n, p) in at.iter().enumerate() {
            cells.entry(((p.0 / CELL).floor() as i32, (p.1 / CELL).floor() as i32)).or_default().push(n);
        }
        Seen {
            size: pads().map(|p| p.size).collect(),
            angle: pads().map(|p| if back { -p.angle } else { p.angle }).collect(),
            hole: pads().map(|p| p.hole).collect(),
            corners: pads().map(|p| match p.form {
                Form::Rect => true,
                Form::RoundRect(r) => r < 0.35,
                _ => false,
            }).collect(),
            net: pads().map(|p| p.net).collect(),
            at,
            of,
            cells,
            print: Print::of(pieces, back),
        }
    }

    fn near(&self, p: P, r: f64) -> impl Iterator<Item = usize> + '_ {
        let c = |v: f64| (v / CELL).floor() as i32;
        let (x, y) = (c(p.0 - r)..=c(p.0 + r), c(p.1 - r)..=c(p.1 + r));
        x.flat_map(move |x| y.clone().map(move |y| (x, y))).filter_map(|k| self.cells.get(&k)).flatten().copied().filter(move |n| (self.at[*n].0 - p.0).hypot(self.at[*n].1 - p.1) <= r)
    }

    /// Whether a pad lies there, of whatever size.
    fn covers(&self, p: P) -> bool {
        self.near(p, 2.0).any(|n| {
            let d = turned((p.0 - self.at[n].0, p.1 - self.at[n].1), -self.angle[n]);
            d.0.abs() < self.size[n].0 / 2.0 && d.1.abs() < self.size[n].1 / 2.0
        })
    }

    /// How far a pad seen is from one of a footprint turned by this, without its place: 0 is the same, above 1 is another one.
    fn unlike(&self, n: usize, p: &ShapePad, turn: f64) -> f64 {
        let (w, h) = self.size[n];
        let off = (self.angle[n] - p.angle - turn).rem_euclid(180.0);
        let square = p.round || (p.size.0 - p.size.1).abs() < 0.05;
        let size = if off < 20.0 || off > 160.0 || square { (w, h) } else if (off - 90.0).abs() < 20.0 { (h, w) } else { return 9.0 };
        let gap = |a: f64, b: f64| (a - b).abs() / (0.12 + 0.14 * b);
        let hole = match (self.hole[n], p.hole) {
            (Some(a), Some(b)) => (a - b).abs() / (0.15 + 0.12 * b),
            (None, None) => 0.0,
            // A pad with holes in it, or a hole that was not seen.
            (Some(a), None) => if a < w.min(h) * 0.6 { 0.6 } else { 9.0 },
            (None, Some(_)) => 1.2,
        };
        gap(size.0, p.size.0).max(gap(size.1, p.size.1)).max(hole)
    }
}

#[derive(Clone)]
struct Fit {
    shape: usize,
    turn: f64,
    at: P,
    pads: Vec<(usize, usize)>,
    gain: f64,
    print: Option<f64>,
}

/// `loose` is 1 for footprints as they are, more for those that were drawn a little differently.
fn lay(seen: &Seen, shape: &Shape, number: usize, loose: f64, taken: &[bool], out: &mut Vec<Fit>) {
    let pads = &shape.pads;
    let n = pads.len();
    if n > seen.at.len() {
        return;
    }
    // The pad that is unlike most others says most.
    let like = |p: &ShapePad| pads.iter().filter(|q| (p.size.0 - q.size.0).abs() + (p.size.1 - q.size.1).abs() < 0.1).count();
    let a = (0..n).min_by_key(|i| like(&pads[*i])).expect("has pads");
    let away = |i: usize, j: usize| (pads[i].at.0 - pads[j].at.0).hypot(pads[i].at.1 - pads[j].at.1);
    let b = (0..n).max_by(|i, j| away(a, *i).total_cmp(&away(a, *j))).expect("has pads");
    let most_gone = (n + 2) / 10;
    // Pads that grew together in the picture.
    let most_joined = if n < 6 { 0 } else { n / 4 };
    let slack = |i: usize, j: usize| (0.18 + away(i, j) * 0.004) * loose.sqrt();
    for s in (0..seen.at.len()).filter(|s| !taken[seen.of[*s]]) {
        let long = (pads[a].size.0 - pads[a].size.1).abs() > 0.1;
        let base = if long { seen.angle[s] - pads[a].angle } else { 0.0 };
        for k in 0..8 {
            let turn = (base + 45.0 * f64::from(k)).rem_euclid(360.0);
            if long && k % 2 == 1 || seen.unlike(s, &pads[a], turn) > loose {
                continue;
            }
            let turn = if (turn / 45.0 - (turn / 45.0).round()).abs() < 0.07 { ((turn / 45.0).round() * 45.0).rem_euclid(360.0) } else { turn };
            let place = |i: usize| {
                let d = turned((pads[i].at.0 - pads[a].at.0, pads[i].at.1 - pads[a].at.1), turn);
                (seen.at[s].0 + d.0, seen.at[s].1 + d.1)
            };
            let find = |i: usize| {
                let p = place(i);
                seen.near(p, slack(a, i)).filter(|m| !taken[seen.of[*m]] && seen.unlike(*m, &pads[i], turn) < 1.3 * loose).min_by(|x, y| {
                    let d = |m: usize| (seen.at[m].0 - p.0).hypot(seen.at[m].1 - p.1);
                    d(*x).total_cmp(&d(*y))
                })
            };
            if n < 5 && find(b).is_none() {
                continue;
            }
            let mut found: Vec<(usize, usize)> = Vec::with_capacity(n);
            let (mut gone, mut joined) = (0, 0);
            for i in 0..n {
                match if i == a { Some(s) } else { find(i) } {
                    Some(m) => found.push((m, i)),
                    None if seen.covers(place(i)) => joined += 1,
                    None => gone += 1,
                }
                if gone > most_gone || joined > most_joined {
                    break;
                }
            }
            if gone > most_gone || joined > most_joined || found.len() < 2 {
                continue;
            }
            // Best place and turn for all pads.
            let c = found.len() as f64;
            let (mut ms, mut mp) = ((0.0, 0.0), (0.0, 0.0));
            for (m, i) in &found {
                ms = (ms.0 + seen.at[*m].0 / c, ms.1 + seen.at[*m].1 / c);
                mp = (mp.0 + pads[*i].at.0 / c, mp.1 + pads[*i].at.1 / c);
            }
            let (mut dot, mut cross) = (0.0, 0.0);
            for (m, i) in &found {
                let q = turned((pads[*i].at.0 - mp.0, pads[*i].at.1 - mp.1), turn);
                let p = (seen.at[*m].0 - ms.0, seen.at[*m].1 - ms.1);
                dot += q.0 * p.0 + q.1 * p.1;
                cross += q.1 * p.0 - q.0 * p.1;
            }
            let more = cross.atan2(dot).to_degrees();
            let turn = if more.abs() < 2.0 && turn % 45.0 == 0.0 { turn } else { turn + more };
            let d = turned(mp, turn);
            let at = (ms.0 - d.0, ms.1 - d.1);
            let (mut off, mut size) = (0.0, 0.0);
            for (m, i) in &found {
                let q = turned(pads[*i].at, turn);
                off += ((seen.at[*m].0 - at.0 - q.0).hypot(seen.at[*m].1 - at.1 - q.1) / 0.1).powi(2) / c;
                size += seen.unlike(*m, &pads[*i], turn).powi(2) / c;
            }
            let (off, size) = (off / loose, size / loose.powi(2));
            if off > 2.5 || size > 1.0 {
                continue;
            }
            // Pads of others inside of it speak against it.
            let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
            for p in pads {
                lo = (lo.0.min(p.at.0), lo.1.min(p.at.1));
                hi = (hi.0.max(p.at.0), hi.1.max(p.at.1));
            }
            let middle = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
            let reach = (hi.0 - lo.0).hypot(hi.1 - lo.1) / 2.0;
            let d = turned(middle, turn);
            let inside = seen.near((at.0 + d.0, at.1 + d.1), reach).filter(|m| {
                let q = turned((seen.at[*m].0 - at.0, seen.at[*m].1 - at.1), -turn);
                q.0 > lo.0 - 0.05 && q.0 < hi.0 + 0.05 && q.1 > lo.1 - 0.05 && q.1 < hi.1 + 0.05 && !found.iter().any(|(f, _)| f == m)
            }).count();
            let print = (!shape.print.is_empty()).then(|| {
                let is = shape.print.iter().filter(|p| {
                    let q = turned(**p, turn);
                    seen.print.at((at.0 + q.0, at.1 + q.1))
                }).count() as f64 / shape.print.len() as f64;
                (is - seen.print.share) / (1.0 - seen.print.share).max(0.1)
            });
            let same_net = n == 2 && found.len() == 2 && seen.net[found[0].0] == seen.net[found[1].0] && seen.net[found[0].0] != Nets::NONE;
            // Four pads on two nets are rather two parts side by side.
            let pairs = n == 4 && found.len() == 4 && found.iter().all(|f| seen.hole[f.0].is_none() && seen.net[f.0] != Nets::NONE) && {
                let mut nets: Vec<u32> = found.iter().map(|f| seen.net[f.0]).collect();
                nets.sort_unstable();
                nets[0] == nets[1] && nets[2] == nets[3]
            };
            // The first pin of parts with wires is often the only square one.
            let forms = if found.iter().all(|f| pads[f.1].hole.is_some()) { found.iter().filter(|(m, i)| seen.corners[*m] != pads[*i].corners).count() } else { 0 };
            let gain = found.len() as f64 - (forms as f64 * 0.15).min(0.6) - (loose - 1.0) * 0.4 - if pairs { 1.4 } else { 0.6 } - shape.rare
                - gone as f64
                + joined as f64 * 0.5
                - (off * 0.25 + size * 0.5)
                - (inside as f64 * 0.5).min(2.0)
                - if same_net { 0.7 } else { 0.0 }
                // Four pads without the outline around them are mostly two small parts side by side.
                - if n == 4 && found.iter().all(|f| seen.hole[f.0].is_none()) && print.unwrap_or(0.0) < 0.3 { 0.9 } else { 0.0 }
                + print.map_or(-0.1, |p| {
                    // Each millimetre of print that is not there says more than one that is.
                    let long = shape.print.len() as f64 * 0.1;
                    // A single dot can be anything.
                    if long < 0.6 {
                        return -0.1;
                    }
                    (long * (p.max(0.0) * 0.3 - (1.0 - p.max(0.0)) * 0.8)).clamp(-(0.4 * n as f64).max(1.0), 1.2)
                });
            if gain > 0.0 {
                out.push(Fit { shape: number, turn: turn.rem_euclid(360.0), at, pads: found, gain, print });
            }
        }
    }
}

/// The parts that explain the pads best. Each pad belongs to one at most.
pub fn find(pieces: &Pieces, shapes: &[Shape]) -> Vec<Part> {
    let mut out = Vec::new();
    let mut taken = vec![false; pieces.pads.len()];
    let sides = [Seen::of(pieces, false), Seen::of(pieces, true)];
    // What is sure first. Two pads alone say little, so they wait for what else could have them.
    pass(pieces, shapes, &sides, 1.0, 1.0, &mut taken, &mut out);
    pass(pieces, shapes, &sides, 2.8, 0.7, &mut taken, &mut out);
    plain(pieces, &sides, true, &mut taken, &mut out);
    pass(pieces, shapes, &sides, 1.0, 0.0, &mut taken, &mut out);
    plain(pieces, &sides, false, &mut taken, &mut out);
    out
}

/// Parts that no library has: two equal pads beside each other, and rows of equal pads.
fn plain(pieces: &Pieces, sides: &[Seen; 2], rows: bool, taken: &mut [bool], out: &mut Vec<Part>) {
    for (side, seen) in sides.iter().enumerate() {
        let free = |taken: &[bool]| (0..seen.at.len()).filter(|n| !taken[seen.of[*n]]).collect::<Vec<_>>();
        let like = |a: usize, b: usize| {
            let gap = |a: f64, b: f64| (a - b).abs() < 0.12 + 0.1 * a.max(b);
            let off = (seen.angle[a] - seen.angle[b]).rem_euclid(180.0);
            (off < 5.0 || off > 175.0) && gap(seen.size[a].0, seen.size[b].0) && gap(seen.size[a].1, seen.size[b].1) && seen.hole[a].is_some() == seen.hole[b].is_some()
        };
        let mut add = |pads: Vec<usize>, taken: &mut [bool], rare: f64| {
            pads.iter().for_each(|m| taken[seen.of[*m]] = true);
            let n = pads.len() as f64;
            let at = pads.iter().fold((0.0, 0.0), |s, m| (s.0 + pieces.pads[seen.of[*m]].at.0 / n, s.1 + pieces.pads[seen.of[*m]].at.1 / n));
            out.push(Part {
                id: String::new(), alike: Vec::new(), back: side == 1, at, angle: 0.0,
                pads: pads.iter().enumerate().map(|(k, m)| (seen.of[*m], (k + 1).to_string())).collect(),
                gain: rare, print: None, label: Vec::new(), turns: true, loose: true,
            });
        };
        // Rows: from each pad along its nearest equal neighbour, as far as the steps stay the same.
        while rows {
            let all = free(taken);
            let mut best: Vec<usize> = Vec::new();
            for &a in &all {
                for &b in all.iter().filter(|b| **b != a && like(a, **b)) {
                    let step = (seen.at[b].0 - seen.at[a].0, seen.at[b].1 - seen.at[a].1);
                    let long = step.0.hypot(step.1);
                    if long > 6.0 || long < 0.25 {
                        continue;
                    }
                    let mut row = vec![a, b];
                    while let Some(next) = {
                        let last = seen.at[row[row.len() - 1]];
                        let p = (last.0 + step.0, last.1 + step.1);
                        seen.near(p, 0.12 + long * 0.04).find(|m| !taken[seen.of[*m]] && !row.contains(m) && like(a, *m))
                    } {
                        row.push(next);
                    }
                    if row.len() > best.len() {
                        best = row;
                    }
                }
            }
            if best.len() < 3 {
                break;
            }
            // The first pin of parts with wires is the square one.
            let square = |m: usize| matches!(pieces.pads[seen.of[m]].form, Form::Rect | Form::RoundRect(_));
            if !square(best[0]) && square(best[best.len() - 1]) {
                best.reverse();
            }
            add(best, taken, 0.2);
        }
        if rows {
            continue;
        }
        // Pairs: each is the nearest equal one of the other.
        let all = free(taken);
        let near = |a: usize| all.iter().copied().filter(|b| *b != a && like(a, *b)).map(|b| (b, (seen.at[a].0 - seen.at[b].0).hypot(seen.at[a].1 - seen.at[b].1))).min_by(|x, y| x.1.total_cmp(&y.1));
        let pairs: Vec<(usize, usize)> = all.iter().filter_map(|a| {
            let (b, d) = near(*a)?;
            let big = seen.size[*a].0.max(seen.size[*a].1);
            let differ = seen.net[*a] == Nets::NONE || seen.net[*a] != seen.net[b];
            (b > *a && d < (big * 5.0).min(25.0) && differ && near(b)?.0 == *a).then_some((*a, b))
        }).collect();
        for (a, b) in pairs {
            add(vec![a, b], taken, 0.1);
        }
    }
}

fn pass(pieces: &Pieces, shapes: &[Shape], sides: &[Seen; 2], loose: f64, least: f64, taken: &mut [bool], out: &mut Vec<Part>) {
    let mut all: Vec<(bool, Fit)> = Vec::new();
    for (side, seen) in sides.iter().enumerate() {
        let fits: Vec<Fit> = shapes.par_iter().enumerate().filter(|(_, s)| loose == 1.0 || s.pads.len() > 2).flat_map_iter(|(n, s)| {
            let mut out = Vec::new();
            lay(seen, s, n, loose, taken, &mut out);
            out
        }).collect();
        all.extend(fits.into_iter().filter(|f| f.pads.len() > 2 || f.gain > least).map(|f| (side == 1, f)));
    }
    all.sort_by(|a, b| b.1.gain.total_cmp(&a.1.gain).then_with(|| shapes[a.1.shape].id.cmp(&shapes[b.1.shape].id)));
    // For each pad all that could stand on it, so that several small parts can beat a large one.
    let mut on: Vec<Vec<usize>> = vec![Vec::new(); pieces.pads.len()];
    for (n, (back, f)) in all.iter().enumerate() {
        f.pads.iter().for_each(|(m, _)| on[sides[usize::from(*back)].of[*m]].push(n));
    }
    let several = |n: usize, taken: &[bool]| {
        let (back, f) = &all[n];
        let seen = &sides[usize::from(*back)];
        if !(4..=8).contains(&f.pads.len()) {
            return false;
        }
        let of = |f: &Fit| f.pads.iter().map(|(m, _)| *m).collect::<Vec<_>>();
        let whole = of(f);
        let mut small: Vec<usize> = whole.iter().flat_map(|m| &on[seen.of[*m]]).copied().filter(|k| *k > n && all[*k].0 == *back && all[*k].1.pads.len() < f.pads.len()).collect();
        small.sort_unstable();
        small.dedup();
        // Each pad needs one: the first that has none yet takes each of its chances in turn.
        fn best(whole: &[usize], small: &[(Vec<usize>, f64)], used: &mut Vec<usize>, tries: &mut usize) -> f64 {
            let Some(next) = whole.iter().find(|m| !used.contains(m)) else { return 0.0 };
            let mut top = -99.0;
            for (own, gain) in small.iter().filter(|s| s.0.contains(next)) {
                if *tries == 0 {
                    break;
                }
                if own.iter().any(|m| used.contains(m)) {
                    continue;
                }
                *tries -= 1;
                let before = used.len();
                used.extend(own);
                top = f64::max(top, gain + best(whole, small, used, tries));
                used.truncate(before);
            }
            top
        }
        // What lies partly outside takes the chance from others there.
        let small: Vec<(Vec<usize>, f64)> = small.into_iter().map(|k| (of(&all[k].1), all[k].1.gain)).filter(|(own, _)| !own.iter().any(|m| taken[seen.of[*m]]))
            .map(|(own, gain)| { let share = own.iter().filter(|m| whole.contains(m)).count() as f64 / own.len() as f64; (own, gain * share) }).collect();
        best(&whole, &small, &mut Vec::new(), &mut 400) > f.gain + if whole.len() > 4 { 0.3 } else if shapes[f.shape].id.starts_with("Crystal") || shapes[f.shape].id.starts_with("Oscill") { -0.4 } else { 0.0 }
    };
    for (n, (back, f)) in all.iter().enumerate() {
        let seen = &sides[usize::from(*back)];
        if f.pads.iter().any(|(m, _)| taken[seen.of[*m]]) {
            continue;
        }
        if several(n, taken) {
            continue;
        }
        f.pads.iter().for_each(|(m, _)| taken[seen.of[*m]] = true);
        // The same pads the other way round, or other footprints on them.
        let mut same: Vec<usize> = f.pads.iter().map(|(m, _)| *m).collect();
        same.sort_unstable();
        let (mut turns, mut alike) = (false, shapes[f.shape].alike.clone());
        for (_, g) in all[n + 1..].iter().take_while(|(_, g)| g.gain > f.gain - 0.25).filter(|(b, g)| b == back && g.pads.len() == f.pads.len()) {
            let mut other: Vec<usize> = g.pads.iter().map(|(m, _)| *m).collect();
            other.sort_unstable();
            if other == same {
                if g.shape == f.shape { turns = true } else if !alike.contains(&shapes[g.shape].id) { alike.push(shapes[g.shape].id.clone()) }
            }
        }
        let shape = &shapes[f.shape];
        out.push(Part {
            id: shape.id.clone(),
            alike,
            back: *back,
            at: if *back { (pieces.wide - f.at.0, f.at.1) } else { f.at },
            angle: if *back { (180.0 - f.turn).rem_euclid(360.0) } else { f.turn },
            pads: f.pads.iter().map(|(m, i)| (seen.of[*m], shape.pads[*i].number.clone())).collect(),
            gain: f.gain,
            print: f.print,
            label: shape.label.iter().flat_map(|l| {
                let n = shape.pads.len() as f64;
                let middle = shape.pads.iter().fold((0.0, 0.0), |s, p| (s.0 + p.at.0 / n, s.1 + p.at.1 / n));
                [0.0, 180.0].into_iter().take(1 + usize::from(turns)).map(move |t| {
                    let d = turned((l.0 - middle.0, l.1 - middle.1), f.turn + t);
                    let m = turned(middle, f.turn);
                    let at = (f.at.0 + m.0 + d.0, f.at.1 + m.1 + d.1);
                    if *back { (pieces.wide - at.0, at.1) } else { at }
                })
            }).collect(),
            turns,
            loose: loose > 1.0,
        });
    }
}
