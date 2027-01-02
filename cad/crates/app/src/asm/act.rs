//! What a click, a key and time do to an assembly.
use ecad_say::{Said, say};
use super::{Asm, GLIDE, Glide, On, Piece, Shape, Which, forms};
use crate::app::{App, Grab};
use crate::set::Turn;
use crate::kit::act;
use crate::work::{Snap, Work};
use crate::worker::whole;
use app_doc::names::Body;
use app_doc::app_joint::{self as joint, CompId, Drag, JointId, Leg, Place, Target, Track, Unit, Val};
use app_doc::assembly::{Assembly, Comp, Line, Of};
use app_ui::el::{Mods, Phase, Raw};
use app_ui::geom::Pt;
use kern_math::{Transform, Vec3};
use kern_script::kernel::Cancel;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A component that is pulled along with the pointer.
pub struct Pull { pub comp: CompId, drag: Drag, pub at: Vec3, pub moved: bool, /** Pairs that ran into each other before it moved. */ before: BTreeSet<(usize, usize)>, /** It is held back by something it ran into. */ pub held: Option<(usize, usize)>, /** Limits that hold it back. */ pub stops: Vec<Val> }
/// A movement that runs. When it is over the joints stand where they stood, unless it was meant to stay.
pub struct Playing { pub track: Track, pub at: f64, pub stay: bool, was: joint::Assembly, pub name: Said, /** Again and again until it is stopped. */ pub round: bool }

impl Playing { /** Where everything stood before. */ pub fn before(&self) -> &joint::Assembly { &self.was } }

/// Builds that run side by side at most.
fn builds() -> usize { std::thread::available_parallelism().map_or(3, |n| n.get().max(3)) }
#[derive(Default)]
pub struct Shapes {
    pub done: HashMap<Which, Shape>, busy: Vec<(Which, u64, Cancel)>,
    /// The parts the open assembly needs, for which state of the project, and whether all of them are there.
    need: (u64, Vec<Which>), full: bool,
    /// Shapes came that are not put in yet. Putting many parts together takes a while, so it is not done for each shape anew.
    fresh: bool, put: Option<Instant>, took: Duration,
    lines: RefCell<((u64, u64), Arc<Vec<Line>>)>,
    /// How many mirrored parts came so far: some turn out to be their own mirror image, and count as the same part.
    came: u64, /** And how many parts at all. */ pub turn: u64,
    /// Simpler shapes are being made, and for which state of which assembly that was looked at last.
    simpler: bool, simple: (u32, u64),
    pub(super) stood: super::setups::Stood,
}
/// With more triangles than this in one picture, those of parts that are small in it are made fewer.
const HEAVY: usize = 1_000_000;
/// Every part an assembly shows: its component, where it is in that, which part in which size, which body alone, and the
/// components it is in inside of that, the innermost first: their numbers, and what they look like.
type Shown = (CompId, Transform, Which, Option<Body>, Vec<(u32, Comp)>);

impl App {
    pub fn asm(&self) -> Option<&Asm> { self.work()?.asm.as_deref() }
    pub fn asm_mut(&mut self) -> Option<&mut Asm> { self.work_mut()?.asm.as_deref_mut() }
    pub fn mech(&self) -> Option<&joint::Assembly> { Some(&self.asm()?.doc.mech) }

    // ---- changing it ----
    /// A change that belongs to the gesture that goes on, undone as one with the others until `settle`.
    pub fn asm_change<R>(&mut self, f: impl FnOnce(&mut Assembly) -> Result<R, Said>) -> Result<R, Said> {
        let clock = self.clock;
        self.asm_halt();
        let Some(w) = self.work_mut().filter(|w| w.asm.is_some()) else { return Err(say!("No assembly is open")) };
        let had = w.past.is_open();
        w.past.begin(&w.mark());
        let Some(a) = w.asm.as_deref_mut() else { return Err(say!("No assembly is open")) };
        let was = a.doc.clone();
        match f(&mut a.doc) {
            Ok(r) => { a.doc.sweep(); if a.doc.follow() { a.doc.mech.solve(); } a.doc.keep_setup(); w.touched = clock; w.changed(); self.asm_again(false); Ok(r) }
            Err(e) => { a.doc = was; if !had { w.past.cancel(); } Err(e) }
        }
    }
    pub fn asm_edit<R>(&mut self, f: impl FnOnce(&mut Assembly) -> Result<R, Said>) -> Option<R> {
        match self.asm_change(f) { Ok(r) => { self.settle(); Some(r) } Err(e) => { self.tell(&e, None); None } }
    }
    /// The same, and what moved glides to its new place.
    pub fn asm_glide<R>(&mut self, f: impl FnOnce(&mut Assembly) -> Result<R, Said>) -> Option<R> {
        let from = self.asm()?.doc.mech.components().iter().map(|c| (c.id, self.asm().map_or(Place::HOME, |a| a.doc.mech.world(c.id)))).collect();
        let r = self.asm_edit(f)?;
        let (calm, clock) = (self.calm(), self.clock);
        if !calm && let Some(w) = self.work_mut() { w.clock = clock; if let Some(a) = &mut w.asm { a.glide = Some(Glide { from, since: clock }); } w.stand(); }
        Some(r)
    }
    /// Everything on the stage as the document says it. `at_once` also when the colours should not fade.
    pub fn asm_again(&mut self, at_once: bool) {
        let t = self.t;
        let Some(id) = self.here else { return };
        self.arrange(id);
        let Some(w) = self.work_mut() else { return };
        if let Some(a) = &mut w.asm {
            let m = &a.doc.mech;
            a.sel.retain(|s| match s { On::Comp(c) => m.component(*c).is_some(), On::Joint(j) => m.joint(*j).is_some(), On::Link(l) => m.link_of(*l).is_some(), On::Many(id) => a.doc.manys.iter().any(|m| m.id == *id), On::Cable(k) => a.doc.cables.contains_key(k) });
            if matches!(a.want, Some(super::many::Want::Line(id, _)) if a.doc.many(id).is_none()) { a.want = None; }
            a.hot = None;
            if a.apart > 0.0 { a.plan_apart(); }
        }
        w.stand();
        w.paint_asm(t, at_once);
        self.check_soon();
        self.cables_soon();
        self.dirty = true;
    }

