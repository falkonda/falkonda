//! Standard parts. Nearly all of them are turned; a hexagon is cut into what is turned, and profiles are pulled.
use ecad_say::{Said, say};
use super::circuit::{bow, pieces, round};
use super::{Made, Run, at, mm};
use crate::fault::{Do, Fault, Mend, no};
use crate::bars::Even;
use crate::knows::Knows;
use crate::shape::Shape;
use crate::store::Mix;
use app_doc::Step;
use app_doc::circuit::Rim;
use app_doc::names::Side;
use app_doc::norms::{Long, Make, Norm};
use app_doc::steps::Thread;
use app_sketch::{Piece, Point2};
use kern_math::{Frame, Vec3};
use kern_occt::Occt;
use kern_script::Kernel;
use kern_script::kernel::BoolOp;
use std::f64::consts::{PI, TAU};

/// The face that carries the thread, by the number of its line.
const WIND: u32 = 1;
/// The feature a hexagon has, and those of the pieces after the first.
const SIX: u32 = 1;
const JOIN: u32 = 2;
pub(super) const MORE: u32 = 3;
/// A quarter turn of an arc.
const QUARTER: f64 = 0.414_213_562_373_095_03;
/// The bevel of a hexagon leans by 30 degrees.
const SLOPE: f64 = 0.577_350_269_189_625_8;

/// Half of the section of something turned: the number of the line that begins here, how far from the axis, how high, and how the line bows.
type Row = Vec<(u32, f64, f64, f64)>;

fn shape(row: &Row) -> Shape {
    let p = |i: usize| { let q = row[i % row.len()]; Point2::new(q.1, q.2) };
    let l = (0..row.len()).filter(|i| p(*i).dist(p(i + 1)) > 1e-7).map(|i| (row[i].0, bow(p(i), p(i + 1), row[i].3))).collect();
    Shape { outer: round(l, true), holes: vec![] }
}
fn line(at: Vec<[f64; 3]>, from: u32, left: bool) -> Vec<(u32, Piece)> { round(pieces(&Rim { at }, from), left) }
/// Any regular shape, `s` across its flats and with a corner on x if it has six, or a flat side there if it has four.
fn regular(n: usize, s: f64) -> Shape {
    let (r, off) = (s / 2.0 / (PI / n as f64).cos(), if n == 4 { PI / 4.0 } else { 0.0 });
    Shape { outer: line((0..n).map(|i| { let t = off + TAU * i as f64 / n as f64; [r * t.cos(), r * t.sin(), 0.0] }).collect(), 1, true), holes: vec![] }
}
/// A shank from a height down to its end: with its thread, and a bevel as deep as that.
fn shank(d: f64, pitch: f64, from: f64, to: f64) -> Row { let c = 0.65 * pitch; vec![(WIND, d / 2.0, from, 0.0), (2, d / 2.0, to + c, 0.0), (3, d / 2.0 - c, to, 0.0), (4, 0.0, to, 0.0)] }

