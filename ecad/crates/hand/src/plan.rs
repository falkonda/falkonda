//! What the page knows of a board.

use crate::path::{self, Corner};
use ecad_board::{Board, Footprint, Geometry, Layer, NetId, Pad, PadKind};
use ecad_drawing::{Body, body, letters, mark};
use ecad_geom::{Angle, Pt, Rect, Vec2};
use ecad_scene::{Scene, Source, Surface};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Curves of the board's edge may be this far off.
const ERROR: i32 = 5_000;
/// Legs closer together than this want a fine tip and patience.
const FINE: f64 = 0.8;
/// A pad that lies this far inside of a body can't be reached by an iron.
const HIDDEN: i32 = 150_000;

#[derive(Serialize, Clone, Debug)]
pub struct Plan {
    pub name: String,
    pub title: String,
    pub revision: String,
    pub date: String,
    /// Width and height, in micrometres. All places are from the upper left corner of it.
    pub size: [i64; 2],
    /// The board without its holes.
    pub shape: String,
    /// Holes of pads.
    pub holes: String,
    /// Front and back.
    pub sides: [Side; 2],
    pub nets: Vec<String>,
    /// The board as such comes first, without a name.
    pub variants: Vec<Variant>,
    pub fields: Vec<String>,
    pub parts: Vec<Part>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Side {
    pub lines: Vec<(i64, String)>,
    pub areas: String,
    /// Tracks and vias: net, width and way.
    pub tracks: Vec<(u32, i64, String)>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Variant {
    pub name: String,
    pub says: String,
    pub lines: Vec<Line>,
}

/// In the order in which one solders by hand.
#[derive(Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    /// Pads lie below it.
    Hot,
    Fine,
    Flat,
    Through,
    /// Nothing of it is soldered: screws, marks.
    Loose,
    /// Do not fit.
    Not,
}

/// Parts that are the same.
#[derive(Serialize, Clone, Debug)]
pub struct Line {
    pub step: Step,
    pub value: String,
    pub package: String,
    /// The number of a field among [`Plan::fields`], and what it says.
    pub more: Vec<(usize, String)>,
    /// Among [`Plan::parts`].
    pub parts: Vec<usize>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Part {
    pub name: String,
    /// Stays the same when the board changes.
    pub id: String,
    /// 0 for the front, 1 for the back.
    pub side: usize,
    /// Place and angle, as the position file has them, in millimetres.
    pub at: [f64; 3],
    /// Left, top, right, bottom.
    pub bounds: [i64; 4],
    /// The corners of the box that is turned as the part is.
    pub corners: [path::At; 4],
    pub body: String,
    pub pads: Vec<PadShape>,
    /// What stands on the pads that tell which way round it goes.
    pub sign: String,
    pub first: Vec<usize>,
    /// That in words.
    pub says: String,
    /// Its name can be read on the board.
    pub printed: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct PadShape {
    pub number: String,
    pub net: u32,
    /// 1 on the front, 2 on the back, 3 on both.
    pub on: u8,
    pub shape: String,
    pub at: path::At,
}

/// Whether somebody puts this part on, or decides not to.
fn is_part(f: &Footprint) -> bool {
    !f.has_attribute("virtual") && (ecad_fab::is_placed(f) || !f.has_attribute("exclude_from_bom"))
}

fn is_soldered(p: &Pad) -> bool {
    p.kind != PadKind::Mechanical && [Layer::F_CU, Layer::B_CU].iter().any(|l| p.layers.contains(*l))
}

/// Millimetres between the two pads that are closest to each other.
fn pitch(f: &Footprint) -> f64 {
    let pads: Vec<&Pad> = f.pads.iter().filter(|p| p.kind == PadKind::Smd && is_soldered(p)).collect();
    if pads.len() < 4 {
        return f64::MAX;
    }
    let mut least = f64::MAX;
    for (i, a) in pads.iter().enumerate() {
        for b in pads[i + 1..].iter().filter(|b| b.number != a.number) {
            let d = (a.position - b.position).vec();
            least = least.min(d.x.hypot(d.y) / 1e6);
        }
    }
    least
}

/// The box round a body as the part itself lies, from its own middle. A chip that is turned by 45° has a box far
/// larger than itself on the board.
fn own_box(f: &Footprint, body: &Body) -> Rect {
    Rect::of(body.lines.iter().flatten().map(|p| own(f, *p)))
}

fn own(f: &Footprint, p: Pt) -> Pt {
    (p - f.transform.translate).vec().rotated(Angle(-f.transform.rotate.0)).round()
}

fn step(f: &Footprint, body: &Body) -> Step {
    if f.has_attribute("dnp") {
        return Step::Not;
    }
    let name = f.lib_id.rsplit(':').next().unwrap_or("");
    let is_bare = ["TestPoint_Pad", "Fiducial"].iter().any(|n| name.starts_with(n));
    if is_bare || !f.pads.iter().any(is_soldered) {
        return Step::Loose;
    }
    let inner = own_box(f, body).grown(-HIDDEN);
    let is_below = |p: &Pad| {
        let half = p.stack.on(f.side).size.vec().scaled(0.5);
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().all(|(x, y)| {
            let corner = Vec2::new(x * half.x, y * half.y).rotated(p.angle).round();
            inner.contains(own(f, p.position + corner))
        })
    };
    // Pads that carry only paste are pieces of a larger one.
    let flat = || f.pads.iter().filter(|p| p.kind == PadKind::Smd && is_soldered(p));
    if body.is_drawn && flat().count() > 2 && flat().any(is_below) {
        return Step::Hot;
    }
    if f.pads.iter().any(|p| p.kind == PadKind::ThroughHole) && flat().count() < 3 {
        return Step::Through;
    }
    if pitch(f) < FINE { Step::Fine } else { Step::Flat }
}

/// Which way round it goes, for somebody who holds it with tweezers.
fn way(f: &Footprint, sign: &str, is_usual: bool) -> String {
    let kind = letters(f.reference());
    let name = f.lib_id.rsplit(':').next().unwrap_or("");
    let is_lamp = name.starts_with("LED") || kind == "LED";
    let mut says = match sign {
        "K" if is_lamp => "The cathode goes to the pad marked K. Makers show it in different ways, so look at the data sheet of your LED".to_owned(),
        "K" => "The cathode, the end with the stripe, goes to the pad marked K".to_owned(),
        "+" if kind == "C" => "Plus goes to the pad marked +. The stripe is plus on tantalum parts, and minus on cans".to_owned(),
        "+" => "Plus goes to the pad marked +".to_owned(),
        "" if kind == "R" || kind == "FB" || name.starts_with("C_") || name.starts_with("R_") => "It can go either way round".to_owned(),
        "" => "The design marks no first pin. If it matters, look at the data sheet".to_owned(),
        first => format!("Pin {first} goes to the pad marked {first}. On chips a dot or a notch shows it"),
    };
    if is_usual {
        says += ". The design doesn’t name the pins, so this is only what is usual";
    }
    says
}

struct Drawn<'a> {
    board: &'a Board,
    scene: Scene,
    /// The items of pads in the scene, by footprint and pad.
    items: HashMap<(u32, u32), u32>,
    corner: Corner,
}

impl Drawn<'_> {
    fn pad(&self, footprint: usize, pad: usize, side: Layer) -> String {
        let item = self.items.get(&(footprint as u32, pad as u32));
        let sheet = self.scene.sheet(Surface::Layer(side));
        item.zip(sheet).map(|(i, s)| path::item(s, *i, self.corner)).unwrap_or_default()
    }

