//! What a flat cut through the part tells: the line around the material, how much of it there is, and where it is thinnest.
//! The triangles only show the way. Every place that is measured is put back on the exact surface of its face first.
use crate::work::Work;
use app_stage::{Cut, EdgeLine, Item, Mesh, Ray, Ring};
use kern_math::Vec3;
use kern_occt::show::{ShownFace, Sits};
use std::sync::Arc;

/// The view is cut open: which way the plane stands, where, and which side stays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cutting { pub open: bool, pub axis: usize, pub at: f64, pub flip: bool }

/// What was found where the plane goes through.
#[derive(Clone, Debug, Default)]
pub struct Sliced { pub area: f64, pub thin: Option<Wall>, sums: Sums }
/// The shortest way straight through the material, from one side to the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall { pub t: f64, pub a: Vec3, pub b: Vec3 }

/// Sums over the material in the plane, by the places of the part itself: the area, and the first and second powers of how far it is out.
#[derive(Clone, Copy, Debug, Default)]
struct Sums { a: f64, x: Vec3, xx: Vec3, /** y·z, z·x and x·y. */ xy: Vec3, lo: Option<Vec3>, hi: Vec3 }
/// How stiff a cut is against bending and twisting, as if a beam had it all along. By the two directions of the plane, `u` and `v`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stiff {
    /// Which axes the plane runs along: 0 to 2 for X to Z.
    pub u: usize, pub v: usize,
    pub center: Vec3,
    /// Around the axis `u` and around `v`, through the centre, mm⁴, and both together for a mixed bend.
    pub iu: f64, pub iv: f64, pub iuv: f64,
    /// The largest and the smallest around any axis, and how far the axis of the largest is turned from `u` to `v`, in degrees.
    pub most: f64, pub least: f64, pub turn: f64,
    /// The same divided by how far the material reaches: mm³. Bending moment divided by it is the stress at the border.
    pub wu: f64, pub wv: f64,
}
impl Stiff { /** Around the line that stands square on the cut. Only for round shapes this is what twisting asks for. */ pub fn polar(&self) -> f64 { self.iu + self.iv } }
impl Sums {
    /// Adds a stretch of the border from `a` to `b` that bends through `q`; `n` stands on the plane.
    fn piece(&mut self, a: Vec3, q: Vec3, b: Vec3, n: Vec3) {
        // four places are exact for the seventh power, which is what this comes to
        const AT: [(f64, f64); 4] = [(0.069_431_844_202_973_71, 0.173_927_422_568_726_93), (0.330_009_478_207_571_87, 0.326_072_577_431_273_07), (0.669_990_521_792_428_1, 0.326_072_577_431_273_07), (0.930_568_155_797_026_3, 0.173_927_422_568_726_93)];
        let c = q * 2.0 - (a + b) * 0.5;
        let (u, v) = plane(n);
        let up = [Vec3::X, Vec3::Y, Vec3::Z][u].cross([Vec3::X, Vec3::Y, Vec3::Z][v]).dot(n);
        let get = |p: Vec3, i: usize| [p.x, p.y, p.z][i];
        let (mut su, mut sv, mut uu, mut vv, mut uv) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (t, w) in AT {
            let p = a * ((1.0 - t) * (1.0 - t)) + c * (2.0 * t * (1.0 - t)) + b * (t * t);
            let d = (c - a) * (2.0 * (1.0 - t)) + (b - c) * (2.0 * t);
            let (x, y, dx, dy) = (get(p, u), get(p, v), get(d, u) * w * up, get(d, v) * w * up);
            self.a += 0.5 * (x * dy - y * dx);
            su += 0.5 * x * x * dy;
            sv -= 0.5 * y * y * dx;
            uu += x * x * x / 3.0 * dy;
            vv -= y * y * y / 3.0 * dx;
            uv += 0.5 * x * x * y * dy;
        }
        let both = |i: usize, x: f64, y: f64| if i == u { x } else if i == v { y } else { 0.0 };
        self.x += Vec3::new(both(0, su, sv), both(1, su, sv), both(2, su, sv));
        self.xx += Vec3::new(both(0, uu, vv), both(1, uu, vv), both(2, uu, vv));
        let w = 3 - u - v;
        self.xy += [Vec3::X, Vec3::Y, Vec3::Z][w] * uv;
        for p in [a, q, b] { (self.lo, self.hi) = match self.lo { Some(l) => (Some(l.min(p)), self.hi.max(p)), None => (Some(p), p) }; }
    }
    fn add(&mut self, o: &Sums) {
        self.a += o.a; self.x += o.x; self.xx += o.xx; self.xy += o.xy;
        if let Some(l) = o.lo { (self.lo, self.hi) = match self.lo { Some(k) => (Some(k.min(l)), self.hi.max(o.hi)), None => (Some(l), o.hi) }; }
    }
}
/// The two axes a plane runs along, if it stands square on the third.
fn plane(n: Vec3) -> (usize, usize) { if n.x.abs() > 0.9 { (1, 2) } else if n.y.abs() > 0.9 { (0, 2) } else { (0, 1) } }
impl Sliced {
    /// Adds what another body has in the same plane.
    fn add(&mut self, one: &Sliced) {
        self.area += one.area;
        self.sums.add(&one.sums);
        self.thin = self.thin.into_iter().chain(one.thin).min_by(|a, b| a.t.total_cmp(&b.t));
    }
    /// How stiff the cut is. Nothing in an assembly, where bodies are turned and do not hold together.
    pub fn stiff(&self, n: Vec3) -> Option<Stiff> {
        let s = &self.sums;
        let lo = s.lo.filter(|_| s.a > 1e-6)?;
        let (u, v) = plane(n);
        let get = |p: Vec3, i: usize| [p.x, p.y, p.z][i];
        let c = s.x / s.a;
        let (cu, cv) = (get(c, u), get(c, v));
        let (iv, iu) = (get(s.xx, u) - s.a * cu * cu, get(s.xx, v) - s.a * cv * cv);
        let iuv = get(s.xy, 3 - u - v) - s.a * cu * cv;
        let (mid, half) = ((iu + iv) / 2.0, ((iu - iv) / 2.0).hypot(iuv));
        let turn = if half < 1e-9 * mid { 0.0 } else { (-2.0 * iuv).atan2(iu - iv).to_degrees() / 2.0 };
        let far = |i: usize, c: f64| (get(s.hi, i) - c).max(c - get(lo, i)).max(1e-12);
        let mut center = lo;
        for i in [u, v] { match i { 0 => center.x = c.x, 1 => center.y = c.y, _ => center.z = c.z } }
        Some(Stiff { u, v, center, iu, iv, iuv, most: mid + half, least: mid - half, turn, wu: iu / far(v, cv), wv: iv / far(u, cu) })
    }
}

