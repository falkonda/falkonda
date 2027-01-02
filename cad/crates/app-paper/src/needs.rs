//! What a workshop has to know to make a part, and what of it no size on the sheet tells yet.
//!
//! Along each of the three directions of a part every flat face, hole and centre has its place. Sizes tie those places together, and so
//! do things that need no size: a hole and its floor by the note at the hole, both sides of a part that is the same left and right. What
//! is not tied to the rest is missing.

use crate::features::{Features, SAME, fold};
use crate::figure::Shape;
use crate::known::{NONE, Solid};
use crate::once::{Kind, Of};
use crate::refs::Ref;
use crate::sheet::{Sheet, SizeId, ViewId};
use crate::size::{Along, Measure};
use crate::solid::{Bend, Curve, Sits};
use crate::solids::{Lay, Solids};
use crate::space::Look;
use crate::stand::Stand;
use crate::told::hole_of;
use ecad_say::{Said, say};
use kern_math::{Vec2, Vec3};

/// Something the workshop would have to ask about.
#[derive(Clone, Debug, PartialEq)]
pub struct Lack {
    /// `Pocket depth is missing`
    pub name: Said,
    /// `Nobody can tell how deep to mill`
    pub why: Said,
    /// What of the part it is about.
    pub on: Vec<Ref>,
    /// A size that would tell it, with the view it belongs in and the words before it. [`Sheet::cure`] adds it.
    pub fix: Option<(ViewId, Measure, String)>,
    /// What no view looks straight at yet. [`Sheet::cure_all`] adds one that does.
    pub onto: Option<Ref>,
}

/// What a view shows of every face: how long the lines are, with hidden ones counting little.
struct Eye { id: ViewId, look: Look, faces: Vec<Vec<f64>> }

impl Eye {
    fn new(all: &Solids, s: &Stand) -> Self {
        let mut faces: Vec<Vec<f64>> = all.all.iter().map(|s| vec![0.0; s.faces.len()]).collect();
        for i in &s.flat.lines {
            // of one that is cut off only what is left counts
            let l = (if s.clipped() { s.lay(&i.trace).iter().map(|t| t.len()).sum::<f64>() / s.scale() } else { i.trace.len() }) * match i.kind { Kind::Visible => 1.0, Kind::Hidden => 0.15, Kind::Thin => 0.0 };
            let mut add = |b: u32, f: u32| if let Some(x) = faces.get_mut(b as usize).and_then(|v| v.get_mut(f as usize)) { *x += l; };
            for o in &i.of { match *o { Of::Outline { body, face } | Of::Cut { body, face } => add(body, face), Of::Edge { body, edge } => { let [f, g] = all.all[body as usize].edges[edge as usize].faces; add(body, f); if g != f { add(body, g); } } } }
        }
        Self { id: s.id, look: s.look, faces }
    }
    fn along(&self, d: Vec3) -> bool { d.cross(self.look.to).norm() < 1e-6 }
    fn across(&self, d: Vec3) -> bool { d.dot(self.look.to).abs() < 1e-6 }
    /// How a direction lies on the paper, if it does so level or upright.
    fn way(&self, d: Vec3) -> Option<Along> { if d.cross(self.look.right).norm() < 1e-6 { Some(Along::Across) } else if d.cross(self.look.up).norm() < 1e-6 { Some(Along::Up) } else { None } }
}

/// The directions a part is built along: those of space if it has faces or holes along them, else its own.
pub(crate) fn axes(s: &Solid, f: &Features) -> [Vec3; 3] {
    let mut l: Vec<(Vec3, f64)> = vec![];
    let mut add = |d: Vec3, a: f64| { let d = crate::features::plain_axis(Vec3::ZERO, d).1; match l.iter_mut().find(|x| x.0.cross(d).norm() < 1e-6) { Some(x) => x.1 += a, None => l.push((d, a)) } };
    for k in &s.faces { match k.sits { Sits::Plane { n, .. } => add(n, k.area), Sits::Cylinder { axis, .. } | Sits::Cone { axis, .. } | Sits::Torus { axis, .. } => add(axis, k.area), _ => {} } }
    let world = [Vec3::X, Vec3::Y, Vec3::Z];
    let all: f64 = l.iter().map(|x| x.1).sum();
    let own: f64 = l.iter().filter(|x| world.iter().any(|w| w.cross(x.0).norm() < 1e-6)).map(|x| x.1).sum();
    let turned = f.turned.map(|t| t.1);
    if turned.is_none_or(|t| world.iter().any(|w| w.cross(t).norm() < 1e-6)) && (own >= 0.3 * all || l.is_empty()) { return world; }
    l.sort_by(|a, b| b.1.total_cmp(&a.1));
    let z = turned.unwrap_or(l[0].0);
    let x = l.iter().map(|x| x.0).find(|d| d.dot(z).abs() < 1e-6).or_else(|| z.any_perp()).unwrap_or(Vec3::X);
    [x, z.cross(x), z]
}

/// All places along one direction that have to be known, and which of them are tied together.
struct Rail { e: Vec3, mid: Option<f64>, x: Vec<f64>, up: Vec<usize>, tol: f64 }

impl Rail {
    /// On a part that is the same on both sides only the way to the middle counts.
    fn key(&self, x: f64) -> f64 { self.mid.map_or(x, |m| (x - m).abs()) }
    fn node(&mut self, x: f64) -> usize {
        let k = self.key(x);
        match self.x.iter().position(|y| (y - k).abs() <= self.tol) { Some(i) => i, None => { self.x.push(k); self.up.push(self.x.len() - 1); self.x.len() - 1 } }
    }
    fn there(&self, x: f64) -> bool { let k = self.key(x); self.x.iter().any(|y| (y - k).abs() <= self.tol) }
    fn root(&self, mut i: usize) -> usize { while self.up[i] != i { i = self.up[i]; } i }
    fn tied(&mut self, a: f64, b: f64) -> bool {
        let (i, j) = (self.node(a), self.node(b));
        // a size from one side to the other of an even part ties both to the middle
        let j = if i == j && self.mid.is_some() && (a - b).abs() > self.tol { self.node(self.mid.unwrap_or(0.0)) } else { j };
        self.root(i) == self.root(j)
    }
    fn tie(&mut self, a: f64, b: f64) {
        let (i, j) = (self.node(a), self.node(b));
        let j = if i == j && self.mid.is_some() && (a - b).abs() > self.tol { self.node(self.mid.unwrap_or(0.0)) } else { j };
        let (i, j) = (self.root(i), self.root(j));
        if i != j { self.up[i.max(j)] = i.min(j); }
    }
}

/// A place along a direction, with the thing that is there.
#[derive(Clone, Copy)]
struct At { x: f64, r: Ref, /** A face to judge by where it is seen best. */ face: usize, /** What is round is only seen along its axis. */ axis: Option<Vec3>, what: What }
#[derive(Clone, Copy, PartialEq)]
enum What { Face, Hole, Ring, Slot, Boss, Edge }

struct Want { a: At, b: At, name: Said, why: Said, before: String, times: usize }

