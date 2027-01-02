//! Tolerance stack-ups: does it still fit when every part is a bit off? Two faces are picked, the chain of sizes between them is found beside
//! the window, and the page (`stack_view`) says how large the gap gets, how many do not fit and which size matters most.
use ecad_say::{Said, say, word};
use super::stack_tol::{From, Info, Tol, Want as Size, told, tolerance};
use super::{Asm, Piece};
use crate::app::App;
use crate::work::Work;
use app_chain::find::{self, At, Contact, Face, Hop, Shape, Spot, Unit};
use app_chain::turn::{Hold, Turned};
use app_chain::{Chain, Link, Mend, Play, Rule, Spread};
use app_doc::app_joint::{self, CompId, JointId};
use app_doc::assembly::{Assembly, Grip};
use app_doc::stack::{self, Lean, Lies, Made, Stack, Stacks};
use app_ui::geom::Pt;
use kern_math::{Transform, Vec3};
use kern_occt::show::Sits;
use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// So many are tried by chance where joints turn.
const TRIES: usize = 12_000;

/// A size in the chain, as the page shows it.
#[derive(Clone, Debug)]
pub struct Row {
    /// Of which part, by its place in [`World::infos`].
    pub unit: usize,
    /// What is measured, such as `Length` or `Diameter`.
    pub what: &'static str,
    pub size: f64,
    pub slope: f64,
    pub tol: Tol,
    /// How it is kept when somebody types it: none if its ends have no name.
    pub key: Option<(Grip, Option<Grip>, bool)>,
    pub faces: Vec<usize>,
    /// The same number for the same size of equal parts.
    pub same: usize,
    /// How much it matters, of 1.
    pub share: f64,
}
/// One after the other, as the chain goes.
#[derive(Clone, Debug)]
pub enum Line {
    Size(Row),
    Play { hole: Row, pin: Row, lies: Lies, /** The hole, by its name. */ at: stack::Spot, share: f64, /** How far the pin gets to each side. */ room: f64, /** So many of one do not go in. */ jams: f64 },
    Touch { a: At, b: At },
    Joint { id: JointId, gap: f64 },
}
impl Line { pub fn rows(&self) -> Vec<&Row> { match self { Line::Size(r) => vec![r], Line::Play { hole, pin, .. } => vec![hole, pin], _ => vec![] } } }

/// The parts as they stand, and what touches what. Good until something moves.
pub struct World { pub units: Vec<Unit>, pub infos: Vec<Info>, pub touching: Vec<Contact>, pub mech: app_joint::Assembly, pub grips: BTreeMap<u32, [Grip; 2]> }
impl World {
    fn unit(&self, p: (u32, u32)) -> Option<usize> { self.infos.iter().position(|i| i.id == p) }
    /// Where a place that was kept is now.
    pub fn at(&self, s: &stack::Spot) -> Option<At> { let u = self.unit(s.part)?; Some((u, self.infos[u].find(&s.at)?)) }
    pub fn spot(&self, a: At) -> stack::Spot { stack::Spot { part: self.infos[a.0].id, at: self.infos[a.0].grip(a.1) } }
}

/// All that is known about a gap.
pub struct Answer {
    pub lines: Vec<Line>,
    pub chain: Chain,
    pub ends: (Vec3, Vec3),
    /// Both faces look the same way: it is a step between them and no gap.
    pub step: bool,
    /// Joints turn because of the sizes, so it was worked out with them.
    pub turns: bool,
    /// Numbers of joints that no size decides, as they were held.
    pub held: Vec<Said>,
    pub worst: (f64, f64),
    pub usual: (f64, f64),
    /// How many of one do not fit, and whether it does for what was asked.
    pub fails: f64,
    pub fits: bool,
    pub mend: Option<Mend>,
    /// What [`Link::same`] stands for.
    pub keys: Vec<Same>,
}
#[derive(Clone, Debug)]
pub struct Same { pub of: super::Which, pub row: Row, pub times: usize }

pub fn want(s: &Stack) -> app_chain::Want { app_chain::Want { min: s.min, max: s.max } }
pub fn rule(s: &Stack) -> Rule { s.out.map_or(Rule::Always, |n| Rule::But(n / 1000.0)) }
pub fn spread(m: &Made) -> Spread { match m { Made::Usual => Spread::Bell { cp: 1.0 }, Made::Well => Spread::Bell { cp: 4.0 / 3.0 }, Made::Drifts => Spread::Bell { cp: 1.0 / 1.5 }, Made::Even => Spread::Even } }

/// A face that was picked.
#[derive(Clone, Debug)]
pub struct Held { pub spot: stack::Spot, pub piece: usize, pub face: usize }

