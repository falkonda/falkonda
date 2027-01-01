//! Whether something can be moved straight away without going through something else, however small a thing is in the way.
//!
//! Both are looked at along the way they go: where a line meets material of the one and then of the other, they meet sooner or later, and
//! the lines tell when. There the true surfaces are asked ([`Skin::touch`]), because a shaft that slides through its hole meets the
//! corners of its triangles all along.
use app_stage::touch::{SLACK, Skin, Touch};
use kern_math::{Aabb3, Transform, Vec3};

/// A solid where it stands.
#[derive(Clone)]
pub struct Body { pub skin: Skin, pub place: Transform }
impl Body {
    pub fn bounds(&self) -> Aabb3 { let b = self.skin.mesh.bounds; if b.is_empty() { b } else { Aabb3::from_points(app_stage::corners(b).map(|p| self.place.point(p))) } }
    /// How deep the other one stands in it once this one has gone `by`, and where.
    pub fn depth(&self, o: &Self, by: Vec3, first: bool) -> Option<(f64, Vec3)> {
        let at = self.place.then(&Transform::translation(by));
        self.skin.touch(&o.skin, &o.place.then(&at.inverse()), first).map(|t| (t.depth, at.point(t.at)))
    }
}

/// What a screw may do that nothing else may: go along its own thread, with the flanks of it in the other part.
#[derive(Clone, Copy, Debug)]
pub struct Bite { pub o: Vec3, pub axis: Vec3, /** Radius of the thread. */ pub r: f64, /** How deep its flanks go into the other one. */ pub deep: f64 }

/// The frame of a way: two directions across and the way itself.
struct Across { u: Vec3, v: Vec3, d: Vec3 }
impl Across {
    fn new(d: Vec3) -> Self { let u = d.any_perp().unwrap_or(Vec3::X); Self { u, v: d.cross(u), d } }
    fn of(&self, p: Vec3) -> [f64; 3] { [p.dot(self.u), p.dot(self.v), p.dot(self.d)] }
    /// From where to where a body reaches in each of the three.
    fn reach(&self, b: &Body) -> [(f64, f64); 3] {
        let m = &b.skin.mesh;
        let mut r = [(f64::INFINITY, f64::NEG_INFINITY); 3];
        // the corners of the box are quick, those of the body are right
        let mut put = |p: Vec3| for (r, x) in r.iter_mut().zip(self.of(p)) { *r = (r.0.min(x), r.1.max(x)); };
        if m.v.len() > 4000 { for p in app_stage::corners(m.bounds) { put(b.place.point(p)); } } else { for i in 0..m.v.len() { put(b.place.point(m.at(i as u32))); } }
        r
    }
}

/// So many lines go through the longer side of what the two have in common.
const LINES: f64 = 150.0;
/// The lines: where the first one is, how far apart, how many each way.
struct Net { u: f64, v: f64, step: f64, n: usize, m: usize }

