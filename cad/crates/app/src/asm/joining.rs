//! Making a joint: point at a place on one part, then at a place on another one. Which places there are comes from the true shape: the
//! middle of a hole, the end of a shaft, the middle of a face, the corners. Which kind of joint is meant is guessed, said, and can be changed.
use ecad_say::{Said, say};
use super::{Asm, Form, On, kind_name};
use crate::app::App;
use crate::kit::*;
use app_doc::app_joint::{CompId, Connector, JointId, Kind, Taken};
use app_doc::assembly::{Assembly, Grip};
use app_doc::steps::Pick;
use app_ui::geom::Pt;
use kern_math::Vec3;
use kern_occt::show::Sits;
use kern_script::kernel::EdgeKind;

/// A place of a body that a joint can take hold of, seen from the body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub at: Vec3, pub z: Vec3, pub x: Vec3, pub from: Taken, /** Which of the places of its face or edge. */ pub n: u32 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What { Face(usize), Edge(usize) }

/// A place that was pointed at: on which component, and how to find it again.
#[derive(Clone, Debug)]
pub struct Held { pub at: Connector, pub grip: Grip, pub piece: usize, pub what: What }
#[derive(Clone, Debug, Default)]
pub struct Joining {
    /// It is a motion link that is being made, and none of what follows counts.
    pub link: Option<super::linking::Linking>,
    pub first: Option<Held>,
    /// The place under the pointer, and all others it could be.
    pub hot: Option<Held>, pub near: Vec<Connector>,
    /// What the joint would be if the pointer clicked now.
    pub say: Said,
}

fn round(d: f64, hollow: bool) -> Taken { if hollow { Taken::Hole { d } } else { Taken::Shaft { d } } }
fn across(z: Vec3) -> Vec3 { [Vec3::X, Vec3::Y, Vec3::Z].into_iter().find(|v| v.dot(z).abs() < 0.9).and_then(|v| (v - z * v.dot(z)).normalized()).unwrap_or(Vec3::X) }