/// The page, while it is open.
#[derive(Default)]
pub struct Page {
    /// Which gap shows.
    pub id: Option<u32>,
    /// Two faces are being picked, and the first one may be known.
    pub picking: bool, pub first: Option<Held>,
    /// The face under the pointer.
    pub hot: Option<(usize, usize)>,
    /// A size that is pointed at in the list: its faces show on the stage.
    pub look: Option<usize>,
    pub world: Option<Arc<World>>,
    world_of: u64,
    pub answers: HashMap<u32, (u64, Result<Arc<Answer>, Said>)>,
    busy: Option<(u64, Arc<AtomicBool>)>,
    /// The tolerance that is being typed: which line and row.
    pub typing: Option<(usize, usize)>,
}
impl Drop for Page { fn drop(&mut self) { if let Some(b) = &self.busy { b.1.store(true, Ordering::Relaxed); } } }
impl Page {
    pub fn works(&self) -> bool { self.busy.is_some() }
    pub fn answer(&self) -> Option<&Result<Arc<Answer>, Said>> { self.answers.get(&self.id?).map(|a| &a.1) }
    pub fn good(&self) -> Option<&Arc<Answer>> { self.answer()?.as_ref().ok() }
    /// Whether everything that is asked has its answer.
    pub fn calm(&self, s: &Stacks) -> bool { self.busy.is_none() && s.list.iter().all(|q| self.answers.contains_key(&q.id)) }
}

/// What a world is made from, in the window.
struct Ask { pieces: Vec<(CompId, (u32, u32), Info)>, mech: app_joint::Assembly, grips: BTreeMap<u32, [Grip; 2]> }

impl Asm {
    /// Which unit of its component a piece belongs to: the same number whatever is hidden.
    pub(super) fn stack_ids(&self, norm: &dyn Fn(super::Which) -> bool) -> Vec<(u32, u32)> {
        let mut many: BTreeMap<u32, u32> = BTreeMap::new();
        let mut known: HashMap<(u32, super::Which, Option<app_doc::Body>, Option<app_doc::Body>, [i64; 9]), u32> = HashMap::new();
        let bits = |t: &Transform| { let (o, x, y) = (t.point(Vec3::ZERO), t.point(Vec3::X), t.point(Vec3::Y)); [o.x, o.y, o.z, x.x, x.y, x.z, y.x, y.y, y.z].map(|v| (v * 1e5).round() as i64) };
        self.pieces.iter().map(|p| {
            // a bearing or a circuit board is one thing with many bodies. In any other part each body is a thing
            let own = (!norm(p.which)).then(|| p.is().shown.solid.id);
            let c = p.comp.number();
            let n = *known.entry((c, p.which, p.only, own, bits(&p.local))).or_insert_with(|| { let q = many.entry(c).or_insert(0); *q += 1; *q - 1 });
            (c, n)
        }).collect()
    }
}
impl App {
    fn stack_one(&self, w: super::Which) -> bool { self.works.iter().find(|q| q.id == w.0).is_some_and(|q| q.part.is_norm().is_some() || q.shown.iter().any(|s| q.part.circuit(s.solid.id).is_some())) }
    fn stack_stamp(&self) -> Option<u64> {
        let a = self.asm()?;
        let mut h = DefaultHasher::new();
        a.howto_stamp().hash(&mut h);
        for j in a.doc.mech.joints() { format!("{j:?}").hash(&mut h); }
        for p in &a.pieces { if let Some(w) = self.works.iter().find(|w| w.id == p.which.0) { w.no.hash(&mut h); } }
        Some(h.finish())
    }
    fn stack_ask(&self) -> Option<Ask> {
        let a = self.asm()?;
        let mech = a.doc.mech.clone();
        let place = |p: &Piece| p.local.then(&mech.world(p.comp).transform());
        let ids = a.stack_ids(&|w| self.stack_one(w));
        let mut out: Vec<(CompId, (u32, u32), Info)> = vec![];
        for (i, p) in a.pieces.iter().enumerate() {
            if p.is().hide || p.is().shown.solid.body.sheet || a.doc.hidden(p.comp) { continue; }
            let k = match out.iter().position(|o| o.1 == ids[i]) { Some(k) => k, None => {
                let of = self.works.iter().find(|w| w.id == p.which.0);
                let norm = of.and_then(|w| w.part.is_norm()).map(|n| n.1.clone());
                let long = of.and_then(|w| w.vals.num(&norm.as_ref()?.len).ok());
                let many = of.is_some_and(|w| w.shown.len() > 1) && !self.stack_one(p.which);
                let comp = a.name(p.comp);
                let name = if many && !p.is().name.is_empty() { Said::join([comp, p.is().name.clone()], ", ") } else { comp };
                let material = app_doc::tables::material(&p.is().material);
                let info = Info { comp: p.comp, id: ids[i], which: p.which, name, bodies: vec![], faces: vec![], norm, long, printed: material.group == app_doc::materials::Group::Printed, path: p.path.clone(), sheets: of.map(|w| w.part.sheets.clone()).unwrap_or_default(), place: place(p) };
                out.push((p.comp, ids[i], info));
                out.len() - 1
            } };
            let b = out[k].2.bodies.len();
            out[k].2.bodies.push((i, p.form.clone(), p.body));
            out[k].2.faces.extend((0..p.is().shown.seen.faces.len()).map(|f| (b, f)));
        }
        (!out.is_empty()).then(|| Ask { pieces: out, mech, grips: a.doc.grips.clone() })
    }

