//! Numbers and arrows on the part: where each one stands, so that no two lie on each other.
use ecad_say::{Said, say};
use super::V;

use crate::kit::*;
use crate::num::{How, Info, N, doc, place, shown};
use crate::theme::*;
use crate::tools::Grip;
use crate::work::{Sel, Work, vec};
use app_doc::app_sketch::{ConKind, Constraint, Flank, Point2, Sketch};
use app_doc::metal::{Curl, Form};
use app_doc::steps::*;
use app_doc::At;
use app_ui::el::{Cursor, draw, row, text};
use app_ui::font::Type;
use app_ui::geom::{Color, Pt, Rect, pt, rect};
use app_ui::scene::Brush;
use kern_math::{Frame, Vec2, Vec3};
use std::collections::HashSet;

/// A line of the overlay, with a bright rim behind it.
pub struct Stroke { pub pts: Vec<Pt>, pub w: f32, pub c: Color, pub dash: Option<[f32; 2]> }
pub enum Ink { Line(Stroke), /** A broad arrow of seven corners, from the end of its shaft round its head and back, with a rim. */ Fill(Vec<Pt>, Color, Color), Tip(Pt, Pt, Pt, Color), Dot(Pt, f32, Color), /** A line of a letter, on a broader rim so that it can be read on anything. */ Word(Vec<Pt>, f32, Color) }

pub enum Word { Num(N), /** A number with words around it. */ Told(N, fn(f64) -> Said), Say(Said) }
pub enum Mark {
    /** A distance with its line, moved outward until it is free. */ Dim { n: N, a: Vec3, b: Vec3, out: Vec3, px: f32, cut: bool },
    /** A radius or a diameter, read at an angle. */ Round { n: N, c: Vec3, z: Vec3, r: f64, dia: bool, turn: f64, px: f32, cut: bool },
    /** Words at the end of a short line. */ Label { p: Vec3, d: Pt, words: Vec<Word>, cut: bool },
    /** The same distance at two places. It is shown where there is more room for it. */ Either(Box<[Mark; 2]>),
    /** A distance that was measured and cannot be typed. */ Told { a: Vec3, b: Vec3, words: String },
    Path { pts: Vec<Vec3>, dash: bool, c: Color, w: f32 },
}

fn ty() -> Type { Type::new(15.0).weight(500).even() }
/// Half the room a number takes along the line it stands in.
fn half_of(d: Pt, wide: f32) -> f32 { (wide * d.x.abs() + 22.0 * d.y.abs()) / 2.0 + 2.0 }

pub struct Plate { pub room: Rect, pub inks: Vec<Ink>, pub els: Vec<El>, boxes: Vec<Rect>, done: HashSet<N> }

impl Plate {
    pub fn new(room: Rect, taken: &[Rect]) -> Self { Self { room, inks: vec![], els: vec![], boxes: taken.to_vec(), done: HashSet::new() } }
    /// What the place under the pointer says, in a small dark box beside it that stays in the room.
    pub fn under_pointer(&mut self, at: Pt, s: Said, t: T) {
        let (r, wide) = (self.room, s.english().chars().count() as f32 * 9.0 + 16.0);
        let (x, y) = (at.x - r.x + 16.0, at.y - r.y + 14.0);
        let (left, right) = if x + wide > r.w { (None, Some(6.0)) } else { (Some(x), None) };
        let y = if y + 24.0 > r.h { y - 46.0 } else { y };
        self.els.push(row().abs(left, Some(y), right, None).h(24.0).pad(8.0, 0.0).round(R1).fill(t.main).through().kid(text(s, small().even()).ink(t.main_ink)));
    }
    pub fn line(&mut self, pts: Vec<Pt>, w: f32, c: Color, dash: bool) { self.inks.push(Ink::Line(Stroke { pts, w, c, dash: dash.then_some([6.0, 4.0]) })); }
    /// The tip of an arrow at `p` that points along `d`.
    pub fn tip(&mut self, p: Pt, d: Pt, c: Color) { let s = d.side() * 1.7; let q = p - d * 9.0; self.inks.push(Ink::Tip(p, q + s, q - s, c)); }
    pub fn free(&self, r: Rect) -> bool { let r = rect(r.x - 3.0, r.y - 1.0, r.w + 6.0, r.h + 2.0); !self.boxes.iter().any(|b| !b.meet(r).is_empty()) }
    /// Keeps numbers away from a dot that is there to be clicked.
    pub fn spare(&mut self, p: Pt, r: f32) { self.boxes.push(rect(p.x - r, p.y - r, 2.0 * r, 2.0 * r)); }
    /// Puts something with its middle at `m`, inside the stage.
    pub fn put(&mut self, m: Pt, w: f32, h: f32, e: El) -> Rect {
        let r = self.room;
        let x = m.x.clamp(r.x + 8.0 + w / 2.0, (r.right() - 8.0 - w / 2.0).max(r.x + 8.0 + w / 2.0));
        let y = m.y.clamp(r.y + 8.0 + h / 2.0, (r.bottom() - 8.0 - h / 2.0).max(r.y + 8.0 + h / 2.0));
        let b = rect(x - w / 2.0, y - h / 2.0, w, h);
        self.boxes.push(b);
        self.els.push(e.abs(Some(b.x - r.x), Some(b.y - r.y), None, None));
        b
    }
    /// Puts something exactly there, also where the edge of the stage cuts it off, and keeps its place free.
    pub fn set(&mut self, r: Rect, e: El) { let e = self.place(r, e); self.els.push(e); }
    /// The same for whoever wants to lay it above all others.
    pub fn place(&mut self, r: Rect, e: El) -> El { self.boxes.push(r); e.abs(Some(r.x - self.room.x), Some(r.y - self.room.y), None, None) }
    pub fn boxes(&self) -> &[Rect] { &self.boxes }
    /// The whole overlay in one drawing: all rims first, so that no line cuts through another's.
    pub fn strokes(&mut self, t: T) -> El {
        let inks = std::mem::take(&mut self.inks);
        let (halo, k) = (t.halo.fade(0.86), t.halo_w);
        draw(move |b: &mut Brush<'_>, _| {
            for i in &inks { match i { Ink::Line(s) => b.lines(&s.pts, s.w + k, halo), Ink::Dot(p, r, _) => b.disc(*p, r + k / 2.0, halo, 0.0, Color::NONE), Ink::Word(p, w, _) => b.lines(p, w + k + 1.0, halo), Ink::Fill(p, _, rim) => { let mut q = p.clone(); q.extend(p.first()); b.lines(&q, 3.5, *rim); } Ink::Tip(..) => {} } }
            for i in &inks { match i { Ink::Line(s) => if let Some(d) = s.dash { b.dashes(&s.pts, s.w, d, s.c) } else { b.lines(&s.pts, s.w, s.c) }, Ink::Dot(p, r, c) => b.disc(*p, *r, *c, 0.0, Color::NONE), Ink::Word(p, w, c) => b.lines(p, *w, *c), Ink::Tip(p, q, s, c) => b.triangle(*p, *q, *s, *c), Ink::Fill(p, c, _) => if let [a, h, l, tip, r, i, z] = p[..] { b.slab(a, h, z, *c); b.triangle(l, tip, r, *c); let _ = i; } } }
        }).cover().through()
    }
}

