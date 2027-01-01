//! What can still move, in sentences. Pointing at one shows it on the drawing, a click holds it with the size or the
//! rule a person would choose. All of it is looked for on threads of their own, so the hand never waits.
use ecad_say::{Said, say};
use super::flat::{ahead, curve, mid};
use super::rules::{self, Rule};
use super::sizes::words;
use super::{Session, Thing};
use crate::app::App;
use app_doc::app_sketch::{Added, Axis, ConId, ConKind, Constraint, Entity, EntityId, Follow, Motion, Point2, PointId, Sketch, Span, Way, WaysJob};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

/// The numbers beside "Hold it here".
pub const HELD: [&str; 9] = [ecad_say::code("sk way 0"), ecad_say::code("sk way 1"), ecad_say::code("sk way 2"), ecad_say::code("sk way 3"), ecad_say::code("sk way 4"), ecad_say::code("sk way 5"), ecad_say::code("sk way 6"), ecad_say::code("sk way 7"), ecad_say::code("sk way 8")];

#[derive(Default)]
pub struct Ways {
    /// The state of the drawing this belongs to.
    rev: u64,
    /// None while they are still looked for.
    pub list: Option<Arc<Vec<Way>>>,
    /// What holds each of them, once that was tried out. None inside: nothing simple does.
    holds: Option<Arc<Vec<Option<ConKind>>>>,
    off: Arc<AtomicBool>,
    show: Option<Show>,
    /// How many still move while all of them are being held.
    left: Option<Arc<AtomicUsize>>,
}
struct Show { i: usize, follow: Follow, amp: f64, s: f64, since: f64, now: Option<Sketch>, ends: [Sketch; 2], /** It goes back to where it was: from how far, and since when. */ home: Option<(f64, f64)> }

impl Ways {
    pub fn posed(&self) -> Option<&Sketch> { self.show.as_ref()?.now.as_ref() }
    /// The way that is being shown, and how the drawing looks at both of its ends.
    pub fn shown(&self) -> Option<(usize, &Way, &[Sketch; 2])> { let s = self.show.as_ref().filter(|s| s.home.is_none())?; Some((s.i, self.list.as_ref()?.get(s.i)?, &s.ends)) }
    pub fn stop(&mut self) { self.show = None; }
    /// What holds a way. None while it is still tried out; then maybe nothing.
    pub fn hold(&self, i: usize) -> Option<Option<ConKind>> { self.holds.as_ref().map(|h| h.get(i).copied().flatten()) }
    pub fn held(&self, k: &str) -> Option<ConKind> { self.hold(HELD.iter().position(|h| *h == k)?)? }
    /// The size that the shown way would be held with, to be seen on the drawing.
    pub fn would(&self, sk: &Sketch) -> Option<Constraint> {
        let k = self.hold(self.show.as_ref().filter(|s| s.home.is_none())?.i)??;
        if !k.is_size() { return None; }
        let mut t = sk.clone();
        let id = t.add(k.value(sk.measure(&k)?)).ok()?.id();
        let mut c = t.constraint(id)?.clone();
        // it is not one of the drawing yet
        c.id = ConId::new(u32::MAX);
        Some(c)
    }
    pub fn left(&self) -> Option<usize> { self.left.as_ref().map(|l| l.load(Relaxed)) }
    /// One picture further. True while something moves.
    pub fn go_on(&mut self, _sk: &Sketch, now: f64, calm: bool) -> bool {
        let busy = self.left.is_some();
        let Some(w) = &mut self.show else { return busy };
        if let Some((from, since)) = w.home {
            let t = ((now - since) / 170.0).clamp(0.0, 1.0);
            if t >= 1.0 || calm { self.show = None; return true; }
            w.now = Some(w.follow.to(from * (1.0 - (1.0 - (1.0 - t).powi(3)))).0.clone());
            return true;
        }
        if calm { return busy; }
        let t = (now - w.since) / 1000.0;
        w.s = w.amp * (t * 2.7).sin() * (t / 0.35).min(1.0);
        w.now = Some(w.follow.to(w.s).0.clone());
        true
    }
}
impl Drop for Ways { fn drop(&mut self) { self.off.store(true, Relaxed); } }

pub fn icon(w: &Way) -> &'static str {
    match w.kind { Motion::Slide { dir } => if dir.y.abs() < 0.05 { "goside" } else if dir.x.abs() < 0.05 { "goup" } else { "goalong" }, Motion::Turn { .. } => "goturn", Motion::Grow { .. } | Motion::Size => "gosize", Motion::Other => "goany" }
}

