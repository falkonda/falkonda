//! The tool that screws an assembly together. It fills every empty hole at once, drills where two parts only lie on each other, and keeps
//! what is in fitting when a part changes. The looking is done in `asm::fasten`.
use ecad_say::{Said, say};
use crate::app::App;
use crate::asm::fasten::{Ask, Bore, Empty, Found, Hold, Look as Looks, Norms, Stack, Style};
use crate::asm::fitting::{Aim, Axis, Plan};
use crate::asm::{Asm, On};
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::marks::{Ink, Plate};
use crate::view::right::{frame, title};
use crate::work::Work;
use app_doc::app_joint::{CompId, Connector, Kind};
use app_doc::assembly::{Grip, Of, plain_name};
use app_doc::norms::family;
use app_doc::steps::{Does, Hole, Num, On as Flat, Spot};
use app_ui::el::{Cursor, Put, Side, To, col, icon, row};
use app_ui::geom::{Pt, pt};
use kern_math::Vec3;
use kern_occt::show::Sits;
use std::collections::BTreeSet;

/// The kinds that a hole can get instead.
const KINDS: [&str; 5] = ["iso4762", "iso7380", "iso4017", "iso10642", "iso8734"];
/// The same for a hole in inches.
const KINDS_IN: [&str; 3] = ["b18.3", "b18.3f", "iso8734"];
const SIZES: [&str; 5] = ["M3", "M4", "M5", "M6", "M8"];
/// So many are drawn with their outline, the others as a dot.
const DRAWN: usize = 60;

/// The sheet while it is open.
pub struct Fasten {
    work: u32,
    /// Lines of the list that were switched, on or off.
    turned: BTreeSet<((Said, Said), bool)>,
    /// Kinds that were chosen for single holes, by where these open.
    own: Vec<(Vec3, &'static str)>,
    hot: Option<Hot>,
}
#[derive(Clone)]
enum Hot { Hole(Aim, Result<Plan, Said>), Place(Result<Vec<Bore>, Said>) }
/// What the next sheet begins with.
#[derive(Clone, Copy, Debug, Default)]
pub struct Last { pub style: Style, pub ask: Ask }

/// One line of the list: holes that get the same.
struct Line { main: Said, with: Said, of: &'static str, sure: bool, on: bool, holes: Vec<usize> }

impl App {
    pub fn open_fasten(&mut self) {
        self.close_howto();
        self.close_stack();
        if self.asm().is_none() { return; }
        self.close_norms();
        (self.menu, self.ring, self.find, self.sheet) = (None, None, None, None);
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_make();
        self.close_wear();
        self.close_stock();
        self.asm_halt();
        self.asm_pick(None, false);
        if let Some(a) = self.asm_mut() { (a.want, a.cables.making) = (None, None); (a.joining, a.list, a.apart, a.apart_to, a.explode) = (None, false, 0.0, 0.0, false); a.fast.again(); }
        if let Some(w) = self.work_mut() { w.stand(); }
        self.note_used("fasten");
        let Some(work) = self.here else { return };
        self.fasten = Some(Fasten { work, turned: BTreeSet::new(), own: vec![], hot: None });
        self.right = true;
        self.sized();
        self.dirty = true;
    }
    pub fn close_fasten(&mut self) -> bool { let on = self.fasten.take().is_some(); if on { self.dirty = true; if let Some(a) = self.asm_mut() { a.fast.again(); } } on }
    pub fn fasten_on(&self) -> bool { self.fasten.is_some() }