impl Cutting {
    pub fn dir(&self) -> Vec3 { [Vec3::X, Vec3::Y, Vec3::Z][self.axis] }
    /// What is taken away lies on this side. A trace more stays than is told: a face that lies exactly in the plane, like the
    /// floor of a bore, is then a floor that is seen, and not the cut and the floor in the same place.
    pub fn cut(&self) -> Cut { const TRACE: f64 = 2e-4; let a = self.dir(); if self.flip { Cut { n: a, d: self.at + TRACE } } else { Cut { n: -a, d: TRACE - self.at } } }
}

/// How far a place is from a surface, and the direction in which that grows.
fn off(s: &Sits, p: Vec3) -> Option<(f64, Vec3)> {
    let round = |o: Vec3, axis: Vec3| { let q = p - o; let h = q.dot(axis); let r = q - axis * h; let l = r.norm(); (l > 1e-12).then(|| (l, r / l, h)) };
    match *s {
        Sits::Plane { o, n } => Some(((p - o).dot(n), n)),
        Sits::Cylinder { o, axis, r } => { let (l, u, _) = round(o, axis)?; Some((l - r, u)) }
        Sits::Cone { tip, axis, half } => { let (l, u, h) = round(tip, axis)?; let (s, c) = half.sin_cos(); Some((l * c - h * s, u * c - axis * s)) }
        Sits::Sphere { o, r } => { let q = p - o; let l = q.norm(); (l > 1e-12).then(|| (l - r, q / l)) }
        Sits::Torus { o, axis, major, minor } => { let (l, u, h) = round(o, axis)?; let d = u * (l - major) + axis * h; let k = d.norm(); (k > 1e-12).then(|| (k - minor, d / k)) }
        Sits::Other => None,
    }
}

