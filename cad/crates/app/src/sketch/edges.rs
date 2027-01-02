//! Projects the part and other sketches into the open one. What is taken follows when that changes.
use ecad_say::{Said, say};
use super::flat::Flat;
use super::{Thing, Tone};
use crate::app::App;
use crate::work::{Sel, Work};
use app_doc::app_sketch::{EntityId, Piece, Point2, PointId};
use app_doc::names::{Edge, Face};
use app_doc::steps::{Cast, Pick, Source};
use app_engine::ties::{Cuts, Shadow, of_edge, of_line, of_rim, of_way, take};
use app_engine::Solid;
use app_ui::geom::Pt;
use kern_math::Frame;
use kern_script::kernel::{Cancel, Ctx};
use rayon::prelude::*;

/// Something that can be projected, as it lies on the paper: one line or curve, or both sides of a wall.
#[derive(Clone, Debug)]
pub struct Seen { pub lines: Vec<(Piece, Source)>, /** How far above the paper it lies. */ high: f64, /** Its body, or the step of its sketch. */ of: Of, /** Its flat faces on both sides that lie like the paper. */ level: [Option<usize>; 2], /** All faces that have this line as their border. */ faces: Vec<Face> }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Of { Body(usize), Sketch(u32), Cut(usize), /** A body of a part beside this one, with the step of that. */ Near(u32, usize) }
#[derive(Default)]
pub struct Edges { pub all: Vec<Seen>, /** It takes what the sketch cuts through. */ pub cut: bool, /** What a click would take. */ pub hot: Vec<usize>, /** The parts beside this one whose edges are here too. Large ones only come when the pointer gets there. */ had: Vec<u32> }

/// All lines a body throws onto the paper, as it stands in the numbers of the drawing `f`. Its faces get their names from `name`.
fn thrown(q: &Solid, f: &Frame, of: Of, name: &(dyn Fn(&Face) -> Face + Sync)) -> Vec<Seen> {
    let mut all = vec![];
    let mut put = |x: Option<Shadow>, of: Of, level: [Option<usize>; 2], faces: Vec<Face>| if let Some((lines, high)) = x { all.push(Seen { lines, high, of, level, faces }); };
    let (Ok(edges), Ok(faces)) = (q.body.edges(), q.body.faces()) else { return all };
    let level = |i: usize| matches!(faces.get(i).map(|f| f.kind), Some(kern_script::kernel::FaceKind::Flat { normal }) if normal.cross(f.z()).norm() < 1e-9).then_some(i);
    // where many walls cross this takes a while
    let shadows: Vec<_> = (0..edges.len()).into_par_iter().map(|i| { let Some(Pick::Edge(e)) = app_engine::pick_edge(q, i) else { return None }; let e = Edge::new(name(&e.a), name(&e.b), e.near); Some((e, of_edge(q, i, e, f).ok()??)) }).collect();
    for (x, e) in shadows.into_iter().zip(edges) { if let Some((name, x)) = x { put(Some(x), of, e.faces.map(level), vec![name.a, name.b]); } }
    let rims: Vec<_> = q.faces.par_iter().enumerate().map(|(i, g)| of_rim(q, i, name(g), f).ok().flatten()).collect();
    for (x, g) in rims.into_iter().zip(q.faces.iter()) { put(x, of, [None; 2], vec![name(g)]); }
    // both sides of a round wall are taken on their own
    all = all.into_iter().flat_map(|x| if matches!(x.lines.first(), Some((_, Source::Cast(Cast::Rim(_))))) { x.lines.iter().map(|l| Seen { lines: vec![l.clone()], ..x.clone() }).collect() } else { vec![x] }).collect();
    all
}

impl Seen {
    fn ends(&self) -> [Point2; 2] { match (self.lines.first(), self.lines.last()) { (Some(a), Some(b)) => [a.0.start(), b.0.end()], _ => [Point2::ZERO; 2] } }
    fn off(&self, p: Point2) -> f64 { self.lines.iter().map(|l| l.0.distance(p)).fold(f64::INFINITY, f64::min) }
    fn round(&self) -> bool { let [a, b] = self.ends(); a.dist(b) < 1e-6 }
    /// It lies exactly where the other one does.
    fn same(&self, o: &Self) -> bool {
        let ([p, q], [u, v]) = (self.ends(), o.ends());
        let mid = |s: &Self| { let l = s.lines.len(); if l % 2 == 0 { s.lines[l / 2].0.start() } else { s.lines[l / 2].0.at(0.5).0 } };
        // all the way round there is no first place that both would have to share
        if let ([(a, _)], [(b, _)]) = (&self.lines[..], &o.lines[..]) && self.round() && o.round() { return (0..7).all(|i| { let t = i as f64 / 7.0; a.distance(b.at(t).0) < 1e-6 && b.distance(a.at(t).0) < 1e-6 }); }
        !self.lines.is_empty() && !o.lines.is_empty() && self.lines.len() == o.lines.len() && (p.dist(u) < 1e-6 && q.dist(v) < 1e-6 || p.dist(v) < 1e-6 && q.dist(u) < 1e-6) && mid(self).dist(mid(o)) < 1e-6
    }
}

