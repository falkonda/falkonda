//! The strands as a shape for the 3D stage, layer by layer in the order they are laid, so that any part of the print is a few stretches of
//! one long list of triangles. The graphics card needs it only once.
use crate::fill::{P2, thin};
use crate::settings::Kind;
use crate::walls::Run;
use crate::work::{Layer, Print, Watch};
use rayon::prelude::*;
use std::ops::Range;

/// Place, the way the surface looks, and which kind of strand it is, as bits.
pub type Corner = [f32; 7];

/// Kinds in the picture: those of [`Kind`], and the whole first layer. The next filament begins again after them.
pub const FIRST: u32 = 8;
pub const LOOKS_EACH: u32 = FIRST + 1;

/// Some layers of a print, one above the other.
#[derive(Debug, Default)]
pub struct Braid {
    /// The number of its lowest layer.
    pub low: usize, pub v: Vec<Corner>, pub tri: Vec<[u32; 3]>,
    /// Where every layer begins in the list of triangles, and where the last one ends. The same for the list of only what is seen from outside.
    all: Vec<u32>, skin: Vec<u32>, /** Where the strands of every layer begin, and where the last one ends. */ runs: Vec<Vec<u32>>,
}

/// All of them.
#[derive(Debug, Default)]
pub struct Weave { pub braids: Vec<Braid>, pub lo: [f32; 3], pub hi: [f32; 3], open: Vec<bool>, /** Nothing was left out to save room. */ pub whole: bool }

// Across a strand: aside in widths, up in heights, and the way its side looks. What faces another strand is not made.
type Form = &'static [[f32; 4]];
const FULL: Form = &[[-0.5, 0.0, -1.0, 0.0], [-0.3, 0.44, -0.46, 0.89], [0.3, 0.44, 0.46, 0.89], [0.5, 0.0, 1.0, 0.0], [0.3, -0.44, 0.46, -0.89], [-0.3, -0.44, -0.46, -0.89]];
const HALF: Form = &[[-0.5, 0.0, -1.0, 0.0], [-0.3, 0.44, -0.46, 0.89], [0.3, 0.44, 0.46, 0.89], [0.5, 0.0, 1.0, 0.0]];
const ROOF: Form = &[[-0.5, 0.0, -1.0, 0.0], [0.0, 0.5, 0.0, 1.0], [0.5, 0.0, 1.0, 0.0]];

/// How finely it is made. The first one that fits the room there is.
#[derive(Clone, Copy)]
struct Looks { infill: Option<Form>, inner: Option<Form>, tol: f64 }
const LOOKS: [Looks; 5] = [Looks { infill: Some(HALF), inner: Some(ROOF), tol: 0.0 }, Looks { infill: Some(ROOF), inner: Some(ROOF), tol: 0.0 }, Looks { infill: Some(ROOF), inner: Some(ROOF), tol: 0.04 }, Looks { infill: Some(ROOF), inner: None, tol: 0.08 }, Looks { infill: None, inner: None, tol: 0.12 }];
impl Looks {
    fn form(&self, k: Kind) -> Option<Form> { match k { Kind::Outer => Some(FULL), Kind::Solid | Kind::Brim | Kind::Tower => Some(HALF), Kind::Iron => None, Kind::Support => Some(ROOF), Kind::Infill => self.infill, Kind::Inner => self.inner } }
}
fn seen(k: Kind) -> bool { !matches!(k, Kind::Inner | Kind::Infill) }