/// The plane of the cut with the faces of one body.
struct Plan<'a> { n: Vec3, mesh: &'a Mesh, faces: &'a [ShownFace] }

impl Plan<'_> {
    fn sits(&self, f: u32) -> &Sits { self.faces.get(f as usize).map_or(&Sits::Other, |f| &f.sits) }
    /// The same within the plane.
    fn flat(&self, f: u32, p: Vec3) -> Option<(f64, Vec3)> { let (d, g) = off(self.sits(f), p)?; let g = g - self.n * g.dot(self.n); (g.norm() > 1e-3).then_some((d, g)) }

    /// Moves a place in the plane by the least that puts it on both faces. It was near them already, so it never goes far.
    fn settle(&self, p: Vec3, f: u32, g: u32, far: f64) -> Vec3 {
        let mut q = p;
        for _ in 0..16 {
            let one = |(d, a): (f64, Vec3)| a * (-d / a.dot(a));
            let step = match (self.flat(f, q), (f != g).then(|| self.flat(g, q)).flatten()) {
                (Some(a), Some(b)) => {
                    let (aa, ab, bb) = (a.1.dot(a.1), a.1.dot(b.1), b.1.dot(b.1));
                    let det = aa * bb - ab * ab;
                    // where one face runs smoothly into the other, both lie the same way and one says enough
                    if det > 1e-6 * aa * bb { a.1 * ((ab * b.0 - bb * a.0) / det) + b.1 * ((ab * a.0 - aa * b.0) / det) } else { one(a) }
                }
                (Some(a), None) | (None, Some(a)) => one(a),
                _ => return p,
            };
            q += step;
            if step.norm() < 1e-12 { break; }
        }
        if q.is_finite() && q.dist(p) <= far { q } else { p }
    }

    /// Out of the material, within the plane.
    fn out(&self, f: u32, p: Vec3, way: Vec3) -> Vec3 {
        let right = way.cross(self.n);
        self.flat(f, p).and_then(|(_, g)| g.normalized()).map_or(right, |g| if g.dot(right) < 0.0 { -g } else { g })
    }

    /// Straight into the material from a place on one face to where it comes out through another, after about `l`.
    fn across(&self, f: u32, a: Vec3, way: Vec3, g: u32, l: f64) -> Option<Wall> {
        let d = -self.out(f, a, way);
        let mut t = l;
        for _ in 0..32 {
            let (e, n) = self.flat(g, a + d * t)?;
            let m = n.dot(d);
            if m.abs() < 1e-3 { return None; }
            t -= e / m;
            if (e / m).abs() < 1e-12 { break; }
        }
        (t.is_finite() && t > 0.0).then(|| Wall { t, a, b: a + d * t })
    }
}

/// Where `f` is lowest between two places. Halfway along nothing but one valley, it finds its bottom.
fn lowest(mut lo: f64, mut hi: f64, f: impl Fn(f64) -> f64) -> f64 {
    const G: f64 = 0.618_033_988_749_895;
    let (mut a, mut b) = (hi - G * (hi - lo), lo + G * (hi - lo));
    let (mut fa, mut fb) = (f(a), f(b));
    for _ in 0..44 {
        if fa <= fb { (hi, b, fb) = (b, a, fa); a = hi - G * (hi - lo); fa = f(a); } else { (lo, a, fa) = (a, b, fb); b = lo + G * (hi - lo); fb = f(b); }
    }
    if fa <= fb { a } else { b }
}

/// A place on a line of the cut from which the way through the material is tried.
struct Try { p: Vec3, way: Vec3, face: u32, /** How far its face goes on before and after it. */ room: (f64, f64), /** How far the next one is. */ step: f64 }

