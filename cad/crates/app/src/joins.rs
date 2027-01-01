//! How well surfaces are made: how much they bend, in colours, and how they join along their edges, in numbers. All of it is taken from the
//! surfaces themselves by the kernel, never from the triangles on the screen.
use ecad_say::{word};
use crate::app::App;
use crate::work::{Sel, Work};
use app_doc::Edge;
use app_engine::shown::{Seen, fine_for};
use app_stage::{Bent, Mesh, Mode};
use kern_math::Vec3;
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::Seam;
use std::cell::RefCell;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Asks { Bends, Joins }

/// Up to where a join counts as closed (mm), straight on (degrees) and equally bent (a part of the bend).
pub const GAP: f64 = 0.001;
pub const KINK: f64 = 0.05;
pub const JUMP: f64 = 0.01;
/// More than this is a corner that is meant to be one.
pub const CORNER: f64 = 5.0;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind { Bend, Flow, Corner, Open }
impl Kind {
    pub fn name(self) -> &'static str { match self { Kind::Bend => word!("Curvature (G2)"), Kind::Flow => word!("Tangent (G1)"), Kind::Corner => word!("Position (G0)"), Kind::Open => word!("Gap") } }
}
pub fn kind(s: &Seam) -> Kind { if s.gap > GAP { Kind::Open } else if s.angle.to_degrees() > KINK { Kind::Corner } else if s.jump > JUMP { Kind::Flow } else { Kind::Bend } }

/// One edge, how its two sides meet there, and its line.
pub struct Join { pub body: usize, pub edge: usize, pub line: Vec<Vec3>, pub seam: Seam }

/// What is known of one body.
struct Known { from: u64, mesh: Arc<Mesh>, bent: [Arc<Bent>; 2], /** The bend that only one corner of a hundred is beyond, for the strongest and the weakest. */ usual: [f64; 2] }

pub struct Check {
    work: u32, pub asks: Asks,
    /// The weaker bend of both directions instead of the stronger one.
    pub weak: bool,
    /// How much the scale is stretched by hand.
    pub zoom: f64,
    pub top: f64,
    known: Vec<Known>, pub joins: Vec<Join>, of: Vec<u64>, run: Option<Vec<u64>>, pub done: bool,
}

/// How an open edge of one surface meets the open edges of others that lie beside it.
fn across(all: &[(Body, Vec<bool>, Vec<Vec<Vec3>>)], b: usize, i: usize) -> Option<Seam> {
    let line = all.get(b)?.2.get(i)?;
    let spots: Vec<Vec3> = [0, line.len() / 4, line.len() / 2, line.len() * 3 / 4, line.len().saturating_sub(1)].iter().filter_map(|k| line.get(*k)).copied().collect();
    let far = |p: Vec3, l: &[Vec3]| l.windows(2).map(|w| { let v = w[1] - w[0]; p.dist(w[0] + v * ((p - w[0]).dot(v) / v.dot(v).max(1e-18)).clamp(0.0, 1.0)) }).fold(f64::INFINITY, f64::min);
    let mut best: Option<(f64, usize, Vec<usize>)> = None;
    for (o, (_, open, lines)) in all.iter().enumerate() {
        let near: Vec<usize> = (0..lines.len()).filter(|j| open[*j] && (o, *j) != (b, i) && spots.iter().any(|p| far(*p, &lines[*j]) < 1.0)).collect();
        if near.is_empty() { continue; }
        // all of the edge has to have a partner
        let d = spots.iter().map(|p| near.iter().map(|j| far(*p, &lines[*j])).fold(f64::INFINITY, f64::min)).fold(0.0, f64::max);
        if d < 1.0 && best.as_ref().is_none_or(|b| d < b.0) { best = Some((d, o, near)); }
    }
    let (_, o, near) = best?;
    Occt.between(&all[b].0, i, &all[o].0, &near).ok()
}
fn sides(all: Vec<(Body, Vec<Vec<Vec3>>)>) -> Vec<(Body, Vec<bool>, Vec<Vec<Vec3>>)> {
    all.into_iter().map(|(b, l)| { let open = b.edges().map(|e| e.iter().map(|e| b.sheet && e.faces[0] == e.faces[1]).collect()).unwrap_or_else(|_| vec![false; l.len()]); (b, open, l) }).collect()
}
fn measured(all: Vec<(Body, Vec<Vec<Vec3>>)>) -> Vec<Join> {
    use rayon::prelude::*;
    let all = sides(all);
    let list: Vec<(usize, usize)> = all.iter().enumerate().flat_map(|(b, x)| (0..x.2.len()).map(move |i| (b, i))).collect();
    let mut v: Vec<Join> = list.into_par_iter().filter_map(|(b, i)| {
        let seam = if all[b].1.get(i).copied().unwrap_or(false) { across(&all, b, i)? } else { Occt.seam(&all[b].0, i).ok()? };
        Some(Join { body: b, edge: i, line: all[b].2[i].clone(), seam })
    }).collect();
    v.sort_by(|a, b| kind(&b.seam).cmp(&kind(&a.seam)).then(b.seam.jump.total_cmp(&a.seam.jump)));
    v
}

