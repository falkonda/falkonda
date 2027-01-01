//! Patterns as footprints. Everything in here is as if the part stood at the origin and was not
//! turned.

use ecad_say::word;
use crate::design::{Bore, Kind, Lettering, Pad, PadForm, Pattern, Place, Shape};
use ecad_geom::{Angle, Arc, Chain, Fill, Geometry, HAlign, Nm, Pt, VAlign, pt};
use ecad_import::board::{self, *};
use ecad_import::{Level, Report, file_name, letters};
use ecad_poly::{Polygon, Segment};

/// The sizes of letters made of lines.
#[derive(Clone, Copy, Debug)]
pub struct Letters {
    /// Of capitals.
    pub high: Nm,
    pub pen: Nm,
    /// Of the room for a line.
    pub line: Nm,
    /// How far the middle of capitals is above the middle of the room.
    pub rise: Nm,
}

impl Letters {
    /// `size` is in points.
    pub fn new(size: f64) -> Letters {
        let em = size.clamp(0.5, 500.0) * POINT;
        let of = |k: f64| (em * k).round() as Nm;
        Letters { high: of(CAPITAL), pen: of(PEN), line: of(LINE), rise: of(RISE) }
    }

    /// Width and height for a text that is this wide with its pen.
    pub fn fitted(self, words: &str, width: Option<Nm>) -> Pt {
        self.scaled(words, width, 1.0)
    }

    fn scaled(self, words: &str, width: Option<Nm>, scale: f64) -> Pt {
        let mut wide = f64::from(self.high) * scale;
        let style = ecad_text::Style {
            size: pt(wide as Nm, self.high),
            pen: 0,
            angle: Angle::ZERO,
            mirror: false,
            italic: false,
            h_align: ecad_text::Align::Center,
            v_align: ecad_text::Align::Center,
            line_spacing: 1.0,
        };
        let room = ecad_text::bounds(words, Pt::default(), &style);
        let own = room.max.x - room.min.x;
        if let Some(width) = width.filter(|w| *w > 0 && own > 0) {
            // Other letters are a little wider or narrower, but not by much more than this.
            wide *= (f64::from(width - self.pen) / f64::from(own)).clamp(0.6, 1.6);
        }
        pt(wide.round() as Nm, self.high)
    }
}

/// Points (1/72 inch) in nanometres.
const POINT: f64 = 25_400_000.0 / 72.0;
/// Of letters made of lines: how high capitals are, how thick the pen is and how high the room
/// for a line is, for the size of the text. Measured in Gerber files of DipTrace.
const CAPITAL: f64 = 0.7235;
const PEN: f64 = 0.1112;
const LINE: f64 = 1.2986;
/// How far the middle of capitals is above the middle of the room for the line.
const RISE: f64 = 0.0412;

/// How round lines may be off where they become straight ones.
pub const ERROR: f64 = 5_000.0;

/// Widths of lines that have none of their own.
#[derive(Clone, Copy, Debug)]
pub struct Pens {
    pub pattern: Nm,
    pub courtyard: Nm,
}

impl Default for Pens {
    fn default() -> Pens {
        Pens { pattern: 250_000, courtyard: 50_000 }
    }
}

impl Lettering {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// How high the room for one line is.
    pub fn line(&self) -> Nm {
        Letters::new(self.size).line
    }

    /// The text at a place in its room, which is the middle unless it says so. As wide as it is
    /// there.
    pub fn text(&self, at: Pt, width: Option<Nm>, layer: Layer) -> Text {
        let l = Letters::new(self.size);
        let words = letters::plain(self.text.trim_end());
        let size = l.scaled(&words, width, self.scale.clamp(0.1, 10.0));
        let lines = words.lines().count().max(1) as Nm;
        let half = (l.line + (lines - 1) * l.line * 6 / 5) / 2;
        let rise = pt(0, -l.rise - half * self.side[1] as Nm).rotated(self.angle);
        Text {
            angle: self.angle,
            size,
            thickness: Some(l.pen),
            mirror: self.mirror.unwrap_or(layer.is_back()),
            knockout: self.inverted,
            h_align: match self.side[0] {
                0 => HAlign::Center,
                1.. => HAlign::Right,
                _ => HAlign::Left,
            },
            v_align: VAlign::Center,
            ..Text::new(words, at + rise, layer)
        }
    }
}

