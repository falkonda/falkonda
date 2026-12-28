//! How bodies bend under a load, and what stress is in them.
use crate::blocks::dot as product;
use crate::cells::{Cells, P, Skin, Spot, cross, dot, sub, unit};
use crate::heat;
use crate::shape::{self, CUT, Line};
use crate::system::{Bond, Grip, Law, System, rigid};
use rayon::prelude::*;

/// What a body is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuff {
    /// Stiffness, N/mm².
    pub e: f64,
    /// How much it gets thinner when it is pulled.
    pub nu: f64,
    /// g/cm³
    pub density: f64,
    /// How well it leads heat, W/(m K).
    pub leads: f64,
    /// How much it grows, millionths per K.
    pub grows: f64,
}
/// A body: its surface and what it is made of.
#[derive(Clone, Debug)]
pub struct Solid { pub skin: Skin, pub stuff: Stuff }

/// Faces of one body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Faces { pub body: usize, pub faces: Vec<u32> }

/// Something that pushes.
#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    /// A force in N, spread evenly over the faces.
    Push { on: Vec<Faces>, force: P },
    /// A force in N from a pin or a shaft: only the side it leans on gets it. It has to go across the bore, all around which there is material.
    Pin { on: Vec<Faces>, force: P },
    /// N/mm², straight into the surface.
    Pressure { on: Vec<Faces>, much: f64 },
    /// N mm around a line.
    Twist { on: Vec<Faces>, at: P, along: P, much: f64 },
    /// The own weight, or being sped up: m/s².
    Weight { pull: P },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hold { pub on: Vec<Faces>, pub grip: Grip }

/// Where two bodies touch, as places on the first one.
#[derive(Clone, Debug)]
pub struct Touch { pub a: usize, pub b: usize, pub faces: Vec<u32> }

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq)]
pub enum No {
    /// Nothing keeps the body from moving so: a direction, and a turn around it.
    Loose { body: usize, slides: P, turns: P },
    Stopped,
    /// The rounds did not get to the end.
    Unsure,
    Nothing,
}

/// The stress at a place: xx, yy, zz, xy, yz, xz, N/mm².
pub type Stress = [f64; 6];
/// One number for how hard a ductile material is worked (von Mises).
pub fn mises(s: &Stress) -> f64 { (0.5 * ((s[0] - s[1]).powi(2) + (s[1] - s[2]).powi(2) + (s[2] - s[0]).powi(2)) + 3.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5])).sqrt() }
/// The largest and the smallest pull in any direction.
pub fn main(s: &Stress) -> [f64; 3] {
    let m = (s[0] + s[1] + s[2]) / 3.0;
    let d = [s[0] - m, s[1] - m, s[2] - m];
    let p = ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2] + 2.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5])) / 6.0).sqrt();
    if p < 1e-300 { return [m; 3]; }
    let det = d[0] * (d[1] * d[2] - s[4] * s[4]) - s[3] * (s[3] * d[2] - s[4] * s[5]) + s[5] * (s[3] * s[4] - d[1] * s[5]);
    let f = (det / (2.0 * p * p * p)).clamp(-1.0, 1.0).acos() / 3.0;
    let at = |k: f64| m + 2.0 * p * (f + k * std::f64::consts::TAU / 3.0).cos();
    let (a, c) = (at(0.0), at(1.0));
    [a, 3.0 * m - a - c, c]
}

/// How a body stands under its load.
pub struct Answer<'a> {
    system: System<'a, 3>,
    x: Vec<[f64; 3]>,
    /// Stress at the corners of the cells, evened out between neighbours, for each node of each body.
    even: Vec<Stress>,
    warm: Option<Warm<'a>>,
    stuff: Vec<Stuff>,
    /// What each hold takes: force in N, and the turning force around the origin in N mm.
    pub taken: Vec<(P, P)>,
    pub rounds: usize,
    shares: Vec<f64>,
}
/// Temperatures above the one without stress.
pub struct Warm<'a> { pub field: Field<'a>, pub calm: f64 }
pub enum Field<'a> { Heat(&'a heat::Answer<'a>), /** °C at a place. */ Known(&'a (dyn Fn(usize, P) -> f64 + Sync)) }
impl Warm<'_> {
    /// How much warmer than calm it is at a place in an element.
    fn at(&self, body: usize, cells: &Cells, elem: u32, at: P) -> f64 {
        (match self.field { Field::Heat(h) => h.in_cell(body, elem, at), Field::Known(f) => { let c = cells.elems[elem as usize].cell; f(body, std::array::from_fn(|k| cells.from[k] + (c[k] as f64 + at[k]) * cells.h[k])) } }) - self.calm
    }
}