/// All places of a face or an edge, the most useful one first.
pub fn places(f: &Form, w: What) -> Vec<Place> {
    let (mesh, faces) = (&f.shown.seen.mesh, &f.shown.seen.faces);
    match w {
        What::Face(i) => {
            let Some(s) = faces.get(i) else { return vec![] };
            let along = |o: Vec3, axis: Vec3, from: Taken| {
                let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                for p in mesh.triangles_of(i as u32).flatten() { let t = (p - o).dot(axis); (lo, hi) = (lo.min(t), hi.max(t)); }
                if hi < lo { return vec![]; }
                let x = across(axis);
                // at its ends the axis points out of the material
                vec![Place { at: o + axis * ((lo + hi) / 2.0), z: axis, x, from, n: 0 }, Place { at: o + axis * hi, z: axis, x, from, n: 1 }, Place { at: o + axis * lo, z: -axis, x, from, n: 2 }]
            };
            match s.sits {
                Sits::Plane { n, .. } => {
                    let Some(info) = f.shown.solid.body.faces().ok().and_then(|l| l.get(i)) else { return vec![] };
                    // angles are told from its longest straight side
                    let side = f.shown.solid.body.edges().unwrap_or_default().iter().filter(|e| e.faces.contains(&i)).filter_map(|e| if let EdgeKind::Line { dir } = e.kind { Some((e.len, dir)) } else { None }).max_by(|a, b| a.0.total_cmp(&b.0));
                    vec![Place { at: info.mid, z: n, x: side.map_or_else(|| across(n), |s| s.1), from: Taken::Flat, n: 0 }]
                }
                Sits::Cylinder { o, axis, r } => along(o, axis, round(2.0 * r, s.hollow)),
                Sits::Cone { tip, axis, half } => { let mut l = along(tip, axis, Taken::Unknown); if let Some(m) = l.first() { let d = 2.0 * (m.at - tip).norm() * half.tan(); for p in &mut l { p.from = round(d, s.hollow); } } l }
                Sits::Sphere { o, r } => vec![Place { at: o, z: Vec3::Z, x: Vec3::X, from: if s.hollow { Taken::Socket { d: 2.0 * r } } else { Taken::Ball { d: 2.0 * r } }, n: 0 }],
                Sits::Torus { o, axis, .. } => vec![Place { at: o, z: axis, x: across(axis), from: Taken::Unknown, n: 0 }],
                Sits::Other => vec![Place { at: s.spot, z: s.out, x: across(s.out), from: Taken::Unknown, n: 0 }],
            }
        }
        What::Edge(i) => {
            let Some(e) = f.shown.solid.body.edges().ok().and_then(|l| l.get(i)) else { return vec![] };
            let pts = mesh.edges.get(i).map_or(&[][..], |e| &e.pts);
            match e.kind {
                EdgeKind::Circle { center, axis, r } => {
                    let flat = e.faces.iter().find_map(|k| if let Sits::Plane { n, .. } = faces.get(*k)?.sits { Some(n) } else { None }).filter(|n| n.cross(axis).norm() < 1e-6);
                    let hollow = e.faces.iter().filter_map(|k| faces.get(*k)).find(|s| !matches!(s.sits, Sits::Plane { .. })).is_some_and(|s| s.hollow);
                    let z = flat.unwrap_or(axis);
                    vec![Place { at: center, z, x: across(z), from: round(2.0 * r, hollow), n: 0 }]
                }
                EdgeKind::Line { dir } => {
                    let x = e.faces.iter().find_map(|k| if let Sits::Plane { n, .. } = faces.get(*k)?.sits { Some(n) } else { None }).unwrap_or_else(|| across(dir));
                    let mut l = vec![Place { at: e.mid, z: dir, x, from: Taken::Edge, n: 0 }];
                    if let (Some(a), Some(b)) = (pts.first(), pts.last()) { for (k, p) in [a, b].into_iter().enumerate() { l.push(Place { at: *p, z: dir, x, from: Taken::Point, n: k as u32 + 1 }); } }
                    l
                }
                EdgeKind::Other => vec![Place { at: e.mid, z: Vec3::Z, x: Vec3::X, from: Taken::Point, n: 0 }],
            }
        }
    }
}
fn pick_of(f: &Form, w: What) -> Option<Pick> { match w { What::Face(i) => f.shown.solid.faces.get(i).map(|f| Pick::Face(*f)), What::Edge(i) => app_engine::pick_edge(&f.shown.solid, i) } }
/// Finds a face or an edge again in the part as it is now.
pub(super) fn found(forms: &[Form], g: &Grip) -> Option<(usize, What)> {
    let v = crate::work::vec;
    let mut best: Option<(bool, f64, usize, What)> = None;
    let mut look = |b: usize, w: What, off: f64| { let own = g.body.is_some_and(|q| q == forms[b].shown.solid.id); if best.is_none_or(|o| (own, -off) > (o.0, -o.1)) { best = Some((own, off, b, w)); } };
    for (b, f) in forms.iter().enumerate() {
        let names = &f.shown.solid.faces;
        match g.on.as_ref()? {
            Pick::Face(want) => for (i, n) in names.iter().enumerate().filter(|n| n.1 == want) { look(b, What::Face(i), v(n.near).dist(v(want.near))); },
            Pick::Edge(want) => for (i, e) in f.shown.solid.body.edges().unwrap_or_default().iter().enumerate() {
                let (Some(p), Some(q)) = (names.get(e.faces[0]), names.get(e.faces[1])) else { continue };
                if (*p == want.a && *q == want.b) || (*p == want.b && *q == want.a) { look(b, What::Edge(i), e.mid.dist(v(want.near))); }
            },
        }
    }
    best.map(|b| (b.2, b.3))
}