/// Measures the cut through one body.
pub fn measure(mesh: &Mesh, faces: &[ShownFace], cut: Cut, rings: &[Ring]) -> Sliced {
    let k = Plan { n: cut.n, mesh, faces };
    let size = mesh.bounds.size().norm().max(1e-9);
    let mut area = 0.0;
    let mut sums = Sums::default();
    let mut tries: Vec<Try> = vec![];
    for r in rings {
        let (n, pieces) = (r.pts.len(), r.pieces());
        let long = |i: usize| { let (a, b) = r.piece(i); a.dist(b) };
        // the corners where they really are
        let at: Vec<Vec3> = (0..n).map(|i| {
            let before = if i > 0 { Some(i - 1) } else if r.open { None } else { Some(n - 1) };
            let far = long(i.min(pieces - 1)).max(before.map_or(0.0, long));
            k.settle(r.pts[i], r.face[i], before.map_or(r.face[i], |b| r.face[b]), far)
        }).collect();
        let o = at[0];
        for i in 0..pieces {
            let (a, b) = (at[i], at[(i + 1) % n]);
            area += (a - o).cross(b - o).dot(k.n) / 2.0;
            // the piece bends by as much as its middle lies beside the straight way
            let m = (a + b) * 0.5;
            let q = k.settle(m, r.face[i], r.face[i], a.dist(b) * 0.5);
            area -= (b - a).cross(q - m).dot(k.n) * 2.0 / 3.0;
            sums.piece(a, q, b, k.n);
        }
        // stretches along one face, and how far each piece is from their ends
        let first = if r.open { 0 } else { (0..n).find(|i| r.face[*i] != r.face[(*i + n - 1) % n]).unwrap_or(0) };
        let whole = !r.open && (0..n).all(|i| r.face[i] == r.face[0]);
        let mut i = 0;
        while i < pieces {
            let f = r.face[(first + i) % n];
            let mut j = i;
            let mut sum = 0.0;
            while j < pieces && r.face[(first + j) % n] == f { sum += long((first + j) % n); j += 1; }
            let mut gone = 0.0;
            for q in i..j {
                let q = (first + q) % n;
                let (a, b) = r.piece(q);
                let l = a.dist(b);
                let Some(way) = (b - a).normalized() else { continue };
                // a long straight side is tried at many places, and close to both of its ends
                let many = (l / size * 40.0).ceil().clamp(1.0, 40.0) as usize;
                let ends = if l > size * 0.01 { &[0.002, 0.998][..] } else { &[] };
                for s in (0..many).map(|i| (i as f64 + 0.5) / many as f64).chain(ends.iter().copied()) {
                    let room = if whole { (f64::MAX, f64::MAX) } else { (gone + l * s, sum - gone - l * s) };
                    tries.push(Try { p: a.lerp(b, s), way, face: f, room, step: l / many as f64 });
                }
                gone += l;
            }
            i = j;
        }
    }
    // the few shortest ways are then measured exactly
    let mut best: Vec<(f64, usize, u32, Vec3)> = vec![];
    for (i, t) in tries.iter().enumerate() {
        let d = -k.out(t.face, t.p, t.way);
        let o = t.p + d * 2e-4;
        let Some(h) = mesh.ray(Ray { o, d }, None) else { continue };
        let over = (h.normal - k.n * h.normal.dot(k.n)).normalized();
        // the way out has to be a wall as well, not a side that leans far over
        if over.is_none_or(|o| o.dot(d) < 0.9) || h.t < 1e-3 { continue; }
        let w = (h.t + 2e-4, i, h.face, h.p);
        if best.len() < 12 || best.last().is_some_and(|b| w.0 < b.0) { let j = best.partition_point(|b| b.0 <= w.0); best.insert(j, w); best.truncate(12); }
    }
    let thin = best.iter().map(|(t, i, g, q)| exact(&k, &tries[*i], *g, *q).unwrap_or(Wall { t: *t, a: tries[*i].p, b: *q })).min_by(|a, b| a.t.total_cmp(&b.t));
    Sliced { area, thin, sums }
}