    pub fn stack(&self) -> Option<&Page> { self.asm()?.stack.as_ref() }
    pub fn stack_mut(&mut self) -> Option<&mut Page> { self.asm_mut()?.stack.as_mut() }
    /// The gap that shows.
    pub fn stack_now(&self) -> Option<&Stack> { let a = self.asm()?; a.doc.stacks.get(a.stack.as_ref()?.id?) }
    pub fn open_stack(&mut self) {
        let Some(a) = self.asm() else { self.tell(say!("Open an assembly first"), None); return };
        if a.pieces.is_empty() { self.tell(say!("Put some parts in first"), None); return; }
        if a.stack.is_some() { return; }
        self.asm_halt();
        self.close_norms();
        self.close_fasten();
        self.close_run();
        self.close_howto();
        self.close_differ();
        self.close_trial();
        self.asm_pick(None, false);
        if let Some(a) = self.asm_mut() {
            (a.cables.making, a.cables.page, a.cables.point) = (None, None, None);
            (a.joining, a.list, a.explode, a.apart, a.apart_to) = (None, false, false, 0.0, 0.0);
            let id = a.doc.stacks.list.first().map(|s| s.id);
            let mut p = Page::default();
            (p.id, p.picking) = (id, id.is_none());
            a.stack = Some(p);
        }
        self.right = true;
        self.sized();
        self.dirty = true;
        self.stack_tick();
    }
    pub fn close_stack(&mut self) -> bool {
        let is = self.asm_mut().is_some_and(|a| a.stack.take().is_some());
        if is { let t = self.t; if let Some(w) = self.work_mut() { w.paint_asm(t, false); } self.dirty = true; }
        is
    }
    pub fn stack_escape(&mut self) -> bool {
        let Some(p) = self.stack_mut() else { return false };
        if p.typing.take().is_some() || p.first.take().is_some() { self.dirty = true; return true; }
        if p.picking && p.id.is_some() { p.picking = false; self.stack_paint(); return true; }
        self.close_stack()
    }
    /// Begins to pick two faces.
    pub fn stack_new(&mut self) { if let Some(p) = self.stack_mut() { (p.picking, p.first, p.look, p.typing) = (true, None, None, None); } self.stack_paint(); }
    pub fn stack_show(&mut self, id: u32) { if let Some(p) = self.stack_mut() { (p.id, p.picking, p.first, p.look, p.typing) = (Some(id), false, None, None, None); } self.stack_paint(); }
    pub fn stack_paint(&mut self) { let t = self.t; if let Some(w) = self.work_mut() { w.paint_asm(t, false); } self.dirty = true; }

    /// Orders what is missing. Gives whether it works on something.
    pub fn stack_tick(&mut self) -> bool {
        let Some(a) = self.asm() else { return false };
        let Some(p) = &a.stack else { return false };
        if !self.shapes_ready() || a.glide.is_some() || a.play.is_some() || a.pull.is_some() { return p.works(); }
        let Some(world) = self.stack_stamp() else { return false };
        let stamp = |s: &Stack, t: &Stacks| { let mut h = DefaultHasher::new(); (world, format!("{s:?}"), format!("{:?}", t.told), &t.class).hash(&mut h); h.finish() };
        let missing: Vec<(u64, Stack)> = a.doc.stacks.list.iter().map(|s| (stamp(s, &a.doc.stacks), s.clone())).filter(|(n, s)| p.answers.get(&s.id).is_none_or(|q| q.0 != *n)).collect();
        let fresh = p.world_of != world;
        // what shows comes first, then all others for the list
        let first = missing.iter().find(|m| Some(m.1.id) == p.id).or(missing.first()).cloned();
        if first.is_none() && !fresh { return false; }
        let key = first.as_ref().map_or(world, |f| f.0);
        if p.busy.as_ref().is_some_and(|b| b.0 == key) { return true; }
        let old = p.world.clone().filter(|_| !fresh);
        let ask = if old.is_none() { self.stack_ask() } else { None };
        let (id, stacks) = (self.here, a.doc.stacks.clone());
        let Some(p) = self.stack_mut() else { return false };
        if let Some(b) = p.busy.take() { b.1.store(true, Ordering::Relaxed); }
        if old.is_none() && ask.is_none() { p.world_of = world; p.world = None; return false; }
        let stop = Arc::new(AtomicBool::new(false));
        p.busy = Some((key, stop.clone()));
        self.worker.later(move |_| {
            let halt = || stop.load(Ordering::Relaxed);
            let w = old.or_else(|| ask.map(|a| Arc::new(build(a, &halt))));
            let answer = w.as_ref().zip(first).map(|(w, (n, s))| (s.id, n, work_out(w, &stacks, &s, &halt).map(Arc::new)));
            move |a: &mut App| a.stack_take(id, key, world, w, answer)
        });
        self.dirty = true;
        true
    }
    fn stack_take(&mut self, id: Option<u32>, key: u64, world: u64, w: Option<Arc<World>>, answer: Option<(u32, u64, Result<Arc<Answer>, Said>)>) {
        let Some(p) = self.works.iter_mut().find(|w| Some(w.id) == id).and_then(|w| w.asm.as_mut()?.stack.as_mut()) else { return };
        if p.busy.as_ref().is_none_or(|b| b.0 != key) { return; }
        p.busy = None;
        (p.world, p.world_of) = (w, world);
        if let Some((i, n, r)) = answer { p.answers.insert(i, (n, r)); }
        self.stack_tick();
        self.stack_paint();
    }