impl Sheet {
    /// Everything the sheet does not tell yet and the workshop has to know, the most important first.
    pub fn missing(&self, all: &Solids) -> Vec<Lack> { self.missing_beside(all, &[]) }
    /// The same for a sheet that is one of several: what the others tell about the parts of an assembly need not be on this one.
    pub fn missing_beside(&self, all: &Solids, others: &[&Sheet]) -> Vec<Lack> {
        if self.list > 0 { return vec![]; }
        let stands = self.stands(all);
        let eyes: Vec<Eye> = stands.iter().filter(|s| s.round.is_none() && s.lay == Lay::Whole).flat_map(|s| if s.parts.is_empty() { std::slice::from_ref(s) } else { &s.parts[..] }).map(|s| Eye::new(all, s)).collect();
        let marks = vec![vec![]; stands.len()];
        let (ready, _) = self.readies(all, &stands, &marks);
        // sizes along a direction, from one place to another
        let mut spans: Vec<(Vec3, f64, f64, usize)> = vec![];
        let mut flat: Vec<(Vec3, f64, f64, usize)> = vec![];
        for r in &ready {
            let (Shape::Straight { d, a, b }, Some(s), Some(q)) = (&r.shape, stands.iter().find(|s| s.id == r.view), self.get(r.id)) else { continue };
            if !matches!(q.what, Measure::Distance { .. }) { continue; }
            let v = Vec2::new(d.x, -d.y);
            let x = |e: &crate::figure::End| s.fold.back(*d * e.x + d.perp() * e.lo).dot(v);
            let times = q.before.trim().trim_end_matches('×').trim().parse().unwrap_or(1);
            (if s.lay == Lay::Flat { &mut flat } else { &mut spans }).push((s.look.right * v.x + s.look.up * v.y, x(a), x(b), times));
        }
        for q in &self.sizes {
            if let Measure::Coordinate { of, zero, along } = &q.what && let (Some(s), Some(f), Some(z)) = (stands.iter().find(|s| s.id == q.view), all.find(of), all.find(zero)) {
                let e = if *along == Along::Up { s.look.up } else { s.look.right };
                spans.push((e, all.middle(f).dot(e), all.middle(z).dot(e), 1));
            }
        }
        let (told, more) = self.table_tells(all, &stands);
        spans.extend(more);
        let mut out = vec![];
        // a sheet with nothing but the blank tells how large that is; the part stands on another one
        let bare = !stands.is_empty() && stands.iter().all(|s| s.lay == Lay::Flat);
        if bare {} else if all.len() == 1 { self.of_part(all, &eyes, &spans, &told, &mut out); } else {
            // where everything is pulled apart nobody looks for the size of the whole
            if !eyes.is_empty() || self.views.is_empty() { self.of_whole(all, &eyes, &spans, false, &mut out); }
            self.unseen(all, &stands, others, &mut out);
        }
        if let Some(l) = self.of_blank(all, &stands, &flat) { out.extend(l); }
        // what is cut off in a view can not be told there
        let cut: Vec<ViewId> = stands.iter().filter(|s| s.clipped() || !s.parts.is_empty()).map(|s| s.id).collect();
        if !cut.is_empty() { for l in &mut out { if let Some((v, m, _)) = &mut l.fix && cut.contains(v) && !self.can(all, *v, m) { match stands.iter().find(|s| s.id != *v && s.round.is_none() && self.can(all, s.id, m)) { Some(s) => *v = s.id, None => l.fix = None } } } }
        out
    }

    /// Adds the size that a lack asks for.
    pub fn cure(&mut self, lack: &Lack) -> Option<SizeId> {
        let (view, what, before) = lack.fix.clone()?;
        let id = self.measure(view, what);
        if let Some(s) = self.get_mut(id) { s.before = before; }
        Some(id)
    }
    /// Adds what is missing, or only the one of these: sizes, and where no view can have them the view too. Gives the last size or view.
    pub fn cure_all(&mut self, all: &Solids, one: Option<&Lack>) -> Option<Result<SizeId, ViewId>> {
        let mut last = None;
        let add = |s: &mut Sheet, l: &Lack| -> Option<ViewId> {
            let onto = l.onto?;
            let from: Vec<ViewId> = s.views.iter().filter(|v| matches!(v.what, crate::sheet::What::From(_))).map(|v| v.id).collect();
            // from where it is seen as a line, so that one view is enough
            let tries = from.iter().filter_map(|v| { let mut t = s.clone(); let (l, room) = t.straight(all, *v, &onto, true).ok()?; Some(((l.len(), !room), t, *l.last()?)) });
            let (_, t, v) = tries.min_by_key(|t| t.0)?;
            *s = t;
            Some(v)
        };
        match one {
            Some(l) if l.fix.is_some() => last = self.cure(l).map(Ok),
            Some(l) => { let v = add(self, l)?; last = Some(Err(v)); for l in self.missing(all) { if l.fix.as_ref().is_some_and(|f| f.0 == v) { self.cure(&l); } } }
            None => for _ in 0..6 {
                let l = self.missing(all);
                let mut n = l.iter().filter_map(|l| self.cure(l)).map(|i| last = Some(Ok(i))).count();
                if let Some(v) = l.iter().find(|l| l.onto.is_some()).and_then(|l| add(self, l)) { last = Some(Err(v)); n += 1; }
                if n == 0 { break; }
            }
        }
        last
    }

    fn of_part(&self, all: &Solids, eyes: &[Eye], spans: &[(Vec3, f64, f64, usize)], listed: &[(usize, usize)], out: &mut Vec<Lack>) {
        let (s, f) = (&all.all[0], all.features(0));
        if s.bounds.is_empty() { return; }
        let size = s.bounds.size().norm();
        let axes = axes(s, f);
        let even = crate::features::even(s, size, axes);
        let mut later = vec![];
        for (i, e) in axes.into_iter().enumerate() {
            // everything of a part from a lathe lies on its axis, so only the way along it counts
            if let Some((o, d)) = f.turned && d.cross(e).norm() > 1e-6 { self.beside_axis(all, eyes, spans, e, o, d, &mut later); continue; }
            along(all, eyes, spans, e, i, even[i], out);
        }
        out.extend(later);
        on_slants(all, eyes, spans, axes, out);
        self.of_shapes(all, eyes, listed, out);
    }

    /// Holes of a turned part that do not lie on its axis are told from the axis.
    fn beside_axis(&self, all: &Solids, eyes: &[Eye], spans: &[(Vec3, f64, f64, usize)], e: Vec3, o: Vec3, d: Vec3, out: &mut Vec<Lack>) {
        let (s, f) = (&all.all[0], all.features(0));
        for (h, hole) in f.holes.iter().enumerate() {
            let x = (hole.o - o).dot(e);
            if hole.axis.cross(d).norm() > 1e-6 || x.abs() < 1e-4 || f.rings.iter().any(|r| r.holes.contains(&h)) { continue; }
            if spans.iter().any(|p| p.0.cross(e).norm() < 1e-6 && ((p.1 - p.2).abs() - x.abs()).abs() < 1e-4) { continue; }
            let Some(eye) = eyes.iter().find(|v| v.along(d) && v.way(e).is_some()) else { continue };
            let face = |w: usize| { let i = f.walls[w].faces[0] as usize; Ref::face(s.id, s.faces[i].id, s.faces[i].mid) };
            let Some(w) = f.shafts.iter().flat_map(|k| k.walls.iter()).find(|w| f.walls[**w].full()) else { continue };
            let (a, b) = (face(*w), face(hole.steps[0].wall));
            out.push(Lack { onto: None, name: say!("The place of a hole is missing"), why: say!("It could sit anywhere"), on: vec![b], fix: Some((eye.id, Measure::Distance { a, b, along: eye.way(e).unwrap_or_default() }, String::new())) });
        }
    }

