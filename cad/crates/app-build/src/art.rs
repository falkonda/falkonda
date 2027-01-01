//! Drawings as in the instructions of a furniture maker: light parts with dark outlines, and what is new in colour. Made without a graphics
//! card, so that they are the same everywhere, straight from the side, so that lengths can be compared.
use app_stage::Mesh;
use kern_math::{Aabb3, Transform, Vec3};
use rayon::prelude::*;

/// Where one looks from: to the right, up and towards the eye, what is in the middle, and how many mm a dot is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye { pub u: Vec3, pub v: Vec3, pub w: Vec3, pub mid: Vec3, pub mm: f64 }
impl Eye {
    /// Turned round the upright axis and lifted, in degrees. At 0 one looks from the front.
    pub fn from(yaw: f64, pitch: f64) -> Self {
        let ((sy, cy), (sp, cp)) = (yaw.to_radians().sin_cos(), pitch.to_radians().sin_cos());
        let w = Vec3::new(sy * cp, -cy * cp, sp);
        let u = Vec3::new(cy, sy, 0.0);
        Self { u, v: w.cross(u), w, mid: Vec3::ZERO, mm: 1.0 }
    }
    /// The same direction, so that all of the box can be seen in so many dots, with `air` around as a share of it.
    pub fn fit(self, b: &Aabb3, (w, h): (usize, usize), air: f64) -> Self { self.fit_all(&[*b], (w, h), air) }
    pub fn fit_all(mut self, l: &[Aabb3], (w, h): (usize, usize), air: f64) -> Self {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in l.iter().filter(|b| !b.is_empty()).flat_map(|b| app_stage::corners(*b)) { for (k, x) in [p.dot(self.u), p.dot(self.v)].into_iter().enumerate() { lo[k] = lo[k].min(x); hi[k] = hi[k].max(x); } }
        if lo[0] > hi[0] { return self; }
        self.mid = self.u * ((lo[0] + hi[0]) / 2.0) + self.v * ((lo[1] + hi[1]) / 2.0);
        self.mm = ((hi[0] - lo[0]) / (w as f64 * (1.0 - air))).max((hi[1] - lo[1]) / (h as f64 * (1.0 - air))).max(1e-6);
        self
    }
    /// Where a place is in a picture of so many dots.
    pub fn at(&self, p: Vec3, (w, h): (usize, usize)) -> [f64; 2] { let q = p - self.mid; [w as f64 / 2.0 + q.dot(self.u) / self.mm, h as f64 / 2.0 - q.dot(self.v) / self.mm] }
}

pub type Rgb = [u8; 3];
/// Something that is drawn, and in which colour.
#[derive(Clone, Copy)]
pub struct Thing<'a> { pub mesh: &'a Mesh, pub place: Transform, pub fill: Rgb, pub line: Rgb }
/// What lies on top of the drawing, in dots.
#[derive(Clone, Debug)]
pub enum Over { /** A closed outline that is filled, with a rim. */ Shape(Vec<[f64; 2]>, Rgb, Rgb), /** A thin line, broken if it says so. */ Line([f64; 2], [f64; 2], f64, Rgb, bool) }
#[derive(Clone, Debug, PartialEq)]
pub struct Picture { pub w: usize, pub h: usize, pub rgb: Vec<u8> }

/// So many dots in each direction become one.
pub const FINE: usize = 3;
/// Rows of the picture that are drawn at once.
const BAND: usize = 48;
const NONE: u32 = u32::MAX;

struct Tri { p: [[f32; 3]; 3], n: [[f32; 3]; 3], item: u32 }
struct Seg { a: [f32; 3], b: [f32; 3], item: u32 }