    // ---- the parts in it ----
    /// All parts an assembly shows, each with its component and where it is in that.
    pub fn all_in(&self, doc: &Assembly, deep: usize) -> Vec<Shown> {
        let mut out = vec![];
        // an assembly that is in it many times is looked through once
        let mut known: HashMap<_, Vec<Shown>> = HashMap::new();
        let gone = doc.all_out();
        for c in doc.mech.components() {
            if !gone.is_empty() && gone.contains(&c.id) { continue; }
            let Some(own) = doc.comps.get(&c.id.number()) else { continue };
            match own.of {
                Of::Part(p) => out.push((c.id, Transform::IDENTITY, (p, own.row, own.flip), own.only, vec![])),
                Of::Assembly(p) if deep < 24 => {
                    let l = known.entry(super::setups::key_of(p, own)).or_insert_with(|| self.nested(own).map_or(vec![], |a| self.all_in(&a, deep + 1).into_iter().filter(|q| !a.hidden(q.0)).map(|(k, at, which, only, mut looks)| { looks.push((k.number(), a.comp(k))); (k, at.then(&a.mech.world(k).transform()), which, only, looks) }).collect()));
                    // all of it in the mirror is each of its parts in the mirror
                    let m = own.flip.then(app_doc::many::flipped);
                    out.extend(l.iter().map(|(_, at, which, only, looks)| {
                        let (at, which) = m.map_or((*at, *which), |m| (m.then(at).then(&m), (which.0, which.1, !which.2)));
                        (c.id, at, which, *only, looks.clone())
                    }));
                }
                _ => {}
            }
        }
        out
    }
    /// Another number whenever the open assembly can need other parts, or parts as they were not before.
    fn needs(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        self.here.hash(&mut h);
        if let Some(w) = self.work() && let Some(q) = &w.within { (q.asm, q.comp, w.holds()).hash(&mut h); }
        if let Some(d) = self.swap_needs() { for c in d.comps.values() { if let Of::Part(p) | Of::Assembly(p) = c.of { (p, c.row).hash(&mut h); } } }
        for w in &self.works {
            w.id.hash(&mut h);
            if let Some(a) = &w.asm { (a.dressed, a.doc.comps.len(), a.doc.mech.components().len()).hash(&mut h); }
            // what only moves in the open one counts on without needing anything else
            if w.asm.is_none() || self.here != Some(w.id) { w.no.hash(&mut h); }
        }
        h.finish()
    }
    /// What the parts list of the open assembly says, counted again only after a change.
    pub fn asm_lines(&self) -> Arc<Vec<Line>> {
        let key = (self.needs(), self.shapes.came);
        let mut l = self.shapes.lines.borrow_mut();
        if l.0 != key { *l = (key, Arc::new(self.count_lines())); }
        l.1.clone()
    }
    /// The state a part has to be built from: its own, and in which size.
    fn wanted(&self, w: Which) -> Option<(u64, app_doc::Part)> {
        let q = self.works.iter().find(|q| q.id == w.0 && q.asm.is_none())?;
        // without what a tool that is still open does
        let mut part = if q.holds() { q.past.before().map_or_else(|| q.part.clone(), |s| s.part.clone()) } else { q.part.clone() };
        part.others = q.part.others.clone();
        Some((q.no, match w.1 { Some(r) => part.row_no(r).unwrap_or(part), None => part }))
    }
    /// Orders what is missing, and puts new shapes in when they are there.
    pub fn shapes_tick(&mut self) {
        // an open part has others around it while it is worked on in its assembly
        if self.asm().is_none() && !self.work().is_some_and(|w| w.within.is_some()) { return; }
        let key = self.needs();
        if self.shapes.need.0 != key {
            // whatever is hidden comes last: only its mass is missed until then
            let (mut all, mut hides) = (HashMap::<Which, bool>::new(), HashMap::<CompId, bool>::new());
            if let Some(a) = self.asm() { for p in self.all_in(&a.doc, 0) { let h = *hides.entry(p.0).or_insert_with(|| a.doc.hidden(p.0)); all.entry(p.2).and_modify(|q| *q &= h).or_insert(h); } }
            else { all.extend(self.near_needs().into_iter().map(|w| (w, false))); }
            // what comes in place of another part is waited for
            if let Some(d) = self.swap_needs() { for p in self.all_in(&d, 0) { all.insert(p.2, false); } }
            let mut need: Vec<(bool, Which)> = all.into_iter().map(|(w, h)| (h, w)).collect();
            need.sort_unstable();
            let need: Vec<Which> = need.into_iter().map(|q| q.1).collect();
            (self.shapes.need, self.shapes.full) = ((key, need), false);
        }
        if !self.shapes.full { self.shapes_order(); }
        // the first ones show at once, and then as often as leaves the window free in between
        let s = &self.shapes;
        if s.fresh && self.asm().is_some() && (s.busy.is_empty() || s.put.is_none_or(|p| p.elapsed() > s.took * 5)) { self.put_shapes(); }
    }
    /// A picture of thousands of parts has millions of triangles, most of them smaller than a point of the screen. So each part gets simpler
    /// shapes for when it is small, made beside the window once everything else is there.
    fn simpler_tick(&mut self) {
        if self.shapes.simpler || !self.shapes.full || self.shapes.fresh { return; }
        let (Some(here), Some(a)) = (self.here, self.asm()) else { return };
        let of = (here, a.dressed);
        if self.shapes.simple == of { return; }
        let all: usize = a.pieces.iter().map(|p| p.is().shown.seen.mesh.tri.len()).sum();
        let mut known = HashSet::new();
        let new: Vec<(kern_occt::Body, Arc<app_engine::Seen>)> = if all < HEAVY { vec![] } else { a.pieces.iter().map(|p| &p.is().shown).filter(|s| { let m = &s.seen.mesh; known.insert(m.kin.0) && m.far.iter().any(|f| f.get().is_none()) }).map(|s| (s.solid.body.clone(), s.seen.clone())).collect() };
        self.shapes.simple = of;
        if new.is_empty() { return; }
        self.shapes.simpler = true;
        self.worker.quiet(move || { for (b, s) in new { app_engine::simpler(&b, &s.mesh); } |a: &mut App| { a.shapes.simpler = false; if let Some(w) = a.work_mut() { w.moved = true; } } });
    }
    fn put_shapes(&mut self) {
        let t = Instant::now();
        self.shapes.fresh = false;
        self.asm_again(true);
        (self.shapes.put, self.shapes.took) = (Some(Instant::now()), t.elapsed());
    }
    fn shapes_order(&mut self) {
        let nos: HashMap<u32, u64> = self.works.iter().map(|w| (w.id, w.no)).collect();
        let need = std::mem::take(&mut self.shapes.need.1);
        let mut full = true;
        for &which in &need {
            let Some(&no) = nos.get(&which.0) else { continue };
            if self.shapes.done.get(&which).is_some_and(|s| s.no == no) { continue; }
            if self.shapes.busy.iter().any(|b| b.0 == which && b.1 == no) { full = false; continue; }
            if self.shapes.busy.len() >= builds() { full = false; break; }
            let Some((no, part)) = self.wanted(which) else { continue };
            full = false;
            self.shapes.busy.retain(|b| { if b.0 == which { b.2.cancel(); } b.0 != which });
            let stop = Cancel::default();
            self.shapes.busy.push((which, no, stop.clone()));
            self.worker.later(move |e| {
                let r = if which.2 { super::mirror::other_hand(e, &part, &stop) } else { whole(e, &part, &stop).map(|(b, s)| (b.failed() > 0, forms(&part, &b, s), vec![])) };
                move |a: &mut App| {
                    a.shapes.busy.retain(|b| b.0 != which || b.1 != no);
                    if let Some((bad, f, turned)) = r {
                        a.shapes.came += u64::from(which.2);
                        a.shapes.turn += 1;
                        a.shapes.done.insert(which, Shape { no, forms: Arc::new(f), bad, turned: Arc::new(turned) });
                        // around a part that is worked on in its assembly they are put by `within_tick`
                        if a.asm().is_some() { a.shapes.fresh = true; if a.shapes.took < Duration::from_millis(4) { a.put_shapes(); } }
                    }
                }
            });
        }
        (self.shapes.need.1, self.shapes.full) = (need, full);
    }
    /// Whether the open assembly shows all its parts as they are now.
    pub fn shapes_ready(&self) -> bool {
        let s = &self.shapes;
        if !s.busy.is_empty() || s.fresh { return false; }
        let Some(a) = self.asm() else { return false };
        (s.full && s.need.0 == self.needs()) || self.built_all(&a.doc)
    }
    pub fn shapes_busy(&self) -> usize { self.shapes.busy.len() }
    /// All bodies that an assembly shows, and how many of its components show nothing.
    pub fn pieced(&self, doc: &Assembly) -> (Vec<Piece>, usize) {
        let (mut pieces, mut missing) = (Vec::<Piece>::new(), 0);
        for (comp, local, which, only, up) in self.all_in(doc, 0) {
            let was = pieces.len();
            let (path, looks): (Vec<u32>, Vec<Comp>) = up.into_iter().unzip();
            if let Some(s) = self.shapes.done.get(&which) {
                // its own mirror image is the part itself, turned the right way
                let (local, which) = match s.turn(only).filter(|_| looks.iter().chain([&doc.comp(comp)]).all(|c| c.bodies.is_empty())) { Some(t) => (t.then(&local), (which.0, which.1, false)), None => (local, which) };
                pieces.extend(s.forms.iter().enumerate().filter(|(_, f)| only.is_none_or(|o| o == f.shown.solid.id)).map(|(body, _)| Piece { comp, local, which, only, path: path.clone(), looks: looks.clone(), body, form: s.forms.clone() }));
            }
            if pieces.len() == was { missing += 1; }
        }
        (pieces, missing)
    }
    /// Whether all parts of an assembly are built as they are now.
    pub fn built_all(&self, doc: &Assembly) -> bool {
        let nos: HashMap<u32, u64> = self.works.iter().filter(|q| q.asm.is_none()).map(|w| (w.id, w.no)).collect();
        self.all_in(doc, 0).iter().all(|(_, _, which, ..)| nos.get(&which.0).is_none_or(|no| self.shapes.done.get(which).is_some_and(|s| s.no == *no)))
    }
    /// Puts the pieces of an assembly together from the parts as they are now, and the joints back on their faces.
    fn arrange(&mut self, id: u32) {
        let Some(a) = self.works.iter().find(|w| w.id == id).and_then(|w| w.asm.as_ref()) else { return };
        let (t, (pieces, missing)) = (self.t, self.pieced(&a.doc));
        let same = pieces.len() == a.pieces.len() && pieces.iter().zip(&a.pieces).all(|(a, b)| a.comp == b.comp && a.local == b.local && a.path == b.path && a.which == b.which && a.only == b.only && a.looks == b.looks && a.body == b.body && Arc::ptr_eq(&a.form, &b.form));
        let news: Vec<(Which, u64)> = self.shapes.done.iter().map(|(w, s)| (*w, s.no)).collect();
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        let was = w.asm.as_ref().map_or(0, |a| a.pieces.len());
        let mut again = false;
        if let Some(a) = &mut w.asm {
            a.missing = missing;
            let grips = |p: &Piece| !p.path.is_empty();
            let stirred = !same && (a.pieces.iter().any(grips) || pieces.iter().any(grips)) && a.doc.grips.values().flatten().any(|g| !g.inner.is_empty());
            if !same { a.pieces = pieces; a.check.forget(); a.fast.again(); }
            // a part that changed takes its joints along, and so does one that stands elsewhere in an assembly in this one
            let other = news.iter().any(|(w, no)| a.seen.get(w).is_some_and(|n| n != no));
            if stirred || other { a.regrip(); }
            if other { a.recount |= !a.doc.drives.is_empty(); a.fast.shaped = true; }
            if (stirred || other) && a.regrip_manys() | a.doc.follow() { a.doc.mech.solve(); again = true; }
            a.seen = news.into_iter().collect();
        }
        // new holes have new copies, which need their pieces
        if again { self.arrange(id); return; }
        self.stand_beside(id);
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        // colours may be new although the shapes are not
        w.dress_asm(t);
        if !same && w.own_view && w.room.w > 0.0 { w.fit(was == 0); }
    }

