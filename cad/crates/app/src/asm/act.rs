//! What a click, a key and time do to an assembly.
use super::{Asm, GLIDE, Glide, On, Piece, Shape, Which, forms};
use crate::app::{App, Grab};
use crate::kit::*;
use crate::set::Turn;
use crate::work::{Snap, Work};
use crate::worker::whole;
use app_doc::names::Body;
use app_doc::app_joint::{self as joint, CompId, Drag, JointId, Leg, Place, Target, Track, Unit, Val};
use app_doc::assembly::{Assembly, Comp, Of};
use app_ui::el::{Mods, Phase, Raw};
use app_ui::geom::Pt;
use kern_math::{Transform, Vec3};
use kern_script::kernel::Cancel;
use std::collections::BTreeSet;
use std::sync::Arc;

/// A component that is pulled along with the pointer.
pub struct Pull { pub comp: CompId, drag: Drag, pub at: Vec3, pub moved: bool, /** Pairs that ran into each other before it moved. */ before: BTreeSet<(usize, usize)>, /** It is held back by something it ran into. */ pub held: Option<(usize, usize)>, /** Limits that hold it back. */ pub stops: Vec<Val> }
/// A movement that runs. When it is over the joints stand where they stood, unless it was meant to stay.
pub struct Playing { pub track: Track, pub at: f64, pub stay: bool, was: joint::Assembly, pub name: String, /** Again and again until it is stopped. */ pub round: bool }

impl Playing { /** Where everything stood before. */ pub fn before(&self) -> &joint::Assembly { &self.was } }

/// Builds that run side by side at most.
fn builds() -> usize { std::thread::available_parallelism().map_or(3, |n| n.get().max(3)) }
#[derive(Default)]
pub struct Shapes { pub done: std::collections::HashMap<Which, Shape>, busy: Vec<(Which, u64, Cancel)> }

impl App {
    pub fn asm(&self) -> Option<&Asm> { self.work()?.asm.as_deref() }
    pub fn asm_mut(&mut self) -> Option<&mut Asm> { self.work_mut()?.asm.as_deref_mut() }
    pub fn mech(&self) -> Option<&joint::Assembly> { Some(&self.asm()?.doc.mech) }