/// Sizes and rules that could hold a way, the most natural one first.
pub fn holds_for(sk: &Sketch, w: &Way) -> Vec<ConKind> {
    let at = |p: PointId| sk.point(p).unwrap_or(Point2::ZERO);
    let ends = |e: EntityId| sk.entity(e).and_then(|e| e.ends());
    let goes = |p: PointId| w.pts.contains(&p);
    let way = |e: EntityId| ends(e).map_or(Point2::ZERO, |[a, b]| ahead(at(a), at(b)));
    let is_line = |e: EntityId| matches!(sk.entity(e), Some(Entity::Line { .. }));
    let near = |e: EntityId| match sk.entity(e) { Some(Entity::Line { a, b }) => mid(at(a), at(b)).dist(w.at), Some(o) => o.centre().map(at).or_else(|| sk.piece(e).map(|g| g.at(0.5).0)).map_or(f64::MAX, |c| c.dist(w.at)), None => f64::MAX };
    let mut real: Vec<EntityId> = w.ents.iter().copied().filter(|e| sk.drawn(*e).is_some_and(|d| !d.help && !matches!(d.what, Entity::Dot { .. }))).collect();
    real.sort_by(|a, b| near(*a).total_cmp(&near(*b)));
    let lines: Vec<EntityId> = sk.entities().iter().filter(|e| !e.help && e.what.is_line()).map(|e| e.id).collect();
    let rest = |e: EntityId| ends(e).is_some_and(|l| l.iter().all(|p| !goes(*p)));
    let round = |e: EntityId| rules::as_size(sk, e).filter(|_| !is_line(e));
    let mut out: Vec<ConKind> = vec![];
    match w.kind {
        Motion::Size | Motion::Grow { .. } => { out.extend(real.iter().filter_map(|e| round(*e))); out.extend(real.iter().filter(|e| is_line(**e)).map(|e| ConKind::Len(*e))); }
        Motion::Slide { dir } => {
            // edges that lie across the direction are what a person measures from
            let flat = |e: EntityId| dir.dot(way(e)).abs() < 1e-3;
            let along = if dir.y.abs() < 1e-3 { Some(Axis::X) } else if dir.x.abs() < 1e-3 { Some(Axis::Y) } else { None };
            let zero = |q: PointId| along.map(|x| ConKind::Dist { p: PointId::ORIGIN, q, along: Some(x) });
            let far = |p: Point2, not: Option<EntityId>| {
                let off = |e: EntityId| curve(sk, e).map_or(0.0, |g| g.foot(p).dist(p));
                let mut l: Vec<EntityId> = lines.iter().copied().filter(|e| Some(*e) != not && flat(*e) && rest(*e)).collect();
                l.sort_by(|a, b| off(*b).total_cmp(&off(*a)));
                l.truncate(2);
                l
            };
            if let Some(m) = real.first().copied().filter(|e| is_line(*e) && flat(*e)) && let Some([a, b]) = ends(m) {
                out.extend(far(mid(at(a), at(b)), Some(m)).into_iter().map(|e| ConKind::Apart(e, m)));
                out.extend(zero(a));
            }
            let centre = |e: EntityId| sk.entity(e).and_then(|e| e.centre());
            let c = real.first().and_then(|e| centre(*e)).or_else(|| real.iter().filter_map(|e| centre(*e)).find(|c| goes(*c))).or_else(|| w.pts.iter().copied().find(|p| sk.entities().iter().any(|e| match &e.what { Entity::Dot { p: q } => q == p, o => o.ends().is_some_and(|l| l.contains(p)) })));
            if let Some(c) = c {
                out.extend(far(at(c), None).into_iter().map(|e| ConKind::Gap(c, e)));
                out.extend(zero(c));
                if let Some(o) = sk.entities().iter().find_map(|e| if let Entity::Circle { c: o, .. } = e.what { Some(o).filter(|o| !goes(*o)) } else { None }) { out.push(ConKind::Dist { p: o, q: c, along: None }); }
            }
            out.extend(lines.iter().filter(|e| ends(**e).is_some_and(|[a, b]| goes(a) != goes(b))).map(|e| ConKind::Len(*e)));
        }
        _ => {}
    }
    if matches!(w.kind, Motion::Turn { .. } | Motion::Other) {
        for e in if real.is_empty() { lines.clone() } else { real.iter().copied().filter(|e| is_line(*e)).collect() } {
            let d = way(e);
            if d.y.abs() < 1e-4 { out.push(ConKind::Level(Span::Line(e))); } else if d.x.abs() < 1e-4 { out.push(ConKind::Upright(Span::Line(e))); } else {
                let mine = ends(e).unwrap_or([PointId::ORIGIN; 2]);
                if let Some(by) = lines.iter().find(|o| **o != e && rest(**o) && ends(**o).is_some_and(|l| l.iter().any(|p| mine.contains(p)))) { out.push(ConKind::Angle(*by, e)); }
                out.push(ConKind::Angle(EntityId::X, e));
            }
        }
    }
    if matches!(w.kind, Motion::Other) {
        out.extend(real.iter().filter_map(|e| rules::as_size(sk, *e)));
        for p in w.pts.iter().take(6) {
            for along in [Some(Axis::X), Some(Axis::Y), None] { if along.is_some() || at(*p).norm() > 1e-6 { out.push(ConKind::Dist { p: PointId::ORIGIN, q: *p, along }); } }
        }
    }
    out.truncate(26);
    out
}
/// The first that takes away exactly this way and leaves nothing of it loose, else the first that takes away one at all.
fn hold_of(sk: &Sketch, w: &Way, free: usize, off: &AtomicBool) -> Option<ConKind> {
    let mut next = None;
    for k in holds_for(sk, w) {
        if off.load(Relaxed) { return None; }
        let mut t = sk.clone();
        if !matches!(t.add(k), Ok(Added::Holds { .. })) { continue; }
        let st = t.state();
        if st.free + 1 != free { continue; }
        if !w.ents.iter().any(|e| st.loose.contains(e)) { return Some(k); }
        next = next.or(Some(k));
    }
    next
}
/// Every way that stands in the list is tried out for itself, on as many cores as there are. In a large drawing the others would take a
/// hundred times as long, and nobody sees them.
fn all_holds(sk: &Sketch, l: &[Way], free: usize, off: &AtomicBool) -> Vec<Option<ConKind>> {
    let l = &l[..l.len().min(HELD.len())];
    let n = std::thread::available_parallelism().map_or(2, |n| n.get()).min(l.len()).max(1);
    let next = AtomicUsize::new(0);
    let mut out = vec![None; l.len()];
    std::thread::scope(|s| {
        let jobs: Vec<_> = (0..n).map(|_| s.spawn(|| { let mut mine = vec![]; loop { let i = next.fetch_add(1, Relaxed); let Some(w) = l.get(i) else { return mine }; mine.push((i, hold_of(sk, w, free, off))); } })).collect();
        for j in jobs { for (i, k) in j.join().unwrap_or_default() { out[i] = k; } }
    });
    out
}
fn look(sk: &Sketch, off: &AtomicBool) -> Option<Vec<Way>> { let mut job = WaysJob::new(sk); while job.step(Duration::from_millis(4)) < 1.0 { if off.load(Relaxed) { return None; } } Some(job.finish()) }