/// A cut across a strand: where, along which way, how wide, and how much of its width and height is there.
type Rib = [f32; 7];
fn ribs(r: &Run, tol: f64, out: &mut Vec<Rib>) {
    out.clear();
    let thinner: Vec<[f32; 2]>;
    let p: &[[f32; 2]] = if tol > 0.0 && r.ws.is_empty() { thinner = thin(&r.p.iter().map(|q| q.map(f64::from)).collect::<Vec<P2>>(), r.closed, tol).into_iter().map(|q| q.map(|v| v as f32)).collect(); &thinner } else { &r.p };
    let n = p.len();
    let width = |i: usize| r.ws.get(i).copied().unwrap_or(r.w as f32);
    let way = |i: usize| { let (a, b) = (p[i], p[(i + 1) % n]); let d = [b[0] - a[0], b[1] - a[1]]; let l = d[0].hypot(d[1]); (l > 1e-6).then(|| [d[0] / l, d[1] / l]) };
    let Some(mut u) = (if r.closed { way(n - 1) } else { None }).or_else(|| (0..n.saturating_sub(1)).find_map(way)) else { return };
    let end = |out: &mut Vec<Rib>, i: usize, u: [f32; 2], s: f32| { let w = width(i); let e = |f: f32, m: f32, h: f32| [p[i][0] + s * u[0] * w * f, p[i][1] + s * u[1] * w * f, u[0], u[1], w, m, h]; let q = [e(0.5, 0.2, 0.3), e(0.34, 0.72, 0.8)]; if s < 0.0 { out.extend(q); } else { out.extend([q[1], q[0]]); } };
    if !r.closed { end(out, 0, u, -1.0); }
    for i in 0..n {
        let (q, w) = (p[i], width(i));
        let d = if i + 1 < n || r.closed { way(i).unwrap_or(u) } else { u };
        let c = u[0] * d[0] + u[1] * d[1];
        if c > 0.72 {
            let (a, b) = (u[0] + d[0], u[1] + d[1]);
            let l = a.hypot(b);
            out.push([q[0], q[1], a / l, b / l, w, 1.0 / ((1.0 + c) / 2.0).sqrt(), 1.0]);
        } else {
            // a sharp corner is a fan
            let t = (u[0] * d[1] - u[1] * d[0]).atan2(c);
            let m = 1 + (t.abs() / 0.9).ceil() as usize;
            for j in 0..=m { let (s, c) = (t * j as f32 / m as f32).sin_cos(); out.push([q[0], q[1], u[0] * c - u[1] * s, u[0] * s + u[1] * c, w, 1.0, 1.0]); }
        }
        u = d;
    }
    if !r.closed { end(out, n - 1, u, 1.0); }
}
fn ropes(form: Form) -> usize { if form.len() == 6 { 6 } else { form.len() - 1 } }
/// Corners and triangles of a strand.
fn count(ribs: usize, closed: bool, form: Form) -> (usize, usize) { if ribs < 2 { (0, 0) } else { (ribs * form.len(), (ribs - usize::from(!closed)) * ropes(form) * 2) } }
fn lay(r: &[Rib], closed: bool, form: Form, z: f32, h: f32, id: u32, v: &mut Vec<Corner>, tri: &mut Vec<[u32; 3]>) {
    if r.len() < 2 { return; }
    let (at, m, n) = (v.len() as u32, form.len() as u32, r.len() as u32);
    let id = f32::from_bits(id);
    for q in r { let (w, up) = (q[4] * q[5], h * q[6]); v.extend(form.iter().map(|e| { let o = e[0] * w; [q[0] + q[3] * o, q[1] - q[2] * o, z + e[1] * up, q[3] * e[2], -q[2] * e[2], e[3], id] })); }
    for j in 0..if closed { n } else { n - 1 } {
        let (a, b) = (at + j * m, at + (j + 1) % n * m);
        for k in 0..ropes(form) as u32 { let l = (k + 1) % m; tri.extend([[a + k, a + l, b + l], [a + k, b + l, b + k]]); }
    }
}

/// So many triangles at most in one piece.
const PIECE: usize = 1 << 21;
/// Bytes on the graphics card.
const CORNER: usize = 20;

/// Makes the strands of a print, as finely as `room` bytes on the graphics card allow. None when it was stopped.
pub fn weave(p: &Print, room: usize, watch: &Watch) -> Option<Weave> {
    // how much every layer takes
    let mut last = vec![];
    let mut looks = LOOKS[0];
    for (i, l) in LOOKS.iter().enumerate() {
        looks = *l;
        last = p.layers.par_iter().map_init(Vec::new, |b, l| {
            if watch.stopped() { return (0, 0); }
            l.steps.iter().filter_map(|s| looks.form(s.run.kind).map(|f| (s, f))).fold((0, 0), |a, (s, f)| { ribs(&s.run, looks.tol, b); let (v, t) = count(b.len(), s.run.closed, f); (a.0 + v, a.1 + t * if seen(s.run.kind) { 2 } else { 1 }) })
        }).collect::<Vec<_>>();
        if watch.stopped() { return None; }
        watch.at(0.05 * (i + 1) as f64);
        if last.iter().map(|c| c.0 * CORNER + c.1 * 12).sum::<usize>() <= room { break; }
    }
    let mut cuts: Vec<(Range<usize>, usize, usize)> = vec![];
    for (i, c) in last.iter().enumerate() { match cuts.last_mut() { Some(q) if q.2 + c.1 <= PIECE => { q.0.end = i + 1; q.1 += c.0; q.2 += c.1; } _ => cuts.push((i..i + 1, c.0, c.1)) } }
    let all = p.layers.len().max(1) as f64;
    let done = std::sync::atomic::AtomicUsize::new(0);
    let braids = cuts.into_par_iter().map(|(of, v, t)| {
        let mut b = Braid { low: of.start, v: Vec::with_capacity(v), tri: Vec::with_capacity(t), ..Braid::default() };
        let (mut skin, mut buf) = (vec![], vec![]);
        for i in of {
            if watch.stopped() { return b; }
            let l = &p.layers[i];
            let z = (l.z - l.h / 2.0) as f32;
            b.all.push(b.tri.len() as u32);
            b.skin.push(skin.len() as u32);
            let mut at = Vec::with_capacity(l.steps.len() + 1);
            for s in &l.steps {
                let (r, from) = (&s.run, b.tri.len());
                at.push(from as u32);
                let Some(f) = looks.form(r.kind) else { continue };
                ribs(r, looks.tol, &mut buf);
                lay(&buf, r.closed, f, z, r.h as f32, u32::from(s.ink) * LOOKS_EACH + if i == 0 { FIRST } else { r.kind as u32 }, &mut b.v, &mut b.tri);
                if seen(r.kind) { skin.extend_from_slice(&b.tri[from..]); }
            }
            at.push(b.tri.len() as u32);
            b.runs.push(at);
            watch.at(0.25 + 0.75 * done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as f64 / all);
        }
        let n = b.tri.len() as u32;
        b.all.push(n);
        b.skin.push(skin.len() as u32);
        for s in &mut b.skin { *s += n; }
        b.tri.append(&mut skin);
        b
    }).collect::<Vec<_>>();
    if watch.stopped() { return None; }
    watch.at(1.0);
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for v in braids.iter().flat_map(|b| &b.v) { for k in 0..3 { lo[k] = lo[k].min(v[k]); hi[k] = hi[k].max(v[k]); } }
    if braids.iter().all(|b| b.v.is_empty()) { (lo, hi) = ([0.0; 3], [0.0; 3]); }
    Some(Weave { braids, lo, hi, open: p.layers.iter().map(|l| l.steps.iter().any(|s| matches!(s.run.kind, Kind::Infill | Kind::Support))).collect(), whole: looks.inner.is_some() })
}

