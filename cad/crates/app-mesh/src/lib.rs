//! What other programs and scanners give out as triangles: STL, OBJ, 3MF and PLY.
//!
//! The app only knows solids. So the gaps between the triangles are closed, triangles in one plane become one flat face, and where many of them
//! stand for a cylinder, a cone, a ball or a round, that is what they become again. All of them together are a solid that can be cut, joined and
//! measured like any other.
mod dae;
mod find;
mod net;
mod read;
mod step;
mod surf;
#[cfg(test)]
mod tests;

pub use read::{Body, Kind, Meshes, UNITS, read};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::{Kernel, kernel::Ctx};
use net::Net;
use rayon::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh { pub corners: Vec<Vec3>, pub triangles: Vec<[u32; 3]> }

/// With round faces among them, a solid has no more faces than this. Every face costs the kernel about as much as one of a real part.
const MANY: usize = 10_000;

/// What became of a mesh.
pub struct Made {
    /// The solid as a STEP file.
    pub text: String,
    /// Whether it is closed. If not it is only a skin.
    pub closed: bool,
    pub faces: usize,
    /// How many of them are round.
    pub round: usize,
    /// How many gaps were closed.
    pub gaps: usize,
    /// How far the faces may lie beside the triangles, if there were too many of them.
    pub off: Option<f64>,
}

/// Makes solids as [`solid`] does, but only where nothing large is missing. Everything else stays a skin of flat faces, that is not closed.
pub fn made(m: &Mesh) -> Option<Made> {
    let (net, gaps) = whole(m, false)?;
    if net.twin.iter().all(Option::is_some) && let Some(d) = solid(m, true).filter(|d| d.closed) { return Some(d); }
    let (of, planes) = net.faces();
    let faces = step::Faces::flat(&net, of, &planes);
    Some(Made { text: faces.text(&net, false)?, closed: false, faces: faces.count(), round: 0, gaps, off: None })
}
/// Makes solids out of triangles, however rough they are: corners that nearly touch become one, triangles that face the wrong way are turned, all
/// gaps are closed, and if `round`, the round faces behind the triangles are found. What the kernel does not take comes with flat faces.
///
/// Every thing that hangs together is a solid of its own, so one that is hard spoils none of the others. What has no inside at all stays a skin.
pub fn solid(m: &Mesh, round: bool) -> Option<Made> {
    let (parts, gaps) = parts(m, round);
    let mut text = step::Text::default();
    let mut d = Made { text: String::new(), closed: true, faces: 0, round: 0, gaps, off: None };
    let mut items = vec![];
    for p in &parts {
        let Some(l) = text.items(&p.net, &p.faces, p.shut()) else { continue };
        items.extend(l);
        d.closed &= p.shut();
        d.faces += p.faces.count();
        d.round += p.faces.round();
        d.off = more(d.off, p.off);
    }
    if items.is_empty() { return None; }
    d.text = text.end(&items, d.closed);
    Some(d)
}
fn more(a: Option<f64>, b: Option<f64>) -> Option<f64> { match (a, b) { (Some(a), Some(b)) => Some(a.max(b)), (a, b) => a.or(b) } }

