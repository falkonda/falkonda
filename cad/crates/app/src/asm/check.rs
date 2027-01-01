//! What runs into what, and what can still move. Both are worked out beside the window, so that a hand that moves something never waits.
use ecad_say::{say};
use super::{Asm, On};
use crate::app::App;
use crate::set::Clash;
use app_doc::app_joint::{self as joint, CompId, Kind, State, Way};
use app_stage::near::Near;
use app_stage::touch::{Gap, Skin, Touch};
use kern_math::{Aabb3, Transform, Vec3};
use std::collections::{BTreeSet, HashMap};

/// Two pieces that run into each other, where, and how deep.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit { pub a: usize, pub b: usize, pub depth: f64, pub at: Vec3 }

/// What was found out for two pieces, and how they stood to each other then.
type Known = HashMap<(usize, usize), (Transform, Option<Touch>)>;
/// With more pieces than this the whole thing would be orange.
const MANY: usize = 20;
#[derive(Default)]
pub struct Checking {
    pub hits: Vec<Hit>, pub state: Option<State>, pub ways: Vec<Way>,
    /// The shortest way between the two components that are picked.
    pub gap: Option<Gap>,
    /// It has to be looked at again, and a look is on its way.
    want: bool, busy: bool,
    /// Something is not where it was at the last look.
    fresh: bool,
    known: Known,
    /// Everything has been looked at since the last change.
    pub done: bool,
    /// The panel tells every pair and not only the worst.
    pub all: bool,
    /// What the settings say about the orange. It comes along with what was found.
    pub clash: Clash,
    /// So many run into each other that by itself nothing is orange. Only told when all stands still, or it would flicker under the hand.
    many: bool,
    /// Another number when the pieces are others: what comes back for the old ones is thrown away.
    turn: u64,
}
impl Checking {
    pub fn forget(&mut self) { self.known.clear(); self.hits.clear(); self.gap = None; self.turn += 1; self.want = true; self.fresh = true; self.done = false; }
    pub fn pieces(&self) -> BTreeSet<usize> { self.hits.iter().flat_map(|h| [h.a, h.b]).collect() }
    /// Whether all of them are orange in the view.
    pub fn colours(&self) -> bool { match self.clash { Clash::On => true, Clash::Off => false, Clash::Auto => !self.many } }
    pub fn turn(&self) -> u64 { self.turn }
    pub fn waits(&self) -> bool { self.want || self.busy }
}

/// Pairs of components that may overlap: a screw in its thread, and what somebody said is meant to be so.
fn meant(doc: &app_doc::Assembly) -> BTreeSet<(CompId, CompId)> {
    let m = &doc.mech;
    let pair = |a: CompId, b: CompId| (a.min(b), a.max(b));
    m.joints().iter().filter(|j| matches!(j.kind, Kind::Screw { .. })).map(|j| pair(j.a.on, j.b.on)).chain(doc.meant.iter().map(|(a, b)| pair(CompId::new(*a), CompId::new(*b)))).collect()
}
fn boxed(s: &Skin, t: &Transform) -> Aabb3 { if s.mesh.bounds.is_empty() { Aabb3::EMPTY } else { Aabb3::from_points(app_stage::corners(s.mesh.bounds).map(|p| t.point(p))) } }
/// Whether two pieces still stand to each other as they did, far below what anybody can see.
fn alike(a: &Transform, b: &Transform) -> bool { [Vec3::ZERO, Vec3::X * 100.0, Vec3::Y * 100.0, Vec3::Z * 100.0].iter().all(|p| a.point(*p).dist(b.point(*p)) < 1e-6) }