    /// Diameters, notes at holes, circles of holes, rounds and edges that were cut off.
    fn of_shapes(&self, all: &Solids, eyes: &[Eye], listed: &[(usize, usize)], out: &mut Vec<Lack>) {
        let (s, f) = (&all.all[0], all.features(0));
        let find = |r: &Ref| all.find(r);
        let wall = |r: &Ref| match find(r)? { crate::refs::Found::Face(_, i) => f.of.get(i).copied().filter(|w| *w != NONE), crate::refs::Found::Edge(_, e) => s.edges[e].faces.iter().find_map(|i| f.of.get(*i as usize).copied().filter(|w| *w != NONE)), _ => None }.map(|w| w as usize);
        let face = |w: usize| { let i = f.walls[w].faces[0] as usize; Ref::face(s.id, s.faces[i].id, s.faces[i].mid) };
        let shown = |v: &Eye, w: usize| f.walls[w].faces.iter().map(|i| v.faces[0][*i as usize]).sum::<f64>();
        let best = |w: usize, fits: &dyn Fn(&Eye) -> bool| eyes.iter().filter(|v| fits(v) && shown(v, w) > 0.0).max_by(|a, b| shown(a, w).total_cmp(&shown(b, w)));
        let mut lack = |name: Said, why: Said, on: Ref, fix: Option<(ViewId, Measure)>| out.push(Lack { onto: None, name, why, on: vec![on], fix: fix.map(|(v, m)| (v, m, String::new())) });

        // the holes, equal ones together
        let told: Vec<usize> = self.sizes.iter().filter_map(|q| if let Measure::Hole { of } = &q.what { Some((find(of).and_then(|r| hole_of(all, r))?.1, q.all)) } else { None }).flat_map(|(h, many)| (0..f.holes.len()).filter(move |j| *j == h || many && f.alike(h, *j))).collect();
        let wide: Vec<f64> = self.sizes.iter().filter_map(|q| if let Measure::Diameter { of } = &q.what { all.round(find(of)?).map(|r| r.2) } else { None }).collect();
        let mut done: Vec<usize> = vec![];
        for (h, hole) in f.holes.iter().enumerate() {
            if told.contains(&h) || listed.contains(&(0, h)) || done.iter().any(|j| f.alike(*j, h)) { continue; }
            // a plain one that goes through is told by its diameter alone
            if hole.through && hole.steps.len() == 1 && wide.iter().any(|r| (2.0 * r - hole.steps[0].d).abs() < SAME) { continue; }
            done.push(h);
            let w = f.core(hole).map_or(hole.steps[0].wall, |c| c.wall);
            let v = best(hole.steps[0].wall, &|v| v.along(hole.axis)).or_else(|| best(hole.steps[0].wall, &|v| v.across(hole.axis)));
            let ring = f.rings.iter().any(|r| r.holes.contains(&h));
            lack(if ring { say!("The bolt holes have no size") } else { say!("A hole has no size") }, say!("Number and size are open"), face(w), v.map(|v| (v.id, Measure::Hole { of: face(w) })));
        }
        for r in &f.rings {
            // a table that tells where each of them is says all about their circle
            if self.tables.iter().any(|t| matches!(t.what, crate::tables::Lists::Holes { each: true, .. })) && r.holes.iter().all(|h| listed.contains(&(0, *h))) { continue; }
            let on = |m: &Measure, turn: bool| match m { Measure::Circle { of } if !turn => Some(*of), Measure::Turn { of } if turn => Some(*of), _ => None }.and_then(|of| hole_of(all, find(&of)?)).is_some_and(|(_, h)| r.holes.contains(&h));
            let w = f.core(&f.holes[r.holes[0]]).map_or(f.holes[r.holes[0]].steps[0].wall, |c| c.wall);
            let v = best(w, &|v| v.along(r.axis));
            if !self.sizes.iter().any(|q| on(&q.what, false)) { lack(say!("The bolt circle has no diameter"), say!("The holes could be anywhere"), face(w), v.map(|v| (v.id, Measure::Circle { of: face(w) }))); }
            // an angle is only there to be told if no hole lies on a middle line
            let level = v.is_some_and(|v| r.holes.iter().any(|h| { let p = v.look.at(f.holes[*h].o) - v.look.at(r.o); p.x.abs().min(p.y.abs()) < 1e-4 * r.r }));
            if !level && !self.sizes.iter().any(|q| on(&q.what, true)) { lack(say!("The bolt circle has no angle"), say!("The holes could sit anywhere on their circle"), face(w), v.map(|v| (v.id, Measure::Turn { of: face(w) }))); }
        }
        // round walls that stand out
        let mut seen: Vec<(f64, Vec3, Vec3)> = vec![];
        for shaft in &f.shafts { for w in &shaft.walls {
            let k = &f.walls[*w];
            if !k.full() || f.bevels.iter().any(|b| k.faces.contains(&b.face)) { continue; }
            match k.sits {
                Sits::Cylinder { r, .. } => {
                    if seen.iter().any(|x| (x.0 - r).abs() < SAME && crate::features::coaxial((x.1, x.2), (k.o, k.axis), 1e-5)) { continue; }
                    seen.push((r, k.o, k.axis));
                    if self.sizes.iter().any(|q| matches!(&q.what, Measure::Diameter { of } if wall(of).is_some_and(|x| (f.walls[x].r(f.walls[x].lo) - r).abs() < SAME && crate::features::coaxial((f.walls[x].o, f.walls[x].axis), (k.o, k.axis), 1e-5)))) { continue; }
                    let v = best(*w, &|v| v.across(k.axis)).or_else(|| best(*w, &|v| v.along(k.axis)));
                    lack(say!("A diameter is missing"), say!("Nobody can tell how thick it is here"), face(*w), v.map(|v| (v.id, Measure::Diameter { of: face(*w) })));
                }
                Sits::Cone { .. } => {
                    // one with a tip needs its angle
                    if k.r(k.lo).min(k.r(k.hi)) < 1e-6 * (1.0 + k.r(k.lo).max(k.r(k.hi))) && !self.sizes.iter().any(|q| matches!(&q.what, Measure::Angle { a, b } if wall(a) == Some(*w) && wall(b) == Some(*w))) {
                        let v = eyes.iter().find(|v| v.across(k.axis));
                        lack(say!("The angle of a cone is missing"), say!("Nobody can tell how pointed it is"), face(*w), v.map(|v| (v.id, Measure::Angle { a: face(*w), b: face(*w) })));
                    }
                    // it is held by the circles at its ends, and those that no cylinder shares need a size of their own
                    for e in k.faces.iter().flat_map(|i| &s.faces[*i as usize].edges).map(|i| (*i as usize, &s.edges[*i as usize])) {
                        let Curve::Circle { r, .. } = e.1.curve else { continue };
                        if e.1.bend == Bend::Seam || e.1.faces.iter().any(|i| matches!(s.faces.get(*i as usize).map(|f| f.sits), Some(Sits::Cylinder { .. }))) { continue; }
                        if wide.iter().any(|x| (x - r).abs() < SAME) { continue; }
                        let v = eyes.iter().find(|v| v.across(k.axis)).or_else(|| eyes.iter().find(|v| v.along(k.axis)));
                        let on = Ref::edge(s.id, e.1.id, e.1.mid);
                        lack(say!("A diameter is missing"), say!("Nobody can tell how wide the cone is here"), on, v.map(|v| (v.id, Measure::Diameter { of: on })));
                    }
                }
                _ => {}
            }
        } }
        let mut rings: Vec<Lack> = vec![];
        for (w, k) in f.walls.iter().enumerate() {
            let (r, ball) = match k.sits { Sits::Sphere { r, .. } => (r, true), Sits::Torus { minor, .. } if k.full() && !f.rounds.iter().any(|r| r.wall == w && !r.touch.is_empty()) => (minor, false), _ => continue };
            // how large a ring is around
            if !ball && !self.sizes.iter().any(|q| matches!(&q.what, Measure::Distance { a, b, .. } if wall(a) == Some(w) && wall(b) == Some(w))) {
                let on = Ref { part: crate::refs::Part::Rim, ..face(w) };
                let v = eyes.iter().find(|v| v.along(k.axis)).map(|v| (v, Along::Across)).or_else(|| eyes.iter().find_map(|v| (0..3).find_map(|i| { let d = [Vec3::X, Vec3::Y, Vec3::Z][i]; (d.dot(k.axis).abs() < 1e-6).then(|| v.way(d)).flatten() }).filter(|_| v.across(k.axis)).map(|w| (v, w))));
                rings.push(Lack { onto: None, name: say!("The size of a ring is missing"), why: say!("Nobody can tell how wide it is"), on: vec![on], fix: v.map(|(v, along)| (v.id, Measure::Distance { a: on, b: on, along }, "⌀".into())) });
            }
            if self.sizes.iter().any(|q| matches!(&q.what, Measure::Diameter { of } | Measure::Radius { of } if wall(of) == Some(w))) || wide.iter().any(|x| (x - r).abs() < SAME) { continue; }
            let v = eyes.iter().find(|v| shown(v, w) > 0.0 && (ball || v.across(k.axis)));
            lack(say!("The size of a ball or a ring is missing"), say!("Nobody can tell how thick it is"), face(w), v.map(|v| (v.id, Measure::Diameter { of: face(w) })));
        }
        // rounded edges, all with the same radius together
        let radii: Vec<(f64, bool)> = self.sizes.iter().filter_map(|q| if let Measure::Radius { of } = &q.what { let w = wall(of)?; Some((all.round(find(of)?)?.2, f.walls[w].hollow)) } else { None }).collect();
        let mut had: Vec<(f64, bool)> = radii;
        for r in &f.rounds {
            if had.iter().any(|h| (h.0 - r.r).abs() < SAME && h.1 == r.hollow) || f.slots.iter().any(|s| s.walls.contains(&r.wall)) { continue; }
            // half a turn between two faces is as wide as they are apart
            let ring = matches!(f.walls[r.wall].sits, Sits::Torus { .. });
            let v = best(r.wall, &|v| if ring { v.across(f.walls[r.wall].axis) } else { v.along(f.walls[r.wall].axis) });
            // of equal ones the first that can be seen as an arc speaks for all
            if v.is_none() && f.rounds.iter().any(|o| (o.r - r.r).abs() < SAME && o.hollow == r.hollow && best(o.wall, &|v| if matches!(f.walls[o.wall].sits, Sits::Torus { .. }) { v.across(f.walls[o.wall].axis) } else { v.along(f.walls[o.wall].axis) }).is_some()) { continue; }
            had.push((r.r, r.hollow));
            lack(say!("The radius of a fillet is missing"), say!("It decides which cutter is used"), face(r.wall), v.map(|v| (v.id, Measure::Radius { of: face(r.wall) })));
        }
        let cut: Vec<(f64, f64)> = self.sizes.iter().filter_map(|q| if let Measure::Chamfer { of } = &q.what { let i = match find(of)? { crate::refs::Found::Face(_, i) => vec![i as u32], crate::refs::Found::Edge(_, e) => s.edges[e].faces.to_vec(), _ => vec![] }; f.bevels.iter().find(|b| i.iter().any(|i| *i == b.face || (f.of.get(*i as usize).is_some_and(|w| *w != NONE && f.of.get(b.face as usize) == Some(w))))).map(|b| (b.size, b.angle)) } else { None }).collect();
        let mut had = cut;
        for b in &f.bevels {
            if had.iter().any(|h| (h.0 - b.size).abs() < SAME && (h.1 - b.angle).abs() < 1e-3) { continue; }
            had.push((b.size, b.angle));
            let on = Ref::face(s.id, s.faces[b.face as usize].id, s.faces[b.face as usize].mid);
            let v = eyes.iter().filter(|v| v.across(b.axis) != matches!(s.faces[b.face as usize].sits, Sits::Plane { .. })).max_by(|a, c| a.faces[0][b.face as usize].total_cmp(&c.faces[0][b.face as usize]));
            lack(say!("A chamfer has no size"), say!("It could have any size"), on, v.map(|v| (v.id, Measure::Chamfer { of: on })));
        }
        if let Some(k) = s.faces.iter().find(|k| !k.sits.known() && !k.tris.is_empty()) { lack(say!("A face has a free shape"), say!("No size on paper can tell it. Give the shop the 3D file as well."), Ref::face(s.id, k.id, k.mid), None); }
        out.extend(rings);
    }
}