/// Where a size of a sketch is written.
pub enum Spot { /** Between two points; the third says which way is out. */ Dim(Vec2, Vec2, Vec2), Round { c: Vec2, r: f64, dia: bool, turn: f64 }, Angle { c: Vec2, r: f64, from: f64, sweep: f64 } }

pub fn spot(s: &Sketch, k: &Constraint, mid: Vec2) -> Option<Spot> {
    let p = |i| s.point(i);
    let ends = |e| s.entity(e).and_then(|x| x.ends()).and_then(|[a, b]| Some((p(a)?, p(b)?)));
    // away from the middle of the sketch
    let dim = |a: Vec2, b: Vec2| -> Option<Spot> { let d = (b - a).normalized()?; let n = d.perp(); let m = (a + b) * 0.5 - mid; Some(Spot::Dim(a, b, if n.dot(m) < 0.0 { -n } else { n })) };
    match k.kind {
        ConKind::Len(e) => { let (a, b) = ends(e)?; dim(a, b) }
        ConKind::Dist { p: a, q: b, along } => {
            let (a, b) = (p(a)?, p(b)?);
            match along {
                None => dim(a, b),
                Some(x) => {
                    let flat = matches!(x, app_doc::app_sketch::Axis::X);
                    let c = (a + b) * 0.5;
                    if flat { let up = c.y >= mid.y; let y = if up { a.y.max(b.y) } else { a.y.min(b.y) }; Some(Spot::Dim(Vec2::new(a.x, y), Vec2::new(b.x, y), Vec2::new(0.0, if up { 1.0 } else { -1.0 }))) }
                    else { let up = c.x >= mid.x; let x = if up { a.x.max(b.x) } else { a.x.min(b.x) }; Some(Spot::Dim(Vec2::new(x, a.y), Vec2::new(x, b.y), Vec2::new(if up { 1.0 } else { -1.0 }, 0.0))) }
                }
            }
        }
        ConKind::Gap(a, l) => { let a = p(a)?; let f = s.piece(l)?.foot(a); let d = (f - a).normalized()?; let n = d.perp(); Some(Spot::Dim(a, f, if n.dot(a - mid) < 0.0 { -n } else { n })) }
        ConKind::Apart(a, b) => {
            let (x, y) = (s.piece(a)?, s.piece(b)?);
            if x.is_line() { let m = x.at(0.5).0; dim(m, y.foot(m)) } else if s.radius(a).is_none() { let g = if s.entity(b)?.beside().is_some() { [&y, &x] } else { [&x, &y] }; let m = g[0].at(if g[0].is_full() { 0.125 } else { 0.5 }).0; dim(m, g[1].foot(m)) } else { let (Some(r), Some(q)) = (s.radius(a), s.radius(b)) else { return None }; let c = s.entity(a)?.centre().and_then(p)?; let d = Vec2::new(0.8, 0.6); let (lo, hi) = (r.min(q), r.max(q)); Some(Spot::Dim(c + d * lo, c + d * hi, d.perp())) }
        }
        ConKind::Dia(e) | ConKind::Rad(e) => {
            let c = s.entity(e)?.centre().and_then(p)?;
            let r = s.radius(e)?;
            let dia = matches!(k.kind, ConKind::Dia(_));
            // an arc is read in its middle, a circle away from the middle of the sketch
            let turn = match s.piece(e)? { g if !g.is_full() => { let m = g.at(0.5).0 - c; m.y.atan2(m.x) } _ => { let m = c - mid; if m.norm() > r * 0.2 { m.y.atan2(m.x) + 0.5 } else { 0.66 } } };
            Some(Spot::Round { c, r, dia, turn })
        }
        ConKind::Angle(a, b) => {
            let (x, y) = (s.piece(a)?, s.piece(b)?);
            let ((o, d), (q, e)) = (x.at(0.0), y.at(0.0));
            let k2 = d.cross(e);
            if k2.abs() < 1e-9 { return None; }
            let c = o + d * ((q - o).cross(e) / k2);
            let far = |g: &app_doc::app_sketch::Piece| { let (a, b) = (g.start(), g.end()); if a.dist(c) > b.dist(c) { a } else { b } };
            let (u, v) = (far(&x) - c, far(&y) - c);
            let from = u.y.atan2(u.x);
            let sweep = u.cross(v).atan2(u.dot(v));
            Some(Spot::Angle { c, r: (u.norm().min(v.norm()) * 0.45).max(1e-6), from, sweep })
        }
        _ => None,
    }
}

fn to3(f: &Frame, p: Vec2) -> Vec3 { f.to_world(Vec3::new(p.x, p.y, 0.0)) }

/// The middle of what is drawn in a sketch.
pub fn middle(s: &Sketch) -> Vec2 {
    let mut b: Option<(Point2, Point2)> = None;
    for e in s.entities().iter().filter(|e| !e.help) { let Some(g) = s.piece(e.id) else { continue }; for p in g.trace(0.0, 1.0) { b = Some(b.map_or((p, p), |(lo, hi)| (Point2::new(lo.x.min(p.x), lo.y.min(p.y)), Point2::new(hi.x.max(p.x), hi.y.max(p.y))))); } }
    b.map_or(Vec2::ZERO, |(a, b)| (a + b) * 0.5)
}

pub fn sketch_marks(id: u32, s: &Sketch, f: &Frame) -> Vec<Mark> {
    let mid = middle(s);
    s.constraints().iter().filter(|c| c.kind.is_size() && !c.quiet).filter_map(|c| {
        let n = N::Doc(At::Step(id, Key("size", c.id.number())));
        Some(match spot(s, c, mid)? {
            Spot::Dim(a, b, o) => Mark::Dim { n, a: to3(f, a), b: to3(f, b), out: f.dir_to_world(Vec3::new(o.x, o.y, 0.0)), px: 26.0, cut: false },
            Spot::Round { c, r, dia, turn } => Mark::Round { n, c: to3(f, c), z: f.z(), r, dia, turn: spin(f, turn), px: 30.0, cut: false },
            Spot::Angle { c, r, from, sweep } => { let a = from + sweep / 2.0; Mark::Label { p: to3(f, c + Vec2::new(a.cos(), a.sin()) * r), d: pt(24.0, -24.0), words: vec![Word::Num(n)], cut: false } }
        })
    }).collect()
}
/// An angle in a frame, seen from the axes that `Mark::Round` uses.
fn spin(f: &Frame, turn: f64) -> f64 { let d = f.dir_to_world(Vec3::new(turn.cos(), turn.sin(), 0.0)); let (u, v) = axes(f.z()); d.dot(v).atan2(d.dot(u)) }
fn axes(z: Vec3) -> (Vec3, Vec3) { let u = if z.z.abs() > 0.9 { Vec3::X } else { Vec3::Z.cross(z).normalized().unwrap_or(Vec3::X) }; let u = (u - z * u.dot(z)).normalized().unwrap_or(Vec3::X); (u, z.cross(u)) }