pub struct Task<'t, 'a> { pub solids: &'t [Solid], pub cells: &'a [Cells], pub holds: &'t [Hold], pub loads: &'t [Load], pub touches: &'t [Touch] }

pub(crate) fn spots(solids: &[Solid], cells: &[Cells], on: &[Faces]) -> Vec<(u32, Spot)> { on.iter().flat_map(|f| cells[f.body].spots(&solids[f.body].skin, &f.faces).into_iter().map(move |s| (f.body as u32, s))).collect() }
/// Bonds between bodies that touch. `gap` is how badly the joint lets heat through.
pub(crate) fn joints(solids: &[Solid], cells: &[Cells], touches: &[Touch], gap: f64) -> Vec<Bond> {
    touches.iter().flat_map(|t| {
        let near = Near::new(&solids[t.b].skin);
        cells[t.a].spots(&solids[t.a].skin, &t.faces).into_par_iter().filter_map(|s| {
            // only where the other body really is
            if cells[t.b].elems.is_empty() { return None; }
            let (p, n, far) = near.nearest(s.place, crate::NEAR)?;
            if far > crate::NEAR || dot(n, s.normal) > -0.7 { return None; }
            let (e, at) = cells[t.b].find(p, s.normal.map(|v| -v));
            Some(Bond { a: (t.a as u32, s), b: Some((t.b as u32, e, at)), grip: Grip::All, to: [0.0; 3], gap })
        }).collect::<Vec<_>>()
    }).collect()
}

/// Finds the nearest place on a surface.
pub struct Near<'a> { skin: &'a Skin, size: f64, from: P, boxes: std::collections::HashMap<[i32; 3], Vec<u32>> }
impl<'a> Near<'a> {
    pub fn new(skin: &'a Skin) -> Near<'a> {
        let (a, b) = skin.bounds();
        let size = (0..3).map(|c| b[c] - a[c]).fold(0.0, f64::max).max(1e-6) / 48.0;
        let mut boxes: std::collections::HashMap<[i32; 3], Vec<u32>> = Default::default();
        for t in 0..skin.tri.len() {
            let c = skin.corners(t);
            let lim = |k: usize| { let (l, h) = c.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p[k]), r.1.max(p[k]))); (((l - a[k]) / size).floor() as i32, ((h - a[k]) / size).floor() as i32) };
            let (x, y, z) = (lim(0), lim(1), lim(2));
            let n = unit(cross(sub(c[1], c[0]), sub(c[2], c[0])));
            for i in x.0..=x.1 { for j in y.0..=y.1 { for k in z.0..=z.1 {
                // large slanted triangles only go into the boxes that their plane goes through
                let m: P = [a[0] + (i as f64 + 0.5) * size, a[1] + (j as f64 + 0.5) * size, a[2] + (k as f64 + 0.5) * size];
                if dot(sub(m, c[0]), n).abs() > size * 0.88 { continue; }
                boxes.entry([i, j, k]).or_default().push(t as u32);
            } } }
        }
        Near { skin, size, from: a, boxes }
    }
    /// The nearest place no further away than `most`, the direction out of the surface there, and how far it is.
    pub fn nearest(&self, p: P, most: f64) -> Option<(P, P, f64)> {
        let lo: [i32; 3] = std::array::from_fn(|c| ((p[c] - most - self.from[c]) / self.size).floor() as i32);
        let hi: [i32; 3] = std::array::from_fn(|c| ((p[c] + most - self.from[c]) / self.size).floor() as i32);
        let mut best: Option<(P, P, f64)> = None;
        for i in lo[0]..=hi[0] { for j in lo[1]..=hi[1] { for k in lo[2]..=hi[2] { if let Some(l) = self.boxes.get(&[i, j, k]) { for t in l {
            let c = self.skin.corners(*t as usize);
            let q = on_triangle(p, c);
            let d = sub(p, q);
            let far = dot(d, d).sqrt();
            if best.is_none_or(|b| far < b.2) { best = Some((q, unit(cross(sub(c[1], c[0]), sub(c[2], c[0]))), far)); }
        } } } } }
        best
    }
}
/// The place of a triangle that is nearest to `p`.
fn on_triangle(p: P, [a, b, c]: [P; 3]) -> P {
    let go = |a: P, d: P, t: f64| -> P { std::array::from_fn(|k| a[k] + t * d[k]) };
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let n = cross(ab, ac);
    let nn = dot(n, n);
    if nn > 0.0 {
        let v = dot(cross(ap, ac), n) / nn;
        let w = dot(cross(ab, ap), n) / nn;
        if v >= 0.0 && w >= 0.0 && v + w <= 1.0 { return std::array::from_fn(|k| a[k] + v * ab[k] + w * ac[k]); }
    }
    [(a, b), (b, c), (c, a)].into_iter().map(|(a, b)| { let d = sub(b, a); go(a, d, (dot(sub(p, a), d) / dot(d, d).max(1e-300)).clamp(0.0, 1.0)) }).min_by(|x, y| { let l = |q: &P| { let d = sub(p, *q); dot(d, d) }; l(x).total_cmp(&l(y)) }).unwrap()
}