/// What is said when nothing tells how long something is along X, Y or Z.
fn no_length(i: usize, flat: bool) -> Said {
    match (i, flat) {
        (0, false) => say!("Length is missing"), (1, false) => say!("Width is missing"), (_, false) => say!("Height is missing"),
        (0, true) => say!("Length of the flat pattern is missing"), (1, true) => say!("Width of the flat pattern is missing"), (_, true) => say!("Height of the flat pattern is missing"),
    }
}

impl Sheet {
    /// How large the flat sheet is, where a view shows it.
    pub(crate) fn of_blank(&self, all: &Solids, stands: &[Stand], spans: &[(Vec3, f64, f64, usize)]) -> Option<Vec<Lack>> {
        let own = all.at(Lay::Flat);
        let eyes: Vec<Eye> = stands.iter().filter(|s| s.lay == Lay::Flat && s.round.is_none() && s.plan.is_none() && s.thick.is_some()).map(|s| Eye::new(own, s)).collect();
        if eyes.is_empty() { return None; }
        let mut out = vec![];
        self.of_whole(own, &eyes, spans, true, &mut out);
        // how thick it is stands above it
        out.retain(|l| l.fix.is_some());

        Some(out)
    }
    /// Of several bodies together only how large all of it is.
    fn of_whole(&self, all: &Solids, eyes: &[Eye], spans: &[(Vec3, f64, f64, usize)], flat: bool, out: &mut Vec<Lack>) {
        let why = || if flat { say!("Nobody can tell how large the sheet has to be") } else { say!("Nobody can tell how much room it needs") };
        let b = all.bounds();
        if b.is_empty() { return; }
        let mut round: Vec<Ref> = vec![];
        for (i, e) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
            let (lo, hi) = (-all.reach(-e), all.reach(e));
            let tol = 1e-6 * (hi - lo) + 1e-6;
            if spans.iter().any(|s| s.0.cross(e).norm() < 1e-6 && ((s.1 - s.2).abs() - (hi - lo)).abs() <= tol) { continue; }
            // something round that reaches from one end to the other is told by its diameter
            let wide = |f: &crate::known::Skin| matches!(f.sits, Sits::Cylinder { o, axis, r } if !f.hollow && axis.dot(e).abs() < 1e-6 && (o.dot(e) - r - lo).abs() <= tol && (o.dot(e) + r - hi).abs() <= tol);
            let on = all.all.iter().find_map(|s| s.faces.iter().find(|f| wide(f)).map(|f| (Ref::face(s.id, f.id, f.mid), f.sits)));
            if let Some((of, sits)) = on {
                let same = |r: &Ref| matches!(all.find(r), Some(crate::refs::Found::Face(b, i)) if all.all[b].faces[i].sits == sits) || *r == of;
                if round.iter().any(same) || self.sizes.iter().any(|q| matches!(&q.what, Measure::Diameter { of } if same(of))) { continue; }
                round.push(of);
                let axis = sits.axis().map_or(Vec3::Z, |a| a.1);
                let v = eyes.iter().find(|v| v.across(axis) && v.way(axis).is_some()).or_else(|| eyes.iter().find(|v| v.along(axis)));
                out.push(Lack { onto: None, name: if flat { say!("The diameter of the flat pattern is missing") } else { say!("The diameter is missing") }, why: why(), on: vec![of], fix: v.map(|v| (v.id, Measure::Diameter { of }, String::new())) });
                continue;
            }
            let at = |x: f64| all.all.iter().find_map(|s| s.faces.iter().find(|f| matches!(f.sits, Sits::Plane { n, o } if n.cross(e).norm() < 1e-6 && (o.dot(e) - x).abs() <= tol)).map(|f| Ref::face(s.id, f.id, f.mid)))
                // or the outermost place of something round
                .or_else(|| all.all.iter().find_map(|s| s.faces.iter().find(|f| f.sits.reach(e).is_some_and(|r| (r - x).abs() <= tol) || f.sits.reach(-e).is_some_and(|r| (r + x).abs() <= tol)).map(|f| Ref::rim(s.id, f.id, f.mid))))
                // or a corner
                .or_else(|| all.all.iter().find_map(|s| s.edges.iter().find_map(|k| [0.0, 1.0].map(|t| k.space.at(t)).into_iter().find(|p| !k.bounds.is_empty() && (p.dot(e) - x).abs() <= tol).map(|p| Ref::end(s.id, k.id, p)))));
            let (Some(a), Some(z)) = (at(lo), at(hi)) else {
                out.push(Lack { onto: None, name: no_length(i, flat), why: say!("Nobody can tell how much room it needs. Take Size and click its two ends."), on: vec![], fix: None });
                continue;
            };
            let v = eyes.iter().find(|v| v.way(e).is_some());
            out.push(Lack { onto: None, name: no_length(i, flat), why: why(), on: vec![a, z], fix: v.map(|v| (v.id, Measure::Distance { a, b: z, along: v.way(e).unwrap_or_default() }, String::new())) });
        }
    }

    /// Parts that stand in the list, but no number in a view points at them.
    fn unseen(&self, all: &Solids, stands: &[Stand], others: &[&Sheet], out: &mut Vec<Lack>) {
        if !self.parts && !others.iter().any(|s| s.parts || s.list > 0) { return; }
        let points = |s: &Sheet| s.views.iter().any(|v| v.numbers);
        // told once, on a sheet that has numbers
        if !points(self) && others.iter().any(|s| points(s)) { return; }
        // so many numbers would cover everything: they are for views that are pulled apart
        if !points(self) && !all.opens() && Self::rows(all).len() > crate::propose::NUMBERED { return; }
        let of = |s: &Sheet, l: &[Stand]| l.iter().filter(|p| s.views.get(p.no).is_some_and(|v| v.numbers)).flat_map(|p| s.spots_of(all, p)).map(|p| p.0).collect::<Vec<_>>();
        let mut told = of(self, stands);
        for s in others.iter().filter(|s| points(s)) { told.extend(of(s, &s.stands(all))); }
        let lost: Vec<(usize, u64)> = Self::rows(all).into_iter().enumerate().map(|(no, r)| (no, r.0)).filter(|r| !told.contains(&r.0)).collect();
        let many = lost.len() > 6;
        let help = match (many, self.views.iter().any(|v| v.apart), all.opens()) {
            (false, true, _) => say!("Something is in front of it. Add a view from another side with Numbers of the parts, or a section through it."),
            (false, _, true) => say!("Add the view Pulled apart, or a section through it."),
            (false, ..) => say!("Add a section through it, or turn on Numbers of the parts in a view that shows it."),
            (true, true, _) => say!("Something is in front of it. Add a view from another side with Numbers of the parts, or a section through them."),
            (true, _, true) => say!("Add the view Pulled apart, or a section through them."),
            (true, ..) => say!("Add a section through them, or turn on Numbers of the parts in a view that shows it."),
        };
        if many {
            let l = lost.iter().map(|r| (r.0 + 1).to_string()).collect::<Vec<_>>().join(", ");
            out.push(Lack { onto: None, name: say!("No view shows {} of the parts", lost.len()), why: say!("Their numbers point at nothing: {l}.").then(help, " "), on: vec![], fix: None });
            return;
        }
        for (no, part) in lost {
            let name = all.all.iter().find(|s| s.part == part).map(|s| s.name.clone()).unwrap_or_default();
            out.push(Lack { onto: None, name: say!("No view shows part {}, {name}", no + 1), why: say!("Its number points at nothing.").then(help.clone(), " "), on: vec![], fix: None });
        }
    }
}