    /// Looks again as soon as everything stands still, and puts in what waits for its holes.
    pub fn fasten_tick(&mut self) {
        if let Some(f) = &self.fasten {
            let gone = self.work().is_none_or(|w| w.id != f.work || w.tool.as_ref().is_some_and(|t| t.id != "section") || w.asm.as_ref().is_none_or(|a| a.joining.is_some() || a.list || a.play.is_some() || a.explode));
            if gone || self.norms.is_some() || self.stock.is_some() || self.wearing.is_some() || self.test().is_some() || self.page().is_some() || self.paper().is_some() { self.close_fasten(); }
        }
        let Some(w) = self.work() else { return };
        let Some(a) = &w.asm else { return };
        if !a.fast.want && a.fast.then.is_empty() || a.fast.busy || w.past.is_open() || a.play.is_some() || a.glide.is_some() || a.pull.is_some() || a.apart > 0.0 || a.pieces.is_empty() || !self.shapes_ready() { return; }
        if !a.fast.then.is_empty() { self.fasten_drilled(); return; }
        let look = self.looks(a);
        let (id, no, turn) = (w.id, w.no, a.check.turn());
        if let Some(a) = self.asm_mut() { (a.fast.want, a.fast.busy) = (false, true); }
        self.worker.later(move |_| { let f = look.run(); move |a: &mut App| a.fasten_seen(id, no, turn, f) });
    }
    fn looks(&self, a: &Asm) -> Looks { Looks { a: a.still(), known: self.known(), norms: self.norms_all(), style: self.last.fasten.style, own: self.fasten.as_ref().map_or(vec![], |f| f.own.clone()) } }
    fn norms_all(&self) -> Norms { self.works.iter().filter(|w| w.asm.is_none()).filter_map(|w| Some((w.id, w.part.is_norm()?.1.clone()))).collect() }
    fn fasten_seen(&mut self, id: u32, no: u64, turn: u64, f: Found) {
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        let now = w.no;
        let Some(a) = &mut w.asm else { return };
        a.fast.busy = false;
        // it went on in the meantime
        if now != no || a.check.turn() != turn { a.fast.again(); return; }
        (a.fast.empty, a.fast.stacks) = (f.empty, f.stacks);
        a.fast.done = !a.fast.want;
        let follow: Vec<Stack> = if std::mem::take(&mut a.fast.shaped) { a.fast.stacks.iter().filter(|s| !s.fits && s.plan.is_some() && a.fast.right.get(&s.screw) == Some(&s.all)).cloned().collect() } else { vec![] };
        a.fast.right = a.fast.stacks.iter().filter(|s| s.fits).map(|s| (s.screw, s.all.clone())).collect();
        self.dirty = true;
        if !follow.is_empty() && self.here == Some(id) { self.refit(&follow, true); }
    }