/// Eigenvalues and ways of a small symmetric matrix (Jacobi), the smallest first.
fn eigen(mut a: Vec<Vec<f64>>) -> Vec<(f64, Vec<f64>)> {
    let n = a.len();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect()).collect();
    for _ in 0..60 {
        let off: f64 = (0..n).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        let all: f64 = (0..n).map(|i| a[i][i] * a[i][i]).sum();
        if off <= 1e-30 * all { break; }
        for p in 0..n { for q in p + 1..n {
            if a[p][q] == 0.0 { continue; }
            let t = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = t.signum() / (t.abs() + (t * t + 1.0).sqrt());
            let t = if t == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in a.iter_mut() { let (x, y) = (row[p], row[q]); row[p] = c * x - s * y; row[q] = s * x + c * y; }
            for k in 0..n { let (x, y) = (a[p][k], a[q][k]); a[p][k] = c * x - s * y; a[q][k] = s * x + c * y; }
            for row in v.iter_mut() { let (x, y) = (row[p], row[q]); row[p] = c * x - s * y; row[q] = s * x + c * y; }
        } }
    }
    let mut o: Vec<(f64, Vec<f64>)> = (0..n).map(|i| (a[i][i], (0..n).map(|k| v[k][i]).collect())).collect();
    o.sort_by(|a, b| a.0.total_cmp(&b.0));
    o
}

/// Whether some body can move without anything stopping it.
fn loose(cells: &[Cells], bonds: &[Bond]) -> Option<No> {
    let n = cells.len();
    let mut m = vec![vec![0.0; 6 * n]; 6 * n];
    let mut area = vec![0.0; n];
    // around the middle of each body, turns counted at a place as far out as the body is large
    let mid: Vec<(P, f64)> = cells.iter().map(|c| { let l: P = std::array::from_fn(|k| c.h[k] * c.n[k] as f64); (std::array::from_fn(|k| c.from[k] + l[k] / 2.0), dot(l, l).sqrt() / 2.0) }).collect();
    for b in bonds {
        let s = &b.a.1;
        let row = |body: usize| -> Vec<P> { let (c, l) = mid[body]; let p: P = sub(s.place, c).map(|v| v / l); let r = rigid(p); (0..6).map(|k| { let v = [r[0][k], r[1][k], r[2][k]]; match b.grip { Grip::All => v, Grip::Slides => { let d = dot(v, s.normal); s.normal.map(|n| n * d) } Grip::Along(a) => { let d = dot(v, a); std::array::from_fn(|c| v[c] - d * a[c]) } } }).collect() };
        let mut list: Vec<(usize, P)> = row(b.a.0 as usize).into_iter().enumerate().map(|(k, v)| (b.a.0 as usize * 6 + k, v)).collect();
        area[b.a.0 as usize] += s.area;
        if let Some((o, _, _)) = &b.b { list.extend(row(*o as usize).into_iter().enumerate().map(|(k, v)| (*o as usize * 6 + k, v.map(|x| -x)))); area[*o as usize] += s.area; }
        for (i, a) in &list { for (j, c) in &list { m[*i][*j] += s.area * dot(*a, *c); } }
    }
    for i in 0..n { if area[i] == 0.0 { return Some(No::Loose { body: i, slides: [0.0; 3], turns: [0.0; 3] }); } }
    let e = eigen(m);
    let most = area.iter().fold(0.0, |a: f64, b| a.max(*b));
    let (v, way) = &e[0];
    if *v > 1e-7 * most { return None; }
    let body = (0..n).max_by(|a, b| { let s = |i: usize| way[i * 6..i * 6 + 6].iter().map(|v| v * v).sum::<f64>(); s(*a).total_cmp(&s(*b)) })?;
    let w = &way[body * 6..body * 6 + 6];
    Some(No::Loose { body, slides: [w[0], w[1], w[2]], turns: [w[3], w[4], w[5]] })
}