/// The outline of a slot profile.
fn slots(m: f64, n: u32, (slot, lip, inner, deep): (f64, f64, f64, f64), bore: f64, cell: f64) -> Shape {
    let n = n as usize;
    let (w, l) = (m, m * n as f64);
    // one slot, seen from outside: along the side, and how deep
    let floor = m / 2.0 - deep;
    let (a, b) = (slot / 2.0, inner / 2.0);
    // from behind the lips straight down a little, then slanting to the floor
    let step = (deep - lip) * 0.35;
    let c = (b - (deep - lip - step)).max(floor.min(b) * 0.5).min(b);
    let cut = [(-a, 0.0), (-a, lip), (-b, lip), (-b, lip + step), (-c, deep), (c, deep), (b, lip + step), (b, lip), (a, lip), (a, 0.0)];
    let mut at: Vec<[f64; 3]> = vec![];
    let r = (m * 0.05).min(1.5);
    let sides = [((-w / 2.0, -l / 2.0), (1.0, 0.0), w, 1), ((w / 2.0, -l / 2.0), (0.0, 1.0), l, n), ((w / 2.0, l / 2.0), (-1.0, 0.0), w, 1), ((-w / 2.0, l / 2.0), (0.0, -1.0), l, n)];
    for ((x, y), (dx, dy), long, k) in sides {
        // the material lies to the left of the way
        let p = |t: f64, d: f64| [x + dx * t - dy * d, y + dy * t + dx * d, 0.0];
        at.push(p(r, 0.0));
        for i in 0..k { let mid = m * (i as f64 + 0.5); at.extend(cut.iter().map(|(t, d)| p(mid + t, *d))); }
        let mut end = p(long - r, 0.0);
        end[2] = QUARTER;
        at.push(end);
    }
    let mut holes = vec![];
    let mut hole = |at: Vec<[f64; 3]>| holes.push(line(at, 10_000 * (holes.len() as u32 + 1), false));
    let round_hole = |x: f64, y: f64, r: f64| vec![[x + r, y, 1.0], [x - r, y, 1.0]];
    let block = |x: f64, y: f64, w: f64, h: f64| { let r = 0.15 * w.min(h); let (a, b) = (w / 2.0, h / 2.0); vec![[x - a + r, y - b, 0.0], [x + a - r, y - b, QUARTER], [x + a, y - b + r, 0.0], [x + a, y + b - r, QUARTER], [x + a - r, y + b, 0.0], [x - a + r, y + b, QUARTER], [x - a, y + b - r, 0.0], [x - a, y - b + r, QUARTER]] };
    let wall = ((m - inner) / 2.0 - cell) / 2.0;
    for i in 0..n {
        let y = m * (i as f64 + 0.5) - l / 2.0;
        hole(round_hole(0.0, y, bore / 2.0));
        let edge = m / 2.0 - wall - cell / 2.0;
        if cell > 0.0 { for x in [-edge, edge] { if i == 0 { hole(block(x, y - edge, cell, cell)); } if i + 1 == n { hole(block(x, y + edge, cell, cell)); } else { hole(block(x, y + m / 2.0, cell, m - 2.0 * edge + cell)); } } }
        // where two squares meet there is no slot, but a hollow
        if i + 1 < n { let t = (0.04 * m).max(1.5); hole(block(0.0, y + m / 2.0, 2.0 * floor, m - 2.0 * (floor + t))); }
    }
    Shape { outer: line(at, 1, true), holes }
}
/// A retaining ring as it sits in its groove, its gap at the top.
fn ring(inner: bool, g: f64, a: f64, b: f64, eye: f64) -> Shape {
    // going outwards from the edge that sits in the groove, or inwards in a bore
    let (r, k) = (g / 2.0, if inner { -1.0 } else { 1.0 });
    // the free edge is a circle about another middle: widest opposite of the gap, narrow at the ears
    let (wide, thin) = (r + k * b, r + k * 0.6 * b);
    let (free, off) = ((wide + thin) / 2.0, (thin - wide) / 2.0);
    let ear = r + k * a;
    let half = (0.6 * eye + 0.02 * g).max(0.8) / r.min(ear);
    let end = half + 2.0 * eye / ear.min(r);
    let p = |r: f64, t: f64, bow: f64| [r * t.sin(), r * t.cos(), bow];
    // where the free edge is, seen from the middle, at an angle from the gap
    let edge = |t: f64| { let c = t.cos(); off * c + (free * free - off * off * (1.0 - c * c)).sqrt() };
    let turn = |t: f64| (t / 4.0).tan();
    let e = edge(end);
    let (x, y) = (e * end.sin(), e * end.cos() - off);
    let about = x.atan2(y);
    let at = vec![p(r, half, -turn(TAU - 2.0 * half)), p(r, -half, 0.0), p(ear, -half, turn(end - half)), p(ear, -end, 0.0), p(e, -end, turn(TAU - 2.0 * about)), p(e, end, 0.0), p(ear, end, turn(end - half)), p(ear, half, 0.0)];
    let mid = (half + end) / 2.0;
    // an eye that fits between both edges of its ear
    let out = ear - k * 0.95 * eye;
    let holes = [mid, -mid].iter().enumerate().map(|(i, t)| { let q = p(out, *t, 0.0); line(vec![[q[0] + eye / 2.0, q[1], 1.0], [q[0] - eye / 2.0, q[1], 1.0]], 100 * (i as u32 + 1), false) }).collect();
    Shape { outer: line(at, 1, true), holes }
}
fn beam(h: f64, b: f64, s: f64, t: f64, r: f64) -> Shape {
    let (x, y, w) = (b / 2.0, h / 2.0, s / 2.0);
    let q = -QUARTER;
    let at = vec![[-x, -y, 0.0], [x, -y, 0.0], [x, t - y, 0.0], [w + r, t - y, q], [w, t - y + r, 0.0], [w, y - t - r, q], [w + r, y - t, 0.0], [x, y - t, 0.0], [x, y, 0.0], [-x, y, 0.0], [-x, y - t, 0.0], [-w - r, y - t, q], [-w, y - t - r, 0.0], [-w, t - y + r, q], [-w - r, t - y, 0.0], [-x, t - y, 0.0]];
    Shape { outer: line(at, 1, true), holes: vec![] }
}
fn angle(a: f64, t: f64, r: f64) -> Shape {
    let k = r / 2.0;
    let at = vec![[0.0, 0.0, 0.0], [a, 0.0, 0.0], [a, t - k, QUARTER], [a - k, t, 0.0], [t + r, t, -QUARTER], [t, t + r, 0.0], [t, a - k, QUARTER], [t - k, a, 0.0], [0.0, a, 0.0]];
    Shape { outer: line(at, 1, true), holes: vec![] }
}