    // ---- what is in follows its hole ----
    /// Every screw of these gets what its hole asks for now.
    fn refit(&mut self, l: &[Stack], by_itself: bool) {
        type Put = (app_doc::app_joint::Place, Connector, Grip, f64);
        enum Do { Swap(Vec<(CompId, u32, [Said; 2], Put)>, Plan, Vec<CompId>), New(Vec<CompId>, Vec<crate::norms::Ready>) }
        let mut todo = vec![];
        let mut told: Vec<(Said, Said)> = vec![];
        for s in l {
            let Some(plan) = s.plan.clone() else { continue };
            let Some(a) = self.asm() else { return };
            told.push((self.norm_of(s.screw).map(named).unwrap_or_default(), named(&plan.items[0].norm)));
            // each part of the plan takes the place of one of its kind, the washers from the top down
            let mut left: Vec<CompId> = s.all.iter().map(|q| q.0).collect();
            let height = |c: CompId| { let t = a.doc.mech.world(c).transform(); let z = a.doc.mech.world(s.screw).transform().vector(Vec3::Z); -t.point(Vec3::ZERO).dot(z) };
            left.sort_by(|x, y| height(*x).total_cmp(&height(*y)));
            let group = |of: &str| match of { "insert" => 0, "iso7089" | "iso7093" | "b18.21.1" => 1, _ => family(of).map_or(9, |f| f.group as usize + 2) };
            let mut pairs = vec![];
            for i in &plan.items { let k = left.iter().position(|c| self.norm_of(*c).is_some_and(|n| group(&n.of) == group(&i.norm.of)) && a.doc.mech.joints_of(*c).any(|j| j.b.on == *c && j.kind == Kind::Rigid && a.doc.grips.contains_key(&j.id.number()))); let Some(k) = k else { break }; pairs.push((left.remove(k), i.clone())); }
            if left.is_empty() && pairs.len() == plan.items.len() {
                let mut l = vec![];
                for (c, i) in pairs { let was = self.norm_of(c).map(named).unwrap_or_default(); let id = self.norm_part(&i.norm); let Some(p) = self.asm().and_then(|a| a.put(&i)) else { return }; l.push((c, id, [was, named(&i.norm)], p)); }
                let new = l.iter().map(|q| q.0).collect();
                todo.push(Do::Swap(l, plan, new));
            } else { let Some(r) = self.norms_ready(&[plan]) else { return }; todo.push(Do::New(s.all.iter().map(|q| q.0).collect(), r)); }
        }
        if todo.is_empty() { return; }
        let n = todo.len();
        let ok = self.asm_edit(|d| {
            for t in todo {
                match t {
                    Do::New(old, r) => { d.remove(&old); crate::norms::set(d, r)?; }
                    Do::Swap(l, plan, new) => {
                        for (c, id, [was, name], (_, hold, grip, lift)) in l {
                            let own = Connector::new(c, Vec3::new(0.0, 0.0, -lift), Vec3::Z, Vec3::X);
                            if let Some(q) = d.comps.get_mut(&c.number()) { q.of = Of::Part(id); }
                            // a name that somebody gave it stays
                            if was != name && d.mech.component(c).is_some_and(|q| q.name == was || was == plain_name(&q.name)) { let to = d.free_name(name.english()); d.mech.rename(c, to).ok(); }
                            let Some(j) = d.mech.joints_of(c).find(|j| j.b.on == c && j.kind == Kind::Rigid).map(|j| j.id) else { continue };
                            d.mech.edit(j, |q| { (q.a, q.b) = (hold, own); }).map_err(|e| e.why)?;
                            d.grips.insert(j.number(), [grip, Grip::default()]);
                        }
                        crate::norms::mean(d, &plan, &new);
                    }
                }
            }
            crate::asm::joining::holds(d)
        });
        if ok.is_none() { return; }
        let (was, is) = &told[0];
        let say = if n == 1 { if was == is { say!("{is} sits where its hole is now") } else { say!("{was} is now {is}, so that it fits") } } else if by_itself { say!("The parts changed, and {n} screws were fitted again") } else { say!("{n} screws fit again") };
        self.tell_done(say);
    }
    /// All screws that do not fit their holes any more.
    pub fn refit_all(&mut self) { let l: Vec<Stack> = self.asm().map_or(vec![], |a| a.fast.stacks.iter().filter(|s| s.wrong.is_some() && s.plan.is_some()).cloned().collect()); self.refit(&l, false); }
    pub fn refit_one(&mut self, c: CompId) { let l: Vec<Stack> = self.asm().map_or(vec![], |a| a.fast.stacks.iter().filter(|s| s.screw == c && s.plan.is_some()).cloned().collect()); self.refit(&l, false); }

    // ---- all at once ----
    fn fasten_lines(&self) -> Vec<Line> {
        let (Some(a), Some(f)) = (self.asm(), &self.fasten) else { return vec![] };
        let mut l: Vec<Line> = vec![];
        for (i, e) in a.fast.empty.iter().enumerate() {
            let Ok(p) = &e.plan else { continue };
            match l.iter_mut().find(|l| l.main == p.main && l.with == p.with && l.sure == e.sure) { Some(l) => l.holes.push(i), None => l.push(Line { main: p.main.clone(), with: p.with.clone(), of: p.of, sure: e.sure, on: false, holes: vec![i] }) }
        }
        // where nothing lies on anything yet, all of them are meant
        let none = a.fast.stacks.is_empty() && !l.iter().any(|l| l.sure);
        for q in &mut l { q.on = (q.sure || none) != f.turned.contains(&((q.main.clone(), q.with.clone()), q.sure)); }
        l.sort_by(|a, b| b.sure.cmp(&a.sure).then(b.holes.len().cmp(&a.holes.len())));
        l
    }
    pub fn fasten_all(&mut self) {
        let on: Vec<usize> = self.fasten_lines().into_iter().filter(|l| l.on).flat_map(|l| l.holes).collect();
        let Some(a) = self.asm().filter(|a| a.fast.done) else { return };
        let plans: Vec<Plan> = on.iter().filter_map(|i| a.fast.empty.get(*i)?.plan.clone().ok()).collect();
        if plans.is_empty() { return; }
        let n = plans.len();
        if self.norms_place(plans).is_some() { self.tell_done(say!("{n} hole is filled|{n} holes are filled")); }
    }
    /// Another kind for these holes.
    fn fasten_kind(&mut self, holes: &[usize], to: &'static str) {
        let Some(a) = self.asm() else { return };
        let at: Vec<Vec3> = holes.iter().filter_map(|i| Some(a.fast.empty.get(*i)?.mouth)).collect();
        if let Some(f) = &mut self.fasten { f.own.retain(|o| !at.iter().any(|p| p.dist(o.0) < 0.01)); f.own.extend(at.into_iter().map(|p| (p, to))); }
        if let Some(a) = self.asm_mut() { a.fast.again(); }
        self.dirty = true;
    }
    fn fasten_style(&mut self, f: impl FnOnce(&mut Last)) {
        f(&mut self.last.fasten);
        if let Some(q) = &mut self.fasten { q.hot = None; }
        if let Some(a) = self.asm_mut() { a.fast.again(); }
        self.dirty = true;
    }

