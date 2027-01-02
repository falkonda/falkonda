//! What bodies do by themselves: how they swing when something knocks on them, and at which load a thin part gives way sideways.
//!
//! Both ask for the lowest numbers of two large matrices ([`crate::eigen`]). What touches stays as it is under the load: places that
//! press hold together, open ones stay open.
use crate::blocks::Turns;
use crate::cells::{P, cross, dot, sub};
use crate::eigen::{Look, V, lowest, square};
use crate::meet::Between;
use crate::strength::{Answer, No, Stuff, Task, free, inside, joints, spots};
use crate::system::{Bond, Film, Grip, Law, Squeeze, System, rigid};
use rayon::prelude::*;

/// One way to move by itself.
#[derive(Clone, Debug)]
pub struct Way {
    /// How many times a second, or how many times the load until it gives way.
    pub much: f64,
    /// Which share of the weight goes along x, y and z. Little if one half goes against the other.
    pub takes: P,
    x: V,
}
pub struct Ways<'a> { system: System<'a, 3>, pub ways: Vec<Way>, /** In how many ways all can move with nothing holding it. */ pub free: usize }
impl Ways<'_> {
    /// How a place moves, the largest movement anywhere being 1.
    pub fn at(&self, way: usize, body: usize, p: P, normal: P) -> P { let (e, at) = self.system.bodies[body].cells.find(p, normal); self.system.at(&self.ways[way].x, body as u32, e, at).0 }
}

/// All that holds, as it is for a small movement.
fn bonds(task: &Task, stands: Option<&Answer>) -> Vec<Bond> {
    let mut l: Vec<Bond> = task.holds.iter().flat_map(|h| spots(task.solids, task.cells, &h.on).into_iter().map(|s| Bond { a: s, b: None, grip: h.grip, to: [0.0; 3], gap: 0.0, drags: 0.0 })).collect();
    let glued: Vec<_> = task.touches.iter().filter(|t| !matches!(t.how, Between::Rubs { .. })).cloned().collect();
    l.extend(joints(task.solids, task.cells, &glued, 0.0));
    let firm = |m: &crate::meet::Meet| Bond { grip: if m.grips > 0.0 { Grip::All } else { Grip::Slides }, ..m.firm() };
    match stands {
        Some(a) => l.extend(a.meets.iter().filter(|m| m.shut()).map(firm)),
        None => for (i, t) in task.touches.iter().enumerate() { l.extend(crate::meet::meets(task.solids, task.cells, i, t).iter().filter(|m| m.gap <= crate::NEAR).map(firm)); },
    }
    l
}
/// Something to begin with: all kinds of slow bending, and some of everything.
fn start(s: &System<3>, many: usize) -> Vec<V> {
    (0..many).map(|k| s.bodies.iter().flat_map(|b| {
        let c = b.cells;
        let l: P = std::array::from_fn(|i| c.h[i] * c.n[i] as f64);
        c.places.iter().map(move |p| {
            let q: P = std::array::from_fn(|i| (p[i] - c.from[i]) / l[i] - 0.5);
            std::array::from_fn(|i| { let w = |a: usize| ((k * 5 + i * 3 + a * 7 + 1) as f64 * 1.7).sin() * (1.0 + k as f64 / 4.0) * 2.0; (w(0) * q[0] + w(1) * q[1] + w(2) * q[2] + w(3) * 3.0).sin() * if k % 3 == i { 1.0 } else { 0.4 } })
        }).collect::<Vec<[f64; 3]>>()
    }).collect()).collect()
}
struct Set<'a> { system: System<'a, 3>, ready: crate::system::Ready<3, 6> }
/// The bodies as they hang together, and a quick way to about undo it: with a breath of a spring if they are not held.
fn set<'a>(task: &Task<'_, 'a>, bonds: Vec<Bond>, floats: bool) -> Set<'a> {
    let laws = || -> Vec<_> { task.cells.iter().zip(task.solids).map(|(c, s)| (c, Law::elastic(s.stuff.e, s.stuff.nu))).collect() };
    if !floats { let system = System::<3>::new(laws(), bonds, vec![]); let ready = system.ready(rigid); return Set { system, ready }; }
    let films = (0..task.cells.len()).flat_map(|b| {
        let c = &task.cells[b];
        let all: Vec<u32> = { let mut f = task.solids[b].skin.face.clone(); f.sort_unstable(); f.dedup(); f };
        let l = (0..3).map(|k| c.h[k] * c.n[k] as f64).fold(0.0, f64::max);
        spots(task.solids, task.cells, &[crate::strength::Faces { body: b, faces: all }]).into_iter().map(move |(b, spot)| Film { body: b, air: 1e-3 * task.solids[b as usize].stuff.e / l, spot })
    }).collect();
    let ready = System::<3>::new(laws(), bonds.clone(), films).ready(rigid);
    Set { system: System::new(laws(), bonds, vec![]), ready }
}
fn dense(task: &Task) -> Vec<f64> { task.solids.iter().map(|s: &crate::strength::Solid| { let s: Stuff = s.stuff; s.density * 1e-9 }).collect() }
fn largest(x: &V) -> f64 { x.iter().map(|v| dot(*v, *v)).fold(0.0, f64::max).sqrt() }