    // ---- picking ----
    fn stack_under(&self, p: Pt) -> Option<Held> {
        let w = self.work()?;
        let a = w.asm.as_ref()?;
        let (x, y) = w.local(p);
        let f = w.scene.face(&w.eye(), x, y)?;
        let (piece, face) = (f.item, f.face as usize);
        let q = a.pieces.get(piece)?;
        let on = q.is().shown.solid.faces.get(face).map(|f| app_doc::steps::Pick::Face(*f))?;
        let part = *a.stack_ids(&|w| self.stack_one(w)).get(piece)?;
        Some(Held { spot: stack::Spot { part, at: Grip { body: Some(q.is().shown.solid.id), on: Some(on), spot: 0, inner: vec![] } }, piece, face })
    }
    pub fn stack_hover(&mut self, p: Pt) -> bool {
        if self.stack().is_none_or(|p| !p.picking) { return false; }
        let hot = self.stack_under(p).map(|h| (h.piece, h.face));
        if let Some(p) = self.stack_mut() && p.hot != hot { p.hot = hot; self.stack_paint(); }
        true
    }
    pub fn stack_click(&mut self, p: Pt) {
        if self.stack().is_none_or(|p| !p.picking) { return; }
        let Some(h) = self.stack_under(p) else { return };
        if let Some(why) = self.stack_odd(&h) { self.tell(why, None); return; }
        let Some(p) = self.stack_mut() else { return };
        match p.first.clone() {
            None => { p.first = Some(h); self.stack_paint(); }
            Some(f) if f.piece == h.piece && f.face == h.face => { p.first = None; self.stack_paint(); }
            Some(f) => self.stack_add(f, h),
        }
    }
    fn stack_sits(&self, h: &Held) -> Option<(Sits, bool)> { let f = self.asm()?.pieces.get(h.piece)?.is(); f.shown.seen.faces.get(h.face).map(|f| (f.sits, f.hollow)) }
    fn stack_odd(&self, h: &Held) -> Option<Said> { match self.stack_sits(h)?.0 { Sits::Plane { .. } | Sits::Cylinder { .. } | Sits::Sphere { .. } => None, _ => Some(say!("Pick a flat or a round face: a place on this one has no one size")) } }
    fn stack_add(&mut self, a: Held, b: Held) {
        // a gap that has no one size is not worth keeping: the first face stays in the hand
        let odd = self.stack().and_then(|p| p.world.as_ref()).and_then(|w| { let (x, y) = (w.at(&a.spot)?, w.at(&b.spot)?); find::between(&w.units[x.0].faces[x.1], &w.units[y.0].faces[y.1]).err() });
        if let Some(why) = odd { self.tell(why, None); return; }
        // where both look the same way nobody says which one has to be higher
        let facing = { let n = |h: &Held| { let q = self.asm()?.pieces.get(h.piece)?; let Sits::Plane { n, .. } = self.stack_sits(h)?.0 else { return None }; Some(q.local.then(&self.asm()?.doc.mech.world(q.comp).transform()).direction(n)) }; n(&a).zip(n(&b)).is_none_or(|(p, q)| p.dot(q) < 0.0) };
        let name = { let Some(s) = self.asm() else { return }; let n = |h: &Held| s.pieces.get(h.piece).map_or(String::new(), |p| s.name(p.comp).into()); let (x, y) = (n(&a), n(&b)); if x == y { x } else { format!("{x} to {y}") } };
        let (pa, pb) = (a.spot, b.spot);
        let Some(id) = self.asm_edit(move |d| Ok(d.stacks.add(Stack { name, a: pa, b: pb, min: facing.then_some(0.0), ..Stack::default() }))) else { return };
        if let Some(p) = self.stack_mut() { (p.id, p.picking, p.first, p.hot, p.look) = (Some(id), false, None, None, None); }
        self.stack_tick();
        self.stack_paint();
    }