impl Load {
    fn on(&self) -> &[Faces] { match self { Load::Push { on, .. } | Load::Pin { on, .. } | Load::Pressure { on, .. } | Load::Twist { on, .. } => on, Load::Weight { .. } => &[] } }
    /// How much of a place counts when the load is spread out, before it is known how much there is in all.
    fn share(&self, s: &Spot) -> f64 {
        match self {
            Load::Push { .. } => 1.0,
            // the pressures of both halves cancel across, so only what goes along counts
            Load::Pin { force, .. } => (-dot(s.normal, unit(*force))).max(0.0).powi(2),
            Load::Twist { at, along, .. } => { let w = cross(unit(*along), sub(s.place, *at)); dot(w, w) }
            Load::Pressure { .. } | Load::Weight { .. } => 0.0,
        }
    }
    /// N/mm² at a place, if all shares together are `all`.
    fn there(&self, s: &Spot, all: f64) -> P {
        match self {
            Load::Push { force, .. } => force.map(|f| f / all),
            Load::Pin { force, .. } => { let way = unit(*force); let p = (-dot(s.normal, way)).max(0.0) * dot(*force, way) / all; s.normal.map(|n| -n * p) }
            Load::Pressure { much, .. } => s.normal.map(|n| -n * much),
            Load::Twist { at, along, much, .. } => cross(unit(*along), sub(s.place, *at)).map(|v| v * much / all),
            Load::Weight { .. } => [0.0; 3],
        }
    }
}
/// All shares of each load together.
fn shares(task: &Task) -> Vec<f64> { task.loads.iter().map(|l| spots(task.solids, task.cells, l.on()).iter().map(|s| s.1.area * l.share(&s.1)).sum()).collect() }
/// The forces of a load, summed over places of the surface and the inside.
fn push(task: &Task, load: &Load, all: f64, s: &System<3>, out: &mut [[f64; 3]]) {
    if let Load::Weight { pull } = load { for (i, b) in s.bodies.iter().enumerate() {
        // t/mm³ times mm/s² gives N/mm³
        let f = pull.map(|v| v * 1000.0 * task.solids[i].stuff.density * 1e-9);
        inside(b.cells, |_, _, e, w, v, _| for k in 0..27 { let o = &mut out[b.start + e.node[k] as usize]; for c in 0..3 { o[c] += w * v[k] * f[c]; } });
    } }
    if all <= 0.0 && !matches!(load, Load::Pressure { .. }) { return; }
    for (body, spot) in &spots(task.solids, task.cells, load.on()) {
        let (b, t) = (&s.bodies[*body as usize], load.there(spot, all));
        let (f, e) = (shape::all(spot.at).0, &b.cells.elems[spot.elem as usize]);
        for i in 0..27 { let o = &mut out[b.start + e.node[i] as usize]; for c in 0..3 { o[c] += f[i] * spot.area * t[c]; } }
    }
}
/// Goes through all points inside a body: number of the element, place in it, the element, weight in mm³, functions and slopes per mm.
pub(crate) fn inside(cells: &Cells, mut f: impl FnMut(usize, P, &crate::cells::Elem, f64, &[f64; 27], &[P; 27])) {
    let l = Line::<CUT>::new();
    let table: Vec<(P, f64, [f64; 27], [P; 27])> = (0..125).map(|q| { let i = [q % 5, q / 5 % 5, q / 25]; let at = i.map(|i| l.at[i]); let (v, d) = shape::all(at); (at, i.map(|i| l.weight[i]).iter().product(), v, d.map(|d| std::array::from_fn(|c| d[c] / cells.h[c]))) }).collect();
    for (n, e) in cells.elems.iter().enumerate() { for (q, (at, w, v, d)) in table.iter().enumerate() { f(n, *at, e, e.cut.map_or(*w, |c| cells.weights[c as usize][q]) * cells.cell_volume(), v, d); } }
}