/// A stretch of rows with what is nearest in each dot.
struct Grid { w: usize, h: usize, y0: isize, z: Vec<f32>, item: Vec<u32>, n: Vec<[f32; 3]> }
impl Grid {
    fn new(w: usize, h: usize, y0: isize) -> Self { Self { w, h, y0, z: vec![f32::NEG_INFINITY; w * h], item: vec![NONE; w * h], n: vec![[0.0; 3]; w * h] } }
    fn tri(&mut self, t: &Tri) {
        let [a, b, c] = t.p.map(|p| [p[0], p[1] - self.y0 as f32, p[2]]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-9 { return; }
        let (lo, hi) = (a[1].min(b[1]).min(c[1]).ceil().max(0.0), a[1].max(b[1]).max(c[1]).floor().min(self.h as f32 - 1.0));
        if hi < lo { return; }
        for y in lo as usize..=hi as usize {
            let v = y as f32;
            let (mut l, mut r) = (f32::INFINITY, f32::NEG_INFINITY);
            for (p, q) in [(a, b), (b, c), (c, a)] { if (p[1] <= v) != (q[1] <= v) || p[1] == v || q[1] == v { if (p[1] - q[1]).abs() < 1e-12 { l = l.min(p[0].min(q[0])); r = r.max(p[0].max(q[0])); } else { let k = (v - p[1]) / (q[1] - p[1]); if (0.0..=1.0).contains(&k) { let s = p[0] + (q[0] - p[0]) * k; l = l.min(s); r = r.max(s); } } } }
            if l > r { continue; }
            let (from, to) = (l.ceil().max(0.0), r.floor().min(self.w as f32 - 1.0));
            if to < from { continue; }
            for x in from as usize..=to as usize {
                let u = x as f32;
                let k1 = ((u - a[0]) * (c[1] - a[1]) - (v - a[1]) * (c[0] - a[0])) / area;
                let k2 = ((b[0] - a[0]) * (v - a[1]) - (b[1] - a[1]) * (u - a[0])) / area;
                let k0 = 1.0 - k1 - k2;
                let z = a[2] * k0 + b[2] * k1 + c[2] * k2;
                let i = y * self.w + x;
                if z > self.z[i] { self.z[i] = z; self.item[i] = t.item; self.n[i] = std::array::from_fn(|k| t.n[0][k] * k0 + t.n[1][k] * k1 + t.n[2][k] * k2); }
            }
        }
    }
}
/// All triangles and lines, in dots of the picture and mm towards the eye.
fn turned(things: &[Thing<'_>], e: &Eye, (w, h): (usize, usize)) -> (Vec<Tri>, Vec<Seg>) {
    let l: Vec<(Vec<Tri>, Vec<Seg>)> = things.par_iter().enumerate().map(|(k, t)| {
        let at = |p: Vec3| { let q = t.place.point(p); let [x, y] = e.at(q, (w, h)); [x as f32, y as f32, (q - e.mid).dot(e.w) as f32] };
        let p: Vec<[f32; 3]> = (0..t.mesh.v.len()).map(|i| at(t.mesh.at(i as u32))).collect();
        let n: Vec<[f32; 3]> = t.mesh.v.iter().map(|c| { let d = t.place.direction(Vec3::new(f64::from(c[3]), f64::from(c[4]), f64::from(c[5]))); [d.dot(e.u) as f32, d.dot(e.v) as f32, d.dot(e.w) as f32] }).collect();
        let tri = t.mesh.tri.iter().map(|i| Tri { p: i.map(|i| p[i as usize]), n: i.map(|i| n[i as usize]), item: k as u32 }).collect();
        let seg = t.mesh.edges.iter().filter(|e| e.sharp).flat_map(|e| { let l: Vec<[f32; 3]> = e.pts.iter().map(|p| at(*p)).collect(); l.windows(2).map(|w| Seg { a: w[0], b: w[1], item: k as u32 }).collect::<Vec<_>>() }).collect();
        (tri, seg)
    }).collect();
    let (mut a, mut b) = (vec![], vec![]);
    for (x, y) in l { a.extend(x); b.extend(y); }
    (a, b)
}
fn bands<T>(l: &[T], n: usize, rows: f32, reach: impl Fn(&T) -> (f32, f32)) -> Vec<Vec<u32>> {
    let mut out = vec![vec![]; n];
    for (i, t) in l.iter().enumerate() { let (lo, hi) = reach(t); if !(lo.is_finite() && hi.is_finite()) { continue; } let (a, b) = (((lo - 4.0) / rows).floor().max(0.0), ((hi + 4.0) / rows).floor().min(n as f32 - 1.0)); if b < a { continue; } for q in &mut out[a as usize..=b as usize] { q.push(i as u32); } }
    out
}

/// Which thing is in front in each dot, for finding out how much one sees of what.
pub fn seen(things: &[Thing<'_>], e: &Eye, size: (usize, usize)) -> Vec<u32> {
    let (tri, _) = turned(things, e, size);
    let mut g = Grid::new(size.0, size.1, 0);
    for t in &tri { g.tri(t); }
    g.item
}

pub fn draw(things: &[Thing<'_>], e: &Eye, size: (usize, usize), over: &[Over], ground: Rgb) -> Picture { draw_in(things, e, size, over, ground, FINE) }
/// The same with so many dots in each direction for one. A film can do with fewer.
pub fn draw_in(things: &[Thing<'_>], e: &Eye, (w, h): (usize, usize), over: &[Over], ground: Rgb, per: usize) -> Picture {
    let (fw, fh) = (w * per, h * per);
    let fine = Eye { mm: e.mm / per as f64, ..*e };
    let (tri, seg) = turned(things, &fine, (fw, fh));
    let rows = BAND * per;
    let n = h.div_ceil(BAND);
    let of = bands(&tri, n, rows as f32, |t| (t.p[0][1].min(t.p[1][1]).min(t.p[2][1]), t.p[0][1].max(t.p[1][1]).max(t.p[2][1])));
    let lines = bands(&seg, n, rows as f32, |s| (s.a[1].min(s.b[1]), s.a[1].max(s.b[1])));
    let mm = fine.mm as f32;
    // so many fine dots a line is wide on each side of its middle: outlines are stronger than edges
    let part = per as f64 / 3.0;
    let (wide, thin) = ((w as f64 / 900.0).clamp(1.0, 2.6) * part, (w as f64 / 1500.0).clamp(0.5, 1.6) * part);
    const EDGE: usize = 6;
    let l = 0.577f32;
    let parts: Vec<Vec<u8>> = (0..n).into_par_iter().map(|b| {
        let y0 = (b * rows) as isize - EDGE as isize;
        let gh = rows + 2 * EDGE;
        let mut g = Grid::new(fw, gh, y0);
        for i in &of[b] { g.tri(&tri[*i as usize]); }
        // colours
        let mut px: Vec<[f32; 3]> = (0..fw * gh).map(|i| {
            if g.item[i] == NONE { return ground.map(f32::from); }
            let n = g.n[i];
            let long = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
            let s = if n[2] < 0.0 { -1.0 } else { 1.0 };
            // the light comes from above and from the left, over the shoulder
            let k = 0.80 + 0.22 * (s * (-0.55 * n[0] + 0.75 * n[1] + l * n[2]) / long).max(0.0);
            things[g.item[i] as usize].fill.map(|c| (f32::from(c) * k).min(255.0))
        }).collect();
        // lines: which colour, and how far from its middle a dot may be
        let mut ink: Vec<(f32, Rgb)> = vec![(0.0, [0; 3]); fw * gh];
        let mut put = |i: usize, k: f32, c: Rgb| if ink[i].0 < k { ink[i] = (k, c); };
        for y in 0..gh - 1 { for x in 0..fw - 1 {
            let i = y * fw + x;
            for j in [i + 1, i + fw] {
                if g.item[i] == NONE && g.item[j] == NONE { continue; }
                let near = if g.z[i] >= g.z[j] { i } else { j };
                let c = things[g.item[near] as usize].line;
                if g.item[i] != g.item[j] { put(near, if g.item[i] == NONE || g.item[j] == NONE { wide as f32 * 1.35 } else { wide as f32 }, c); continue; }
                // a round face that turns away from the eye ends where something further back begins
                let steep = |i: usize| { let n = g.n[i]; (n[0] * n[0] + n[1] * n[1]).sqrt() / n[2].abs().max(1e-3) };
                if (g.z[i] - g.z[j]).abs() > mm * (3.0 + 3.0 * steep(i).min(steep(j))) { put(near, wide as f32 * 0.8, c); }
            }
        } }
        for s in &lines[b] {
            let s = &seg[*s as usize];
            let (a, q) = ([s.a[0], s.a[1] - y0 as f32], [s.b[0], s.b[1] - y0 as f32]);
            let long = (q[0] - a[0]).hypot(q[1] - a[1]).max((q[1] - a[1]).abs()).ceil().clamp(1.0, 40_000.0);
            for k in 0..=long as usize {
                let k = k as f32 / long;
                let (x, y, z) = (a[0] + (q[0] - a[0]) * k, a[1] + (q[1] - a[1]) * k, s.a[2] + (s.b[2] - s.a[2]) * k);
                let (xi, yi) = (x.round() as isize, y.round() as isize);
                if xi < 1 || yi < 1 || xi >= fw as isize - 1 || yi >= gh as isize - 1 { continue; }
                let i = yi as usize * fw + xi as usize;
                // seen if nothing is before it in one of the dots around
                let free = [i, i - 1, i + 1, i - fw, i + fw].into_iter().any(|j| g.z[j] <= z + mm * 2.5 && (g.item[j] == s.item || g.item[j] == NONE)) ;
                if free { put(i, thin as f32, things[s.item as usize].line); }
            }
        }
        // every dot of a line covers those around it
        let mut cover: Vec<(f32, Rgb)> = vec![(0.0, [0; 3]); fw * gh];
        for (i, (k, c)) in ink.iter().enumerate().filter(|q| q.1.0 > 0.0) {
            let (x, y, r) = ((i % fw) as isize, (i / fw) as isize, (k + 0.5).ceil() as isize);
            for dy in -r..=r { for dx in -r..=r {
                let (qx, qy) = (x + dx, y + dy);
                if qx < 0 || qx >= fw as isize || qy < 0 || qy >= gh as isize { continue; }
                let left = k + 0.5 - ((dx * dx + dy * dy) as f32).sqrt();
                let q = &mut cover[qy as usize * fw + qx as usize];
                if left > q.0 { *q = (left, *c); }
            } }
        }
        for (p, (k, c)) in px.iter_mut().zip(&cover) { if *k > 0.0 { let k = k.min(1.0); *p = std::array::from_fn(|q| p[q] * (1.0 - k) + f32::from(c[q]) * k); } }
        for o in over { lay(&mut px, fw, gh, y0, o, per); }
        let own = BAND.min(h - b * BAND);
        let mut out = Vec::with_capacity(own * w * 3);
        for y in 0..own { for x in 0..w {
            let mut s = [0.0f32; 3];
            for j in 0..per { for i in 0..per { let c = px[(EDGE + y * per + j) * fw + x * per + i]; for k in 0..3 { s[k] += c[k]; } } }
            out.extend(s.map(|v| (v / (per * per) as f32).round().clamp(0.0, 255.0) as u8));
        } }
        out
    }).collect();
    Picture { w, h, rgb: parts.concat() }
}

/// Puts a shape or a line on top.
fn lay(px: &mut [[f32; 3]], w: usize, h: usize, y0: isize, o: &Over, fine: usize) {
    let k = fine as f64;
    let mut dot = |x: isize, y: isize, c: Rgb| if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h { px[y as usize * w + x as usize] = c.map(f32::from); };
    let mut thick = |a: [f64; 2], b: [f64; 2], r: f64, c: Rgb, dash: Option<f64>| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let long = d[0].hypot(d[1]);
        let (lo, hi) = ((a[1].min(b[1]) - r).floor() as isize, (a[1].max(b[1]) + r).ceil() as isize);
        for y in lo.max(0)..=hi.min(h as isize - 1) { for x in (a[0].min(b[0]) - r).floor() as isize..=(a[0].max(b[0]) + r).ceil() as isize {
            let p = [x as f64 - a[0], y as f64 - a[1]];
            let t = if long > 0.0 { ((p[0] * d[0] + p[1] * d[1]) / long).clamp(0.0, long) } else { 0.0 };
            if dash.is_some_and(|q| (t / q).rem_euclid(1.0) > 0.6) { continue; }
            let q = if long > 0.0 { [p[0] - d[0] * t / long, p[1] - d[1] * t / long] } else { p };
            if q[0].hypot(q[1]) <= r { dot(x, y, c); }
        } }
    };
    let to = |p: &[f64; 2]| [p[0] * k, p[1] * k - y0 as f64];
    match o {
        Over::Line(a, b, r, c, dash) => thick(to(a), to(b), r * k / 2.0, *c, dash.then_some(r * k * 5.0)),
        Over::Shape(l, fill, rim) => {
            let l: Vec<[f64; 2]> = l.iter().map(to).collect();
            let (lo, hi) = l.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |r, p| (r.0.min(p[1]), r.1.max(p[1])));
            for i in 0..l.len() { thick(l[i], l[(i + 1) % l.len()], 1.5 * k, *rim, None); }
            for y in (lo.ceil() as isize).max(0)..=(hi.floor() as isize).min(h as isize - 1) {
                let v = y as f64;
                let mut c: Vec<f64> = (0..l.len()).filter_map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); ((a[1] <= v) != (b[1] <= v)).then(|| a[0] + (b[0] - a[0]) * (v - a[1]) / (b[1] - a[1])) }).collect();
                c.sort_by(f64::total_cmp);
                for q in c.chunks_exact(2) { for x in q[0].ceil() as isize..=q[1].floor() as isize { if x >= 0 && (x as usize) < w { px[y as usize * w + x as usize] = fill.map(f32::from); } } }
            }
        }
    }
}
/// An arrow from one place to another, `r` wide in its shaft.
pub fn arrow(a: [f64; 2], b: [f64; 2], r: f64, fill: Rgb, rim: Rgb) -> Option<Over> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let long = d[0].hypot(d[1]);
    if long < 2.0 { return None; }
    let (d, n) = ([d[0] / long, d[1] / long], [-d[1] / long, d[0] / long]);
    let head = (2.4 * r).min(long * 0.62);
    let r = r.min(long * 0.4);
    let at = |x: f64, y: f64| [a[0] + d[0] * x + n[0] * y, a[1] + d[1] * x + n[1] * y];
    Some(Over::Shape(vec![at(0.0, -r / 2.0), at(long - head, -r / 2.0), at(long - head, -1.25 * r), at(long, 0.0), at(long - head, 1.25 * r), at(long - head, r / 2.0), at(0.0, r / 2.0)], fill, rim))
}