    // ---- changing what is asked ----
    pub fn stack_edit(&mut self, f: impl FnOnce(&mut Stacks) -> bool) {
        self.asm_edit(move |d: &mut Assembly| { let mut s = d.stacks.clone(); if f(&mut s) { d.stacks = s; } Ok(()) });
        self.stack_tick();
        self.dirty = true;
    }
    /// Changes the gap that shows.
    pub fn stack_set(&mut self, f: impl FnOnce(&mut Stack)) { let Some(id) = self.stack().and_then(|p| p.id) else { return }; self.stack_edit(|s| { let Some(q) = s.get_mut(id) else { return false }; let was = q.clone(); f(q); *q != was }); }
    pub fn stack_drop(&mut self) {
        let Some(id) = self.stack().and_then(|p| p.id) else { return };
        self.stack_edit(|s| { s.list.retain(|q| q.id != id); true });
        let next = self.asm().and_then(|a| a.doc.stacks.list.first()).map(|s| s.id);
        if let Some(p) = self.stack_mut() { p.answers.remove(&id); (p.id, p.picking, p.look, p.typing) = (next, next.is_none(), None, None); }
        self.stack_paint();
    }
    /// The size in a row gets another tolerance, in every part like it. None gives it back to what the program takes.
    pub fn stack_tell(&mut self, same: usize, to: Option<(f64, f64, String)>) {
        let Some(k) = self.stack().and_then(|p| p.good()?.keys.get(same).cloned()) else { return };
        let Some((a, b, aside)) = k.row.key.clone() else { self.tell(say!("This size belongs to a place of a joint that has no face, so nothing can be kept for it"), None); return };
        self.stack_edit(move |s| { let (up, lo, fit) = to.clone().unwrap_or_default(); s.tell(told(k.of, &a, b.as_ref(), aside, up, lo, &fit), to.is_some()); true });
    }
    /// What was typed: `0.1`, `+0.1 -0.05`, `0 / -0.12` or a fit such as `H7`.
    pub fn stack_type(&mut self, same: usize, words: &str) {
        let Some(size) = self.stack().and_then(|p| p.good()?.keys.get(same)).map(|k| k.row.size) else { return };
        if let Some(p) = self.stack_mut() { p.typing = None; }
        match read(words, size) { Ok(None) => self.stack_tell(same, None), Ok(Some(t)) => self.stack_tell(same, Some(t)), Err(e) => self.tell(e, None) }
        self.dirty = true;
    }
    /// Takes the tighter tolerances that were found.
    pub fn stack_mend(&mut self) {
        let Some(a) = self.stack().and_then(|p| p.good().cloned()) else { return };
        let Some(m) = a.mend.as_ref().filter(|m| !m.tighter.is_empty()) else { return };
        let list: Vec<_> = m.tighter.iter().filter_map(|t| { let k = a.keys.get(t.same)?; let (x, y, aside) = k.row.key.clone()?; Some(told(k.of, &x, y.as_ref(), aside, t.up, t.lo, "")) }).collect();
        let n = list.len();
        self.stack_edit(move |s| { for t in list { s.tell(t, true); } true });
        self.tell_done(say!("{n} size was made tighter|{n} sizes were made tighter"));
    }
    /// A pin lies somewhere else in its hole.
    pub fn stack_lean(&mut self, at: stack::Spot, lies: Lies) { self.stack_set(move |s| { s.leans.retain(|l| l.hole != at); if lies != Lies::Any { s.leans.push(Lean { hole: at, lies }); } }); }
    /// These two faces do not hold each other: the chain looks for another way.
    pub fn stack_skip(&mut self, a: At, b: At) { let Some((x, y)) = self.stack().and_then(|p| p.world.as_ref()).map(|w| (w.spot(a), w.spot(b))) else { return }; self.stack_set(move |s| s.skip.push((x, y))); }
    /// Points at the faces of a line in the list.
    pub fn stack_look(&mut self, line: Option<usize>) { if let Some(p) = self.stack_mut() && p.look != line { p.look = line; self.stack_paint(); } }
}

/// Reads a tolerance as somebody writes it. Nothing typed takes back what was said.
pub fn read(words: &str, size: f64) -> Result<Option<(f64, f64, String)>, Said> {
    let w = words.trim().replace('±', "").replace('−', "-").replace(',', ".");
    let w = w.trim();
    if w.is_empty() { return Ok(None); }
    let odd = || say!("\"{words}\" is no tolerance. Write 0.1, +0.1 -0.05, or a fit such as H7");
    if w.starts_with(|c: char| c.is_ascii_alphabetic()) { let l = app_paper::fit(w, size)?; return Ok(Some((l.up, l.lo, w.into()))); }
    let n: Vec<f64> = w.split(|c: char| c == '/' || c == ';' || c.is_whitespace()).filter(|s| !s.is_empty()).map(|s| s.parse::<f64>().ok().filter(|v| v.is_finite() && v.abs() < 1e4).ok_or_else(odd)).collect::<Result<_, _>>()?;
    match n[..] { [t] if w.starts_with('+') => Ok(Some((t, 0.0, String::new()))), [t] if t < 0.0 => Ok(Some((0.0, t, String::new()))), [t] => Ok(Some((t, -t, String::new()))), [a, b] => Ok(Some((a.max(b), a.min(b), String::new()))), _ => Err(odd()) }
}