fn known(from: u64, b: &Body) -> Option<Known> {
    let q = Occt.bounds(b).ok()?;
    let size = q.size().norm();
    let mut fine = fine_for(size);
    // the colours are only as fine as the corners are close
    (fine.chord, fine.turn) = (fine.chord * 0.5, fine.turn.min(0.07));
    let s = Seen::new(b, fine).ok()?;
    let v = kern_occt::show::bows(b, fine).ok()?;
    if v.len() != s.mesh.v.len() { return None; }
    let usual = [0, 1].map(|k| { let mut l: Vec<f64> = v.iter().map(|x| x[k].abs()).collect(); l.sort_by(f64::total_cmp); l.get(l.len().saturating_sub(1) * 99 / 100).copied().unwrap_or(0.0) });
    let places: usize = s.mesh.edges.iter().map(|e| e.pts.len()).sum();
    let bent = [0, 1].map(|k| Arc::new(Bent::new(v.iter().map(|x| [x[k] as f32, 0.0, 0.0, 0.0]).collect(), vec![[0.0; 4]; places])));
    Some(Known { from, mesh: s.mesh, bent, usual })
}

impl App {
    /// The check that is on for what stands on the stage.
    pub fn check(&self) -> Option<&Check> { self.check.as_ref().filter(|c| Some(c.work) == self.here) }
    /// Then edges between smooth faces can be clicked too.
    pub fn shows_joins(&self) -> bool { self.check().is_some_and(|c| c.asks == Asks::Joins) }
    pub fn set_check(&mut self, asks: Option<Asks>) {
        self.check_off();
        let Some(id) = self.here else { return };
        if let Some(w) = self.work_mut() { w.scene.mode = Mode::Normal; w.moved = true; }
        self.check = asks.map(|asks| Check { work: id, asks, weak: false, zoom: 1.0, top: 1.0, known: vec![], joins: vec![], of: vec![], run: None, done: false });
        self.dirty = true;
    }
    /// Another look for everything.
    pub fn look_as(&mut self, q: Mode) { self.set_check(None); if let Some(w) = self.work_mut() { w.scene.mode = q; w.moved = true; } }
    /// The checks by the names of their tools. A second click ends them.
    pub fn look_over_by(&mut self, id: &str) {
        let on = self.check().map(|c| c.asks);
        let mode = self.work().map(|w| w.scene.mode);
        match id {
            "zebra" => self.look_as(if mode == Some(Mode::Stripes) { Mode::Normal } else { Mode::Stripes }),
            "reflect" => self.look_as(if mode == Some(Mode::Lines) { Mode::Normal } else { Mode::Lines }),
            "bends" => self.set_check((on != Some(Asks::Bends)).then_some(Asks::Bends)),
            _ => self.set_check((on != Some(Asks::Joins)).then_some(Asks::Joins)),
        }
    }
    /// Esc ends what is looked at.
    pub fn check_escape(&mut self) -> bool { let on = self.check().is_some() || self.work().is_some_and(|w| matches!(w.scene.mode, Mode::Lines | Mode::Stripes)); if on { self.look_as(Mode::Normal); } on }
    fn check_off(&mut self) {
        let Some(c) = self.check.take() else { return };
        let t = self.t;
        let Some(w) = self.works.iter_mut().find(|w| w.id == c.work) else { return };
        for b in 0..w.shown.len().min(w.scene.items.len()) {
            let mesh = w.shown[b].seen.mesh.clone();
            let i = &mut w.scene.items[b];
            if i.mode == Mode::Values { i.mode = Mode::Normal; i.bent = None; }
            if i.mesh.id != mesh.id { i.set_mesh(mesh); }
        }
        w.paint(t, true);
        w.moved = true;
        self.dirty = true;
    }
    /// Works out what is not known yet, and puts the colours onto the stage.
    pub fn joins_tick(&mut self) {
        // a page of its own takes the stage, and another part has not been asked about
        if self.check.is_some() && (self.check().is_none() || self.test().is_some() || self.page().is_some() || self.paper().is_some() || self.prints().is_some() || self.laid().is_some() || self.work().is_some_and(|w| w.scene.mode != Mode::Normal || w.sketch.is_some())) { self.check_off(); return; }
        let t = self.t;
        let ready = self.work().is_some_and(|w| w.have == w.no && !w.quick && !w.pale) && !self.worker.building();
        let (Some(c), Some(w)) = (self.check.as_mut(), self.here.and_then(|id| self.works.iter_mut().find(|w| w.id == id))) else { return };
        let of: Vec<u64> = w.shown.iter().filter(|s| !w.part.look(s.solid.id).hide).map(|s| s.seen.mesh.id).collect();
        if ready && of != c.of && c.run.is_none() {
            c.run = Some(of.clone());
            c.done = false;
            let (work, asks) = (c.work, c.asks);
            let have: Vec<u64> = c.known.iter().map(|k| k.from).collect();
            let all: Vec<(u64, Body, Vec<Vec<Vec3>>)> = w.shown.iter().filter(|s| of.contains(&s.seen.mesh.id)).map(|s| (s.seen.mesh.id, s.solid.body.clone(), s.seen.mesh.edges.iter().map(|e| e.pts.clone()).collect())).collect();
            self.worker.quiet(move || {
                let (mut new, mut joins) = (vec![], vec![]);
                if asks == Asks::Bends { new = all.iter().filter(|a| !have.contains(&a.0)).filter_map(|a| known(a.0, &a.1)).collect(); } else { joins = measured(all.into_iter().map(|a| (a.1, a.2)).collect()); }
                move |a: &mut App| {
                    let Some(c) = a.check.as_mut().filter(|c| c.work == work && c.asks == asks) else { return };
                    c.known.retain(|k| of.contains(&k.from));
                    c.known.append(&mut { new });
                    (c.joins, c.of, c.run, c.done) = (joins, of, None, true);
                    a.dirty = true;
                }
            });
        }
        if c.asks != Asks::Bends { return; }
        let k = usize::from(c.weak);
        let most = c.known.iter().map(|x| x.usual[k]).fold(0.0, f64::max);
        c.top = if most > 1e-9 { most / c.zoom } else { 1.0 };
        let mut again = false;
        for b in 0..w.shown.len().min(w.scene.items.len()) {
            let own = w.shown[b].seen.mesh.clone();
            let d = c.known.iter().find(|x| x.from == own.id);
            let mesh = d.map_or(own, |d| d.mesh.clone());
            let i = &mut w.scene.items[b];
            if i.mesh.id != mesh.id { i.set_mesh(mesh); again = true; }
            let to = if d.is_some() { (Mode::Values, 0.0, -c.top as f32, c.top as f32) } else { (Mode::Normal, 0.0, 0.0, 1.0) };
            if i.bent.as_ref().map(|b| b.id) != d.map(|d| d.bent[k].id) || (i.mode, i.swell, i.low, i.top) != to { i.bent = d.map(|d| d.bent[k].clone()); (i.mode, i.swell, i.low, i.top) = to; w.moved = true; self.dirty = true; }
        }
        if again { w.paint(t, true); }
    }
    pub fn check_busy(&self) -> bool { self.check().is_some_and(|c| !c.done) }
}