    // ---- time ----
    pub fn asm_tick(&mut self, ms: f64) -> bool {
        self.shapes_tick();
        self.simpler_tick();
        self.swap_tick();
        if self.asm().is_some_and(|a| a.recount) && self.shapes_ready() { self.link_again(); }
        let (clock, t) = (self.clock, self.t);
        let Some(w) = self.work_mut() else { return false };
        w.clock = clock;
        let Some(a) = &mut w.asm else { return false };
        let (mut busy, mut near) = (false, false);
        if let Some(g) = &a.glide { if clock - g.since >= GLIDE { a.glide = None; } busy = true; }
        if (a.apart - a.apart_to).abs() > 1e-9 {
            let step = ms / 1e3 * 1.6;
            a.apart = if a.apart < a.apart_to { (a.apart + step).min(a.apart_to) } else { (a.apart - step).max(a.apart_to) };
            (busy, near) = (true, a.apart <= 0.0);
        }
        let mut over = false;
        if let Some(p) = &mut a.play {
            p.at += ms / 1e3;
            let long = p.track.seconds();
            if p.at >= long { if p.round && long > 0.0 { p.at %= long; } else { p.at = long; over = true; } }
            p.track.show(&mut a.doc.mech, p.at);
            busy = true;
        }
        if busy { w.stand(); if near { w.paint_asm(t, false); } self.dirty = true; self.check_soon(); }
        if over { self.asm_played(); }
        self.check_tick();
        self.cables_tick();
        self.run_tick();
        self.mach_tick();
        let busy = self.howto_tick(ms) || busy;
        let busy = self.stack_tick() || busy;
        busy
    }
    /// The movement has come to its end.
    fn asm_played(&mut self) {
        let clock = self.clock;
        let Some(w) = self.work_mut() else { return };
        let Some(p) = w.asm.as_mut().and_then(|a| a.play.take()) else { return };
        if !p.stay && let Some(a) = &mut w.asm { a.doc.mech = p.was; } else {
            let now = w.mark();
            if w.past.end(&now) { w.tie(); self.file.touch(clock); }
        }
        self.asm_again(false);
    }
    /// Before a page takes the stage: everything stands in its place, and nothing is in the hand.
    pub fn asm_rests(&mut self) {
        if self.asm().is_none() { return; }
        self.asm_halt();
        let Some(w) = self.work_mut() else { return };
        if let Some(a) = &mut w.asm { a.sel.clear(); (a.hot, a.joining, a.pull, a.list, a.run) = (None, None, None, false, None); (a.want, a.line, a.swap, a.cables.making, a.cables.point) = (None, None, None, None, None); (a.apart, a.apart_to, a.explode) = (0.0, 0.0, false); }
        w.stand();
    }
    /// Whatever moves by itself stops: a movement that is only shown goes back to where it began.
    pub fn asm_halt(&mut self) -> bool {
        if self.run_stop() { return true; }
        let Some(a) = self.asm_mut() else { return false };
        a.glide = None;
        if a.play.is_none() { return false; }
        self.asm_played();
        true
    }
    fn asm_run(&mut self, track: Track, stay: bool, round: bool, name: Said) {
        if track.seconds() <= 0.0 { return; }
        let calm = self.calm();
        let Some(w) = self.work_mut() else { return };
        if stay { w.past.begin(&w.mark()); }
        let Some(a) = &mut w.asm else { return };
        let at = if calm && stay { track.seconds() } else { 0.0 };
        a.play = Some(Playing { track, at, stay, was: a.doc.mech.clone(), name, round });
        (a.apart, a.apart_to, a.explode) = (0.0, 0.0, false);
        self.dirty = true;
    }
    /// For a film: a joint goes evenly by so much.
    pub fn film_joint(&mut self, name: &str, by: f64, secs: f64) -> Result<(), Said> {
        let m = self.mech().ok_or(ecad_say::code("no assembly"))?;
        let q = m.joints().iter().find(|j| j.name.split(' ').next() == Some(name)).ok_or(ecad_say::code("no such joint"))?;
        let val = q.id.val(0);
        let legs = [Leg { to: vec![(val, q.now() + by)], seconds: secs, even: true }];
        let t = m.motion(&legs, 60.0).map_err(|e| e.why)?;
        self.asm_run(t, true, false, Said::name(name.to_string()));
        Ok(())
    }
    /// Shows how a joint moves: up to one end, to the other and back.
    pub fn show_joint(&mut self, j: JointId) {
        if self.asm_halt() { return; }
        let Some(m) = self.mech() else { return };
        let Some(q) = m.joint(j) else { return };
        let mut legs = vec![];
        for (k, ((unit, _), v)) in q.kind.values().iter().zip(q.values()).enumerate() {
            let val = j.val(k as u8);
            let (free, r) = (if *unit == Unit::Degrees { 180.0 } else { m.size() * 0.15 }, m.range(val));
            let Ok(r) = r else { continue };
            let hi = r.hi.unwrap_or(v.now + free).min(v.now + 2.0 * free);
            let lo = r.lo.unwrap_or(v.now - free).max(v.now - 2.0 * free);
            if hi - lo < 1e-6 { continue; }
            // a wheel simply goes round
            if r.hi.is_none() && r.lo.is_none() && *unit == Unit::Degrees { legs.push(Leg::new(val, v.now + 360.0).seconds(3.0)); continue; }
            let speed = |by: f64| (by.abs() / if *unit == Unit::Degrees { 90.0 } else { free.max(1.0) * 1.2 }).clamp(0.25, 3.0);
            for (from, to) in [(v.now, hi), (hi, lo), (lo, v.now)] { if (to - from).abs() > 1e-6 { legs.push(Leg::new(val, to).seconds(speed(to - from))); } }
        }
        let track = if legs.is_empty() { None } else { m.motion(&legs, 60.0).ok() };
        let name = self.asm().map_or(Said::default(), |a| a.joint_name(j));
        match track { Some(t) => self.asm_run(t, false, false, name), None => self.tell(&say!("{name} cannot move: other joints hold both sides"), None) }
    }
    /// All joints go to where they are at rest: the pose that was kept as the start, or 0.
    pub fn start_pose(&mut self) {
        self.asm_halt();
        let Some(a) = self.asm() else { return };
        if a.doc.poses.is_empty() { let mut m = a.doc.mech.clone(); if m.joints().iter().flat_map(|j| j.values()).all(|v| v.rest.is_none()) { for j in a.doc.mech.joints() { for k in 0..j.kind.free() { let v = j.values()[k]; m.set_rest(j.id.val(k as u8), Some(v.within(0.0))).ok(); } } } match m.home() { Ok(t) => self.asm_run(t, true, false, say!("Start")), Err(e) => self.tell(&e.why, None) } } else { self.go_pose(0); }
    }
    /// Which numbers a pose sets, without those that follow others by a gear or a loop.
    fn leg_to(&self, i: usize) -> Option<Leg> {
        let a = self.asm()?;
        let p = a.doc.poses.get(i)?;
        let follows: BTreeSet<(u32, u32)> = a.doc.mech.links().iter().filter(|l| l.on).map(|l| (l.to.joint.number(), u32::from(l.to.k))).collect();
        let to: Vec<(Val, f64)> = p.at.iter().filter(|(k, _)| !follows.contains(k)).map(|((j, k), v)| (JointId::new(*j).val(*k as u8), *v)).filter(|(v, _)| a.doc.mech.joint(v.joint).is_some_and(|j| j.on && j.values()[v.k as usize].drive.is_none())).collect();
        (!to.is_empty()).then_some(Leg { to, seconds: p.secs.max(0.05), even: false })
    }
    pub fn go_pose(&mut self, i: usize) {
        self.asm_halt();
        let (Some(l), Some(m)) = (self.leg_to(i), self.mech()) else { return };
        match m.motion(&[l], 60.0) { Ok(t) => { let n = self.asm().and_then(|a| a.doc.poses.get(i)).map_or(Said::default(), |p| super::pose_name(&p.name)); self.asm_run(t, true, false, n) } Err(e) => self.tell(&e.why, None) }
    }
    /// All poses, one after the other, again and again.
    pub fn play_poses(&mut self) {
        if self.asm_halt() { return; }
        let Some(a) = self.asm() else { return };
        let mut legs: Vec<Leg> = (0..a.doc.poses.len()).filter_map(|i| self.leg_to(i)).collect();
        if legs.len() > 1 { legs.push(legs[0].clone()); }
        // it begins at the first one
        let mut m = a.doc.mech.clone();
        if let Some(l) = legs.first() && let Ok(t) = m.motion(std::slice::from_ref(l), 10.0) { t.show(&mut m, t.seconds()); if legs.len() > 1 { legs.remove(0); } }
        match m.motion(&legs, 60.0) { Ok(t) => self.asm_run(t, false, true, say!("Poses")), Err(e) => self.tell(&e.why, None) }
    }
    pub fn keep_pose(&mut self) {
        let r = self.asm_edit(|d| { let n = (1..).map(|i| if i == 1 { "Start".to_string() } else { ecad_say::plain!("Pose {i}") }).find(|n| !d.poses.iter().any(|p| p.name == *n)).unwrap_or_default(); let p = d.pose(&n); d.poses.push(p); Ok(super::pose_name(&n)) });
        if let Some(n) = r { self.tell_done(&say!("{n} is kept")); }
    }