/// Adds one way after the other what holds it, until nothing moves or nothing helps any more.
pub fn hold_all(from: &Sketch, first: &[Way], known: &[Option<ConKind>], left: &AtomicUsize, off: &AtomicBool) -> (Sketch, Vec<ConId>, usize) {
    let (mut t, mut ids) = (from.clone(), vec![]);
    let mut free = t.state().free;
    let mut list: Vec<(Way, Option<ConKind>)> = first.iter().cloned().zip(known.iter().copied().chain(std::iter::repeat(None))).collect();
    while free > 0 && !off.load(Relaxed) {
        let before = free;
        for (w, k) in &list {
            for k in k.map_or_else(|| holds_for(&t, w), |k| vec![k]) {
                if off.load(Relaxed) { break; }
                let mut u = t.clone();
                let Ok(Added::Holds { id, .. }) = tidy(&mut u, k) else { continue };
                let n = u.state().free;
                if n < free { (t, free) = (u, n); ids.push(id); left.store(n, Relaxed); break; }
            }
            if free == 0 { break; }
        }
        if free == before { break; }
        list = look(&t, off).unwrap_or_default().into_iter().map(|w| (w, None)).collect();
    }
    (t, ids, free)
}
/// Adds a size with a tidy number if the drawing can take it, else with what it measures.
fn tidy(t: &mut Sketch, k: ConKind) -> Result<Added, app_doc::app_sketch::Refusal> {
    let v = if k.is_size() { t.measure(&k).map(|v| (v * 100.0).round() / 100.0).filter(|v| *v > 0.0) } else { None };
    if let Some(v) = v && let Ok(a) = t.add(k.value(v)) { return Ok(a); }
    t.add(k)
}