    // ---- on the stage ----
    fn fasten_look(&self, p: Pt, free: bool) -> Option<Hot> {
        let (w, f) = (self.work()?, self.fasten.as_ref()?);
        let a = w.asm.as_ref()?;
        let style = &self.last.fasten.style;
        if let Some(aim) = w.aim(p) {
            // the same hole has the same answer
            if let Some(Hot::Hole(o, r)) = &f.hot && (o.piece, o.face) == (aim.piece, aim.face) && o.axis.z.dot(aim.axis.z) > 0.0 { return Some(Hot::Hole(*o, r.clone())); }
            let hollow = a.pieces.get(aim.piece)?.is().shown.seen.faces.get(aim.face)?.hollow;
            if hollow {
                // one of the list keeps the side from which it goes in, and its kind
                let off = |e: &Empty| { let d = e.aim.axis.o - aim.axis.o; (d - aim.axis.z * d.dot(aim.axis.z)).norm() };
                if a.fast.done && let Some(e) = a.fast.empty.iter().filter(|e| e.aim.axis.z.cross(aim.axis.z).norm() < 1e-3 && off(e) < 0.01).min_by(|x, y| { let k = |e: &Empty| e.mouth.dist(a.mouth(&aim).unwrap_or(e.mouth)); k(x).total_cmp(&k(y)) }) { return Some(Hot::Hole(aim, e.plan.clone())); }
                let known = self.known();
                return Some(Hot::Hole(aim, a.field(&known).choose(&aim, style, None, None).0));
            }
        }
        let ((x, y), eye) = (w.local(p), w.eye());
        let h = w.scene.face(&eye, x, y)?;
        let q = a.pieces.get(h.item)?;
        if !matches!(q.is().shown.seen.faces.get(h.face as usize)?.sits, Sits::Plane { .. }) { return Some(Hot::Place(Err(say!("Point at a flat face or a hole")))); }
        let ask = Ask { free, ..self.last.fasten.ask };
        let known = self.known();
        let no = |i: usize| -> Option<Said> {
            let p = &a.pieces[i];
            let part = &self.works.iter().find(|w| w.id == p.which.0)?.part;
            if part.is_norm().is_some() { return Some(say!("That is a standard part, it is not drilled")); }
            if part.circuit(p.is().shown.solid.id).is_some() { return Some(say!("The holes of a circuit board are made where the board is made")); }
            None
        };
        Some(Hot::Place(a.field(&known).bores(h.p, h.item, h.face as usize, style, &ask, &no)))
    }
    pub fn fasten_hover(&mut self, p: Pt, free: bool) -> bool {
        if self.fasten.is_none() { return false; }
        let hot = self.fasten_look(p, free);
        if let Some(f) = &mut self.fasten { f.hot = hot; }
        if let Some(w) = self.work_mut() { w.moved = true; }
        true
    }
    pub fn fasten_leave(&mut self) { if let Some(f) = &mut self.fasten { f.hot = None; } }
    pub fn fasten_click(&mut self, p: Pt, free: bool) -> bool {
        if self.fasten.is_none() { return false; }
        if !self.shapes_ready() { self.tell(say!("The parts are still being built"), None); return true; }
        match self.fasten_look(p, free) {
            None => self.tell(say!("Click a hole, or a place where two parts touch"), None),
            Some(Hot::Hole(_, Err(e)) | Hot::Place(Err(e))) => self.tell(&e, None),
            Some(Hot::Hole(_, Ok(plan))) => { let say = plan.say(); if self.norms_place(vec![plan]).is_some() { self.tell_done(say!("In: {say}")); } }
            Some(Hot::Place(Ok(l))) => self.fasten_drill(&l),
        }
        if let Some(f) = &mut self.fasten { f.hot = None; }
        true
    }

