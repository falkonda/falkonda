//! Points, axes and planes to build on, holes at the points of a sketch, and the single copies of a pattern: what the pointer finds of
//! them, how they show, and what is taken from what was picked before the tool began.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::*;
use crate::tools::Slot;
use crate::work::{Picked, Sel, Under, Work, vec};
use app_doc::names::{Edge, Face};
use app_doc::steps::*;
use app_engine::points;
use app_ui::geom::Pt;
use kern_math::{Frame, Vec3};
use kern_occt::show::Sits;
use kern_script::kernel::EdgeKind;

/// How many points a field takes.
pub fn points_of(d: &Does) -> usize {
    match d {
        Does::Plane(Plane { how: Lies::Three, .. }) => 3,
        Does::Axle(Axle { how: Rod::Two, .. }) | Does::Point(Point { how: Mark::Between, .. }) => 2,
        Does::Plane(Plane { how: Lies::Square, .. }) | Does::Axle(Axle { how: Rod::Square, .. }) | Does::Point(Point { how: Mark::Off, .. }) => 1,
        _ => 0,
    }
}
fn points_mut(d: &mut Does) -> Option<&mut Vec<Spot3>> { match d { Does::Plane(Plane { at, .. }) | Does::Axle(Axle { at, .. }) | Does::Point(Point { at, .. }) => Some(at), _ => None } }
pub fn points_in(d: &Does) -> &[Spot3] { if points_of(d) == 0 { return &[]; } match d { Does::Plane(Plane { at, .. }) | Does::Axle(Axle { at, .. }) | Does::Point(Point { at, .. }) => at, _ => &[] } }

/// The fields of these three.
pub fn slots(d: &Does) -> Vec<Slot> {
    use Slot::*;
    match d {
        Does::Plane(p) => match p.how { Lies::Off => vec![From, Dir], Lies::Three => vec![Points], Lies::Touch => vec![Touch, From], Lies::Midway => vec![From, By], Lies::Square => vec![Line, Points] },
        Does::Axle(q) => match q.how { Rod::Along => vec![Line], Rod::Two => vec![Points], Rod::Cross => vec![From, By], Rod::Square => vec![Points, From] },
        Does::Point(q) => match q.how { Mark::Off | Mark::Between => vec![Points], Mark::Cross => vec![Line, From] },
        _ => vec![],
    }
}
/// Whether something still has to be picked for them.
pub fn blank(d: &Does) -> bool { slots(d).iter().any(|s| lacks(*s, d)) }
/// Whether this field has nothing in it yet and needs something.
pub fn lacks(s: Slot, d: &Does) -> bool {
    match (s, d) {
        (Slot::Points, Does::Point(Point { how: Mark::Off, .. })) => false,
        (Slot::Points, d) => points_in(d).len() < points_of(d),
        (Slot::Touch, Does::Plane(p)) => p.touch.is_none(),
        (Slot::By, Does::Plane(p)) => p.to.is_none(),
        (Slot::From, Does::Axle(q)) => q.a.is_none(), (Slot::By, Does::Axle(q)) => q.b.is_none(), (Slot::Line, Does::Axle(q)) => q.of.is_none(),
        (Slot::From, Does::Point(q)) => q.on.is_none(), (Slot::Line, Does::Point(q)) => q.of.is_none(),
        _ => false,
    }
}

/// Hollow and closed: the points of a sketch that a hole can stand on, each with whether it is taken.
pub type Taken = Vec<(points::No, Vec3, bool)>;

impl Work {
    /// The bodies as the step in hand finds them.
    fn stock(&self) -> &[crate::worker::Shown] { if self.before.is_empty() { &self.shown } else { &self.before } }
    fn edge_in(&self, e: &Edge) -> Option<(&crate::worker::Shown, usize)> { if let Some((b, i)) = self.was(e) { return Some((&self.before[b], i)); } let (b, i) = self.find_edge(e)?; Some((&self.shown[b], i)) }

