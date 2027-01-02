//! Bodies that are only triangles, in the window: what is wrong with them, how far the new triangles lie from the old ones, and the cards of
//! the tools for them. Everything that takes time is found out beside the window and kept.
use ecad_say::{Said, say, word};
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::marks::Mark;
use crate::view::tool::set;
use crate::work::{Sel, Work};
use crate::worker::Shown;
use app_doc::names::Body as Name;
use app_doc::steps::{Netting as Way, Meshed};
use app_doc::{Does, Num};
use app_stage::{EdgeLine, Item, Mesh as Wire};
use app_ui::el::{Put, row};
use kern_occt::kern_mesh::{Mesh, Off, Report, check, never, off};
use std::sync::Arc;

type Of = Arc<Mesh>;
/// What was found out about meshes that are shown.
#[derive(Default)]
pub struct Nets { found: Vec<(Of, Option<Arc<Report>>, Option<Arc<Wire>>)>, apart: Vec<(Of, Of, Option<Off>)>, /** Its triangles are not drawn. */ plain: bool, /** Those that were drawn, by their numbers. */ drawn: Vec<u64> }
/// With more triangles than this their edges are only a grey haze.
const HAZE: usize = 100_000;
/// The edges of all triangles, for the stage.
fn wire(m: &Mesh) -> Wire {
    let mut l: Vec<(u32, u32)> = m.t.iter().flat_map(|[a, b, c]| [(*a, *b), (*b, *c), (*c, *a)]).map(|(a, b)| (a.min(b), a.max(b))).collect();
    l.sort_unstable();
    l.dedup();
    Wire::bare(vec![], vec![], 1, l.into_iter().map(|(a, b)| EdgeLine { pts: vec![m.at(a), m.at(b)], sharp: true, faces: [0, 0] }).collect())
}
impl Nets {
    pub fn of(&self, m: &Of) -> Option<&Arc<Report>> { self.found.iter().find(|f| Arc::ptr_eq(&f.0, m))?.1.as_ref() }
    fn off(&self, a: &Of, b: &Of) -> Option<Off> { self.apart.iter().find(|f| Arc::ptr_eq(&f.0, a) && Arc::ptr_eq(&f.1, b))?.2 }
}
pub fn mesh(s: &Shown) -> Option<&Of> { s.solid.body.mesh() }

impl Work {
    /// The meshes among the bodies.
    pub fn nets(&self) -> Vec<Name> { self.shown.iter().filter(|s| mesh(s).is_some()).map(|s| s.solid.id).collect() }
    pub fn net_of(&self, b: Name) -> Option<&Of> { mesh(self.shown.iter().find(|s| s.solid.id == b)?) }
    /// The step in hand if it works on meshes, and the meshes before and after it.
    fn net_step(&self) -> Option<(&Meshed, Vec<(&Of, Option<&Of>)>)> {
        let Does::Meshed(q) = &self.part.step(self.tool.as_ref()?.step?)?.does else { return None };
        let settled = self.have == self.no;
        Some((q, self.before.iter().filter(|s| q.bodies.contains(&s.solid.id)).filter_map(|s| Some((mesh(s)?, self.net_of(s.solid.id).filter(|_| settled)))).collect()))
    }
    /// The meshes that are looked at now: those of the tool, or the one that is picked.
    fn net_now(&self) -> Vec<&Of> {
        if self.tool.is_some() { return self.net_step().filter(|s| s.0.act != Way::Solid || self.have != self.no).map_or(vec![], |s| s.1.into_iter().map(|p| p.1.unwrap_or(p.0)).collect()); }
        let Some(p) = self.one() else { return vec![] };
        match &p.what {
            Sel::Step(id) => self.shown.iter().filter(|s| s.solid.id.step == *id).filter_map(mesh).collect(),
            s => self.body_of(s).and_then(|b| self.net_of(b)).into_iter().collect(),
        }
    }
}