    // ---- changing it ----
    /// A change that belongs to the gesture that goes on, undone as one with the others until `settle`.
    pub fn asm_change<R>(&mut self, f: impl FnOnce(&mut Assembly) -> Result<R, String>) -> Result<R, String> {
        let clock = self.clock;
        self.asm_halt();
        let Some(w) = self.work_mut().filter(|w| w.asm.is_some()) else { return Err("No assembly is open".into()) };
        let had = w.past.is_open();
        w.past.begin(&w.mark());
        let Some(a) = w.asm.as_deref_mut() else { return Err("No assembly is open".into()) };
        let was = a.doc.clone();
        match f(&mut a.doc) {
            Ok(r) => { a.doc.sweep(); w.touched = clock; w.changed(); self.asm_again(false); Ok(r) }
            Err(e) => { a.doc = was; if !had { w.past.cancel(); } Err(e) }
        }
    }
    pub fn asm_edit<R>(&mut self, f: impl FnOnce(&mut Assembly) -> Result<R, String>) -> Option<R> {
        match self.asm_change(f) { Ok(r) => { self.settle(); Some(r) } Err(e) => { self.tell(&e, None); None } }
    }
    /// The same, and what moved glides to its new place.
    pub fn asm_glide<R>(&mut self, f: impl FnOnce(&mut Assembly) -> Result<R, String>) -> Option<R> {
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
            a.sel.retain(|s| match s { On::Comp(c) => m.component(*c).is_some(), On::Joint(j) => m.joint(*j).is_some(), On::Link(l) => m.link_of(*l).is_some(), On::Cable(k) => a.doc.cables.contains_key(k) });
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
    #[allow(clippy::type_complexity)]
    fn all_in(&self, doc: &Assembly, deep: usize) -> Vec<(CompId, Transform, Which, Option<Body>, Vec<Comp>)> {
        let mut out = vec![];
        for c in doc.mech.components() {
            let own = doc.comp(c.id);
            match own.of {
                Of::Part(p) => out.push((c.id, Transform::IDENTITY, (p, own.row), own.only, vec![])),
                Of::Assembly(p) if deep < 24 => if let Some(a) = self.works.iter().find(|w| w.id == p).and_then(|w| w.asm.as_ref()) {
                    out.extend(self.all_in(&a.doc, deep + 1).into_iter().filter(|q| !a.doc.hidden(q.0)).map(|(k, at, which, only, mut looks)| { looks.push(a.doc.comp(k)); (c.id, at.then(&a.doc.mech.world(k).transform()), which, only, looks) }));
                },
                _ => {}
            }
        }
        out
    }
    /// The state a part has to be built from: its own, and in which size.
    fn wanted(&self, w: Which) -> Option<(u64, app_doc::Part)> {
        let q = self.works.iter().find(|q| q.id == w.0 && q.asm.is_none())?;
        // without what a tool that is still open does
        let part = if q.holds() { q.past.before().map_or_else(|| q.part.clone(), |s| s.part.clone()) } else { q.part.clone() };
        Some((q.no, match w.1 { Some(r) => part.row(r).unwrap_or(part), None => part }))
    }
    /// Orders what is missing, and puts new shapes in when they are there.
    pub fn shapes_tick(&mut self) {
        let Some(w) = self.work() else { return };
        let Some(a) = &w.asm else { return };
        let mut need: Vec<Which> = self.all_in(&a.doc, 0).into_iter().map(|p| p.2).collect();
        need.sort_unstable();
        need.dedup();
        for which in need {
            if self.shapes.busy.len() >= builds() { return; }
            let Some(no) = self.works.iter().find(|q| q.id == which.0).map(|q| q.no) else { continue };
            if self.shapes.done.get(&which).is_some_and(|s| s.no == no) || self.shapes.busy.iter().any(|b| b.0 == which && b.1 == no) { continue; }
            let Some((no, part)) = self.wanted(which) else { continue };
            self.shapes.busy.retain(|b| { if b.0 == which { b.2.cancel(); } b.0 != which });
            let stop = Cancel::default();
            self.shapes.busy.push((which, no, stop.clone()));
            self.worker.later(move |e| {
                let r = whole(e, &part, &stop).map(|(b, s)| (b.failed() > 0, forms(&part, &b, s)));
                move |a: &mut App| {
                    a.shapes.busy.retain(|b| b.0 != which || b.1 != no);
                    if let Some((bad, f)) = r { a.shapes.done.insert(which, Shape { no, forms: Arc::new(f), bad }); a.asm_again(true); }
                }
            });
        }
    }
    /// Whether the open assembly shows all its parts as they are now.
    pub fn shapes_ready(&self) -> bool {
        self.asm().is_some_and(|a| self.shapes.busy.is_empty() && self.all_in(&a.doc, 0).iter().all(|(_, _, which, ..)| self.works.iter().find(|q| q.id == which.0 && q.asm.is_none()).is_none_or(|q| self.shapes.done.get(which).is_some_and(|s| s.no == q.no))))
    }
    pub fn shapes_busy(&self) -> usize { self.shapes.busy.len() }
    /// Puts the pieces of an assembly together from the parts as they are now, and the joints back on their faces.
    fn arrange(&mut self, id: u32) {
        let Some(a) = self.works.iter().find(|w| w.id == id).and_then(|w| w.asm.as_ref()) else { return };
        let flat = self.all_in(&a.doc, 0);
        let (t, mut pieces, mut missing) = (self.t, Vec::<Piece>::new(), 0);
        for (comp, local, which, only, looks) in flat {
            let was = pieces.len();
            if let Some(s) = self.shapes.done.get(&which) { pieces.extend(s.forms.iter().enumerate().filter(|(_, f)| only.is_none_or(|o| o == f.shown.solid.id)).map(|(body, _)| Piece { comp, local, which, only, looks: looks.clone(), body, form: s.forms.clone() })); }
            if pieces.len() == was { missing += 1; }
        }
        let same = pieces.len() == a.pieces.len() && pieces.iter().zip(&a.pieces).all(|(a, b)| a.comp == b.comp && a.local == b.local && a.which == b.which && a.only == b.only && a.looks == b.looks && a.body == b.body && Arc::ptr_eq(&a.form, &b.form));
        let news: Vec<(Which, u64)> = self.shapes.done.iter().map(|(w, s)| (*w, s.no)).collect();
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        let was = w.asm.as_ref().map_or(0, |a| a.pieces.len());
        if let Some(a) = &mut w.asm {
            a.missing = missing;
            if !same { a.pieces = pieces; a.check.forget(); a.fast.again(); }
            // a part that changed takes its joints along
            if news.iter().any(|(w, no)| a.seen.get(w).is_some_and(|n| n != no)) { a.regrip(); a.recount |= !a.doc.drives.is_empty(); a.fast.shaped = true; }
            a.seen = news.into_iter().collect();
        }
        self.stand_beside(id);
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        // colours may be new although the shapes are not
        w.dress_asm(t);
        if !same && w.own_view && w.room.w > 0.0 { w.fit(was == 0); }
    }

    // ---- time ----
    pub fn asm_tick(&mut self, ms: f64) -> bool {
        self.shapes_tick();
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
        let busy = self.howto_tick(ms) || busy;
        busy
    }
    /// The movement has come to its end.
    fn asm_played(&mut self) {
        let clock = self.clock;
        let Some(w) = self.work_mut() else { return };
        let Some(p) = w.asm.as_mut().and_then(|a| a.play.take()) else { return };
        if !p.stay && let Some(a) = &mut w.asm { a.doc.mech = p.was; } else {
            let now = w.mark();
            if w.past.end(&now) { let d = w.past.depth(); w.links.retain(|k, _| *k < d); self.file.touch(clock); }
        }
        self.asm_again(false);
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
    fn asm_run(&mut self, track: Track, stay: bool, round: bool, name: String) {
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
    pub fn film_joint(&mut self, name: &str, by: f64, secs: f64) -> Result<(), String> {
        let m = self.mech().ok_or("no assembly")?;
        let q = m.joints().iter().find(|j| j.name.split(' ').next() == Some(name)).ok_or("no such joint")?;
        let val = q.id.val(0);
        let legs = [Leg { to: vec![(val, q.now() + by)], seconds: secs, even: true }];
        let t = m.motion(&legs, 60.0).map_err(|e| e.why)?;
        self.asm_run(t, true, false, name.into());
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
        let name = self.asm().map_or(String::new(), |a| a.joint_name(j));
        match track { Some(t) => self.asm_run(t, false, false, name), None => self.tell(&format!("{name} cannot move: other joints hold both sides"), None) }
    }
    /// All joints go to where they are at rest: the pose that was kept as the start, or 0.
    pub fn start_pose(&mut self) {
        self.asm_halt();
        let Some(a) = self.asm() else { return };
        if a.doc.poses.is_empty() { let mut m = a.doc.mech.clone(); if m.joints().iter().flat_map(|j| j.values()).all(|v| v.rest.is_none()) { for j in a.doc.mech.joints() { for k in 0..j.kind.free() { let v = j.values()[k]; m.set_rest(j.id.val(k as u8), Some(v.within(0.0))).ok(); } } } match m.home() { Ok(t) => self.asm_run(t, true, false, "Start".into()), Err(e) => self.tell(&e.why, None) } } else { self.go_pose(0); }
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
        match m.motion(&[l], 60.0) { Ok(t) => { let n = self.asm().and_then(|a| a.doc.poses.get(i)).map_or(String::new(), |p| p.name.clone()); self.asm_run(t, true, false, n) } Err(e) => self.tell(&e.why, None) }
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
        match m.motion(&legs, 60.0) { Ok(t) => self.asm_run(t, false, true, "Poses".into()), Err(e) => self.tell(&e.why, None) }
    }
    pub fn keep_pose(&mut self) {
        let r = self.asm_edit(|d| { let n = (1..).map(|i| if i == 1 { "Start".to_string() } else { format!("Pose {i}") }).find(|n| !d.poses.iter().any(|p| p.name == *n)).unwrap_or_default(); let p = d.pose(&n); d.poses.push(p); Ok(n) });
        if let Some(n) = r { self.tell_done(&format!("{n} is kept")); }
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
                if d.phase == Phase::Stop { self.asm_back(); }
                else if p.moved { self.settle(); self.check_soon(); self.cables_soon(); }
                else if d.double { self.asm_double(d.at); } else { self.asm_click(d.at, d.mods); }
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
        if self.joining_hover(p) || self.norms_hover(p) || self.fasten_hover(p, free) || self.cable_hover(p, free) { self.still = false; return; }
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
        if self.norms_aims() || self.fasten_on() { return false; }
        let Some(w) = self.work() else { return false };
        let Some(a) = &w.asm else { return false };
        if a.runs() { let is = self.run_take(p); if is { self.grab = Some(Grab { turn: Turn::Orbit, pivot: Vec3::ZERO, moved: false, tool: true }); self.still = true; } return is; }
        if self.howto().is_some() { return false; }
        if self.cable_take(p) { return true; }
        let Some(a) = self.asm() else { return false };
        if a.joining.is_some() || a.cables.making.is_some() || a.apart > 0.0 || a.play.is_some() { return false; }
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
        w.past.begin(&w.mark());
        let Some(a) = &mut w.asm else { return };
        let Some(mut pull) = a.pull.take() else { return };
        let was = a.doc.mech.clone();
        let d = pull.drag.step(&mut a.doc.mech, Target::Line { from: ray.o, along: ray.d });
        pull.moved |= d.moved > 1e-6;
        (pull.stops, pull.held) = (d.stops, None);
        let from = pull.at;
        pull.at = d.at;
        if a.stop && d.moved > 1e-9 && let Some(hit) = a.runs_into(&was, &pull.before) {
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
        if self.joining_click(p) || self.norms_click(p) || self.fasten_click(p, m.alt) || self.cable_click(p, m.alt) { return; }
        let under = self.work().and_then(|w| w.comp_under(p)).map(|u| u.0);
        if let (Some(c), false, Some(a)) = (under, m.shift || m.ctrl, self.asm_mut()) { a.step_into(c); }
        let hit = self.work().and_then(|w| w.comp_under(p)).and_then(|(c, ..)| Some(On::Comp(self.asm()?.shown_as(c))));
        self.asm_pick_on_stage(hit, m.shift || m.ctrl);
    }
    /// Picks what was clicked in the view, and brings its row into sight: the list can be much longer than the window.
    /// Only from here, or the list would move under a click on one of its own rows.
    fn asm_pick_on_stage(&mut self, what: Option<On>, add: bool) {
        self.asm_pick(what, add);
        if let Some(On::Cable(k)) = self.asm().and_then(|a| a.sel.last()) { self.reveal = Some(app_ui::el::key(("cable", *k))); }
        if let Some(On::Comp(c)) = self.asm().and_then(|a| a.sel.last()) { self.reveal = Some(app_ui::el::key(("comp", c.number()))); }
    }
    fn asm_double(&mut self, p: Pt) {
        if self.howto().is_some() || self.norms_aims() || self.fasten_on() || self.cable_making() { return; }
        // a standard part is not opened, it gets another size
        if let Some((c, ..)) = self.work().and_then(|w| w.comp_under(p)) { if self.norm_of(c).is_some() { self.norms_edit(c); } else { self.open_comp(c); } }
    }
    fn asm_right(&mut self, p: Pt) {
        if self.howto().is_some() { return; }
        if self.cable_making() { self.asm_escape(); return; }
        if let Some(k) = self.work().and_then(|w| w.cable_under(p)) { self.cable_menu(k); return; }
        let hit = self.work().and_then(|w| w.comp_under(p)).and_then(|(c, ..)| Some(On::Comp(self.asm()?.shown_as(c))));
        match hit { Some(On::Comp(c)) => { if !self.asm().is_some_and(|a| a.sel.contains(&On::Comp(c))) { self.asm_pick_on_stage(Some(On::Comp(c)), false); } self.comp_menu(c); } _ => { self.asm_pick(None, false); let l = self.asm_menu(); self.menu_at(p, l); } }
    }
    pub fn asm_pick(&mut self, what: Option<On>, add: bool) {
        // in the instructions a part of the list leads to its step
        if self.howto().is_some() { if let Some(On::Comp(c)) = what && let Some(i) = self.asm().and_then(|a| a.pieces.iter().position(|p| a.doc.mech.is_in(p.comp, c))) { self.howto_click(i); } return; }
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
            "F2" => { match (&c[..], j) { _ if self.asm().is_some_and(|a| a.cable().is_some()) => { if let Some(k) = self.asm().and_then(Asm::cable) { self.rename(crate::app::Named::Cable(k)); } } ([c], _) => self.rename(crate::app::Named::Comp(c.number())), (_, Some(j)) => self.rename(crate::app::Named::Joint(j.number())), _ if self.asm().is_some_and(|a| a.link().is_some()) => { let l = self.asm().and_then(super::Asm::link).map_or(0, app_doc::app_joint::LinkId::number); self.rename(crate::app::Named::Link(l)); } _ => self.rename(crate::app::Named::Part) } true }
            "V" => { if let Some(k) = self.asm().and_then(Asm::cable) { self.cable_edit(k, |c| c.hide = !c.hide); } for c in c { self.show_comp(c); } true }
            "G" => { self.group(); true }
            "Enter" => { if let [c] = c[..] { self.open_comp(c); } else if let Some(j) = j { self.show_joint(j); } else if let Some(l) = self.asm().and_then(super::Asm::link) { self.show_link(l); } true }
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
        if a.run.take().is_some() { return true; }
        if a.cables.making.take().is_some() { w.paint_asm(t, false); self.dirty = true; return true; }
        if a.cables.point.take().is_some() { self.dirty = true; return true; }
        if a.joining.take().is_some() { w.paint_asm(t, false); return true; }
        if a.cables.page.take().is_some() { self.dirty = true; return true; }
        if a.list { a.list = false; return true; }
        if a.explode { (a.explode, a.apart, a.apart_to) = (false, 0.0, 0.0); w.stand(); self.check_soon(); return true; }
        if !a.sel.is_empty() { self.asm_pick(None, false); return true; }
        false
    }

    // ---- what can be done with a component ----
    pub fn open_comp(&mut self, c: CompId) {
        let Some(a) = self.asm() else { return };
        match a.doc.of(c).clone() {
            Of::Part(p) | Of::Assembly(p) => if self.works.iter().any(|w| w.id == p) { self.go(Some(p)); } else { self.tell("Its part is not in this project any more", None); },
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
        if let Some(n) = self.asm_edit(|d| d.copy(c, by).ok_or_else(|| "It cannot be copied".to_string())) { self.asm_pick(Some(On::Comp(n)), false); }
    }
    pub fn asm_delete(&mut self) {
        if self.cable_delete() { return; }
        let Some(a) = self.asm() else { return };
        if let Some(j) = a.joint() { let n = a.joint_name(j); self.asm_edit(|d| { d.remove_joint(j); Ok(()) }); self.tell_done(&format!("Deleted: {n}")); return; }
        if let Some(l) = a.link() { let n = a.link_name(l); self.asm_edit(|d| { d.mech.remove_link(l); Ok(()) }); self.tell_done(&format!("Deleted: {n}")); return; }
        let ids = a.comps();
        if ids.is_empty() { return; }
        let what = if let [c] = ids[..] { a.name(c) } else { count(ids.len(), "component", "components") };
        if let Some(n) = self.asm_edit(|d| Ok(d.remove(&ids))) { self.tell_done(&format!("Deleted: {what}{}", if n > 0 { format!(", and {} on it", count(n, "joint", "joints")) } else { String::new() })); }
    }
    /// Puts what is picked into a group of its own. Joints keep working through it.
    pub fn group(&mut self) {
        let Some(a) = self.asm() else { return };
        let ids = a.comps();
        if ids.is_empty() { self.tell("Pick the parts that belong together first. Shift + click picks more than one.", None); return; }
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