    // ---- the stage ----
    /// What the pointer does on the stage of an assembly. `false`: the view takes it, as it does with a part.
    pub fn asm_on_stage(&mut self, r: &Raw) -> bool {
        if self.asm().is_none() || self.page().is_some() || self.tool().is_some() { return false; }
        match r {
            Raw::Move(p, m) => { self.at = Some(*p); self.asm_hover(*p, *m); true }
            Raw::Leave => { let t = self.t; self.norms_leave(); self.fasten_leave(); self.at = None; if let Some(w) = self.work_mut() { if let Some(a) = &mut w.asm { a.hot = None; if let Some(j) = &mut a.joining { j.hot = None; } } w.paint_asm(t, false); } true }
            Raw::Down(d) if d.button == 0 => { self.menu = None; self.live = None; self.asm_take(d.at) }
            Raw::Drag(d) if self.cable_holds() => {
                if !d.moved { return true; }
                if let Some(g) = &mut self.grab { g.moved = true; }
                self.at = Some(d.at);
                let free = self.mods.alt;
                self.cable_pull(d.at, free);
                true
            }
            Raw::Up(d) if self.cable_holds() => {
                self.grab = None;
                let moved = self.asm().and_then(|a| a.cables.hand).is_some_and(|h| h.moved);
                self.cable_let_go(d.phase == Phase::Stop);
                if !moved && d.phase != Phase::Stop { self.asm_click(d.at, d.mods); }
                true
            }
            Raw::Drag(d) if self.run_holds() => { if let Some(g) = &mut self.grab { g.moved |= d.moved; } self.at = Some(d.at); self.run_pull(d.at); true }
            Raw::Up(_) if self.run_holds() => { self.grab = None; self.run_let_go(); true }
            Raw::Drag(d) if self.asm().is_some_and(|a| a.pull.is_some()) => {
                if !d.moved { return true; }
                if let Some(g) = &mut self.grab { g.moved = true; }
                self.at = Some(d.at);
                self.asm_pull(d.at);
                true
            }
            Raw::Up(d) if self.asm().is_some_and(|a| a.pull.is_some()) => {
                self.grab = None;
                let Some(p) = self.asm_mut().and_then(|a| a.pull.take()) else { return true };
                self.dirty = true;
                // pulled at, but it could not move that way: then the gesture it began is over too
                if !p.moved && d.phase != Phase::Stop && let Some(w) = self.work_mut() { w.past.cancel(); }
                if d.phase == Phase::Stop { self.asm_back(); }
                else if p.moved { self.settle(); self.check_soon(); self.cables_soon(); }
                else {
                    // pulled, and it could not follow: nothing has changed, and nothing goes on
                    if let Some(w) = self.work_mut() { w.past.cancel(); }
                    if d.double { self.asm_double(d.at); } else { self.asm_click(d.at, d.mods); }
                }
                true
            }
            Raw::Up(d) if self.grab.is_some_and(|g| !g.moved) && d.phase != Phase::Stop => match d.button {
                0 => { self.grab = None; if d.double { self.asm_double(d.at); } else { self.asm_click(d.at, d.mods); } true }
                2 => { self.grab = None; self.asm_right(d.at); true }
                _ => false,
            },
            _ => false,
        }
    }
    /// The change that goes on is taken back.
    pub fn asm_back(&mut self) {
        let Some(w) = self.work_mut() else { return };
        if let Some(s) = w.past.cancel() { w.back_to(s); }
        self.asm_again(false);
    }
    fn asm_hover(&mut self, p: Pt, m: Mods) {
        let free = m.alt;
        self.still = true;
        let t = self.t;
        if self.stack().is_some() { self.stack_hover(p); self.still = false; return; }
        if self.joining_hover(p) || self.many_hover(p) || self.norms_hover(p) || self.fasten_hover(p, free) || self.cable_hover(p, free) || self.remark_hover(p) { self.still = false; return; }
        let Some(w) = self.work_mut() else { return };
        if w.flight.is_some() || w.asm.as_ref().is_some_and(|a| a.howto.is_some()) { return; }
        let hot = w.comp_under(p).and_then(|(c, ..)| Some(On::Comp(w.asm.as_ref()?.shown_as(c))));
        let Some(a) = &mut w.asm else { return };
        if a.hot == hot { return; }
        a.hot = hot;
        w.paint_asm(t, false);
        self.still = false;
    }
    /// Takes hold of what can move. What stands still lets the view turn instead.
    fn asm_take(&mut self, p: Pt) -> bool {
        if self.norms_aims() || self.fasten_on() || self.remarks_on() { return false; }
        let Some(w) = self.work() else { return false };
        let Some(a) = &w.asm else { return false };
        if a.runs() { let is = self.run_take(p); if is { self.grab = Some(Grab { turn: Turn::Orbit, pivot: Vec3::ZERO, moved: false, tool: true }); self.still = true; } return is; }
        if self.howto().is_some() || self.stack().is_some() { return false; }
        if self.cable_take(p) { return true; }
        let Some(a) = self.asm() else { return false };
        if a.joining.is_some() || a.want.is_some() || a.cables.making.is_some() || a.apart > 0.0 || a.play.is_some() || self.dot_under(p).is_some() { return false; }
        let Some(w) = self.work() else { return false };
        let Some((c, at, _)) = w.comp_under(p) else { return false };
        let loose = a.doc.mech.state().loose.iter().any(|l| l.0 == c);
        if !loose { return false; }
        let before = a.check.hits.iter().map(|h| (h.a, h.b)).collect();
        if let Some(a) = self.asm_mut() { a.glide = None; a.pull = Some(Pull { comp: c, drag: Drag::new(c, at), at, moved: false, before, held: None, stops: vec![] }); }
        self.grab = Some(Grab { turn: Turn::Orbit, pivot: Vec3::ZERO, moved: false, tool: true });
        self.still = true;
        true
    }
    fn asm_pull(&mut self, p: Pt) {
        let clock = self.clock;
        let Some(w) = self.work_mut() else { return };
        let (x, y) = w.local(p);
        let ray = w.eye().ray(x, y);
        if !w.past.is_open() { w.past.begin(&w.mark()); }
        let Some(a) = &mut w.asm else { return };
        let Some(mut pull) = a.pull.take() else { return };
        let was = a.stop.then(|| a.doc.mech.clone());
        let d = pull.drag.step(&mut a.doc.mech, Target::Line { from: ray.o, along: ray.d });
        pull.moved |= d.moved > 1e-6;
        (pull.stops, pull.held) = (d.stops, None);
        let from = pull.at;
        pull.at = d.at;
        if let Some(was) = was && d.moved > 1e-9 && let Some(hit) = a.runs_into(&was, &pull.before) {
            // as far as it goes without touching: halves of the way, from the last place where all was well
            let (mut lo, mut hi, mut best) = (0.0, 1.0, was.clone());
            for _ in 0..7 {
                let t = (lo + hi) / 2.0;
                let mut m = was.clone();
                Drag::new(pull.comp, from).step(&mut m, Target::Point(from.lerp(d.at, t)));
                a.doc.mech = m;
                if a.runs_into(&was, &pull.before).is_some() { hi = t; } else { lo = t; best = a.doc.mech.clone(); }
            }
            a.doc.mech = best;
            pull.at = from.lerp(d.at, lo);
            pull.held = Some(hit);
        }
        a.pull = Some(pull);
        w.no += 1;
        w.asked = w.no;
        w.have = w.no;
        w.touched = clock;
        w.stand();
        self.check_soon();
        self.dirty = true;
    }
    fn asm_click(&mut self, p: Pt, m: Mods) {
        if self.howto().is_some() { if let Some(i) = self.work().and_then(|w| w.comp_under(p)).map(|u| u.2) { self.howto_click(i); } return; }
        if self.stack().is_some() { self.stack_click(p); return; }
        if self.joining_click(p) || self.many_click(p) || self.norms_click(p) || self.fasten_click(p, m.alt) || self.cable_click(p, m.alt) || self.remark_click(p) { return; }
        let under = self.work().and_then(|w| w.comp_under(p)).map(|u| u.0);
        if let (Some(c), false, Some(a)) = (under, m.shift || m.ctrl, self.asm_mut()) { a.step_into(c); }
        let hit = self.work().and_then(|w| w.comp_under(p)).and_then(|(c, ..)| Some(On::Comp(self.asm()?.shown_as(c))));
        self.asm_pick_on_stage(hit, m.shift || m.ctrl);
    }
    /// Picks what was clicked in the view, and brings its row into sight: the list can be much longer than the window.
    /// Only from here, or the list would move under a click on one of its own rows.
    pub(crate) fn asm_pick_on_stage(&mut self, what: Option<On>, add: bool) {
        self.asm_pick(what, add);
        if let Some(On::Cable(k)) = self.asm().and_then(|a| a.sel.last()) { self.reveal = Some(app_ui::el::key(("cable", *k))); }
        if let Some(On::Comp(c)) = self.asm().and_then(|a| a.sel.last()) { self.reveal = Some(match self.asm().and_then(|a| a.row_of(*c)) { Some(m) => app_ui::el::key(("many", m)), None => app_ui::el::key(("comp", c.number())) }); }
    }
    fn asm_double(&mut self, p: Pt) {
        if self.howto().is_some() || self.stack().is_some() || self.norms_aims() || self.fasten_on() || self.cable_making() || self.remarks_on() { return; }
        // a standard part is not opened, it gets another size
        if let Some((c, ..)) = self.work().and_then(|w| w.comp_under(p)) { if self.norm_of(c).is_some() { self.norms_edit(c); } else if !self.gears_edit(c) { self.edit_in_place(c); } }
    }
    fn asm_right(&mut self, p: Pt) {
        if self.howto().is_some() { return; }
        if self.stack().is_some() { self.stack_escape(); return; }
        if self.cable_making() { self.asm_escape(); return; }
        if let Some(k) = self.work().and_then(|w| w.cable_under(p)) { self.cable_menu(k); return; }
        let hit = self.work().and_then(|w| w.comp_under(p)).and_then(|(c, ..)| Some(On::Comp(self.asm()?.shown_as(c))));
        match hit { Some(On::Comp(c)) => { if !self.asm().is_some_and(|a| a.sel.contains(&On::Comp(c))) { self.asm_pick_on_stage(Some(On::Comp(c)), false); } self.comp_menu(c); } _ => { self.asm_pick(None, false); let l = self.asm_menu(); self.menu_at(p, l); } }
    }
    pub fn asm_pick(&mut self, what: Option<On>, add: bool) {
        // in the instructions a part of the list leads to its step
        if self.howto().is_some() { if let Some(On::Comp(c)) = what && let Some(i) = self.asm().and_then(|a| a.pieces.iter().position(|p| a.doc.mech.is_in(p.comp, c))) { self.howto_click(i); } return; }
        if what.is_some() { self.close_stack(); }
        let t = self.t;
        self.stop_typing();
        let Some(w) = self.work_mut() else { return };
        let Some(a) = &mut w.asm else { return };
        let was = a.sel.clone();
        match what {
            None => if !add { a.sel.clear(); },
            Some(s) if add && matches!(s, On::Comp(_)) => { a.sel.retain(|q| matches!(q, On::Comp(_))); if let Some(i) = a.sel.iter().position(|q| *q == s) { a.sel.remove(i); } else { a.sel.push(s); } }
            Some(s) => a.sel = vec![s],
        }
        if a.sel[..] != was[..] { a.cables.point = None; a.cables.hot = None; }
        if a.swap.as_ref().is_some_and(|s| a.sel[..] != [On::Comp(s.comp)]) { a.swap = None; }
        w.paint_asm(t, false);
        self.dirty = true;
    }
    pub fn asm_point(&mut self, what: Option<On>) {
        let t = self.t;
        if let Some(w) = self.work_mut() && let Some(a) = &mut w.asm && a.hot != what { a.hot = what; w.paint_asm(t, false); }
    }
    /// Where the numbers of an assembly are is one press of a key away, as with a part.
    pub fn asm_key(&mut self, k: &str) -> Option<bool> {
        self.asm()?;
        // the order is looked at, not the parts
        if self.howto().is_some() && !matches!(k, "Space" | "Right" | "Down" | "PageDown" | "Left" | "Up" | "PageUp" | "N" | "X" | "F6" | "Home" | "Tab" | "Shift A" | "?" | "F1") { return Some(false); }
        let (c, j) = self.asm().map(|a| (a.comps(), a.joint()))?;
        Some(match k {
            "J" => { self.join_start(); true }
            "C" => { if self.cable_making() { self.asm_escape(); } else { self.cable_start(app_doc::cables::Sort::Cable); } true }
            "L" => { self.link_start(); true }
            "F" => { if !self.close_fasten() { self.open_fasten(); } true }
            "I" | "Shift I" => { let at = self.at.unwrap_or(self.stage().mid()); self.insert_menu(app_ui::el::To::Box(app_ui::geom::rect(at.x, at.y, 0.0, 0.0)), app_ui::el::Side::Below); true }
            "Del" | "Backspace" => { self.asm_delete(); true }
            "F2" => { match (&c[..], j) { _ if self.asm().is_some_and(|a| a.cable().is_some()) => { if let Some(k) = self.asm().and_then(Asm::cable) { self.rename(crate::app::Named::Cable(k)); } } ([c], _) => self.rename(crate::app::Named::Comp(c.number())), (_, Some(j)) => self.rename(crate::app::Named::Joint(j.number())), _ if self.asm().is_some_and(|a| a.link().is_some()) => { let l = self.asm().and_then(super::Asm::link).map_or(0, app_doc::app_joint::LinkId::number); self.rename(crate::app::Named::Link(l)); } _ if self.asm().is_some_and(|a| a.many().is_some()) => { let id = self.asm().and_then(|a| a.many()).map_or(0, |m| m.id); self.left = true; self.sized(); self.rename(crate::app::Named::Many(id)); } _ => self.rename(crate::app::Named::Part) } true }
            "V" => { if let Some(k) = self.asm().and_then(Asm::cable) { self.cable_edit(k, |c| c.hide = !c.hide); } for c in c { self.show_comp(c); } true }
            "G" => { self.group(); true }
            "Enter" => { if let [c] = c[..] { self.edit_in_place(c); } else if let Some(j) = j { self.show_joint(j); } else if let Some(l) = self.asm().and_then(super::Asm::link) { self.show_link(l); } true }
            "Space" if self.howto().is_some() => { self.howto_play(true); true }
            "Right" | "Down" | "PageDown" if self.howto().is_some() => { self.howto_next(1); true }
            "Left" | "Up" | "PageUp" if self.howto().is_some() => { self.howto_next(-1); true }
            "Space" => { if self.asm().is_some_and(super::Asm::runs) { self.run_pause(); } else if self.asm().is_some_and(|a| a.run.is_some()) { self.run_start(); } else { self.play_poses(); } true }
            "N" => { self.look_along(Vec3::Z); true }
            "X" => { self.start("section"); true }
            "F6" | "Home" | "Tab" | "Shift A" | "?" | "F1" => return None,
            k if k.len() == 1 && k.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-') => return None,
            _ => false,
        })
    }
    pub fn asm_escape(&mut self) -> bool {
        if self.asm().is_none() { return false; }
        if self.asm_halt() { return true; }
        let t = self.t;
        let Some(w) = self.work_mut() else { return false };
        let Some(a) = &mut w.asm else { return false };
        if a.howto.is_some() { return self.howto_escape(); }
        if a.stack.is_some() { return self.stack_escape(); }
        if a.run.take().is_some() { return true; }
        if a.mach.page.take().is_some() { self.dirty = true; return true; }
        if a.cables.making.take().is_some() { w.paint_asm(t, false); self.dirty = true; return true; }
        if a.cables.point.take().is_some() { self.dirty = true; return true; }
        if a.joining.take().is_some() { w.paint_asm(t, false); return true; }
        if a.want.take().is_some() { a.line = None; w.paint_asm(t, false); return true; }
        if a.swap.take().is_some() { return true; }
        if a.cables.page.take().is_some() { self.dirty = true; return true; }
        if a.list { a.list = false; return true; }
        if a.explode { (a.explode, a.apart, a.apart_to) = (false, 0.0, 0.0); w.stand(); self.check_soon(); return true; }
        if !a.sel.is_empty() { self.asm_pick(None, false); return true; }
        false
    }