impl App {
    /// Before a view is made: whatever it says about meshes is looked for.
    pub fn nets_ready(&mut self) {
        let Some(w) = self.work() else { return };
        let mut ask: Vec<Of> = w.net_now().into_iter().cloned().collect();
        let mut pairs: Vec<(Of, Of)> = vec![];
        if let Some((q, l)) = w.net_step() {
            for (a, b) in l { ask.push(a.clone()); if let Some(b) = b && matches!(q.act, Way::Fewer | Way::Calm) && !Arc::ptr_eq(a, b) { pairs.push((a.clone(), b.clone())); } }
        }
        let now: Vec<Arc<Wire>> = if self.nets.plain { vec![] } else { w.net_now().into_iter().filter_map(|m| self.nets.found.iter().find(|f| Arc::ptr_eq(&f.0, m))?.2.clone()).collect() };
        for m in ask {
            if self.nets.found.iter().any(|f| Arc::ptr_eq(&f.0, &m)) { continue; }
            self.nets.found.push((m.clone(), None, None));
            if self.nets.found.len() > 16 { self.nets.found.remove(0); }
            self.worker.later(move |_| { let (r, w) = (check(&m, &never).ok().map(Arc::new), (m.t.len() <= HAZE).then(|| Arc::new(wire(&m)))); move |a: &mut App| { for f in a.nets.found.iter_mut().filter(|f| Arc::ptr_eq(&f.0, &m)) { (f.1, f.2) = (r.clone(), w.clone()); } a.dirty = true; } });
        }
        for (x, y) in pairs {
            if self.nets.apart.iter().any(|f| Arc::ptr_eq(&f.0, &x) && Arc::ptr_eq(&f.1, &y)) { continue; }
            self.nets.apart.push((x.clone(), y.clone(), None));
            if self.nets.apart.len() > 16 { self.nets.apart.remove(0); }
            self.worker.later(move |_| { let r = off(&x, &y); move |a: &mut App| { for f in a.nets.apart.iter_mut().filter(|f| Arc::ptr_eq(&f.0, &x) && Arc::ptr_eq(&f.1, &y)) { f.2 = Some(r); } a.dirty = true; } });
        }
        let was = std::mem::replace(&mut self.nets.drawn, now.iter().map(|m| m.id).collect());
        if let Some(w) = self.work_mut() {
            w.scene.items.retain(|q| !was.contains(&q.mesh.id));
            w.scene.items.extend(now.into_iter().map(|m| Item { ghost: true, cap: false, shadow: false, width: 1.0, edge_alpha: 0.45, ..Item::new(m) }));
        }
    }
}

fn many(n: usize) -> String { wide(n as f64) }
/// What is wrong, as a sentence. A mesh can be drawn from both sides, so nothing about it is called an error.
pub fn state(r: &Report) -> Said {
    let l = [(r.holes, say!("{n} hole|{n} holes", n = r.holes)), (r.turned, say!("{n} triangle faces the wrong way|{n} triangles face the wrong way", n = r.turned)), (r.crossing, say!("{n} triangle runs through others|{n} triangles run through each other", n = r.crossing)),
        (r.doubled, say!("{n} triangle lies there twice|{n} triangles lie there twice", n = r.doubled)), (r.empty, say!("{n} triangle has no area|{n} triangles have no area", n = r.empty)), (r.crowded, say!("{n} edge has more than two triangles|{n} edges have more than two triangles", n = r.crowded)), (r.loose, say!("{n} loose bit|{n} loose bits", n = r.loose))];
    let l: Vec<Said> = l.into_iter().filter(|q| q.0 > 0).map(|q| q.1).collect();
    if l.is_empty() { return if r.closed { say!("Nothing is wrong with it. It is closed.") } else { say!("It is open.") }; }
    say!("Found: {}.", Said::join(l, ", "))
}
/// Whether the triangles are drawn on the stage.
fn draws(t: T, a: &App) -> El { let on = !a.nets.plain; switch(t, say!("Show triangles"), on, act(move |a: &mut App| { a.nets.plain = on; a.dirty = true; })).margin(6.0, 0.0, 0.0, 0.0) }
/// The rows for one mesh.
pub fn rows(t: T, a: &App, m: &Of) -> Vec<El> {
    let mut l = vec![kv(t, say!("Triangles"), value(t, many(m.t.len())))];
    if m.t.len() <= HAZE { l.push(draws(t, a)); }
    match a.nets.of(m) {
        Some(r) => {
            if r.pieces > 1 { l.push(kv(t, say!("Loose parts"), value(t, many(r.pieces)))); }
            l.push(note(t, if r.fine() { Mood::Good } else { Mood::Warn }, &state(r), vec![]).margin(8.0, 0.0, 0.0, 0.0));
        }
        None => l.push(para(say!("Looking for holes and crossings …"), small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0)),
    }
    l
}