impl Asm {
    pub(crate) fn held(&self, piece: usize, what: What, p: &Place) -> Option<Held> {
        let q = self.pieces.get(piece)?;
        let at = Connector::new(q.comp, q.local.point(p.at), q.local.vector(p.z), q.local.vector(p.x)).from(p.from);
        // inside another assembly the way to the part belongs to the name of the face
        let grip = Grip { body: Some(q.is().shown.solid.id), on: pick_of(q.is(), what), spot: p.n, inner: q.path.clone() };
        Some(Held { at, grip, piece, what })
    }
    /// Puts all joints back on the faces they were taken from. What is not there any more leaves its joint where it was.
    pub fn regrip(&mut self) {
        self.lost.clear();
        let mut moved = false;
        let mut first: std::collections::HashMap<(CompId, &[u32]), &super::Piece> = std::collections::HashMap::new();
        for p in &self.pieces { first.entry((p.comp, &p.path[..])).or_insert(p); }
        for (j, two) in self.doc.grips.clone() {
            let id = JointId::new(j);
            let Some(joint) = self.doc.mech.joint(id) else { continue };
            let mut to = [joint.a, joint.b];
            for (c, g) in to.iter_mut().zip(&two) {
                if g.on.is_none() { continue; }
                let Some(p) = first.get(&(c.on, &g.inner[..])) else { continue };
                match found(&p.form, g).and_then(|(b, w)| places(&p.form[b], w).into_iter().find(|q| q.n == g.spot)) {
                    Some(q) => { let n = Connector::new(c.on, p.local.point(q.at), p.local.vector(q.z), p.local.vector(q.x)).from(q.from); if n.at.dist(c.at) > 1e-9 || n.z.dist(c.z) > 1e-9 || n.x.dist(c.x) > 1e-9 || n.from != c.from { *c = n; } }
                    None => { self.lost.insert(j); }
                }
            }
            if to != [joint.a, joint.b] { moved |= self.doc.mech.edit(id, |q| { [q.a, q.b] = to; }).is_ok(); }
        }
        if moved { self.doc.mech.solve(); }
        self.regrip_cables();
    }
}

/// What a joint is held by, in words.
pub fn taken_name(t: &Taken) -> Said {
    match t {
        Taken::Hole { d } => say!("a hole of {} mm", fmt(*d, 2)), Taken::Shaft { d } => say!("a round part of {} mm", fmt(*d, 2)), Taken::Flat => say!("a flat face"), Taken::Edge => say!("an edge"), Taken::Point => say!("a corner"),
        Taken::Ball { d } => say!("a ball of {} mm", fmt(*d, 2)), Taken::Socket { d } => say!("a socket of {} mm", fmt(*d, 2)), Taken::Slot { width, .. } => say!("a slot of {} mm", fmt(*width, 2)), Taken::Thread { d, .. } => say!("a thread M{}", fmt(*d, 1)), Taken::Bolts { circle, n } => say!("{n} holes on a circle of {} mm", fmt(*circle, 1)), Taken::Unknown => say!("a place"),
    }
}
/// The document says whether all joints hold, or why not.
pub fn holds(d: &mut Assembly) -> Result<(), Said> { if d.mech.solve().ok { Ok(()) } else { Err(d.mech.state().clash.map_or_else(|| say!("The joints cannot hold together like this."), |r| r.why)) } }