impl App {
    /// Starts to look for what can still move, when the drawing has come to rest and nobody has done it yet.
    pub fn look_for_ways(&mut self) {
        let sliding = self.live.as_ref().is_some_and(|l| l.moving);
        let typing = self.typing.as_ref().is_some_and(|t| matches!(t.n, crate::num::N::Own(k) if k.starts_with("sk way")));
        let Some(s) = self.session_mut() else { return };
        if s.ways.rev == s.rev || s.holding() || sliding || typing || s.tool.is_some() { return; }
        let (rev, sk, free) = (s.rev, s.sk.clone(), s.know.state.free);
        // the one before goes away and stops its threads
        s.ways = Ways::default();
        s.ways.rev = rev;
        if free == 0 || s.empty() { s.ways.list = Some(Arc::new(vec![])); return; }
        let off = s.ways.off.clone();
        self.worker.later(move |_| {
            let l = look(&sk, &off).map(Arc::new);
            move |a: &mut App| {
                let Some(l) = l else { return };
                let Some(s) = a.session_mut().filter(|s| s.ways.rev == rev) else { return };
                s.ways.list = Some(l.clone());
                a.worker.later(move |_| { let h = Arc::new(all_holds(&sk, &l, free, &off)); move |a: &mut App| if let Some(s) = a.session_mut().filter(|s| s.ways.rev == rev) { s.ways.holds = Some(h); } });
            }
        });
    }
    /// Shows a way by gently moving along it. With calm motion only its two ends show.
    pub fn show_way(&mut self, i: Option<usize>) {
        let (now, calm) = (self.clock, self.calm());
        let Some(s) = self.session_mut() else { return };
        s.pose(i, now, calm);
        self.dirty = true;
    }
    pub fn hold_way(&mut self, i: usize) {
        let Some(s) = self.session() else { return };
        let Some(Some(k)) = s.ways.hold(i) else { self.tell(say!("Pull it where it belongs, or give it a size with D"), None); return };
        let mut t = s.sk.clone();
        let id = match tidy(&mut t, k) { Ok(a) => a.id(), Err(r) => { self.tell(&r.why, None); return; } };
        self.keep_would();
        if let Some(s) = self.session_mut() { s.sel.clear(); }
        self.commit(t, true);
        self.show_fresh(vec![id]);
        let until = self.clock + 1600.0;
        let Some(s) = self.session_mut() else { return };
        let Some(c) = s.con(id).cloned() else { return };
        let n = &s.know.names;
        let text = if k.is_size() { say!("{} is held at {}", rules::long_name(&s.sk, n, &c), words(&c.kind, c.value)) } else {
            let who = k.entities().next().map(|e| rules::thing(n, e)).or_else(|| k.points().next().map(|p| rules::spot(n, p))).unwrap_or_default();
            say!("{who} stays {}", Rule::of(&k).map_or(Said::default(), |r| r.name().inside()))
        };
        if k.is_size() { s.hot = Some(Thing::Con(id)); s.flash = Some(until); }
        self.tell(&text, Self::undo_act());
    }
    /// The size that will come next stands where the shown way has put it already.
    pub fn keep_would(&mut self) { if let Some(s) = self.session_mut() { s.places.next = s.places.would.clone(); } }
    pub fn hold_all_ways(&mut self) {
        self.show_way(None);
        let Some(s) = self.session_mut() else { return };
        let (Some(l), None) = (s.ways.list.clone(), &s.ways.left) else { return };
        let (rev, sk, known, off, left) = (s.rev, s.sk.clone(), s.ways.holds.clone(), s.ways.off.clone(), Arc::new(AtomicUsize::new(s.know.state.free)));
        s.ways.left = Some(left.clone());
        self.worker.later(move |_| {
            let (t, ids, free) = hold_all(&sk, &l, known.as_ref().map_or(&[], |k| &k[..]), &left, &off);
            move |a: &mut App| {
                let Some(s) = a.session_mut().filter(|s| s.rev == rev) else { return };
                s.ways.left = None;
                if ids.is_empty() { a.tell(say!("Pull them where they belong, or give them a size with D"), None); return; }
                s.sel.clear();
                let n = ids.len();
                a.commit(t, true);
                a.show_fresh(ids);
                a.tell(if n > 1 { say!("{n} dimensions and constraints added.") } else { say!("1 size added.") }.then(if free > 0 { say!("{free} can still move.") } else { say!("Everything stays where it is.") }, " "), App::undo_act());
            }
        });
    }
}
impl Session {
    fn pose(&mut self, i: Option<usize>, now: f64, calm: bool) {
        let Some(i) = i else {
            let still = self.ways.show.as_ref().is_some_and(|w| w.s == 0.0);
            if calm || still { self.ways.show = None; } else if let Some(w) = &mut self.ways.show && w.home.is_none() { w.home = Some((w.s, now)); }
            return;
        };
        if self.ways.show.as_ref().is_some_and(|w| w.i == i && w.home.is_none()) || self.ways.rev != self.rev { return; }
        let Some(w) = self.ways.list.as_ref().and_then(|l| l.get(i)).cloned() else { return };
        let mut follow = Follow::new(&self.sk, &w);
        let ends = [follow.to(w.amp).0.clone(), follow.to(-w.amp).0.clone()];
        follow.to(0.0);
        self.ways.show = Some(Show { i, follow, amp: w.amp, s: 0.0, since: now, now: None, ends, home: None });
    }
}