/// The outline of a profile, and how even it is.
pub(super) fn profile(m: Make) -> Option<(Shape, Even)> {
    Some(match m {
        Make::Slots { m, n, slot, lip, inner, deep, bore, cell } => (slots(m, n, (slot, lip, inner, deep), bore, cell), if n == 1 { Even::Square } else { Even::Both }),
        Make::Box { w, h, t } => {
            let mut q = Shape::rect(Point2::ZERO, w, h, 2.0 * t);
            q.holes.push(round(Shape::rect(Point2::ZERO, w - 2.0 * t, h - 2.0 * t, t).outer.into_iter().map(|(n, p)| (n + 10, p)).collect(), false));
            (q, if w == h { Even::Square } else { Even::Both })
        }
        Make::Round { d, t } => {
            let mut q = Shape::circle(Point2::ZERO, d);
            if t > 0.0 { q.holes.push(round(vec![(2, Piece::circle(Point2::ZERO, d / 2.0 - t))], false)); }
            (q, Even::All)
        }
        Make::Flat { w, t } => (Shape::rect(Point2::ZERO, w, t, 0.0), Even::Both),
        Make::Angle { a, t, r } => (angle(a, t, r), Even::Slant),
        Make::Beam { h, b, web, t, r } => (beam(h, b, web, t, r), Even::Both),
        _ => return None,
    })
}

/// What is inside of a bearing: how large its balls are, how many, and how wide the round is that they run on.
pub fn balls(d: f64, w: f64) -> (f64, u32, f64) {
    let (ball, mid) = (0.29 * (w - d), (d + w) / 2.0);
    (ball, (0.6 * PI / (ball / mid).asin()).round().max(5.0) as u32, mid)
}
/// How its corners are rounded.
pub(super) fn corner(d: f64, w: f64) -> f64 { let x = (w - d) / 2.0; if x < 4.6 { 0.15 } else if x < 9.0 { 0.3 } else if x < 12.0 { 0.6 } else if x < 17.0 { 1.0 } else { 1.1 } }

