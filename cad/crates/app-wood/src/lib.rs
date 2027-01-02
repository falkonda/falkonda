//! Panels of wood, the joints between them, and furniture that is made of both.
//!
//! Everything is in millimetres. A [`Board`] is a flat block; [`meets`] finds where the edge of one stands on the face of another; [`join`] says
//! what has to be cut and drilled there for it to hold. [`cabinet`] and [`chest`] lay out whole pieces out of a few numbers.
mod cabinet;
mod chest;
mod join;
pub use cabinet::{Ask, Doors, Rear, cabinet, hinges, hole_side, sag};
pub use chest::{Chest, Floor, Lid, chest};
pub use join::{Bind, How, join, usual};
use ecad_say::{Said, say};
use kern_math::{Frame, Vec2, Vec3};

/// What a board is cut out of, so that each gets the sheet it needs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Stuff { /** The sheet of the whole piece. */ #[default] Sheet, /** Backs and bottoms that lie in grooves. */ Thin, /** The sides of drawers. */ Box }

/// A flat block. `frame` stands in its corner: x goes along its length and its grain, y along its width, z through it. What one sees most lies at
/// the far side of z.
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub name: Said,
    /// What it is called where many cabinets or drawers share a line of the list: `Left side`, and not of which drawer.
    pub short: Said,
    pub stuff: Stuff,
    pub frame: Frame,
    pub l: f64,
    pub w: f64,
    pub t: f64,
    /// How thick the band on each edge is: at the beginning and the end of its length, then of its width.
    pub band: [f64; 4],
    /// The step and the piece it was made as, which its copies keep.
    pub of: (u32, u32),
    /// What its holes are for: where each begins, from the corner.
    pub marks: Vec<(Vec3, Use)>,
}
impl Board {
    /// The block between two corners, its grain along `grain`, its better side towards `face`. Both go along an axis.
    pub fn between(name: impl Into<Said>, stuff: Stuff, a: Vec3, b: Vec3, grain: Vec3, face: Vec3) -> Self {
        let f = Frame::new(Vec3::ZERO, face, grain).unwrap_or(Frame::WORLD);
        let (p, q) = (f.to_local(a), f.to_local(b));
        let (lo, hi) = (p.min(q), p.max(q));
        let s = hi - lo;
        let name = name.into();
        Self { short: name.clone(), name, stuff, frame: f.with_origin(f.to_world(lo)), l: s.x, w: s.y, t: s.z, band: [0.0; 4], of: (0, 0), marks: vec![] }
    }
    pub fn at(&self, x: f64, y: f64, z: f64) -> Vec3 { self.frame.to_world(Vec3::new(x, y, z)) }
    /// A band of that thickness on the edge that looks this way.
    #[must_use]
    pub fn banded(mut self, way: Vec3, t: f64) -> Self { if let Some(i) = self.edge(way) { self.band[i] = t; } self }
    /// The edge that looks this way.
    pub fn edge(&self, way: Vec3) -> Option<usize> {
        let d = self.frame.dir_to_local(way);
        if d.x < -0.9 { Some(0) } else if d.x > 0.9 { Some(1) } else if d.y < -0.9 { Some(2) } else if d.y > 0.9 { Some(3) } else { None }
    }
    /// The lowest and the highest place it reaches along a direction.
    pub fn span(&self, d: Vec3) -> (f64, f64) {
        let k = self.frame.dir_to_local(d);
        let o = self.frame.origin().dot(d);
        let (mut lo, mut hi) = (o, o);
        for v in [k.x * self.l, k.y * self.w, k.z * self.t] { if v < 0.0 { lo += v } else { hi += v } }
        (lo, hi)
    }
    /// Keeps what a hole in it is for.
    pub fn mark(&mut self, op: &Op) {
        if let Tool::Drill { at, what, .. } = &op.tool && *what != Use::Corner { self.marks.push((self.frame.to_local(*at), *what)); }
    }
    pub fn middle(&self) -> Vec3 { self.at(self.l / 2.0, self.w / 2.0, self.t / 2.0) }
}

/// What a hole is for. It says so on the plan for the drill.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Use { Dowel, /** A screw goes through here. */ Screw, /** It bites here. */ Pilot, Shelf, /** The cup of a hinge. */ Cup, /** The screws beside the cup. */ Hinge, /** Its plate on the side. */ Plate, Slide, Handle, /** Room for a square corner where the mill leaves a round one. */ Corner }
impl Use {
    pub fn say(self) -> Said {
        match self { Use::Dowel => say!("dowel"), Use::Screw => say!("screw goes through"), Use::Pilot => say!("screw bites"), Use::Shelf => say!("shelf pin"), Use::Cup => say!("hinge cup"), Use::Hinge => say!("screw of the hinge"), Use::Plate => say!("plate of the hinge"), Use::Slide => say!("drawer slide"), Use::Handle => say!("handle"), Use::Corner => say!("room for a corner") }
    }
}

