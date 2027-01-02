//! The tools for plastic parts at work in the window. The places they need mostly lie between two closed halves where nobody can click, so a
//! click anywhere near does it: it goes to the rim behind it, and the half in front steps back while the tool is open.
use ecad_say::{Said, say};
use crate::app::App;
use crate::tools::{Slot, whole};
use crate::work::Work;
use crate::worker::Shown;
use app_doc::names::Edge;
use app_doc::plastic::{Plastic, Seat, Way, What};
use app_doc::steps::{Does, On, Spot};
use app_engine::Worked;
use app_stage::Ray;
use app_ui::el::Mods;
use app_ui::geom::Pt;
use kern_math::{Vec2, Vec3};
use kern_occt::show::Sits;
use kern_script::kernel::EdgeKind;

/// The kinds and the tools that make them.
pub const TOOLS: [(&str, What); 6] = [("boss", What::Boss), ("snapfit", What::Snap), ("lip", What::Lip), ("livinghinge", What::Hinge), ("vent", What::Vent), ("feet", What::Foot)];
pub fn tool_of(w: &What) -> &'static str { TOOLS.iter().find(|t| t.1 == *w).map_or("boss", |t| t.0) }
pub fn kind_of(id: &str) -> Option<What> { TOOLS.iter().find(|t| t.0 == id).map(|t| t.1.clone()) }

/// Two halves lie on each other here: the faces of both, a point of the plane and its direction, from the first half to the second.
#[derive(Clone, Copy, Debug)]
pub struct Seam { pub a: usize, pub face: usize, pub b: usize, pub o: Vec3, pub n: Vec3, pub wide: f64 }

/// An edge inside along a seam, where a hook can stand.
#[derive(Clone, Debug)]
pub struct Rim { pub edge: Edge, pub kind: EdgeKind, pub mid: Vec3, pub len: f64, pub pts: Vec<Vec3>, pub n: Vec3 }

impl Rim {
    /// A place on it, this far from its middle, and the way it runs there.
    pub fn at(&self, along: f64) -> (Vec3, Vec3) {
        match self.kind {
            EdgeKind::Circle { center, axis, r } => { let (x, a) = (self.mid - center, along / r); let p = center + x * a.cos() + axis.cross(x) * a.sin(); (p, axis.cross(p - center) / r) }
            EdgeKind::Line { dir } => (self.mid + dir * along, dir),
            EdgeKind::Other => (self.mid, Vec3::X),
        }
    }
    /// How far from its middle it is nearest to a place.
    pub fn along(&self, p: Vec3) -> f64 {
        match self.kind {
            EdgeKind::Circle { center, axis, r } => { let (x, d) = (self.mid - center, p - center); let d = d - axis * d.dot(axis); d.dot(axis.cross(x)).atan2(d.dot(x)) * r }
            EdgeKind::Line { dir } => (p - self.mid).dot(dir).clamp(-self.len / 2.0, self.len / 2.0),
            EdgeKind::Other => 0.0,
        }
    }
    /// How far it is from a place, seen along the way the halves come apart.
    fn off(&self, p: Vec3) -> f64 { let d = p - self.at(self.along(p)).0; (d - self.n * d.dot(self.n)).norm() }
    /// Goes all the way round.
    pub fn round(&self) -> bool { matches!(self.kind, EdgeKind::Circle { r, .. } if (self.len - std::f64::consts::TAU * r).abs() < 1e-3) }
}

fn out_at(q: &Sits, p: Vec3, like: Vec3) -> Option<Vec3> {
    let n = match *q { Sits::Plane { n, .. } => n, Sits::Cylinder { o, axis, .. } => { let d = p - o; (d - axis * d.dot(axis)).normalized()? } _ => return None };
    Some(if n.dot(like) < 0.0 { -n } else { n })
}

impl Work {
    /// The bodies without what the open tool has made of them.
    fn halves(&self) -> &[Shown] { if self.holds() && !self.before.is_empty() { &self.before } else { &self.shown } }