pub fn solve<'a>(task: &Task<'_, 'a>, warm: Option<Warm<'a>>, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer<'a>, No> {
    if task.solids.is_empty() || task.cells.iter().any(|c| c.elems.is_empty()) { return Err(No::Nothing); }
    work(task, warm, &shares(task), None, hear)
}
/// `edge` gives the movement of all nodes on the sides of the grid: then this is a piece of something larger.
fn work<'a>(task: &Task<'_, 'a>, warm: Option<Warm<'a>>, shares: &[f64], edge: Option<&dyn Fn(usize, P) -> P>, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer<'a>, No> {
    let mut bonds: Vec<Bond> = vec![];
    let mut of = vec![];
    for (i, h) in task.holds.iter().enumerate() { for s in spots(task.solids, task.cells, &h.on) { bonds.push(Bond { a: s, b: None, grip: h.grip, to: [0.0; 3], gap: 0.0 }); of.push(i); } }
    bonds.extend(joints(task.solids, task.cells, task.touches, 0.0));
    if edge.is_none() && let Some(no) = loose(task.cells, &bonds) { return Err(no); }
    let stuff: Vec<Stuff> = task.solids.iter().map(|s| s.stuff).collect();
    let mut system = System::<3>::new(task.cells.iter().zip(&stuff).map(|(c, s)| (c, Law::elastic(s.e, s.nu))).collect(), bonds, vec![]);
    let mut b = vec![[0.0; 3]; system.nodes];
    for (l, all) in task.loads.iter().zip(shares) { push(task, l, *all, &system, &mut b); }
    // the stress that warmth would make if the body could not grow
    let press = |i: usize, cells: &Cells, e: u32, at: P| warm.as_ref().map_or(0.0, |w| { let s = stuff[i]; w.at(i, cells, e, at) * s.e / (1.0 - 2.0 * s.nu) * s.grows * 1e-6 });
    if warm.is_some() {
        for (i, body) in system.bodies.iter().enumerate() { inside(body.cells, |n, at, e, q, _, d| { let t = press(i, body.cells, n as u32, at) * q; for k in 0..27 { let o = &mut b[body.start + e.node[k] as usize]; for c in 0..3 { o[c] += t * d[k][c]; } } }); }
        system.warmed(&|i, e, at| press(i, &task.cells[i], e, at), &mut b);
    }
    let mut x = vec![[0.0; 3]; system.nodes];
    if let Some(edge) = edge {
        let mut pinned = vec![false; system.nodes];
        for (i, body) in system.bodies.iter().enumerate() {
            let c = body.cells;
            let end: P = std::array::from_fn(|k| c.from[k] + c.n[k] as f64 * c.h[k]);
            for (n, p) in c.places.iter().enumerate() { if (0..3).any(|k| p[k] - c.from[k] < 0.1 * c.h[k] || end[k] - p[k] < 0.1 * c.h[k]) { pinned[body.start + n] = true; x[body.start + n] = edge(i, *p); } }
        }
        let mut f = vec![[0.0; 3]; system.nodes];
        system.whole(&x, &mut f);
        for (n, p) in pinned.iter().enumerate() { b[n] = if *p { x[n] } else { std::array::from_fn(|c| b[n][c] - f[n][c]) }; }
        // the rest is what the edges do not explain: solved for a body that is pinned to zero there
        for (n, p) in pinned.iter().enumerate() { if *p { b[n] = [0.0; 3]; } }
        system.pinned = pinned;
    }
    let given = x.clone();
    let mut rounds = 0;
    x.fill([0.0; 3]);
    if product(&b, &b) > 0.0 {
        let ready = system.ready(rigid);
        rounds = ready.solve(&system, &b, &mut x, hear).ok_or(No::Stopped)?;
        if rounds >= 400 { return Err(No::Unsure); }
    }
    for (x, g) in x.iter_mut().zip(&given) { for c in 0..3 { x[c] += g[c]; } }
    let mut taken = vec![([0.0; 3], [0.0; 3]); task.holds.len()];
    for (b, i) in system.bonds.iter().zip(&of) { let s = b.a.0 as usize; let f = system.taken(&x, b, press(s, &task.cells[s], b.a.1.elem, b.a.1.at)).map(|v| v * b.a.1.area); let m = cross(b.a.1.place, f); for c in 0..3 { taken[*i].0[c] += f[c]; taken[*i].1[c] += m[c]; } }
    let mut a = Answer { system, x, even: vec![], warm, stuff, taken, rounds, shares: shares.to_vec() };
    a.even = a.evened();
    Ok(a)
}