/// Slanted faces something is in that has to be seen straight on, one for each direction.
pub(crate) fn slanted(s: &Solid, f: &Features, axes: [Vec3; 3]) -> Vec<(Vec3, Ref)> {
    let tol = 1e-6 * s.bounds.size().norm() + 1e-6;
    let mut out: Vec<(Vec3, Ref)> = vec![];
    for (o, n) in f.holes.iter().map(|h| (h.o, h.axis)).chain(f.slots.iter().filter(|t| t.hollow).map(|t| (t.o[0], t.axis))) {
        if axes.iter().any(|a| a.cross(n).norm() < 1e-6) || out.iter().any(|x| x.0.cross(n).norm() < 1e-6) { continue; }
        if let Some(k) = s.faces.iter().filter(|k| !k.tris.is_empty() && matches!(k.sits, Sits::Plane { o: p, n: m } if m.dist(n) < 1e-6 && (p - o).dot(n).abs() < tol)).min_by(|a, b| a.mid.dist(o).total_cmp(&b.mid.dist(o))) { out.push((n, Ref::face(s.id, k.id, k.mid))); }
    }
    out
}

/// Holes and slots in slanted faces: where they are in their own face, along the directions no axis of the part runs in.
fn on_slants(all: &Solids, eyes: &[Eye], spans: &[(Vec3, f64, f64, usize)], axes: [Vec3; 3], out: &mut Vec<Lack>) {
    let (s, f) = (&all.all[0], all.features(0));
    let tol = 1e-6 * s.bounds.size().norm() + 1e-6;
    let wall = |w: usize| { let i = f.walls[w].faces[0] as usize; Ref::face(s.id, s.faces[i].id, s.faces[i].mid) };
    let mut list: Vec<(Vec3, Vec3, usize, bool)> = f.holes.iter().enumerate().filter(|(h, _)| !f.rings.iter().any(|r| r.holes.contains(h))).map(|(_, h)| (h.o, h.axis, f.core(h).map_or(h.steps[0].wall, |c| c.wall), true)).collect();
    list.extend(f.slots.iter().filter(|t| t.hollow).flat_map(|t| [0, 1].map(|i| (t.o[i], t.axis, t.walls[i], false))));
    for (o, n, w, hole) in list {
        if axes.iter().any(|a| a.cross(n).norm() < 1e-6) || f.turned.is_some_and(|t| t.1.cross(n).norm() < 1e-6) { continue; }
        // the face it opens in, and the straight edges of that
        let face = (0..s.faces.len()).filter(|i| matches!(s.faces[*i].sits, Sits::Plane { o: p, n: m } if m.cross(n).norm() < 1e-6 && (p - o).dot(n).abs() < tol)).min_by(|a, b| s.faces[*a].mid.dist(o).total_cmp(&s.faces[*b].mid.dist(o)));
        let Some(face) = face else { continue };
        let edges: Vec<(&crate::known::Line, Vec3)> = s.faces[face].edges.iter().map(|e| &s.edges[*e as usize]).filter(|e| matches!(e.curve, Curve::Line)).filter_map(|e| Some((e, (e.space.at(1.0) - e.space.at(0.0)).normalized()?))).collect();
        let long = |e: &crate::known::Line| e.space.at(0.0).dist(e.space.at(1.0));
        let first = axes.into_iter().find(|a| a.dot(n).abs() < 1e-6).or_else(|| edges.iter().max_by(|a, b| long(a.0).total_cmp(&long(b.0))).map(|e| e.1));
        let Some(first) = first else { continue };
        for u in [first, n.cross(first)] {
            if axes.iter().any(|a| a.cross(u).norm() < 1e-6) { continue; }
            let x = o.dot(u);
            if spans.iter().any(|p| p.0.cross(u).norm() < 1e-6 && { let k = p.0.dot(u).signum(); [p.1, p.2].iter().any(|y| (y * k - x).abs() < tol) }) { continue; }
            let from = edges.iter().filter(|e| e.1.dot(u).abs() < 1e-6).max_by(|a, b| (long(a.0) - 0.01 * (a.0.mid.dot(u) - x).abs()).total_cmp(&(long(b.0) - 0.01 * (b.0.mid.dot(u) - x).abs())));
            let Some((e, _)) = from else { continue };
            let (a, b) = (Ref::edge(s.id, e.id, e.mid), wall(w));
            let v = eyes.iter().find(|v| v.along(n) && f.walls[w].faces.iter().any(|i| v.faces[0][*i as usize] > 0.0));
            out.push(Lack { onto: v.is_none().then_some(b), name: if hole { say!("The place of a hole is missing") } else { say!("The place of a slot is missing") }, why: if v.is_some() { say!("It could sit anywhere on its slanted face") } else { say!("No view looks straight at the slanted face it is in. Add an auxiliary view.") }, on: vec![a, b], fix: v.map(|v| (v.id, Measure::Distance { a, b, along: v.way(u).unwrap_or(Along::Straight) }, String::new())) });
        }
    }
}