/// The shortest way straight across near one that was found over the triangles: the place moves along its face until none
/// beside it is closer to the far side.
fn exact(k: &Plan<'_>, t: &Try, g: u32, q: Vec3) -> Option<Wall> {
    let rough = t.p.dist(q);
    let from = k.settle(t.p, t.face, t.face, rough.max(0.1));
    let u = k.n.cross(k.flat(t.face, from)?.1.normalized()?);
    let u = if u.dot(t.way) < 0.0 { -u } else { u };
    let at = |s: f64| k.across(t.face, k.settle(from + u * s, t.face, t.face, f64::MAX), t.way, g, rough);
    let (mut best, mut mid) = (at(0.0)?, 0.0);
    for _ in 0..8 {
        let (lo, hi) = ((mid - t.step).max(-t.room.0), (mid + t.step).min(t.room.1));
        for s in [lo, lowest(lo, hi, |s| at(s).map_or(f64::MAX, |w| w.t)), hi] { if let Some(w) = at(s).filter(|w| w.t < best.t - 1e-10) { (best, mid) = (w, s); } }
        // still going down where the look ended: on from there, as long as the face goes on
        if mid - lo > 1e-9 && hi - mid > 1e-9 || mid < 1e-9 - t.room.0 || mid > t.room.1 - 1e-9 { break; }
    }
    let l = best.t;
    let d = (best.b - best.a) / l;
    // what was worked out has to be there: the way across meets the same face, after about as much
    let h = k.mesh.ray(Ray { o: best.a + d * (l * 0.25), d }, None)?;
    ((h.t - l * 0.75).abs() < 0.05 + l * 0.02 && h.face == g && l <= rough * 1.02 + 0.05).then_some(best)
}

impl Work {
    /// Opens the cut through the middle, and takes away the half that stands before the eye: the cut face is seen at once.
    pub fn lay_cut(&mut self, axis: usize) {
        let b = self.bounds();
        // everything may be hidden or undone while the cut stays open
        let c = if b.is_empty() { Vec3::ZERO } else { b.center() };
        let at = app_doc::sums::round4([c.x, c.y, c.z][axis]);
        let e = self.eye().at;
        self.cut = Cutting { open: true, axis, at, flip: [e.x, e.y, e.z][axis] > at };
    }
    /// Puts the cut where it is told, with the dark line around the material, and measures it.
    pub fn show_cut(&mut self) { self.cut_lines(); self.put_boards(); self.put_near(); }
    fn cut_lines(&mut self) {
        self.scene.cut = self.cut.open.then(|| self.cut.cut());
        self.clear_ones();
        self.scene.items.truncate(self.mounts().map_or(self.shown.len() + self.table.items.len() + self.coils.len(), |a| a.pieces.len()));
        self.near_gone();
        self.sliced = None;
        self.moved = true;
        if self.film.is_some() { return; }
        let Some(cut) = self.scene.cut else { return };
        let (mut all, mut lines, mut full) = (Sliced::default(), vec![], false);
        if let Some(a) = self.mounts() {
            for (p, i) in a.pieces.iter().zip(&self.scene.items) {
                if !i.visible || i.veil { continue; }
                // the cut as the body sees it, and what comes of it back in its place
                let near = i.place.inverse();
                let own = Cut { n: near.direction(cut.n), d: cut.d - cut.n.dot(i.place.point(Vec3::ZERO)) };
                let s = &p.is().shown;
                let rings = s.seen.mesh.slice(own);
                lines.extend(rings.iter().map(|r| EdgeLine { pts: r.around().into_iter().map(|q| i.place.point(q)).collect(), sharp: true, faces: [0, 0] }));
                // a surface has nothing inside
                if s.solid.body.sheet { continue; }
                full = true;
                let one = measure(&s.seen.mesh, &s.seen.faces, own, &rings);
                all.area += one.area;
                all.thin = all.thin.into_iter().chain(one.thin.map(|mut t| { (t.a, t.b) = (i.place.point(t.a), i.place.point(t.b)); t })).min_by(|a, b| a.t.total_cmp(&b.t));
            }
        }
        for (s, i) in self.shown.iter().zip(&self.scene.items) {
            if !i.visible || i.ghost || i.veil { continue; }
            let rings = s.seen.mesh.slice(cut);
            lines.extend(rings.iter().map(|r| EdgeLine { pts: r.around(), sharp: true, faces: [0, 0] }));
            if s.solid.body.sheet { continue; }
            full = true;
            let one = measure(&s.seen.mesh, &s.seen.faces, cut, &rings);
            all.add(&one);
        }
        // the other sizes beside it are cut at the same place
        for (i, by) in self.table.items.iter().zip(&self.scene.items[self.shown.len()..]).filter_map(|(k, i)| Some((i, self.table.beside.iter().find(|b| b.0 == *k)?.1))) {
            let rings = i.mesh.slice(Cut { n: cut.n, d: cut.d - cut.n.dot(by) });
            lines.extend(rings.iter().map(|r| EdgeLine { pts: r.around().into_iter().map(|p| p + by).collect(), sharp: true, faces: [0, 0] }));
        }
        if lines.is_empty() { return; }
        let mut wire = Item::new(Arc::new(Mesh::new(vec![], vec![], 0, lines)));
        (wire.ghost, wire.cut, wire.shadow) = (true, false, false);
        self.scene.items.push(wire);
        self.sliced = full.then_some(all);
    }