fn build(a: Ask, stop: &dyn Fn() -> bool) -> World {
    let (mut units, mut infos) = (vec![], vec![]);
    for (comp, _, mut info) in a.pieces {
        let t = info.place;
        let mut faces = vec![];
        let mut kept = vec![];
        for &(b, f) in &info.faces {
            let (_, l, k) = &info.bodies[b];
            let s = &l[*k].shown.seen;
            let Some(q) = s.faces.get(f) else { continue };
            // faces nobody can measure from stay out, and the numbers of all others close up
            let (shape, o, n) = match q.sits { Sits::Plane { o, n } => (Shape::Flat, o, n), Sits::Cylinder { o, axis, r } => (Shape::Round { r, hollow: q.hollow }, o, axis), Sits::Sphere { o, r } => (Shape::Ball { r, hollow: q.hollow }, o, Vec3::Z), _ => continue };
            let tri: Vec<[Vec3; 3]> = s.mesh.triangles_of(f as u32).map(|q| q.map(|p| t.point(p))).collect();
            if tri.is_empty() { continue; }
            faces.push(Face::new(shape, t.point(o), t.direction(n), tri));
            kept.push((b, f));
        }
        info.faces = kept;
        units.push(Unit::new(comp, faces, [Vec3::X, Vec3::Y, Vec3::Z].map(|v| t.direction(v))));
        infos.push(info);
    }
    let touching = find::contacts(&units, stop);
    World { units, infos, touching, mech: a.mech, grips: a.grips }
}