    fn part(&self, i: usize, f: &Footprint, body: &Body, id: String) -> Part {
        let c = self.corner;
        let mark = mark(self.board, f);
        let mut lines = String::new();
        for l in &body.lines {
            path::line(&mut lines, l.iter().map(|p| c.at(*p)), false);
        }
        let mut pads = Vec::new();
        let mut first = Vec::new();
        for (k, p) in f.pads.iter().enumerate().filter(|(_, p)| is_soldered(p)) {
            let on = u8::from(p.layers.contains(Layer::F_CU)) + 2 * u8::from(p.layers.contains(Layer::B_CU));
            let side = if on == 3 { f.side } else if on == 2 { Layer::B_CU } else { Layer::F_CU };
            if mark.as_ref().is_some_and(|m| m.pads.contains(&k)) {
                first.push(pads.len());
            }
            let at = c.at(ecad_shape::item::pad_center(p, p.stack.on(side)));
            pads.push(PadShape { number: p.number.clone(), net: p.net.0, on, shape: self.pad(i, k, side), at });
        }
        let (a, b) = (c.at(body.bounds.min), c.at(body.bounds.max));
        let (sign, is_usual) = mark.filter(|_| !first.is_empty()).map_or((String::new(), false), |m| (m.sign, m.is_usual));
        let silk = if f.side == Layer::B_CU { Layer::B_SILK } else { Layer::F_SILK };
        let is_name = |t: &ecad_board::Text| t.field.as_deref() == Some("Reference") || t.text.contains("${REFERENCE}");
        Part {
            name: ecad_fab::name_of(self.board, f),
            id,
            side: usize::from(f.side == Layer::B_CU),
            at: ecad_fab::placement_of(f),
            bounds: [a[0], a[1], b[0], b[1]],
            corners: {
                let r = own_box(f, body);
                let to = |x: i32, y: i32| c.um(Pt { x, y }.vec().rotated(f.transform.rotate) + f.transform.translate.vec());
                [to(r.min.x, r.min.y), to(r.max.x, r.min.y), to(r.max.x, r.max.y), to(r.min.x, r.max.y)]
            },
            body: lines,
            pads,
            says: way(f, &sign, is_usual),
            sign,
            first,
            printed: f.texts.iter().any(|t| t.visible && t.layer == silk && is_name(t)),
        }
    }