impl App {
    /// Begins a joint, or ends it when one is being made.
    pub fn join_start(&mut self) {
        self.close_howto();
        self.close_stack();
        self.close_trial();
        self.asm_halt();
        let Some(a) = self.asm() else { return };
        if a.joining.as_ref().is_some_and(|j| j.link.is_none()) { self.asm_escape(); return; }
        if a.doc.mech.components().iter().filter(|c| !c.hollow).count() < 2 { self.tell(say!("A joint holds two parts together. Insert another one first."), None); return; }
        let t = self.t;
        if let Some(w) = self.work_mut() { if let Some(a) = &mut w.asm { a.sel.clear(); a.hot = None; a.list = false; (a.apart, a.apart_to, a.explode) = (0.0, 0.0, false); (a.want, a.swap, a.cables.making) = (None, None, None); a.joining = Some(Joining::default()); } w.stand(); w.paint_asm(t, false); }
        self.dirty = true;
    }
    /// The place under the pointer that a joint could take.
    pub(super) fn place_under(&self, p: Pt) -> Option<(Held, Vec<Connector>)> {
        let w = self.work()?;
        let a = w.asm.as_ref()?;
        let ((x, y), eye) = (w.local(p), w.eye());
        let (piece, what) = match w.scene.edge(&eye, x, y, 8.0, false) { Some(e) => (e.item, What::Edge(e.edge)), None => { let f = w.scene.face(&eye, x, y)?; (f.item, What::Face(f.face as usize)) } };
        let q = a.pieces.get(piece)?;
        let list = places(q.is(), what);
        let to = q.local.then(&a.doc.mech.world(q.comp).transform());
        let off = |s: &Place| { let (u, v, _) = eye.project(to.point(s.at)); (u - x).hypot(v - y) };
        // the middle of it, unless the pointer is right at another place
        let k = list.iter().enumerate().skip(1).map(|(i, s)| (i, off(s))).filter(|s| s.1 < 22.0).min_by(|a, b| a.1.total_cmp(&b.1)).filter(|s| s.1 < off(&list[0])).map_or(0, |s| s.0);
        let h = a.held(piece, what, list.get(k)?)?;
        Some((h, list.iter().filter_map(|s| Some(a.held(piece, what, s)?.at)).collect()))
    }
    pub fn joining_hover(&mut self, p: Pt) -> bool {
        if self.asm().is_none_or(|a| a.joining.is_none()) { return false; }
        if self.linking_hover(p) { return true; }
        let under = self.place_under(p);
        let t = self.t;
        let Some(w) = self.work_mut() else { return true };
        let Some(a) = &mut w.asm else { return true };
        let Some(j) = &mut a.joining else { return true };
        (j.hot, j.near) = under.map_or((None, vec![]), |(h, l)| (Some(h), l));
        j.say = match (&j.first, &j.hot) {
            (_, None) => Said::default(),
            (None, Some(h)) => taken_name(&h.at.from).large(),
            (Some(f), Some(h)) if f.at.on == h.at.on => say!("The same part. Point at another one"),
            (Some(f), Some(h)) => a.doc.mech.guess(&f.at, &h.at).first().map_or(Said::default(), |g| kind_name(&g.ask.kind).sentence().then(g.why.clone(), " ")),
        };
        w.paint_asm(t, false);
        true
    }
    pub fn joining_click(&mut self, p: Pt) -> bool {
        if self.asm().is_none_or(|a| a.joining.is_none()) { return false; }
        self.joining_hover(p);
        if self.linking_click(p) { return true; }
        let Some(j) = self.asm_mut().and_then(|a| a.joining.as_mut()) else { return true };
        let Some(h) = j.hot.clone() else { return true };
        match &j.first {
            None => { j.first = Some(h); self.dirty = true; }
            Some(f) if f.at.on == h.at.on => { j.first = Some(h); self.tell(say!("That is the same part, so the joint begins here now. Click another part next."), None); }
            Some(f) => { let f = f.clone(); self.join(f, h); }
        }
        true
    }
    /// Holds two places together, in the way that is most likely meant.
    pub fn join(&mut self, a: Held, b: Held) {
        let made = self.asm_glide(|d| {
            // two that stand fast cannot be brought together: the one that was clicked first comes off the ground
            let ground = |d: &Assembly, c: CompId| { let mut at = Some(c); while let Some(q) = at.and_then(|c| d.mech.component(c)) { if q.ground { return Some(q.id); } at = q.holder; } None };
            // what hangs on a part that stands fast, over joints, is held as well: then the one that stands by itself comes off
            let held = |d: &Assembly, c: CompId| {
                let (mut seen, mut open) = (std::collections::BTreeSet::from([c]), vec![c]);
                while let Some(c) = open.pop() {
                    if let Some(g) = ground(d, c) { return Some(g); }
                    for j in d.mech.joints().iter().filter(|j| j.on) { for (p, q) in [(j.a.on, j.b.on), (j.b.on, j.a.on)] { if p == c && seen.insert(q) { open.push(q); } } }
                }
                None
            };
            match (ground(d, a.at.on), ground(d, b.at.on)) {
                (Some(x), Some(y)) if x != y => { d.mech.set_ground(x, false).ok(); }
                (Some(x), None) if held(d, b.at.on).is_some_and(|y| y != x) => { d.mech.set_ground(x, false).ok(); }
                (None, Some(y)) if held(d, a.at.on).is_some_and(|x| x != y) => { d.mech.set_ground(y, false).ok(); }
                _ => {}
            }
            let (list, mut no) = (d.mech.guess(&a.at, &b.at), None);
            for g in list {
                let name = d.free_joint(kind_name(&g.ask.kind).english());
                // the guess may have put the sides the other way round
                let two = if g.ask.a.on == a.at.on { [a.grip.clone(), b.grip.clone()] } else { [b.grip.clone(), a.grip.clone()] };
                match d.mech.add(g.ask.name(name)) { Ok(r) => { d.grips.insert(r.id.number(), two); return Ok(r.id); } Err(e) => { no.get_or_insert(e.why); } }
            }
            Err(no.unwrap_or_else(|| say!("These two places cannot be joined.")))
        });
        let Some(id) = made else { if let Some(j) = self.asm_mut().and_then(|a| a.joining.as_mut()) { j.first = None; } return };
        if let Some(a) = self.asm_mut() { a.joining = None; }
        self.right = true;
        self.sized();
        self.asm_pick(Some(On::Joint(id)), false);
    }