/// Finds the chain, takes the tolerances, adds it up and looks for a way out.
pub fn work_out(w: &World, stacks: &Stacks, s: &Stack, stop: &(dyn Fn() -> bool + Sync)) -> Result<Answer, Said> {
    let gone = || say!("One of the two faces is not there any more. Pick two new ones.");
    let (a, b) = (w.at(&s.a).ok_or_else(gone)?, w.at(&s.b).ok_or_else(gone)?);
    let between = find::between(&w.units[a.0].faces[a.1], &w.units[b.0].faces[b.1])?;
    let mut make = Make { w, stacks, s, keys: vec![], seen: HashMap::new() };
    let turned = if a.0 == b.0 { None } else { Turned::new(&w.mech, &w.units, a, b, &[]) };
    let (mut lines, mut chain, mut ends, mut held) = (vec![], Chain::default(), between.ends, vec![]);
    if let Some(t) = &turned {
        chain.gap = t.gap;
        for n in &t.nudges {
            let u = w.units.iter().position(|u| u.comp == n.comp).ok_or_else(|| say!("A part of it is hidden. Show it first."))?;
            let of = |h: Hold| match h { Hold::End(second) => { let f = if second { b } else { a }; let info = &w.infos[f.0]; (info.grip(f.1), Some(f.1).filter(|_| f.0 == u)) } Hold::Side(j, second) => { let g = w.grips.get(&j.number()).map(|g| g[usize::from(second)].clone()).unwrap_or_default(); let f = w.infos[u].find(&g); (g, f) } };
            let ((ga, fa), (gb, fb)) = (of(n.from), of(n.to));
            let row = make.row(Size { unit: u, a: ga, b: Some(gb), fa, fb, size: n.size, dir: n.dir, aligned: n.aligned, with: None, units: &w.units }, n.slope);
            chain.links.push(make.link(&row));
            lines.push(Line::Size(row));
        }
        for p in &t.slacks {
            let j = w.mech.joint(p.joint).ok_or_else(gone)?;
            let (ch, cp) = if p.hole { (&j.b, &j.a) } else { (&j.a, &j.b) };
            let g = w.grips.get(&p.joint.number()).cloned().unwrap_or_default();
            let (gh, gp) = if p.hole { (&g[1], &g[0]) } else { (&g[0], &g[1]) };
            let at = |c: CompId, g: &Grip| { let u = (0..w.units.len()).filter(|u| w.units[*u].comp == c).min_by_key(|u| (w.infos[*u].path != g.inner, g.on.is_some() && w.infos[*u].find(g).is_none())); u.map(|u| (u, w.infos[u].find(g))) };
            let ((uh, fh), (up, fp)) = (at(ch.on, gh).ok_or_else(gone)?, at(cp.on, gp).ok_or_else(gone)?);
            let hole = make.row(Size { unit: uh, a: gh.clone(), b: None, fa: fh, fb: None, size: p.d[0], dir: Vec3::ZERO, aligned: false, with: Some((up, p.d[1])), units: &w.units }, 1.0);
            let pin = make.row(Size { unit: up, a: gp.clone(), b: None, fa: fp, fb: None, size: p.d[1], dir: Vec3::ZERO, aligned: false, with: Some((uh, p.d[0])), units: &w.units }, 1.0);
            let spot = stack::Spot { part: w.infos[uh].id, at: gh.clone() };
            make.play(&mut chain, &mut lines, hole, pin, spot, p.slope);
        }
        held = t.held.iter().filter_map(|v| { let j = w.mech.joint(v.joint)?; Some(if j.name.is_empty() { super::kind_name(&j.kind) } else { Said::name(j.name.clone()) }) }).collect();
        held.dedup();
    } else {
        let skip: Vec<(At, At)> = s.skip.iter().filter_map(|k| Some((w.at(&k.0)?, w.at(&k.1)?))).collect();
        let f = find::find(&w.units, &w.touching, &w.mech, a, b, &skip)?;
        (chain.sides, ends) = (f.sides, f.ends);
        // what each round face sits in or on
        let mut with: HashMap<At, At> = HashMap::new();
        for h in &f.hops { if let Hop::Play { hole, pin, .. } = h { with.insert(*hole, *pin); with.insert(*pin, *hole); } }
        if f.sides { with.entry(a).or_insert(b); with.entry(b).or_insert(a); }
        let d = |at: At| match w.units[at.0].faces[at.1].shape { Shape::Round { r, .. } | Shape::Ball { r, .. } => 2.0 * r, Shape::Flat => 0.0 };
        for h in &f.hops {
            match h {
                Hop::Size { unit, a, b, dir, size, slope, aligned } => {
                    let of = |p: Spot| match p { Spot::Face(f) => (w.infos[*unit].grip(f), Some(f)), Spot::Joint(j) => { let g = w.grips.get(&j.number()).zip(w.mech.joint(j)).map(|(g, j)| g[usize::from(j.b.on == w.units[*unit].comp)].clone()).unwrap_or_default(); let f = w.infos[*unit].find(&g); (g, f) } };
                    let (ga, fa) = of(*a);
                    let second = b.map(of);
                    let partner = a.face().filter(|_| b.is_none()).and_then(|f| with.get(&(*unit, f))).map(|p| (p.0, d(*p)));
                    let row = make.row(Size { unit: *unit, a: ga, b: second.as_ref().map(|s| s.0.clone()), fa, fb: second.and_then(|s| s.1), size: *size, dir: *dir, aligned: *aligned, with: partner, units: &w.units }, *slope);
                    chain.gap += slope * size;
                    chain.links.push(make.link(&row));
                    lines.push(Line::Size(row));
                }
                Hop::Play { hole, pin, slope, .. } => {
                    let mut one = |p: At, q: At| make.row(Size { unit: p.0, a: w.infos[p.0].grip(p.1), b: None, fa: Some(p.1), fb: None, size: d(p), dir: Vec3::ZERO, aligned: false, with: Some((q.0, d(q))), units: &w.units }, 1.0);
                    let (rh, rp) = (one(*hole, *pin), one(*pin, *hole));
                    make.play(&mut chain, &mut lines, rh, rp, w.spot(*hole), *slope);
                }
                Hop::Touch { a, b } => lines.push(Line::Touch { a: *a, b: *b }),
                Hop::Joint { id, gap, .. } => { chain.gap += gap; lines.push(Line::Joint { id: *id, gap: *gap }); }
            }
        }
    }
    // a joint that turns bends the way the sizes count
    let bend = |mut c: Chain| -> Chain { c.bent = turned.as_ref().and_then(|t| t.bend(&c, TRIES, stop)); c };
    let chain = bend(chain);
    if stop() { return Err(say!("Stopped")); }
    let (worst, usual) = (chain.worst(), chain.usual());
    let shares = chain.shares(s.out.is_none());
    let (mut i, mut k) = (0, 0);
    let all = chain.links.len();
    for l in &mut lines {
        match l { Line::Size(r) => { r.share = shares[i]; i += 1; } Line::Play { share, .. } => { *share = shares[all + k]; k += 1; } _ => {} }
    }
    for l in &lines { for r in l.rows() { let q = &mut make.keys[r.same]; if matches!(l, Line::Size(_)) { q.row.share += r.share; } } }
    let (want, rule) = (want(s), rule(s));
    let fits = chain.fits(want, rule);
    let mend = if fits { None } else { chain.mend(want, rule, &bend) };
    let flat = |at: At| { let f = &w.units[at.0].faces[at.1]; (f.shape == Shape::Flat).then_some(f.n) };
    Ok(Answer { step: flat(a).zip(flat(b)).is_some_and(|(p, q)| p.dot(q) > 0.0), turns: turned.is_some(), held, worst, usual, fails: chain.fails(want), fits, mend, keys: make.keys, lines, chain, ends })
}