/// What a file of meshes is as solids.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opened {
    /// All solids as one STEP file.
    pub text: String,
    /// The body of the file that each solid belongs to, and how many faces it has.
    pub solids: Vec<(usize, usize)>,
    pub triangles: usize,
    pub round: usize,
    pub gaps: usize,
    pub off: Option<f64>,
    /// So many things in the file are only a skin without an inside. They are left out, unless there is nothing else.
    pub thin: usize,
    /// There is nothing but skins in the file, and `solids` are surfaces.
    pub skin: bool,
}
impl Opened { pub fn faces(&self) -> usize { self.solids.iter().map(|s| s.1).sum() } }
/// Makes solids of all bodies of a file, each number in it times `by` in millimetres. If none has an inside, they are surfaces. None if it is empty.
pub fn open(m: &Meshes, by: f64, round: bool) -> Option<Opened> {
    let all: Vec<(Vec<Part>, usize)> = m.bodies.par_iter().map(|b| if by == 1.0 { parts(&b.mesh, round) } else { parts(&Mesh { corners: b.mesh.corners.iter().map(|c| *c * by).collect(), triangles: b.mesh.triangles.clone() }, round) }).collect();
    let skin = all.iter().flat_map(|a| &a.0).all(|p| !p.shut() || !p.solid);
    let mut text = step::Text::default();
    let mut d = Opened { skin, triangles: m.bodies.iter().map(|b| b.mesh.triangles.len()).sum(), ..Opened::default() };
    let mut items = vec![];
    for (n, (l, gaps)) in all.iter().enumerate() {
        d.gaps += gaps;
        for p in l {
            if !p.shut() || !p.solid { d.thin += 1; if !skin { continue; } }
            let Some(l) = text.items(&p.net, &p.faces, !skin) else { d.thin += usize::from(!skin); continue };
            d.solids.extend(l.iter().map(|_| (n, p.faces.count())));
            items.extend(l);
            d.round += p.faces.round();
            d.off = more(d.off, p.off);
        }
    }
    if items.is_empty() { return None; }
    d.text = text.end(&items, !skin);
    Some(d)
}

/// All bodies of a file as they are, only triangles: each one as `kern_mesh::pack` writes it, on a line of its own. None if it is empty.
pub fn kept(m: &Meshes, by: f64) -> Option<Opened> {
    let all: Vec<(usize, usize, String)> = m.bodies.par_iter().enumerate().filter_map(|(i, b)| {
        let q = kern_occt::kern_mesh::Mesh::new(b.mesh.corners.iter().map(|c| *c * by).collect(), b.mesh.triangles.clone()).read_in();
        (!q.t.is_empty()).then(|| (i, q.t.len(), kern_occt::kern_mesh::pack(&q) + "\n"))
    }).collect();
    if all.is_empty() { return None; }
    Some(Opened { solids: all.iter().map(|a| (a.0, 1)).collect(), triangles: all.iter().map(|a| a.1).sum(), text: all.into_iter().map(|a| a.2).collect(), ..Opened::default() })
}

/// The solids in a mesh, and how many gaps were closed.
fn parts(m: &Mesh, round: bool) -> (Vec<Part>, usize) {
    let net = Net::new(&tidy(m));
    if net.t.is_empty() { return (vec![], 0); }
    let (of, count) = net.pieces();
    let mut own: Vec<Vec<[u32; 3]>> = vec![vec![]; count];
    for (t, k) in of.iter().enumerate() { own[*k].push(net.t[t]); }
    let pieces: Vec<(Mesh, usize, f64)> = own.into_par_iter().filter_map(|t| closed(&packed(&net.p, &t))).collect();
    // a piece that is turned inside out lies in another one as its hollow, or is only turned wrong
    let nets: Vec<Option<Net>> = pieces.iter().map(|p| (pieces.len() > 1 && p.2 != 0.0).then(|| Net::new(&p.0))).collect();
    let home: Vec<Option<usize>> = (0..pieces.len()).into_par_iter().map(|i| {
        if pieces[i].2 >= 0.0 { return None; }
        let p = pieces[i].0.corners[0];
        (0..pieces.len()).filter(|j| pieces[*j].2 > -pieces[i].2 && nets[*j].as_ref().is_some_and(|n| net::inside(n, p, |_| true))).min_by(|a, b| pieces[*a].2.total_cmp(&pieces[*b].2))
    }).collect();
    let mut parts: Vec<(Mesh, f64)> = pieces.iter().enumerate().map(|(i, p)| { let mut m = p.0.clone(); if p.2 < 0.0 && home[i].is_none() { for t in &mut m.triangles { t.swap(1, 2); } } (m, p.2) }).collect();
    for (i, h) in home.iter().enumerate() { if let Some(h) = h { let m = std::mem::take(&mut parts[i].0); let to = &mut parts[*h].0; let n = to.corners.len() as u32; to.corners.extend(m.corners); to.triangles.extend(m.triangles.iter().map(|t| t.map(|c| c + n))); } }
    parts.retain(|p| !p.0.triangles.is_empty());
    if parts.iter().any(|p| p.1 != 0.0) { parts.retain(|p| p.1 != 0.0); }
    (parts.par_iter().filter_map(|p| Part::of(&p.0, round && p.1 != 0.0, p.1 != 0.0)).collect(), pieces.iter().map(|p| p.1).sum())
}
/// Only the corners that these triangles need.
fn packed(p: &[Vec3], t: &[[u32; 3]]) -> Mesh {
    let mut to: HashMap<u32, u32> = HashMap::new();
    let mut m = Mesh::default();
    m.triangles = t.iter().map(|t| t.map(|c| *to.entry(c).or_insert_with(|| { m.corners.push(p[c as usize]); m.corners.len() as u32 - 1 }))).collect();
    m
}
fn volume(net: &Net) -> f64 { let o = net.p[0]; net.t.iter().map(|t| { let [a, b, c] = t.map(|c| net.at(c) - o); a.dot(b.cross(c)) / 6.0 }).sum() }
fn area(net: &Net) -> f64 { (0..net.t.len()).map(|t| net.across(t).norm() / 2.0).sum() }
/// One piece without its gaps, how many they were, and how much room it takes. If it is as thin as a sheet of paper it takes none, and stays open.
fn closed(m: &Mesh) -> Option<(Mesh, usize, f64)> {
    let (net, gaps) = whole(m, true)?;
    let (v, a) = (volume(&net), area(&net));
    if a <= 0.0 { return None; }
    if v.abs() > 1e-5 * a * a.sqrt() && net.twin.iter().all(Option::is_some) { return Some((Mesh { corners: net.p, triangles: net.t }, gaps, v)); }
    // drawn from both sides: one is enough
    let mut seen = std::collections::HashSet::new();
    let t: Vec<[u32; 3]> = m.triangles.iter().copied().filter(|t| { let mut k = *t; k.sort_unstable(); seen.insert(k) }).collect();
    Some((Mesh { corners: m.corners.clone(), triangles: t }, 0, 0.0))
}

