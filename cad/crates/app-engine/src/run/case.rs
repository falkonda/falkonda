//! Gives a case its shape: a tub with posts, a lid with what presses the board down, and printed buttons. Where all of it
//! stands is worked out by `app-case`. Every piece has its own number, made from the hole or part of the board it
//! belongs to, so its faces keep their names when the board changes.
use ecad_say::say;
use super::{Made, Run, number};
use crate::fault::{Do, Fault, Mend};
use crate::knows::{Knows, mark};
use crate::shape::Shape;
use crate::store::Mix;
use app_case::{FAN, Fit, Flat, Level, Over, Set};
use app_doc::case::{Case, Look};
use app_doc::names::Body as Name;
use app_doc::{At, Step};
use app_sketch::{Piece, Point2};
use kern_math::{Frame, Vec3};
use kern_occt::Occt;
use kern_occt::show::trace;
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Chamfer as Bevel};
use std::f64::consts::TAU;

/// The numbers of the pieces. They are written into files, so they stay as they are.
const OUTER: u32 = 0;
const INNER: u32 = 1;
const PLATE: u32 = 2;
const FOOT: u32 = 3;
const EDGE: u32 = 4;
const RAILS: u32 = 1_000_000;
const SLITS: u32 = 2_000_000;
/// Pieces that belong to a hole or a part: its number times 64, and one of these.
const POST: u32 = 0;
const BORE: u32 = 1;
const PILLAR: u32 = 2;
const SCREW: u32 = 3;
const WIDE: u32 = 4;
const NOSE: u32 = 5;
const TOP: u32 = 6;
const PIN: u32 = 7;
const DRIVER: u32 = 8;

fn flat(f: &Flat) -> Shape { let [x, y] = f.mid(); if f.round() { Shape::circle(Point2::new(x, y), f.w()) } else { Shape::rect(Point2::new(x, y), f.w(), f.h(), f.r) } }
fn disc(x: f64, y: f64, r: f64) -> Shape { Shape::circle(Point2::new(x, y), 2.0 * r) }
/// The number of a slit: first its side, then its place there.
fn slit(q: &app_case::Slit) -> u32 { SLITS + q.look as u32 * 100_000 + q.no }