    /// Where halves lie on each other, the widest place first. The first half is the one that looks up, as far as any does.
    pub fn seams(&self) -> Vec<Seam> {
        let all = self.halves();
        let flat: Vec<Vec<(usize, Vec3, Vec3, kern_math::Aabb3)>> = all.iter().map(|s| {
            if s.solid.body.sheet { return vec![]; }
            let Ok(l) = s.solid.body.faces() else { return vec![] };
            s.seen.faces.iter().enumerate().filter_map(|(i, f)| if let Sits::Plane { o, n } = f.sits { Some((i, o, n, l.get(i)?.bounds)) } else { None }).collect()
        }).collect();
        let mut out: Vec<Seam> = vec![];
        for (a, x) in flat.iter().enumerate() {
            for (b, y) in flat.iter().enumerate().filter(|q| q.0 != a) {
                for (face, o, n, q) in x {
                    let up = if n.z.abs() > 1e-6 { n.z } else if n.y.abs() > 1e-6 { -n.y } else { n.x };
                    if up < 0.0 { continue; }
                    let m = |k: fn(&Vec3) -> f64, u: &kern_math::Aabb3, v: &kern_math::Aabb3| (k(&u.max).min(k(&v.max)) - k(&u.min).max(k(&v.min))).max(-1.0);
                    for (_, p, m2, r) in y {
                        if m2.dot(*n) > -1.0 + 1e-6 || (*p - *o).dot(*n).abs() > 1e-3 { continue; }
                        let d = [m(|v| v.x, q, r), m(|v| v.y, q, r), m(|v| v.z, q, r)];
                        if d.iter().any(|d| *d < -0.5) { continue; }
                        let size = q.size();
                        let wide = [size.x * size.y, size.y * size.z, size.z * size.x].into_iter().fold(0.0, f64::max);
                        if !out.iter().any(|s| s.a == a && s.face == *face && s.b == b) { out.push(Seam { a, face: *face, b, o: *o, n: *n, wide }); }
                    }
                }
            }
        }
        out.sort_by(|x, y| y.wide.total_cmp(&x.wide));
        out
    }

    /// The edges inside along every seam.
    pub fn hook_rims(&self) -> Vec<Rim> {
        let all = self.halves();
        let mut out: Vec<Rim> = vec![];
        for q in self.seams() {
            let s = &all[q.a];
            let Ok(edges) = s.solid.body.edges() else { continue };
            for (i, e) in edges.iter().enumerate() {
                let Some(k) = e.faces.iter().position(|f| *f == q.face) else { continue };
                let other = e.faces[1 - k];
                if other == q.face || e.len < 4.0 || matches!(e.kind, EdgeKind::Other) { continue; }
                let Some(pts) = s.seen.mesh.edges.get(i).map(|l| l.pts.clone()) else { continue };
                // the mesh knows where the middle of an arc is, the engine takes the same one
                let mid = if matches!(e.kind, EdgeKind::Circle { .. }) { let t = kern_occt::show::trace(&s.solid.body, i); if t.len() > 2 { t[t.len() / 2] } else { e.mid } } else { e.mid };
                let f = &s.seen.faces[other];
                let like = if f.hollow { if let Sits::Cylinder { o, .. } = f.sits { o - mid } else { f.out } } else if let Sits::Cylinder { o, .. } = f.sits { mid - o } else { f.out };
                let Some(w) = out_at(&f.sits, mid, like) else { continue };
                if w.dot(q.n).abs() > 0.1 { continue; }
                // inside, the wall across looks at it
                let o = mid - q.n * 0.4 + w * 0.02;
                if s.seen.mesh.ray(Ray { o, d: w }, None).is_none() { continue; }
                let Some(app_doc::steps::Pick::Edge(edge)) = app_engine::pick_edge(&s.solid, i) else { continue };
                if !out.iter().any(|r| r.edge == edge) { out.push(Rim { edge, kind: e.kind, mid, len: e.len, pts, n: q.n }); }
            }
        }
        out
    }

    /// The place on a rim that a click means, lined up with the middle and with the other hooks.
    pub fn rim_near(&self, p: Vec3, free: bool, not: Option<usize>) -> Option<(Rim, f64)> {
        let r = self.hook_rims().into_iter().min_by(|a, b| a.off(p).total_cmp(&b.off(p)))?;
        let raw = r.along(p);
        let near = self.eye().pixel(p) * 9.0;
        let mut marks = vec![0.0];
        for (i, q) in self.hooks().into_iter().enumerate() { if Some(i) != not && let Some(q) = q { let a = r.along(q.0); if a.abs() < r.len / 2.0 - 1e-6 { marks.push(a); } } }
        let a = if free { (raw * 10.0).round() / 10.0 } else { marks.into_iter().filter(|m| (m - raw).abs() < near).min_by(|a, b| (a - raw).abs().total_cmp(&(b - raw).abs())).unwrap_or(raw.round()) };
        // a hook has to stand on the edge with all of its width
        let w = self.worked().and_then(|w| w.size("w")).unwrap_or(6.0);
        let most = if r.round() { f64::INFINITY } else { (r.len / 2.0 - w / 2.0 - 0.5).max(0.0) };
        Some((r, a.clamp(-most, most)))
    }

