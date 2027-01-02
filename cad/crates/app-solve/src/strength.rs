//! How bodies befrom_fn(|n| raw(b, e, [d under a load, and what stress is in them.
use crate::blocks::dot as product;
use crate::cells::{Cells, P, Skin, Spot, cross, dot, sub, unit};
use crate::eigen::small;
use crate::heat;
use crate::meet::{self, fewer, Between, Meet, Round, Screw, Told};
use crate::shape::{self, CUT, Line};
use crate::system::{Bond, Film, Grip, Law, System, rigid};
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
pub struct Touch { pub a: usize, pub b: usize, pub faces: Vec<u32>, pub how: Between, /** Both are round: their true circles. */ pub rounds: Option<(Round, Round)>, /** From how far on they count as neighbours, mm: they may come together only under the load. */ pub reach: f64 }
impl Touch { pub fn glued(a: usize, b: usize, faces: Vec<u32>) -> Touch { Touch { a, b, faces, how: Between::Glued, rounds: None, reach: crate::NEAR } } }

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq)]
pub enum No {
    /// Nothing keeps the body from moving so: a direction, and a turn around it.
    Loose { body: usize, slides: P, turns: P },
    /// The screws hold it as long as nothing pulls, but the load is more than their friction can take: between which bodies, and how much that could be, N.
    Slips { a: usize, b: usize, could: f64 },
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
    pub(crate) system: System<'a, 3>,
    x: Vec<[f64; 3]>,
    /// The movement when the screws were tightened and nothing else pushed yet.
    first: Option<Vec<[f64; 3]>>, first_meets: Option<Vec<Meet>>,
    /// Stress at the corners of the cells, evened out between neighbours, for each node of each body.
    even: Vec<Stress>, /** The same when the screws were just tightened. */ even_first: Option<Vec<Stress>>,
    warm: Option<Warm<'a>>,
    stuff: Vec<Stuff>,
    /// What each hold takes: force in N, and the turning force around the origin in N mm.
    pub taken: Vec<(P, P)>,
    pub rounds: usize,
    shares: Vec<f64>,
    /// The places where bodies only lie on each other, and what each pair of `Task::touches` does there.
    pub meets: Vec<Meet>, pub told: Vec<Told>,
    /// Each screw: how much shorter it was made, mm, what it pulls when it is tightened and what it pulls under the load, N.
    pub screws: Vec<(Screw, f64)>, pub tight: Vec<f64>, pub pulls: Vec<f64>,
    /// How much of the force at the touching faces had not come to rest, as a share.
    pub unrest: f64,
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

pub struct Task<'t, 'a> { pub solids: &'t [Solid], pub cells: &'a [Cells], pub holds: &'t [Hold], pub loads: &'t [Load], pub touches: &'t [Touch], pub screws: &'t [Screw], /** How much of what presses may still be in doubt where bodies touch, as a share: [`CALM`], more for a quick look. */ pub calm: f64 }
/// So little in doubt changes no number that anybody reads.
pub const CALM: f64 = 3e-3;

/// All places on some faces, as they are: what pushes on a round face has to push in all its directions.
pub(crate) fn every(solids: &[Solid], cells: &[Cells], on: &[Faces]) -> Vec<(u32, Spot)> { on.iter().flat_map(|f| cells[f.body].spots(&solids[f.body].skin, &f.faces).into_iter().map(move |s| (f.body as u32, s))).collect() }
/// The same with few enough of them to hold something there quickly.
pub(crate) fn spots(solids: &[Solid], cells: &[Cells], on: &[Faces]) -> Vec<(u32, Spot)> { on.iter().flat_map(|f| fewer(cells[f.body].spots(&solids[f.body].skin, &f.faces)).into_iter().map(move |s| (f.body as u32, s))).collect() }
/// Bonds between bodies that touch. `gap` is how badly the joint lets heat through.
pub(crate) fn joints(solids: &[Solid], cells: &[Cells], touches: &[Touch], gap: f64) -> Vec<Bond> {
    touches.iter().flat_map(|t| {
        let near = Near::new(&solids[t.b].skin);
        // a thread is glued to the wall of its hole, which it is drawn a little away from
        let reach = t.reach.max(crate::NEAR);
        if cells[t.b].elems.is_empty() { return vec![]; }
        // only where the other body really is
        let there = |s: &Spot| near.nearest(s.place, reach).filter(|(_, n, far)| *far <= reach && dot(*n, s.normal) <= -0.7);
        let l: Vec<Spot> = cells[t.a].spots(&solids[t.a].skin, &t.faces).into_par_iter().filter(|s| there(s).is_some()).collect();
        fewer(l).into_par_iter().filter_map(|s| {
            let (p, _, _) = there(&s)?;
            let (e, at) = cells[t.b].find(p, s.normal.map(|v| -v));
            let grip = match t.how { Between::Turns { o, axis } => { let d = cross(axis, sub(s.place, o)); if dot(d, d) > 1e-6 { Grip::Along(unit(d)) } else { Grip::All } } _ => Grip::All };
            Some(Bond { a: (t.a as u32, s), b: Some((t.b as u32, e, at)), grip, to: [0.0; 3], gap, drags: 0.0 })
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

/// The ways in which all bodies together can move as stiff ones without anything stopping them: for each body where it slides, how it turns, and
/// the place around which that is meant. And the first body that nothing holds at all.
pub(crate) fn free(cells: &[Cells], bonds: &[Bond]) -> (Vec<Vec<(P, P, P)>>, Option<usize>) {
    let n = cells.len();
    let mut m = vec![vec![0.0; 6 * n]; 6 * n];
    let mut area = vec![0.0; n];
    // around the middle of each body, turns counted at a place as far out as the body is large
    let mid: Vec<(P, f64)> = cells.iter().map(|c| { let l: P = std::array::from_fn(|k| c.h[k] * c.n[k] as f64); (std::array::from_fn(|k| c.from[k] + l[k] / 2.0), dot(l, l).sqrt() / 2.0) }).collect();
    for b in bonds {
        let s = &b.a.1;
        let row = |body: usize| -> Vec<P> { let (c, l) = mid[body]; let p: P = sub(s.place, c).map(|v| v / l); let r = rigid(p); (0..6).map(|k| { let v = [r[0][k], r[1][k], r[2][k]]; match b.grip { Grip::All => v, Grip::Slides | Grip::Free => { let d = dot(v, s.normal); s.normal.map(|n| n * d) } Grip::Along(a) => { let d = dot(v, a); std::array::from_fn(|c| v[c] - d * a[c]) } } }).collect() };
        let mut list: Vec<(usize, P)> = row(b.a.0 as usize).into_iter().enumerate().map(|(k, v)| (b.a.0 as usize * 6 + k, v)).collect();
        area[b.a.0 as usize] += s.area;
        if let Some((o, _, _)) = &b.b { list.extend(row(*o as usize).into_iter().enumerate().map(|(k, v)| (*o as usize * 6 + k, v.map(|x| -x)))); area[*o as usize] += s.area; }
        for (i, a) in &list { for (j, c) in &list { m[*i][*j] += s.area * dot(*a, *c); } }
    }
    let alone = (0..n).find(|i| area[*i] == 0.0);
    let most = area.iter().fold(0.0, |a: f64, b| a.max(*b));
    let ways = small(m).into_iter().filter(|e| e.0 <= 1e-7 * most).map(|(_, w)| (0..n).map(|b| { let (w, (c, l)) = (&w[b * 6..b * 6 + 6], mid[b]); ([w[0], w[1], w[2]], [w[3] / l, w[4] / l, w[5] / l], c) }).collect()).collect();
    (ways, alone)
}
/// Whether some body can move without anything stopping it.
fn loose(cells: &[Cells], bonds: &[Bond]) -> Option<No> {
    let (ways, alone) = free(cells, bonds);
    if let Some(body) = alone { return Some(No::Loose { body, slides: [0.0; 3], turns: [0.0; 3] }); }
    let far = |b: usize| { let c = &cells[b]; let l: P = std::array::from_fn(|k| c.h[k] * c.n[k] as f64); dot(l, l).sqrt() / 2.0 };
    let (body, w) = ways.first()?.iter().enumerate().max_by(|a, b| { let s = |(i, w): &(usize, &(P, P, P))| dot(w.0, w.0) + dot(w.1, w.1) * far(*i).powi(2); s(a).total_cmp(&s(b)) })?;
    Some(No::Loose { body, slides: w.0, turns: w.1.map(|v| v * far(body)) })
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
/// The forces of a load as many small ones on the surface, no further apart than about `step`: body, place, N. For sums that have no cells.
pub fn small_forces(solids: &[Solid], load: &Load, step: f64) -> Vec<(usize, P, P)> {
    let l: Vec<(usize, Spot)> = load.on().iter().flat_map(|f| patches(&solids[f.body].skin, &f.faces, step).into_iter().map(move |s| (f.body, s))).collect();
    let all: f64 = l.iter().map(|s| s.1.area * load.share(&s.1)).sum();
    if all <= 0.0 && !matches!(load, Load::Pressure { .. }) { return vec![]; }
    l.into_iter().map(|(b, s)| (b, s.place, load.there(&s, all).map(|v| v * s.area))).collect()
}
/// Small pieces of some faces: where they are, how large, and the way out of the material. They belong to no cell.
pub fn patches(skin: &Skin, faces: &[u32], step: f64) -> Vec<Spot> {
    let mut out = vec![];
    for t in (0..skin.tri.len()).filter(|t| faces.contains(&skin.face[*t])) {
        let [a, b, c] = skin.corners(t);
        let x = cross(sub(b, a), sub(c, a));
        let area = dot(x, x).sqrt() / 2.0;
        if area <= 0.0 { continue; }
        let normal = unit(x);
        let long = [sub(b, a), sub(c, b), sub(a, c)].iter().map(|d| dot(*d, *d)).fold(0.0, f64::max).sqrt();
        let m = (long / step).ceil().clamp(1.0, 200.0) as usize;
        let k = m as f64;
        for i in 0..m { for j in 0..m - i { for up in 0..2 {
            if up == 1 && i + j + 2 > m { continue; }
            let w = if up == 0 { 1.0 / 3.0 } else { 2.0 / 3.0 };
            let (u, v) = ((i as f64 + w) / k, (j as f64 + w) / k);
            out.push(Spot { elem: 0, at: [0.0; 3], area: area / (k * k), normal, place: std::array::from_fn(|q| a[q] + u * (b[q] - a[q]) + v * (c[q] - a[q])), face: skin.face[t] });
        } } }
    }
    out
}
/// All shares of each load together.
fn shares(task: &Task) -> Vec<f64> { task.loads.iter().map(|l| every(task.solids, task.cells, l.on()).iter().map(|s| s.1.area * l.share(&s.1)).sum()).collect() }
/// The forces of a load, summed over places of the surface and the inside.
fn push(task: &Task, load: &Load, all: f64, s: &System<3>, out: &mut [[f64; 3]]) {
    if let Load::Weight { pull } = load { for (i, b) in s.bodies.iter().enumerate() {
        // t/mm³ times mm/s² gives N/mm³
        let f = pull.map(|v| v * 1000.0 * task.solids[i].stuff.density * 1e-9);
        inside(b.cells, |_, _, e, w, v, _| for k in 0..27 { let o = &mut out[b.start + e.node[k] as usize]; for c in 0..3 { o[c] += w * v[k] * f[c]; } });
    } }
    if all <= 0.0 && !matches!(load, Load::Pressure { .. }) { return; }
    for (body, spot) in &every(task.solids, task.cells, load.on()) {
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
    work(task, warm, &shares(task), None, None, hear)
}
/// The same, beginning where a quicker answer with larger cells ended: what touches is then nearly known.
pub fn solve_like<'a>(task: &Task<'_, 'a>, warm: Option<Warm<'a>>, like: &Answer, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer<'a>, No> {
    if task.solids.is_empty() || task.cells.iter().any(|c| c.elems.is_empty()) { return Err(No::Nothing); }
    work(task, warm, &shares(task), None, Some(like), hear)
}
/// A piece of something larger, whose answer is known.
struct Piece<'p> { /** The movement of all nodes on the sides of the grid. */ edge: &'p dyn Fn(usize, P) -> P, /** What friction gives at a place, N/mm². */ drag: &'p dyn Fn(usize, P) -> P, screws: &'p [(Screw, f64)], /** A pair that touches only inside of the piece, and what presses there in all: the larger cells may be too coarse to know how deep it dents. */ all: Option<(usize, P)> }

/// How many times the touching faces may change their mind.
const TURNS: usize = 60;
/// What the screws' shortening leaves in a body as stress if nothing moves.
fn strained(screws: &[(Screw, f64)], law: Law, body: usize, p: P) -> Option<Stress> {
    let Law::Elastic { lambda, mu } = law else { return None };
    let mut o: Option<Stress> = None;
    for (s, short) in screws.iter().filter(|s| s.0.body == body && s.0.share(p) > 0.0) { let t = s.strained(p, *short, lambda, mu); let o = o.get_or_insert([0.0; 6]); for c in 0..6 { o[c] += t[c]; } }
    o
}
fn placed(c: &Cells, e: &crate::cells::Elem, at: P) -> P { std::array::from_fn(|k| c.from[k] + (e.cell[k] as f64 + at[k]) * c.h[k]) }
/// What a screw pulls with, N.
fn pulls(s: &System<3>, x: &[[f64; 3]], screws: &[(Screw, f64)]) -> Vec<f64> {
    screws.iter().map(|(w, _)| {
        let b = &s.bodies[w.body];
        let mut f = 0.0;
        inside(b.cells, |n, at, e, q, _, d| {
            if q == 0.0 { return; }
            let p = placed(b.cells, e, at);
            let k = w.share(p);
            if k <= 0.0 { return; }
            let mut g = [[0.0; 3]; 3];
            for i in 0..27 { let v = &x[b.start + e.node[i] as usize]; for c in 0..3 { for j in 0..3 { g[c][j] += v[c] * d[i][j]; } } }
            let t = b.law.flow(&g);
            let o = strained(screws, b.law, w.body, p).unwrap_or([0.0; 6]);
            let _ = n;
            let z = w.z;
            f += k * q * (z[0] * z[0] * (t[0][0] - o[0]) + z[1] * z[1] * (t[1][1] - o[1]) + z[2] * z[2] * (t[2][2] - o[2]) + 2.0 * (z[0] * z[1] * (t[0][1] - o[3]) + z[1] * z[2] * (t[1][2] - o[4]) + z[0] * z[2] * (t[0][2] - o[5])));
        });
        f
    }).collect()
}

fn work<'a>(task: &Task<'_, 'a>, warm: Option<Warm<'a>>, shares: &[f64], piece: Option<&Piece>, like: Option<&Answer>, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer<'a>, No> {
    let began = std::time::Instant::now();
    let mut firm: Vec<Bond> = vec![];
    let mut of = vec![];
    for (i, h) in task.holds.iter().enumerate() { for s in spots(task.solids, task.cells, &h.on) { firm.push(Bond { a: s, b: None, grip: h.grip, to: [0.0; 3], gap: 0.0, drags: 0.0 }); of.push(i); } }
    let glued: Vec<Touch> = task.touches.iter().filter(|t| !matches!(t.how, Between::Rubs { .. })).cloned().collect();
    firm.extend(joints(task.solids, task.cells, &glued, 0.0));
    let mut list: Vec<Meet> = task.touches.iter().enumerate().flat_map(|(i, t)| meet::meets(task.solids, task.cells, i, t)).collect();
    if let Some(p) = piece { for m in &mut list { m.know((p.drag)(m.touch, m.bond.a.1.place)); } }
    else {
        // with everything that may touch
        let all: Vec<Bond> = firm.iter().cloned().chain(list.iter().map(|m| Bond { grip: if m.grips > 0.0 { Grip::All } else { Grip::Slides }, ..m.bond() })).collect();
        if let Some(no) = loose(task.cells, &all) { return Err(no); }
    }
    let stuff: Vec<Stuff> = task.solids.iter().map(|s| s.stuff).collect();
    let laws: Vec<Law> = stuff.iter().map(|s| Law::elastic(s.e, s.nu)).collect();
    // a breath of a spring under what only touches, so that nothing flies away while it is not yet known what holds
    let sizes: Vec<f64> = task.cells.iter().map(|c| (0..3).map(|k| c.h[k] * c.n[k] as f64).fold(0.0, f64::max)).collect();
    let soft = |b: u32, s: Spot| Film { body: b, air: 1e-6 * stuff[b as usize].e / sizes[b as usize], spot: s };
    let films = |list: &[Meet]| -> Vec<Film> {
        // one for each cell is enough
        let mut l: Vec<(u32, Spot)> = list.iter().flat_map(|m| [Some((m.bond.a.0, m.bond.a.1.clone())), meet::there(m)]).flatten().collect();
        l.sort_by_key(|(b, s)| (*b, s.elem));
        l.chunk_by(|a, b| (a.0, a.1.elem) == (b.0, b.1.elem)).map(|c| soft(c[0].0, Spot { area: c.iter().map(|s| s.1.area).sum(), ..c[c.len() / 2].1.clone() })).collect()
    };

    let mut system = {
        let bonds = firm.iter().cloned().chain(list.iter().map(Meet::bond)).collect();
        System::<3>::new(task.cells.iter().zip(&laws).map(|(c, l)| (c, *l)).collect(), bonds, if piece.is_some() { vec![] } else { films(&list) })
    };
    for m in &mut list { m.begin(&system); }
    let held = |s: &mut System<3>, list: &[Meet]| for (b, m) in s.bonds[firm.len()..].iter_mut().zip(list) { *b = m.bond(); };
    held(&mut system, &list);
    // the stress that warmth would make if the body could not grow
    let press = |i: usize, cells: &Cells, e: u32, at: P| warm.as_ref().map_or(0.0, |w| { let s = stuff[i]; w.at(i, cells, e, at) * s.e / (1.0 - 2.0 * s.nu) * s.grows * 1e-6 });
    let mut load = vec![[0.0; 3]; system.nodes];
    for (l, all) in task.loads.iter().zip(shares) { push(task, l, *all, &system, &mut load); }
    if warm.is_some() { for (i, body) in system.bodies.iter().enumerate() { inside(body.cells, |n, at, e, q, _, d| { let t = press(i, body.cells, n as u32, at) * q; for k in 0..27 { let o = &mut load[body.start + e.node[k] as usize]; for c in 0..3 { o[c] += t * d[k][c]; } } }); } }
    let mut screws: Vec<(Screw, f64)> = match (piece, like) { (Some(p), _) => p.screws.to_vec(), (_, Some(l)) => l.screws.clone(), _ => task.screws.iter().map(|s| (*s, 0.0)).collect() };
    let shorter = |screws: &[(Screw, f64)], s: &System<3>, out: &mut [[f64; 3]]| for (i, body) in s.bodies.iter().enumerate() { if !screws.iter().any(|s| s.0.body == i) { continue; } inside(body.cells, |_, at, e, q, _, d| if q != 0.0 && let Some(t) = strained(screws, body.law, i, placed(body.cells, e, at)) { for k in 0..27 { let (o, d) = (&mut out[body.start + e.node[k] as usize], &d[k]); o[0] += q * (t[0] * d[0] + t[3] * d[1] + t[5] * d[2]); o[1] += q * (t[3] * d[0] + t[1] * d[1] + t[4] * d[2]); o[2] += q * (t[5] * d[0] + t[4] * d[1] + t[2] * d[2]); } }); };
    // first the screws alone, then everything
    let steps: &[bool] = if piece.is_none() && screws.iter().any(|s| s.0.force > 0.0) { &[true, false] } else { &[false] };
    let mut x = vec![[0.0; 3]; system.nodes];
    let (mut rounds, mut tight, mut unrest) = (0, vec![], 0.0);
    let mut kept: Option<(crate::system::Ready<3, 6>, usize)> = None;
    // the sides of a piece
    let mut pinned: Vec<bool> = vec![];
    let mut edge = vec![[0.0; 3]; system.nodes];
    let mut first = None;
    let mut first_meets = None;
    if let Some(p) = piece {
        pinned = vec![false; system.nodes];
        for (i, body) in system.bodies.iter().enumerate() {
            let c = body.cells;
            let end: P = std::array::from_fn(|k| c.from[k] + c.n[k] as f64 * c.h[k]);
            for (n, q) in c.places.iter().enumerate() { if (0..3).any(|k| q[k] - c.from[k] < 0.1 * c.h[k] || end[k] - q[k] < 0.1 * c.h[k]) { pinned[body.start + n] = true; edge[body.start + n] = (p.edge)(i, *q); } }
        }
    }
    // how much further the first body of that pair has to come so that all of the force arrives
    let (mut shove, mut tries) = (0.0f64, 0);
    let mut tried: Option<(f64, f64)> = None;
    for (step, only) in steps.iter().enumerate() {
        // how stiff each screw is, from the last two tries
        let mut last: Vec<(f64, f64)> = vec![(0.0, 0.0); screws.len()];
        if let Some(l) = like {
            let (m, y) = if *only { (l.first_meets.as_ref(), l.first.as_ref()) } else { (Some(&l.meets), Some(&l.x)) };
            if let Some(m) = m { list.par_iter_mut().for_each(|a| { let near = m.iter().filter(|b| b.touch == a.touch).map(|b| { let d = sub(a.bond.a.1.place, b.bond.a.1.place); (dot(d, d), b) }).min_by(|a, b| a.0.total_cmp(&b.0)); if let Some((_, b)) = near { a.like(b); } }); held(&mut system, &list); }
            if let Some(y) = y { for (i, b) in system.bodies.iter().enumerate() { x[b.start..b.start + b.cells.places.len()].par_iter_mut().zip(&b.cells.places).for_each(|(x, p)| { let (e, at) = l.system.bodies[i].cells.find(*p, [0.0; 3]); *x = l.system.at(y, i as u32, e, at).0; }); } }
        }
        if *only && like.is_none() { for (s, short) in &mut screws {
            // the shank alone, as a first guess
            let mut area = 0.0;
            let body = &system.bodies[s.body];
            inside(body.cells, |_, at, e, q, _, _| if q != 0.0 { area += q * s.share(placed(body.cells, e, at)); });
            if area > 0.0 && s.force > 0.0 { *short = s.force * (s.to - s.from) / (area * stuff[s.body].e) * 1.5; }
        } }
        let mut before = f64::MAX;
        // where sides or faces with a gap have to go a given way, what counts is a small rest of large forces
        let fine = piece.is_some() || list.iter().any(|m| m.gap.abs() > 1e-4);
        // faces that slide as a whole: by how much friction is asked for more than it can give, and for how many turns that got no better
        let mut slid = vec![(0.0f64, 0, 0); task.touches.len()];
        for turn in 0..TURNS {
            let part = |p: f64| (step as f64 + 1.0 - 0.75f64.powf(turn as f64 + p)) / steps.len() as f64;
            let was = x.clone();
            let mut b = if *only { vec![[0.0; 3]; system.nodes] } else { load.clone() };
            if !*only && warm.is_some() { system.warmed(&|i, e, at| press(i, &task.cells[i], e, at), &mut b); }
            if !screws.is_empty() { shorter(&screws, &system, &mut b); }
            if !list.is_empty() {
                system.given(&mut b);
                for m in list.iter().filter(|m| m.known() && m.shut() && m.drag != [0.0; 3]) { for (sign, side) in [(-1.0, Some((m.bond.a.0, m.bond.a.1.clone()))), (1.0, meet::there(m))] { let Some((body, s)) = side else { continue }; let body = &system.bodies[body as usize]; let f = shape::all(s.at).0; for k in 0..27 { let o = &mut b[body.start + body.cells.elems[s.elem as usize].node[k] as usize]; for c in 0..3 { o[c] += sign * f[k] * s.area * m.drag[c]; } } } }
            }
            let given = if piece.is_some() {
                for (n, p) in pinned.iter().enumerate() { if *p && turn > 0 { x[n] = edge[n]; } }
                let mut f = vec![[0.0; 3]; system.nodes];
                system.whole(&edge, &mut f);
                // the rest is what the edges do not explain: solved for a body that is pinned to zero there
                for (n, p) in pinned.iter().enumerate() { b[n] = if *p { [0.0; 3] } else { std::array::from_fn(|c| b[n][c] - f[n][c]) }; }
                system.pinned.clone_from(&pinned);
                for (x, e) in x.iter_mut().zip(&edge) { for c in 0..3 { x[c] -= e[c]; } }
                if turn == 0 { x.fill([0.0; 3]); }
                true
            } else { false };
            // no use in being exact while it is not yet known what touches
            let close = if list.is_empty() { 1e-8 } else if fine { if turn == 0 { 1e-5 } else { f64::clamp(unrest * 1e-3, 1e-7, 1e-5) } } else if turn == 0 { 1e-3 } else { f64::clamp(unrest * 1e-2, 1e-5, 1e-3) };
            if product(&b, &b) > 0.0 {
                let mut n = 400;
                // too much has changed for what was made ready to be of use
                if turn > 0 && unrest > 0.3 { kept = None; }
                if let Some((ready, was)) = &kept { let most = (was * 3).max(24); let was = x.clone(); n = ready.solve(&system, &b, &mut x, close, most, &mut |p| hear(part(p))).ok_or(No::Stopped)?; if n >= most { x = was; n = 400; } }
                if n >= 400 {
                    let ready = system.ready(rigid);
                    n = ready.solve(&system, &b, &mut x, close, 400, &mut |p| hear(part(p))).ok_or(No::Stopped)?;
                    if n >= 400 { return Err(No::Unsure); }
                    if !list.is_empty() || steps.len() > 1 { kept = Some((ready, n)); }
                }
                rounds += n;
            } else { x.fill([0.0; 3]); }
            if given { for (x, e) in x.iter_mut().zip(&edge) { for c in 0..3 { x[c] += e[c]; } } }
            if list.is_empty() && !*only { break; }
            // not further than what touches allows: the energy along the way is known exactly, as pressures change evenly along it
            if turn > 0 && !list.is_empty() {
                let d: Vec<[f64; 3]> = x.iter().zip(&was).map(|(x, w)| std::array::from_fn(|c| x[c] - w[c])).collect();
                let mut k = vec![[0.0; 3]; d.len()];
                crate::blocks::Turns::turn(&system, &d, &mut k);
                let ways: Vec<(f64, f64, f64, bool)> = { let (s, x) = (&system, &x); list.par_iter().map(|m| (m.raw, m.would(s, x) - m.raw, m.bond.a.1.area / m.stops, m.shut())).collect() };
                let on: f64 = ways.iter().filter(|w| w.3).map(|w| w.2 * w.1 * w.1).sum();
                let even = product(&d, &k) - on;
                let start = -even - ways.iter().filter(|w| w.3).map(|w| w.2 * (w.0 + w.1) * w.1).sum::<f64>();
                let slope = |t: f64| start + even * t + ways.iter().map(|w| w.2 * (w.0 + t * w.1).max(0.0) * w.1).sum::<f64>();
                if slope(1.0) > 0.0 && slope(0.0) < 0.0 {
                    let (mut lo, mut hi) = (0.0, 1.0);
                    for _ in 0..40 { let m = (lo + hi) / 2.0; if slope(m) > 0.0 { hi = m; } else { lo = m; } }
                    let t = hi.max(0.02);
                    for (x, w) in x.iter_mut().zip(&was) { for c in 0..3 { x[c] = w[c] + t * (x[c] - w[c]); } }
                }
            }
            // does every place still think the same?
            let all: f64 = list.iter().filter(|m| m.shut()).map(|m| m.press * m.bond.a.1.area).sum();
            let (area, most) = (list.iter().map(|m| m.bond.a.1.area).sum::<f64>().max(1e-12), list.iter().map(|m| m.press).fold(0.0, f64::max));
            let _ = area;
            let calm = if turn > 12 { most * 1e-3 * (turn - 12) as f64 / 10.0 } else { 0.0 };
            let off: f64 = { let s = &system; let x = &x; list.par_iter_mut().map(|m| m.look(s, x, calm)).collect::<Vec<_>>().iter().sum() };
            let now: f64 = list.iter().filter(|m| m.shut()).map(|m| m.press * m.bond.a.1.area).sum();
            unrest = if now.max(all) > 0.0 { off / now.max(all) } else { 0.0 };
            let mut near = true;
            if *only {
                let p = pulls(&system, &x, &screws);
                for (i, (s, short)) in screws.iter_mut().enumerate() {
                    if s.force <= 0.0 { continue; }
                    if (p[i] / s.force - 1.0).abs() > 2e-3 { near = false; }
                    let (d, f) = (*short - last[i].0, p[i] - last[i].1);
                    let k = if d.abs() > 1e-9 * short.abs() && f / d > 0.0 { f / d } else if p[i] > 0.0 { p[i] / *short } else { f64::MAX };
                    last[i] = (*short, p[i]);
                    let next = *short + (s.force - p[i]) / k;
                    *short = next.clamp(*short * 0.3, *short * 4.0);
                }
                tight = p;
            }
            if std::env::var("LOUD").is_ok() { println!("    {:.1} s, turn {turn}: {rounds} rounds, unrest {unrest:.5}, presses {now:.4}, open {} stick {} slide {}, screws {:.5?} {tight:.2?}", began.elapsed().as_secs_f64(), list.iter().filter(|m| !m.shut()).count(), list.iter().filter(|m| m.state == meet::State::Sticks).count(), list.iter().filter(|m| m.state == meet::State::Slides).count(), screws.iter().map(|s| s.1).collect::<Vec<_>>()); }
            for (t, l) in slid.iter_mut().enumerate() {
                let (mut could, mut all, mut holds, mut sticks) = (0.0, 0.0, [0.0; 3], false);
                for m in list.iter().filter(|m| m.touch == t && m.shut()) { let a = m.bond.a.1.area; could += m.grips * m.press * a; all += dot(m.drag, m.drag).sqrt() * a; for c in 0..3 { holds[c] += m.drag[c] * a; } sticks |= m.state == meet::State::Sticks; }
                let more = if could > 0.0 && !sticks { all / could - 1.0 } else { 0.0 };
                l.1 = if more > 0.01 && more > 0.9 * l.0 { l.1 + 1 } else { 0 };
                l.0 = more;
                // parts under screws that are pushed far harder than friction holds never come to rest: then it is enough that it was so a few times.
                // A push of one and a half times what friction holds still comes to rest at the shank, and asks for up to four times as much on the way
                let pair = !only && !screws.is_empty() && !screws.iter().any(|s| s.0.body == task.touches[t].a || s.0.body == task.touches[t].b);
                if pair && !sticks && dot(holds, holds).sqrt() > 5.0 * could && could > 0.0 && unrest > 0.5 { l.2 += 1; }
                if l.1 >= 6 || l.2 >= 4 {
                    if step == 0 || screws.is_empty() { return Err(No::Loose { body: task.touches[t].a, slides: unit(holds), turns: [0.0; 3] }); }
                    // what the screws press together says more than the head of a screw that goes with it
                    let own = |t: usize| screws.iter().any(|s| s.0.body == task.touches[t].a || s.0.body == task.touches[t].b);
                    let mut much = vec![0.0f64; task.touches.len()];
                    // where nothing came to rest, what presses is told as it was when the screws were tightened
                    for m in first_meets.as_ref().filter(|_| l.1 < 6).unwrap_or(&list).iter().filter(|m| m.shut()) { much[m.touch] += m.grips * m.press * m.bond.a.1.area; }
                    let k = (0..much.len()).filter(|k| !own(*k) && much[*k] > 0.0).max_by(|a, b| much[*a].total_cmp(&much[*b])).unwrap_or(t);
                    return Err(No::Slips { a: task.touches[k].a, b: task.touches[k].b, could: much[k] });
                }
            }
            let rests = (turn > 0 || piece.is_some() || list.is_empty()) && (unrest < task.calm && (now - all).abs() <= 0.33 * task.calm * now.max(all) || unrest == 0.0 && before == 0.0 || list.is_empty());
            before = unrest;
            if rests && near && let Some((t, f)) = piece.and_then(|p| p.all) && tries < 8 {
                let (want, a) = (dot(f, f).sqrt(), task.touches[t].a);
                let area: f64 = list.iter().filter(|m| m.touch == t && m.shut()).map(|m| m.bond.a.1.area).sum();
                if (now / want - 1.0).abs() > 0.005 {
                    // a dent gives way by about the force over its width; after that by what the last step did
                    let k = match tried { Some((s, f)) if (shove - s).abs() > 0.0 && (now - f) / (shove - s) > 0.0 => (now - f) / (shove - s), _ => stuff[a].e * (area / std::f64::consts::PI).sqrt().max(0.1 * sizes[a].min(1.0)) };
                    tried = Some((shove, now));
                    let step = (want - now) / k;
                    shove += step;
                    tries += 1;
                    let b = &system.bodies[a];
                    for n in b.start..b.start + b.cells.places.len() { if pinned[n] { for c in 0..3 { edge[n][c] += step * f[c] / want; } } }
                    held(&mut system, &list);
                    continue;
                }
            }
            if rests && near { break; }
            held(&mut system, &list);
        }
        if step + 1 < steps.len() { first = Some(x.clone()); first_meets = Some(list.clone()); let s = &system; let x = &x; list.par_iter_mut().for_each(|m| { m.settle(s, x); }); held(&mut system, &list); }
    }
    if unrest > 0.05 { return Err(No::Unsure); }
    // what the breath of a spring had to carry shows that something is not held
    if !system.films.is_empty() {
        let mut off = vec![[0.0; 3]; task.cells.len()];
        for f in &system.films { let u = system.at(&x, f.body, f.spot.elem, f.spot.at).0; for c in 0..3 { off[f.body as usize][c] += u[c] * f.air * f.spot.area; } }
        let whole = load.iter().fold([0.0; 3], |a, f| std::array::from_fn(|c| a[c] + f[c]));
        let all = dot(whole, whole).sqrt().max(list.iter().map(|m| m.press * m.bond.a.1.area).sum());
        let most = (0..off.len()).max_by(|a, b| dot(off[*a], off[*a]).total_cmp(&dot(off[*b], off[*b]))).unwrap_or(0);
        if dot(off[most], off[most]).sqrt() > 0.005 * all { return Err(No::Loose { body: most, slides: unit(off[most]), turns: [0.0; 3] }); }
    }
    let mut taken = vec![([0.0; 3], [0.0; 3]); task.holds.len()];
    for (b, i) in system.bonds.iter().zip(&of) { let s = b.a.0 as usize; let f = system.taken(&x, b, press(s, &task.cells[s], b.a.1.elem, b.a.1.at)).map(|v| v * b.a.1.area); let m = cross(b.a.1.place, f); for c in 0..3 { taken[*i].0[c] += f[c]; taken[*i].1[c] += m[c]; } }
    let told = meet::told(&system, &x, &list, task.touches.len());
    let pulls = pulls(&system, &x, &screws);
    let mut a = Answer { system, x, first, first_meets, even: vec![], even_first: None, warm, stuff, taken, rounds, shares: shares.to_vec(), meets: list, told, screws, tight, pulls, unrest };
    a.even = a.evened(&|b, e, at| a.raw(b, e, at));
    a.even_first = a.first.is_some().then(|| a.evened(&|b, e, at| a.raw_first(b, e, at).unwrap_or([0.0; 6])));
    Ok(a)
}

/// Places all over the surface of a body, no further apart than about `step`, and the direction out of the material there.
pub fn all_over(skin: &Skin, step: f64, within: Option<(P, P)>) -> Vec<(P, P, u32)> {
    (0..skin.tri.len()).into_par_iter().flat_map_iter(|t| {
        let [a, b, c] = skin.corners(t);
        let n = unit(cross(sub(b, a), sub(c, a)));
        let away = within.is_some_and(|(lo, hi)| (0..3).any(|k| a[k].min(b[k]).min(c[k]) > hi[k] || a[k].max(b[k]).max(c[k]) < lo[k]));
        // rows along the longest side: long thin pieces need no more places than others
        let (l, [a, b, c]) = [[a, b, c], [b, c, a], [c, a, b]].map(|q| { let d = sub(q[1], q[0]); (dot(d, d).sqrt(), q) }).into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        let high = { let w = cross(sub(b, a), sub(c, a)); dot(w, w).sqrt() / l.max(1e-300) };
        let some = |l: f64| (l / step).ceil().clamp(1.0, 400.0) as usize;
        let rows = if away || dot(n, n) < 0.5 { None } else { Some(some(high)) };
        let face = skin.face[t];
        rows.into_iter().flat_map(|m| (0..=m).map(move |j| (j, m))).flat_map(move |(j, m)| {
            let v = j as f64 / m as f64;
            let many = if j == m { 0 } else { some(l * (1.0 - v)) };
            (0..=many).map(move |i| { let u = (1.0 - v) * i as f64 / many.max(1) as f64; (std::array::from_fn(|k| a[k] + u * (b[k] - a[k]) + v * (c[k] - a[k])), n, face) })
        })
.filter(move |(p, _, _): &(P, P, u32)| within.is_none_or(|(lo, hi)| (0..3).all(|k| p[k] >= lo[k] && p[k] <= hi[k])))
    }).collect()
}

impl Answer<'_> {
    /// The stress of one element at a place in it.
    pub fn raw(&self, body: usize, elem: u32, at: P) -> Stress { self.raw_of(&self.x, self.warm.as_ref(), body, elem, at) }
    /// The same when the screws were just tightened.
    pub(crate) fn raw_first(&self, body: usize, elem: u32, at: P) -> Option<Stress> { self.first.as_ref().map(|x| self.raw_of(x, None, body, elem, at)) }
    fn raw_of(&self, x: &[[f64; 3]], warm: Option<&Warm>, body: usize, elem: u32, at: P) -> Stress {
        let (_, g) = self.system.at(x, body as u32, elem, at);
        let s = self.system.bodies[body].law.flow(&g);
        let m = self.stuff[body];
        let t = warm.map_or(0.0, |w| w.at(body, self.system.bodies[body].cells, elem, at) * m.e / (1.0 - 2.0 * m.nu) * m.grows * 1e-6);
        let mut s = [s[0][0] - t, s[1][1] - t, s[2][2] - t, s[0][1], s[1][2], s[0][2]];
        if !self.screws.is_empty() { let b = &self.system.bodies[body]; if let Some(o) = strained(&self.screws, b.law, body, placed(b.cells, &b.cells.elems[elem as usize], at)) { for c in 0..6 { s[c] -= o[c]; } } }
        s
    }
    /// Neighbours have different opinions about the stress at the nodes they share. The mean of them is taken.
    fn evened(&self, raw: &(dyn Fn(usize, u32, P) -> Stress + Sync)) -> Vec<Stress> {
        let mut sum = vec![([0.0; 6], 0.0); self.system.nodes];
        for (b, body) in self.system.bodies.iter().enumerate() {
            let list: Vec<[Stress; 27]> = (0..body.cells.elems.len() as u32).into_par_iter().map(|e| std::array::from_fn(|n| raw(b, e, [(n % 3) as f64 / 2.0, (n / 3 % 3) as f64 / 2.0, (n / 9) as f64 / 2.0]))).collect();
            // a cell that is hardly inside knows little
            for (e, s) in body.cells.elems.iter().zip(&list) { let w = e.part.max(1e-3); for (n, s) in e.node.iter().zip(s) { let o = &mut sum[body.start + *n as usize]; for c in 0..6 { o.0[c] += w * s[c]; } o.1 += w; } }
        }
        sum.into_iter().map(|(s, w)| if w > 0.0 { s.map(|v| v / w) } else { s }).collect()
    }
    /// The evened stress at a place in an element.
    pub fn even(&self, body: usize, elem: u32, at: P) -> Stress { self.even_of(&self.even, body, elem, at) }
    /// The stress at a place of the surface when the screws were just tightened and nothing else pushed yet. None: there are no such screws.
    pub fn first_at(&self, body: usize, p: P, normal: P) -> Option<Stress> { let f = self.even_first.as_ref()?; let (e, at) = self.system.bodies[body].cells.find(p, normal); Some(self.even_of(f, body, e, at)) }
    fn even_of(&self, even: &[Stress], body: usize, elem: u32, at: P) -> Stress {
        let b = &self.system.bodies[body];
        let f = shape::all(at).0;
        let mut o = [0.0; 6];
        for (n, f) in b.cells.elems[elem as usize].node.iter().zip(f) { let s = &even[b.start + *n as usize]; for c in 0..6 { o[c] += f * s[c]; } }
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
        let drag = |t: usize, p: P| self.meets.iter().filter(|m| m.touch == t && m.shut()).map(|m| { let d = sub(m.bond.a.1.place, p); (dot(d, d), m) }).min_by(|a, b| a.0.total_cmp(&b.0)).map_or([0.0; 3], |(_, m)| m.drag);
        // a pair whose whole touching place lies well inside
        let inside = |p: P| (0..3).all(|c| (p[c] - middle[c]).abs() < half);
        let mut here: Vec<usize> = self.meets.iter().filter(|m| m.shut() && inside(m.bond.a.1.place)).map(|m| m.touch).collect();
        here.dedup();
        let all = match here[..] { [t] if self.meets.iter().filter(|m| m.touch == t && m.shut()).all(|m| (0..3).all(|c| (m.bond.a.1.place[c] - middle[c]).abs() < 0.8 * half)) => Some((t, self.told[t].force)), _ => None };
        let a = work(&part, self.warm.as_ref().map(|_| Warm { field: Field::Known(&warmth), calm: 0.0 }), &self.shares, Some(&Piece { edge: &edge, drag: &drag, screws: &self.screws, all }), None, hear)?;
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