impl Weave {
    pub fn bytes(&self) -> usize { self.braids.iter().map(|b| b.v.len() * CORNER + b.tri.len() * 12).sum() }
    pub fn triangles(&self) -> usize { self.braids.iter().map(|b| b.all.last().copied().unwrap_or(0) as usize).sum() }
    /// What is printed up to a part of one layer, for every braid: stretches of its corners' numbers, three to a triangle. Far below the open
    /// top only what is seen from outside is there.
    pub fn upto(&self, top: usize, tip: Option<&Tip>) -> Vec<Vec<Range<u32>>> {
        let open = |i: usize| self.open.get(i).copied().unwrap_or(false);
        let deep = top.saturating_sub(if open(top) || tip.is_some() && top > 0 && open(top - 1) { 26 } else { 4 });
        self.braids.iter().map(|b| {
            let n = b.runs.len();
            let mut out: Vec<Range<u32>> = vec![];
            if b.low > top { return out; }
            let (d, t) = (deep.clamp(b.low, b.low + n) - b.low, (top + 1 - b.low).min(n));
            if d > 0 { out.push(b.skin[0]..b.skin[d]); }
            let mut end = b.all[t];
            if let (Some(q), true) = (tip, top >= b.low && top < b.low + n) { let r = &b.runs[top - b.low]; end = match (r.get(q.run), r.get(q.run + 1)) { (Some(a), Some(z)) => a + ((z - a) as f64 * q.share) as u32, _ => end }; }
            if end > b.all[d] { out.push(b.all[d]..end); }
            out.into_iter().map(|r| r.start * 3..r.end * 3).collect()
        }).collect()
    }
}

/// Where the nozzle is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip { /** The number of the strand in its layer, and how much of it is laid. */ pub run: usize, pub share: f64, pub at: [f64; 2] }
impl Layer {
    /// After a part of the time its strands take.
    pub fn tip(&self, part: f64) -> Option<Tip> {
        let goal = self.steps.iter().map(|s| s.run.time).sum::<f64>() * part.clamp(0.0, 1.0);
        let (mut t, last) = (0.0, self.steps.len().checked_sub(1)?);
        for (i, s) in self.steps.iter().enumerate() {
            if t + s.run.time < goal && i < last { t += s.run.time; continue; }
            let share = if s.run.time > 0.0 { ((goal - t) / s.run.time).clamp(0.0, 1.0) } else { 1.0 };
            return Some(Tip { run: i, share, at: s.run.at(share) });
        }
        None
    }
    /// The part of the layer's time after which this strand begins.
    pub fn begins(&self, run: usize) -> f64 { let t = |n: usize| self.steps.iter().take(n).map(|s| s.run.time).sum::<f64>(); t(run) / t(self.steps.len()).max(1e-9) }
}
impl Run {
    /// The place after a part of its length.
    pub fn at(&self, share: f64) -> [f64; 2] {
        let mut d = self.len * share;
        let mut a = self.p[0].map(f64::from);
        for i in 1..self.p.len() + usize::from(self.closed) {
            let b = self.p[i % self.p.len()].map(f64::from);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l >= d && l > 0.0 { return [a[0] + (b[0] - a[0]) * d / l, a[1] + (b[1] - a[1]) * d / l]; }
            d -= l;
            a = b;
        }
        a
    }
}