    /// The hooks of the open step: where they stand, and the way the rim runs there.
    pub fn hooks(&self) -> Vec<Option<(Vec3, Vec3)>> {
        let Some(Does::Plastic(q)) = self.tool.as_ref().and_then(|t| t.step).and_then(|id| self.part.step(id)).map(|s| &s.does) else { return vec![] };
        if q.seats.is_empty() { return vec![]; }
        let all = self.hook_rims();
        q.seats.iter().map(|s| { let r = all.iter().find(|r| same(&r.edge, &s.edge))?; Some(r.at(self.vals.num(&s.along).ok()?)) }).collect()
    }
    /// The hook at the pointer.
    pub fn stand_near(&self, p: Pt) -> Option<usize> { self.hooks().into_iter().enumerate().filter_map(|(i, s)| { let d = (self.seen_at(s?.0) - p).len(); (d < 14.0).then_some((d, i)) }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1) }

    /// One hook on each side with room for it, more on long ones, three on a round rim.
    pub fn seats_all_round(&self) -> Vec<Seat> {
        let all = self.hook_rims();
        let long = all.iter().map(|r| r.len).fold(0.0, f64::max);
        let w = self.worked().and_then(|w| w.size("w")).unwrap_or(6.0);
        let mut out = vec![];
        for r in all.iter().filter(|r| r.round() || matches!(r.kind, EdgeKind::Line { .. }) && r.len >= (0.35 * long).min(30.0).max(2.0 * w)).take(12) {
            let n = if r.round() { ((r.len / 70.0).round() as usize).clamp(3, 8) } else { ((r.len / 90.0).round() as usize).clamp(1, 6) };
            for i in 0..n { let a = if r.round() { i as f64 / n as f64 - if n % 2 == 0 { 0.5 } else { (n - 1) as f64 / (2 * n) as f64 } } else { (i as f64 + 0.5) / n as f64 - 0.5 } * r.len; out.push(Seat { edge: r.edge, along: whole(a) }); }
        }
        out
    }

    /// The face behind the outside of a closed wall, seen from a place on it.
    fn inside_of(&self, f: &app_doc::Face, p: Vec3) -> Option<app_doc::Face> {
        let (s, i) = self.face_was(f)?;
        let out = s.seen.faces[i].out;
        let hit = s.seen.mesh.ray(Ray { o: p - out * 0.01, d: -out }, None)?;
        let k = hit.face as usize;
        let Sits::Plane { n, .. } = s.seen.faces.get(k)?.sits else { return None };
        // something stands across the room behind it: this is a closed case, and the boss belongs inside
        let closed = self.halves().iter().any(|q| q.seen.mesh.ray(Ray { o: hit.p - out * 0.05, d: -out }, None).is_some());
        (n.dot(out) < -0.999 && closed && hit.t < 12.0).then(|| s.solid.faces.get(k).copied()).flatten()
    }