/// The corners of a rectangle around two points.
pub fn corners(a: Pt, b: Pt) -> [Pt; 4] {
    [pt(a.x.min(b.x), a.y.min(b.y)), pt(a.x.max(b.x), a.y.min(b.y)), pt(a.x.max(b.x), a.y.max(b.y)), pt(a.x.min(b.x), a.y.max(b.y))]
}

/// A shape that is round at its narrow ends, or a circle.
pub fn round(a: Pt, b: Pt) -> Option<Geometry> {
    let [p, _, q, _] = corners(a, b);
    let (w, h) = (q.x - p.x, q.y - p.y);
    let r = w.min(h) / 2;
    if r <= 0 {
        return (w.max(h) > 0).then_some(Geometry::Line(p, q));
    }
    if (w - h).abs() <= 2 {
        return Some(Geometry::Circle { center: pt(p.x + r, p.y + r), radius: r });
    }
    let mut c = Chain::default();
    if w > h {
        c.push_arc(Arc { start: pt(q.x - r, p.y), mid: pt(q.x, p.y + r), end: pt(q.x - r, q.y) });
        c.push_arc(Arc { start: pt(p.x + r, q.y), mid: pt(p.x, p.y + r), end: pt(p.x + r, p.y) });
    } else {
        c.push_arc(Arc { start: pt(q.x, q.y - r), mid: pt(p.x + r, q.y), end: pt(p.x, q.y - r) });
        c.push_arc(Arc { start: pt(p.x, p.y + r), mid: pt(p.x + r, p.y), end: pt(q.x, p.y + r) });
    }
    Some(Geometry::Polygon(c))
}

/// An arc through three points, or a line if they are in a row.
pub fn arc(start: Pt, mid: Pt, end: Pt) -> Option<Geometry> {
    let v = |a: Pt, b: Pt| (f64::from(b.x) - f64::from(a.x), f64::from(b.y) - f64::from(a.y));
    let ((ax, ay), (bx, by)) = (v(start, mid), v(start, end));
    let height = (ax * by - ay * bx).abs() / bx.hypot(by).max(1.0);
    if start == mid || mid == end || start == end || height < 100.0 {
        return (start != end).then_some(Geometry::Line(start, end));
    }
    Some(Geometry::Arc(Arc { start, mid, end }))
}

impl Shape {
    /// What is drawn, but for texts and pictures. The flag says if it is filled.
    pub fn geometry(&self) -> Vec<(Geometry, bool)> {
        let p = &self.points;
        let one = |g: Option<Geometry>, filled: bool| g.map(|g| (g, filled)).into_iter().collect();
        let polygon = |p: Vec<Pt>| Some(Geometry::Polygon(Chain::from_points(p)));
        match (self.kind, &p[..]) {
            (Kind::Line, [a, b, ..]) => one((a != b).then_some(Geometry::Line(*a, *b)), false),
            (Kind::Arc, [a, b, c, ..]) => one(arc(*a, *b, *c), false),
            (Kind::Rect, [a, b, ..]) => one(polygon(corners(*a, *b).to_vec()), false),
            (Kind::FilledRect, [a, b, ..]) => one(polygon(corners(*a, *b).to_vec()), true),
            (Kind::Round, [a, b, ..]) => one(round(*a, *b), false),
            (Kind::FilledRound, [a, b, ..]) => one(round(*a, *b), true),
            (Kind::Polyline, _) => {
                let lines = p.windows(2).filter(|w| w[0] != w[1]);
                lines.map(|w| (Geometry::Line(w[0], w[1]), false)).collect()
            }
            (Kind::Polygon, [_, _, _, ..]) => one(polygon(p.clone()), true),
            _ => Vec::new(),
        }
    }