    // ---- drilling ----
    /// The holes go into the parts themselves, as steps like any other. The screws follow when the parts are built.
    fn fasten_drill(&mut self, l: &[Bore]) {
        let Some(a) = self.asm() else { return };
        let mut holes: Vec<(u32, Hole)> = vec![];
        for b in l {
            for c in &b.cuts {
                let p = &a.pieces[c.piece];
                let form = p.is();
                let Sits::Plane { o, n } = form.shown.seen.faces[c.face].sits else { return };
                let Some(name) = form.shown.solid.faces.get(c.face) else { return };
                let q = app_engine::flat(o, n).to_local(a.stands(p).inverse().point(c.at));
                let spot = Spot { x: crate::tools::whole(q.x), y: crate::tools::whole(q.y) };
                let new = Hole { on: Flat::Face(*name), spots: vec![], circle: None, fit: c.fit.clone(), screw: b.q.name.into(), head: c.head.clone(), h: c.h.map(|h| Num::from((h * 100.0).round() / 100.0)), ..Hole::default() };
                let i = holes.iter().position(|(id, h)| *id == p.which.0 && Hole { spots: vec![], ..h.clone() } == new).unwrap_or_else(|| { holes.push((p.which.0, new)); holes.len() - 1 });
                if !holes[i].1.spots.contains(&spot) { holes[i].1.spots.push(spot); }
            }
        }
        let ids: BTreeSet<u32> = holes.iter().map(|h| h.0).collect();
        let most = ids.iter().map(|id| a.doc.comps.values().filter(|c| c.of == Of::Part(*id)).count()).max().unwrap_or(1);
        let then: Vec<Axis> = l.iter().map(|b| Axis { o: b.o, z: b.z }).collect();
        for id in &ids {
            let Some(w) = self.works.iter_mut().find(|w| w.id == *id) else { continue };
            w.past.begin(&w.mark());
            // behind everything, also where somebody looks at an earlier step
            w.part.now = w.part.steps.len();
            for (_, h) in holes.iter().filter(|h| h.0 == *id) { w.part.add(Does::Hole(h.clone())); }
            w.changed();
            let now = w.mark();
            w.past.end(&now);
        }
        let with: Vec<(u32, usize)> = ids.iter().filter_map(|id| Some((*id, self.works.iter().find(|w| w.id == *id)?.past.depth()))).collect();
        let clock = self.clock;
        self.file.touch(clock);
        if let Some(w) = self.work_mut() { w.with = with; }
        if let Some(a) = self.asm_mut() { a.fast.then = then; }
        self.tell(if most > 1 { say!("Drilled. One of the parts is in here {most} times, and each has the holes.") } else { say!("Drilled, now the screws") }, None);
    }
    /// The parts with their new holes are built: the screws go in, as one step with the holes.
    fn fasten_drilled(&mut self) {
        let Some(a) = self.asm_mut() else { return };
        let then = std::mem::take(&mut a.fast.then);
        a.fast.again();
        let style = self.last.fasten.style;
        let known = self.known();
        let Some(a) = self.asm() else { return };
        let f = a.field(&known);
        let plans: Vec<Result<Plan, Said>> = then.iter().map(|x| {
            let r = f.rounds.iter().filter(|r| r.hollow && r.z.cross(x.z).norm() < 1e-3 && { let d = r.o - x.o; (d - x.z * d.dot(x.z)).norm() < 0.02 }).filter_map(|r| { let aim = Aim { piece: r.piece, face: r.face, axis: *x }; Some((aim, a.mouth(&aim)?.dist(x.o))) }).min_by(|a, b| a.1.total_cmp(&b.1));
            r.map_or_else(|| Err(say!("The hole did not work out")), |r| f.choose(&r.0, &style, None, None).0)
        }).collect();
        let n = plans.len();
        let with = self.work_mut().map(|w| std::mem::take(&mut w.with)).unwrap_or_default();
        let (ok, no): (Vec<_>, Vec<_>) = plans.into_iter().partition(Result::is_ok);
        let ok: Vec<Plan> = ok.into_iter().flatten().collect();
        let say = ok.first().map(Plan::say).unwrap_or_default();
        if ok.is_empty() || self.norms_place(ok).is_none() {
            // without its screw a hole is of no use to anybody
            self.links_back(&with, true);
            let why = no.into_iter().find_map(Result::err).unwrap_or_else(|| say!("The screw does not hold there"));
            self.tell(why, None);
            return;
        }
        if let Some(w) = self.work_mut() { let d = w.past.depth(); w.links.insert(d, with); }
        self.tell_done(if n > 1 { say!("In: {n} × {say}") } else { say!("In: {say}") });
    }
    /// One step back or forward in other parts that were changed together with the open assembly, unless they went on since then.
    pub fn links_back(&mut self, l: &[(u32, usize)], back: bool) {
        let l: Vec<_> = if back { l.iter().rev().collect() } else { l.iter().collect() };
        for (id, depth) in l {
            let Some(w) = self.works.iter_mut().find(|w| w.id == *id) else { continue };
            if w.past.depth() != if back { *depth } else { depth - 1 } { continue; }
            let now = w.mark();
            if let Some(s) = if back { w.past.undo(&now) } else { w.past.redo(&now) } { w.back_to(s); w.changed(); }
        }
    }
}
impl Asm {
    /// The same standing still, for a look beside the window.
    fn still(&self) -> Asm { let mut a = Asm::new(self.doc.clone()); a.pieces.clone_from(&self.pieces); a }
}

// ---- how it looks ----

/// What would go in, drawn as thin lines.
pub fn overlay(v: &mut V<'_>, w: &Work, q: &Asm, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(f) = &a.fasten else { return };
    let mut n = 0;
    for l in a.fasten_lines().iter().filter(|l| l.on) {
        for i in &l.holes {
            let Some(e) = q.fast.empty.get(*i) else { continue };
            n += 1;
            if n > DRAWN { plate.inks.push(Ink::Dot(w.seen_at(e.mouth), 4.0, t.blue)); continue; }
            if let Ok(p) = &e.plan { crate::norms::ghosts(w, q, p, plate, t.blue, 1.25); }
        }
    }
    for e in q.fast.empty.iter().filter(|e| e.plan.is_err()) { plate.inks.push(Ink::Dot(w.seen_at(e.mouth), 4.5, t.amber)); }
    let by = a.at.unwrap_or(plate.room.mid()) + pt(20.0, 24.0);
    match &f.hot {
        None => {}
        Some(Hot::Hole(_, Ok(p))) => { crate::norms::ghosts(w, q, p, plate, t.orange, 2.0); crate::view::stage::tag(v, plate, by, p.say()); }
        Some(Hot::Place(Ok(l))) => {
            for (n, o, z) in l.iter().flat_map(|b| &b.show) { crate::norms::cylinders(w, *o, *z, n, plate, t.orange, 2.0); }
            crate::view::stage::tag(v, plate, by, if l.len() > 1 { say!("{} × {}", l.len(), l[0].say) } else { l[0].say.clone() });
        }
        Some(Hot::Hole(_, Err(e)) | Hot::Place(Err(e))) => crate::view::stage::tag(v, plate, by, e.clone()),
    }
}

pub fn sheet(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let f = a.fasten.as_ref()?;
    if a.here != Some(f.work) { return None; }
    let q = a.asm()?;
    let lines = a.fasten_lines();
    let mut l = vec![title(t, Some("fasten"), say!("Fasten"), Some(para(say!("Screws the parts together, also where there is no hole yet"), body(), t.ink2)))];

    let mut e = section(t, true).kid(head(t, say!("Empty holes")));
    if !q.fast.done && lines.is_empty() { e = e.kid(check(t, Mood::Plain, if a.shapes_busy() > 0 { say!("The parts are being built") } else { say!("Looking for holes") }, None)); }
    else if lines.is_empty() && q.fast.empty.iter().any(|e| e.plan.is_err()) {}
    else if lines.is_empty() { e = e.kid(check(t, Mood::Good, if q.fast.stacks.is_empty() { say!("There is no hole for a screw yet") } else { say!("Every hole is filled") }, None)); }
    let mut told = true;
    for (i, l) in lines.iter().enumerate() {
        if !l.sure && told && i > 0 { e = e.kid(label(t, say!("Through one part only"))); }
        told = l.sure;
        let (key, holes, of) = (((l.main.clone(), l.with.clone()), l.sure), l.holes.clone(), l.of);
        let under = if l.with.is_empty() { say!("{n} hole|{n} holes", n = l.holes.len()) } else { say!("{n} hole, with {}|{n} holes, with {}", l.with, n = l.holes.len()) };
        let to = app_ui::el::key(("fasten kind", i));
        let menu = act(move |a: &mut App| { let l = if family(of).is_some_and(app_doc::norms::Family::is_inch) { &KINDS_IN[..] } else { &KINDS[..] }.iter().filter_map(|k| { let (f, holes) = (family(k)?, holes.clone()); let k = *k; Some(entry(Some(crate::norms::sign(f)), Said::known(f.name), act(move |a| a.fasten_kind(&holes, k))).on(k == of)) }).collect(); a.open_menu(To::Key(to), Side::BelowEnd, l); });
        e = e.kid(row().id(("fasten", i)).min_h(44.0).pad(9.0, 5.0).margin(0.0, -9.0, 0.0, -9.0).gap(9.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| { if let Some(f) = &mut a.fasten && !f.turned.remove(&key) { f.turned.insert(key.clone()); } a.dirty = true; }))
            .kid(icon(family(l.of).map_or("norm", crate::norms::sign), 24.0).ink(if l.on { t.ink2 } else { t.ink3 })).kid(col().grow(1.0).shrink(1.0).kid(para(&l.main, body(), if l.on { t.ink } else { t.ink3 })).kid(para(under, small(), t.ink3)))
            .kid(ib_small(t, "down", false, menu).id(("fasten kind", i)).tip(say!("Another kind"), "", "")).kid(knob(t, l.on)));
    }
    // what does not work is said, once for each reason
    let mut bad: Vec<(&Said, usize, Vec3)> = vec![];
    for (w, p) in q.fast.empty.iter().filter_map(|e| Some((e.plan.as_ref().err()?, e.mouth))) { match bad.iter_mut().find(|b| b.0 == w) { Some(b) => b.1 += 1, None => bad.push((w, 1, p)) } }
    for (why, n, _) in bad { e = e.kid(check(t, Mood::Warn, if n > 1 { say!("{n} holes stay empty: {why}") } else { why.clone() }, None)); }
    l.push(e);