    fn tracks(&self, side: Layer) -> Vec<(u32, i64, String)> {
        let mut all: BTreeMap<(u32, i64), String> = BTreeMap::new();
        let um = |v: i32| (i64::from(v) + 500) / 1000;
        for t in self.board.tracks.iter().filter(|t| t.layer == side) {
            let points = match t.arc() {
                Some(arc) => ecad_scene::path(&Geometry::Arc(arc)).0,
                None => vec![t.start, t.end],
            };
            let points: Vec<_> = points.iter().map(|p| self.corner.at(*p)).collect();
            path::stroke(all.entry((t.net.0, um(t.width))).or_default(), &points);
        }
        for v in self.board.vias.iter().filter(|v| v.layers().contains(side)) {
            path::stroke(all.entry((v.net.0, um(v.size_on(side)))).or_default(), &[self.corner.at(v.position)]);
        }
        all.into_iter().map(|((net, width), way)| (net, width, way)).collect()
    }
}

/// The lines of one variant. `at` tells which part a footprint is.
fn lines(board: &Board, bodies: &[Option<Body>], heights: &[f64], at: &[usize], fields: &mut Vec<String>) -> Vec<Line> {
    let mut out: Vec<(Line, f64)> = Vec::new();
    // Those that are fitted and those that are not never share a line.
    for is_out in [false, true] {
        let (names, found) = ecad_fab::lines_of(board, |f| is_part(f) && f.has_attribute("dnp") == is_out);
        let names: Vec<usize> = names
            .into_iter()
            .map(|n| {
                fields.iter().position(|f| f == n).unwrap_or_else(|| {
                    fields.push(n.to_owned());
                    fields.len() - 1
                })
            })
            .collect();
        for l in found {
            let first = l.of[0];
            let Some(body) = &bodies[first] else { continue };
            let more = names.iter().copied().zip(l.more).filter(|(_, v)| !v.is_empty()).collect();
            let line = Line {
                step: step(&board.footprints[first], body),
                value: l.value,
                package: l.package.to_owned(),
                more,
                parts: l.of.iter().map(|i| at[*i]).collect(),
            };
            out.push((line, heights[first]));
        }
    }
    // Low parts first, or the tall ones are in the way. Those of a height stay in the order of their names.
    out.sort_by(|(a, x), (b, y)| a.step.cmp(&b.step).then(x.total_cmp(y)));
    out.into_iter().map(|(l, _)| l).collect()
}

impl Plan {
    /// All variants of the board, or only the chosen one if there is one.
    pub fn new(board: &Board, name: &str, date: &str) -> Plan {
        let count = board.footprints.len();
        let bodies: Vec<Option<Body>> = board.footprints.iter().map(|f| is_part(f).then(|| body(f, f.side))).collect();
        let scene = ecad_scene::build(board);
        let shape = ecad_shape::closed::board_outline(board, ERROR).area;
        let edge = Rect::of(shape.rings().flatten().copied());
        let mut bounds = bodies.iter().flatten().filter(|b| !b.bounds.is_empty()).fold(edge, |r, b| r.union(b.bounds));
        for p in board.footprints.iter().filter(|f| is_part(f)).flat_map(|f| &f.pads) {
            bounds = bounds.union(Rect::of([p.position]));
        }
        if bounds.is_empty() {
            bounds = Rect::of([Pt { x: 0, y: 0 }, Pt { x: 10_000_000, y: 10_000_000 }]);
        }
        let corner = Corner(bounds.min);
        let items = scene.items.iter().enumerate().filter_map(|(i, it)| match it.source {
            Source::Pad { footprint, pad } => Some(((footprint, pad), i as u32)),
            _ => None,
        });
        let drawn = Drawn { board, items: items.collect(), scene, corner };

        let mut known = HashSet::new();
        let mut id = |f: &Footprint| {
            let id = board.id_of(f.node).filter(|i| !i.is_empty()).unwrap_or(f.reference()).to_owned();
            let free = std::iter::once(id.clone()).chain((2..).map(|n| format!("{id} {n}"))).find(|i| !known.contains(i));
            let id = free.unwrap_or(id);
            known.insert(id.clone());
            id
        };
        let (mut parts, mut at) = (Vec::new(), vec![usize::MAX; count]);
        for (i, (f, body)) in board.footprints.iter().zip(&bodies).enumerate() {
            let Some(body) = body else { continue };
            at[i] = parts.len();
            parts.push(drawn.part(i, f, body, id(f)));
        }

        let heights: Vec<f64> = ecad_space::heights(board).iter().map(|h| h.mm).collect();
        let mut fields = Vec::new();
        let mut variants = Vec::new();
        let mut add = |b: &Board| {
            let lines = lines(b, &bodies, &heights, &at, &mut fields);
            variants.push(Variant { name: b.variant().to_owned(), says: b.variant_description().to_owned(), lines });
        };
        add(board);
        if board.variant().is_empty() && !board.variants().is_empty() {
            let mut other = board.clone();
            for v in board.variants() {
                if other.choose_variant(&v.name) {
                    add(&other);
                }
            }
        }

        let about = ecad_drawing::About::new(board, name, date);
        let (w, h) = bounds.size();
        let mut outline = String::new();
        for r in shape.rings() {
            path::line(&mut outline, r.iter().map(|p| corner.at(*p)), true);
        }
        let mut holes = String::new();
        for s in [Surface::PlatedHoles, Surface::BareHoles] {
            let Some(sheet) = drawn.scene.sheet(s) else { continue };
            let mut last = None;
            for item in sheet.bars.iter().map(|b| b.item).filter(|i| last.replace(*i) != Some(*i)) {
                if matches!(drawn.scene.items[item as usize].source, Source::Pad { .. }) {
                    holes += &path::item(sheet, item, corner);
                }
            }
        }
        let side = |silk: Layer, copper: Layer| {
            let (lines, areas) = drawn.scene.sheet(Surface::Layer(silk)).map(|s| path::sheet(s, corner)).unwrap_or_default();
            Side { lines, areas, tracks: drawn.tracks(copper) }
        };
        Plan {
            name: name.to_owned(),
            title: about.name,
            revision: about.revision,
            date: date.to_owned(),
            size: [w / 1000 + 1, h / 1000 + 1],
            shape: outline,
            holes,
            sides: [side(Layer::F_SILK, Layer::F_CU), side(Layer::B_SILK, Layer::B_CU)],
            nets: board.nets.iter().enumerate().map(|(i, n)| if i == NetId::NONE.0 as usize { String::new() } else { ecad_fab::unescape(n) }).collect(),
            variants,
            fields,
            parts,
        }
    }

    /// How many parts are put on, and how many are left out, in the first variant.
    pub fn count(&self) -> [usize; 2] {
        let of = |is_out: bool| self.variants[0].lines.iter().filter(|l| (l.step == Step::Not) == is_out).map(|l| l.parts.len()).sum();
        [of(false), of(true)]
    }
}