/// What is missing along one direction.
fn along(all: &Solids, eyes: &[Eye], spans: &[(Vec3, f64, f64, usize)], e: Vec3, i: usize, even: bool, out: &mut Vec<Lack>) {
    let (s, f) = (&all.all[0], all.features(0));
    let size = s.bounds.size().norm();
    let tol = 1e-6 * size + 1e-6;
    let across = |d: Vec3| d.dot(e).abs() < 1e-6;
    let bevel = |i: usize| f.bevels.iter().any(|b| b.face as usize == i);
    let plane = |i: usize| { let k = s.faces.get(i)?; match k.sits { Sits::Plane { o, n } if n.cross(e).norm() < 1e-6 && !k.tris.is_empty() => Some((o.dot(e), n.dot(e))), _ => None } };
    let at_face = |i: usize| At { x: plane(i).map_or(0.0, |p| p.0), r: Ref::face(s.id, s.faces[i].id, s.faces[i].mid), face: i, axis: None, what: What::Face };
    let flat: Vec<usize> = (0..s.faces.len()).filter(|i| plane(*i).is_some() && !bevel(*i)).collect();
    let mut at: Vec<At> = flat.iter().map(|i| at_face(*i)).collect();
    // holes of a circle go with its middle
    let round = |w: usize, what: What| { let k = &f.walls[w]; let i = k.faces[0] as usize; At { x: k.o.dot(e), r: Ref::face(s.id, s.faces[i].id, s.faces[i].mid), face: i, axis: Some(k.axis), what } };
    let turned = f.turned.is_some();
    for (h, hole) in f.holes.iter().enumerate() { if across(hole.axis) && !turned && !f.rings.iter().any(|r| r.holes.contains(&h)) { at.push(round(f.core(hole).map_or(hole.steps[0].wall, |c| c.wall), What::Hole)); } }
    for r in &f.rings {
        if !across(r.axis) || turned { continue; }
        // told by what is in its middle, if something is
        let x = r.o.dot(e);
        if at.iter().any(|a| a.axis.is_some() && (a.x - x).abs() < tol) { continue; }
        at.push(At { x, what: What::Ring, ..round(f.core(&f.holes[r.holes[0]]).map_or(0, |c| c.wall), What::Ring) });
    }
    for t in &f.slots { if across(t.axis) { for w in t.walls { at.push(round(w, What::Slot)); } } }
    for k in &f.shafts { if across(k.axis) && !turned && let Some(w) = k.walls.iter().find(|w| f.walls[**w].full()) { at.push(round(*w, What::Boss)); } }
    for r in &f.rounds { let k = &f.walls[r.wall]; if across(k.axis) && k.sweep >= std::f64::consts::PI - 0.04 && !f.slots.iter().any(|s| s.walls.contains(&r.wall)) && matches!(k.sits, Sits::Cylinder { .. }) { at.push(round(r.wall, What::Boss)); } }
    // where two round walls meet, and the ends of slanted faces
    let held = |i: u32| bevel(i as usize) || f.hole(i).is_some();
    for l in &s.edges {
        if l.bend != Bend::Sharp || l.bounds.is_empty() { continue; }
        let sits = l.faces.map(|i| s.faces.get(i as usize).map(|f| f.sits));
        let on = At { x: l.mid.dot(e), r: Ref::edge(s.id, l.id, l.mid), face: l.faces[0] as usize, axis: None, what: What::Edge };
        match l.curve {
            Curve::Circle { axis, .. } if axis.cross(e).norm() < 1e-6 && l.space.is_closed() && !l.faces.iter().any(|i| held(*i)) && sits.iter().all(|s| s.is_some_and(|s| !s.is_plane())) => at.push(on),
            Curve::Line if across((l.space.at(1.0) - l.space.at(0.0)).normalized().unwrap_or(e)) && !l.faces.iter().any(|i| held(*i)) && sits.iter().any(|s| matches!(s, Some(Sits::Plane { n, .. }) if n.cross(e).norm() > 1e-6 && n.dot(e).abs() > 1e-6)) => at.push(on),
            _ => {}
        }
    }
    let mut rail = Rail { e, mid: even.then(|| s.bounds.center().dot(e)), x: vec![], up: vec![], tol };
    if let Some(m) = rail.mid { rail.node(m); }
    for a in &at { rail.node(a.x); }
    // the note at a hole tells how far its floors are from its mouth, and the width of a slot where its middle is
    for h in &f.holes { if h.axis.cross(e).norm() < 1e-6 { let d = h.axis.dot(e).signum(); let m = h.o.dot(e); let end = h.steps.iter().map(|t| t.to).fold(0.0, f64::max); for t in &h.steps { for y in [t.from, t.to] { let x = m - d * y; if (h.through && end - y < tol) || !rail.there(x) || !rail.there(m) { continue; } rail.tie(m, x); } } } }
    for t in &f.slots { if across(t.axis) { for o in t.o { let x = o.dot(e); for y in [x - t.r, x + t.r] { if rail.there(y) && flat.iter().any(|i| (at_face(*i).x - y).abs() < tol) { rail.tie(x, y); break; } } } } }
    for r in &f.rounds { let k = &f.walls[r.wall]; if across(k.axis) && k.sweep >= std::f64::consts::PI - 0.04 && matches!(k.sits, Sits::Cylinder { .. }) && !f.slots.iter().any(|s| s.walls.contains(&r.wall)) { let x = k.o.dot(e); for g in &r.touch { if let Some((y, _)) = plane(*g as usize) && ((x - y).abs() - r.r).abs() < tol && rail.there(x) { rail.tie(x, y); } } } }
    for (d, a, b, times) in spans {
        if d.cross(rail.e).norm() > 1e-6 { continue; }
        let k = d.dot(rail.e).signum();
        let (a, b) = (a * k, b * k);
        for n in 0..(*times).clamp(1, 200) { let x = (b - a) * n as f64; let (p, q) = (a + x, b + x); if rail.there(p) && rail.there(q) { rail.tie(p, q); } }
    }

    // the box of a part that stands askew is larger than the part
    let ends = if e.x.abs().max(e.y.abs()).max(e.z.abs()) > 1.0 - 1e-9 { (s.bounds.min_along(e), s.bounds.max_along(e)) } else { s.at.iter().map(|p| p.dot(e)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, x| (a.0.min(x), a.1.max(x))) };
    // what one would tell, the most important first
    let mut wants: Vec<Want> = vec![];
    let want = |a: At, b: At, name: Said, why: Said| Want { a, b, name, why, before: String::new(), times: 1 };
    let outer = |hi: bool| flat.iter().map(|i| at_face(*i)).filter(|a| plane(a.face).is_some_and(|p| (p.1 > 0.0) == hi) && (a.x - if hi { ends.1 } else { ends.0 }).abs() < tol).max_by(|a, b| s.faces[a.face].area.total_cmp(&s.faces[b.face].area));
    let (lo, hi) = (outer(false), outer(true));
    let long = ends.1 - ends.0;
    if let (Some(a), Some(b)) = (lo, hi) {
        let thin = long < 0.25 * s.bounds.size().norm() && !turned && i == 2;
        wants.push(if thin { want(a, b, say!("Thickness is missing"), say!("The shop does not know which plate to buy")) } else { want(a, b, no_length(if turned { 0 } else { i }, false), say!("Nobody can tell how large a piece to take")) });
    }
    let beside = |i: usize| -> Vec<(usize, f64)> { s.faces[i].edges.iter().map(|x| &s.edges[*x as usize]).filter(|x| x.faces[0] != x.faces[1]).map(|x| (if x.faces[0] as usize == i { x.faces[1] } else { x.faces[0] } as usize, fold(s, x))).filter(|x| x.0 < s.faces.len()).collect() };
    // through a round one gets to the next flat face
    let around = |i: usize| -> Vec<(usize, f64)> { let mut l = beside(i); for (g, _) in l.clone() { if let Some(r) = f.rounds.iter().find(|r| f.of[g] as usize == r.wall && r.touch.contains(&(i as u32))) { for h in &r.touch { let h = *h as usize; if h != i && h < s.faces.len() { l.push((h, if r.hollow { 1.0 } else { -1.0 })); } } } } l };
    let floors: Vec<usize> = flat.iter().copied().filter(|i| f.hole(*i as u32).is_none() && !f.holes.iter().any(|h| h.axis.cross(e).norm() < 1e-6 && h.steps.iter().any(|t| f.walls[t.wall].faces.iter().any(|w| beside(*w as usize).iter().any(|(g, k)| g == i && *k > 0.0))))).collect();
    for &a in &floors {
        let (x, n) = plane(a).unwrap_or_default();
        let l = around(a);
        // a floor: its sides stand up around it, and further up lies the face it was cut into
        let sides: Vec<usize> = l.iter().filter(|(g, k)| *k > 1e-9 && plane(*g).is_none()).map(|x| x.0).collect();
        if sides.len() >= 2 && !turned {
            let top = sides.iter().flat_map(|g| around(*g)).filter(|(g, k)| *k < -1e-9 && *g != a && plane(*g).is_some_and(|p| p.1 * n > 0.0 && (p.0 - x) * n > tol)).min_by(|p, q| { let d = |g: usize| (plane(g).map_or(0.0, |p| p.0) - x).abs(); d(p.0).total_cmp(&d(q.0)) });
            if let Some((t, _)) = top { let whole = sides.len() >= 4; wants.push(want(at_face(a), at_face(t), if whole { say!("Pocket depth is missing") } else { say!("The depth of a step is missing") }, if whole { say!("Nobody can tell how deep to mill") } else { say!("Nobody can tell how deep it goes") })); }
        }
        // two sides that look at each other across a pocket or a groove
        if n > 0.0 {
            let mine = &s.faces[a].bounds;
            let over = |b: usize| { let (p, q) = (mine, &s.faces[b].bounds); let d = [Vec3::X, Vec3::Y, Vec3::Z]; d.iter().filter(|d| d.dot(e).abs() < 0.5).all(|d| p.min.dot(*d) < q.max.dot(*d) - tol && q.min.dot(*d) < p.max.dot(*d) - tol) };
            let mut near: Option<(usize, f64)> = None;
            for &b in &floors { let Some((y, m)) = plane(b) else { continue }; if m < 0.0 && y > x + tol && over(b) && near.is_none_or(|k| y < k.1) && l.iter().any(|(g, _)| around(b).iter().any(|(h, _)| h == g)) { near = Some((b, y)); } }
            if let Some((b, _)) = near { let slot = f.slots.iter().any(|t| t.hollow && t.walls.iter().any(|w| f.walls[*w].faces.iter().any(|q| beside(*q as usize).iter().any(|x| x.0 == a)))); wants.push(want(at_face(a), at_face(b), if slot { say!("The width of a slot is missing") } else if turned { say!("The width of a groove is missing") } else { say!("Pocket width is missing") }, say!("It could have any width"))); }
        } else {
            // two sides of something that stands on a face
            let on: Vec<usize> = l.iter().filter(|(_, k)| *k > 1e-9).map(|x| x.0).collect();
            let other = floors.iter().copied().filter(|b| plane(*b).is_some_and(|p| p.1 > 0.0 && p.0 > x + tol) && around(*b).iter().any(|(g, k)| *k > 1e-9 && on.contains(g))).min_by(|p, q| plane(*p).map_or(0.0, |p| p.0).total_cmp(&plane(*q).map_or(0.0, |p| p.0)));
            if let Some(b) = other && !turned { wants.push(want(at_face(a), at_face(b), say!("The width of a raised part is missing"), say!("It could have any width"))); }
        }
    }
    for t in &f.slots { if across(t.axis) { let [a, b] = t.walls.map(|w| round(w, What::Slot)); if (a.x - b.x).abs() > tol { wants.push(want(a, b, say!("The length of a slot is missing"), say!("It could have any length"))); } } }
    // equal holes in a row at one distance share a size
    let mut rows: Vec<Vec<At>> = vec![];
    for a in at.iter().filter(|a| a.what == What::Hole) {
        let h = f.hole(a.face as u32);
        match rows.iter_mut().find(|r| match (h, f.hole(r[0].face as u32)) { (Some(p), Some(q)) => f.alike(p, q) && r.iter().all(|b| { let d = s.faces[a.face].mid - s.faces[b.face].mid; (d - e * d.dot(e)).dot(d) < 1e-9 * size * size }), _ => false }) { Some(r) => r.push(*a), None => rows.push(vec![*a]) }
    }
    for mut r in rows {
        r.sort_by(|a, b| a.x.total_cmp(&b.x));
        let gap = if r.len() > 2 { r[1].x - r[0].x } else { continue };
        if gap > tol && r.windows(2).all(|w| (w[1].x - w[0].x - gap).abs() < 1e-4) { wants.push(Want { before: format!("{}× ", r.len() - 1), times: r.len() - 1, ..want(r[0], r[1], say!("The distance of holes in a row is missing"), say!("The holes could be anywhere on their line")) }); }
    }

    let mut told: Vec<Want> = vec![];
    for w in wants { if !rail.tied(w.a.x, w.b.x) { let d = w.b.x - w.a.x; for n in 0..w.times { rail.tie(w.a.x + d * n as f64, w.b.x + d * n as f64); } told.push(w); } }
    // everything else from the middle, or from the side with the largest face
    let why = |w: What| match w { What::Hole => (say!("The place of a hole is missing"), say!("It could sit anywhere")), What::Ring => (say!("The place of a bolt circle is missing"), say!("The holes could be anywhere")), What::Slot => (say!("The place of a slot is missing"), say!("It could sit anywhere")), What::Boss => (say!("The place of a round part is missing"), say!("It could sit anywhere")), What::Edge => (say!("The place of an edge is missing"), say!("It could sit anywhere")), What::Face => if turned { (say!("The length of a step is missing"), say!("It could have any length")) } else { (say!("The place of a face is missing"), say!("It could sit anywhere")) } };
    let base = match (lo, hi) { (Some(a), Some(b)) => Some(if s.faces[b.face].area > 1.5 * s.faces[a.face].area && !turned { b } else { a }), (a, b) => a.or(b) }.or_else(|| at.iter().copied().max_by(|a, b| (a.axis.is_some() as u8 as f64 * 1e9 + s.faces.get(a.face).map_or(0.0, |f| f.area)).total_cmp(&(b.axis.is_some() as u8 as f64 * 1e9 + s.faces.get(b.face).map_or(0.0, |f| f.area)))));
    let mut order = at.clone();
    // centres first: the sides of a slot follow from its middle
    let rank = |w: What| match w { What::Hole => 0, What::Ring => 1, What::Slot => 2, What::Boss => 3, What::Face => 4, What::Edge => 5 };
    order.sort_by(|a, b| rank(a.what).cmp(&rank(b.what)).then(a.x.total_cmp(&b.x)));
    for a in order {
        let Some(b) = base else { break };
        match rail.mid {
            Some(m) => {
                if rail.tied(a.x, m) || (a.x - m).abs() < tol { continue; }
                // the same thing on the other side; without one, from the middle of the part
                let Some(o) = at.iter().filter(|o| (o.x - (2.0 * m - a.x)).abs() < tol && o.what == a.what).min_by(|p, q| { let d = |o: &&At| { let d = o.r.near - a.r.near; (d - e * d.dot(e)).norm() }; d(p).total_cmp(&d(q)) }) else { continue };
                let (n, w) = why(a.what);
                rail.tie(a.x, o.x);
                told.push(if a.x < o.x { want(a, *o, n, w) } else { want(*o, a, n, w) });
            }
            None => {
                if rail.tied(a.x, b.x) { continue; }
                let far = match (lo, hi) { (Some(l), Some(h)) if turned && (h.x - a.x).abs() < (a.x - l.x).abs() && rail.tied(l.x, h.x) => h, _ => b };
                let (n, w) = why(a.what);
                rail.tie(a.x, far.x);
                told.push(want(far, a, n, w));
            }
        }
    }
    for w in told {
        // in the view that shows both best
        let see = |v: &Eye, a: &At| -> f64 { if a.axis.is_some_and(|d| !v.along(d)) { return 0.0; } let twin = |i: usize| a.axis.is_none() && a.what == What::Face && plane(i).is_some_and(|p| (p.0 - a.x).abs() < tol); let l = &v.faces[0]; l.get(a.face).copied().unwrap_or(0.0).max((0..l.len()).filter(|i| twin(*i)).map(|i| 0.5 * l[i]).fold(0.0, f64::max)) };
        let best = eyes.iter().filter_map(|v| v.way(e).map(|k| (v, k, see(v, &w.a).min(see(v, &w.b))))).filter(|x| x.2 > 0.0).max_by(|a, b| a.2.total_cmp(&b.2));
        // in a view that leans on the sheet the way off a face is as true, only not level
        let lean = || [w.a.what, w.b.what].contains(&What::Face).then(|| eyes.iter().filter(|v| v.across(e) && v.way(e).is_none()).map(|v| (v, Along::Straight, see(v, &w.a).min(see(v, &w.b)))).filter(|x| x.2 > 0.0).max_by(|a, b| a.2.total_cmp(&b.2))).flatten();
        let best = best.or_else(lean);
        out.push(Lack { onto: None, name: w.name, why: w.why, on: vec![w.a.r, w.b.r], fix: best.map(|(v, along, _)| (v.id, Measure::Distance { a: w.a.r, b: w.b.r, along }, w.before)) });
    }
}

/// How far a box reaches along a direction.
trait Reach { fn max_along(&self, d: Vec3) -> f64; fn min_along(&self, d: Vec3) -> f64; }
impl Reach for kern_math::Aabb3 {
    fn max_along(&self, d: Vec3) -> f64 { let (c, h) = (self.center(), self.size() * 0.5); c.dot(d) + h.x * d.x.abs() + h.y * d.y.abs() + h.z * d.z.abs() }
    fn min_along(&self, d: Vec3) -> f64 { let (c, h) = (self.center(), self.size() * 0.5); c.dot(d) - h.x * d.x.abs() - h.y * d.y.abs() - h.z * d.z.abs() }
}
