//! Where a place of the drawing stands in the window, and back. And the list of lines that is painted there.
use crate::theme::T;
use crate::work::Work;
use app_doc::app_sketch::{Axis, Entity, EntityId, Piece, Point2, Sketch};
use app_stage::Eye;
use app_ui::geom::{Color, Pt, Rect, pt};
use app_ui::scene::Brush;
use kern_math::{Frame, Vec2, Vec3};

/// The plane of the drawing as the window shows it right now.
#[derive(Clone)]
pub struct Flat {
    f: Frame, eye: Eye, pub room: Rect,
    /// Millimetres in one unit of the window.
    pub u: f64,
    /// Seen straight from the front, so that nothing is squeezed.
    pub straight: bool,
    /// Where the origin is and where one millimetre along each axis leads, when seen straight.
    o: [f64; 2], x: [f64; 2], y: [f64; 2],
}

/// Lines longer than any window are given only as far as they can be seen.
const LONG: f64 = 12_000.0;

impl Flat {
    pub fn new(w: &Work, f: Frame) -> Self {
        let eye = w.eye();
        let u = eye.pixel(f.origin()).abs().max(1e-12);
        let see = |x: f64, y: f64| { let (a, b, _) = eye.project(f.to_world(Vec3::new(x, y, 0.0))); [w.room.x as f64 + a, w.room.y as f64 + b] };
        let (o, k) = (see(0.0, 0.0), 400.0 * u);
        let (p, q) = (see(k, 0.0), see(0.0, k));
        Self { f, eye, room: w.room, u, straight: eye.z.dot(f.z()).abs() > 0.999_99, o, x: [(p[0] - o[0]) / k, (p[1] - o[1]) / k], y: [(q[0] - o[0]) / k, (q[1] - o[1]) / k] }
    }
    fn at(&self, p: Point2) -> [f64; 2] {
        if self.straight { return [self.o[0] + p.x * self.x[0] + p.y * self.y[0], self.o[1] + p.x * self.x[1] + p.y * self.y[1]]; }
        let (a, b, _) = self.eye.project(self.f.to_world(Vec3::new(p.x, p.y, 0.0)));
        [self.room.x as f64 + a, self.room.y as f64 + b]
    }
    /// The place in the window.
    pub fn px(&self, p: Point2) -> Pt { let [x, y] = self.at(p); pt(x.clamp(-1e6, 1e6) as f32, y.clamp(-1e6, 1e6) as f32) }
    /// The place in the drawing.
    pub fn mm(&self, p: Pt) -> Point2 {
        let (x, y) = (p.x as f64, p.y as f64);
        if self.straight {
            let k = self.x[0] * self.y[1] - self.x[1] * self.y[0];
            let (dx, dy) = (x - self.o[0], y - self.o[1]);
            return Point2::new((dx * self.y[1] - dy * self.y[0]) / k, (dy * self.x[0] - dx * self.x[1]) / k);
        }
        let r = self.eye.ray(x - self.room.x as f64, y - self.room.y as f64);
        let n = self.f.z();
        let k = r.d.dot(n);
        let t = if k.abs() < 1e-9 { 0.0 } else { (self.f.origin() - r.o).dot(n) / k };
        let q = self.f.to_local(r.o + r.d * t);
        Point2::new(q.x, q.y)
    }
    /// A direction of the drawing, one unit long in the window. y goes down there.
    pub fn way(&self, from: Point2, d: Vec2) -> Pt { let k = self.u * 40.0 / d.norm().max(1e-12); (self.px(from + d * k) - self.px(from)).unit() }
    pub fn to3(&self, p: Point2) -> Vec3 { self.f.to_world(Vec3::new(p.x, p.y, 0.0)) }