    /// Where a boss fits into each corner of the face it stands on.
    pub fn corners_of(&self, on: &On, r: f64) -> Vec<Vec2> {
        let (On::Face(f), Some(fr)) = (on, self.frame(on)) else { return vec![] };
        let Some((s, i)) = self.face_was(f) else { return vec![] };
        let mesh = &s.seen.mesh;
        let pts: Vec<Vec2> = mesh.edges.iter().filter(|e| e.faces.contains(&(i as u32))).flat_map(|e| e.pts.iter()).map(|p| { let q = fr.to_local(*p); Vec2::new(q.x, q.y) }).collect();
        let (lo, hi) = pts.iter().fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(a, b), p| (Vec2::new(a.x.min(p.x), a.y.min(p.y)), Vec2::new(b.x.max(p.x), b.y.max(p.y))));
        if lo.x > hi.x { return vec![]; }
        let fits = |c: Vec2| (0..8).all(|k| { let a = k as f64 * std::f64::consts::FRAC_PI_4; let o = fr.to_world(Vec3::new(c.x + r * a.cos(), c.y + r * a.sin(), 0.5)); mesh.ray(Ray { o, d: -fr.z() }, None).is_some_and(|h| h.face as usize == i) });
        let mut out: Vec<Vec2> = vec![];
        for (x, sx) in [(lo.x, 1.0), (hi.x, -1.0)] { for (y, sy) in [(lo.y, 1.0), (hi.y, -1.0)] {
            let c = (0..60).map(|k| r + k as f64 * 0.5).map(|d| Vec2::new(x + sx * d, y + sy * d)).find(|c| fits(*c)).map(|c| Vec2::new((c.x * 2.0).round() / 2.0, (c.y * 2.0).round() / 2.0));
            if let Some(c) = c && !out.iter().any(|q| q.dist(c) < 2.0 * r + 1.0) { out.push(c); }
        } }
        out
    }

    /// What the engine has worked out for the plastic step in hand.
    pub fn worked(&self) -> Option<&Worked> { let id = self.tool.as_ref()?.step?; self.worked_by(id) }
    pub fn worked_by(&self, id: u32) -> Option<&Worked> { self.built.as_ref()?.step(id)?.did.worked.as_deref() }

    /// The half that lies in front of what the open tool makes, seen from here.
    fn in_front(&self) -> Option<app_doc::names::Body> {
        if !self.tool.as_ref().is_some_and(|t| matches!(t.id, "boss" | "snapfit" | "lip")) { return None; }
        let q = *self.seams().first()?;
        let k = if (self.eye().at - q.o).dot(q.n) > 0.0 { q.b } else { q.a };
        Some(self.halves().get(k)?.solid.id)
    }
    /// Lets that half step back, also when the view was turned. True if something has changed.
    pub fn open_up(&mut self, at_once: bool) -> bool {
        let clear = self.in_front();
        if clear.is_none() && !self.opened { return false; }
        self.opened = clear.is_some();
        let mut new = false;
        for (i, s) in self.shown.iter().enumerate() {
            let Some(q) = self.scene.items.get_mut(i) else { continue };
            let faint = clear == Some(s.solid.id);
            if q.faint != faint { q.faint = faint; new = true; if at_once { q.alpha = q.goal(); } }
        }
        self.moved |= new;
        new
    }
}

/// The same edge, also when what was made of it has given it another middle.
fn same(a: &Edge, b: &Edge) -> bool { a == b || (a.a == b.a && a.b == b.b || a.a == b.b && a.b == b.a) && (0..3).map(|i| (a.near[i] - b.near[i]).powi(2)).sum::<f64>() < 1.0 }

impl App {
    /// A tool for plastic parts comes into the hand. What can be found out is filled in at once.
    pub fn begin_plastic(&mut self, id: &'static str, what: What, on: Option<On>, at: Option<Vec3>) {
        let base = self.last.plastic.iter().find(|q| q.what == what).cloned().unwrap_or_else(|| Plastic { way: self.last.way.clone(), ..Plastic::new(what.clone()) });
        let mut q = Plastic { way: self.last.way.clone(), ..base };
        let Some(w) = self.work() else { return };
        if matches!(what, What::Snap | What::Lip) {
            let seams = w.seams();
            if seams.is_empty() {
                let many = w.shown.len() > 1;
                self.tell(if many { say!("The halves have to lie on each other, flat on flat. Move one onto the other first") } else { say!("This joins two halves. Cut the part in two first") }, Some(if many { (say!("Move"), crate::kit::act(|a: &mut App| a.start("move"))) } else { (say!("Split"), crate::kit::act(|a: &mut App| a.start("split"))) }));
                return;
            }
            if what == What::Snap { q.seats = w.seats_all_round(); if let Some(p) = at && let Some((r, a)) = w.rim_near(p, false, None) { q.seats = vec![Seat { edge: r.edge, along: whole(a) }]; } }
            else { let s = seams[0]; q.on = w.shown[s.a].solid.faces.get(s.face).map_or(On::Top, |f| On::Face(*f)); }
            let slot = if what == What::Snap { Slot::Edges } else { Slot::On };
            self.open_step(id, Does::Plastic(q), Some(slot));
            return;
        }
        if what == What::Foot {
            // what the part stands on
            let low = w.shown.iter().filter(|s| !s.solid.body.sheet).flat_map(|s| s.seen.faces.iter().zip(s.solid.faces.iter())).filter(|(f, _)| matches!(f.sits, Sits::Plane { n, .. } if n.z < -0.999)).min_by(|a, b| a.0.spot.z.total_cmp(&b.0.spot.z)).map(|(_, f)| On::Face(*f));
            let face = |o: &On| matches!(o, On::Face(_));
            if let Some(on) = on.filter(face).or(low) { self.open_step(id, Does::Plastic(Plastic { on, ..q }), Some(Slot::On)); } else { self.look_only(id, Some(Slot::On)); }
            // they are below, so the view goes there and comes back afterwards
            let (now, ms) = (self.clock, self.flight());
            if let Some(w) = self.work_mut() && w.flight_end().pitch > -0.2 { let was = w.flight_end(); let to = w.best(was.yaw, -0.45, was.fov); w.fly(to, now, ms); if let Some(t) = &mut w.tool { t.from = Some((was, to)); } }
            return;
        }
        self.look_only(id, Some(Slot::Spots));
        if let (Some(On::Face(f)), Some(p)) = (on, at) { self.put_plastic(&f, p, false); }
    }