impl Asm {
    /// The pieces that are orange: all that run into something, or only the two that are picked when the colour is off.
    pub fn orange(&self) -> BTreeSet<usize> {
        if self.check.colours() { return self.check.pieces(); }
        let [x, y] = self.comps()[..] else { return BTreeSet::new() };
        let is = |i: usize, c: CompId| self.pieces.get(i).is_some_and(|p| self.doc.mech.is_in(p.comp, c));
        self.check.hits.iter().filter(|h| is(h.a, x) && is(h.b, y) || is(h.a, y) && is(h.b, x)).flat_map(|h| [h.a, h.b]).collect()
    }
    /// A surface takes no room, so nothing runs into it.
    fn flat(&self, i: usize) -> bool { self.pieces[i].is().shown.solid.body.sheet }
    fn world_of(&self, i: usize, m: &joint::Assembly) -> Transform { let p = &self.pieces[i]; p.local.then(&m.world(p.comp).transform()) }
    /// The first pair that runs into each other because something moved since `was`, leaving out those of `before`.
    pub fn runs_into(&self, was: &joint::Assembly, before: &BTreeSet<(usize, usize)>) -> Option<(usize, usize)> {
        let mech = &self.doc.mech;
        let moved: BTreeSet<CompId> = mech.components().iter().map(|c| c.id).filter(|c| !alike(&mech.world(*c).transform(), &was.world(*c).transform())).collect();
        if moved.is_empty() { return None; }
        let ok = meant(&self.doc);
        let all: Vec<(usize, Transform, Aabb3)> = (0..self.pieces.len()).filter(|i| !self.flat(*i) && !self.pieces[*i].is().hide && !self.doc.hidden(self.pieces[*i].comp)).map(|i| { let t = self.world_of(i, mech); (i, t, boxed(&self.pieces[i].is().skin, &t)) }).collect();
        // most of them stand still, and only what moved can run into anything
        let near = Near::new(all.iter().map(|a| a.2).collect());
        let goes: Vec<bool> = all.iter().map(|a| moved.contains(&self.pieces[a.0].comp)).collect();
        let mut pairs: Vec<(usize, usize)> = (0..all.len()).filter(|k| goes[*k]).flat_map(|k| near.touching(&all[k].2).into_iter().filter(move |j| *j != k).map(move |j| (k.min(j), k.max(j)))).collect();
        pairs.sort_unstable();
        pairs.dedup();
        {
            for (a, b) in pairs.into_iter().map(|(a, b)| (&all[a], &all[b])) {
                let (ca, cb) = (self.pieces[a.0].comp, self.pieces[b.0].comp);
                if ca == cb || !(moved.contains(&ca) || moved.contains(&cb)) || !a.2.intersects(&b.2) || before.contains(&(a.0, b.0)) || super::linking::drives_each_other(&self.doc, ca, cb) || ok.contains(&(ca.min(cb), ca.max(cb))) { continue; }
                let rel = b.1.then(&a.1.inverse());
                if alike(&rel, &self.world_of(b.0, was).then(&self.world_of(a.0, was).inverse())) { continue; }
                if self.pieces[a.0].is().skin.touch(&self.pieces[b.0].is().skin, &rel, true).is_some() { return Some((a.0, b.0)); }
            }
        }
        None
    }
}

/// Everything a look needs, away from the window.
struct Look { turn: u64, work: u32, pieces: Vec<(usize, CompId, Skin, Transform)>, ok: BTreeSet<(CompId, CompId)>, known: Known, mech: Option<joint::Assembly>, flat: BTreeSet<usize>, two: Option<(CompId, CompId)> }
struct Found { hits: Vec<Hit>, known: Known, state: Option<(State, Vec<Way>)>, gap: Option<Gap> }

fn look(l: Look) -> Found {
    let boxes: Vec<Aabb3> = l.pieces.iter().map(|p| boxed(&p.2, &p.3)).collect();
    let mut pairs = vec![];
    // only what comes near each other is compared at all
    let near = Near::new(boxes.clone());
    for a in (0..boxes.len()).filter(|a| !boxes[*a].is_empty() && !l.flat.contains(&l.pieces[*a].0)) {
        for b in near.touching(&boxes[a]).into_iter().filter(|b| *b > a) {
            let (ca, cb) = (l.pieces[a].1, l.pieces[b].1);
            if ca != cb && !l.flat.contains(&l.pieces[b].0) && !l.ok.contains(&(ca.min(cb), ca.max(cb))) { pairs.push((a, b)); }
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let many = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).clamp(1, 8)).min(pairs.len().div_ceil(4).max(1));
    let run = || {
        let mut out = vec![];
        while let Some(&(a, b)) = pairs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let (p, q) = (&l.pieces[a], &l.pieces[b]);
            let rel = q.3.then(&p.3.inverse());
            let t = match l.known.get(&(p.0, q.0)) { Some((r, t)) if alike(r, &rel) => *t, _ => p.2.touch(&q.2, &rel, false) };
            out.push(((p.0, q.0), (rel, t), t.map(|t| Hit { a: p.0, b: q.0, depth: t.depth, at: p.3.point(t.at) })));
        }
        out
    };
    let all: Vec<_> = std::thread::scope(|s| { let l: Vec<_> = (0..many).map(|_| s.spawn(run)).collect(); l.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect() });
    let mut hits: Vec<Hit> = all.iter().filter_map(|p| p.2).collect();
    hits.sort_by(|a, b| b.depth.total_cmp(&a.depth).then((a.a, a.b).cmp(&(b.a, b.b))));
    let gap = l.two.and_then(|(x, y)| {
        let mut best: Option<Gap> = None;
        for p in l.pieces.iter().filter(|p| p.1 == x) { for q in l.pieces.iter().filter(|q| q.1 == y) {
            if let Some(g) = p.2.gap(&q.2, &q.3.then(&p.3.inverse()), best.map_or(f64::INFINITY, |b| b.mm)) { best = Some(Gap { mm: g.mm, from: p.3.point(g.from), to: p.3.point(g.to) }); }
        } }
        best
    });
    let state = l.mech.map(|m| (m.state(), m.ways()));
    Found { hits, known: all.into_iter().map(|p| (p.0, p.1)).collect(), state, gap }
}

