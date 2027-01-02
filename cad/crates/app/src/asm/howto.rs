//! How an assembly goes together: the order is worked out beside the window from what is in the way of what, and shown on the stage step by
//! step. Whoever wants another order drags a step to another place. The pages for it are in `howto_view`, the files in `howto_out`.
use ecad_say::{say};
use super::howto_parts::{of_norm, of_shape};
use super::{Asm, Piece};
use crate::app::App;
use crate::work::Work;
use app_build::block::{Bite, Body};
use app_build::plan::{Chapter, Put, Step, Unit, Way, Wish, World};
use app_build::show::{Kind, NEW, Own, Part, Scene, Story};
use app_doc::app_joint::CompId;
use app_doc::assembly::{Assembly, Of};
use app_doc::howto::{Built, Did, Goes, HowTo};

use app_doc::tables::material;
use kern_math::{Transform, Vec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// A part of it: the number of its component, and which one of an assembly inside it is.
pub type Id = (u32, u32);

/// The order as it was worked out, with all that is said about it. It never changes: a change makes a new one.
pub struct Plan {
    pub world: Arc<World>,
    pub ids: Arc<Vec<Id>>,
    pub kinds: Arc<HashMap<u64, Kind>>,
    /// Which part a body on the stage belongs to.
    pub units: Arc<Vec<Option<usize>>>,
    pub title: String,
    /// Cables, hoses and pipes, which come last.
    pub lines: Vec<String>,
    /// The order that was worked out, also when somebody has another one.
    pub auto: Arc<Vec<Chapter>>,
    pub chapters: Vec<Chapter>,
    pub ways: Vec<Vec<Vec<Way>>>,
    pub own: HashMap<(usize, usize), Own>,
    pub parts: Vec<Part>,
    /// By part and page.
    pub scenes: Vec<Vec<Scene>>,
    /// What of a step goes in at the same time, one after the other.
    pub waves: Vec<Vec<Vec<Vec<usize>>>>,
}
impl Plan {
    pub fn story(&self) -> Story<'_> { Story { title: self.title.clone(), w: &self.world, chapters: &self.chapters, ways: &self.ways, kinds: &self.kinds, own: &self.own, lines: &self.lines } }
    pub fn steps(&self) -> usize { self.parts.iter().map(|p| p.pages.len()).sum() }
    /// The page after or before this one.
    fn beside(&self, at: (usize, usize), by: isize) -> Option<(usize, usize)> {
        let all: Vec<(usize, usize)> = self.parts.iter().enumerate().flat_map(|(p, q)| (0..q.pages.len()).map(move |s| (p, s))).collect();
        let i = all.iter().position(|q| *q == at)?;
        all.get(i.checked_add_signed(by)?).copied()
    }
    /// The step in which a part is put in.
    pub fn step_of(&self, u: usize) -> Option<(usize, usize)> {
        let one = |p: usize, c: usize| self.chapters[c].steps.iter().position(|s| s.puts.contains(&Put::Unit(u))).map(|s| (p, s));
        self.parts.iter().enumerate().find_map(|(p, q)| q.alike.iter().find_map(|c| one(p, *c)))
    }
    /// How it is kept in the document.
    pub fn kept(&self) -> HowTo {
        HowTo { built: self.chapters.iter().enumerate().map(|(c, ch)| Built { name: ch.name.clone(), steps: ch.steps.iter().enumerate().map(|(s, q)| { let o = self.own.get(&(c, s)).cloned().unwrap_or_default(); Did { puts: q.puts.iter().map(|p| match p { Put::Unit(u) => Goes::One(self.ids[*u]), Put::Chapter(k) => Goes::Built(*k as u32) }).collect(), title: o.title, note: o.note, view: o.view } }).collect() }).collect() }
    }
    /// What a step goes through because nothing else is possible.
    pub fn trouble(&self, p: usize, s: usize) -> Vec<String> {
        let c = self.parts[p].chapter;
        let mut l: Vec<String> = self.ways[c][s].iter().flat_map(|w| &w.through).map(|u| self.story().name(Put::Unit(*u))).collect();
        l.sort_unstable();
        l.dedup();
        l
    }
}

/// One step on the stage takes so long, in seconds: how long one looks at it, each part on its way, and how long it stays.
const LOOK: f64 = 0.7;
const GO: f64 = 1.0;
const REST: f64 = 0.7;

/// The page, while it is open.
pub struct Page {
    pub plan: Option<Arc<Plan>>,
    /// Which thing that is built, and which step of it.
    pub at: (usize, usize),
    /// So far the step has gone, in seconds. At 0 everything new stands around.
    pub time: f64,
    /// It goes in by itself, and whether the next one follows.
    pub play: Option<bool>,
    /// What it was worked out for: how the parts stand, and the order that was asked for.
    of: Option<(u64, HowTo)>,
    busy: Option<(u64, HowTo, Arc<AtomicBool>)>,
    pub done: Arc<AtomicUsize>,
    /// A step in the hand: of what, which one, and where it would go.
    pub drag: Option<(usize, usize, usize)>,
    pub saving: Option<super::howto_out::Saving>,
    /// A film goes into the page for the browser, too.
    pub with_film: bool,
    /// Where each part is now, by its number.
    state: Vec<State>,
}
impl Default for Page { fn default() -> Self { Self { plan: None, at: (0, 0), time: 0.0, play: None, of: None, busy: None, done: Arc::default(), drag: None, saving: None, with_film: true, state: vec![] } } }
impl Drop for Page { fn drop(&mut self) { if let Some(b) = &self.busy { b.2.store(true, Ordering::Relaxed); } } }
#[derive(Clone, Copy, Debug, PartialEq)]
enum State { /** Not there yet. */ Gone, There, New { put: usize, colour: usize } }

impl Page {
    pub fn works(&self) -> bool { self.busy.is_some() }
    pub fn scene(&self) -> Option<&Scene> { self.plan.as_ref()?.scenes.get(self.at.0)?.get(self.at.1) }
    pub fn page(&self) -> Option<&app_build::show::Page> { self.plan.as_ref()?.parts.get(self.at.0)?.pages.get(self.at.1) }
    fn waves(&self) -> Option<&Vec<Vec<usize>>> { self.plan.as_ref()?.waves.get(self.at.0)?.get(self.at.1) }
    fn long(&self) -> f64 { self.waves().map_or(0.0, |w| LOOK + GO * w.len() as f64) }
    /// How much of its way something has gone, from 0 to 1.
    fn gone(&self, put: usize) -> f64 { let k = self.waves().and_then(|w| w.iter().position(|w| w.contains(&put))).unwrap_or(0); let t = ((self.time - LOOK - GO * k as f64) / GO).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
    fn look(&mut self) {
        let Some(p) = &self.plan else { self.state.clear(); return };
        let mut l = vec![State::Gone; p.world.units.len()];
        if let Some(s) = self.scene() {
            for u in &s.there { l[*u] = State::There; }
            for m in &s.new { l[m.unit] = State::New { put: m.put, colour: m.colour }; }
        }
        self.state = l;
    }
    fn state(&self, piece: usize) -> Option<State> { let p = self.plan.as_ref()?; self.state.get((*p.units.get(piece)?)?).copied() }
    /// Whether a body shows in this step, and how far it is from its place. None as long as nothing is known.
    pub fn stands(&self, piece: usize) -> Option<(bool, Vec3)> {
        self.plan.as_ref()?;
        Some(match self.state(piece) { Some(State::There) => (true, Vec3::ZERO), Some(State::New { put, .. }) => (true, self.scene().map_or(Vec3::ZERO, |s| s.ways.get(put).map_or(Vec3::ZERO, |w| w.at(self.gone(put))))), _ => (false, Vec3::ZERO) })
    }
    /// What is new shines in its colour, and all else steps back.
    pub fn colour(&self, piece: usize, dark: bool) -> Option<([f32; 3], f32)> {
        match self.state(piece)? { State::New { colour, .. } => Some((NEW[colour % NEW.len()].map(|c| f32::from(c) / 255.0), 1.0)), State::There => Some((if dark { [0.62, 0.65, 0.70] } else { [0.93, 0.94, 0.96] }, 0.94)), State::Gone => None }
    }
}

/// All that has to be known before the order can be worked out. It is made in the window and used beside it.
pub struct Ask { pub units: Vec<Unit>, pub ids: Vec<Id>, pub kinds: HashMap<u64, Kind>, pub of: Vec<Option<usize>>, pub wishes: Vec<Wish>, pub title: String, pub lines: Vec<String> }

impl Asm {
    /// How everything stands, as one number: another one means that the order may be another.
    pub(super) fn howto_stamp(&self) -> u64 {
        let mut h = DefaultHasher::new();
        for c in self.doc.cables.values().filter(|c| !c.hide) { c.name.hash(&mut h); }
        for p in &self.pieces {
            (p.comp.number(), p.which, p.body, Arc::as_ptr(&p.form) as usize, self.doc.hidden(p.comp) || p.is().hide).hash(&mut h);
            let t = p.local.then(&self.doc.mech.world(p.comp).transform());
            for v in [t.point(Vec3::ZERO), t.point(Vec3::X), t.point(Vec3::Y)] { [v.x, v.y, v.z].map(|v| (v * 1e4).round() as i64).hash(&mut h); }
        }
        for c in self.doc.mech.components() { (c.id.number(), &c.name, c.holder.map(CompId::number), c.ground).hash(&mut h); }
        h.finish()
    }
}
impl App {
    fn howto_ask(&self) -> Option<Ask> {
        let (a, w) = (self.asm()?, self.work()?);
        let mech = &a.doc.mech;
        let place = |p: &Piece| p.local.then(&mech.world(p.comp).transform());
        // which bodies are one part
        let mut ids: Vec<Id> = vec![];
        let mut groups: Vec<Vec<usize>> = vec![];
        let mut known: HashMap<(CompId, super::Which, Option<app_doc::Body>, [i64; 9]), Option<usize>> = HashMap::new();
        let mut many: BTreeMap<u32, u32> = BTreeMap::new();
        let mut of = vec![None; a.pieces.len()];
        let bits = |t: &Transform| { let (o, x, y) = (t.point(Vec3::ZERO), t.point(Vec3::X), t.point(Vec3::Y)); [o.x, o.y, o.z, x.x, x.y, x.z, y.x, y.y, y.z].map(|v| (v * 1e5).round() as i64) };
        let mut no: HashMap<(CompId, super::Which, Option<app_doc::Body>, [i64; 9]), u32> = HashMap::new();
        for (i, p) in a.pieces.iter().enumerate() {
            let k = (p.comp, p.which, p.only, bits(&p.local));
            // it keeps its number when another one is hidden
            let n = *no.entry(k).or_insert_with(|| { let q = many.entry(p.comp.number()).or_insert(0); *q += 1; *q - 1 });
            if p.is().hide || p.is().shown.solid.body.sheet || a.doc.hidden(p.comp) { continue; }
            let g = known.entry(k).or_insert(None);
            let g = *g.get_or_insert_with(|| { ids.push((p.comp.number(), n)); groups.push(vec![]); groups.len() - 1 });
            groups[g].push(i);
            of[i] = Some(g);
        }
        if groups.is_empty() { return None; }
        let count = |c: CompId| groups.iter().filter(|g| a.pieces[g[0]].comp == c).count();
        let ground = |c: CompId| { let mut at = Some(c); while let Some(q) = at.and_then(|c| mech.component(c)) { if q.ground { return true; } at = q.holder; } false };
        let mut axes: HashMap<CompId, Vec<Vec3>> = HashMap::new();
        for j in mech.joints().iter().filter(|j| j.on) { if let Some(z) = mech.connector_frame(&j.a).map(|f| f.z()) { for c in [j.a.on, j.b.on] { axes.entry(c).or_default().push(z); } } }
        let mut kinds: HashMap<u64, Kind> = HashMap::new();
        let units: Vec<Unit> = groups.iter().map(|g| {
            let p = &a.pieces[g[0]];
            let of = self.works.iter().find(|w| w.id == p.which.0);
            let norm = of.and_then(|w| w.part.is_norm()).map(|n| n.1);
            let size = p.which.1.and_then(|r| of?.part.size_no(r)).map_or(String::new(), |v| format!(", {}", v.name));
            let plain = match (p.only, of) { (Some(b), Some(w)) => app_film::same::one_of_many(w.body_name(b).english()).to_string(), (None, Some(w)) => w.part.name.clone(), _ => a.name(p.comp).english().into() };
            // whoever builds it has to take the right hand of the two
            let hand = if p.which.2 && self.shapes.done.get(&p.which).is_none_or(|s| s.turn(p.only).is_none()) { ", mirrored" } else { "" };
            let name = format!("{}{size}{hand}", plain.trim());
            let bodies: Vec<Body> = g.iter().map(|i| { let q = &a.pieces[*i]; Body { skin: q.is().skin.clone(), place: place(q) } }).collect();
            let t = place(p);
            let mut h = norm.map_or_else(|| of_shape(&name, &bodies), of_norm);
            if norm.is_some() { h.out = h.out.map(|v| t.vector(v)); h.line = h.line.map(|l| (t.point(l.0), t.vector(l.1))); }
            // equal shapes with an equal name are the same thing, also when they come from different parts
            let mut k = DefaultHasher::new();
            name.hash(&mut k);
            for i in g { let f = a.pieces[*i].is(); (f.shown.solid.faces.len(), (f.volume * 1e3).round() as i64, f.shown.seen.mesh.tri.len(), &f.material).hash(&mut k); }
            let key = k.finish();
            kinds.entry(key).or_insert_with(|| { let mut m: Vec<String> = g.iter().map(|i| a.pieces[*i].is()).map(|f| if f.open() { String::new() } else { material(&f.material).finished(f.wear) }).collect(); m.sort_unstable(); m.dedup(); Kind { name: name.clone(), tool: h.tool.clone(), material: if m.len() == 1 { m.remove(0) } else { String::new() }, ready: vec![] } });
            let ways = h.line.map(|l| l.1).into_iter().chain(axes.get(&p.comp).into_iter().flatten().copied()).collect();
            Unit { name, key, bodies, fix: h.fix, out: h.out, ways, nut: h.nut, bite: h.bite.zip(h.line).map(|((r, deep), (o, axis))| Bite { o, axis, r, deep }), ground: ground(p.comp) }
        }).collect();
        // what somebody has put together belongs together: groups, and assemblies in it. The inner ones first
        let mut held: Vec<(usize, Wish)> = mech.components().iter().filter_map(|c| {
            let inside: Vec<usize> = (0..groups.len()).filter(|g| mech.is_in(a.pieces[groups[*g][0]].comp, c.id)).collect();
            let holds = *a.doc.of(c.id) == Of::Group || count(c.id) > 1;
            (holds && inside.len() > 1).then(|| (inside.len(), Wish { name: app_doc::assembly::plain_name(&c.name).to_string(), units: inside }))
        }).collect();
        held.sort_by_key(|w| w.0);
        Some(Ask { units, ids, kinds, of, wishes: held.into_iter().map(|w| w.1).collect(), title: w.part.name.clone(), lines: a.doc.cables.values().filter(|c| !c.hide).map(|c| c.name.clone()).collect() })
    }

    pub fn howto(&self) -> Option<&Page> { self.asm()?.howto.as_ref() }
    pub fn howto_mut(&mut self) -> Option<&mut Page> { self.asm_mut()?.howto.as_mut() }
    pub fn open_howto(&mut self) {
        let Some(a) = self.asm() else { self.tell(say!("Open an assembly first"), None); return };
        if a.pieces.is_empty() { self.tell(say!("Put some parts in first"), None); return; }
        self.close_trial();
        self.asm_halt();
        self.close_norms();
        self.close_fasten();
        self.close_run();
        self.close_stack();
        self.asm_pick(None, false);
        if let Some(a) = self.asm_mut() { (a.want, a.swap) = (None, None); (a.cables.making, a.cables.page, a.cables.point) = (None, None, None); (a.joining, a.list, a.explode, a.apart, a.apart_to) = (None, false, false, 0.0, 0.0); if a.howto.is_none() { a.howto = Some(Page::default()); } }
        self.right = true;
        self.sized();
        self.dirty = true;
        self.howto_tick(0.0);
    }
    pub fn close_howto(&mut self) -> bool {
        let is = self.asm_mut().is_some_and(|a| a.howto.take().is_some());
        if is {
            let t = self.t;
            if let Some(w) = self.work_mut() { w.dress_asm(t); w.paint_asm(t, false); if w.own_view { w.fit(false); } }
            self.check_soon();
            self.see_all();
            self.dirty = true;
        }
        is
    }
    /// Orders what is missing, and goes on with a step that plays.
    pub fn howto_tick(&mut self, ms: f64) -> bool {
        let Some(a) = self.asm() else { return false };
        if a.howto.is_none() { return false; }
        let calm = self.calm();
        if self.shapes_ready() && a.glide.is_none() && a.play.is_none() && a.pull.is_none() { self.howto_order(); }

        let Some(w) = self.work_mut() else { return false };
        let Some(p) = w.asm.as_mut().and_then(|a| a.howto.as_mut()) else { return false };
        let Some(on) = p.play else { let more = p.saving.is_some() || p.busy.is_some(); self.dirty |= more; return more };
        // the camera gets there first
        if w.flight.is_some() && p.time <= 0.0 { return true; }
        let end = p.long();
        p.time += if calm { end } else { ms / 1e3 };
        if p.time >= end + if on { REST } else { 0.0 } {
            p.time = end;
            let next = p.plan.as_ref().and_then(|q| q.beside(p.at, 1)).filter(|_| on);
            match next { Some(n) => { self.howto_go(n, true); return true; } None => p.play = None }
        }
        w.stand();
        self.dirty = true;
        true
    }
    /// Works the order out beside the window, if it is not the right one any more.
    fn howto_order(&mut self) {
        let Some(a) = self.asm() else { return };
        let Some(p) = &a.howto else { return };
        let (stamp, order) = (a.howto_stamp(), &a.doc.howto);
        if p.of.as_ref().is_some_and(|o| o.0 == stamp && o.1 == *order) || p.busy.as_ref().is_some_and(|b| b.0 == stamp && b.1 == *order) { return; }
        let order = order.clone();
        // only the order is another: what is in the way of what is known
        let old = p.plan.clone().filter(|_| p.of.as_ref().is_some_and(|o| o.0 == stamp));
        let ask = if old.is_none() { self.howto_ask() } else { None };
        let id = self.here;
        let Some(p) = self.howto_mut() else { return };
        if let Some(b) = p.busy.take() { b.2.store(true, Ordering::Relaxed); }
        if old.is_none() && ask.is_none() { (p.plan, p.of) = (None, Some((stamp, order))); return; }
        let stop = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicUsize::new(0));
        (p.busy, p.done) = (Some((stamp, order.clone(), stop.clone())), done.clone());
        self.worker.later(move |_| {
            let plan = work_out(old.as_deref(), ask, &order, &stop, done);
            move |a: &mut App| a.howto_take(id, stamp, order, plan)
        });
        self.dirty = true;
    }
    fn howto_take(&mut self, id: Option<u32>, stamp: u64, order: HowTo, plan: Option<Plan>) {
        let t = self.t;
        let here = self.here == id;
        let Some(w) = self.works.iter_mut().find(|w| Some(w.id) == id) else { return };
        let Some(p) = w.asm.as_mut().and_then(|a| a.howto.as_mut()) else { return };
        if p.busy.as_ref().is_none_or(|b| b.0 != stamp || b.1 != order) { return; }
        p.busy = None;
        let Some(plan) = plan else { return };
        let first = p.plan.is_none();
        // what one was looking at stays in view when it moves
        let was = p.plan.as_ref().and_then(|q| { let c = q.parts.get(p.at.0)?.chapter; match q.chapters.get(c)?.steps.get(p.at.1)?.puts.first()? { Put::Unit(u) => Some(q.ids[*u]), Put::Chapter(_) => None } });
        p.of = Some((stamp, order));
        p.at = was.and_then(|i| plan.step_of(plan.ids.iter().position(|q| *q == i)?)).unwrap_or((p.at.0.min(plan.parts.len() - 1), 0));
        p.at.1 = p.at.1.min(plan.parts[p.at.0].pages.len().saturating_sub(1));
        if first { p.at = (0, 0); }
        p.plan = Some(Arc::new(plan));
        p.play = None;
        p.look();
        w.dress_asm(t);
        if here { self.howto_go(self.howto().map_or((0, 0), |p| p.at), false); }
        self.dirty = true;
    }
    /// Shows a step: everything new stands around it, and the view turns to where one sees it best.
    pub fn howto_go(&mut self, at: (usize, usize), play: bool) {
        let (t, now, ms) = (self.t, self.clock, self.flight());
        let Some(w) = self.work_mut() else { return };
        let Some(p) = w.asm.as_mut().and_then(|a| a.howto.as_mut()) else { return };
        if p.plan.as_ref().is_none_or(|q| q.parts.get(at.0).is_none_or(|q| q.pages.len() <= at.1)) { return; }
        let all = p.play == Some(true) || play;
        (p.at, p.time, p.play) = (at, 0.0, play.then_some(all));
        p.look();
        w.howto_face(now, ms);
        w.stand();
        w.paint_asm(t, false);
        self.reveal = Some(app_ui::el::key(("howto-step", (at.0 * 100_000 + at.1) as u64)));
        self.dirty = true;
    }
    pub fn howto_next(&mut self, by: isize) { let Some(n) = self.howto().and_then(|p| p.plan.as_ref()?.beside(p.at, by)) else { return }; self.howto_go(n, false); }
    /// Lets the parts of this step go in, or of all from here on.
    pub fn howto_play(&mut self, all: bool) {
        let Some(p) = self.howto_mut() else { return };
        if p.plan.is_none() { return; }
        if p.play.is_some() { p.play = None; self.dirty = true; return; }
        let over = p.time >= p.long() - 1e-9;
        // once more from the beginning when the last one is over
        let at = if over && all { match p.plan.as_ref().and_then(|q| q.beside(p.at, 1)) { Some(n) => n, None => (0, 0) } } else { p.at };
        if over { self.howto_go(at, true); }
        if let Some(p) = self.howto_mut() { p.play = Some(all); }
        self.dirty = true;
    }
    /// The step in which the part under the pointer is put in.
    pub fn howto_click(&mut self, piece: usize) {
        let Some(at) = self.howto().and_then(|p| { let q = p.plan.as_ref()?; q.step_of((*q.units.get(piece)?)?) }) else { return };
        self.howto_go(at, false);
    }

    // ---- changing the order ----
    /// Changes what is kept. What the program found is written down first, so that all the rest stays as it is.
    pub fn howto_edit(&mut self, f: impl FnOnce(&mut HowTo) -> bool) {
        let Some(p) = self.howto() else { return };
        if p.busy.is_some() { self.tell(say!("The order is still being worked out"), None); return; }
        let Some(kept) = p.plan.as_ref().map(|p| p.kept()) else { return };
        let mut h = kept;
        if !f(&mut h) { return; }
        self.asm_edit(move |d: &mut Assembly| { d.howto = h; d.sweep(); Ok(()) });
        self.howto_tick(0.0);
    }
    /// All things that are built like this one change together.
    fn alike(&self, part: usize) -> Vec<usize> { self.howto().and_then(|p| Some(p.plan.as_ref()?.parts.get(part)?.alike.clone())).unwrap_or_default() }
    pub fn howto_shift(&mut self, part: usize, from: usize, to: usize) { let l = self.alike(part); self.howto_edit(|h| l.iter().fold(false, |is, c| h.shift(*c, from, to) || is)); }
    pub fn howto_join(&mut self, part: usize, s: usize) { let l = self.alike(part); self.howto_edit(|h| l.iter().fold(false, |is, c| h.join(*c, s) || is)); }
    /// Takes one kind of thing out of a step, into one of its own.
    pub fn howto_split(&mut self, part: usize, s: usize, key: u64) {
        let l: Vec<(usize, BTreeSet<usize>)> = { let Some(p) = self.howto().and_then(|p| p.plan.clone()) else { return }; let st = p.story(); self.alike(part).into_iter().map(|c| (c, p.chapters[c].steps[s].puts.iter().enumerate().filter(|q| st.key(*q.1) == key).map(|q| q.0).collect())).collect() };
        self.howto_edit(|h| l.iter().fold(false, |is, (c, k)| h.split(*c, s, k) || is));
    }
    /// One step for each of them.
    pub fn howto_single(&mut self, part: usize, s: usize) {
        let l = self.alike(part);
        self.howto_edit(|h| { let mut is = false; for c in l { while let Some(n) = h.built.get(c).and_then(|b| b.steps.get(s)).map(|q| q.puts.len()).filter(|n| *n > 1) { is |= h.split(c, s, &[n - 1].into()); } } is });
    }
    pub fn howto_say(&mut self, part: usize, s: usize, f: impl Fn(&mut Did)) { let l = self.alike(part); self.howto_edit(|h| { let was = h.clone(); for c in l { if let Some(d) = h.built.get_mut(c).and_then(|b| b.steps.get_mut(s)) { f(d); } } *h != was }); }
    /// The step is shown from where one looks now.
    pub fn howto_view(&mut self) {
        let (Some(w), Some(p)) = (self.work(), self.howto()) else { return };
        let (cam, at) = (w.flight_end(), p.at);
        let v = (((cam.yaw.to_degrees() + 90.0 + 180.0).rem_euclid(360.0) - 180.0).round(), cam.pitch.to_degrees().round());
        self.howto_say(at.0, at.1, |d| d.view = Some(v));
        self.tell_done(say!("The step is drawn from here now"));
    }
    /// Forgets what was changed.
    pub fn howto_anew(&mut self) { self.asm_edit(|d| { d.howto = HowTo::default(); Ok(()) }); self.howto_tick(0.0); }
    /// Looks for the nearest place where nothing is in the way of a step.
    pub fn howto_mend(&mut self, part: usize, s: usize) {
        let Some(plan) = self.howto().and_then(|p| p.plan.clone()) else { return };
        let c = plan.parts[part].chapter;
        let id = self.here;
        self.worker.later(move |_| {
            let to = plan.world.better(&plan.chapters, c, s);
            move |a: &mut App| { if a.here != id || a.howto().and_then(|p| p.plan.as_ref()).is_none_or(|p| !Arc::ptr_eq(p, &plan)) { return; } match to { Some(k) => { a.howto_shift(part, s, k); a.tell_done(say!("It has a place now where it gets in")); } None => a.tell(say!("There is no place for it where nothing is in the way. Drag what is in the way behind it"), None) } }
        });
    }
}

/// Parts that nobody can bring together by hand, as they are drawn, are one thing: whoever builds gets them put together.
fn put_together(mut a: Ask, sets: &[BTreeSet<usize>]) -> (Ask, Vec<Vec<usize>>) {
    let mut made: Vec<Vec<usize>> = vec![];
    let mut to: Vec<usize> = vec![];
    let big = |u: &Unit| { let b = u.bodies.iter().fold(kern_math::Aabb3::EMPTY, |b, q| b.union(q.bounds())); if b.is_empty() { 0.0 } else { let s = b.size(); s.x * s.y + s.y * s.z + s.x * s.z } };
    let old = std::mem::take(&mut a.units);
    let ids = std::mem::take(&mut a.ids);
    let first: Vec<usize> = (0..old.len()).map(|u| sets.iter().find(|s| s.contains(&u)).map_or(u, |s| s.iter().copied().max_by(|x, y| big(&old[*x]).total_cmp(&big(&old[*y])).then(y.cmp(x))).unwrap_or(u))).collect();
    for (u, q) in old.iter().enumerate() {
        if first[u] != u { to.push(usize::MAX); continue; }
        to.push(a.units.len());
        a.ids.push(ids[u]);
        let Some(s) = sets.iter().find(|s| s.contains(&u)) else { a.units.push(q.clone()); made.push(vec![u]); continue };
        made.push(s.iter().copied().collect());
        let mut keys: Vec<u64> = s.iter().map(|i| old[*i].key).collect();
        keys.sort_unstable();
        let mut h = DefaultHasher::new();
        keys.hash(&mut h);
        let key = h.finish();
        let mut ready: Vec<String> = [u].into_iter().chain(s.iter().copied().filter(|i| *i != u)).flat_map(|i| { let k = &a.kinds[&old[i].key]; if k.ready.is_empty() { vec![k.name.clone()] } else { k.ready.clone() } }).collect();
        let mut seen = BTreeSet::new();
        ready.retain(|n| seen.insert(n.clone()));
        let main = a.kinds[&q.key].ready.first().unwrap_or(&q.name).clone();
        let name = format!("{main} (ready made)");
        a.kinds.entry(key).or_insert_with(|| Kind { name: name.clone(), ready, ..Kind::default() });
        a.units.push(Unit { name, key, bodies: s.iter().flat_map(|i| old[*i].bodies.clone()).collect(), fix: false, out: None, bite: None, nut: false, ways: s.iter().flat_map(|i| old[*i].ways.clone()).collect(), ground: s.iter().any(|i| old[*i].ground) });
    }
    let to: Vec<usize> = first.iter().map(|f| to[*f]).collect();
    for u in a.of.iter_mut().flatten() { *u = to[*u]; }
    for w in &mut a.wishes { for u in &mut w.units { *u = to[*u]; } w.units.sort_unstable(); w.units.dedup(); }
    a.wishes.retain(|w| w.units.len() > 1);
    (a, made)
}

/// The order, the ways, the pages. Beside the window.
fn work_out(old: Option<&Plan>, ask: Option<Ask>, order: &HowTo, stop: &Arc<AtomicBool>, done: Arc<AtomicUsize>) -> Option<Plan> {

    let (world, ids, kinds, units, title, lines, auto) = match (old, ask) {
        (Some(o), _) => (o.world.clone(), o.ids.clone(), o.kinds.clone(), o.units.clone(), o.title.clone(), o.lines.clone(), o.auto.clone()),
        (None, Some(mut a)) => {
            // as often as something new turns out to be one piece
            let mut left = 9;
            let mut w = World::new(a.units.clone());
            let (w, l) = loop {
                (w.stop, w.done) = (stop.clone(), done.clone());
                let l = w.plan(&a.title, &a.wishes);
                let sets = w.stuck();
                left -= 1;
                if left == 0 || stop.load(Ordering::Relaxed) { break (w, l); }
                if sets.is_empty() { if w.sure(&l, &w.follow(&l)) { break (w, l); } continue; }
                done.store(0, Ordering::Relaxed);
                let (b, of) = put_together(a, &sets);
                (w, a) = (w.put_together(b.units.clone(), &of), b);
            };
            (Arc::new(w), Arc::new(a.ids), Arc::new(a.kinds), Arc::new(a.of), a.title, a.lines, Arc::new(l))
        }
        _ => return None,
    };
    let mut own = HashMap::new();
    let chapters = if order.none() {
        auto.to_vec()
    } else {
        let at: HashMap<Id, usize> = ids.iter().enumerate().map(|(i, u)| (*u, i)).collect();
        // what is hidden now is not put in: its step stays in the document
        let mut h = order.clone();
        h.sweep(|u| at.contains_key(&u));
        for (c, b) in h.built.iter().enumerate() { for (s, d) in b.steps.iter().enumerate() { if !d.title.is_empty() || !d.note.is_empty() || d.view.is_some() { own.insert((c, s), Own { title: d.title.clone(), note: d.note.clone(), view: d.view }); } } }
        let l: Vec<Chapter> = h.built.iter().map(|b| Chapter { name: b.name.clone(), steps: b.steps.iter().map(|d| Step { puts: d.puts.iter().filter_map(|p| match p { Goes::One(u) => at.get(u).map(|u| Put::Unit(*u)), Goes::Built(k) => Some(Put::Chapter(*k as usize)) }).collect() }).collect() }).collect();
        world.complete(l, &title)
    };
    if stop.load(Ordering::Relaxed) || chapters.is_empty() { return None; }
    let ways = world.follow(&chapters);
    let mut p = Plan { world, ids, kinds, units, title, lines, auto, chapters, ways, own, parts: vec![], scenes: vec![], waves: vec![] };
    let (parts, scenes, waves) = {
        let s = p.story();
        let parts = s.parts();
        let scenes: Vec<Vec<Scene>> = parts.iter().map(|q| q.pages.iter().map(|g| s.scene(g.chapter, g.step)).collect()).collect();
        let waves = scenes.iter().map(|l| l.iter().map(|sc| app_build::film::waves(sc)).collect()).collect();
        (parts, scenes, waves)
    };
    (p.parts, p.scenes, p.waves) = (parts, scenes, waves);
    (!stop.load(Ordering::Relaxed)).then_some(p)
}

impl Work {
    /// Turns the view to where a step is seen best.
    fn howto_face(&mut self, now: f64, ms: f64) {
        self.stand();
        let Some(p) = self.asm.as_ref().and_then(|a| a.howto.as_ref()) else { return };
        let Some(g) = p.page() else { return };
        let (yaw, pitch) = ((g.view.0 - 90.0).to_radians(), g.view.1.to_radians());
        let near = g.near.then(|| p.scene()).flatten().map(|s| s.new.iter().fold(kern_math::Aabb3::EMPTY, |b, m| { let q = p.plan.as_ref().map_or(kern_math::Aabb3::EMPTY, |p| p.world.boxes[m.unit]); if q.is_empty() { b } else { b.union(q).union(kern_math::Aabb3 { min: q.min + m.by, max: q.max + m.by }) } }));
        let to = match near { Some(b) if !b.is_empty() => app_stage::Cam { yaw, pitch, fov: app_stage::cam::DEEP, roll: 0.0, ..self.scene.cam }.fit(b, f64::from(self.room.w), f64::from(self.room.h), [0.0; 4], 2.4), _ => self.best(yaw, pitch, app_stage::cam::DEEP) };
        self.own_view = false;
        self.fly(to, now, ms);
    }
}