/// How thick a wall is, across the longest of its lines.
fn thick(w: &crate::work::Work, id: u32, f: &Frame, up: Vec3, n: N, cut: bool) -> Option<Mark> {
    let s = w.part.step(id)?;
    let lines = match &s.does { Does::Extrude(Extrude { thin: Some(_), of, shapes, lines, .. }) | Does::Revolve(Revolve { thin: Some(_), of, shapes, lines, .. }) => w.lines_of(*of, shapes, lines), Does::Rib(e) => w.lines_of(e.of, &[], &e.lines), _ => return None };
    let (l, p) = lines.into_iter().max_by(|a, b| a.1.length().total_cmp(&b.1.length()))?;
    let (p, d) = p.at(0.5);
    let shapes = &w.built.as_ref()?.step(id)?.did.shapes;
    let side = |k: Flank| shapes.iter().flat_map(|s| s.all()).filter(|q| Flank::read(q.0) == Some((l, k))).map(|q| q.1.foot(p)).min_by(|a, b| (*a - p).norm().total_cmp(&(*b - p).norm()));
    let (a, b) = (side(Flank::Left)?, side(Flank::Right)?);
    Some(Mark::Dim { n, a: to3(f, a) + up, b: to3(f, b) + up, out: f.dir_to_world(Vec3::new(d.x, d.y, 0.0)), px: 22.0, cut })
}