    let s = a.last.fasten;
    let head_is = |name: Said, id: &'static str| (Some(crate::norms::sign(family(id).unwrap_or(&app_doc::norms::FAMILIES[0]))), name, s.style.head == id, act(move |a: &mut App| a.fasten_style(|l| l.style.head = id)));
    let nut_is = |name: Said, id: &'static str| (None, name, s.style.nut == id, act(move |a: &mut App| a.fasten_style(|l| l.style.nut = id)));
    l.push(section(t, false).kid(label(t, say!("Heads"))).kid(seg(t, "fasten head", true, vec![head_is(say!("Cap"), "iso4762"), head_is(say!("Button"), "iso7380"), head_is(say!("Hex"), "iso4017")]))
        .kid(label(t, say!("Nuts"))).kid(seg(t, "fasten nut", true, vec![nut_is(say!("Hex"), "iso4032"), nut_is(say!("Lock"), "din985")]))
        .kid(switch(t, say!("Washers"), s.style.washer, act(|a| a.fasten_style(|l| l.style.washer = !l.style.washer))).margin(8.0, 0.0, 0.0, 0.0)));

    let to = app_ui::el::key("fasten size");
    let size = act(move |a: &mut App| { let now = a.last.fasten.ask.size; let mut l = vec![entry(None, say!("Auto, by the plate"), act(|a| a.fasten_style(|l| l.ask.size = None))).on(now.is_none()), divider()]; l.extend(SIZES.iter().map(|s| { let s = *s; entry(None, Said::same(s), act(move |a| a.fasten_style(|l| l.ask.size = Some(s)))).on(now == Some(s)) })); a.open_menu(To::Key(to), Side::BelowEnd, l); });
    let hold = |name: Said, h: Hold| (None, name, s.ask.hold == h, act(move |a: &mut App| a.fasten_style(|l| l.ask.hold = h)));
    let many = |name: &'static str, n: u8| (None, Said::same(name), s.ask.many == n, act(move |a: &mut App| a.fasten_style(|l| l.ask.many = n)));
    l.push(section(t, false).kid(head(t, say!("Where there is no hole"))).kid(para(say!("Click where two parts touch. Both are drilled, and the screw goes in."), body(), t.ink2).margin(0.0, 0.0, 6.0, 0.0))
        .kid(row().min_h(38.0).gap(8.0).justify(Put::Between).kid(line(say!("Size"), body(), t.ink2)).kid(select(t, "fasten size", None, s.ask.size.map_or(say!("Auto"), Said::same), 30.0, move |a, _| (size.0)(a)).max_w(170.0)))
        .kid(label(t, say!("It holds in"))).kid(seg_words(t, "fasten hold", vec![hold(say!("Auto"), Hold::Auto), hold(say!("Thread"), Hold::Thread), hold(say!("Insert"), Hold::Insert), hold(say!("Nut"), Hold::Nut)]))
        .kid(label(t, say!("How many"))).kid(seg(t, "fasten many", true, vec![many("1", 1), many("2", 2), many("4", 4)]))
        .kid(switch(t, say!("Sink the heads"), s.ask.sunk, act(|a| a.fasten_style(|l| l.ask.sunk = !l.ask.sunk))).margin(8.0, 0.0, 0.0, 0.0)));