    /// A click while one of these tools is open. Places come from here, everything else from the usual fields.
    pub fn plastic_click(&mut self, p: Pt, m: Mods) {
        let Some(w) = self.work() else { return };
        let Some(t) = &w.tool else { return };
        let Some(what) = kind_of(t.id) else { return };
        match what {
            What::Snap => {
                if let Some(i) = w.stand_near(p) { if t.was == Some(i) { self.drop_place(i); } else if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); } return; }
                let Some(u) = w.under(p, true, false) else { return };
                let Some((r, a)) = w.rim_near(u.at, m.alt, None) else { self.tell(say!("No half lies against the part here"), None); return };
                let seat = Seat { edge: r.edge, along: whole(a) };
                let mut n = 0;
                self.alter_tool(|d| if let Does::Plastic(q) = d { q.seats.push(seat.clone()); n = q.seats.len() - 1; });
                if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { (t.spot, t.next) = (Some(n), None); t.guides.clear(); }
            }
            What::Lip | What::Foot => {
                let Some(u) = w.under(p, false, false) else { return };
                let crate::work::Sel::Face(f) = &u.what else { return };
                // the rim lies hidden between the halves, so any place on either of them means it
                let on = if what == What::Lip { let id = w.shown.get(u.body).map(|s| s.solid.id); let all = w.seams(); let h = w.halves(); all.iter().find(|s| [s.a, s.b].iter().any(|k| h.get(*k).map(|s| s.solid.id) == id)).and_then(|s| h[s.a].solid.faces.get(s.face)).map(|f| On::Face(*f)) } else { w.is_flat(f).then_some(On::Face(*f)) };
                let Some(on) = on else { self.tell(if what == What::Lip { say!("Click one of the two halves") } else { say!("Feet need a flat face") }, None); return };
                if t.step.is_some() { self.alter_tool(|d| if let Does::Plastic(q) = d { q.on = on.clone(); }); } else { let q = Plastic { on, way: self.last.way.clone(), ..Plastic::new(what) }; self.open_step(tool_of(&q.what), Does::Plastic(q), Some(Slot::On)); }
            }
            _ => {
                if let Some(i) = w.place_near(p) { if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); } return; }
                let Some(u) = w.under(p, false, false) else { return };
                let crate::work::Sel::Face(f) = u.what else { return };
                self.put_plastic(&f, u.at, m.alt);
            }
        }
    }
    /// Puts a boss, a vent or a living hinge where a face was clicked.
    fn put_plastic(&mut self, f: &app_doc::Face, at: Vec3, free: bool) {
        let Some(w) = self.work() else { return };
        let Some(t) = &w.tool else { return };
        let (id, Some(what)) = (t.id, kind_of(t.id)) else { return };
        let Some((on, q)) = w.plastic_spot(&what, f, at, free) else { self.tell(say!("This needs a flat face"), None); return };
        let spot = Spot { x: whole(q.0.x), y: whole(q.0.y) };
        let many = what == What::Boss;
        let same = match self.tool_step().map(|s| &s.does) { Some(Does::Plastic(p)) => !many || p.spots.is_empty() || p.on == on || w.frame(&p.on).zip(w.frame(&on)).is_some_and(|(a, b)| a.origin().dist(b.origin()) < 1e-6 && a.z().dist(b.z()) < 1e-9), _ => false };
        if t.step.is_some() && same {
            let mut n = 0;
            self.alter_tool(|d| if let Does::Plastic(p) = d { if !many { p.spots.clear(); } if p.spots.is_empty() { p.on = on.clone(); } p.spots.push(spot.clone()); n = p.spots.len() - 1; });
            if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(n); }
        } else {
            // bosses on another face are a step of their own, with the same settings
            let base = match self.tool_step().map(|s| &s.does) { Some(Does::Plastic(p)) => p.clone(), _ => self.last.plastic.iter().find(|q| q.what == what).cloned().unwrap_or_else(|| Plastic { way: self.last.way.clone(), ..Plastic::new(what.clone()) }) };
            if t.step.is_some() { self.leave_tool(true); }
            self.open_step(id, Does::Plastic(Plastic { on, spots: vec![spot], ..base }), Some(Slot::Spots));
        }
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.ghost = None; t.guides.clear(); }
    }
    /// Takes out a place or a hook.
    pub fn drop_place(&mut self, i: usize) {
        self.alter_tool(|d| if let Does::Plastic(q) = d { if q.what == What::Snap { if i < q.seats.len() { q.seats.remove(i); } } else if i < q.spots.len() { q.spots.remove(i); } });
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { (t.spot, t.was) = (None, None); }
    }
    pub fn plastic_hover(&mut self, p: Pt, m: Mods) {
        let Some(w) = self.work_mut() else { return };
        let Some(what) = w.tool.as_ref().and_then(|t| kind_of(t.id)) else { return };
        let (mut ghost, mut guides, mut next) = (None, vec![], None);
        if what == What::Snap {
            if w.stand_near(p).is_none() && let Some(u) = w.under(p, true, false) && let Some((r, a)) = w.rim_near(u.at, m.alt, None) {
                let (q, t) = r.at(a);
                let half = w.worked().and_then(|w| w.size("w")).unwrap_or(6.0) / 2.0;
                (next, guides) = (Some(q), vec![vec![q - t * half, q + t * half]]);
            }
        } else if w.place_near(p).is_none() && let Some(u) = w.under(p, false, false) && let crate::work::Sel::Face(f) = &u.what && let Some((on, (q, g))) = w.plastic_spot(&what, f, u.at, m.alt) { (ghost, guides) = (Some((on, q)), g); }
        if let Some(t) = &mut w.tool { (t.ghost, t.guides, t.next) = (ghost, guides, next); }
        w.moved = true;
    }
    /// A press on a place or a hook takes it along.
    pub fn plastic_down(&mut self, p: Pt) -> bool {
        let Some(w) = self.work_mut() else { return false };
        let i = if w.tool.as_ref().is_some_and(|t| t.id == "snapfit") { w.stand_near(p) } else { w.place_near(p) };
        if i.is_some() && let Some(t) = &mut w.tool { (t.was, t.spot, t.next, t.ghost) = (t.spot, i, None, None); }
        i.is_some()
    }
    pub fn plastic_drag(&mut self, p: Pt, free: bool) {
        let Some(w) = self.work_mut() else { return };
        let Some((Some(i), Some(id))) = w.tool.as_ref().map(|t| (t.spot, t.step)) else { return };
        let Some(Does::Plastic(q)) = w.part.step(id).map(|s| &s.does) else { return };
        if q.what == What::Snap {
            // along every rim there is, the one nearest to the pointer
            let Some((_, at)) = w.hook_rims().iter().filter_map(|r| w.near_line(p, &r.pts)).min_by(|a, b| a.0.total_cmp(&b.0)) else { return };
            let Some((r, a)) = w.rim_near(at, free, Some(i)) else { return };
            self.change(true, |p| { if let Some(Does::Plastic(q)) = p.step_mut(id).map(|s| &mut s.does) && let Some(s) = q.seats.get_mut(i) { *s = Seat { edge: r.edge, along: whole(a) }; } Ok(()) }).ok();
            return;
        }
        let Some(f) = w.frame(&q.on) else { return };
        let Some((at, _)) = w.on_flat(p, &f) else { return };
        let (at, g) = w.snap(&q.on.clone(), &f, at, free, Some(i));
        if let Some(t) = &mut w.tool { t.guides = g; }
        self.change(true, |p| { if let Some(Does::Plastic(q)) = p.step_mut(id).map(|s| &mut s.does) && let Some(s) = q.spots.get_mut(i) { *s = Spot { x: whole(at.x), y: whole(at.y) }; } Ok(()) }).ok();
    }
    /// Counts with another plastic, and makes the part of it.
    pub fn plastic_is(&mut self, id: &'static str) {
        let of = self.work().and_then(Work::worked).map(|w| w.bodies.clone()).unwrap_or_default();
        self.change(false, |p| { let mut all = of.is_empty(); for b in &of { match p.bodies.get_mut(b).filter(|l| !l.material.is_empty()) { Some(l) => l.material = id.into(), None => all = true } } if all { p.material = id.into(); } Ok(()) }).ok();
    }
    pub fn plastic_way(&mut self, way: Way) { self.last.way = way.clone(); self.alter_tool(|d| if let Does::Plastic(q) = d { q.way = way.clone(); }); }
    pub fn hooks_all_round(&mut self) { let Some(l) = self.work().map(Work::seats_all_round) else { return }; self.alter_tool(|d| if let Does::Plastic(q) = d { q.seats = l.clone(); }); if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; } }
    /// A boss in each corner, as far as there is room.
    pub fn bosses_in_corners(&mut self) {
        let Some(w) = self.work() else { return };
        let Some(Does::Plastic(q)) = self.tool_step().map(|s| &s.does) else { return };
        let (d, reach) = w.worked().map_or((7.0, 3.0), |k| (k.size("d").unwrap_or(7.0), if k.size("n").unwrap_or(0.0) > 0.0 { k.size("reach").unwrap_or(3.0) } else { 0.0 }));
        let l = w.corners_of(&q.on, d / 2.0 + reach + 0.5);
        if l.is_empty() { self.tell(say!("There is no room in the corners"), None); return; }
        self.alter_tool(|d| if let Does::Plastic(q) = d { q.spots = l.iter().map(|p| Spot { x: whole(p.x), y: whole(p.y) }).collect(); });
    }
}