/// One solid, with what its faces are.
struct Part { net: Net, faces: step::Faces, off: Option<f64>, /** It has an inside. */ solid: bool }
impl Part {
    fn shut(&self) -> bool { self.net.twin.iter().all(Option::is_some) }
    fn of(m: &Mesh, round: bool, solid: bool) -> Option<Self> {
        let net = Net::new(m);
        if net.t.is_empty() { return None; }
        let (of, planes) = net.faces();
        let size = kern_math::Aabb3::from_points(net.p.iter().copied()).size().norm();
        if round {
            // with more faces than without any round ones nothing is won
            let most = step::Faces::flat(&net, of.clone(), &planes).count().min(MANY);
            let mut f = find::find(&net, &of, &planes);
            if f.round() > 0 {
                f.settle(&net, &of);
                if f.held(&net, &of, size, true, most) { return Some(Self { net, faces: f, off: None, solid }); }
            }
        }
        // flat faces, and if there are too many the net gets coarser first
        let shut = net.twin.iter().all(Option::is_some);
        let mut best = Self { faces: step::Faces::flat(&net, of, &planes), net, off: None, solid };
        let first = Mesh { corners: best.net.p.clone(), triangles: best.net.t.clone() };
        for k in [2e-5, 5e-5, 1e-4, 3e-4, 1e-3, 2e-3, 4e-3, 8e-3] {
            if best.faces.count() <= MOST || !shut { break; }
            let new = Net::new(&Mesh { corners: first.corners.clone(), triangles: net::coarser(&first.corners, &first.triangles, k * size) });
            if new.t.is_empty() || new.twin.iter().any(Option::is_none) { break; }
            let (of, planes) = new.faces();
            best = Self { faces: step::Faces::flat(&new, of, &planes), net: new, off: Some(k * size), solid };
        }
        if shut { let of = best.faces.of.clone(); best.faces.held(&best.net, &of, size, false, usize::MAX); }
        Some(best)
    }
}
/// A solid out of a mesh gets no more flat faces than this.
const MOST: usize = 4000;

/// What the kernel reads, if there is nothing wrong with it.
fn sound(text: &str) -> Option<Vec<<Occt as Kernel>::Body>> { let l = kern_occt::file::read(&Ctx::new(0, Default::default()), text.as_bytes(), &|_, _| {}).ok()?; if !l.lost.is_empty() { return None; } let l: Vec<_> = l.pieces.into_iter().map(|p| p.body).collect(); (!l.is_empty() && l.iter().all(|b| Occt.check(b).is_ok_and(|e| e.is_empty()))).then_some(l) }