/// Something to add to a board or to take from it.
#[derive(Clone, Debug, PartialEq)]
pub enum Tool {
    /// Corners in the plane of `frame`, pulled along its z by `h`.
    Prism { frame: Frame, at: Vec<Vec2>, h: f64 },
    /// A round hole with a flat end. `sink` is how wide a cone at its mouth is, with an angle of 90°.
    Drill { at: Vec3, dir: Vec3, d: f64, deep: f64, sink: Option<f64>, what: Use },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Op { pub board: usize, pub add: bool, pub tool: Tool }

/// How much wood stays between two holes. Each is where it begins, its way, how wide and how deep it is.
pub(crate) fn between(a: (Vec3, Vec3, f64, f64), b: (Vec3, Vec3, f64, f64)) -> f64 {
    let (r, off) = ((a.2 + b.2) / 2.0, b.0 - a.0);
    let k = a.1.dot(b.1);
    // from both sides in one line: what stays between their floors
    let aside = (off - a.1 * off.dot(a.1)).norm();
    if k < -0.999 && aside < r + 1.0 { return (off.dot(a.1) - a.3 - b.3).max(aside - r); }
    // the nearest places of two stretches
    let (u, v) = (a.1 * a.3, b.1 * b.3);
    let (uu, vv, uv) = (u.dot(u), v.dot(v), u.dot(v));
    let det = uu * vv - uv * uv;
    let s = if det > 1e-9 * uu * vv { ((off.dot(u) * vv - off.dot(v) * uv) / det).clamp(0.0, 1.0) } else { 0.0 };
    let on = |p: Vec3, o: Vec3, d: Vec3| ((p - o).dot(d) / d.dot(d)).clamp(0.0, 1.0);
    let mut best = f64::INFINITY;
    for s in [s, 0.0, 1.0, on(b.0, a.0, u), on(b.0 + v, a.0, u)] { let p = a.0 + u * s; let t = on(p, b.0, v); let q = b.0 + v * t; best = best.min(p.dist(q)).min((a.0 + u * on(q, a.0, u)).dist(q)); }
    best - r
}
/// Whether there is room for this hole beside those that are there.
pub(crate) fn free(ops: &[Op], board: usize, at: Vec3, dir: Vec3, d: f64, deep: f64) -> bool {
    ops.iter().all(|o| { let Tool::Drill { at: p, dir: k, d: e, deep: h, .. } = &o.tool else { return true }; o.board != board || (p.dist(at) < 1e-6 && k.dot(dir) > 0.999) || between((at, dir, d, deep), (*p, *k, *e, *h)) > 2.0 - 1e-9 })
}

/// What one buys for it, and how many.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit { pub name: Said, pub n: usize }

/// Where the edge of `a` stands on the face of `b`.
#[derive(Clone, Debug, PartialEq)]
pub struct Meet {
    pub a: usize,
    pub b: usize,
    /// The beginning of the line in which they touch, on the face of `b` and on the side of `a` where `w` begins.
    pub o: Vec3,
    /// Along that line, across the thickness of `a`, and from `a` into `b`.
    pub u: Vec3,
    pub w: Vec3,
    pub n: Vec3,
    pub len: f64,
    /// The thickness of both.
    pub ta: f64,
    pub tb: f64,
    /// `b` ends where `a` does: on the side where `w` begins, and on the other one.
    pub flush: [bool; 2],
    /// `b` ends where the line begins, and where it ends.
    pub open: [bool; 2],
}
impl Meet {
    /// A place: along, across, and into `b`.
    pub fn p(&self, u: f64, w: f64, n: f64) -> Vec3 { self.o + self.u * u + self.w * w + self.n * n }
    pub fn corner(&self) -> bool { self.flush[0] || self.flush[1] }
    /// Where a board on the other face of `b` crosses this line, from and to.
    fn crossed(&self, o: &Meet) -> Option<(f64, f64)> {
        if self.b != o.b || self.n.dot(o.n) > -0.9 || self.w.dot(o.w).abs() > 0.1 { return None; }
        let (a, b) = ((o.p(0.0, 0.0, 0.0) - self.o).dot(self.u), (o.p(0.0, o.ta, 0.0) - self.o).dot(self.u));
        let (c, d) = ((self.p(0.0, 0.0, 0.0) - o.o).dot(o.u), (self.p(0.0, self.ta, 0.0) - o.o).dot(o.u));
        (a.max(b) > 0.0 && a.min(b) < self.len && c.max(d) > 0.0 && c.min(d) < o.len).then(|| (a.min(b), a.max(b)))
    }
    /// Whether another one stands on the other face of `b` at the same place.
    fn behind(&self, o: &Meet) -> bool {
        if self.b != o.b || self.n.dot(o.n) > -0.9 { return false; }
        let mid = |m: &Meet| m.p(0.0, m.ta / 2.0, 0.0);
        let (a, b) = (mid(self), mid(o));
        if (a - b).dot(self.w).abs() > (self.ta + o.ta) / 2.0 || self.w.dot(o.w).abs() < 0.9 { return false; }
        let (s, e) = ((b - a).dot(self.u), (b + o.u * o.len - a).dot(self.u));
        s.min(e) < self.len && s.max(e) > 0.0
    }
}

/// What stands on the other side of the board that is stood on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Other {
    /// A board right behind, and whether this one gives way to it.
    pub twin: bool,
    pub second: bool,
    /// Where others cross: from, to, and whether this one gives way.
    pub cross: Vec<(f64, f64, bool)>,
}
impl Other {
    /// For one place among all of them.
    pub fn of(m: &Meet, all: &[Meet]) -> Self {
        let first = |o: &Meet| (o.a, o.b) < (m.a, m.b);
        Self { twin: all.iter().any(|o| m.behind(o)), second: all.iter().any(|o| first(o) && m.behind(o)), cross: all.iter().filter_map(|o| m.crossed(o).map(|c| (c.0, c.1, first(o)))).collect() }
    }
}