/// Places all over the surface of a body, no further apart than about `step`, and the direction out of the material there.
pub fn all_over(skin: &Skin, step: f64, within: Option<(P, P)>) -> Vec<(P, P, u32)> {
    (0..skin.tri.len()).into_par_iter().flat_map_iter(|t| {
        let [a, b, c] = skin.corners(t);
        let n = unit(cross(sub(b, a), sub(c, a)));
        let away = within.is_some_and(|(lo, hi)| (0..3).any(|k| a[k].min(b[k]).min(c[k]) > hi[k] || a[k].max(b[k]).max(c[k]) < lo[k]));
        let l = [sub(b, a), sub(c, b), sub(a, c)].iter().map(|d| dot(*d, *d)).fold(0.0, f64::max).sqrt();
        let m = if away || dot(n, n) < 0.5 { 0 } else { (l / step).ceil().clamp(1.0, 400.0) as usize };
        let face = skin.face[t];
        (0..=m).flat_map(move |i| (0..=m - i).map(move |j| (i, j))).filter(move |_| m > 0).map(move |(i, j)| { let (u, v) = (i as f64 / m as f64, j as f64 / m as f64); (std::array::from_fn(|k| a[k] + u * (b[k] - a[k]) + v * (c[k] - a[k])), n, face) }).filter(move |(p, _, _): &(P, P, u32)| within.is_none_or(|(lo, hi)| (0..3).all(|k| p[k] >= lo[k] && p[k] <= hi[k])))
    }).collect()
}