type Key = (super::Which, Vec<String>, bool);
struct Make<'a> { w: &'a World, stacks: &'a Stacks, s: &'a Stack, keys: Vec<Same>, seen: HashMap<Key, usize> }
impl Make<'_> {
    fn row(&mut self, q: Size<'_>, slope: f64) -> Row {
        let i = &self.w.infos[q.unit];
        let tol = tolerance(&self.w.infos, self.stacks, &q);
        let flat = |f: Option<usize>| f.is_none_or(|f| self.w.units[q.unit].faces[f].shape == Shape::Flat);
        let what = if q.b.is_none() { word!("Diameter") } else if q.aligned { word!("Runs true") } else if q.size < 1e-9 { word!("To the side") } else { match (flat(q.fa), flat(q.fb)) { (true, true) => word!("Length"), (false, false) => word!("Axis to axis"), _ => word!("Face to axis") } };
        let named = q.a.on.is_some() && q.b.as_ref().is_none_or(|b| b.on.is_some());
        // equal parts have one size together, and each of them is off by itself
        let spot = |g: &Grip| { let mut t = String::new(); app_doc::tree::Save::save(g).write(&mut t); t };
        let mut names: Vec<String> = [Some(&q.a), q.b.as_ref()].into_iter().flatten().map(spot).collect();
        names.sort_unstable();
        if !named { names.push(format!("{} {}", q.unit, self.keys.len())); }
        let key = (i.which, names, q.aside());
        let aside = q.aside();
        let faces = q.fa.into_iter().chain(q.fb).collect();
        let n = self.keys.len();
        let same = *self.seen.entry(key).or_insert(n);
        let row = Row { unit: q.unit, what, size: q.size, slope, tol, key: named.then_some((q.a, q.b, aside)), faces, same, share: 0.0 };
        if same == n { self.keys.push(Same { of: i.which, row: row.clone(), times: 0 }); }
        self.keys[same].times += 1;
        row
    }
    fn link(&self, r: &Row) -> Link { Link { same: r.same, fixed: r.tol.fixed || r.key.is_none(), dear: r.tol.dear, ..Link::new(r.size, r.tol.up, r.tol.lo, r.slope).spread(spread(&self.s.made)) } }
    fn play(&self, chain: &mut Chain, lines: &mut Vec<Line>, hole: Row, pin: Row, at: stack::Spot, slope: f64) {
        let lies = self.s.leans.iter().find(|l| l.hole.part == at.part && l.hole.at.on == at.at.on).map_or(Lies::Any, |l| l.lies.clone());
        let p = Play { hole: self.link(&hole), pin: self.link(&pin), slope, lies: match lies { Lies::Any => app_chain::Lies::Any, Lies::Middle => app_chain::Lies::Middle, Lies::Wide => app_chain::Lies::Wide, Lies::Tight => app_chain::Lies::Tight } };
        lines.push(Line::Play { hole, pin, lies, at, share: 0.0, room: p.room().1, jams: p.jams() });
        chain.plays.push(p);
    }
}

impl Work {
    /// Which faces of a piece shine on the page for stack-ups, and how: the two ends blue, what the chain runs through lightly.
    pub fn stack_colours(&self, t: crate::theme::T) -> HashMap<(usize, usize), (app_ui::geom::Color, f32)> {
        let mut out = HashMap::new();
        let Some(p) = self.asm.as_ref().and_then(|a| a.stack.as_ref()) else { return out };
        if p.picking {
            if let Some(f) = &p.first { out.insert((f.piece, f.face), (t.blue, 0.85)); }
            if let Some(h) = p.hot { out.entry(h).or_insert((t.blue, 0.45)); }
            return out;
        }
        let (Some(w), Some(a)) = (&p.world, p.good()) else { return out };
        for (i, l) in a.lines.iter().enumerate() {
            let strong = p.look == Some(i);
            if p.look.is_some() && !strong { continue; }
            let mut put = |u: usize, f: usize| if let Some(k) = w.infos[u].on_stage(f) { out.insert(k, if strong { (t.orange, 0.85) } else { (t.teal, 0.5) }); };
            for r in l.rows() { for f in &r.faces { put(r.unit, *f); } }
            if let Line::Touch { a, b } = l { put(a.0, a.1); put(b.0, b.1); }
        }
        if p.look.is_none() && let Some(s) = self.asm.as_ref().and_then(|q| q.doc.stacks.get(p.id?)) { for s in [&s.a, &s.b] { if let Some(k) = w.at(s).and_then(|f| w.infos[f.0].on_stage(f.1)) { out.insert(k, (t.blue, 0.85)); } } }
        out
    }
}
pub fn of_you(t: &Tol) -> bool { t.from == From::You }