/// Everything a step has to say about its size.
pub fn of_step(v: &V<'_>, id: u32) -> Vec<Mark> {
    let a = v.a;
    let Some(w) = a.work() else { return vec![] };
    let Some(s) = w.part.step(id) else { return vec![] };
    let (t, cut) = (v.t, s.cuts());
    let num = |k: &'static str| doc(id, Key::new(k));
    let val = |n: &Num| w.vals.num(n).unwrap_or(0.0);
    let mut out = vec![];
    // the height of something that was pulled up stands at the point of its outline that is furthest right
    let down = s.does.down();
    let high = |f: &Frame, line: &[Vec2], h: f64, to: &To| -> Vec<Mark> {
        let z = if down { -f.z() } else { f.z() };
        let (from, till) = match to { To::Far => (0.0, h), To::Both => (-h / 2.0, h / 2.0), To::Two(_) => (0.0, h), _ => return vec![] };
        let eye = w.eye();
        let (lo, hi) = line.iter().fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(lo, hi), q| (Vec2::new(lo.x.min(q.x), lo.y.min(q.y)), Vec2::new(hi.x.max(q.x), hi.y.max(q.y))));
        let mid = to3(f, (lo + hi) * 0.5);
        let Some(p) = line.iter().map(|c| to3(f, *c)).max_by(|a, b| eye.project(*a).0.total_cmp(&eye.project(*b).0)) else { return vec![] };
        let flat = p - mid;
        let e = (flat - z * flat.dot(z)).normalized().unwrap_or(f.x());
        let mut l = vec![Mark::Dim { n: num("h"), a: p + z * from, b: p + z * till, out: e, px: 30.0, cut }];
        if let To::Two(q) = to { l.push(Mark::Dim { n: num("h2"), a: p, b: p - z * val(q), out: e, px: 30.0, cut }); }
        l
    };
    match &s.does {
        Does::Sketch(_) => if let (Some(k), Some(f)) = (s.sketch(), w.built.as_ref().and_then(|b| b.flats.get(&id))) { out.extend(sketch_marks(id, k, &f.frame)); },
        Does::Extrude(e) => if let Some(f) = w.built.as_ref().and_then(|b| b.flats.get(&e.of)) {
            let line: Vec<Vec2> = if crate::tools::is_thin(&s.does) { w.lines_of(e.of, &e.shapes, &e.lines).iter().flat_map(|l| l.1.trace(0.0, 1.0)).collect() } else {
                app_engine::shape::chosen(&f.plan.regions, &e.shapes).unwrap_or_default().iter().flat_map(|r| &r.outline.sides).flat_map(|s| s.piece.trace(0.0, 1.0)).collect()
            };
            let z = f.frame.z() * if down { -1.0 } else { 1.0 };
            let off = val(&e.start);
            let from = f.frame.with_origin(f.frame.origin() + z * off);
            let l = high(&from, &line, val(&e.h), &e.to);
            // where it begins away from its sketch, that distance stands below its height
            if off.abs() > 1e-6 && let Some(Mark::Dim { a, out: side, .. }) = l.first() { out.push(Mark::Dim { n: num("start"), a: *a - z * off, b: *a, out: *side, px: 30.0, cut }); }
            out.extend(l);
            out.extend(thick(w, id, &from, if matches!(e.to, To::Far) && !cut { z * val(&e.h) } else { Vec3::ZERO }, num("t"), cut));
        },
        Does::Revolve(Revolve { thin: Some(_), of, .. }) => if let Some(f) = w.built.as_ref().and_then(|b| b.flats.get(of)) {
            out.extend(thick(w, id, &f.frame, Vec3::ZERO, num("t"), cut));
            if let Some(l) = f.plan.lines.first() { out.push(Mark::Label { p: to3(&f.frame, l.1.at(0.5).0), d: pt(44.0, -44.0), words: vec![Word::Num(num("angle"))], cut }); }
        },
        Does::Revolve(e) => if let Some(f) = w.built.as_ref().and_then(|b| b.flats.get(&e.of)) && let Some(r) = f.plan.regions.list.first() { let q = r.point_inside(); out.push(Mark::Label { p: to3(&f.frame, q), d: pt(44.0, -44.0), words: vec![Word::Num(num("angle"))], cut }); },
        Does::Rib(e) => if let Some(f) = w.built.as_ref().and_then(|b| b.flats.get(&e.of)) {
            if e.grows == Grows::Down { out.extend(thick(w, id, &f.frame, Vec3::ZERO, num("t"), false)); }
            else if let Some(l) = w.lines_of(e.of, &[], &e.lines).iter().max_by(|a, b| a.1.length().total_cmp(&b.1.length())) {
                let (p, u) = l.1.at(0.5);
                let (t, z, p) = (val(&e.t), f.frame.z(), to3(&f.frame, p));
                let (lo, hi) = match e.stands { Stands::Middle => (-t / 2.0, t / 2.0), Stands::In => (0.0, t), Stands::Out => (-t, 0.0) };
                out.push(Mark::Dim { n: num("t"), a: p + z * lo, b: p + z * hi, out: f.frame.dir_to_world(Vec3::new(u.x, u.y, 0.0)), px: 22.0, cut: false });
            }
        },
        Does::Simple(e) => if let Some(f) = w.frame(&e.on) {
            let (c, ww, l, d) = (Vec2::new(val(&e.x), val(&e.y)), val(&e.w), val(&e.l), val(&e.d));
            let top = matches!(e.to, To::Far).then(|| f.z() * if down { -val(&e.h) } else { val(&e.h) }).unwrap_or(Vec3::ZERO);
            let up = if cut { Vec3::ZERO } else { top };
            let half = match e.shape { Outline::Circle => Vec2::new(d / 2.0, d / 2.0), Outline::Rect => Vec2::new(ww / 2.0, l / 2.0), Outline::Slot => Vec2::new(l / 2.0, d / 2.0) };
            // widths stand at the sides that face the eye
            let eye = w.eye();
            let near = |u: Vec3| if u.dot(eye.at - f.origin()) >= 0.0 { 1.0 } else { -1.0 };
            let (sx, sy) = (near(f.x()), near(f.y()));
            let wide = |n: N| Mark::Dim { n, a: to3(&f, c + Vec2::new(-half.x, half.y * sy)) + up, b: to3(&f, c + Vec2::new(half.x, half.y * sy)) + up, out: f.y() * sy, px: 26.0, cut };
            let deep = |n: N| Mark::Dim { n, a: to3(&f, c + Vec2::new(half.x * sx, -half.y)) + up, b: to3(&f, c + Vec2::new(half.x * sx, half.y)) + up, out: f.x() * sx, px: 26.0, cut };
            match e.shape { Outline::Circle => out.push(Mark::Round { n: num("d"), c: to3(&f, c) + up, z: f.z(), r: d / 2.0, dia: true, turn: 0.7, px: 32.0, cut }), Outline::Rect => { out.push(wide(num("w"))); out.push(deep(num("l"))); if val(&e.r) > 0.0 { out.push(Mark::Label { p: to3(&f, c + Vec2::new(half.x * sx, half.y * sy)) + up, d: pt(30.0, -38.0), words: vec![Word::Num(num("r"))], cut }); } } Outline::Slot => { out.push(wide(num("l"))); out.push(deep(num("d"))); } }
            // its corners, as round as they are
            let round = match e.shape { Outline::Circle => half.x, Outline::Rect => val(&e.r).clamp(0.0, half.x.min(half.y)), Outline::Slot => half.y };
            let line: Vec<Vec2> = (0..64).map(|i| { let a = i as f64 / 64.0 * std::f64::consts::TAU; let (u, v) = (a.cos(), a.sin()); c + Vec2::new((half.x - round).max(0.0) * u.signum() + round * u, (half.y - round).max(0.0) * v.signum() + round * v) }).collect();
            out.extend(high(&f, &line, val(&e.h), &e.to));
        },
        Does::Solid(e) => if let Some(f) = w.frame(&e.on) {
            let c = f.to_world(Vec3::new(val(&e.x), val(&e.y), val(&e.z)));
            out.push(Mark::Round { n: num("d"), c, z: f.z(), r: val(&e.d) / 2.0, dia: true, turn: 0.7, px: 32.0, cut });
            if e.shape == Round3::Cone { out.push(Mark::Dim { n: num("h"), a: c + f.x() * (val(&e.d) / 2.0), b: c + f.x() * (val(&e.d) / 2.0) + f.z() * val(&e.h), out: f.x(), px: 30.0, cut }); out.push(Mark::Round { n: num("d2"), c: c + f.z() * val(&e.h), z: f.z(), r: val(&e.d2) / 2.0, dia: true, turn: 2.2, px: 30.0, cut }); }
            if e.shape == Round3::Ring { out.push(Mark::Label { p: c + f.y() * (val(&e.d) / 2.0) + f.z() * (val(&e.d2) / 2.0), d: pt(-34.0, -40.0), words: vec![Word::Num(num("d2"))], cut }); }
        },
        Does::Hole(h) => if let Some((f, all)) = w.drilled(h) {
            let i = w.tool.as_ref().filter(|t| t.step == Some(id)).and_then(|t| t.spot).unwrap_or(0).min(all.len().saturating_sub(1));
            if let Some(p) = all.get(i).copied() {
                if h.fit == Fit::Plain {
                    if h.head != Head::None { out.push(Mark::Round { n: num("seat"), c: p, z: f.z(), r: val(&h.seat) / 2.0, dia: true, turn: 3.74, px: 46.0, cut }); }
                    out.push(Mark::Round { n: num("d"), c: p, z: f.z(), r: val(&h.d) / 2.0, dia: true, turn: 4.57, px: 54.0, cut });
                } else { let many = if h.circle.is_some() { 0 } else { all.len() }; out.push(Mark::Label { p, d: pt(34.0, -44.0), words: vec![Word::Say(Said::name(if many > 1 { format!("{many} × {}", h.screw) } else { h.screw.clone() }))], cut }); }
                if let Some(c) = &h.circle {
                    let r = val(&c.d) / 2.0;
                    let ring: Vec<Vec3> = (0..=72).map(|i| { let a = i as f64 / 72.0 * std::f64::consts::TAU; p + f.x() * (r * a.cos()) + f.y() * (r * a.sin()) }).collect();
                    out.push(Mark::Path { pts: ring, dash: true, c: t.blue, w: 1.25 });
                    out.push(Mark::Round { n: num("circle"), c: p, z: f.z(), r, dia: true, turn: 2.06, px: 40.0, cut: false });
                    let a = val(&c.turn).to_radians();
                    out.push(Mark::Label { p: p + f.x() * (r * a.cos()) + f.y() * (r * a.sin()), d: pt(-46.0, 40.0), words: vec![Word::Told(num("n"), |v| Said::measure(format!("{}×", fmt(v, 0))))], cut: false });
                } else if h.of == 0 && (h.spots.len() <= 1 || w.holds()) {
                    // how far it is from the middle of the face, along both directions
                    if let Some(s) = h.spots.get(i) {
                        let (x, y) = (val(&s.x), val(&s.y));
                        let o = |x: f64, y: f64| to3(&f, Vec2::new(x, y));
                        let k = Key("x", i as u32);
                        if x.abs() > 1e-6 { out.push(Mark::Dim { n: N::Doc(At::Step(id, k)), a: o(0.0, y), b: o(x, y), out: if y < 0.0 { -f.y() } else { f.y() }, px: 0.0, cut: false }); }
                        if y.abs() > 1e-6 { out.push(Mark::Dim { n: N::Doc(At::Step(id, Key("y", i as u32))), a: o(x, 0.0), b: o(x, y), out: if x < 0.0 { -f.x() } else { f.x() }, px: 0.0, cut: false }); }
                    }
                }
                if h.h.is_some() { let d = val(h.h.as_ref().unwrap_or(&Num::from(0.0))); let r = if h.fit == Fit::Plain { val(&h.d) / 2.0 } else { 3.0 }; out.push(Mark::Dim { n: num("h"), a: p + f.x() * r, b: p + f.x() * r - f.z() * d, out: f.x(), px: 24.0, cut }); }
            }
        },
        Does::Letters(e) => if let Some((_, q)) = w.writing_of(id) {
            let lines = q.lines();
            // the height stands at one end of the line that reaches farthest there
            let tall = |right: bool| {
                let end = |l: &(usize, Vec2, Vec2)| if right { l.2.x } else { l.1.x };
                let l = lines.iter().max_by(|a, b| if right { end(a).total_cmp(&end(b)) } else { end(b).total_cmp(&end(a)) })?;
                let foot = app_engine::letters::base(q.rows, l.0, q.tall);
                let (a, b) = (q.place(Vec2::new(end(l), foot))?, q.place(Vec2::new(end(l), foot + q.tall))?);
                Some(Mark::Dim { n: num("tall"), a: a.origin(), b: b.origin(), out: if right { a.x() } else { -a.x() }, px: 18.0, cut })
            };
            match (tall(true), tall(false)) { (Some(a), Some(b)) => out.push(Mark::Either(Box::new([a, b]))), (a, b) => out.extend(a.or(b)) }
            let say: fn(f64) -> Said = if cut { |v| say!("{} deep", fmt(v, 3)) } else { |v| say!("{} high", fmt(v, 3)) };
            // the depth leads to the first letter of the last line, or to the first one there that can be seen
            if let Some(l) = lines.last() {
                let spot = |l: &app_engine::letters::Letter, corner: Vec2| q.touch(l, corner).and_then(|p| q.place(p));
                let mut row = q.all.iter().filter(|x| x.row() == l.0);
                let first = row.clone().next().and_then(|x| spot(x, l.1));
                let eye = w.eye();
                let seen = row.find_map(|x| spot(x, l.1).filter(|f| f.z().dot(eye.at - f.origin()) > 0.0 && w.scene.clear(&eye, f.origin())));
                if let Some(f) = seen.or(first) { out.push(Mark::Label { p: f.origin(), d: pt(-30.0, 34.0), words: vec![Word::Told(num("h"), say)], cut }); }
            }
            // how far it is from the middle of the face, along both directions
            if w.holds() && let Some(f) = w.frame(&e.on) {
                let (x, y) = (val(&e.x), val(&e.y));
                let o = |x: f64, y: f64| to3(&f, Vec2::new(x, y));
                if x.abs() > 1e-6 { out.push(Mark::Dim { n: num("x"), a: o(0.0, y), b: o(x, y), out: if y < 0.0 { -f.y() } else { f.y() }, px: 0.0, cut: false }); }
                if y.abs() > 1e-6 { out.push(Mark::Dim { n: num("y"), a: o(x, 0.0), b: o(x, y), out: if x < 0.0 { -f.x() } else { f.x() }, px: 0.0, cut: false }); }
            }
        },
        Does::Round(q @ Round { vary: Some(v), .. }) => if let Some(c) = w.runs(&q.at).last() {
            let on = w.tool.as_ref().filter(|t| t.step == Some(id)).and_then(|t| t.spot);
            let nth = |k: &'static str, i: usize| doc(id, Key(k, i as u32));
            let mut say = |x: f64, words: Vec<Word>| if let Some(s) = c.at(x) { out.push(Mark::Label { p: s.at, d: pt(44.0, -40.0), words, cut }); };
            say(0.0, vec![Word::Num(num("r"))]);
            if !c.closed { say(1.0, vec![Word::Num(num("r2"))]); }
            for (i, b) in v.by.iter().enumerate() { say((val(&b.at) / 100.0).clamp(0.0, 1.0), if on == Some(i) { vec![Word::Num(nth("wide", i)), Word::Say(say!("at", as "between two numbers")), Word::Num(nth("at", i))] } else { vec![Word::Num(nth("wide", i))] }); }
        },
        Does::Round(_) | Does::Chamfer(_) => {
            let edges = w.picked_lines();
            let at = edges.last().and_then(|l| l.get(l.len() / 2).copied()).or_else(|| own_spot(w, id));
            let words = match &s.does {
                Does::Chamfer(c) if c.other.is_some() => vec![Word::Num(num("r")), Word::Say(Said::same("×")), Word::Num(num("r2"))],
                Does::Chamfer(c) if c.angle.is_some() => vec![Word::Num(num("r")), Word::Say(Said::same("×")), Word::Num(num("angle"))],
                Does::Chamfer(_) => vec![Word::Told(num("r"), |v| Said::measure(format!("{} × 45°", fmt(v, 3))))],
                Does::Round(q) if q.smooth => vec![Word::Say(say!("Smooth")), Word::Num(num("r"))],
                _ => vec![Word::Num(num("r"))],
            };
            if let Some(p) = at { out.push(Mark::Label { p, d: pt(44.0, -40.0), words, cut }); }
        }
        Does::Shell(_) => if let Some(p) = own_spot(w, id) { out.push(Mark::Label { p, d: pt(44.0, -40.0), words: vec![Word::Say(say!("Wall")), Word::Num(num("t"))], cut: false }); },
        Does::Thread(q) => if let Some(x) = w.built.as_ref().and_then(|b| b.step(id)).and_then(|d| d.did.threads.first()) {
            let (u, _) = axes(x.d);
            let r = x.crest.max(x.face);
            out.push(Mark::Label { p: x.o + u * r, d: pt(38.0, -40.0), words: vec![Word::Say(if q.left { say!("{} left", as "thread", q.size) } else { Said::name(q.size.clone()) })], cut: false });
            if q.len.is_some() { out.push(Mark::Dim { n: num("len"), a: x.o + u * r, b: x.o + u * r + x.d * x.len, out: u, px: 30.0, cut: false }); }
        },
        Does::Draft(_) => if let Some(p) = own_spot(w, id) { out.push(Mark::Label { p, d: pt(44.0, -40.0), words: vec![Word::Num(num("angle"))], cut: false }); },
        Does::Push(q) => if let Some((p, d)) = q.faces.last().and_then(|f| w.face_before(f)) {
            let e = w.eye().x;
            out.push(Mark::Dim { n: num("d"), a: p, b: p + d * val(&q.d), out: (e - d * e.dot(d)).normalized().unwrap_or(e), px: 34.0, cut: val(&q.d) < 0.0 });
        },
        Does::Pattern(p) => if let Some(q) = w.bounds().center().is_finite().then(|| w.bounds().center()) {
            let word = |n: &'static str| Word::Told(num(n), |v| Said::measure(format!("{}×", fmt(v, 0))));
            match &p.how { Array::Ring(_) => out.push(Mark::Label { p: nearest_own(w, id).unwrap_or(q), d: pt(-46.0, 40.0), words: vec![word("n")], cut: false }), Array::Grid(_) => out.push(Mark::Label { p: nearest_own(w, id).unwrap_or(q), d: pt(44.0, -40.0), words: vec![word("n"), Word::Num(num("gap"))], cut: false }) }
        },
        Does::Curve(e) if !matches!(e.how, Bow::Through | Bow::Formula | Bow::Net) => if let Some(f) = w.frame(&e.on) {
            let c = f.to_world(Vec3::new(val(&e.x), val(&e.y), 0.0));
            out.push(Mark::Round { n: num("d"), c, z: f.z(), r: val(&e.d) / 2.0, dia: true, turn: 3.9, px: 34.0, cut: false });
            if e.how == Bow::Helix {
                let up = f.z() * if e.flip { -val(&e.h) } else { val(&e.h) };
                let r = val(&e.d).max(e.d2.as_ref().map_or(0.0, &val)) / 2.0;
                out.push(Mark::Dim { n: num("h"), a: c + f.x() * r, b: c + f.x() * r + up, out: f.x(), px: 34.0, cut: false });
                if let Some(d) = &e.d2 { out.push(Mark::Round { n: num("d2"), c: c + up, z: f.z(), r: val(d) / 2.0, dia: true, turn: 2.2, px: 30.0, cut: false }); }
            }
        },
        Does::Flex(q) => out.extend(crate::flexing::marks(w, t, id, q, val)),
        Does::Plate(q) if q.form == Form::Rect => if let Some(f) = w.frame(&q.on) {
            let c = f.to_world(Vec3::new(val(&q.x), val(&q.y), 0.0));
            let (x, y) = (f.x() * (val(&q.w) / 2.0), f.y() * (val(&q.l) / 2.0));
            out.push(Mark::Dim { n: num("w"), a: c - x - y, b: c + x - y, out: -f.y(), px: 30.0, cut: false });
            out.push(Mark::Dim { n: num("l"), a: c + x - y, b: c + x + y, out: f.x(), px: 30.0, cut: false });
        },
        Does::Plate(q) => if let Some(p) = own_spot(w, id) { out.push(Mark::Label { p, d: pt(44.0, -40.0), words: vec![Word::Num(num(if q.form == Form::Path { "wide" } else { "t" }))], cut: false }); },
        Does::Flange(q) => {
            // from the outside of the bend to the end, at the side that lies nearest
            let eye = w.eye().at;
            let ends = w.shown.iter().flat_map(|s| s.solid.faces.iter().zip(&s.seen.faces)).filter(|(f, _)| f.step == id && f.side == app_doc::names::Side::Wall(3));
            if let Some((_, g)) = ends.min_by(|a, b| a.1.spot.dist(eye).total_cmp(&b.1.spot.dist(eye))) {
                let e = w.eye().x;
                out.push(Mark::Dim { n: num("h"), a: g.spot, b: g.spot - g.out * val(&q.h), out: (e - g.out * e.dot(g.out)).normalized().unwrap_or(e), px: 34.0, cut: false });
                if (val(&q.angle) - 90.0).abs() > 1e-9 { out.push(Mark::Label { p: g.spot, d: pt(-40.0, -36.0), words: vec![Word::Num(num("angle"))], cut: false }); }
            }
        },
        Does::Hem(q) => if let Some(p) = own_spot(w, id) { out.push(Mark::Label { p, d: pt(44.0, -40.0), words: vec![Word::Num(num(if q.curl == Curl::Rolled { "d" } else { "l" }))], cut: false }); },
        Does::Stamp(q) => if let Some((f, all)) = crate::forming::places(&s.does).and_then(|h| w.drilled(&h)) {
            let i = w.tool.as_ref().filter(|t| t.step == Some(id)).and_then(|t| t.spot).unwrap_or(0).min(all.len().saturating_sub(1));
            if let Some(p) = all.get(i).copied() {
                let round = matches!(q.press, app_doc::metal::Press::Dimple | app_doc::metal::Press::Collar);
                if round { out.push(Mark::Round { n: num("d"), c: p, z: f.z(), r: val(&q.d) / 2.0, dia: true, turn: 4.57, px: 54.0, cut: false }); } else {
                    let a = val(&q.turn).to_radians();
                    let (x, y) = (f.x() * a.cos() + f.y() * a.sin(), f.y() * a.cos() - f.x() * a.sin());
                    let (l, k) = (x * (val(&q.l) / 2.0), y * (val(&q.w) / 2.0));
                    out.push(Mark::Dim { n: num("l"), a: p - l - k, b: p + l - k, out: -y, px: 26.0, cut: false });
                    out.push(Mark::Dim { n: num("w"), a: p + l - k, b: p + l + k, out: x, px: 26.0, cut: false });
                }
            }
        },
        Does::Convert(_) | Does::Morph(_) => if let Some(p) = own_spot(w, id) { out.push(Mark::Label { p, d: pt(44.0, -40.0), words: vec![Word::Num(num("t"))], cut: false }); },
        Does::Plastic(q) => plastic(w, id, q, &num, &mut out),
        Does::Fold(q) => if let Some(p) = own_spot(w, id) { out.push(Mark::Label { p, d: pt(44.0, -40.0), words: vec![Word::Num(num(if q.jog.is_some() { "jog" } else { "angle" }))], cut: false }); },
        Does::Sweep(e) if e.wire.is_some() => if let Some(p) = own_spot(w, id) { out.push(Mark::Label { p, d: pt(44.0, -40.0), words: vec![Word::Num(num("d"))], cut }); },
        Does::Plane(e) if e.how == app_doc::steps::Lies::Off => if let Some(f) = w.frame(&e.from) { let c = w.plane_middle(&On::Plane(id), &f); let r = w.plane_half() * 0.8; let b = f.to_world(Vec3::new(c.x + r, c.y - r, 0.0)); out.push(Mark::Dim { n: num("d"), a: b, b: b + f.z() * val(&e.d), out: f.x(), px: 22.0, cut: false }); },
        _ => {}
    }
    out
}
/// The number that says most, where the thing stands.
fn plastic(w: &Work, id: u32, q: &app_doc::plastic::Plastic, num: &dyn Fn(&'static str) -> N, out: &mut Vec<Mark>) {
    use app_doc::plastic::What;
    let t = w.tool.as_ref().filter(|t| t.step == Some(id));
    let i = t.and_then(|t| t.spot);
    let at = if q.what == What::Snap { w.hooks().get(i.unwrap_or(0)).copied().flatten().map(|s| s.0) } else if q.at_spots() { w.place_at(q, i.unwrap_or(0).min(q.spots.len().saturating_sub(1))) } else { None };
    let Some(p) = at.or_else(|| own_spot(w, id)) else { return };
    let words = match q.what {
        What::Boss => vec![Word::Say(Said::name(if q.spots.len() > 1 { format!("{} × {}", q.spots.len(), q.screw) } else { q.screw.clone() }))],
        What::Snap => vec![Word::Told(num("y"), |v| say!("Hook {}", fmt(v, 2)))],
        What::Lip | What::Foot if !q.pit => vec![Word::Num(num("h"))],
        What::Hinge => vec![Word::Num(num("film"))],
        What::Vent => vec![Word::Num(num("s"))],
        _ => vec![Word::Num(num("deep"))],
    };
    out.push(Mark::Label { p, d: pt(44.0, -44.0), words, cut: matches!(q.what, What::Vent) || q.pit });
}
/// Where a size of a step is written that has no place of its own: at the face that was picked, if the step made it.
fn own_spot(w: &Work, id: u32) -> Option<Vec3> {
    let eye = w.eye();
    let picked = w.sel.iter().rev().find_map(|p| if let Sel::Face(f) = &p.what && f.step == id { let (b, i) = w.find_face(f)?; let g = &w.shown[b].seen.faces[i]; Some((g.spot, g.out)) } else { None });
    picked.filter(|(p, n)| n.dot(eye.at - *p) > 0.0 && w.scene.clear(&eye, *p)).map(|x| x.0).or_else(|| nearest_own(w, id))
}
/// The middle of the face of a step that lies nearest to the eye.
pub fn nearest_own(w: &Work, id: u32) -> Option<Vec3> {
    let eye = w.eye();
    let all = w.shown.iter().flat_map(|s| s.solid.faces.iter().zip(&s.seen.faces).filter(|(f, _)| f.step == id).map(|(_, g)| (g.spot, g.out)));
    let seen: Vec<(Vec3, Vec3)> = all.collect();
    seen.iter().filter(|(p, n)| n.dot(eye.at - *p) > 0.0 && w.scene.clear(&eye, *p)).chain(seen.iter()).map(|x| x.0).next().or_else(|| w.shown.first().and_then(|s| s.solid.faces.iter().find(|f| f.step == id).map(|f| vec(f.near))))
}

impl Plate {
    /// Places marks one after the other. Those that can move away come last.
    pub fn marks(&mut self, v: &mut V<'_>, list: Vec<Mark>) {
        let (mut late, mut first) = (vec![], vec![]);
        for m in list { if matches!(m, Mark::Round { .. } | Mark::Label { .. }) { late.push(m); } else { first.push(m); } }
        for m in first.into_iter().chain(late) { self.mark(v, m); }
    }
    fn number(&mut self, v: &mut V<'_>, n: &N) -> Option<(Info, f32)> {
        if !self.done.insert(n.clone()) { return None; }
        let i = v.a.info(n)?;
        let w = Self::width(v, n, &i);
        Some((i, w))
    }
    fn width(v: &V<'_>, n: &N, i: &Info) -> f32 {
        let (s, u) = shown(i);
        let w = crate::letter::wide(Said::measure(format!("{s}{u}")));
        if v.a.typing.as_ref().is_some_and(|q| q.place == place("part", n)) { w.max(58.0) } else { w }
    }
    /// Which way a distance moves away from what it measures, and how far, until its number stands on nothing else.
    fn aside(&self, w: &Work, (p3, q3, out): (Vec3, Vec3, Vec3), px: f32, nw: f32) -> (Pt, f32) {
        let (p, q) = (w.seen_at(p3), w.seen_at(q3));
        // outward on the screen; if that way leads straight at the eye, square to the line
        let mm = w.eye().pixel(p3);
        let o = w.seen_at(p3 + out * (mm * 40.0)) - p;
        let d = (q - p).unit();
        let side = if d.side().dot((p + q) * 0.5 - w.seen_at(w.bounds().center())) < 0.0 { d.side() * -1.0 } else { d.side() };
        let away = if o.len() < 9.0 { side } else { o.unit() };
        let half = half_of(d, nw);
        let clear = |away: Pt, far: f32| {
            let (p2, q2) = (p + away * far, q + away * far);
            let m = if (q2 - p2).len() > 2.0 * half + 26.0 { (p2 + q2) * 0.5 } else { q2 + d * (half + 20.0) };
            let r = rect(m.x - nw / 2.0, m.y - 11.0, nw, 22.0);
            r.x >= self.room.x && r.y >= self.room.y && r.right() <= self.room.right() && r.bottom() <= self.room.bottom() && self.free(r)
        };
        // a number that left the stage would stand at its edge, far from its lines: rather on the other side then
        let steps = || (0..7).map(|k| px + 24.0 * k as f32);
        steps().map(|f| (away, f)).chain(steps().map(|f| (away * -1.0, f))).find(|x| clear(x.0, x.1)).unwrap_or((away, px))
    }
    /// The better one of two places for the same distance: in sight, and as near as possible to what it measures.
    fn better(&self, v: &V<'_>, two: [Mark; 2]) -> Option<Mark> {
        let w = v.a.work()?;
        let eye = w.eye();
        let cost = |m: &Mark| {
            let Mark::Dim { n, a, b, out, px, .. } = m else { return 0.0 };
            let Some(i) = v.a.info(n) else { return 0.0 };
            let hidden = !w.scene.clear(&eye, *a) || !w.scene.clear(&eye, *b);
            self.aside(w, (*a, *b, *out), *px, Self::width(v, n, &i)).1 + if hidden { 1000.0 } else { 0.0 }
        };
        let [a, b] = two;
        Some(if cost(&b) < cost(&a) { b } else { a })
    }
    fn mark(&mut self, v: &mut V<'_>, m: Mark) {
        let (a, t) = (v.a, v.t);
        let Some(w) = a.work() else { return };
        let see = |p: Vec3| w.seen_at(p);
        let ink = |cut: bool| if cut { (t.orange, t.orange_ink) } else { (t.blue, t.blue_ink) };
        match m {
            Mark::Either(two) => if let Some(m) = self.better(v, *two) { self.mark(v, m); },
            Mark::Path { pts, dash, c, w: k } => { let l: Vec<Pt> = pts.into_iter().map(see).collect(); self.line(l, k, c, dash); }
            Mark::Dim { n, a: p3, b: q3, out, px, cut } => {
                let (c, ink) = ink(cut);
                let (p, q) = (see(p3), see(q3));
                if (q - p).len() < 5.0 { return; }
                let Some((_, nw)) = self.number(v, &n) else { return };
                let (away, far) = self.aside(w, (p3, q3, out), px, nw);
                let d = (q - p).unit();
                let half = half_of(d, nw);
                let e = a.num_as(n, "part", How::Part, None, ink).h(22.0);
                let (p2, q2) = (p + away * far, q + away * far);
                if far > 6.0 { self.line(vec![p + away * 3.0, p2 + away * 6.0], 1.0, c, false); self.line(vec![q + away * 3.0, q2 + away * 6.0], 1.0, c, false); }
                if (q2 - p2).len() > 2.0 * half + 26.0 {
                    let m = (p2 + q2) * 0.5;
                    self.line(vec![p2, m - d * half], 1.25, c, false);
                    self.line(vec![m + d * half, q2], 1.25, c, false);
                    self.tip(p2, d * -1.0, c);
                    self.tip(q2, d, c);
                    self.put(m, nw, 22.0, e);
                } else {
                    let m = q2 + d * (half + 20.0);
                    self.line(vec![p2 - d * 18.0, q2 + d * 18.0], 1.25, c, false);
                    self.tip(p2, d, c);
                    self.tip(q2, d * -1.0, c);
                    self.put(m, nw, 22.0, e);
                }
            }
            Mark::Told { a, b, words } => {
                let (p, q) = (see(a), see(b));
                let (c, wide) = (t.blue, crate::letter::wide(Said::measure(words.clone())) + 8.0);
                let d = if (q - p).len() < 0.5 { return } else { (q - p).unit() };
                // the words stand beyond one end or the other: where nothing else does, and beside the part rather than on it
                let half = (wide * d.x.abs() + 22.0 * d.y.abs()) / 2.0 + 2.0;
                let spot = |to: Pt, d: Pt| to + d * (half + 20.0);
                let eye = w.eye();
                let bad = |m: Pt| {
                    let on = [-0.5, 0.0, 0.5].iter().filter(|k| w.scene.anything(eye.ray((m.x + wide * **k - w.room.x) as f64, (m.y - w.room.y) as f64))).count();
                    on + if self.free(rect(m.x - wide / 2.0, m.y - 11.0, wide, 22.0)) { 0 } else { 10 }
                };
                let (from, to, d) = if bad(spot(p, d * -1.0)) < bad(spot(q, d)) { (q, p, d * -1.0) } else { (p, q, d) };
                self.line(vec![from - d * 18.0, to + d * 18.0], 1.25, c, false);
                self.tip(from, d, c);
                self.tip(to, d * -1.0, c);
                self.put(spot(to, d), wide, 22.0, row().round(R1).justify(app_ui::el::Put::Center).fill(t.halo.fade(0.84)).kid(text(words, size(15.0).weight(600).even()).ink(t.blue_ink)));
            }
            Mark::Round { n, c: c3, z, r, dia, turn, px, cut } => {
                let (c, ink) = ink(cut);
                let Some((_, nw)) = self.number(v, &n) else { return };
                let (x, y) = axes(z);
                let u = x * turn.cos() + y * turn.sin();
                let (e, m) = (see(c3 + u * r), see(c3));
                let far = see(c3 - u * r);
                let d = if (e - m).len() < 1.0 { pt(0.7, -0.7) } else { (e - m).unit() };
                let right = d.x >= 0.0;
                let mut k = e + d * px;
                // up or down until it is free
                let way = if d.y < 0.0 { -12.0 } else { 12.0 };
                let mid = |k: Pt| pt(if right { k.x + 14.0 + nw / 2.0 } else { k.x - 14.0 - nw / 2.0 }, k.y);
                for _ in 0..7 { let q = mid(k); if self.free(rect(q.x - nw / 2.0, q.y - 11.0, nw, 22.0)) { break; } k.y += way; }
                self.line(vec![if dia { far } else { m }, e, k, pt(if right { k.x + 12.0 } else { k.x - 12.0 }, k.y)], 1.25, c, false);
                self.tip(e, d, c);
                if dia { self.tip(far, (far - m).unit(), c); }
                let el = a.num_as(n, "part", How::Part, None, ink).h(22.0);
                self.put(mid(k), nw, 22.0, el);
            }
            Mark::Label { p, d, words, cut } => {
                let (c, ink) = ink(cut);
                let at = see(p);
                let (mut els, mut wide) = (vec![], 0.0f32);
                for q in words {
                    match q {
                        Word::Say(s) => { wide += v.wide(&s, ty()) + 8.0; els.push(text(s, ty()).ink(ink).margin(0.0, 4.0, 0.0, 4.0)); }
                        Word::Num(n) => { let Some((_, k)) = self.number(v, &n) else { continue }; wide += k; els.push(a.num_as(n, "part", How::Part, None, ink).h(22.0)); }
                        Word::Told(n, f) => { let Some((i, _)) = self.number(v, &n) else { continue }; wide += crate::letter::wide(f(i.value)); els.push(a.num_as(n, "part", How::Part, Some(&f), ink).h(22.0)); }
                    }
                }
                if els.is_empty() { return; }
                let mid = |k: Pt| pt(if d.x >= 0.0 { k.x + wide / 2.0 } else { k.x - wide / 2.0 }, k.y);
                // further and further out, then the same on the other side
                let up = if d.y < 0.0 { -12.0 } else { 12.0 };
                let ways: Vec<Pt> = [1.0, -1.0].iter().flat_map(|s| (0..8).map(move |i| at + pt(d.x, s * (d.y + up * i as f32)))).collect();
                let k = ways.iter().copied().find(|k| { let q = mid(*k); self.room.has(pt(q.x, q.y)) && self.free(rect(q.x - wide / 2.0, q.y - 11.0, wide, 22.0)) }).unwrap_or(ways[7]);
                let b = self.put(mid(k), wide, 22.0, row().round(R1).fill(t.halo.fade(0.84)).kids(els));
                let end = pt(if b.mid().x > at.x { b.x } else { b.right() }, b.mid().y);
                self.line(vec![at, end], 1.25, c, false);
                self.inks.push(Ink::Dot(at, 2.6, c));
            }
        }
    }

    /// The arrow that is pulled, with the engraved scale beside it.
    pub fn grip(&mut self, v: &mut V<'_>, g: &Grip) {
        let (a, t) = (v.a, v.t);
        let Some(w) = a.work() else { return };
        let c = if g.cut { t.orange } else { t.blue };
        let held = a.held.as_ref().filter(|h| h.place == g.place);
        // while it is held it follows the hand, not the shape, which comes a moment later
        let at = held.filter(|h| !w.holds() && h.grip.gain.abs() > 1e-9).map_or(g.at, |h| h.grip.at + h.grip.dir * ((h.value - h.first()) / h.grip.gain));
        let p = w.seen_at(at);
        let mm = w.eye().pixel(at);
        let far = w.seen_at(at + g.dir * (mm * 46.0));
        let l = (far - p).len();
        let look = l <= 9.0;
        let d = if look { pt(0.0, -1.0) } else { (far - p).unit() };
        // how much shorter it looks than it is
        let k = if look { 1.0 } else { (l / 46.0).max(0.35) };
        let m = p + d * (46.0 * k);
        if let (Some(z), false) = (g.zero, look) { self.scale(v, g, z, d, l / 46.0 / mm as f32, c); }
        if !look { self.line(vec![p, m], 2.0, c, false); }
        let s = d.side() * 6.5;
        self.inks.push(Ink::Tip(m + d * 27.0, m + d * 13.0 + s, m + d * 13.0 - s, c));
        if g.gain.abs() == 2.0 || g.turns { self.inks.push(Ink::Tip(m - d * 27.0, m - d * 13.0 + s, m - d * 13.0 - s, c)); }
        self.inks.push(Ink::Dot(p, 3.0, c));
        let (r, live) = (self.room, held.is_some());
        let (ga, gb) = (g.clone(), g.clone());
        let place = g.place;
        let e = draw(move |b, n| { let k = if n.hover || live { 1.18 } else { 1.0 }; b.disc(n.r.mid(), 7.5 * k, t.field, 2.5 * k, c); }).named(a.info(&g.n).map_or(say!("Arrow"), |i| i.name)).id(("grip", place)).size(34.0, 34.0).round(17.0).cursor(if d.x.abs() > d.y.abs() { Cursor::Slide } else { Cursor::SlideUp })
            .drag(move |d| { let g = ga.clone(); Some(act(move |a| a.pull(g.clone(), d))) }).click(act(move |a| { let n = gb.n.clone(); let k = crate::num::place("part", &n); a.type_into(n, k, None); }));
        self.els.push(e.abs(Some(m.x - 17.0 - r.x), Some(m.y - 17.0 - r.y), None, None));
        self.boxes.push(rect(m.x - 15.0, m.y - 15.0, 30.0, 30.0));
    }
    fn scale(&mut self, v: &mut V<'_>, g: &Grip, zero: Vec3, d: Pt, px: f32, c: Color) {
        let Some(w) = v.a.work() else { return };
        let val = v.a.info(&g.n).map_or(0.0, |i| i.value.abs());
        // millimetres of way for one of the number
        let way = 1.0 / g.gain.abs().max(1e-9);
        let Some(unit) = [0.1f64, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0].into_iter().find(|u| (*u * way) as f32 * px >= 5.0) else { return };
        let n = if d.side().x > 0.0 { d.side() } else { d.side() * -1.0 };
        let end = ((val + 0.8 * unit * 10.0) / unit).ceil().min(400.0) as i64;
        let at = |x: f64| w.seen_at(zero + g.dir * (x * way));
        self.line(vec![at(0.0), at(end as f64 * unit)], 1.0, c, false);
        for i in 0..=end {
            let q = at(i as f64 * unit);
            self.line(vec![q, q + n * if i % 10 == 0 { 13.0 } else if i % 5 == 0 { 9.0 } else { 5.0 }], 1.0, c, false);
            if i % 10 == 0 {
                let (m, ends) = (q + n * 19.0, n.x <= 0.0);
                let l = crate::letter::trace(&fmt(i as f64 * unit, 1), m, 9.0, ends);
                let wide = l.iter().flatten().map(|p| (p.x - m.x).abs()).fold(0.0, f32::max);
                self.boxes.push(rect(if ends { m.x - wide } else { m.x }, m.y - 5.0, wide, 10.0));
                for p in l { self.inks.push(Ink::Word(p, 1.1, c)); }
            }
        }
        let q = at(val);
        self.line(vec![q - n * 6.0, q + n * 17.0], 2.2, c, false);
    }
}