    /// Another kind of joint between the same two places.
    pub fn joint_kind(&mut self, id: JointId, kind: Kind) {
        self.asm_glide(|d| {
            let Some(j) = d.mech.joint(id).cloned() else { return Err(say!("This joint is not there any more")) };
            // the last ones are what joints were called up to 0.7.0
            let own = super::KINDS.iter().map(kind_name).chain(["Fixed", "Turns", "Slides", "Turns and slides", "Lies flat", "Pin in a slot"].map(Said::same)).any(|k| j.name.strip_prefix(k.english()).is_some_and(|r| r.trim().parse::<u32>().is_ok() || r.is_empty()));
            let name = if own { d.free_joint(kind_name(&kind).english()) } else { j.name.clone() };
            d.mech.edit(id, |j| { j.kind = kind; j.name = name; }).map_err(|e| e.why)?;
            holds(d)
        });
    }
    pub fn joint_flip(&mut self, id: JointId) { self.joint_edit(id, |j| j.flip = !j.flip); }
    pub fn joint_quarter(&mut self, id: JointId) { self.joint_edit(id, |j| j.start = (j.start + 90.0).rem_euclid(360.0)); }
    /// The second part comes to the first one, and the other way round.
    pub fn joint_edit(&mut self, id: JointId, f: impl FnOnce(&mut app_doc::app_joint::Joint)) { self.asm_glide(|d| { d.mech.edit(id, f).map_err(|e| e.why)?; holds(d) }); }
    pub fn joint_on(&mut self, id: JointId) { self.asm_glide(|d| { let on = d.mech.joint(id).is_some_and(|j| j.on); d.mech.set_on(id, !on).map_err(|e| e.why)?; holds(d) }); }
    /// Lets go of two parts at once, or holds them as they stand now.
    pub fn joint_limits(&mut self, id: JointId, k: u8) {
        let Some(a) = self.asm() else { return };
        let Some(v) = a.doc.mech.joint(id).and_then(|j| Some((j.values().get(k as usize)?.clone(), j.kind.values().get(k as usize)?.0))) else { return };
        let (v, unit) = v;
        let far = if unit == app_doc::app_joint::Unit::Degrees { 90.0 } else { (a.doc.mech.size() * 0.1).round().max(5.0) };
        let has = v.lo.is_some() || v.hi.is_some();
        self.asm_edit(|d| d.mech.set_limits(id.val(k), (!has).then_some((v.now - far).round()), (!has).then_some((v.now + far).round())).map_err(|e| e.why));
    }
    /// Which components a joint can be told to hold on to.
    pub fn joint_hold(&mut self, id: JointId, k: u8) { self.asm_edit(|d| { let v = d.mech.joint(id).and_then(|j| j.values().get(k as usize).cloned()).ok_or(say!("This joint is not there any more"))?; d.mech.set_drive(id.val(k), if v.drive.is_some() { None } else { Some(v.now) }).map_err(|e| e.why) }); }
    pub fn joint_menu(&mut self, id: JointId) {
        self.asm_pick(Some(On::Joint(id)), false);
        let Some(j) = self.mech().and_then(|m| m.joint(id)) else { return };
        let on = j.on;
        let l = vec![entry(Some("play"), say!("Show how it moves"), act(move |a| a.show_joint(id))).key("Enter"), entry(Some("flip"), say!("Turn it over"), act(move |a| a.joint_flip(id))), entry(Some("angle"), say!("A quarter turn"), act(move |a| a.joint_quarter(id))),
            divider(), entry(Some("text"), say!("Rename"), act(move |a| a.rename(crate::app::Named::Joint(id.number())))).key("F2"), entry(Some(if on { "pause" } else { "play" }), if on { say!("Switch it off") } else { say!("Switch it on") }, act(move |a| a.joint_on(id))), entry(Some("trash"), say!("Delete"), act(|a| a.asm_delete())).key("Del")];
        let at = self.pointer;
        self.menu_at(at, l);
    }
}