/// Corners that nearly touch become one where the net has gaps, and all triangles of a piece face the same way.
fn tidy(m: &Mesh) -> Mesh {
    let open = |m: &Mesh| { let mut n: HashMap<(u32, u32), i32> = HashMap::new(); for t in &m.triangles { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); *n.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 }; } } n.values().filter(|v| **v != 0).count() };
    let b = kern_math::Aabb3::from_points(m.corners.iter().copied());
    let size = b.size().norm();
    let mut best = joined(m, 0.0);
    let mut left = open(&best);
    if left > 0 { for k in [1e-6, 1e-5, 1e-4, 4e-4] { let n = turned(joined(m, k * size)); let o = open(&n); if o < left && !n.triangles.is_empty() { (best, left) = (n, o); } if left == 0 { break; } } }
    best
}
/// Corners no farther apart than this as one, and without triangles that are only lines then or lie there twice.
fn joined(m: &Mesh, off: f64) -> Mesh {
    let cell = |v: Vec3| [v.x, v.y, v.z].map(|v| if off > 0.0 { (v / off).floor() as i64 } else { (v * 1e6).round() as i64 });
    let mut known: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut out = Mesh::default();
    let to: Vec<u32> = m.corners.iter().map(|c| {
        let k = cell(*c);
        let near = if off > 0.0 { (0..27).find_map(|i| known.get(&[k[0] + i % 3 - 1, k[1] + i / 3 % 3 - 1, k[2] + i / 9 - 1])?.iter().copied().find(|q| out.corners[*q as usize].dist(*c) <= off)) } else { known.get(&k).and_then(|l| l.first().copied()) };
        near.unwrap_or_else(|| { out.corners.push(*c); let n = out.corners.len() as u32 - 1; known.entry(k).or_default().push(n); n })
    }).collect();
    let mut seen: std::collections::HashSet<[u32; 3]> = Default::default();
    out.triangles = m.triangles.iter().map(|t| t.map(|c| to[c as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).filter(|t| { let k = (0..3).min_by_key(|k| t[*k]).unwrap_or(0); seen.insert([t[k], t[(k + 1) % 3], t[(k + 2) % 3]]) }).collect();
    out
}
/// Neighbours that face different ways are turned, going out from the largest triangle of each piece.
fn turned(mut m: Mesh) -> Mesh {
    let mut at: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in m.triangles.iter().enumerate() { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); at.entry((a.min(b), a.max(b))).or_default().push(i); } }
    let has = |t: &[u32; 3], a: u32, b: u32| (0..3).any(|k| t[k] == a && t[(k + 1) % 3] == b);
    let mut seen = vec![false; m.triangles.len()];
    for first in 0..m.triangles.len() {
        if std::mem::replace(&mut seen[first], true) { continue; }
        let mut open = vec![first];
        while let Some(i) = open.pop() {
            let t = m.triangles[i];
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let Some([x, y]) = at.get(&(a.min(b), a.max(b))).map(|l| &l[..]).and_then(|l| <[usize; 2]>::try_from(l).ok()) else { continue };
                let j = if x == i { y } else { x };
                if std::mem::replace(&mut seen[j], true) { continue; }
                if has(&m.triangles[j], a, b) { m.triangles[j].swap(1, 2); }
                open.push(j);
            }
        }
    }
    m
}
/// The triangles as a net without small gaps, or if wanted without any.
fn whole(m: &Mesh, all: bool) -> Option<(Net, usize)> {
    let mut net = Net::new(m);
    if net.t.is_empty() { return None; }
    let mut sum = 0;
    // where gaps touch each other, closing one can leave another
    for _ in 0..if all { 4 } else { 1 } {
        let (more, gaps) = net.gaps(all);
        if gaps == 0 { break; }
        sum += gaps;
        net = Net::new(&Mesh { corners: net.p, triangles: net.t.into_iter().chain(more).collect() });
    }
    Some((net, sum))
}