/// Holes and crossings of the mesh that is looked at. They show through the body, so that none is missed.
pub fn marks(a: &App, t: T) -> Vec<Mark> {
    let Some(w) = a.work() else { return vec![] };
    let mut l = vec![];
    for m in w.net_now() {
        let Some(r) = a.nets.of(m) else { continue };
        // thousands of short lines say no more than some of them
        for (list, c) in [(&r.rims, t.red), (&r.crosses, t.orange)] { let step = list.len().div_ceil(1500).max(1); l.extend(list.iter().step_by(step).map(|e| Mark::Path { pts: e.to_vec(), dash: false, c, w: 2.0 })); }
    }
    l
}

/// The fields of a step for meshes.
pub fn fields(v: &V<'_>, w: &Work, e: El, q: &Meshed, slot: El, main: impl Fn(&'static str) -> El, num: impl Fn(&'static str) -> El) -> El {
    let (a, t) = (v.a, v.t);
    let mut e = e.kid(slot);
    let pairs = w.net_step().map_or(vec![], |s| s.1);
    let was: usize = pairs.iter().map(|p| p.0.t.len()).sum();
    let is: Option<usize> = pairs.iter().map(|p| p.1.map(|m| m.t.len())).sum::<Option<usize>>().filter(|_| !pairs.is_empty());
    let apart = || -> Option<Off> { let l: Option<Vec<Off>> = pairs.iter().map(|p| { let b = p.1?; if Arc::ptr_eq(p.0, b) { Some(Off::default()) } else { a.nets.off(p.0, b) } }).collect(); l.filter(|l| !l.is_empty()).map(|l| l.into_iter().fold(Off::default(), |s, o| Off { most: s.most.max(o.most), mean: s.mean.max(o.mean) })) };
    let far = |v: f64| Said::measure(if v < 5e-5 { "0 mm".to_string() } else { format!("{} mm", fmt(v, if v < 0.1 { 4 } else { 2 })) });
    let say = |s: &str| para(s, size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0);
    match q.act {
        Way::Make => e = e.kid(main("off")).kid(say(word!("The body becomes triangles that lie no farther from it than this. Its faces and edges are gone then, so do it last."))),
        Way::Mend => {
            let (all, crumbs) = (q.holes.is_none(), q.crumbs);
            e = e.kid(label(t, say!("Close holes"))).kid(seg(t, "mesh holes", true, vec![
                (None, say!("All"), all, set(|d| if let Does::Meshed(q) = d { q.holes = None; })),
                (None, say!("Small ones"), !all, set(|d| if let Does::Meshed(q) = d { q.holes.get_or_insert(Num::from(5.0)); })),
            ]));
            if !all { e = e.kid(num("holes").margin(6.0, 0.0, 0.0, 0.0)); }
            e = e.kid(switch(t, say!("Take loose crumbs away"), !crumbs, set(move |d| if let Does::Meshed(q) = d { q.crumbs = !crumbs; })).margin(6.0, 0.0, 0.0, 0.0));
            let told = |m: Option<&Of>| m.and_then(|m| a.nets.of(m));
            for p in &pairs {
                if let Some(r) = told(Some(p.0)) { e = e.kid(kv(t, say!("Before"), row()).margin(6.0, 0.0, 0.0, 0.0)).kid(para(state(r), body(), t.ink)); }
                match told(p.1) { Some(r) => e = e.kid(note(t, if r.fine() { Mood::Good } else { Mood::Warn }, &if r.fine() { say!("Now nothing is wrong with it. It is closed.") } else { say!("What is left. {}", state(r)) }, vec![]).margin(10.0, 0.0, 0.0, 0.0)), None => e = e.kid(say(word!("Looking at what comes out …"))) }
            }
        }
        Way::Fewer => {
            let by = q.count;
            e = e.kid(label(t, say!("Goes by"))).kid(seg(t, "mesh by", true, vec![
                (None, say!("Number"), by, set(|d| if let Does::Meshed(q) = d { q.count = true; })),
                (None, say!("Accuracy"), !by, set(|d| if let Does::Meshed(q) = d { q.count = false; })),
            ]));
            e = e.kid(main(if by { "n" } else { "off" }));
            if by && was > 40 { e = e.kid(row().gap(6.0).margin(2.0, 0.0, 6.0, 0.0).justify(Put::End).kids([50usize, 25, 10, 5].map(|p| { let n = neat(was * p / 100); chip(t, None, &format!("{p} %"), set(move |d| if let Does::Meshed(q) = d { q.n = Num::from(n as f64); })) }))); }
            if was > 0 { e = e.kid(kv(t, say!("Before"), value(t, many(was)))).maybe(is.map(|n| kv(t, say!("Now"), value(t, many(n))))); }
            e = off_rows(t, e, apart(), is.is_some(), &far);
        }
        Way::Calm => {
            let own = q.most.is_some();
            e = e.kid(main("much")).kid(num("keep")).kid(switch(t, say!("Set a limit"), own, set(move |d| if let Does::Meshed(q) = d { q.most = (!own).then(|| Num::from(0.1)); })).margin(6.0, 0.0, 0.0, 0.0));
            if own { e = e.kid(num("most")); }
            e = off_rows(t, e, apart(), is.is_some(), &far).kid(say(word!("Edges that turn by more than the angle stay sharp. The size stays.")));
        }
        Way::Solid => {
            let on = q.round;
            e = e.kid(switch(t, say!("Find holes and rounds"), on, set(move |d| if let Does::Meshed(q) = d { q.round = !on; })).margin(8.0, 0.0, 0.0, 0.0)).kid(say(word!("It gets faces and edges, so that every tool works on it. Repair it first, and make it lighter if it has more than some ten thousand triangles.")));
        }
    }
    if q.act != Way::Solid && was <= HAZE { e = e.kid(draws(t, a)); }
    e
}
fn off_rows(t: T, e: El, o: Option<Off>, there: bool, far: &impl Fn(f64) -> Said) -> El {
    match o { Some(o) => e.kid(kv(t, say!("Off at the worst place"), value(t, far(o.most)))).kid(kv(t, say!("On average"), value(t, far(o.mean)))), None if there => e.kid(kv(t, say!("Off at the worst place"), value(t, say!("is measured …")))), None => e }
}
/// Two digits, the others nought.
pub fn neat(n: usize) -> usize { let mut k = 1; while n / k >= 100 { k *= 10; } (n / k * k).max(4) }