impl App {
    /// What is picked lets go of what it was projected from: it stays where it is, and can be moved by hand again.
    pub fn untie(&mut self) {
        let Some(s) = self.session_mut() else { return };
        let ids: Vec<EntityId> = s.sel.iter().filter_map(Thing::ent).collect();
        let mut sk = s.base().clone();
        s.ties.retain(|t| !ids.iter().any(|e| e.number() == t.0));
        let points = |e: EntityId| -> Vec<PointId> { sk.entity(e).map_or_else(Vec::new, |w| w.points().collect()) };
        // a corner that another edge still holds stays with that one
        let held: Vec<PointId> = s.ties.iter().flat_map(|t| points(EntityId::new(t.0))).collect();
        let free: Vec<PointId> = ids.iter().flat_map(|e| points(*e)).filter(|p| !held.contains(p)).collect();
        for p in free { sk.set_fixed(p, false); }
        self.commit(sk, true);
        self.tell(say!("It can be moved now, and the part leaves it where it is"), App::undo_act());
    }
}

impl Edges {
    /// Everything that lies there before the open sketch.
    pub fn new(a: &App) -> Self {
        let mut all: Vec<Seen> = vec![];
        let (Some(w), Some(s)) = (a.work(), a.session()) else { return Self::default() };
        let Some(built) = w.built.as_ref() else { return Self::default() };
        if a.habits.cut {
            for (b, q) in built.step(s.step).iter().flat_map(|d| d.bodies.iter().enumerate()) {
                let Ok(cuts) = Cuts::new(&Ctx::new(0, Cancel::default()), q, &s.frame) else { continue };
                all.extend(cuts.seen(&q.faces, &s.frame).into_iter().map(|(i, (lines, high))| Seen { lines, high, of: Of::Cut(b), level: [None; 2], faces: vec![q.faces[i]] }));
            }
            return Self { all, cut: true, ..Self::default() }.with_near(w, &s.frame);
        }
        for (b, q) in built.step(s.step).iter().flat_map(|d| d.bodies.iter().enumerate()) {
            all.extend(thrown(q, &s.frame, Of::Body(b), &|x| *x));
        }
        // of edges that lie on top of each other the one nearest to the paper counts
        all.sort_by(|a, b| a.high.abs().total_cmp(&b.high.abs()));
        let mut own: Vec<Seen> = vec![];
        let mut add = |e: Seen| if let Some(o) = own.iter_mut().find(|o| o.same(&e)) { o.faces.extend(e.faces); } else { own.push(e); };
        for e in all { add(e); }
        // other sketches come last: where the part has the same line, that one is followed
        let here = w.part.index(s.step);
        for id in w.sketches().into_iter().filter(|id| w.part.index(*id) < here) {
            let Some(q) = built.flats.get(&id) else { continue };
            for d in q.plan.sketch.entities() {
                let Some(g) = q.plan.sketch.piece(d.id).filter(|_| !d.help) else { continue };
                if let Some((lines, high)) = of_line(id, d.id.number(), &g, &q.frame, &s.frame) { add(Seen { lines, high, of: Of::Sketch(id), level: [None; 2], faces: vec![] }); }
            }
        }
        for (id, way) in w.bows().into_iter().filter(|q| w.part.index(q.0) < here) {
            if let Some((lines, high)) = of_way(id, way, &s.frame) { add(Seen { lines, high, of: Of::Sketch(id), level: [None; 2], faces: vec![] }); }
        }
        Self { all: own, ..Self::default() }.with_near(w, &s.frame)
    }
    /// The parts beside this one, those with few edges at once.
    fn with_near(mut self, w: &Work, f: &Frame) -> Self {
        let (mut ids, mut sum): (Vec<u32>, usize) = (vec![], 0);
        for (_, n, b) in w.near_items() { sum += b.shown.seen.mesh.edges.len(); if sum > 2500 { break; } if !ids.contains(&n.id) { ids.push(n.id); } }
        for id in ids { self.add_near(w, f, id); }
        self
    }
    fn add_near(&mut self, w: &Work, f: &Frame, id: u32) {
        if self.had.contains(&id) { return; }
        self.had.push(id);
        let mut all = vec![];
        for (k, (_, n, b)) in w.near_items().filter(|q| q.1.id == id).enumerate() {
            // it is looked at where it was made, and the paper comes there
            let Some(g) = n.sees(f) else { continue };
            let q = &b.shown.solid;
            if self.cut {
                let Ok(cuts) = Cuts::new(&Ctx::new(0, Cancel::default()), q, &g) else { continue };
                let names: Vec<Face> = q.faces.iter().map(|x| n.face(x)).collect();
                all.extend(cuts.seen(&names, &g).into_iter().map(|(i, (lines, high))| Seen { lines, high, of: Of::Near(id, k), level: [None; 2], faces: vec![names[i]] }));
            } else {
                let mut l = thrown(q, &g, Of::Near(id, k), &|x| n.face(x));
                for s in &mut l { for (_, from) in &mut s.lines { if let Source::Edge(e) | Source::Cast(Cast::Bit((e, _))) = from { e.near = n.point(e.near); } } }
                all.extend(l);
            }
        }
        all.sort_by(|a, b| a.high.abs().total_cmp(&b.high.abs()));
        for e in all { if let Some(o) = self.all.iter_mut().find(|o| o.same(&e)) { if matches!(o.of, Of::Near(..)) { o.faces.extend(e.faces); } } else { self.all.push(e); } }
    }