impl App {
    /// Something moved or changed: it is looked at again as soon as nobody else is looking.
    pub fn check_soon(&mut self) { if let Some(a) = self.asm_mut() { a.check.want = true; a.check.fresh = true; a.check.done = false; a.fast.again(); } }
    pub fn check_tick(&mut self) {
        let Some(w) = self.work_mut() else { return };
        let (id, moving) = (w.id, w.past.is_open());
        let Some(a) = &mut w.asm else { return };
        if !a.check.want || a.check.busy { return; }
        if a.apart > 0.0 { a.check.want = false; a.check.hits.clear(); return; }
        // while something moves only collisions count, the rest follows when it stands still
        let still = !moving && a.play.is_none() && a.glide.is_none();
        if !still && !std::mem::take(&mut a.check.fresh) { return; }
        let two = if let [x, y] = a.comps()[..] { Some((x, y)) } else { None };
        let pieces = (0..a.pieces.len()).filter(|i| !a.pieces[*i].is().hide && !a.doc.hidden(a.pieces[*i].comp)).map(|i| (i, a.pieces[i].comp, a.pieces[i].is().skin.clone(), a.world_of(i, &a.doc.mech))).collect();
        let l = Look { turn: a.check.turn, work: id, pieces, ok: meant(&a.doc), known: std::mem::take(&mut a.check.known), mech: still.then(|| a.doc.without().mech.clone()), flat: (0..a.pieces.len()).filter(|i| a.flat(*i)).collect(), two };
        (a.check.want, a.check.busy) = (!still, true);
        let (turn, work) = (l.turn, l.work);
        self.worker.later(move |_| { let f = look(l); move |a: &mut App| a.checked(turn, work, f, still) });
    }
    fn checked(&mut self, turn: u64, work: u32, f: Found, still: bool) {
        let (t, clash) = (self.t, self.set.clash);
        let Some(w) = self.works.iter_mut().find(|w| w.id == work) else { return };
        let Some(a) = &mut w.asm else { return };
        a.check.busy = false;
        if a.check.turn != turn { a.check.want = true; return; }
        a.check.known = f.known;
        let was = a.orange();
        a.check.clash = clash;
        a.check.hits = if a.apart > 0.0 { vec![] } else { f.hits };
        a.check.gap = f.gap;
        if let Some((s, l)) = f.state { (a.check.state, a.check.ways) = (Some(s), l); }
        a.check.done = still && !a.check.want;
        if still { a.check.many = a.check.pieces().len() > MANY; }
        if a.orange() != was { w.paint_asm(t, false); }
    }
    /// Shows two parts that run into each other: both are picked and the view goes there.
    pub fn show_hit(&mut self, i: usize) {
        let (now, ms) = (self.clock, self.flight());
        let Some(w) = self.work_mut() else { return };
        let Some(a) = &mut w.asm else { return };
        let Some(h) = a.check.hits.get(i).copied() else { return };
        a.sel = vec![On::Comp(a.pieces[h.a].comp), On::Comp(a.pieces[h.b].comp)];
        let mut to = w.scene.cam;
        to.t = h.at;
        to.h = to.h.min((h.depth * 12.0).max(12.0));
        w.fly(to, now, ms);
        w.own_view = false;
        let t = self.t;
        if let Some(w) = self.work_mut() { w.paint_asm(t, false); }
        self.check_soon();
    }
    /// Switches the orange on or off, in every assembly and for the next time too. What was found stays in the list.
    pub fn colour_clashes(&mut self, on: bool) {
        self.set.clash = if on { Clash::On } else { Clash::Off };
        self.keep_settings();
        let (t, clash) = (self.t, self.set.clash);
        for w in &mut self.works { if let Some(a) = &mut w.asm { a.check.clash = clash; w.paint_asm(t, false); } }
        self.dirty = true;
    }
    /// Everything that runs into each other now is meant to. One step back takes it all back.
    pub fn allow_found(&mut self) {
        let Some(a) = self.asm() else { return };
        let l: BTreeSet<(CompId, CompId)> = a.check.hits.iter().map(|h| (a.pieces[h.a].comp, a.pieces[h.b].comp)).map(|(a, b)| (a.min(b), a.max(b))).collect();
        if l.is_empty() { return; }
        let n = l.len();
        self.allow_all(&l.into_iter().collect::<Vec<_>>());
        self.tell_done(&say!("One overlap is meant to be there|{n} overlaps are meant to be there", n = n));
    }
    pub fn allow_all(&mut self, l: &[(CompId, CompId)]) { self.asm_edit(|d| { d.meant.extend(l.iter().map(|(a, b)| (a.number().min(b.number()), a.number().max(b.number())))); Ok(()) }); }
    /// Says that two parts may overlap, such as a pin that is pressed into its hole.
    pub fn allow(&mut self, a: CompId, b: CompId) {
        let on = self.asm().is_some_and(|q| q.doc.meant.contains(&(a.number().min(b.number()), a.number().max(b.number()))));
        self.asm_edit(|d| { let p = (a.number().min(b.number()), a.number().max(b.number())); if on { d.meant.remove(&p); } else { d.meant.insert(p); } Ok(()) });
    }
}