    /// Where a point is.
    pub fn point_of(&self, p: &Spot3) -> Option<Vec3> {
        let end = |e: &Edge, last: usize| { let (s, i) = self.edge_in(e)?; app_engine::ends(&s.solid.body, i).map(|l| l[last]) };
        match p {
            Spot3::Zero => Some(Vec3::ZERO), Spot3::Start(e) => end(e, 0), Spot3::End(e) => end(e, 1),
            Spot3::Middle(e) => { let (s, i) = self.edge_in(e)?; Some(s.solid.body.edges().ok()?.get(i)?.mid) }
            Spot3::Centre(e) => { let (s, i) = self.edge_in(e)?; if let EdgeKind::Circle { center, .. } = s.solid.body.edges().ok()?.get(i)?.kind { Some(center) } else { None } }
            Spot3::Face(f) => { let (s, i) = self.face_was(f)?; match s.seen.faces.get(i)?.sits { Sits::Sphere { o, .. } | Sits::Torus { o, .. } => Some(o), Sits::Plane { .. } => Some(s.solid.body.faces().ok()?.get(i)?.mid), _ => Some(vec(f.near)) } }
            Spot3::Dot((id, no)) => { let f = self.built.as_ref()?.flats.get(id)?; let q = points::at(&f.plan, *no)?; Some(f.frame.to_world(Vec3::new(q.x, q.y, 0.0))) }
            Spot3::Step(id) => self.built.as_ref()?.dots.get(id).copied(),
        }
    }
    fn spot_found(&self, s: Spot3, at: Vec3) -> Under { Under { what: Sel::Spot(s), at, body: 0, face: None, edge: None } }
    /// A point that something can go by, near the pointer: one with a step of its own, a point of a sketch, a corner, the middle of an
    /// edge. Farther from all of these a round edge or a ball stands for its middle, an edge for its nearest end, a flat face for its middle.
    pub fn point_under(&self, p: Pt) -> Option<Under> {
        let own = self.tool.as_ref().and_then(|t| t.step);
        let earlier = |id: u32| own.is_none_or(|o| self.part.index(id) < self.part.index(o));
        let eye = self.eye();
        let off = |q: Vec3| (self.seen_at(q) - p).len();
        let mut best: Option<(f32, Vec3, Spot3)> = None;
        // what was drawn on purpose comes before a corner that happens to be there
        let mut take = |q: Vec3, s: &dyn Fn() -> Option<Spot3>, give: f32| { let d = off(q); if d < 9.0 && best.as_ref().is_none_or(|b| d - give < b.0 - 1e-3) && let Some(s) = s() { best = Some((d - give, q, s)); } };
        if let Some(b) = &self.built {
            for (id, q) in b.dots.iter().filter(|d| Some(*d.0) != own && earlier(*d.0)) { take(*q, &|| Some(Spot3::Step(*id)), 3.0); }
            for id in self.sketches().into_iter().filter(|id| earlier(*id)) { let Some(f) = b.flats.get(&id) else { continue }; for d in points::dots(&f.plan) { take(f.frame.to_world(Vec3::new(d.p.x, d.p.y, 0.0)), &|| Some(Spot3::Dot((id, d.no))), 2.0); } }
        }
        for s in self.stock() {
            for (i, e) in s.seen.mesh.edges.iter().enumerate().filter(|e| e.1.sharp) {
                let edge = || if let Some(Pick::Edge(e)) = app_engine::pick_edge(&s.solid, i) { Some(e) } else { None };
                let (Some(a), Some(b)) = (e.pts.first(), e.pts.last()) else { continue };
                if a.dist(*b) > 1e-6 {
                    for q in [a, b] {
                        if off(*q) > 9.0 || !self.scene.clear(&eye, *q) { continue; }
                        take(*q, &|| { let l = app_engine::ends(&s.solid.body, i)?; let e = edge()?; Some(if l[0].dist(*q) < l[1].dist(*q) { Spot3::Start(e) } else { Spot3::End(e) }) }, 0.0);
                    }
                }
                if e.pts.len() == 2 { let m = a.lerp(*b, 0.5); if off(m) < 9.0 && self.scene.clear(&eye, m) { take(m, &|| edge().map(Spot3::Middle), 0.0); } }
            }
        }
        take(Vec3::ZERO, &|| Some(Spot3::Zero), -2.0);
        if let Some((_, at, s)) = best { return Some(self.spot_found(s, at)); }
        let u = self.under(p, true, false)?;
        let s = self.spot_on(&u.what, Some(u.at))?;
        let at = self.point_of(&s)?;
        Some(self.spot_found(s, at))
    }
    /// The point that a picked thing stands for.
    pub fn spot_on(&self, s: &Sel, at: Option<Vec3>) -> Option<Spot3> {
        match s {
            Sel::Spot(s) => Some(s.clone()),
            Sel::Step(id) if self.built.as_ref()?.dots.contains_key(id) => Some(Spot3::Step(*id)),
            Sel::Face(f) => { let (b, i) = self.find_face(f)?; matches!(self.shown[b].seen.faces[i].sits, Sits::Plane { .. } | Sits::Sphere { .. } | Sits::Torus { .. }).then_some(Spot3::Face(*f)) }
            Sel::Edge(e) => {
                let (b, i) = self.edge_in(e)?;
                let k = b.solid.body.edges().ok()?.get(i)?.clone();
                if let EdgeKind::Circle { .. } = k.kind { return Some(Spot3::Centre(*e)); }
                let Some(l) = app_engine::ends(&b.solid.body, i) else { return Some(Spot3::Middle(*e)) };
                Some(near(at.unwrap_or(k.mid), [(l[0], Spot3::Start(*e)), (l[1], Spot3::End(*e)), (k.mid, Spot3::Middle(*e))]))
            }
            Sel::Line(id, l) => {
                let f = self.built.as_ref()?.flats.get(id)?;
                let to = |which: u32| points::at(&f.plan, (*l, which)).map(|q| (f.frame.to_world(Vec3::new(q.x, q.y, 0.0)), Spot3::Dot((*id, (*l, which)))));
                let all: Vec<_> = [1, 2, 3].into_iter().filter_map(to).collect();
                let at = at.or_else(|| Some(all.first()?.0))?;
                all.into_iter().chain(to(0).filter(|_| false)).min_by(|a, b| a.0.dist(at).total_cmp(&b.0.dist(at))).map(|x| x.1).or_else(|| to(0).map(|x| x.1))
            }
            _ => None,
        }
    }