    /// The whole outline that a line belongs to: everything that runs on from it around the same flat face, or in the same sketch.
    fn around(&self, i: usize) -> Vec<usize> {
        let e = &self.all[i];
        if e.round() { return vec![i]; }
        let face = e.level.into_iter().flatten().next();
        if face.is_none() && matches!(e.of, Of::Body(_) | Of::Near(..)) { return vec![i]; }
        let of: Vec<usize> = (0..self.all.len()).filter(|k| self.all[*k].of == e.of && (face.is_none() || self.all[*k].level.contains(&face))).collect();
        let (mut out, mut at) = (vec![i], 0);
        while let Some(now) = out.get(at).copied() {
            for p in self.all[now].ends() { for k in &of { if !out.contains(k) && self.all[*k].ends().iter().any(|q| q.dist(p) < 1e-6) { out.push(*k); } } }
            at += 1;
        }
        out
    }

    pub fn moved(&mut self, a: &mut App, f: &Flat, p: Pt) {
        let at = f.mm(p);
        if let (Some(w), Some(s)) = (a.work(), a.session()) && w.within.is_some() && let Some(id) = w.under_near(p, true).and_then(|u| match u.what { Sel::Face(f) => Some(f.step), Sel::Edge(e) => Some(e.a.step), _ => None }) { self.add_near(w, &s.frame, id); }
        let near = self.all.iter().enumerate().map(|(i, e)| (i, e.off(at) / f.u)).filter(|q| q.1 < 10.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|q| q.0);
        let Some(w) = a.work() else { return };
        // away from all lines it is the face that is meant, with everything around it
        let face = if near.is_none() { w.under_any(p, false, false).and_then(|u| if let Sel::Face(f) = u.what { Some(f) } else { None }) } else { None };
        self.hot = match (near, &face) {
            (Some(i), _) => if a.habits.whole { self.around(i) } else { vec![i] },
            (None, Some(f)) => (0..self.all.len()).filter(|i| self.all[*i].faces.contains(f)).collect(),
            _ => vec![],
        };
        let name = |id: u32| w.beside_name(id).or_else(|| w.part.step(id).map(|s| s.name.clone())).map(Said::name).unwrap_or_default();
        let say = match (near.map(|i| &self.all[i]), face) {
            (Some(e), _) => match (e.of, e.faces.iter().take(2).map(|f| f.step).max_by_key(|s| w.part.index(*s))) { (Of::Sketch(id), _) if w.part.step(id).is_some_and(|s| s.sketch().is_none()) => name(id), (Of::Sketch(id), _) => say!("Line of {}", name(id)), (Of::Cut(_), Some(s)) => say!("Cut through {}", name(s)), (_, Some(s)) => say!("Edge of {}", name(s)), _ => Said::default() },
            (None, Some(f)) if !self.hot.is_empty() => say!("Face of {}", name(f.step)),
            _ => Said::default(),
        };
        if let Some(s) = a.session_mut() { s.say(say, Tone::Plain); }
    }

    /// Projects what is under the pointer.
    pub fn up(&mut self, a: &mut App) {
        if self.hot.is_empty() { return; }
        if let Some(why) = a.work().and_then(|w| self.hot.iter().find_map(|i| w.refused(&Sel::Face(*self.all[*i].faces.first()?)))) { a.tell(&why, None); return; }
        let Some(s) = a.session_mut() else { return };
        let (mut sk, mut ties, help, mut n) = (s.base().clone(), s.ties.clone(), s.help, 0);
        for i in &self.hot {
            let mut new = false;
            for (g, from) in &self.all[*i].lines {
                // a helper line can still become a real one
                if let Some(t) = ties.iter().find(|t| t.1 == *from) && let Some(d) = sk.drawn(EntityId::new(t.0)).cloned() { if d.help && !help { sk.set_help(d.id, false); new = true; } continue; }
                match take(&mut sk, g, help) { Ok(id) => { ties.push((id.number(), from.clone())); new = true; } Err(r) => { a.tell(&r.why, None); return; } }
            }
            n += usize::from(new);
        }
        if n == 0 { a.tell(say!("This is in the sketch already"), None); return; }
        s.ties = ties;
        a.commit(sk, true);
        a.tell(if n == 1 { say!("Projected. It follows when that changes.") } else { say!("{n} lines projected. They follow when that changes.") }, App::undo_act());
    }
}