impl Run<'_> {
    pub(super) fn case(&mut self, s: &Step, c: &Case) -> Do<()> {
        let set = Set::of(c, &self.v).map_err(|w| { let f = Fault::new(w.why); match w.works { Some(v) => f.fix(say!("Use {}", super::mm(v)), Mend::Set(At::Step(s.id, w.key), v)), None => f } })?;
        let m = Fit::of(&c.board, &set);
        for q in m.checks.iter().filter(|q| q.level != Level::Ok) {
            let mut f = Fault::new(q.name.clone().then(q.say.clone(), ". "));
            if let Some([x, y, z]) = q.at { f = f.at(Vec3::new(x, y, z)); }
            if let Some(x) = &q.fix && let [(k, v)] = x.to[..] { f = f.fix(x.say.clone(), Mend::Set(At::Step(s.id, k), v)); }
            self.remark(f);
        }
        let up = |z: f64| Frame::WORLD.with_origin(Vec3::new(0.0, 0.0, z));

        // the tub
        let round = |r: f64| (m.ro * 0.8).min(r);
        let outer = self.bar(s, OUTER, up(0.0), &Shape::rect(Point2::ZERO, 2.0 * m.xo, 2.0 * m.yo, m.ro), 0.0, m.rim)?;
        let outer = self.soften(s, FOOT, outer, 0.0, round(0.6f64.min(set.floor * 0.5)), true)?;
        let mut cut = vec![self.bar(s, INNER, up(set.floor), &Shape::rect(Point2::ZERO, 2.0 * m.xi, 2.0 * m.yi, m.ri), 0.0, m.rim - set.floor + 1.0)?];
        let tub = self.mixed(s, outer, &cut, BoolOp::Difference)?;
        cut.clear();
        let mut add = vec![];
        for p in &m.posts {
            let q = disc(p.x, p.y, p.r);
            add.push(self.bar(s, 64 * p.no + POST, up(set.floor), &q, -set.floor * 0.5, m.under - set.floor)?);
            if p.bore > 0.0 { cut.push(self.bar(s, 64 * p.no + BORE, up(m.under), &disc(p.x, p.y, p.bore / 2.0), 1.0, m.low - m.under)?); }
        }
        let side = |l: Look| {
            let (u, n) = l.ways();
            let far = if matches!(l, Look::Front | Look::Back) { m.yo } else { m.xo };
            Frame::new(Vec3::new(n[0] * far, n[1] * far, 0.0), Vec3::new(n[0], n[1], 0.0), Vec3::new(u[0], u[1], 0.0))
        };
        for q in &m.cuts {
            let Some(f) = side(q.look) else { continue };
            let (through, no) = (-(set.wall + set.gap), 64 * q.nos[0]);
            cut.push(self.bar(s, no + WIDE, f, &flat(&q.big), 1.0, if q.depth > 0.0 { -q.depth } else { through })?);
            if let Some(n) = &q.nose { cut.push(self.bar(s, no + NOSE, f, &flat(n), 1.0, through)?); }
        }
        // no deeper than the wall: posts stand behind it
        let wall = -(set.wall + 0.2);
        for q in m.slits.iter().filter(|q| q.look != Look::Up) { let Some(f) = side(q.look) else { continue }; cut.push(self.bar(s, slit(q), f, &flat(&q.at), 1.0, wall)?); }
        if let Some(q) = m.fan.filter(|q| q.look != Look::Up) && let Some(f) = side(q.look) { for (i, k) in std::iter::once(q.hole()).chain(q.screws()).enumerate() { cut.push(self.bar(s, FAN + number(i), f, &flat(&k), 1.0, wall)?); } }
        let tub = self.mixed(s, tub, &add, BoolOp::Union)?;
        let tub = self.mixed(s, tub, &cut, BoolOp::Difference)?;

        // the lid
        let lid = self.bar(s, PLATE, up(m.rim), &Shape::rect(Point2::ZERO, 2.0 * m.xo, 2.0 * m.yo, m.ro), 0.0, set.lid)?;
        let lid = self.soften(s, EDGE, lid, m.out, round(1.0f64.min(set.lid * 0.5)), false)?;
        let (mut add, mut cut) = (vec![], vec![]);
        for p in &m.posts {
            let Some(r) = p.over else { continue };
            add.push(self.bar(s, 64 * p.no + PILLAR, up(m.rim), &disc(p.x, p.y, r), set.lid * 0.5, m.air() - m.rim)?);
            if let Some(h) = m.screw && p.bore > 0.0 {
                // half of the hole for a flat head, seen from the side
                let (w, r) = (h.screw.cone / 2.0, h.screw.clear / 2.0);
                cut.push(self.lathe(s, 64 * p.no + SCREW, [p.x, p.y, m.out], &[(0.0, 1.0), (w, 1.0), (w, 0.0), (r, r - w), (r, m.air() - m.out - 1.0), (0.0, m.air() - m.out - 1.0)])?);
            }
        }
        for (i, r) in m.rails.iter().enumerate() { add.push(self.bar(s, RAILS + number(i), up(m.rim), &flat(r), set.lid * 0.5, m.rail() - m.rim)?); }
        for q in &m.lid {
            let k = match q.over { Over::Driver(i) => DRIVER + i.min(63 - DRIVER), _ => TOP };
            cut.push(self.bar(s, 64 * q.no + k, up(m.out), &flat(&q.at), 1.0, -set.lid - 0.5)?);
        }
        for q in m.slits.iter().filter(|q| q.look == Look::Up) { cut.push(self.bar(s, slit(q), up(m.out), &flat(&q.at), 1.0, -set.lid - 0.5)?); }
        if let Some(q) = m.fan.filter(|q| q.look == Look::Up) { for (i, f) in std::iter::once(q.hole()).chain(q.screws()).enumerate() { cut.push(self.bar(s, FAN + number(i), up(m.out), &flat(&f), 1.0, -set.lid - 0.5)?); } }
        let lid = self.mixed(s, lid, &add, BoolOp::Union)?;
        let lid = self.mixed(s, lid, &cut, BoolOp::Difference)?;

        let mut all = vec![tub, lid];
        for p in &m.pins {
            let (h, e) = (p.high - p.low, 0.4);
            let mut row = vec![(0.0, 0.0), (p.r, 0.0)];
            if let Some((a, b, r)) = p.collar { row.extend([(p.r, a - p.low), (r, a - p.low), (r, b - p.low), (p.r, b - p.low)]); }
            row.extend([(p.r, h - e), (p.r - e, h), (0.0, h)]);
            row.dedup();
            all.push(self.lathe(s, 64 * p.no + PIN, [p.x, p.y, p.low], &row)?);
        }
        self.settle(s.id, vec![], all)
    }

    /// A shape on a plane, pulled from one height above it to another.
    pub(super) fn bar(&mut self, s: &Step, copy: u32, frame: Frame, q: &Shape, a: f64, b: f64) -> Do<Made> {
        let (lo, hi) = (a.min(b), a.max(b));
        let f = self.eng.own(s.id, copy);
        let (lines, caps) = Self::caps(std::slice::from_ref(q));
        self.know(f, Knows::Pull { frame, lines, caps, lo, hi });
        let base = frame.with_origin(frame.origin() + frame.z() * lo);
        let dir = frame.z() * (hi - lo);
        self.one(q.mix(Mix::new("pull").frame(&base).vec(dir).int(f)).done(), f, |cx| Occt.extrude(cx, &q.profile(base), dir))
    }

    /// Turned about an upright line. The row goes round half of its section: how far from the line, and how high.
    fn lathe(&mut self, s: &Step, copy: u32, [x, y, z]: [f64; 3], row: &[(f64, f64)]) -> Do<Made> {
        let o = Vec3::new(x, y, z);
        let Some(frame) = Frame::new(o, -Vec3::Y, Vec3::X) else { return crate::fault::no(say!("The place is not a number")) };
        let p: Vec<Point2> = row.iter().map(|p| Point2::new(p.0, p.1)).collect();
        // the inside of it has to lie to the left of the way round
        let turn: f64 = (0..p.len()).map(|i| p[i].cross(p[(i + 1) % p.len()])).sum();
        let side = |i: usize| { let (a, b) = (p[i], p[(i + 1) % p.len()]); (number(i) + 1, if turn > 0.0 { Piece::Line { a, b } } else { Piece::Line { a: b, b: a } }) };
        let outer = if turn > 0.0 { (0..p.len()).map(side).collect() } else { (0..p.len()).rev().map(side).collect() };
        let q = Shape { outer, holes: vec![] };
        let f = self.eng.own(s.id, copy);
        let (lines, caps) = Self::caps(std::slice::from_ref(&q));
        self.know(f, Knows::Turn { frame, lines, caps, o, axis: Vec3::Z });
        self.one(q.mix(Mix::new("turn").frame(&frame).vec(o).vec(Vec3::Z).num(TAU).int(f)).done(), f, |cx| Occt.revolve(cx, &q.profile(frame), o, Vec3::Z, TAU))
    }

    /// Several tools at once. A case is one piece: what comes loose is left out, and said.
    fn mixed(&self, s: &Step, to: Made, with: &[Made], op: BoolOp) -> Do<Made> {
        if with.is_empty() { return Ok(to); }
        let f = self.eng.own(s.id, OUTER);
        let key = with.iter().fold(Mix::new(if op == BoolOp::Union { "join" } else { "cut" }).key(to.key), |m, t| m.key(t.key)).int(f).done();
        let mut out = self.op(key, f, |cx| Occt.boolean(cx, op, &[&to.body], &with.iter().map(|t| &t.body).collect::<Vec<_>>()))?;
        if out.len() > 1 {
            let mut v = out.into_iter().map(|m| Ok((m.body.mass()?.volume, m))).collect::<Do<Vec<_>>>()?;
            v.sort_by(|a, b| b.0.total_cmp(&a.0));
            self.remark(Fault::new(say!("A piece of the case would come loose. It is left out.")));
            out = v.into_iter().map(|m| m.1).collect();
        }
        out.into_iter().next().ok_or_else(|| Fault::new(say!("Nothing is left of the case")).into())
    }

    /// All edges at one height, cut or rounded.
    fn soften(&mut self, s: &Step, copy: u32, m: Made, z: f64, r: f64, bevel: bool) -> Do<Made> {
        if r < 0.1 { return Ok(m); }
        let f = self.eng.own(s.id, copy);
        let q = self.solid(Name { step: s.id, piece: 0 }, m.clone())?;
        let (mut hit, mut marks) = (vec![], vec![]);
        for (i, e) in q.body.edges()?.iter().enumerate() {
            if (e.mid.z - z).abs() > 1e-6 { continue; }
            let mut n = [&q.faces[e.faces[0]], &q.faces[e.faces[1]]];
            n.sort();
            marks.push((mark(&n), trace(&q.body, i)));
            hit.push(i);
        }
        self.know(f, Knows::Blend(marks));
        let key = hit.iter().fold(Mix::new(if bevel { "chamfer" } else { "radius" }).key(q.key).num(r).int(f), |m, e| m.int(number(*e))).done();
        self.one(key, f, |cx| if bevel { Occt.chamfer(cx, &m.body, &hit.iter().map(|e| (*e, Bevel { d1: r, d2: r, face: None })).collect::<Vec<_>>()) } else { Occt.fillet(cx, &m.body, &hit.iter().map(|e| (*e, r)).collect::<Vec<_>>()) })
    }
}