    /// The corners of what can be seen of the plane: left, bottom, right, top.
    pub fn seen(&self) -> [f64; 4] {
        let r = self.room;
        let c = [pt(r.x, r.y), pt(r.right(), r.y), pt(r.right(), r.bottom()), pt(r.x, r.bottom())].map(|p| self.mm(p));
        c.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)])
    }

    /// A piece as points in the window. An arc gets as many as it takes to look round at this size.
    pub fn run(&self, g: &Piece) -> Vec<Vec<Pt>> {
        let l: Vec<[f64; 2]> = match g {
            Piece::Line { a, b } => vec![self.at(*a), self.at(*b)],
            Piece::Arc { r, full, .. } => {
                let px = (r / self.u).max(1.0);
                let n = (g.sweep().abs() / (2.0 * (1.0 - (0.1 / px).min(0.5)).acos())).ceil().clamp(3.0, 2600.0) as usize;
                let mut l: Vec<[f64; 2]> = (0..=n).map(|i| self.at(g.at(i as f64 / n as f64).0)).collect();
                if *full { l[n] = l[0]; }
                l
            }
            Piece::Free(q) => self.bent(g, q.full),
        };
        self.cut(&l)
    }
    /// A free curve, with points as close as its bends ask for at this size.
    fn bent(&self, g: &Piece, full: bool) -> Vec<[f64; 2]> {
        let at = |t: f64| self.at(g.at(t).0);
        let r = self.room.grow(200.0);
        let seen = |a: [f64; 2], b: [f64; 2]| { let far = |i: usize, lo: f64, hi: f64| a[i].min(b[i]) > hi || a[i].max(b[i]) < lo; !(far(0, r.x as f64, r.right() as f64) || far(1, r.y as f64, r.bottom() as f64)) };
        let off = |a: [f64; 2], b: [f64; 2], p: [f64; 2]| { let (d, w) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]); let l = d[0].hypot(d[1]); if l < 1e-9 { w[0].hypot(w[1]) } else { (d[0] * w[1] - d[1] * w[0]).abs() / l } };
        // every stretch between two knots is looked at, so that no bend is missed
        let n = (g.trace(0.0, 1.0).len()).clamp(8, 400);
        let mut out = vec![at(0.0)];
        for i in 0..n {
            let (t0, t1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
            let mut todo = vec![(t0, t1, at(t1), 0)];
            while let Some((a, b, q, deep)) = todo.pop() {
                let p = out[out.len() - 1];
                let l = [0.3, 0.5, 0.7].map(|k| at(a + (b - a) * k));
                if deep < 9 && seen(p, q) && l.iter().any(|m| off(p, q, *m) > 0.12) { let m = (a + b) / 2.0; todo.push((m, b, q, deep + 1)); todo.push((a, m, l[1], deep + 1)); } else { out.push(q); }
            }
        }
        if full { let last = out.len() - 1; out[last] = out[0]; }
        out
    }
    /// Leaves out what lies far outside, since such places are too far away for the numbers of the graphics card.
    fn cut(&self, l: &[[f64; 2]]) -> Vec<Vec<Pt>> {
        let to = |p: [f64; 2]| pt(p[0] as f32, p[1] as f32);
        if l.iter().all(|p| p[0].abs() < LONG && p[1].abs() < LONG) { return vec![l.iter().map(|p| to(*p)).collect()]; }
        let r = self.room.grow(60.0);
        let (lo, hi) = ([r.x as f64, r.y as f64], [r.right() as f64, r.bottom() as f64]);
        let (mut out, mut cur): (Vec<Vec<Pt>>, Vec<Pt>) = (vec![], vec![]);
        for w in l.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (mut t0, mut t1) = (0.0f64, 1.0f64);
            for i in 0..2 {
                let d = b[i] - a[i];
                if d.abs() < 1e-12 { if a[i] < lo[i] || a[i] > hi[i] { t1 = -1.0; } continue; }
                let (s, e) = ((lo[i] - a[i]) / d, (hi[i] - a[i]) / d);
                t0 = t0.max(s.min(e));
                t1 = t1.min(s.max(e));
            }
            if !(t0 < t1) { if cur.len() > 1 { out.push(std::mem::take(&mut cur)); } cur.clear(); continue; }
            let m = |t: f64| to([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            if cur.is_empty() || t0 > 0.0 { if cur.len() > 1 { out.push(std::mem::take(&mut cur)); } cur = vec![m(t0)]; }
            cur.push(m(t1));
            if t1 < 1.0 { out.push(std::mem::take(&mut cur)); }
        }
        if cur.len() > 1 { out.push(cur); }
        out
    }
    /// One of the axes, across everything that can be seen.
    pub fn axis(&self, a: Axis) -> Vec<Vec<Pt>> {
        let s = self.seen();
        let g = if a == Axis::X { Piece::Line { a: Point2::new(s[0], 0.0), b: Point2::new(s[2], 0.0) } } else { Piece::Line { a: Point2::new(0.0, s[1]), b: Point2::new(0.0, s[3]) } };
        self.run(&g)
    }
    /// A drawn thing or an axis. Nothing for a single point.
    pub fn draw(&self, sk: &Sketch, id: EntityId) -> Vec<Vec<Pt>> { if let Some(a) = id.axis() { self.axis(a) } else { sk.piece(id).map(|g| self.run(&g)).unwrap_or_default() } }
}