    // ---- axes and points on the stage ----

    /// The two ends an axis is drawn between: a little past the part on both sides.
    pub fn axle_line(&self, id: u32) -> Option<[Vec3; 2]> {
        let (o, d) = *self.built.as_ref()?.axles.get(&id)?;
        let (b, r) = (self.whole(), self.reach());
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        if b.is_empty() { (lo, hi) = (-r * 0.5, r * 0.5); } else { for x in [b.min.x, b.max.x] { for y in [b.min.y, b.max.y] { for z in [b.min.z, b.max.z] { let k = (Vec3::new(x, y, z) - o).dot(d); (lo, hi) = (lo.min(k), hi.max(k)); } } } }
        let pad = ((hi - lo) * 0.12).max(r * 0.08);
        Some([o + d * (lo - pad), o + d * (hi + pad)])
    }
    fn wants(&self, l: &[Slot]) -> bool { self.tool.as_ref().is_some_and(|t| t.slot.is_some_and(|s| l.contains(&s))) }
    fn shows_helper(&self, id: u32, wanted: bool) -> bool {
        let own = self.tool.as_ref().and_then(|t| t.step);
        let later = own.is_some_and(|o| self.part.index(id) > self.part.index(o));
        !later && (wanted || self.part.users(id).is_empty() || self.helper_on(id) || own.and_then(|k| self.part.step(k)).is_some_and(|s| s.uses().contains(&id)))
    }
    /// It is picked, pointed at or in the hand.
    pub fn helper_on(&self, id: u32) -> bool {
        self.tool.as_ref().and_then(|t| t.step) == Some(id) || self.hot_step == Some(id) || self.sel.iter().any(|p| matches!(p.what, Sel::Step(k) if k == id)) || self.hot.as_ref().is_some_and(|h| matches!(h.what, Sel::Step(k) | Sel::Spot(Spot3::Step(k)) if k == id))
    }
    /// The axes that show, like the planes: those that nothing goes by yet, and all while one is wanted.
    pub fn axles(&self) -> Vec<(u32, [Vec3; 2])> { let want = self.wants(&[Slot::Line, Slot::Dir, Slot::Dir2]); self.built.iter().flat_map(|b| b.axles.keys()).filter(|id| self.shows_helper(**id, want)).filter_map(|id| Some((*id, self.axle_line(*id)?))).collect() }
    pub fn spots3(&self) -> Vec<(u32, Vec3)> { let want = self.wants(&[Slot::Points]); self.built.iter().flat_map(|b| &b.dots).filter(|d| self.shows_helper(*d.0, want)).map(|d| (*d.0, *d.1)).collect() }
    pub fn axle_under(&self, p: Pt) -> Option<Under> {
        let own = self.tool.as_ref().and_then(|t| t.step);
        self.axles().into_iter().filter(|a| Some(a.0) != own).filter_map(|(id, l)| Some((id, self.near_line(p, &l)?))).filter(|h| h.1.0 < 7.0).min_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|(id, (_, at))| Under { what: Sel::Step(id), at, body: 0, face: None, edge: None })
    }
    /// With no tool in the hand: a point in front of everything, an axis where the part does not hide it.
    pub fn helper_under(&self, p: Pt, part: bool) -> Option<Under> {
        let dot = || self.spots3().into_iter().map(|(id, q)| ((self.seen_at(q) - p).len(), id, q)).filter(|d| d.0 < 9.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id, at)| Under { what: Sel::Step(id), at, body: 0, face: None, edge: None });
        if self.sketch.is_some() || self.asm.is_some() || self.film.is_some() || self.bed.is_some() { return None; }
        dot().or_else(|| if part { None } else { self.axle_under(p) })
    }

    // ---- what a click puts into them ----

    /// Puts something into a field of a plane, an axis or a point. `None` if it has no use for it.
    pub fn put_helper(&self, d: &mut Does, slot: Slot, s: &Sel) -> Option<()> {
        let hit = self.tool.as_ref().and_then(|t| t.hit);
        let most = points_of(d);
        if slot == Slot::Points && most > 0 {
            let p = self.spot_on(s, hit)?;
            let l = points_mut(d)?;
            if let Some(i) = l.iter().position(|q| *q == p) { l.remove(i); return Some(()); }
            // one too many takes the place of the last one
            l.truncate(most - 1);
            l.push(p);
            return Some(());
        }
        match (slot, d) {
            (Slot::Line, Does::Plane(p)) => { p.about = self.axis_of(s)?; if matches!(s, Sel::Edge(_) | Sel::Line(..)) && !matches!(s, Sel::Edge(e) if self.is_ring(e)) { p.at = self.spot_on(s, hit).into_iter().collect(); } }
            (Slot::Dir, Does::Plane(p)) => p.about = self.axis_of(s)?,
            (Slot::From, Does::Plane(p)) => p.from = self.on_of(s)?,
            (Slot::By, Does::Plane(p)) => p.to = Some(self.on_of(s)?),
            (Slot::Touch, Does::Plane(p)) => { let Sel::Face(f) = s else { return None }; self.is_bent(f).then_some(())?; p.touch = Some(*f);
                // it cannot lie along a place that the round face stands upright on: then another one is taken, and the card says which
                if let Some((s, i)) = self.face_was(f) && let Sits::Cylinder { axis, .. } | Sits::Cone { axis, .. } = s.seen.faces[i].sits && self.frame(&p.from).is_none_or(|b| b.z().cross(axis).norm() < 1e-6) {
                    if let Some(o) = [On::Front, On::Right, On::Top].into_iter().find(|o| self.frame(o).is_some_and(|b| b.z().cross(axis).norm() > 0.5)) { p.from = o; }
                } }
            (Slot::Line, Does::Axle(q)) => q.of = Some(self.axis_of(s)?),
            (Slot::From, Does::Axle(q)) => q.a = Some(self.on_of(s)?),
            (Slot::By, Does::Axle(q)) => q.b = Some(self.on_of(s)?),
            (Slot::Line, Does::Point(q)) => q.of = Some(self.axis_of(s)?),
            (Slot::From, Does::Point(q)) => q.on = Some(self.on_of(s)?),
            _ => return None,
        }
        Some(())
    }
    /// An edge that goes round a middle.
    pub fn is_ring(&self, e: &Edge) -> bool { self.edge_in(e).and_then(|(s, i)| Some(matches!(s.solid.body.edges().ok()?.get(i)?.kind, EdgeKind::Circle { .. }))).unwrap_or(false) }
    /// A round face that a plane can touch.
    pub fn is_bent(&self, f: &Face) -> bool { self.face_was(f).is_some_and(|(s, i)| matches!(s.seen.faces[i].sits, Sits::Cylinder { .. } | Sits::Cone { .. } | Sits::Sphere { .. } | Sits::Torus { .. })) }

    /// What was picked, sorted by what it can be for a helper: flat places, points that are only that, and lines.
    fn sorted(&self, sel: &[Picked]) -> (Vec<On>, Vec<Spot3>, Vec<(Axis, Option<Spot3>)>, Vec<Face>) {
        let (mut on, mut at, mut of, mut bent) = (vec![], vec![], vec![], vec![]);
        for p in sel {
            let s = &p.what;
            if let Some(o) = self.on_of(s) { on.push(o); }
            else if let Sel::Step(_) = s && let Some(q) = self.spot_on(s, None) { at.push(q); }
            else if let Some(a) = self.axis_of(s) { let ring = matches!(s, Sel::Edge(e) if self.is_ring(e)); if let Sel::Face(f) = s && self.is_bent(f) { bent.push(*f); } of.push((a, if ring { None } else { self.spot_on(s, p.at) })); }
        }
        (on, at, of, bent)
    }
    pub fn plane_for(&self, sel: &[Picked]) -> Plane {
        let (on, at, of, bent) = self.sorted(sel);
        let usual = Plane::default();
        match (&on[..], &of[..], &bent[..]) {
            // an edge and a flat place: turned around it
            ([a], [(x, _)], []) => Plane { from: a.clone(), about: x.clone(), d: Num::from(0.0), angle: Num::from(45.0), ..usual },
            ([a], _, [f]) => Plane { how: Lies::Touch, touch: Some(*f), from: a.clone(), ..usual },
            ([a, b, ..], ..) => Plane { how: Lies::Midway, from: a.clone(), to: Some(b.clone()), ..usual },
            ([a], ..) => Plane { from: a.clone(), ..usual },
            ([], _, [f, ..]) => Plane { how: Lies::Touch, touch: Some(*f), ..usual },
            ([], [(x, p), ..], _) => Plane { how: Lies::Square, about: x.clone(), at: p.clone().into_iter().chain(at).take(1).collect(), ..usual },
            _ if !at.is_empty() => Plane { how: Lies::Three, at: at.into_iter().take(3).collect(), ..usual },
            _ => usual,
        }
    }
    pub fn axle_for(&self, sel: &[Picked]) -> Axle {
        let (on, at, of, _) = self.sorted(sel);
        match (&on[..], &at[..], &of[..]) {
            ([a], _, [(_, Some(p)), ..]) => Axle { how: Rod::Square, a: Some(a.clone()), at: vec![p.clone()], ..Default::default() },
            (_, _, [(x, _), ..]) => Axle { of: Some(x.clone()), ..Default::default() },
            ([a, b, ..], ..) => Axle { how: Rod::Cross, a: Some(a.clone()), b: Some(b.clone()), ..Default::default() },
            ([a], ..) => Axle { how: Rod::Square, a: Some(a.clone()), at, ..Default::default() },
            (_, [_, ..], _) => Axle { how: Rod::Two, at: at.into_iter().take(2).collect(), ..Default::default() },
            _ => Axle::default(),
        }
    }
    pub fn point_for(&self, sel: &[Picked]) -> Point {
        let (on, at, of, _) = self.sorted(sel);
        let off = |p: Option<Spot3>| Point { at: p.into_iter().collect(), ..Default::default() };
        match (sel, &on[..], &of[..]) {
            (_, [a], [(x, _)]) => Point { how: Mark::Cross, of: Some(x.clone()), on: Some(a.clone()), ..Default::default() },
            ([a, b], ..) if let (Some(p), Some(q)) = (self.spot_on(&a.what, a.at), self.spot_on(&b.what, b.at)) => Point { how: Mark::Between, at: vec![p, q], ..Default::default() },
            ([a], _, []) => off(self.spot_on(&a.what, a.at).or_else(|| at.into_iter().next())),
            ([a], ..) if self.spot_on(&a.what, a.at).is_some() => off(self.spot_on(&a.what, a.at)),
            (_, [], [(x, _)]) => Point { how: Mark::Cross, of: Some(x.clone()), ..Default::default() },
            _ => Point::default(),
        }
    }

    // ---- holes at the points of a sketch ----

    /// The sketches a hole can take its places from, the newest first and those that nothing was made of before all others.
    pub fn dotted(&self) -> Vec<u32> {
        let Some(b) = &self.built else { return vec![] };
        let own = self.tool.as_ref().and_then(|t| t.step);
        let mut l: Vec<u32> = self.part.steps.iter().take(self.part.now).rev().filter(|s| s.sketch().is_some() && own.is_none_or(|o| self.part.index(s.id) < self.part.index(o))).filter(|s| b.flats.get(&s.id).is_some_and(|f| !points::dots(&f.plan).is_empty())).map(|s| s.id).collect();
        l.sort_by_key(|id| !self.unused(*id));
        l
    }
    /// A sketch that holds nothing but points: there is only one thing to do with it.
    pub fn only_dots(&self) -> Option<u32> { self.dotted().into_iter().find(|id| self.unused(*id) && self.built.as_ref().and_then(|b| b.flats.get(id)).is_some_and(|f| f.plan.lines.is_empty() && f.plan.every.iter().all(|l| app_doc::app_sketch::EntityId::new(l.0).axis().is_some()))) }
    /// The points of its sketch, and which of them get a hole.
    pub fn taken(&self, h: &Hole) -> Taken {
        let Some(f) = (h.of != 0).then(|| self.built.as_ref()?.flats.get(&h.of)).flatten() else { return vec![] };
        let usual: Vec<points::No> = if h.dots.is_empty() { points::usual(&f.plan).into_iter().map(|d| d.no).collect() } else { h.dots.clone() };
        points::dots(&f.plan).into_iter().map(|d| (d.no, f.frame.to_world(Vec3::new(d.p.x, d.p.y, 0.0)), usual.contains(&d.no))).collect()
    }
    /// Where the holes of a step begin, on the flat place that looks out of the material.
    pub fn drilled(&self, h: &Hole) -> Option<(Frame, Vec<Vec3>)> {
        let f = if h.of == 0 { self.frame(&h.on)? } else { self.built.as_ref()?.flats.get(&h.of)?.frame };
        let l = if h.of == 0 { (0..h.spots.len()).filter_map(|i| self.spot_at(h, i)).collect() } else { self.taken(h).into_iter().filter(|d| d.2).map(|d| d.1).collect() };
        Some((if h.flip { Frame::new(f.origin(), -f.z(), f.x())? } else { f }, l))
    }
    /// The sketch looks at the part from behind, so its holes have to go out of its front.
    fn lies_behind(&self, of: u32) -> bool {
        let h = Hole { of, ..Default::default() };
        let Some(z) = self.built.as_ref().and_then(|b| b.flats.get(&of)).map(|f| f.frame.z()) else { return false };
        let at: Vec<Vec3> = self.taken(&h).into_iter().filter(|d| d.2).map(|d| d.1).collect();
        let hits = |d: Vec3| at.iter().filter(|p| self.stock().iter().any(|s| s.seen.mesh.ray(app_stage::Ray { o: **p + d * 1e-3, d }, None).is_some())).count();
        hits(z) > hits(-z)
    }
    pub fn hole_from(&self, of: u32, h: Hole) -> Hole { Hole { of, dots: vec![], flip: self.lies_behind(of), ..h } }
    /// What the pointer finds for a hole that takes its places from a sketch: a point of the one it has, or another one.
    pub fn dot_under(&self, p: Pt, h: Option<&Hole>) -> Option<Under> {
        let near = |id: u32| { let f = self.built.as_ref()?.flats.get(&id)?; points::dots(&f.plan).into_iter().map(|d| (d.no, f.frame.to_world(Vec3::new(d.p.x, d.p.y, 0.0)))).map(|(no, q)| ((self.seen_at(q) - p).len(), no, q)).filter(|d| d.0 < 10.0).min_by(|a, b| a.0.total_cmp(&b.0)) };
        if let Some(h) = h.filter(|h| h.of != 0) && let Some((_, no, q)) = near(h.of) { return Some(self.spot_found(Spot3::Dot((h.of, no)), q)); }
        self.dotted().into_iter().filter(|id| h.is_none_or(|h| h.of != *id)).find_map(|id| near(id).map(|(_, _, at)| Under { what: Sel::Step(id), at, body: 0, face: None, edge: None }))
    }
    /// A click on a sketch or on a point of it.
    pub fn put_dots(&self, h: &mut Hole, s: &Sel) -> Option<()> {
        match s {
            Sel::Spot(Spot3::Dot((id, no))) if *id == h.of => {
                let mut now: Vec<points::No> = self.taken(h).into_iter().filter(|d| d.2).map(|d| d.0).collect();
                if let Some(i) = now.iter().position(|d| d == no) { if now.len() == 1 { return None; } now.remove(i); } else { now.push(*no); }
                let usual: Vec<points::No> = points::usual(&self.built.as_ref()?.flats.get(id)?.plan).into_iter().map(|d| d.no).collect();
                now.sort_unstable();
                h.dots = if now.len() == usual.len() && now.iter().all(|n| usual.contains(n)) { vec![] } else { now };
            }
            Sel::Step(id) | Sel::Line(id, _) | Sel::Shape(id, _) | Sel::Spot(Spot3::Dot((id, _))) if *id != h.of && self.part.step(*id)?.sketch().is_some() => *h = self.hole_from(*id, h.clone()),
            _ => return None,
        }
        Some(())
    }

    // ---- single copies of a pattern ----

    /// The copies of the pattern in hand: their place, their middle, and whether they are there. What was there before is not among them.
    pub fn copies(&self) -> Vec<((u32, u32), Vec3, bool)> {
        let Some(t) = self.tool.as_ref().filter(|t| t.id == "pattern") else { return vec![] };
        t.step.and_then(|id| self.built.as_ref()?.step(id)).map_or(vec![], |d| d.did.places.iter().filter(|p| p.0 != (0, 0)).copied().collect())
    }
    pub fn copy_near(&self, p: Pt) -> Option<usize> { self.copies().into_iter().enumerate().map(|(i, c)| ((self.seen_at(c.1) - p).len(), i)).filter(|d| d.0 < 10.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|d| d.1) }
    /// The copy that is chosen.
    pub fn copy_now(&self) -> Option<((u32, u32), bool)> { let i = self.tool.as_ref()?.spot?; self.copies().get(i).map(|c| (c.0, c.2)) }
    /// The number of a repeated step that one copy has for itself: the step, its number, and where that is.
    pub fn instead(&self, id: u32, i: u32) -> Option<(u32, Key)> {
        let Does::Pattern(p) = &self.part.step(id)?.does else { return None };
        let q = p.other.iter().flat_map(|o| &o.own).nth(i as usize)?;
        let k = self.part.step(q.of)?.numbers().iter().map(|n| n.0).find(|k| k.0 == q.key && k.1 == q.no)?;
        Some((q.of, k))
    }
}
fn near(at: Vec3, l: [(Vec3, Spot3); 3]) -> Spot3 { let [a, b, c] = l; let d = |x: &(Vec3, Spot3)| x.0.dist(at); let (x, y, z) = (d(&a), d(&b), d(&c)); if z < x && z < y { c.1 } else if y < x { b.1 } else { a.1 } }