/// Nearer than this counts as touching.
pub const TOUCH: f64 = 0.02;

/// All places where the edge of a board stands on the face of another.
pub fn meets(all: &[Board]) -> Vec<Meet> {
    let mut out = vec![];
    for (a, p) in all.iter().enumerate() {
        let f = &p.frame;
        // each edge: the way it looks, the way it goes, and how long it is
        for (n, u, len) in [(-f.x(), f.y(), p.w), (f.x(), f.y(), p.w), (-f.y(), f.x(), p.l), (f.y(), f.x(), p.l)] {
            let on = p.span(n).1;
            for (b, q) in all.iter().enumerate() {
                if a == b || q.frame.z().dot(n).abs() < 1.0 - 1e-9 || (q.span(n).0 - on).abs() > TOUCH { continue; }
                let w = f.z();
                let ((u0, _), (w0, w1)) = (p.span(u), p.span(w));
                let ((qu0, qu1), (qw0, qw1)) = (q.span(u), q.span(w));
                if qw0 > w0 + TOUCH || qw1 < w1 - TOUCH { continue; }
                let (s, e) = (u0.max(qu0), (u0 + len).min(qu1));
                if e - s < 1.0 { continue; }
                out.push(Meet { a, b, o: u * s + w * w0 + n * on, u, w, n, len: e - s, ta: p.t, tb: q.t, flush: [qw0 > w0 - TOUCH, qw1 < w1 + TOUCH], open: [qu0 > s - TOUCH, qu1 < e + TOUCH] });
            }
        }
    }
    out
}

/// A whole piece: its boards, what is done to them, what is bought for it, and what whoever builds it should know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan { pub boards: Vec<Board>, pub ops: Vec<Op>, pub fits: Vec<Fit>, pub notes: Vec<Said> }
impl Plan {
    pub(crate) fn board(&mut self, b: Board) -> usize { self.boards.push(b); self.boards.len() - 1 }
    pub(crate) fn drill(&mut self, board: usize, at: Vec3, dir: Vec3, d: f64, deep: f64, what: Use) {
        // the same hole twice is one hole, as deep as the deeper of both
        for o in &mut self.ops {
            if let Tool::Drill { at: p, dir: k, d: e, deep: h, .. } = &mut o.tool && o.board == board && p.dist(at) < 1e-6 && k.dot(dir) > 0.999 && (*e - d).abs() < 1e-6 { *h = h.max(deep); return; }
        }
        self.ops.push(Op { board, add: false, tool: Tool::Drill { at, dir, d, deep, sink: None, what } });
    }
    pub(crate) fn fit(&mut self, name: impl Into<Said>, n: usize) {
        if n == 0 { return; }
        let name = name.into();
        match self.fits.iter_mut().find(|f| f.name == name) { Some(f) => f.n += n, None => self.fits.push(Fit { name, n }) }
    }
    pub(crate) fn note(&mut self, s: impl Into<Said>) { let s = s.into(); if !self.notes.contains(&s) { self.notes.push(s); } }
    /// Joins all boards from this one on, wherever they meet.
    pub(crate) fn hold(&mut self, which: &[usize], how: &How) {
        let some: Vec<Board> = which.iter().map(|i| self.boards[*i].clone()).collect();
        let all = meets(&some);
        let mut done: Vec<Op> = vec![];
        for m in &all {
            let p = join(m, how, &Other::of(m, &all), &done);
            done.extend(p.ops);
            for f in p.fits { self.fit(f.name, f.n); }
            for n in p.notes { self.note(n); }
        }
        self.ops.extend(done.into_iter().map(|mut o| { o.board = which[o.board]; o }));
    }
}
/// A number as it is written.
pub(crate) fn num(v: f64) -> String { let s = format!("{:.2}", v); let s = s.trim_end_matches('0').trim_end_matches('.'); if s == "-0" { "0".into() } else { s.into() } }