    pub fn drawings(&self, layer: Layer, usual: Nm) -> Vec<Drawing> {
        let width = self.width.filter(|w| *w > 0).unwrap_or(usual);
        let each = self.geometry().into_iter().map(|(g, filled)| Drawing {
            fill: if filled { Fill::Solid } else { Fill::None },
            ..Drawing::line(g, if filled { 0 } else { width }, layer)
        });
        each.collect()
    }

    /// The area inside of a shape, for places where something is not allowed.
    pub fn area(&self) -> Option<Chain> {
        let mut geometry = self.geometry().into_iter();
        match (geometry.next()?.0, geometry.len()) {
            (Geometry::Polygon(c), 0) => Some(c),
            (Geometry::Circle { center: c, radius: r }, 0) => {
                let at = |x: Nm, y: Nm| c + pt(x * r, y * r);
                let mut out = Chain::default();
                out.push_arc(Arc { start: at(-1, 0), mid: at(0, -1), end: at(1, 0) });
                out.push_arc(Arc { start: at(1, 0), mid: at(0, 1), end: at(-1, 0) });
                Some(out)
            }
            _ if self.kind == Kind::Polyline && self.points.len() > 2 => {
                Some(Chain::from_points(self.points.clone()))
            }
            _ => None,
        }
    }
}

/// An area where something is not allowed.
pub fn keepout(place: Place, area: Chain, layers: LayerSet) -> Zone {
    let is_part = place == Place::PartKeepout;
    Zone {
        keepout: Some(Keepout {
            tracks: !is_part,
            vias: !is_part,
            pads: false,
            copper: !is_part,
            footprints: is_part,
        }),
        ..Zone::new(vec![area], layers)
    }
}

/// The line around a round or half round pad.
pub fn copper_ring(form: PadForm, size: Pt) -> Vec<Pt> {
    let (w, h) = (size.x, size.y);
    match form {
        PadForm::D => {
        // Half round, half square.
        let r = w.min(h) / 2;
        let (x, y) = (w / 2, h / 2);
        let mut c = Chain::default();
        if w >= h {
            c.push(pt(-x, y));
            c.push(pt(-x, -y));
            c.push_arc(Arc { start: pt(x - r, -y), mid: pt(x, 0), end: pt(x - r, y) });
        } else {
            c.push(pt(x, y));
            c.push(pt(-x, y));
            c.push_arc(Arc { start: pt(-x, r - y), mid: pt(0, -y), end: pt(x, r - y) });
        }
            c.flat(ERROR)
        }
        PadForm::Obround => match round(pt(-w / 2, -h / 2), pt(w / 2, h / 2)) {
            Some(Geometry::Polygon(c)) => c.flat(ERROR),
            _ => copper_ring(PadForm::Ellipse, size),
        },
        _ => {
            let at = |i: i32| {
                let (y, x) = (f64::from(i) * std::f64::consts::TAU / 48.0).sin_cos();
                pt((x * f64::from(w) / 2.0) as Nm, (y * f64::from(h) / 2.0) as Nm)
            };
            (0..48).map(at).collect()
        }
    }
}

/// The copper of a pad around its own middle.
fn copper(p: &Pad) -> Copper {
    let filled = |ring: Vec<Pt>| {
        let shape = Drawing::filled(Geometry::Polygon(Chain::from_points(ring)), Layer::F_CU);
        PadShape::Custom { round_anchor: true, shapes: vec![shape] }
    };
    let (w, h) = (p.size.x.max(1_000), p.size.y.max(1_000));
    let mut size = pt(w, h);
    let shape = match p.form {
        PadForm::Ellipse if (w - h).abs() <= 2 => PadShape::Circle,
        PadForm::Ellipse => {
            size = pt(w.min(h), w.min(h));
            filled(copper_ring(p.form, pt(w, h)))
        }
        PadForm::Obround if (w - h).abs() <= 2 => PadShape::Circle,
        PadForm::Obround => PadShape::Oval,
        PadForm::Rect if p.corner > 0.0 => {
            PadShape::RoundRect { radius: p.corner.min(1.0) / 2.0 }
        }
        PadForm::Rect => PadShape::Rect,
        PadForm::Polygon if p.corners.len() > 2 => {
            let ring = p.corners.iter().zip(p.corners.iter().cycle().skip(1));
            let room = ring.map(|(a, b)| Segment { a: *a, b: *b }.distance_to(Pt::default())).min();
            // The round piece that ours begins with stays inside of the form.
            let wide = (2 * (room.unwrap_or(0) - 1_000)).max(1_000);
            size = pt(wide, wide);
            filled(p.corners.clone())
        }
        PadForm::Polygon => PadShape::Rect,
        PadForm::D => {
            size = pt(w.min(h), w.min(h));
            filled(copper_ring(p.form, pt(w, h)))
        }
    };
    Copper { shape, size, offset: p.offset }
}