    /// The frame around the plane of the cut: its four corners, and where the arrow stands.
    pub fn cut_frame(&self) -> ([Vec3; 4], Vec3) {
        let b = self.bounds();
        let m = (b.size().norm() * 0.028).max(1.0);
        let (lo, hi) = (b.min - Vec3::new(m, m, m), b.max + Vec3::new(m, m, m));
        let at = self.cut.at;
        let c = b.center();
        match self.cut.axis {
            0 => ([Vec3::new(at, lo.y, lo.z), Vec3::new(at, hi.y, lo.z), Vec3::new(at, hi.y, hi.z), Vec3::new(at, lo.y, hi.z)], Vec3::new(at, lo.y, c.z)),
            1 => ([Vec3::new(lo.x, at, lo.z), Vec3::new(hi.x, at, lo.z), Vec3::new(hi.x, at, hi.z), Vec3::new(lo.x, at, hi.z)], Vec3::new(hi.x, at, c.z)),
            _ => ([Vec3::new(lo.x, lo.y, at), Vec3::new(hi.x, lo.y, at), Vec3::new(hi.x, hi.y, at), Vec3::new(lo.x, hi.y, at)], Vec3::new(hi.x, c.y, at)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_engine::Seen;
    use app_engine::shown::Fine;
    use kern_math::Frame;
    use kern_script::kernel::{BoolOp, Ctx, Kernel};

    fn cut(b: &kern_occt::Body, n: Vec3, d: f64) -> Sliced {
        let s = Seen::new(b, Fine { chord: 0.05, turn: 0.15, small: 0.0 }).unwrap();
        let c = Cut { n, d };
        measure(&s.mesh, &s.faces, c, &s.mesh.slice(c))
    }
    /// Against the formulas for a rectangle, a tube, an angle that is not even, and two of them that lie beside each other.
    #[test]
    fn a_cut_says_how_stiff_it_is() {
        let (k, cx) = (kern_occt::Occt, Ctx::new(1, Default::default()));
        let near = |a: f64, b: f64, e: f64| assert!((a / b - 1.0).abs() < e, "{a} instead of {b}");
        let bar = k.cuboid(&cx, &at(30.0, -7.0, 5.0), Vec3::new(60.0, 40.0, 12.0)).unwrap();
        let lo = Seen::new(&bar, Fine { chord: 0.05, turn: 0.15, small: 0.0 }).unwrap().mesh.bounds.min;
        for n in [Vec3::X, -Vec3::X] {
            let d = n.x * (lo.x + 21.0);
            let s = cut(&bar, n, d).stiff(n).unwrap();
            assert_eq!((s.u, s.v), (1, 2));
            near(s.iu, 40.0 * 12f64.powi(3) / 12.0, 1e-9);
            near(s.iv, 12.0 * 40f64.powi(3) / 12.0, 1e-9);
            near(s.wu, 40.0 * 144.0 / 6.0, 1e-6);
            near(s.wv, 12.0 * 1600.0 / 6.0, 1e-6);
            assert!(s.iuv.abs() < 1e-4 && (s.center - Vec3::new(s.center.x, lo.y + 20.0, lo.z + 6.0)).norm() < 1e-6 && (s.turn.abs() - 90.0).abs() < 1e-6, "{s:?}");
        }
        let tube = k.boolean(&cx, BoolOp::Difference, &[&k.cylinder(&cx, &at(100.0, 50.0, 0.0), 20.0, 30.0).unwrap()], &[&k.cylinder(&cx, &at(100.0, 50.0, -1.0), 16.0, 40.0).unwrap()]).unwrap().remove(0);
        let s = cut(&tube, Vec3::Z, 10.0).stiff(Vec3::Z).unwrap();
        let want = std::f64::consts::PI / 4.0 * (20f64.powi(4) - 16f64.powi(4));
        near(s.iu, want, 1e-6);
        near(s.polar(), 2.0 * want, 1e-6);
        near(s.wv, want / 20.0, 1e-4);
        // an angle of 80 x 50 x 10: worked out from its two legs
        let b = |x: f64, y: f64, w: f64, h: f64| k.cuboid(&cx, &at(x, y, 0.0), Vec3::new(w, h, 20.0)).unwrap();
        let l = k.boolean(&cx, BoolOp::Union, &[&b(0.0, 0.0, 80.0, 10.0)], &[&b(0.0, 10.0, 10.0, 40.0)]).unwrap().remove(0);
        let m = Seen::new(&l, Fine { chord: 0.05, turn: 0.15, small: 0.0 }).unwrap().mesh.bounds;
        let s = cut(&l, Vec3::Z, (m.min.z + m.max.z) / 2.0).stiff(Vec3::Z).unwrap();
        let legs = [(80.0, 10.0, 40.0, 5.0), (10.0, 40.0, 5.0, 30.0f64)];
        let a: f64 = legs.iter().map(|l| l.0 * l.1).sum();
        let (cx_, cy) = (legs.iter().map(|l| l.0 * l.1 * l.2).sum::<f64>() / a, legs.iter().map(|l| l.0 * l.1 * l.3).sum::<f64>() / a);
        let ix: f64 = legs.iter().map(|l: &(f64, f64, f64, f64)| l.0 * l.1.powi(3) / 12.0 + l.0 * l.1 * (l.3 - cy).powi(2)).sum();
        let iy: f64 = legs.iter().map(|l: &(f64, f64, f64, f64)| l.1 * l.0.powi(3) / 12.0 + l.0 * l.1 * (l.2 - cx_).powi(2)).sum();
        let ixy: f64 = legs.iter().map(|l| l.0 * l.1 * (l.2 - cx_) * (l.3 - cy)).sum();
        near(s.iu, ix, 1e-6);
        near(s.iv, iy, 1e-6);
        near(s.iuv, ixy, 1e-6);
        near(s.most + s.least, ix + iy, 1e-9);
        near(s.most * s.least, ix * iy - ixy * ixy, 1e-6);
        // around the axis that is turned by that angle it really is the largest
        let q = s.turn.to_radians();
        near(ix * q.cos().powi(2) + iy * q.sin().powi(2) - 2.0 * ixy * q.sin() * q.cos(), s.most, 1e-6);
    }
    fn at(x: f64, y: f64, z: f64) -> Frame { Frame::new(Vec3::new(x, y, z), Vec3::Z, Vec3::X).unwrap() }

    /// A plate with a hole near one side: rough triangles, exact answers.
    #[test]
    fn a_hole_near_a_side_is_measured_exactly() {
        let (k, cx) = (kern_occt::Occt, Ctx::new(1, Default::default()));
        let plate = k.cuboid(&cx, &at(0.0, 0.0, 0.0), Vec3::new(60.0, 40.0, 12.0)).unwrap();
        let lo = Seen::new(&plate, Fine { chord: 0.05, turn: 0.15, small: 0.0 }).unwrap().mesh.bounds.min;
        // its rim comes to 3.7 mm from the side in the front
        let bore = k.cylinder(&cx, &at(lo.x + 22.0, lo.y + 12.2, lo.z - 1.0), 8.5, 14.0).unwrap();
        let b = k.boolean(&cx, BoolOp::Difference, &[&plate], &[&bore]).unwrap().remove(0);
        let s = cut(&b, Vec3::Z, lo.z + 5.0);
        assert!((s.area - (2400.0 - std::f64::consts::PI * 8.5 * 8.5)).abs() < 1e-4, "{}", s.area);
        let w = s.thin.unwrap();
        assert!((w.t - 3.7).abs() < 1e-7, "{w:?}");
        assert!((w.a.x - lo.x - 22.0).abs() < 1e-4 && (w.b.x - lo.x - 22.0).abs() < 1e-4, "{w:?}");
        // across the hole it is 3.7 as well, but beside its middle it is more
        let s = cut(&b, Vec3::X, lo.x + 22.0);
        assert!((s.thin.unwrap().t - 3.7).abs() < 1e-7);
        assert!((s.area - (40.0 - 17.0) * 12.0).abs() < 1e-6, "{}", s.area);
        let s = cut(&b, Vec3::X, lo.x + 26.0);
        let want = 12.2 - (8.5f64 * 8.5 - 16.0).sqrt();
        assert!((s.thin.unwrap().t - want).abs() < 1e-7, "{:?} {want}", s.thin);
    }

    /// Ellipses, circles on balls and cones: the triangles are off by a hundredth, the answers are not.
    #[test]
    fn round_things_are_measured_exactly() {
        let (k, cx) = (kern_occt::Occt, Ctx::new(1, Default::default()));
        let pi = std::f64::consts::PI;
        let c = k.cylinder(&cx, &at(0.0, 0.0, 0.0), 10.0, 60.0).unwrap();
        let n = Vec3::new(1.0, 0.0, 1.0).normalized().unwrap();
        let s = cut(&c, n, 30.0 * n.z);
        assert!((s.area - pi * 100.0 * 2f64.sqrt()).abs() < 2e-3, "{}", s.area);
        assert!((s.thin.unwrap().t - 20.0).abs() < 1e-6, "{:?}", s.thin);
        // flatter still, the shortest way straight in does not go through the middle any more
        let n = Vec3::new(2.0, 0.0, 1.0).normalized().unwrap();
        let s = cut(&c, n, 30.0 * n.z);
        let (aa, bb) = (500.0f64, 100.0);
        assert!((s.area - pi * (aa * bb).sqrt()).abs() < 5e-3, "{}", s.area);
        assert!((s.thin.unwrap().t - 27f64.sqrt() * aa * bb / (aa + bb).powf(1.5)).abs() < 1e-6, "{:?}", s.thin);
        let b = k.sphere(&cx, &at(0.0, 0.0, 0.0), 10.0).unwrap();
        let s = cut(&b, Vec3::Z, 3.0);
        assert!((s.area - pi * 91.0).abs() < 2e-3, "{}", s.area);
        let t = k.torus(&cx, &at(0.0, 0.0, 0.0), 20.0, 4.0).unwrap();
        let s = cut(&t, Vec3::X, 0.0);
        assert!((s.area - 2.0 * pi * 16.0).abs() < 1e-3, "{}", s.area);
        assert!((s.thin.unwrap().t - 8.0).abs() < 1e-6, "{:?}", s.thin);
    }

    /// Two walls that lean towards each other are closest at an end, not in the middle.
    #[test]
    fn a_wedge_is_thinnest_at_its_end() {
        let (k, cx) = (kern_occt::Occt, Ctx::new(1, Default::default()));
        let c = k.cone(&cx, &at(0.0, 0.0, 0.0), 10.0, 8.0, 40.0).unwrap();
        let s = cut(&c, Vec3::Y, 0.0);
        assert!((s.area - 40.0 * 18.0).abs() < 1e-4, "{}", s.area);
        let t = s.thin.unwrap().t;
        assert!((15.9..16.2).contains(&t), "{t}");
    }
}