/// What the tool begins with, from what is picked. `None` if there is nothing for it.
pub fn begin(w: &Work, id: &str, picked: &[Name]) -> Option<Meshed> {
    let (nets, make) = (w.nets(), id == "tomesh");
    let can: Vec<Name> = w.shown.iter().map(|s| s.solid.id).filter(|b| nets.contains(b) != make).collect();
    let mut on: Vec<Name> = picked.iter().copied().filter(|b| can.contains(b)).collect();
    if on.is_empty() { on = can.clone(); }
    if can.is_empty() { return None; }
    let all: usize = on.iter().filter_map(|b| w.net_of(*b)).map(|m| m.t.len()).sum();
    let size = on.iter().filter_map(|b| w.shown.iter().find(|s| s.solid.id == *b)).map(|s| s.seen.mesh.bounds.size().norm()).fold(0.0, f64::max);
    let act = match id { "tomesh" => Way::Make, "fewer" => Way::Fewer, "calm" => Way::Calm, "unmesh" => Way::Solid, _ => Way::Mend };
    let fine = |by: f64| { let v = (size / by).clamp(0.005, 1.0); let k = 10f64.powi(v.log10().floor() as i32 - 1); (v / k).round() * k };
    let d = fine(if make { 2500.0 } else { 1000.0 });
    Some(Meshed { bodies: on, act, n: Num::from(neat(all / 2) as f64), off: Num::from((d * 1e6).round() / 1e6), ..Meshed::default() })
}