/// The same pad with its place inside of its copper, which tracks need. `None` if it is there.
fn middle_inside(p: &Pad) -> Option<Pad> {
    if p.form != PadForm::Polygon || p.corners.len() < 3 || (!p.is_smd && p.hole.x > 0) {
        return None;
    }
    let area = Polygon::new(p.corners.clone());
    if area.contains(-p.offset) {
        return None;
    }
    let (to, _) = ecad_import::outline::deepest(&area);
    let corners = p.corners.iter().map(|c| *c - to).collect();
    let paste_parts = p.paste_parts.iter().map(|q| q.map(|c| c - to)).collect();
    let at = p.at + (to + p.offset).rotated(p.angle);
    Some(Pad { at, corners, paste_parts, offset: Pt::default(), ..p.clone() })
}

/// Our pad for one of theirs. `None` for the places that lists of theirs begin and end with.
pub fn pad(p: &Pad, back: bool, inner: LayerSet) -> Option<board::Pad> {
    if !p.is_there() {
        return None;
    }
    let moved = middle_inside(p);
    let p = moved.as_ref().unwrap_or(p);
    let is_back = back != p.other_side;
    let side = |front: Layer, back: Layer| if is_back { back } else { front };
    let has_hole = !p.is_smd && p.hole.x.max(p.hole.y) > 0;
    let mut layers: LayerSet = if has_hole {
        let mut all = inner;
        all.insert(Layer::F_CU);
        all.insert(Layer::B_CU);
        let sides = [side(Layer::F_MASK, Layer::B_MASK), side(Layer::B_MASK, Layer::F_MASK)];
        sides.into_iter().zip(p.covered).filter(|(_, covered)| !covered).for_each(|(l, _)| all.insert(l));
        all
    } else {
        LayerSet::of(&[side(Layer::F_CU, Layer::B_CU)])
    };
    if !has_hole {
        if !p.covered[0] && !p.mask_by_paste {
            layers.insert(side(Layer::F_MASK, Layer::B_MASK));
        }
        if !p.no_paste {
            layers.insert(side(Layer::F_PASTE, Layer::B_PASTE));
        }
    }
    let hole = pt(p.hole.x, if p.hole.y > 0 { p.hole.y } else { p.hole.x });
    Some(board::Pad {
        kind: if has_hole { PadKind::ThroughHole } else { PadKind::Smd },
        angle: p.angle,
        hole: has_hole.then_some(Hole { size: hole, slot: hole.x != hole.y }),
        copper: Stack::Same(copper(p)),
        mask_margin: p.mask,
        paste_margin: p.paste.map(|v| -v),
        pin_name: p.name.clone(),
        clearance: p.room,
        ..board::Pad::smd(p.number.trim(), p.at, p.size, layers)
    })
}