impl Answer<'_> {
    /// The stress of one element at a place in it.
    pub fn raw(&self, body: usize, elem: u32, at: P) -> Stress {
        let (_, g) = self.system.at(&self.x, body as u32, elem, at);
        let s = self.system.bodies[body].law.flow(&g);
        let m = self.stuff[body];
        let t = self.warm.as_ref().map_or(0.0, |w| w.at(body, self.system.bodies[body].cells, elem, at) * m.e / (1.0 - 2.0 * m.nu) * m.grows * 1e-6);
        [s[0][0] - t, s[1][1] - t, s[2][2] - t, s[0][1], s[1][2], s[0][2]]
    }
    /// Neighbours have different opinions about the stress at the nodes they share. The mean of them is taken.
    fn evened(&self) -> Vec<Stress> {
        let mut sum = vec![([0.0; 6], 0.0); self.system.nodes];
        for (b, body) in self.system.bodies.iter().enumerate() {
            let list: Vec<[Stress; 27]> = (0..body.cells.elems.len() as u32).into_par_iter().map(|e| std::array::from_fn(|n| self.raw(b, e, [(n % 3) as f64 / 2.0, (n / 3 % 3) as f64 / 2.0, (n / 9) as f64 / 2.0]))).collect();
            // a cell that is hardly inside knows little
            for (e, s) in body.cells.elems.iter().zip(&list) { let w = e.part.max(1e-3); for (n, s) in e.node.iter().zip(s) { let o = &mut sum[body.start + *n as usize]; for c in 0..6 { o.0[c] += w * s[c]; } o.1 += w; } }
        }
        sum.into_iter().map(|(s, w)| if w > 0.0 { s.map(|v| v / w) } else { s }).collect()
    }
    /// The evened stress at a place in an element.
    pub fn even(&self, body: usize, elem: u32, at: P) -> Stress {
        let b = &self.system.bodies[body];
        let f = shape::all(at).0;
        let mut o = [0.0; 6];
        for (n, f) in b.cells.elems[elem as usize].node.iter().zip(f) { let s = &self.even[b.start + *n as usize]; for c in 0..6 { o[c] += f * s[c]; } }
        o
    }
    /// How hard the material in a ball around a place is worked, on average (the root of the mean square, as its energy goes): what a sharp
    /// corner has in common with one that has a small round, however small the cells are.
    pub fn around(&self, middle: P, r: f64, counts: impl Fn(usize, &Stress) -> f64) -> f64 {
        let (mut sum, mut all) = (0.0, 0.0);
        for (i, b) in self.system.bodies.iter().enumerate() {
            let c = b.cells;
            inside(c, |n, at, e, w, _, _| {
                if w <= 0.0 { return; }
                let d: P = std::array::from_fn(|k| c.from[k] + (e.cell[k] as f64 + at[k]) * c.h[k] - middle[k]);
                if dot(d, d) > r * r { return; }
                sum += w * counts(i, &self.even(i, n as u32, at)).powi(2);
                all += w;
            });
        }
        if all > 0.0 { (sum / all).sqrt() } else { 0.0 }
    }
    /// How a place on the surface moves, mm, and its stress.
    pub fn at(&self, body: usize, p: P, normal: P) -> (P, Stress) {
        let (e, at) = self.system.bodies[body].cells.find(p, normal);
        (self.system.at(&self.x, body as u32, e, at).0, self.even(body, e, at))
    }
    /// Works out a box around a place again with cells that are `finer` times smaller. The movement at its sides comes from here.
    /// `then` gets the new answer: it can look closer still.
    pub fn closer<T>(&self, task: &Task, middle: P, half: f64, size: f64, hear: &mut dyn FnMut(f64) -> bool, then: impl FnOnce(&Answer, &mut dyn FnMut(f64) -> bool) -> T) -> Result<T, No> {
        let cells: Vec<Cells> = task.solids.iter().map(|s| {
            let (a, b) = s.skin.bounds();
            // sides of the box that are outside of the body move to its end, so that no thin slices are left over
            let (lo, hi): (P, P) = (std::array::from_fn(|c| (middle[c] - half).max(a[c] - size)), std::array::from_fn(|c| (middle[c] + half).min(b[c] + size)));
            if (0..3).any(|c| hi[c] - lo[c] < 0.5 * size) { return Cells::none(); }
            let n: [usize; 3] = std::array::from_fn(|c| ((hi[c] - lo[c]) / size).round().max(1.0) as usize);
            Cells::on(&s.skin, lo, std::array::from_fn(|c| (hi[c] - lo[c]) / n[c] as f64), n)
        }).collect();
        if cells.iter().all(|c| c.elems.is_empty()) { return Err(No::Nothing); }
        let part = Task { cells: &cells, ..*task };
        let warmth = |b: usize, p: P| { let c = self.system.bodies[b].cells; let (e, at) = c.find(p, [0.0; 3]); self.warm.as_ref().map_or(0.0, |w| w.at(b, c, e, at)) };
        let edge = |b: usize, p: P| { let (e, at) = self.system.bodies[b].cells.find(p, [0.0; 3]); self.system.at(&self.x, b as u32, e, at).0 };
        let a = work(&part, self.warm.as_ref().map(|_| Warm { field: Field::Known(&warmth), calm: 0.0 }), &self.shares, Some(&edge), hear)?;
        Ok(then(&a, hear))
    }
    pub fn cells(&self, body: usize) -> &Cells { self.system.bodies[body].cells }
    /// The place on the surface that is worked hardest, in a box if one is named: body, place, direction out of the material, face, stress.
    pub fn hardest(&self, solids: &[Solid], within: Option<(P, P)>, counts: impl Fn(usize, P, &Stress) -> f64 + Sync) -> Option<(usize, P, P, u32, Stress)> {
        solids.iter().enumerate().filter(|(b, _)| !self.cells(*b).elems.is_empty()).filter_map(|(b, s)| {
            let h = self.cells(b).h;
            all_over(&s.skin, h[0].min(h[1]).min(h[2]) * 0.4, within).into_par_iter().map(|(p, n, f)| { let t = self.at(b, p, n).1; (counts(b, p, &t), (b, p, n, f, t)) }).max_by(|a, b| a.0.total_cmp(&b.0))
        }).max_by(|a, b| a.0.total_cmp(&b.0)).map(|v| v.1)
    }
}