    // ---- what can be done with a component ----
    /// Opens what a component shows, alone. `edit_in_place` keeps the others around it.
    pub fn open_comp(&mut self, c: CompId) {
        let Some(a) = self.asm() else { return };
        match a.doc.of(c).clone() {
            Of::Part(p) | Of::Assembly(p) => if self.works.iter().any(|w| w.id == p) { self.go(Some(p)); if self.work().is_some_and(|w| w.within.is_some()) { self.leave_near(); } } else { self.tell(say!("Its part is not in this project any more"), None); },
            Of::Group => { let n = c.number(); if let Some(a) = self.asm_mut() && !a.folded.remove(&n) { a.folded.insert(n); } }
        }
    }
    pub fn show_comp(&mut self, c: CompId) { self.sight_off(); self.asm_edit(|d| { if let Some(q) = d.comps.get_mut(&c.number()) { q.hide = !q.hide; } Ok(()) }); }
    /// Hides all others, or shows all again when they are hidden.
    pub fn only_comp(&mut self, c: CompId) {
        self.asm_edit(|d| {
            let near: BTreeSet<u32> = d.mech.components().iter().map(|q| q.id).filter(|q| d.mech.is_in(*q, c) || d.mech.is_in(c, *q)).map(CompId::number).collect();
            let alone = d.comps.iter().all(|(k, q)| near.contains(k) || q.hide);
            for (k, q) in &mut d.comps { if !near.contains(k) { q.hide = !alone; } else { q.hide = false; } }
            Ok(())
        });
    }
    pub fn show_all_comps(&mut self) { self.asm_edit(|d| { for q in d.comps.values_mut() { q.hide = false; } Ok(()) }); }