/// The lowest `want` ways to swing. With `stands` as it is under that load: what is pulled swings faster, what is pressed slower.
/// Nothing has to hold the bodies: then they swing freely in the air.
pub fn swings<'a>(task: &Task<'_, 'a>, stands: Option<&Answer>, want: usize, still: f64, hear: &mut dyn FnMut(f64) -> bool) -> Result<Ways<'a>, No> {
    if task.solids.is_empty() || task.cells.iter().any(|c| c.elems.is_empty()) { return Err(No::Nothing); }
    let bonds = bonds(task, stands);
    let loose = free(task.cells, &bonds).0;
    let Set { system, ready } = set(task, bonds, !loose.is_empty());
    let dense = dense(task);
    let mass = |x: &[[f64; 3]], y: &mut [[f64; 3]]| system.mass(&dense, x, y);
    let stiff: Option<Squeeze> = stands.map(|a| system.squeeze(&|b, e, at| a.raw(b, e, at)));
    let holds = |x: &[[f64; 3]], y: &mut [[f64; 3]]| { system.turn(x, y); if let Some(s) = &stiff { let mut z = vec![[0.0; 3]; x.len()]; system.turned(s, x, &mut z); y.par_iter_mut().zip(&z).for_each(|(y, z)| for c in 0..3 { y[c] += z[c]; }); } };
    let hint = |r: &[[f64; 3]]| ready.guess(&system, r);
    let known: Vec<V> = loose.iter().map(|w| system.bodies.iter().zip(w).flat_map(|(b, (slides, turns, mid))| b.cells.places.iter().map(|p| { let t = cross(*turns, sub(*p, *mid)); std::array::from_fn(|c| slides[c] + t[c]) }).collect::<Vec<[f64; 3]>>()).collect()).collect();
    let known = square(&known, &mass);
    let found = lowest(&Look { a: &holds, b: &mass, hint: &hint, known, want, still, far: 0.0, most: 80 }, start(&system, want + (want / 2).max(3)), hear).ok_or(No::Stopped)?;
    let weight: f64 = system.bodies.iter().zip(&dense).map(|(b, d)| { let mut v = 0.0; inside(b.cells, |_, _, _, w, _, _| v += w); v * d }).sum();
    let ways = found.into_iter().map(|(t, mut x)| {
        let mut m = vec![[0.0; 3]; x.len()];
        mass(&x, &mut m);
        let takes = std::array::from_fn(|c| { let s: f64 = m.iter().map(|m| m[c]).sum(); s * s / weight });
        let l = largest(&x);
        for v in &mut x { *v = v.map(|v| v / l); }
        // less than nothing: it has already given way
        Way { much: t.abs().sqrt().copysign(t) / std::f64::consts::TAU, takes, x }
    }).collect();
    Ok(Ways { system, ways, free: loose.len() })
}
/// By how much the load can grow until something thin gives way sideways, the smallest first; at most `want`. What tightened screws do stays as it is.
/// Nothing in the list: no load of this kind bends it out of its way. `enough`: beyond so many times nobody wants to know it exactly.
pub fn gives_way<'a>(task: &Task<'_, 'a>, stands: &Answer, want: usize, still: f64, enough: f64, hear: &mut dyn FnMut(f64) -> bool) -> Result<Ways<'a>, No> {
    let bonds = bonds(task, Some(stands));
    if !free(task.cells, &bonds).0.is_empty() { return Err(No::Unsure); }
    let Set { system, ready } = set(task, bonds, false);
    let before: Option<Squeeze> = (!stands.screws.is_empty()).then(|| system.squeeze(&|b, e, at| stands.raw_first(b, e, at).unwrap_or([0.0; 6])));
    let load = system.squeeze(&|b, e, at| { let (s, f) = (stands.raw(b, e, at), stands.raw_first(b, e, at).unwrap_or([0.0; 6])); std::array::from_fn(|c| s[c] - f[c]) });
    let bends = |x: &[[f64; 3]], y: &mut [[f64; 3]]| system.turned(&load, x, y);
    let holds = |x: &[[f64; 3]], y: &mut [[f64; 3]]| { system.turn(x, y); if let Some(s) = &before { let mut z = vec![[0.0; 3]; x.len()]; system.turned(s, x, &mut z); y.par_iter_mut().zip(&z).for_each(|(y, z)| for c in 0..3 { y[c] += z[c]; }); } };
    let hint = |r: &[[f64; 3]]| ready.guess(&system, r);
    let first: Vec<V> = start(&system, want + 4).iter().map(|x| { let mut y = vec![[0.0; 3]; x.len()]; bends(x, &mut y); hint(&y) }).collect();
    let found = lowest(&Look { a: &bends, b: &holds, hint: &hint, known: (vec![], vec![]), want, still, far: 1.0 / enough, most: 120 }, first, hear).ok_or(No::Stopped)?;
    let ways = found.into_iter().filter(|(t, _)| *t < -1e-9).map(|(t, mut x)| { let l = largest(&x); for v in &mut x { *v = v.map(|v| v / l); } Way { much: -1.0 / t, takes: [0.0; 3], x } }).collect();
    Ok(Ways { system, ways, free: 0 })
}