/// A drawn thing as a piece. An axis is a very long line.
pub fn curve(sk: &Sketch, id: EntityId) -> Option<Piece> {
    const FAR: f64 = 1e4;
    match id.axis() {
        Some(Axis::X) => Some(Piece::Line { a: Point2::new(-FAR, 0.0), b: Point2::new(FAR, 0.0) }),
        Some(Axis::Y) => Some(Piece::Line { a: Point2::new(0.0, -FAR), b: Point2::new(0.0, FAR) }),
        None => sk.piece(id),
    }
}
pub fn mid(a: Point2, b: Point2) -> Point2 { (a + b) * 0.5 }
/// The direction from one place to another.
pub fn ahead(a: Point2, b: Point2) -> Vec2 { (b - a).normalized().unwrap_or(Vec2::ZERO) }
pub fn spin(d: Vec2, w: f64) -> Vec2 { let (s, c) = w.sin_cos(); Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c) }
pub fn polar(deg: f64) -> Vec2 { let w = deg.to_radians(); Vec2::new(w.cos(), w.sin()) }
/// The place on a piece, not beside its ends, that is nearest.
pub fn near_on(g: &Piece, p: Point2) -> Point2 { g.at(g.nearest(p)).0 }
pub fn is_line(sk: &Sketch, id: EntityId) -> bool { sk.entity(id).is_some_and(|e| e.is_line()) }
pub fn is_dot(sk: &Sketch, id: EntityId) -> bool { matches!(sk.entity(id), Some(Entity::Dot { .. })) }
/// Left, bottom, right and top of everything drawn, helper lines too.
pub fn bounds(sk: &Sketch) -> Option<[f64; 4]> {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut put = |x: f64, y: f64| b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    for e in sk.entities() {
        match sk.piece(e.id) {
            Some(Piece::Arc { c, r, full: true, .. }) => { put(c.x - r, c.y - r); put(c.x + r, c.y + r); }
            Some(g @ Piece::Arc { .. }) => for i in 0..=24 { let p = g.at(i as f64 / 24.0).0; put(p.x, p.y); },
            Some(Piece::Line { a, b }) => { put(a.x, a.y); put(b.x, b.y); }
            Some(g @ Piece::Free(_)) => { let (a, b) = g.bounds(); put(a.x, a.y); put(b.x, b.y); }
            None => {}
        }
    }
    (b[0] <= b[2]).then_some(b)
}