/// Where the lines go in and out of a body: line, how far along, and whether in.
fn hits(b: &Body, x: &Across, g: &Net) -> Vec<(u32, f32, bool)> {
    let m = &b.skin.mesh;
    let p: Vec<[f64; 3]> = (0..m.v.len()).map(|i| { let [u, v, w] = x.of(b.place.point(m.at(i as u32))); [(u - g.u) / g.step, (v - g.v) / g.step, w] }).collect();
    let mut out = vec![];
    for t in &m.tri {
        let [a, b, c] = t.map(|i| p[i as usize]);
        let (lo, hi) = (a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
        if hi < 0.0 || lo > g.m as f64 || a[0].max(b[0]).max(c[0]) < 0.0 || a[0].min(b[0]).min(c[0]) > g.n as f64 { continue; }
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-14 { continue; }
        let (gu, gv) = (((b[2] - a[2]) * (c[1] - a[1]) - (c[2] - a[2]) * (b[1] - a[1])) / area, ((c[2] - a[2]) * (b[0] - a[0]) - (b[2] - a[2]) * (c[0] - a[0])) / area);
        for j in lo.ceil().max(0.0) as usize..=(hi.floor().max(-1.0) as isize).min(g.m as isize - 1).max(-1) as usize {
            if j >= g.m { break; }
            let y = j as f64;
            let (mut l, mut r) = (f64::INFINITY, f64::NEG_INFINITY);
            for (p, q) in [(a, b), (b, c), (c, a)] { if (p[1] <= y) != (q[1] <= y) { let s = p[0] + (q[0] - p[0]) * ((y - p[1]) / (q[1] - p[1])); l = l.min(s); r = r.max(s); } }
            if l > r { continue; }
            let mut i = l.ceil().max(0.0) as usize;
            while i < g.n && (i as f64) < r { out.push(((j * g.n + i) as u32, (a[2] + gu * (i as f64 - a[0]) + gv * (y - a[1])) as f32, area < 0.0)); i += 1; }
        }
    }
    out.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    out
}
/// The stretches of material along each line.
fn spans(h: &[(u32, f32, bool)]) -> Vec<(u32, f32, f32)> {
    let (mut out, mut open, mut deep) = (vec![], (u32::MAX, 0.0), 0);
    for &(px, w, goes_in) in h {
        if px != open.0 { (open, deep) = ((px, w), 0); }
        if goes_in { if deep == 0 { open.1 = w; } deep += 1; } else if deep > 0 { deep -= 1; if deep == 0 && w > open.1 { out.push((px, open.1, w)); } }
    }
    out
}

/// How deep something may be in another on its way. Rubber that is squeezed and pins that are pressed in stand a little deeper then than at
/// their place.
fn allowed(was: f64) -> f64 { was + SLACK + if was > SLACK { was * 0.25 } else { 0.0 } }
/// Whether they go through each other so plainly that nobody has to look closely: a line and all of its neighbours are in the material of
/// both at once, further than `most`. Most of what is in the way is seen here, long before the true surfaces are asked.
fn plainly(h: &[(u32, f32, f32)], k: &[(u32, f32, f32)], g: &Net, upto: f64, most: f64) -> Option<f64> {
    if g.step <= most || g.n < 3 || g.m < 3 { return None; }
    let at = |l: &[(u32, f32, f32)], px: usize| { let px = px as u32; let i = l.partition_point(|s| s.0 < px); let n = l[i..].iter().take_while(|s| s.0 == px).count(); i..i + n };
    // how much both have in common there when one has gone so far
    let both = |px: usize, t: f64| h[at(h, px)].iter().any(|a| k[at(k, px)].iter().any(|b| (f64::from(a.2) + t).min(f64::from(b.2)) - (f64::from(a.1) + t).max(f64::from(b.1)) > 2.0 * most));
    let mut tries = 0;
    let (mut i, mut from) = (h.len() % 7, 0);
    while i < h.len() && tries < 400 {
        let (px, lo, hi) = h[i];
        i += 7;
        let (x, y) = (px as usize % g.n, px as usize / g.n);
        if x == 0 || y == 0 || x + 1 >= g.n || y + 1 >= g.m { continue; }
        from += k[from..].partition_point(|s| s.0 < px);
        for &(_, l, r) in k[from..].iter().take_while(|s| s.0 == px) {
            let (s, e) = (f64::from(l - hi).max(0.0), f64::from(r - lo).min(upto));
            if e - s <= 2.0 * most { continue; }
            tries += 1;
            let t = (s + e) / 2.0;
            if (y - 1..=y + 1).all(|y| (x - 1..=x + 1).all(|x| both(y * g.n + x, t))) { return Some(t); }
        }
    }
    None
}

/// How far `a` gets along `d` before it is deeper in `b` than it was where it stands: None if it never is within `upto`. `was` is how deep it
/// stands in it already, and `touch` that it lies on it. What comes back is a place where it is in the way, not always the first one.
pub fn clash(a: &Body, b: &Body, d: Vec3, upto: f64, was: f64, touch: bool, bite: Option<&Bite>) -> Option<f64> {
    let x = Across::new(d);
    let (p, q) = (x.reach(a), x.reach(b));
    // where both are, seen along the way. Less than a contact does not count
    let side = |k: usize| (p[k].0.max(q[k].0) + SLACK / 2.0, p[k].1.min(q[k].1) - SLACK / 2.0);
    let ((u0, u1), (v0, v1)) = (side(0), side(1));
    if u1 <= u0 || v1 <= v0 || q[2].1 - p[2].0 <= SLACK || q[2].0 - p[2].1 >= upto { return None; }
    let step = ((u1 - u0).max(v1 - v0) / LINES).min((u1 - u0).min(v1 - v0) / 12.0).max((u1 - u0).max(v1 - v0) / 1500.0);
    let g = Net { u: u0 + step * 0.4637, v: v0 + step * 0.4637, step, n: ((u1 - u0) / step).ceil() as usize, m: ((v1 - v0) / step).ceil() as usize };
    let (h, k) = (spans(&hits(a, &x, &g)), spans(&hits(b, &x, &g)));
    if bite.is_none_or(|b| b.axis.cross(d).norm() >= 1e-3) && let Some(t) = plainly(&h, &k, &g, upto, allowed(was) + 3.0 * (a.skin.chord + b.skin.chord)) { return Some(t); }
    // when each line meets, and for how long
    let mut when: Vec<(f64, f64)> = vec![];
    let mut from = 0;
    for &(px, lo, hi) in &h {
        while from < k.len() && k[from].0 < px { from += 1; }
        for &(_, l, r) in k[from..].iter().take_while(|s| s.0 == px) {
            let (s, e) = (f64::from(l - hi).max(0.0), f64::from(r - lo).min(upto));
            if e - s > SLACK { when.push((s, e)); }
        }
    }
    // where the two touch from the start it may get deeper right away, in a sliver that no line meets
    if touch { let end = (q[2].1 - p[2].0).min(upto); for t in [0.1, 0.7, 4.0] { if t < end && deeper(a, b, d * t, was, bite, d) { return Some(t); } } }
    // where most of them meet at once it is looked at closely
    for _ in 0..12 {
        if when.is_empty() { return None; }
        let mut ends: Vec<(f64, i32)> = when.iter().flat_map(|w| [(w.0, 1), (w.1, -1)]).collect();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let (mut n, mut best) = (0, (0, 0.0));
        for (i, e) in ends.iter().enumerate() { n += e.1; if n > best.0 { best = (n, (e.0 + ends.get(i + 1).map_or(e.0, |f| f.0)) / 2.0); } }
        let t = best.1;
        if deeper(a, b, d * t, was, bite, d) { return Some(t); }
        when.retain(|w| w.0 > t || w.1 < t);
    }
    None
}
/// Whether it is deeper in there than it may be.
pub fn deeper(a: &Body, b: &Body, by: Vec3, was: f64, bite: Option<&Bite>, d: Vec3) -> bool {
    let bite = bite.filter(|b| b.axis.cross(d).norm() < 1e-3);
    let most = allowed(was);
    let at = a.place.then(&Transform::translation(by));
    // in its thread a screw goes on, but only there
    let thread = |t: &Touch| bite.is_some_and(|b| { let v = at.point(t.at) - b.o; let r = (v - b.axis * v.dot(b.axis)).norm(); t.depth <= was.max(0.0) + b.deep + SLACK && (0.6 * b.r..1.15 * b.r).contains(&r) });
    let over = |t: &Touch| t.depth > most && !thread(t);
    a.skin.touch_until(&b.skin, &b.place.then(&at.inverse()), over).is_some_and(|t| over(&t))
}