impl Run<'_> {
    /// Something turned about the axis of `f`, from half of its section.
    pub(super) fn turned(&mut self, s: &Step, copy: u32, f: &Frame, row: &Row) -> Do<Made> {
        let (o, axis) = (f.origin(), f.z());
        // sewn together where a hole is too, so that the same threads can be cut
        let x = axis.any_perp().unwrap_or(f.x());
        let Some(side) = Frame::new(o, x.cross(axis), x) else { return no(say!("The place is not a number")) };
        let q = shape(row);
        let n = self.eng.own(s.id, copy);
        let (lines, caps) = Self::caps(std::slice::from_ref(&q));
        self.know(n, Knows::Turn { frame: side, lines, caps, o, axis });
        self.one(q.mix(Mix::new("turn").frame(&side).vec(o).vec(axis).num(TAU).int(n)).done(), n, |cx| Occt.revolve(cx, &q.profile(side), o, axis, TAU))
    }
    pub(super) fn cut_by(&mut self, s: &Step, body: Made, tool: Made, op: BoolOp) -> Do<Made> {
        let n = self.eng.own(s.id, JOIN);
        self.one(Mix::new(if op == BoolOp::Difference { "less" } else { "both" }).key(body.key).key(tool.key).int(n).done(), n, |cx| {
            let mut l = Occt.boolean(cx, op, &[&body.body], &[&tool.body])?;
            if l.len() == 1 { Ok(l.remove(0)) } else { Err(kern_script::kernel::KernelError::failed(ecad_say::word!("The part fell apart"))) }
        })
    }

    pub(super) fn norm(&mut self, s: &Step, n: &Norm) -> Do<()> {
        let Some(fam) = n.family() else { return no(say!("There is no standard part {} in this version", n.of)) };
        let Some(make) = fam.make(&n.size) else { return Err(Fault::new(say!("There is no {} in the size {}, only {}", Said::known(fam.name).inside(), n.size, fam.sizes().join(", "))).fix(say!("Use {}", fam.usual), Mend::Size(s.id, fam.usual.into())).into()) };
        let on = self.frame(&n.on)?;
        let o = on.to_world(Vec3::new(self.num(&n.x)?, self.num(&n.y)?, 0.0));
        let Some(f) = Frame::new(o, if n.flip { -on.z() } else { on.z() }, on.x()) else { return no(say!("The place is not a number")) };
        self.did.frame = Some(on);
        let len = if fam.long() == Long::None { 0.0 } else { self.size(s.id, "len", &n.len, fam.usual_length(&n.size))? };
        let short = |least: f64| Fault::new(say!("It has to be at least {} long", mm(least))).fix(say!("Use {}", mm(fam.usual_length(&n.size))), Mend::Set(at(s.id, "len"), fam.usual_length(&n.size)));
        if len > 20_000.0 { return Err(Fault::new(say!("It is longer than 20 m")).fix(say!("Use 1000 mm"), Mend::Set(at(s.id, "len"), 1000.0)).into()); }
        let mut all = vec![];
        // how much of it carries the thread, from its end on
        let mut wound = None;
        match make {
            Make::Cap { q, t } => {
                let least = 0.65 * q.pitch + 0.5 * q.pitch;
                if len < least { return Err(short(least).into()); }
                let (r, h, c) = (q.head.0 / 2.0, q.head.1, 0.08 * q.d);
                let row = [vec![(5, 0.0, h, 0.0), (6, r - c, h, 0.0), (7, r, h - c, 0.0), (8, r, 0.0, 0.0)], shank(q.d, q.pitch, 0.0, -len)].concat();
                all.push(self.socket(s, &f, &row, (h, q.key, t))?);
                wound = Some(2.0 * q.d + if q.is_inch() { 12.7 } else { 12.0 });
            }
            Make::Button { q, w, k, flat, r, s: key, t } => {
                let least = 1.15 * q.pitch;
                if len < least { return Err(short(least).into()); }
                let rim = 0.1 * k;
                let far = (w / 2.0 - flat / 2.0).hypot(k - rim);
                // the way goes from the top down, outside to the right
                let bow = -((far / 2.0 / r.max(far / 2.0)).asin() / 2.0).tan();
                let row = [vec![(5, 0.0, k, 0.0), (6, flat / 2.0, k, bow), (7, w / 2.0, rim, 0.0), (8, w / 2.0, 0.0, 0.0)], shank(q.d, q.pitch, 0.0, -len)].concat();
                all.push(self.socket(s, &f, &row, (k, key, t))?);
                wound = Some(2.0 * q.d + if q.is_inch() { 12.7 } else { 12.0 });
            }
            Make::Sunk { q, sharp, w, s: key, t } => {
                let (rim, deep) = (q.cone_deep(sharp, w), q.cone_deep(sharp, q.d));
                let least = deep + 1.15 * q.pitch;
                if len < least { return Err(short(least).into()); }
                let row = [vec![(5, 0.0, 0.0, 0.0), (6, w / 2.0, 0.0, 0.0), (7, w / 2.0, -rim, 0.0)], shank(q.d, q.pitch, -deep, -len)].concat();
                all.push(self.socket(s, &f, &row, (0.0, key, t))?);
                wound = Some(2.0 * q.d + if q.is_inch() { 12.7 } else { 12.0 });
            }
            Make::Hex { q, s: key, k } => {
                let least = 1.15 * q.pitch;
                if len < least { return Err(short(least).into()); }
                let (e, top) = (key / 3f64.sqrt() * 1.02, 0.475 * key);
                let row = [vec![(5, 0.0, k, 0.0), (6, top, k, 0.0), (7, e, k - (e - top) * SLOPE, 0.0), (8, e, 0.0, 0.0)], shank(q.d, q.pitch, 0.0, -len)].concat();
                let (body, six) = (self.turned(s, 0, &f, &row)?, self.bar(s, SIX, f, &regular(6, key), -len - 1.0, k + 1.0)?);
                all.push(self.cut_by(s, body, six, BoolOp::Intersection)?);
                wound = Some(f64::INFINITY);
            }
            Make::Set { q, s: key, t } => {
                let least = 2.0 * q.pitch;
                if len < least { return Err(short(least).into()); }
                let c = 0.65 * q.pitch;
                let row = [vec![(5, 0.0, 0.0, 0.0), (6, q.d / 2.0 - c, 0.0, 0.0)], shank(q.d, q.pitch, -c, -len)].concat();
                all.push(self.socket(s, &f, &row, (0.0, key, t.min(0.6 * len)))?);
                wound = Some(f64::INFINITY);
            }
            Make::Rod { q } => {
                let least = 2.0 * q.pitch;
                if len < least { return Err(short(least).into()); }
                let c = 0.65 * q.pitch;
                let row = [vec![(5, 0.0, 0.0, 0.0), (6, q.d / 2.0 - c, 0.0, 0.0)], shank(q.d, q.pitch, -c, -len)].concat();
                all.push(self.turned(s, 0, &f, &row)?);
                wound = Some(f64::INFINITY);
            }
            Make::Nut { q, s: key, h } => { all.push(self.nut(s, &f, (q.tap, q.d), (6, key), h, true)?); wound = Some(f64::INFINITY); }
            Make::Square { q, s: key, h } => { all.push(self.nut(s, &f, (q.tap, q.d), (4, key), h, false)?); wound = Some(f64::INFINITY); }
            Make::Spacer { q, s: key } => {
                if len < 2.0 { return Err(short(2.0).into()); }
                all.push(self.nut(s, &f, (q.tap, q.d), (6, key), len, true)?);
                wound = Some(f64::INFINITY);
            }
            Make::Lock { q, s: key, h } => {
                // the hexagon, over it a round collar that holds a ring of nylon
                let (e, top, c) = (key / 3f64.sqrt() * 1.02, 0.475 * key, 0.05 * q.d);
                let (six, collar, room, floor) = (0.68 * h, 0.43 * key, 0.36 * key, 0.74 * h);
                let slope = (e - top) * SLOPE;
                let row = vec![(WIND, q.tap / 2.0, c, 0.0), (2, q.tap / 2.0, floor, 0.0), (3, room, floor, 0.0), (4, room, h - 0.1 * h, 0.0), (5, room - 0.04 * key, h, 0.0), (6, collar - 0.03 * key, h, 0.0), (7, collar, 0.93 * h, 0.0), (8, collar, six, 0.0), (9, top, six, 0.0), (10, e, six - slope, 0.0), (11, e, slope, 0.0), (12, top, 0.0, 0.0), (13, q.tap / 2.0 + c, 0.0, 0.0)];
                let (body, prism) = (self.turned(s, 0, &f, &row)?, self.bar(s, SIX, f, &regular(6, key), -1.0, h + 1.0)?);
                all.push(self.cut_by(s, body, prism, BoolOp::Intersection)?);
                let inside = 0.46 * q.d;
                all.push(self.turned(s, MORE, &f, &vec![(1, inside, floor, 0.0), (2, room, floor, 0.0), (3, room, 0.9 * h, 0.0), (4, inside, 0.9 * h, 0.0)])?);
                wound = Some(f64::INFINITY);
            }
            Make::Insert { q, w, h } => {
                // two knurled bands with a groove between them, and a slim end that leads
                let (r, slim) = (w / 2.0, (w / 2.0 - 0.3).max(q.d / 2.0 + 0.1));
                let row = vec![(WIND, q.tap / 2.0, -h, 0.0), (2, q.tap / 2.0, 0.0, 0.0), (3, r, 0.0, 0.0), (4, r, -0.36 * h, 0.0), (5, slim, -0.4 * h, 0.0), (6, slim, -0.52 * h, 0.0), (7, r, -0.56 * h, 0.0), (8, r, -0.86 * h, 0.0), (9, slim, -0.9 * h, 0.0), (10, slim, -h, 0.0)];
                all.push(self.turned(s, 0, &f, &row)?);
                wound = Some(f64::INFINITY);
            }
            Make::Washer { d, w, h } => all.push(self.turned(s, 0, &f, &vec![(1, d / 2.0, 0.0, 0.0), (2, w / 2.0, 0.0, 0.0), (3, w / 2.0, h, 0.0), (4, d / 2.0, h, 0.0)])?),
            Make::Ring { inner, g, h, a, b, eye } => all.push(self.bar(s, 0, f, &ring(inner, g, a, b, eye), 0.0, h)?),
            Make::Pin { d, c } => {
                if len < 2.5 * c { return Err(short(2.5 * c).into()); }
                let (r, k) = (d / 2.0, (0.3 * c).min(0.2 * d));
                all.push(self.turned(s, 0, &f, &vec![(5, 0.0, 0.0, 0.0), (6, r - k, 0.0, 0.0), (1, r, -c, 0.0), (2, r, c - len, 0.0), (3, r - k, -len, 0.0), (4, 0.0, -len, 0.0)])?);
            }
            Make::Key { b, h } => {
                if len < b + 0.1 { return Err(short(b + 0.1).into()); }
                all.push(self.bar(s, 0, f, &Shape::slot(Point2::ZERO, len - b, b), 0.0, h)?);
            }
            Make::Ball { d, w, b } => {
                let (ball, count, mid) = balls(d, w);
                let (c, inside, outside) = (corner(d, w), mid / 2.0 - 0.36 * ball, mid / 2.0 + 0.36 * ball);
                let (r, o) = (d / 2.0, w / 2.0);
                if n.open {
                    // the balls just do not touch, so that both rings turn freely
                    let run = 0.52 * ball;
                    let side = |floor: f64, edge: f64| { let x = run - (floor - edge).abs(); (run * run - x * x).sqrt() };
                    let (lo, hi) = (mid / 2.0 - ball / 2.0 - 0.005, mid / 2.0 + ball / 2.0 + 0.005);
                    let (a, z) = (side(lo, inside), side(hi, outside));
                    let bow = |a: f64| ((a / run).asin() / 2.0).tan();
                    all.push(self.turned(s, 0, &f, &vec![(1, o - c, 0.0, QUARTER), (2, o, c, 0.0), (3, o, b - c, QUARTER), (4, o - c, b, 0.0), (5, outside, b, 0.0), (6, outside, b / 2.0 + z, -bow(z)), (7, outside, b / 2.0 - z, 0.0), (8, outside, 0.0, 0.0)])?);
                    all.push(self.turned(s, MORE, &f, &vec![(1, r + c, b, QUARTER), (2, r, b - c, 0.0), (3, r, c, QUARTER), (4, r + c, 0.0, 0.0), (5, inside, 0.0, 0.0), (6, inside, b / 2.0 - a, -bow(a)), (7, inside, b / 2.0 + a, 0.0), (8, inside, b, 0.0)])?);
                    for i in 0..count {
                        let t = TAU * f64::from(i) / f64::from(count);
                        let at = f.with_origin(f.to_world(Vec3::new(mid / 2.0 * t.cos(), mid / 2.0 * t.sin(), b / 2.0)));
                        all.push(self.turned(s, MORE + 1 + i, &at, &vec![(1, 0.0, -ball / 2.0, 1.0), (2, 0.0, ball / 2.0, 0.0)])?);
                    }
                } else {
                    // the shields belong to the outer ring, and leave a gap to the inner one
                    let (t, back) = ((0.06 * b).max(0.2), 0.04 * b);
                    let shield = inside + (0.05 * ball).max(0.1);
                    all.push(self.turned(s, 0, &f, &vec![(1, o - c, 0.0, QUARTER), (2, o, c, 0.0), (3, o, b - c, QUARTER), (4, o - c, b, 0.0), (5, outside, b, 0.0), (6, outside, b - back, 0.0), (7, shield, b - back, 0.0), (8, shield, b - back - t, 0.0), (9, outside, b - back - t, 0.0), (10, outside, back + t, 0.0), (11, shield, back + t, 0.0), (12, shield, back, 0.0), (13, outside, back, 0.0), (14, outside, 0.0, 0.0)])?);
                    all.push(self.turned(s, MORE, &f, &vec![(1, r + c, b, QUARTER), (2, r, b - c, 0.0), (3, r, c, QUARTER), (4, r + c, 0.0, 0.0), (5, inside, 0.0, 0.0), (6, inside, b, 0.0)])?);
                }
            }
            Make::Angular { .. } | Make::Roller { .. } | Make::Taper { .. } | Make::Thrust { .. } => all = self.rolls(s, &f, make, n.rolling().map_or(0.35, |r| r.e))?,
            Make::Linear { d, w, l } => {
                let (r, o, c) = (d / 2.0, w / 2.0, 0.03 * w);
                let wall = r + 0.62 * (o - r);
                all.push(self.turned(s, 0, &f, &vec![(1, o, c, 0.0), (2, o, l - c, 0.0), (3, o - c, l, 0.0), (4, wall, l, 0.0), (5, wall, 0.0, 0.0), (6, o - c, 0.0, 0.0)])?);
                all.push(self.turned(s, MORE, &f, &vec![(1, r, 0.2 * c, 0.0), (2, wall, 0.2 * c, 0.0), (3, wall, l - 0.2 * c, 0.0), (4, r, l - 0.2 * c, 0.0)])?);
            }
            Make::Slots { .. } | Make::Box { .. } | Make::Round { .. } | Make::Flat { .. } | Make::Angle { .. } | Make::Beam { .. } => if let Some((q, _)) = profile(make) { all.push(self.bar(s, 0, f, &q, 0.0, len)?) },
        }
        let first = self.bodies.len();
        self.settle(s.id, vec![], all)?;
        let (Some(wound), Some((screw, _))) = (wound, make.thread()) else { return Ok(()) };
        self.wind_norm(s, n, first, screw.name, wound)
    }

    /// Turned, with a hexagon cut into its top: how high that is, how wide the hexagon and how deep.
    fn socket(&mut self, s: &Step, f: &Frame, row: &Row, (top, key, t): (f64, f64, f64)) -> Do<Made> {
        let body = self.turned(s, 0, f, row)?;
        let tool = self.bar(s, SIX, *f, &regular(6, key), top - t, top + 1.0)?;
        self.cut_by(s, body, tool, BoolOp::Difference)
    }
    /// A bore with a thread through something with `n` flat sides that are `key` apart.
    fn nut(&mut self, s: &Step, f: &Frame, (tap, d): (f64, f64), (n, key): (usize, f64), h: f64, bevel: bool) -> Do<Made> {
        let (e, r, c) = (key / 2.0 / (PI / n as f64).cos() * 1.02, tap / 2.0, (1.04 * d - tap) / 2.0);
        let c = c.min(0.3 * h);
        let (top, slope) = if bevel { let top = 0.475 * key; (top, ((e - top) * SLOPE).min(0.4 * h)) } else { (e, 0.0) };
        let row = vec![(WIND, r, c, 0.0), (2, r, h - c, 0.0), (3, r + c, h, 0.0), (4, top, h, 0.0), (5, e, h - slope, 0.0), (6, e, slope, 0.0), (7, top, 0.0, 0.0), (8, r + c, 0.0, 0.0)];
        let (body, prism) = (self.turned(s, 0, f, &row)?, self.bar(s, SIX, *f, &regular(n, key), -1.0, h + 1.0)?);
        self.cut_by(s, body, prism, BoolOp::Intersection)
    }
    /// Its thread: drawn, or cut for real.
    fn wind_norm(&mut self, s: &Step, n: &Norm, b: usize, size: &str, most: f64) -> Do<()> {
        let own = self.eng.own(s.id, 0);
        let (step, copy) = self.eng.name(own);
        let Some(i) = self.bodies.get(b).and_then(|k| k.faces.iter().position(|f| f.step == step && f.copy == copy && f.side == Side::Wall(WIND))) else { return Ok(()) };
        let q = Thread { size: size.into(), real: n.real, ..Thread::default() };
        let (w, places) = self.winding(s, &q, b, i, None, None)?;
        // a long screw has a plain shank below its head
        let (w, places) = if w.len > most + 3.0 * w.pitch { self.winding(s, &q, b, i, None, Some(most))? } else { (w, places) };
        self.did.threads = vec![w];
        if !n.real { return Ok(()); }
        let f = self.eng.own(s.id, JOIN);
        let (made, l) = self.wind(s.id, f, b, &[(w, places)])?;
        self.did.threads = l;
        self.settle(s.id, vec![(b, vec![made])], vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_bearing_has_as_many_balls_as_in_the_catalogue() {
        // 608 and 6204, with balls of 3.969 and 7.938 mm
        let ((a, n, _), (b, m, _)) = (balls(8.0, 22.0), balls(20.0, 47.0));
        assert!((a - 3.969).abs() < 0.15 && (b - 7.938).abs() < 0.15, "{a} {b}");
        assert_eq!((n, m), (7, 8));
    }
}