impl Work {
    /// Where on which face a click puts something, lined up.
    #[allow(clippy::type_complexity)]
    fn plastic_spot(&self, what: &What, f: &app_doc::Face, at: Vec3, free: bool) -> Option<(On, (Vec2, Vec<Vec<Vec3>>))> {
        let f = if *what == What::Boss { self.inside_of(f, at).unwrap_or(*f) } else { *f };
        let on = On::Face(f);
        let fr = self.frame(&on)?;
        let q = fr.to_local(at);
        let s = self.snap(&on, &fr, Vec2::new(q.x, q.y), free, None);
        Some((on, s))
    }
    /// A place of the open step near the pointer.
    pub fn place_near(&self, p: Pt) -> Option<usize> {
        let Does::Plastic(q) = &self.part.step(self.tool.as_ref()?.step?)?.does else { return None };
        (0..q.spots.len()).filter_map(|i| { let d = (self.seen_at(self.place_at(q, i)?) - p).len(); (d < 11.0).then_some((d, i)) }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    pub fn place_at(&self, q: &Plastic, i: usize) -> Option<Vec3> { let f = self.frame(&q.on)?; let s = q.spots.get(i)?; Some(f.to_world(Vec3::new(self.vals.num(&s.x).ok()?, self.vals.num(&s.y).ok()?, 0.0))) }
}

/// What a click is for.
pub fn asks(k: &What) -> Said {
    match k { What::Boss => say!("Click the floor inside where a screw should go"), What::Snap => say!("Click along the line between the two halves, where a hook should be"), What::Lip => say!("Click one of the two halves"), What::Hinge => say!("Click the plate where it should fold"), What::Vent => say!("Click the wall where air should go through"), What::Foot => say!("Click the face it stands on") }
}

/// Whether it looks at first sight as if it had walls around a room. It decides only whether these tools stand in the bar; all of them are in "All tools".
pub fn looks_hollow(s: &app_engine::Seen) -> bool {
    let mut n = 0;
    for f in s.faces.iter().take(400) {
        let round = match f.sits { Sits::Plane { .. } => false, Sits::Cylinder { r, .. } if f.hollow && r > 8.0 => true, _ => continue };
        let thin = s.mesh.ray(Ray { o: f.spot - f.out * 0.01, d: -f.out }, None).is_some_and(|h| h.t < 8.0);
        if thin && s.mesh.ray(Ray { o: f.spot + f.out * 0.01, d: f.out }, None).is_some_and(|h| h.t > 5.0) { n += if round { 3 } else { 1 }; }
        if n >= 3 { return true; }
    }
    false
}