/// The pieces of an opening in the paste, each a pad without copper.
fn pieces(p: &Pad, back: bool) -> impl Iterator<Item = board::Pad> {
    let is_back = back != p.other_side;
    let mut layers = LayerSet::of(&[if is_back { Layer::B_PASTE } else { Layer::F_PASTE }]);
    if p.mask_by_paste {
        layers.insert(if is_back { Layer::B_MASK } else { Layer::F_MASK });
    }
    p.paste_parts.iter().map(move |[a, b]| {
        let [from, _, to, _] = corners(*a, *b);
        let middle = pt((from.x + to.x) / 2, (from.y + to.y) / 2);
        let at = p.at + (middle + p.offset).rotated(p.angle);
        board::Pad { angle: p.angle, ..board::Pad::smd("", at, to - from, layers) }
    })
}

pub fn bore(b: &Bore) -> board::Pad {
    let size = pt(b.size, b.size);
    let mut layers = LayerSet::of(&[Layer::F_CU, Layer::B_CU]);
    if b.outer > b.size {
        layers.insert(Layer::F_MASK);
        layers.insert(Layer::B_MASK);
    }
    board::Pad {
        kind: PadKind::Mechanical,
        hole: Some(Hole { size, slot: false }),
        copper: Stack::Same(Copper { shape: PadShape::Circle, size, offset: Pt::default() }),
        clearance: Some((b.outer - b.size) / 2).filter(|c| *c > 0),
        ..board::Pad::smd("", b.at, size, layers)
    }
}

/// A footprint without a place. `back` if it is to lie on the back of the board, as which
/// patterns on boards are saved.
pub fn footprint(p: &Pattern, back: bool, inner: LayerSet, pens: Pens, report: &mut Report) -> Footprint {
    let name = file_name(&p.name);
    let name = if name.is_empty() { "Unnamed".to_owned() } else { name };
    let mut f = Footprint { name, back, description: p.description.clone(), ..Footprint::default() };
    f.pads = p.pads.iter().filter_map(|p| pad(p, back, inner)).collect();
    f.pads.extend(p.pads.iter().flat_map(|p| pieces(p, back)));
    f.pads.extend(p.bores.iter().filter(|b| b.size > 0).map(bore));
    let copper: LayerSet = [Layer::F_CU, Layer::B_CU].into_iter().chain(inner.iter()).collect();
    for s in &p.shapes {
        let place = if back { s.place.turned() } else { s.place };
        match place {
            Place::TraceKeepout | Place::PartKeepout => match s.area() {
                Some(area) => f.zones.push(keepout(place, area, copper)),
                None => {
                    let text = word!("Lines around nothing that say where no track may be");
                    report.item(Level::Lost, text, p.name.as_str());
                }
            },
            _ => {
                let layer = match place {
                    Place::Copper => Layer::F_CU,
                    Place::BackCopper => Layer::B_CU,
                    _ => place.layer().unwrap_or(Layer::CMTS),
                };
                shape(&mut f, s, layer, pens, report);
            }
        }
    }
    if p.dimensions > 0 {
        let text = word!("Dimensions inside of patterns");
        report.item(Level::Lost, text, format!("{} ({})", p.name, p.dimensions));
    }
    if let Some(m) = p.model.as_ref().filter(|m| !m.file.trim().is_empty()) {
        let text = word!("3D models, which DipTrace keeps in folders of its own");
        report.item(Level::Lost, text, m.file.as_str());
    }
    f.join_copper();
    f.mounting = Mounting::of(&f.pads);
    f
}

fn shape(f: &mut Footprint, s: &Shape, layer: Layer, pens: Pens, report: &mut Report) {
    match s.kind {
        Kind::Text if !s.text.is_empty() => {
            let middle = match s.points[..] {
                [a, b, ..] => pt((a.x + b.x) / 2, (a.y + b.y) / 2),
                [a] => a,
                [] => Pt::default(),
            };
            f.texts.push(s.text.text(middle, None, layer));
        }
        Kind::Text => {}
        Kind::Picture => {
            let text = word!("Pictures, which DipTrace keeps in files of their own");
            report.item(Level::Lost, text, f.name.as_str());
        }
        _ => {
            let is_court = matches!(layer, Layer::F_COURTYARD | Layer::B_COURTYARD);
            f.drawings.extend(s.drawings(layer, if is_court { pens.courtyard } else { pens.pattern }));
        }
    }
}