    pub fn fix_comp(&mut self, c: CompId, on: bool) { self.asm_edit(|d| d.mech.set_ground(c, on).map_err(|e| e.why)); }
    pub fn copy_comp(&mut self, c: CompId) {
        let Some(by) = self.asm().map(|a| { let s = a.bounds(Some(c)).size(); if s.x <= s.y { Vec3::new(s.x * 1.25 + 5.0, 0.0, 0.0) } else { Vec3::new(0.0, -s.y * 1.25 - 5.0, 0.0) } }) else { return };
        if let Some(n) = self.asm_edit(|d| d.copy(c, by).ok_or_else(|| say!("It cannot be copied"))) { self.asm_pick(Some(On::Comp(n)), false); }
    }
    pub fn asm_delete(&mut self) {
        if self.cable_delete() { return; }
        let Some(a) = self.asm() else { return };
        if let Some(id) = a.many().map(|m| m.id) { self.many_delete(id); return; }
        if let Some(j) = a.joint() {
            if let Some((id, of)) = a.doc.joint_of(j) { let (m, n) = (a.doc.many(id).map_or(String::new(), |m| m.name.clone()), a.joint_name(of)); self.tell(&say!("It follows {n}, as {m} says. Delete that one, and it goes too"), Some((say!("Show it"), act(move |a| a.asm_pick(Some(On::Joint(of)), false))))); return; }
            let n = a.joint_name(j); self.asm_edit(|d| { d.remove_joint(j); Ok(()) }); self.tell_done(&say!("Deleted: {n}")); return; }
        if let Some(l) = a.link() {
            if let Some((id, of)) = a.doc.link_from(l) { let (m, n) = (a.doc.many(id).map_or(String::new(), |m| m.name.clone()), a.link_name(of)); self.tell(&say!("It follows {n}, as {m} says. Delete that one, and it goes too"), Some((say!("Show it"), act(move |a| a.asm_pick(Some(On::Link(of)), false))))); return; }
            let n = a.link_name(l); self.asm_edit(|d| { d.mech.remove_link(l); Ok(()) }); self.tell_done(say!("Deleted: {n}")); return;
        }
        let ids = a.comps();
        if ids.is_empty() { return; }
        let what = if let [c] = ids[..] { a.name(c) } else { say!("{n} component|{n} components", n = ids.len()) };
        if let Some(n) = self.asm_edit(|d| Ok(d.remove(&ids))) { self.tell_done(if n > 0 { say!("Deleted: {what}, and {n} joint on it|Deleted: {what}, and {n} joints on it") } else { say!("Deleted: {what}") }); }
    }
    /// Puts what is picked into a group of its own. Joints keep working through it.
    pub fn group(&mut self) {
        let Some(a) = self.asm() else { return };
        let ids = a.comps();
        if ids.is_empty() { self.tell(say!("Pick the parts that belong together first. Shift + click picks more than one."), None); return; }
        let holder = a.doc.mech.component(ids[0]).and_then(|c| c.holder);
        let r = self.asm_edit(|d| {
            let g = d.insert("Group", Comp::default(), Place::HOME);
            d.mech.set_ground(g, false).and_then(|()| d.mech.set_flexible(g, true)).and_then(|()| d.mech.nest(g, holder)).map_err(|e| e.why)?;
            for c in ids { d.mech.nest(c, Some(g)).map_err(|e| e.why)?; }
            Ok(g)
        });
        if let Some(g) = r { self.asm_pick(Some(On::Comp(g)), false); self.left = true; self.sized(); self.rename(crate::app::Named::Comp(g.number())); }
    }
    /// The group goes, what it holds stays where it is.
    pub fn ungroup(&mut self, g: CompId) {
        self.asm_edit(|d| {
            let up = d.mech.component(g).and_then(|c| c.holder);
            let kids: Vec<CompId> = d.mech.held(Some(g)).map(|c| c.id).collect();
            for k in kids { d.mech.nest(k, up).map_err(|e| e.why)?; }
            d.remove(&[g]);
            Ok(())
        });
    }
    pub fn nest_comp(&mut self, c: CompId, to: Option<CompId>) { self.asm_edit(|d| d.mech.nest(c, to).map_err(|e| e.why)); }
    pub fn explode(&mut self) {
        self.close_howto();
        self.close_stack();
        self.close_trial();
        self.asm_halt();
        let (calm, t) = (self.calm(), self.t);
        let Some(w) = self.work_mut() else { return };
        let Some(a) = &mut w.asm else { return };
        a.explode = !a.explode;
        let was = a.apart;
        if a.explode { a.plan_apart(); a.apart_to = super::apart::FREE; } else { a.apart_to = 0.0; }
        // the view makes room for how it will stand
        a.apart = a.apart_to;
        w.stand();
        if w.own_view { w.fit(false); }
        if !calm { if let Some(a) = &mut w.asm { a.apart = was; } w.stand(); }
        w.paint_asm(t, false);
        self.check_soon();
        self.dirty = true;
    }
    pub fn pull_apart(&mut self, to: f64) { if let Some(w) = self.work_mut() { if let Some(a) = &mut w.asm { a.apart = to.clamp(0.0, 1.0); a.apart_to = a.apart; } w.stand(); } self.dirty = true; }
}

impl Asm {
    /// How a component is picked: from inside a folded group its group stands for it.
    pub fn shown_as(&self, c: CompId) -> CompId {
        let (mut at, mut out) = (Some(c), c);
        while let Some(q) = at { if self.folded.contains(&q.number()) { out = q; } at = self.doc.mech.component(q).and_then(|q| q.holder); }
        out
    }
    /// A click on a folded group takes the group. The next one goes a level deeper: the group opens and shows what was clicked in it.
    fn step_into(&mut self, c: CompId) {
        let s = self.shown_as(c);
        if s != c && self.sel == [On::Comp(s)] { self.folded.remove(&s.number()); }
    }
}
impl Work {
    pub fn back_to(&mut self, s: Snap) { (self.part, self.sel) = (s.part, s.sel); if let (Some(a), Some(d)) = (&mut self.asm, s.asm) { a.doc = (*d).clone(); /* its joints may be from before a part changed */ a.seen.values_mut().for_each(|n| *n = u64::MAX); } self.changed(); }
}