/// The worst of the joins that are meant to be smooth: gap in mm, angle in degrees, jump of the bend, each with its place.
pub fn worst(l: &[Join]) -> Option<[(f64, Vec3); 3]> {
    let mut out: Option<[(f64, Vec3); 3]> = None;
    for s in l.iter().map(|j| &j.seam).filter(|s| s.angle.to_degrees() < CORNER) {
        let own = [s.gap, s.angle.to_degrees(), s.jump];
        let o = out.get_or_insert([0, 1, 2].map(|k| (own[k], s.at[k])));
        for k in 0..3 { if own[k] > o[k].0 { o[k] = (own[k], s.at[k]); } }
    }
    out
}

thread_local! { static LAST: RefCell<Option<(Vec<u64>, Vec<Edge>, Option<Seam>)>> = const { RefCell::new(None) }; }
impl Work {
    /// How the two sides of an edge meet, or two edges of different surfaces. An open edge meets the one of another surface that lies beside it.
    pub fn seam_at(&self, l: &[&Sel]) -> Option<Seam> {
        let edges: Vec<Edge> = l.iter().filter_map(|s| if let Sel::Edge(e) = s { Some(*e) } else { None }).collect();
        if edges.is_empty() || edges.len() != l.len() || edges.len() > 2 { return None; }
        let of: Vec<u64> = self.shown.iter().map(|s| s.seen.mesh.id).collect();
        if let Some(r) = LAST.with_borrow(|c| c.as_ref().filter(|c| c.0 == of && c.1 == edges).map(|c| c.2.clone())) { return r; }
        let at: Vec<(usize, usize)> = edges.iter().filter_map(|e| self.find_edge(e)).collect();
        let r = match at[..] {
            [(b, i)] if self.shown[b].is_rim(i) => across(&sides(self.shown.iter().map(|s| (s.solid.body.clone(), s.seen.mesh.edges.iter().map(|e| e.pts.clone()).collect())).collect()), b, i),
            [(b, i)] => Occt.seam(&self.shown[b].solid.body, i).ok(),
            [(a, i), (b, j)] if self.shown[a].is_rim(i) && self.shown[b].is_rim(j) => Occt.between(&self.shown[a].solid.body, i, &self.shown[b].solid.body, &[j]).ok(),
            _ => None,
        };
        LAST.set(Some((of, edges, r.clone())));
        r
    }
}