    let n: usize = lines.iter().filter(|l| l.on).map(|l| l.holes.len()).sum();
    let done = btn(t, None, say!("Done"), if n > 0 { Look::Plain } else { Look::Main }, act(|a| { a.close_fasten(); }));
    let foot = if n > 0 { row().kid(off(btn(t, None, say!("Fill {n} hole|Fill {n} holes"), Look::Main, act(App::fasten_all)), !q.fast.done).grow(1.0)).kid(done) } else { row().kid(done.grow(1.0)) };
    Some(frame(t, ("fasten", true), l, Some(foot)))
}
fn named(n: &app_doc::norms::Norm) -> Said { n.short(n.len.0.parse().ok()) }

/// The same for the panel of one screw: nothing where nothing is wrong.
pub fn trouble(t: T, a: &Asm, c: CompId) -> Option<El> {
    let (s, wrong) = a.fast.stacks.iter().filter(|s| s.screw == c).find_map(|s| Some((s, s.wrong?)))?;
    Some(section(t, false).kid(head(t, say!("In its hole"))).kid(check(t, Mood::Warn, wrong.say(), None)).maybe(s.plan.is_some().then(|| row().margin(0.0, 0.0, 6.0, 27.0).kid(link(t, say!("Fit it"), act(move |a| a.refit_one(c)))))))
}
/// What the panel of the assembly says about its fasteners.
pub fn checks(v: &V<'_>, a: &Asm, mut e: El) -> El {
    let t = v.t;
    if a.apart > 0.0 { return e; }
    let bad: Vec<&Stack> = a.fast.stacks.iter().filter(|s| s.wrong.is_some()).collect();
    for s in bad.iter().take(4) {
        let c = s.screw;
        e = e.kid(check(t, Mood::Warn, s.wrong.map_or(Said::default(), |w| w.say_of(a.name(c))), None)).kid(row().gap(10.0).kid(link(t, say!("Show"), act(move |a| a.asm_pick(Some(On::Comp(c)), false)))).maybe(s.plan.is_some().then(|| link(t, say!("Fit it"), act(move |a| a.refit_one(c))))).margin(0.0, 0.0, 6.0, 27.0));
    }
    if bad.len() > 1 { e = e.kid(row().margin(0.0, 0.0, 6.0, 27.0).kid(link(t, say!("Fit all {}", bad.len()), act(App::refit_all)))); }
    let n = a.fast.empty.iter().filter(|e| e.sure && e.plan.is_ok()).count();
    if n > 0 { e = e.kid(check(t, Mood::Plain, if n == 1 { say!("One screw hole is empty") } else { say!("{n} screw holes are empty") }, Some(link(t, say!("Fill"), act(App::open_fasten))))); }
    e
}