/// What is painted, one after the other.
pub enum Ink {
    Line(Vec<Pt>, f32, Color), Dash(Vec<Pt>, f32, [f32; 2], Color),
    /// Middle, radius, colour, and a rim inside of it.
    Disc(Pt, f32, Color, f32, Color), Tip([Pt; 3], Color), Box(Rect, Color),
}
#[derive(Default)]
pub struct Inks(pub Vec<Ink>);
impl Inks {
    pub fn line(&mut self, l: Vec<Vec<Pt>>, w: f32, c: Color) { self.0.extend(l.into_iter().map(|p| Ink::Line(p, w, c))); }
    pub fn dash(&mut self, l: Vec<Vec<Pt>>, w: f32, d: [f32; 2], c: Color) { self.0.extend(l.into_iter().map(|p| Ink::Dash(p, w, d, c))); }
    pub fn two(&mut self, a: Pt, b: Pt, w: f32, c: Color) { self.0.push(Ink::Line(vec![a, b], w, c)); }
    pub fn disc(&mut self, m: Pt, r: f32, c: Color) { self.0.push(Ink::Disc(m, r, c, 0.0, Color::NONE)); }
    /// A dot with a line around it, half of it outside as in the design.
    pub fn eye(&mut self, m: Pt, r: f32, c: Color, w: f32, rim: Color) { self.0.push(Ink::Disc(m, r + w / 2.0, c, w, rim)); }
    pub fn plus(&mut self, m: Pt, r: f32, w: f32, c: Color) { self.two(pt(m.x - r, m.y), pt(m.x + r, m.y), w, c); self.two(pt(m.x, m.y - r), pt(m.x, m.y + r), w, c); }
    /// The tip of an arrow at `p` that points along `d`.
    pub fn tip(&mut self, p: Pt, d: Pt, c: Color) { let (s, q) = (d.side() * 1.7, p - d * 9.0); self.0.push(Ink::Tip([p, q + s, q - s], c)); }
    pub fn draw(&self, b: &mut Brush<'_>) {
        for i in &self.0 {
            match i {
                Ink::Line(p, w, c) => b.lines(p, *w, *c), Ink::Dash(p, w, d, c) => b.dashes(p, *w, *d, *c), Ink::Disc(m, r, c, w, rim) => b.disc(*m, *r, *c, *w, *rim),
                Ink::Tip([p, q, s], c) => b.triangle(*p, *q, *s, *c), Ink::Box(r, c) => b.fill(*r, 0.0, *c),
            }
        }
    }
}

/// A quiet grid. Its lines come in one after the other while the view gets closer.
pub fn grid(f: &Flat, t: T, out: &mut Inks) {
    if !f.straight { return; }
    let (s, r, u) = (f.seen(), f.room, f.u);
    let step = 10f64.powf((7.0 * u).log10().ceil());
    let ink = if t.dark { 0.13 } else { 0.11 };
    // on whole pixels, so that a line is one pixel wide and not two pale ones
    let upright = |x: f64, c: Color| { let p = f.px(Point2::new(x, 0.0)).x.round(); Ink::Box(app_ui::geom::rect(p, r.y, 1.0, r.h), c) };
    let level = |y: f64, c: Color| { let p = f.px(Point2::new(0.0, y)).y.round(); Ink::Box(app_ui::geom::rect(r.x, p, r.w, 1.0), c) };
    for k in 0..3 {
        let d = step * 10f64.powi(k);
        let o = ((d / u - 7.0) / 60.0).clamp(0.0, 1.0) as f32 * if k == 0 { 0.9 } else { 1.0 };
        if o < 0.02 { continue; }
        let c = t.ink.fade(ink * o);
        // every tenth line belongs to the next, stronger grid
        let own = |i: i64| i != 0 && (i % 10 != 0 || k == 2);
        for i in ((s[0] / d).ceil() as i64..=(s[2] / d).floor() as i64).filter(|i| own(*i)) { out.0.push(upright(i as f64 * d, c)); }
        for i in ((s[1] / d).ceil() as i64..=(s[3] / d).floor() as i64).filter(|i| own(*i)) { out.0.push(level(i as f64 * d, c)); }
    }
    out.0.push(level(0.0, t.axis[0].fade(0.62)));
    out.0.push(upright(0.0, t.axis[1].fade(0.62)));
}