/// Nothing of it differs from the others any more.
pub fn same_again(o: &Other) -> bool { let zero = |n: &Num| n.0.trim().parse::<f64>() == Ok(0.0); o.own.is_empty() && zero(&o.x) && zero(&o.y) && zero(&o.z) }

impl App {
    /// Whether the holes stand where one clicks, or at the points of a sketch.
    pub fn hole_places(&mut self, drawn: bool) {
        let Some(w) = self.work() else { return };
        let of = w.dotted().first().copied();
        if drawn && of.is_none() { self.tell(say!("Draw points or circles first, where they should be"), Some((say!("Sketch"), act(|a| { a.leave_tool(false); a.start("sketch"); })))); return; }
        if !drawn { self.alter_tool(|d| crate::forming::with_places(d, |h| { (h.of, h.flip) = (0, false); h.dots.clear(); })); if self.tool_step().is_some() { self.set_slot(Slot::Spots); } return; }
        let Some(of) = of else { return };
        if self.tool().is_some_and(|t| t.id == "stamp") {
            let had = self.tool_step().and_then(|s| if let Does::Stamp(q) = &s.does { Some(q.clone()) } else { None });
            if had.as_ref().is_some_and(|q| q.of != 0) { return; }
            let new = had.is_none();
            let q = app_doc::metal::Stamp { of, dots: vec![], ..had.unwrap_or_else(|| self.last.stamp.clone()) };
            if new { self.open_step("stamp", Does::Stamp(q), Some(Slot::Drawing)); } else { self.set_does(Does::Stamp(q)); self.set_slot(Slot::Drawing); }
            return;
        }
        let h = self.tool_step().and_then(|s| if let Does::Hole(h) = &s.does { Some(h.clone()) } else { None });
        if h.as_ref().is_some_and(|h| h.of != 0) { return; }
        let new = w.hole_from(of, h.clone().unwrap_or_else(|| self.last.hole.clone()));
        if h.is_some() { self.set_does(Does::Hole(new)); self.set_slot(Slot::Drawing); } else { self.open_step("hole", Does::Hole(new), Some(Slot::Drawing)); }
    }
    /// Another way to say where a plane, an axis or a point is. What was picked stays where it still fits.
    pub fn lies_as(&mut self, f: impl FnOnce(&mut Does)) {
        self.alter_tool(|d| { f(d); let n = points_of(d); if n > 0 && let Some(l) = points_mut(d) { l.truncate(n); } });
        let next = self.tool_step().and_then(|s| crate::tools::next_slot(&s.does, None));
        if let Some(s) = next { self.set_slot(s); }
    }
    pub fn copy_pick(&mut self, i: Option<usize>) { if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = i; } if let Some(w) = self.work_mut() { w.moved = true; } self.dirty = true; }
    /// Leaves the chosen copy out, or takes it in again.
    pub fn copy_out(&mut self) {
        let Some((at, _)) = self.work().and_then(|w| w.copy_now()) else { return };
        self.alter_tool(|d| if let Does::Pattern(p) = d { if let Some(i) = p.skip.iter().position(|s| *s == at) { p.skip.remove(i); } else { p.skip.push(at); p.skip.sort_unstable(); } });
    }
    pub fn copy_move(&mut self) { let Some((at, _)) = self.work().and_then(|w| w.copy_now()) else { return }; self.alter_tool(|d| if let Does::Pattern(p) = d && !p.other.iter().any(|o| o.at == at) { p.other.push(Other { at, ..Default::default() }); }); }
    /// Like the others again.
    pub fn copy_reset(&mut self) { let Some((at, _)) = self.work().and_then(|w| w.copy_now()) else { return }; self.alter_tool(|d| if let Does::Pattern(p) = d { p.other.retain(|o| o.at != at); p.skip.retain(|s| *s != at); }); }
    /// The number that a copy just got for itself waits for what is typed.
    fn copy_type(&mut self, at: (u32, u32), of: u32, key: Key) {
        let Some((id, Does::Pattern(p))) = self.tool_step().map(|s| (s.id, &s.does)) else { return };
        let Some(i) = p.other.iter().flat_map(|o| o.own.iter().map(move |q| (o.at, q))).position(|(a, q)| a == at && q.of == of && q.key == key.0 && q.no == key.1) else { return };
        let n = crate::num::doc(id, Key("own", i as u32));
        let k = crate::num::place("tool", &n);
        self.type_into(n, k, None);
    }
    /// The numbers of what is repeated, to give one of them to the chosen copy alone.
    pub fn copy_sizes(&mut self, k: u64) {
        let Some(w) = self.work() else { return };
        let (Some((at, _)), Some(Does::Pattern(p))) = (w.copy_now(), self.tool_step().map(|s| &s.does)) else { return };
        let mut l = vec![];
        for s in p.what.iter().filter_map(|id| w.part.step(*id)) {
            for (key, n) in s.numbers() {
                if matches!(key.0, "x" | "y" | "z") { continue; }
                let Ok(v) = w.vals.num(n) else { continue };
                let (id, now, taken) = (s.id, crate::tools::whole(v), p.other.iter().any(|o| o.at == at && o.own.iter().any(|q| q.of == s.id && q.key == key.0 && q.no == key.1)));
                let name = if p.what.len() > 1 { say!("{}: {}", Said::name(s.name.clone()), s.about(key).0) } else { s.about(key).0 };
                l.push(entry(None, &name, act(move |a: &mut App| { let now = now.clone(); a.alter_tool(|d| if let Does::Pattern(p) = d {
                    if !p.other.iter().any(|o| o.at == at) { p.other.push(Other { at, ..Default::default() }); }
                    if let Some(o) = p.other.iter_mut().find(|o| o.at == at) { o.own.push(Instead { of: id, key: key.0.into(), no: key.1, is: now }); }
                }); a.copy_type(at, id, key); })).value(fmt(v, 3)).off(taken));
            }
        }
        if l.is_empty() { self.tell(say!("What is repeated has no number of its own"), None); return; }
        self.open_menu(app_ui::el::To::Key(k), app_ui::el::Side::BelowEnd, l);
    }
}
