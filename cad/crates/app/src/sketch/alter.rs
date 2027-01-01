//! Tools that change what is there. Each tries it out on a copy, which stays on the screen until the next click, Enter
//! or another tool keeps it. Esc drops it. A size that comes with it waits for its number.
use ecad_say::{Said, say};
use super::draw::{Habits, evenly, fine, leave};
use super::flat::{Flat, ahead, curve, is_dot, is_line, near_on};
use super::hand::{Look4, hit};
use super::rules::{self, Rule};
use super::sizes::{self, is_angle, is_size, words};
use super::{Thing, Tone};
use crate::app::App;
use crate::kit::fmt;
use app_doc::app_sketch::{Added, Axis, Bevel, ConId, ConKind, Entity, EntityId, Other, Point2, PointId, Refusal, Sketch};
use app_doc::steps::Put;
use app_ui::geom::Pt;

pub struct Changer { pub job: Job, /** The size that waits for its number. */ pub got: Option<ConId>, /** It has ended itself. */ over: bool }
pub enum Job { Round(Round), Trim(Trim), Offset(Offset), Mirror(Mirror), Size(Measure), Edges(super::edges::Edges), Bring(super::bring::Bring), Write(super::text::Write), Reach(super::reach::Reach), Halve(super::reach::Halve), Move(super::moving::Moving), Repeat(super::many::Choose), Aim(super::many::Aim), /** A rule first, then the things it is for. */ Ask(Rule) }

#[derive(Default)]
pub struct Round { /** Straight across: a chamfer. */ pub flat: bool, /** The first number belongs to the second line. */ flip: bool, all: Vec<Corner>, hot: Option<PointId>, hold: Option<Corner>, /** All others rounded in one go are equal to this one. */ lead: Vec<EntityId>, r: f64, tight: Option<f64>, res: Option<Result<Cut, Said>> }
/// Two lines or arcs that meet, and not smoothly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner { pub p: PointId, pub l: [EntityId; 2] }
struct Cut { arcs: Vec<EntityId>, con: Option<ConId> }
#[derive(Default)]
pub struct Trim { /** What would go. */ pub piece: Vec<Point2>, /** What this stroke has cut already. */ pub gone: Vec<Vec<Point2>>, work: bool, last: Option<Pt>, n: usize, why: Option<Said>, /** What was left in two parts, with the number of the second. */ two: Vec<[EntityId; 2]> }
#[derive(Default)]
pub struct Offset { side: Option<(EntityId, bool)>, row: Vec<EntityId>, go: bool, pre: Option<EntityId>, d: f64, res: Option<Result<Option<ConId>, Said>> }
#[derive(Default)]
pub struct Mirror { /** All is picked, now the line. */ ready: bool, line: Option<EntityId> }
#[derive(Default)]
pub struct Measure { list: Vec<Thing>, want: Option<ConKind>, /** Its place was clicked. */ placed: bool, own: bool, /** A size that was there already is open. */ old: Option<ConId> }

type Spot = (i64, i64);
fn spot(p: Point2) -> Spot { ((p.x * 1e4).round() as i64, (p.y * 1e4).round() as i64) }
/// The corners of a drawing that can be rounded.
pub fn corners(sk: &Sketch) -> Vec<Corner> {
    let mut m: Vec<(Spot, PointId, Vec<EntityId>)> = vec![];
    for e in sk.entities().iter().filter(|e| !e.help) {
        for p in e.what.ends().into_iter().flatten() {
            let Some(k) = sk.point(p).map(spot) else { continue };
            if let Some(q) = m.iter_mut().find(|q| q.0 == k) { q.2.push(e.id); } else { m.push((k, p, vec![e.id])); }
        }
    }
    let smooth = |a: EntityId, b: EntityId| sk.constraints().iter().any(|c| matches!(c.kind, ConKind::Tangent(x, y) | ConKind::Curvature(x, y) if x == a && y == b || x == b && y == a));
    m.into_iter().filter_map(|(_, p, l)| if let [a, b] = l[..] && a != b && !smooth(a, b) { Some(Corner { p, l: [a, b] }) } else { None }).collect()
}
/// The largest round number that is not more than this.
pub fn nice(v: f64) -> f64 { let s = if v > 20.0 { 1.0 } else if v > 4.0 { 0.5 } else if v > 1.0 { 0.1 } else { 0.01 }; ((v / s + 1e-6).floor() * s * 1e4).round() / 1e4 }
/// How far from a corner a round of radius 1 stays, or a chamfer of size 1, for lines that leave it in these directions.
fn depth(sk: &Sketch, c: &Corner, flat: bool) -> Option<f64> {
    let at = spot(sk.point(c.p)?);
    let out = |e: EntityId| { let p = sk.entity(e)?.ends()?.into_iter().find(|p| sk.point(*p).map(spot) == Some(at))?; leave(sk, e, p) };
    let half = out(c.l[0])?.dot(out(c.l[1])?).clamp(-0.999, 0.999).acos() / 2.0;
    if flat { return Some(half.cos().max(0.02)); }
    let s = half.sin();
    Some((1.0 - s).max(0.02) / s)
}
/// All lines that run on from this one without a fork.
pub fn run_of(sk: &Sketch, id: EntityId) -> Vec<EntityId> {
    let Some(e) = sk.drawn(id) else { return vec![] };
    if e.what.ends().is_none() { return vec![id]; }
    let ends = |w: &Entity| w.ends().into_iter().flatten().filter_map(|p| sk.point(p).map(spot)).collect::<Vec<_>>();
    let all: Vec<(EntityId, Vec<Spot>)> = sk.entities().iter().filter(|o| o.help == e.help && o.what.ends().is_some()).map(|o| (o.id, ends(&o.what))).collect();
    let (mut out, mut i) = (vec![id], 0);
    while let Some(now) = out.get(i).copied() {
        for k in all.iter().find(|o| o.0 == now).map(|o| o.1.clone()).unwrap_or_default() {
            let n: Vec<EntityId> = all.iter().filter(|o| o.1.contains(&k)).map(|o| o.0).collect();
            if n.len() == 2 { for o in n { if !out.contains(&o) { out.push(o); } } }
        }
        i += 1;
    }
    out
}
/// The helper lines along both half axes of an ellipse. They carry its sizes.
pub fn half_axes(sk: &Sketch, id: EntityId) -> Option<[EntityId; 2]> {
    let Entity::Ellipse { c, a, b, .. } = sk.entity(id)? else { return None };
    let line = |p: PointId| sk.entities().iter().find(|e| e.what == Entity::Line { a: c, b: p }).map(|e| e.id);
    Some([line(a)?, line(b)?])
}
/// What size goes with these things. For two points it depends on where the pointer is: beside them, above them, or between.
pub fn size_for(sk: &Sketch, l: &[Thing], at: Option<Point2>, u: f64) -> Option<ConKind> {
    let e: Vec<EntityId> = l.iter().filter_map(Thing::ent).filter(|e| !is_dot(sk, *e)).collect();
    let p: Vec<PointId> = l.iter().filter_map(|q| if let Thing::Point(p) = q { Some(*p) } else { None }).collect();
    if l.is_empty() || l.len() > 2 || e.len() + p.len() != l.len() { return None; }
    let two = |a: PointId, b: PointId| -> Option<ConKind> {
        if a == b { return None; }
        let (x, y, k) = (sk.point(a)?, sk.point(b)?, ConKind::Dist { p: a, q: b, along: None });
        let (Some(at), true) = (at, (x.x - y.x).abs() > 1e-6 && (x.y - y.y).abs() > 1e-6) else { return Some(k) };
        let out = |v: f64, a: f64, b: f64| v < a.min(b) - 3.0 * u || v > a.max(b) + 3.0 * u;
        Some(match (out(at.x, x.x, y.x), out(at.y, x.y, y.y)) { (false, true) => ConKind::Dist { p: a, q: b, along: Some(Axis::X) }, (true, false) => ConKind::Dist { p: a, q: b, along: Some(Axis::Y) }, _ => k })
    };
    let centre = |e: EntityId| sk.entity(e)?.centre();
    let round = |e: EntityId| sk.entity(e).is_some_and(|e| e.is_round());
    let own = |p: PointId, e: EntityId| sk.entity(e).is_some_and(|e| e.points().any(|q| q == p));
    let flat = |a: EntityId, b: EntityId| { let (Some(u), Some(v)) = (curve(sk, a), curve(sk, b)) else { return false }; ahead(u.start(), u.end()).cross(ahead(v.start(), v.end())).abs() < 2e-4 };
    match (&p[..], &e[..]) {
        ([], [a]) => if a.axis().is_some() { None } else if let Some(l) = half_axes(sk, *a) {
            // the half axis that the pointer is nearer to
            let across = at.is_some_and(|at| { let off = |e: EntityId| curve(sk, e).map_or(0.0, |g| (at - g.start()).dot(ahead(g.start(), g.end())).abs()); off(l[1]) > off(l[0]) });
            Some(ConKind::Len(l[usize::from(across)]))
        } else { rules::as_size(sk, *a) },
        ([a], [b]) if sk.entity(*b).is_some_and(|e| e.is_curve()) => if own(*a, *b) { None } else { Some(ConKind::Gap(*a, *b)) },
        ([a, b], []) => two(*a, *b),
        ([a], [b]) => if is_line(sk, *b) { Some(ConKind::Gap(*a, *b)) } else { two(*a, centre(*b)?) },
        ([], [a, b]) if sk.beside_each_other(*a, *b).is_some() => Some(ConKind::Apart(*a, *b)),
        ([], [a, b]) => match (is_line(sk, *a), is_line(sk, *b)) {
            (true, true) => {
                if a.axis().is_some() && b.axis().is_some() { return None; }
                let f = flat(*a, *b);
                let (a, b) = if f && a.axis().is_some() { (*b, *a) } else { (*a, *b) };
                Some(if f { ConKind::Apart(a, b) } else { ConKind::Angle(a, b) })
            }
            (true, false) => Some(ConKind::Gap(centre(*b)?, *a)),
            (false, true) => Some(ConKind::Gap(centre(*a)?, *b)),
            (false, false) => { let (x, y) = (centre(*a)?, centre(*b)?); if sk.point(x)?.dist(sk.point(y)?) < 1e-6 { (round(*a) && round(*b)).then_some(ConKind::Apart(*a, *b)) } else { two(x, y) } }
        },
        _ => None,
    }
}

impl App {
    /// The tool steps out of the sketch while it works, so that it can use everything else.
    pub fn with_changer<R>(&mut self, f: impl FnOnce(&mut Changer, &mut App) -> R) -> Option<R> {
        use super::Tool;
        let s = self.session_mut()?;
        let mut c = match s.tool.take() { Some(Tool::Alter(c)) => c, o => { s.tool = o; return None } };
        let r = f(&mut c, self);
        if !c.over && let Some(s) = self.session_mut() && s.tool.is_none() { s.tool = Some(Tool::Alter(c)); }
        self.dirty = true;
        Some(r)
    }
    /// Tries something on a copy of what the document has, and shows what comes of it.
    fn trial<R>(&mut self, f: impl FnOnce(&mut Sketch) -> Result<R, Refusal>) -> Result<R, Refusal> {
        let Some(s) = self.session_mut() else { return Err(Refusal::default()) };
        let mut t = s.base().clone();
        let r = f(&mut t);
        if r.is_err() { t = s.base().clone(); }
        if s.sk != t { s.show(t); }
        r
    }
    /// Back to what the document has.
    pub fn untry(&mut self) { if let Some(s) = self.session_mut() { s.puts = s.doc_puts().to_vec(); if s.sk != *s.base() { let b = s.base().clone(); s.show(b); } } }
    /// What was tried becomes part of the document.
    fn keep_trial(&mut self) {
        let Some(s) = self.session() else { return };
        if s.sk == *s.base() { return; }
        let new: Vec<ConId> = s.sk.constraints().iter().map(|c| c.id).filter(|id| s.base().constraint(*id).is_none()).collect();
        let sk = s.sk.clone();
        self.commit(sk, true);
        self.show_fresh(new);
    }
    /// What stands in the open field of a size: nothing while it is as it was. None if it is not open.
    fn typed_in(&self, id: ConId) -> Option<String> { let t = self.typing.as_ref().filter(|t| self.sk_num(&t.n) == Some(id))?; Some(if t.now.trim() == t.old.trim() { String::new() } else { t.now.clone() }) }
    fn open_size(&mut self, id: ConId, text: Option<String>) { let n = self.size_n(id); let k = crate::num::place("sketch", &n); self.type_into(n, k, text.filter(|t| !t.is_empty())); }
}


fn hush(a: &mut App) { if let Some(s) = a.session_mut() { s.word = None; } }

impl Round {
    fn size(&self, h: &Habits) -> f64 { if self.flat { h.slant.far } else { h.radius } }
    fn words(&self, r: f64) -> Said { Said::measure(if self.flat { fmt(r, 3) } else { format!("R{}", fmt(r, 3)) }) }
    /// Which of both lines the pointer is at.
    fn side(&self, sk: &Sketch, at: Point2, c: &Corner) -> bool { self.flat && { let far = |e: EntityId| curve(sk, e).map_or(f64::MAX, |g| g.distance(at)); far(c.l[1]) < far(c.l[0]) } }
    /// A chamfer. One of the same size as the last one is kept equal to it.
    fn cut(&self, t: &mut Sketch, c: Corner, how: Bevel) -> Result<Cut, Refusal> {
        let made = t.bevel(&[c.p], how)?;
        let legs: Vec<EntityId> = made.help.iter().rev().take(2).rev().copied().collect();
        let len = |e: EntityId| t.piece(e).map(|g| g.length());
        if self.lead.len() == 2 && self.lead.iter().zip(&legs).all(|(a, b)| len(*a).zip(len(*b)).is_some_and(|(a, b)| (a - b).abs() < 1e-6)) {
            let mut q = t.clone();
            let sizes: Vec<ConId> = made.cons.iter().copied().filter(|k| q.constraint(*k).is_some_and(|k| k.kind.is_size())).collect();
            q.remove(&[], &sizes);
            let n = if how.other == Other::Same { 1 } else { 2 };
            if self.lead.iter().zip(&legs).take(n).all(|(a, b)| matches!(q.add(ConKind::Equal(*a, *b)), Ok(Added::Holds { .. }))) { *t = q; return Ok(Cut { arcs: legs, con: None }); }
        }
        Ok(Cut { arcs: legs, con: made.size })
    }
    fn near(&self, sk: &Sketch, f: &Flat, p: Pt) -> Option<Corner> { self.all.iter().filter_map(|c| Some((*c, (f.px(sk.point(c.p)?) - p).len()))).filter(|c| c.1 < 32.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|c| c.0) }
    fn make(&mut self, a: &mut App, c: Corner, r: f64) {
        let (lead, mut tight, slant, flip) = (self.lead.first().copied(), None, a.habits.slant.clone(), self.flip);
        let res = a.trial(|t| {
            let mut r = r;
            if self.flat {
                return match self.cut(t, c, slant.how(r, flip)) { Err(e) if e.most.is_some_and(|m| nice(m) > 0.0) => { r = nice(e.most.unwrap_or(r)); tight = Some(r); self.cut(t, c, slant.how(r, flip)) } o => o };
            }
            let made = match t.fillet(&[c.p], r) { Err(e) if e.most.is_some_and(|m| nice(m) > 0.0) => { r = nice(e.most.unwrap_or(r)); tight = Some(r); t.fillet(&[c.p], r)? } o => o? };
            let Some(arc) = made.ents.first().copied() else { return Err(Refusal { why: say!("There is no corner to fillet here").into(), ..Default::default() }) };
            if let (Some(l), Some(k)) = (lead, made.size) && matches!(t.entity(l), Some(Entity::Arc { .. })) && t.radius(l).is_some_and(|x| (x - r).abs() < 1e-6) {
                let mut q = t.clone();
                q.remove(&[], &[k]);
                if matches!(q.add(ConKind::Equal(l, arc)), Ok(Added::Holds { .. })) { *t = q; return Ok(Cut { arcs: vec![arc], con: None }); }
            }
            Ok(Cut { arcs: vec![arc], con: made.size })
        });
        (self.r, self.tight) = (r, tight);
        self.res = Some(res.map_err(|e| e.why));
        let (words, most) = (self.words(r), tight.map(|m| self.words(m)));
        let Some(s) = a.session_mut() else { return };
        match (&self.res, most) { (Some(Err(why)), _) => s.say(why.clone(), Tone::Bad), (_, Some(m)) => s.say(say!("Room for {m} at most"), Tone::Warn), _ => s.say(words, Tone::Plain) }
    }
    /// True if the round has its own radius, which waits for its number.
    fn done(&mut self, a: &mut App) -> Option<Option<ConId>> {
        self.hold = None;
        match self.res.take() {
            Some(Ok(cut)) => {
                let v = self.tight.unwrap_or(self.r);
                if self.flat { a.habits.slant.far = v; } else { a.habits.radius = v; }
                if self.lead.is_empty() || cut.con.is_some() { self.lead = cut.arcs; }
                hush(a);
                Some(cut.con)
            }
            Some(Err(why)) => { a.tell(&why, None); None }
            None => { a.tell(say!("Click a corner"), None); None }
        }
    }
}
impl Offset {
    fn make(&mut self, a: &mut App, at: Point2, d: f64) {
        let row = self.row.clone();
        let res = a.trial(|t| t.offset(&row, d, Some(at)).map(|m| m.size)).map_err(|e| e.why);
        let Some(s) = a.session_mut() else { return };
        match &res { Err(why) => s.say(why.clone(), Tone::Bad), Ok(_) => s.say(say!("{} away", fmt(d, 3)), Tone::Plain) }
        (self.d, self.res) = (d, Some(res));
    }
}
impl Measure {
    /// Whether the pointer is at what is measured. There the size finds its own place.
    fn on_it(&self, sk: &Sketch, f: &Flat, p: Pt) -> bool {
        let at = f.mm(p);
        self.list.iter().any(|q| { let d = match q { Thing::Point(p) => sk.point(*p).map(|q| q.dist(at)), Thing::Ent(e) => curve(sk, *e).map(|g| if e.axis().is_some() { g.foot(at) } else { near_on(&g, at) }.dist(at)), _ => None }; d.is_some_and(|d| d < 14.0 * f.u) })
    }
    fn put(&mut self, a: &mut App, id: ConId, p: Pt) {
        let Some(f) = a.flat() else { return };
        let Some(s) = a.session_mut() else { return };
        if self.on_it(&s.sk, &f, p) { if std::mem::take(&mut self.own) { s.puts.retain(|q| q.size != id.number()); } return; }
        let Some(n) = s.con(id).and_then(|c| sizes::placed(c, &s.sk, &s.put_of(id), f.mm(p), &f)) else { return };
        self.own = true;
        s.puts.retain(|q| q.size != n.size);
        s.puts.push(Put { size: id.number(), ..n });
    }
    /// Tries the size that goes with what was clicked. `fresh` right after a click, not while the pointer only moves.
    fn make(&mut self, a: &mut App, got: &mut Option<ConId>, p: Option<Pt>, fresh: bool) -> bool {
        let Some(f) = a.flat() else { return false };
        let Some(s) = a.session() else { return false };
        self.want = size_for(&s.sk, &self.list, p.map(|p| f.mm(p)), f.u);
        let Some(w) = self.want else { return false };
        // there is one already: that one opens
        if fresh && let Some(old) = rules::there(s.base(), &w).filter(|c| is_size(c)).map(|c| c.id) {
            *got = None;
            a.untry();
            if self.list.len() > 1 { self.list.clear(); }
            self.old = Some(old);
            a.open_size(old, None);
            return true;
        }
        let r = a.trial(|t| {
            let q = t.add(w)?;
            if let Added::Holds { id, .. } = q {
                // a round number, if the drawing can take it
                let v = t.constraint(id).map_or(0.0, |c| c.value);
                let k = if is_angle(&w) { 10.0 } else { 100.0 };
                let z = (v * k).round() / k;
                if z > 0.0 && z != v { let mut u = t.clone(); if u.set(id, z).is_ok() { *t = u; } }
            }
            Ok(q)
        });
        match r {
            Err(e) => { a.tell(&e.why, None); self.list.clear(); *got = None; return false; }
            Ok(q) => {
                *got = Some(q.id());
                if fresh && matches!(q, Added::Follows { .. }) { let by = a.session().map_or(Said::default(), |s| s.why_follows(q.id())); a.tell(&say!("It follows from {by} already, so it only measures"), None); }
                if let Some(p) = p { self.put(a, q.id(), p); }
            }
        }
        true
    }
}

impl Changer {
    pub fn new(job: Job) -> Self { Self { job, got: None, over: false } }
    pub fn round(a: &App, flat: bool) -> Self { let mut r = Round { flat, ..Default::default() }; r.r = r.size(&a.habits); if let Some(s) = a.session() { r.all = corners(s.base()); } Self::new(Job::Round(r)) }
    pub fn id(&self) -> &'static str { match self.job { Job::Round(ref r) => if r.flat { "chamfer" } else { "round" }, Job::Reach(_) => "extend", Job::Halve(_) => "split", Job::Trim(_) => "trim", Job::Offset(_) => "offset", Job::Mirror(_) => "mirror", Job::Size(_) => "size", Job::Edges(_) => "edges", Job::Bring(_) => "bring", Job::Write(_) => "text", Job::Move(_) => "move", Job::Repeat(_) | Job::Aim(_) => "repeat", Job::Ask(_) => "rule" } }
    pub fn picks(&self) -> bool { matches!(self.job, Job::Mirror(_) | Job::Ask(_)) }
    pub fn rule(&self) -> Option<Rule> { if let Job::Ask(r) = self.job { Some(r) } else { None } }
    /// The document changed underneath, so what was tried is worth nothing any more.
    /// The size that still hangs at the pointer, until a click puts it somewhere.
    /// Something was tried out that is not kept yet.
    pub fn waits(&self) -> bool { self.got.is_some() || matches!(&self.job, Job::Move(m) if m.pending()) }
    pub fn floats(&self) -> bool { self.got.is_some() && matches!(&self.job, Job::Size(m) if !m.placed) }
    pub fn drop_trial(&mut self) { self.got = None; self.reset(); }
    fn reset(&mut self) {
        match &mut self.job { Job::Round(r) => (r.hot, r.hold, r.res) = (None, None, None), Job::Trim(t) => *t = Trim::default(), Job::Offset(o) => { (o.side, o.go, o.res) = (None, false, None); o.row.clear(); } Job::Size(m) => *m = Measure::default(), _ => {} }
    }
    /// It begins with what is picked already.
    pub fn begin(&mut self, a: &mut App, picked: &[Thing]) {
        if let Job::Bring(b) = &mut self.job { b.begin(a); return; }
        if let Job::Move(m) = &mut self.job { m.begin(a); return; }
        if let Job::Repeat(_) = &self.job { self.over = a.repeat_picked(); return; }
        let Some(s) = a.session() else { return };
        match &mut self.job {
            Job::Round(r) => if let [Thing::Point(p)] = picked {
                let at = s.sk.point(*p).map(spot);
                if let Some(c) = r.all.iter().find(|c| s.sk.point(c.p).map(spot) == at).copied() { let v = r.size(&a.habits); r.make(a, c, v); let k = r.done(a); self.wait(a, k); }
            },
            Job::Offset(o) => o.pre = if let [Thing::Ent(e)] = picked && e.axis().is_none() { Some(*e) } else { None },
            Job::Mirror(m) => m.ready = picked.iter().any(|q| q.ent().is_some_and(|e| e.axis().is_none())),
            Job::Size(m) => if size_for(&s.sk, picked, None, 1.0).is_some() { m.list = picked.to_vec(); if m.make(a, &mut self.got, None, true) && let Some(id) = self.got { a.open_size(id, None); } },
            _ => {}
        }
    }
    /// Keeps at once what has no number, and opens the number of what has one.
    fn wait(&mut self, a: &mut App, k: Option<Option<ConId>>) { match k { Some(Some(id)) => { self.got = Some(id); a.open_size(id, None); } Some(None) => { a.keep_trial(); self.kept(a); } None => {} } }

    /// Keeps what is tried out, if something waits for a number, and drops it if it was only shown.
    pub fn keep(&mut self, a: &mut App) {
        if let Job::Move(m) = &mut self.job { m.keep(a); return; }
        if self.got.take().is_some() { a.typing = None; a.keep_trial(); } else { a.untry(); }
        self.kept(a);
    }
    pub fn kept(&mut self, a: &mut App) {
        if let Job::Move(m) = &mut self.job { m.kept(a); return; }
        self.reset();
        let Some(s) = a.session_mut() else { return };
        match &mut self.job { Job::Round(r) => r.all = corners(s.base()), Job::Size(_) => s.sel.clear(), _ => {} }
    }
    /// Esc: what waits is dropped. False if nothing waits.
    pub fn escape(&mut self, a: &mut App) -> bool {
        if self.got.take().is_some() { a.typing = None; a.untry(); self.kept(a); return true; }
        match &mut self.job {
            Job::Bring(b) => b.escape(a),
            Job::Move(m) => m.escape(a),
            Job::Reach(q) => q.drop(),
            Job::Trim(t) if t.work => { *t = Trim::default(); a.untry(); true }
            Job::Mirror(m) if m.ready && a.session().is_some_and(|s| !mirrored(s.sel.as_slice()).is_empty()) => { m.ready = false; if let Some(s) = a.session_mut() { s.ghost = None; } true }
            _ => false,
        }
    }
    /// Enter: keeps what waits, or goes on to the next question. False if there is nothing to keep.
    pub fn enter(&mut self, a: &mut App) -> bool {
        if self.got.is_some() { self.keep(a); return true; }
        if let Job::Bring(b) = &mut self.job { self.over = b.enter(a); return true; }
        if let Job::Repeat(_) = &self.job { self.over = a.repeat_picked(); if !self.over { a.tell(say!("Pick what should be repeated first"), None); } return true; }
        if let Job::Move(m) = &mut self.job && a.session().is_some_and(|s| !s.sel.is_empty()) { if m.pending() { self.over = m.keep(a); } else { a.tell(say!("Pull it, or type how far it should go"), None); } return true; }
        if let Job::Mirror(m) = &mut self.job { if a.session().is_none_or(|s| mirrored(&s.sel).is_empty()) { a.tell(say!("Pick what should be mirrored first"), None); } else { m.ready = true; } return true; }
        false
    }
    /// The pointer has left the stage.
    pub fn away(&mut self, a: &mut App) {
        if self.got.is_some() { return; }
        match &mut self.job {
            Job::Round(r) => { r.hot = None; a.untry(); } Job::Offset(o) => { o.side = None; a.untry(); }
            Job::Trim(t) => t.piece.clear(),
            Job::Edges(e) => e.hot.clear(),
            Job::Write(w) => w.away(),
            Job::Reach(q) => q.away(a),
            Job::Halve(q) => q.away(a),
            Job::Move(m) => m.away(a),
            Job::Mirror(m) => { m.line = None; if let Some(s) = a.session_mut() { s.ghost = None; } }
            _ => {}
        }
    }
    /// The number that waits was changed.
    pub fn changed(&self, h: &mut Habits, v: f64) { match self.job { Job::Round(ref r) => if r.flat { h.slant.far = v; } else { h.radius = v; }, Job::Offset(_) => h.apart = v, _ => {} } }

    // ---- the pointer ----
    pub fn moved(&mut self, a: &mut App, p: Pt) {
        let Some(f) = a.flat() else { return };
        let got = self.got;
        match &mut self.job {
            Job::Round(r) => {
                if got.is_some() { return; }
                let c = a.session().and_then(|s| r.near(s.base(), &f, p));
                let flip = a.session().zip(c).is_some_and(|(s, c)| r.side(s.base(), f.mm(p), &c));
                if r.hot == c.map(|c| c.p) && r.flip == flip { return; }
                (r.hot, r.flip) = (c.map(|c| c.p), flip);
                let v = r.size(&a.habits);
                match c { Some(c) => r.make(a, c, v), None => { r.res = None; a.untry(); hush(a); } }
            }
            Job::Trim(t) => {
                if t.work { return; }
                let Some(s) = a.session_mut() else { return };
                s.word = None;
                t.piece = hit(s, &f, p, Look4 { lines: true, axes: Some(false) }).and_then(|q| q.ent()).and_then(|e| s.sk.trim_preview(e, f.mm(p)).ok()).unwrap_or_default();
            }
            Job::Offset(o) => {
                if got.is_some() { return; }
                let at = f.mm(p);
                let Some(s) = a.session() else { return };
                let b = s.base();
                let near = b.entities().iter().filter(|e| !matches!(e.what, Entity::Dot { .. })).filter_map(|e| Some((e.id, b.piece(e.id)?.distance(at) / f.u + if e.help { 20.0 } else { 0.0 }))).filter(|q| q.1 < 46.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|q| q.0).or(o.pre.filter(|e| b.drawn(*e).is_some()));
                let side = near.and_then(|e| { let g = b.piece(e)?; Some((e, if g.is_line() || g.is_free() { g.left_of(at) > 0.0 } else { at.dist(b.point(b.entity(e)?.centre()?)?) > b.radius(e)? })) });
                if side == o.side { return; }
                o.side = side;
                let Some((e, _)) = side else { o.row.clear(); o.res = None; a.untry(); hush(a); return };
                o.row = run_of(b, e);
                let d = a.habits.apart;
                o.make(a, at, d);
            }
            Job::Mirror(m) => {
                let Some(s) = a.session_mut() else { return };
                let q = hit(s, &f, p, Look4 { lines: true, axes: Some(true) }).and_then(|q| q.ent());
                let what = mirrored(&s.sel);
                let line = q.filter(|e| is_line(&s.sk, *e) && !what.is_empty() && !what.contains(e) && (m.ready || e.axis().is_some() || s.sk.drawn(*e).is_some_and(|d| d.help)));
                if let Some(e) = line {
                    if m.line == Some(e) { return; }
                    m.line = line;
                    let mut t = s.sk.clone();
                    match t.mirror(&what, e) { Ok(_) => { s.ghost = Some(t); let w = say!("Mirror about the {}", super::rules::of(&s.know.names, e)); s.say(w, Tone::Plain); } Err(r) => { s.ghost = None; s.say(r.why, Tone::Bad); } }
                    s.hot = Some(Thing::Ent(e));
                } else {
                    (m.line, s.ghost) = (None, None);
                    s.say(if m.ready && q.is_none() { say!("Click the mirror line or an axis") } else { Said::default() }, Tone::Plain);
                    s.hot = q.filter(|e| e.axis().is_none()).map(Thing::Ent);
                }
            }
            Job::Size(m) => {
                if let Some(id) = got && !m.placed {
                    let w = a.session().and_then(|s| size_for(&s.sk, &m.list, Some(f.mm(p)), f.u));
                    let along = |k: Option<ConKind>| if let Some(ConKind::Dist { along, .. }) = k { Some(along) } else { None };
                    // from the side it is a height, from above a width
                    if w.is_some() && along(w) != along(m.want) {
                        let open = a.typed_in(id);
                        m.make(a, &mut self.got, Some(p), false);
                        if let (Some(id), Some(t)) = (self.got, open) { a.open_size(id, Some(t)); }
                    }
                    if let Some(id) = self.got { m.put(a, id, p); }
                }
                let typing_old = m.old.is_some_and(|o| a.typed_in(o).is_some());
                let Some(s) = a.session_mut() else { return };
                let q = hit(s, &f, p, Look4 { lines: false, axes: Some(true) }).filter(|q| q.shape().is_none());
                let say = match &q { Some(Thing::Ent(e)) if self.got.is_none() && !typing_old && e.axis().is_none() => rules::as_size(&s.sk, *e).and_then(|k| Some(words(&k, s.sk.measure(&k)?))), _ => None };
                s.say(say.unwrap_or_default(), Tone::Plain);
                s.hot = q;
            }
            Job::Edges(e) => e.moved(a, &f, p),
            Job::Bring(_) => {}
            Job::Write(w) => w.moved(a, p),
            Job::Reach(q) => q.moved(a, &f, p),
            Job::Halve(q) => q.moved(a, &f, p),
            Job::Move(m) => m.moved(a, &f, p),
            Job::Repeat(q) => q.moved(a, &f, p),
            Job::Aim(q) => q.moved(a, &f, p),
            Job::Ask(r) => {
                let r = *r;
                let Some(s) = a.session_mut() else { return };
                s.hot = hit(s, &f, p, Look4 { lines: false, axes: Some(true) }).filter(|q| matches!(q, Thing::Ent(_) | Thing::Point(_)));
                s.say(r.name(), Tone::Plain);
            }
        }
    }
    pub fn down(&mut self, a: &mut App, p: Pt) {
        let Some(f) = a.flat() else { return };
        if matches!(self.job, Job::Round(_) | Job::Offset(_)) { self.keep(a); self.moved(a, p); }
        match &mut self.job {
            Job::Round(r) => r.hold = a.session().and_then(|s| r.near(s.base(), &f, p)),
            Job::Offset(o) => o.go = !o.row.is_empty(),
            Job::Trim(t) => { *t = Trim { work: true, last: Some(p), ..Default::default() }; a.untry(); t.cut(a, &f, p); }
            Job::Mirror(m) => { m.line = None; self.moved(a, p); }
            Job::Size(m) => { if m.old.take().is_some_and(|o| a.typed_in(o).is_none()) { m.list.clear(); } }
            Job::Edges(e) => e.moved(a, &f, p),
            Job::Bring(b) => b.down(&f, p),
            Job::Write(w) => w.moved(a, p),
            Job::Reach(q) => q.down(a, &f, p),
            Job::Halve(q) => q.moved(a, &f, p),
            Job::Move(m) => m.down(a, &f, p),
            Job::Repeat(_) | Job::Aim(_) => {}
            Job::Ask(_) => {}
        }
    }
    pub fn drag(&mut self, a: &mut App, p: Pt) {
        let Some(f) = a.flat() else { return };
        match &mut self.job {
            Job::Round(r) => {
                let Some(c) = r.hold else { return };
                let Some((d, k)) = a.session().and_then(|s| Some((s.base().point(c.p)?.dist(f.mm(p)), depth(s.base(), &c, r.flat)?))) else { return };
                let step = fine(f.u);
                let v = evenly(d / k, step).max(step);
                if v != r.r || r.res.is_none() { r.make(a, c, v); }
            }
            Job::Offset(o) => {
                if !o.go { return; }
                let at = f.mm(p);
                let d = a.session().map_or(0.0, |s| o.row.iter().filter_map(|e| s.base().piece(*e)).map(|g| g.distance(at)).fold(f64::MAX, f64::min));
                let step = fine(f.u);
                if d > 2.0 * f.u { o.make(a, at, evenly(d, step).max(step)); }
            }
            Job::Trim(t) => if t.work {
                let from = t.last.unwrap_or(p);
                let n = ((p - from).len() / 5.0).ceil().max(1.0) as usize;
                for i in 1..=n { t.cut(a, &f, from.lerp(p, i as f32 / n as f32)); }
                t.last = Some(p);
            },
            Job::Size(m) => if let Some(id) = self.got { m.put(a, id, p); },
            Job::Edges(e) => e.moved(a, &f, p),
            Job::Bring(b) => b.drag(a, &f, p),
            Job::Write(w) => w.moved(a, p),
            Job::Reach(q) => q.moved(a, &f, p),
            Job::Halve(q) => q.moved(a, &f, p),
            Job::Move(m) => m.drag(a, &f, p),
            Job::Repeat(_) | Job::Aim(_) => {}
            Job::Mirror(_) | Job::Ask(_) => {}
        }
    }
    pub fn up(&mut self, a: &mut App, p: Pt, went: bool) {
        let Some(f) = a.flat() else { return };
        match &mut self.job {
            Job::Round(r) => { if r.hold.is_none() { return; } let k = r.done(a); self.wait(a, k); }
            Job::Offset(o) => {
                if !std::mem::take(&mut o.go) { return; }
                hush(a);
                let k = match o.res.take() { Some(Ok(k)) => { a.habits.apart = o.d; Some(k) } Some(Err(why)) => { a.tell(&why, None); None } None => { a.tell(say!("Click a line"), None); None } };
                self.wait(a, k);
            }
            Job::Trim(t) => {
                let (n, why) = (t.n, t.why.take());
                let was = std::mem::take(t);
                if !was.work { return; }
                if n > 0 { if let Some(s) = a.session_mut() { s.tie_halves(&was.two); } a.keep_trial(); if n > 1 { a.tell(&say!("{n} pieces cut off"), App::undo_act()); } } else { a.untry(); if let Some(w) = why { a.tell(&w, None); } }
                self.moved(a, p);
            }
            Job::Mirror(m) => {
                let Some(s) = a.session_mut() else { return };
                if let Some(e) = m.line.take() {
                    let (mut t, what) = (s.sk.clone(), mirrored(&s.sel));
                    s.ghost = None;
                    match t.mirror(&what, e) {
                        Err(r) => a.tell(&r.why, None),
                        Ok(_) => {
                            s.sel.clear();
                            s.word = None;
                            s.hot = None;
                            a.commit(t, true);
                            a.tell(if what.len() > 1 { say!("{} things mirrored. The copy follows the original.", what.len()) } else { say!("It mirrored. The copy follows the original.") }, App::undo_act());
                            self.over = true;
                        }
                    }
                } else if let Some(q) = hit(s, &f, p, Look4 { lines: true, axes: Some(false) }) { a.pick_thing(Some(q), true, Some(f.mm(p))); }
            }
            Job::Size(_) => self.size_up(a, &f, p, went),
            Job::Edges(e) => { e.moved(a, &f, p); e.up(a); }
            Job::Bring(b) => b.up(),
            Job::Write(w) => self.over = w.up(a, p),
            Job::Reach(q) => q.up(a, &f, p),
            Job::Halve(q) => q.up(a, &f, p),
            Job::Move(m) => m.up(a, &f, p, went),
            Job::Repeat(q) => q.up(a, &f, p),
            Job::Aim(q) => self.over = q.up(a, &f, p),
            Job::Ask(r) => {
                let r = *r;
                let Some(s) = a.session_mut() else { return };
                let Some(q) = hit(s, &f, p, Look4 { lines: false, axes: Some(true) }).filter(|q| matches!(q, Thing::Ent(_) | Thing::Point(_))) else { return };
                let need = needs(r);
                if s.sel.len() >= need { s.sel.clear(); }
                a.pick_thing(Some(q), true, Some(f.mm(p)));
                let Some(s) = a.session() else { return };
                let n = s.sel.len();
                let w = rules::asks(&s.sk, &s.sel).into_iter().find(|w| w.rule == r);
                if let Some(w) = w && if r == Rule::Alike { n == 3 || n == 2 && !w.hint.is_empty() } else { n >= need } {
                    if a.ask_for(w.name, &w.cons, f.mm(p)) && let Some(s) = a.session_mut() { s.sel.clear(); s.at = None; }
                } else if n >= need {
                    a.tell(&match r { Rule::Tangent => say!("Tangent needs a circle or an arc"), Rule::Bend => say!("Equal curvature needs two curves that meet at an end, and one of them a free curve"), r => say!("{} does not fit these two", r.name()) }, None);
                    if let Some(s) = a.session_mut() { s.sel.drain(..n - 1); }
                }
            }
        }
    }
    fn size_up(&mut self, a: &mut App, f: &Flat, p: Pt, went: bool) {
        let Some(s) = a.session_mut() else { return };
        s.word = None;
        let q = hit(s, f, p, Look4 { lines: false, axes: Some(true) }).filter(|q| q.shape().is_none());
        let (got, Job::Size(m)) = (self.got, &mut self.job) else { return };
        if went && let Some(id) = got { m.put(a, id, p); self.keep(a); return; }
        // the first click beside it gives it its place, the next one keeps it
        if q.is_none() && let Some(id) = got && !m.placed { m.put(a, id, p); m.placed = true; let t = a.typed_in(id); a.open_size(id, t); return; }
        if m.placed && got.is_some() { self.keep(a); if q.is_none() { return; } }
        let Some(q) = q else { if self.got.is_some() { self.keep(a); } else { self.kept(a); } return };
        if let Thing::Con(id) = q { self.keep(a); a.open_size(id, None); return; }
        let (got, Job::Size(m)) = (self.got, &mut self.job) else { return };
        m.placed = false;
        if m.list.contains(&q) { if let Some(id) = got { a.open_size(id, None); } return; }
        let was = m.list.len();
        if m.list.len() > 1 { m.list.drain(..m.list.len() - 1); }
        m.list.push(q.clone());
        if self.got.take().is_some() { a.typing = None; a.untry(); }
        // a point or an axis has no size of its own: it waits for a second thing
        let bare = matches!(&q, Thing::Point(_)) || q.ent().is_some_and(|e| e.axis().is_some());
        if let Some(s) = a.session_mut() { s.sel = if m.list.len() == 1 && bare { vec![q] } else { vec![] }; }
        if m.list.len() == 1 && bare { return; }
        if !m.make(a, &mut self.got, Some(p), true) && was > 0 && m.list.len() == 2 { m.list.remove(0); m.make(a, &mut self.got, Some(p), true); }
        if let Some(id) = self.got { a.open_size(id, None); }
    }

    // ---- words ----
    pub fn how(&self, sel: &[Thing]) -> Said {
        match &self.job {
            Job::Round(r) if r.flat => if self.got.is_some() { say!("**Type** the size, **Enter**. Or click the next corner") } else { say!("**Click** a corner, or **pull** from it for the size") }.into(),
            Job::Reach(_) => say!("**Click** a line near the end that should go on, or **drag** from one line to another to let both meet"),
            Job::Halve(_) => say!("**Click** where a line should be cut in two"),
            Job::Round(_) => if self.got.is_some() { say!("**Type** the radius, **Enter**. Or click the next corner") } else { say!("**Click** a corner, or **pull** from it for the radius") }.into(),
            Job::Trim(_) => say!("**Click** what should go, or **drag** across several"),
            Job::Offset(_) => if self.got.is_some() { say!("**Type** the distance, **Enter**") } else { say!("**Click** a line on the side where the copy should be, or **pull** it away") }.into(),
            Job::Mirror(m) => { let any = !mirrored(sel).is_empty(); if m.ready && any { say!("**Click** the line to mirror about, or an axis") } else if any { say!("**Click** more, then **Enter**. Or click an axis at once") } else { say!("**Click** what should be mirrored") }.into() }
            Job::Size(m) => if self.got.is_some() { if m.placed { say!("**Type** the size, **Enter**") } else { if m.list.len() < 2 { say!("**Type** the size, or **click** where it should stand, or a second thing for the distance") } else { say!("**Type** the size, or **click** where it should stand") } } } else if m.list.is_empty() { say!("**Click** a line, a circle or a point") } else { say!("**Click** the second thing") },
            Job::Edges(e) => if e.all.is_empty() { say!("There is nothing to project yet") } else if e.cut { say!("**Click** a line where the sketch cuts through the part, or inside a face for all of its lines") } else { say!("**Click** an edge, a line of another sketch, a curve, or inside a face for all of its edges") }.into(),
            Job::Bring(b) => b.how().into(),
            Job::Move(m) => m.how(!sel.is_empty()).into(),
            Job::Repeat(_) => if sel.is_empty() { say!("**Click** what should be repeated") } else { say!("**Click** more, then **Enter**") }.into(),
            Job::Aim(q) => q.how().into(),
            Job::Write(_) => say!("**Click** a place for the text, or a line, a circle or a curve that it should follow"),
            Job::Ask(r) => if sel.is_empty() { match (needs(*r), r) { (1, Rule::Fix) => say!("**Click** a point"), (1, _) => say!("**Click** a line or two points"), (_, Rule::Alike) => say!("**Click** two alike things, then the line between them"), _ => say!("**Click** the first one, then the second") } } else { say!("**Click** the next one") },
        }
    }
    pub fn hints(&self) -> &'static [(Said, Said)] {
        match self.job {
            Job::Round(ref r) if r.flat => const { &[(say!("Click"), say!("Cut off a corner")), (say!("Pull"), say!("Set the size by hand")), (Said::same("0–9"), say!("Type the size")), (say!("Enter"), say!("Keep it"))] },
            Job::Reach(_) => const { &[(say!("Click"), say!("Goes on to the next line")), (say!("Drag"), say!("From one line to another: both meet in a corner"))] },
            Job::Halve(_) => const { &[(say!("Click"), say!("Cuts it in two, without a gap"))] },
            Job::Round(_) => const { &[(say!("Click"), say!("Fillet a corner")), (say!("Pull"), say!("Set the radius by hand")), (Said::same("0–9"), say!("Type the radius")), (say!("Enter"), say!("Keep it"))] },
            Job::Trim(_) => const { &[(say!("Click"), say!("Cuts off up to the next line")), (say!("Drag"), say!("Cuts off everything you cross"))] },
            Job::Offset(_) => const { &[(say!("Click"), say!("A copy of the whole outline")), (say!("Pull"), say!("Set the distance by hand")), (Said::same("0–9"), say!("Type the distance")), (say!("Enter"), say!("Keep it"))] },
            Job::Mirror(_) => const { &[(say!("Click"), say!("What to mirror, then the line")), (say!("Enter"), say!("That is all, now the line"))] },
            Job::Size(_) => const { &[(say!("Click"), say!("A line, a circle or an arc")), (say!("Two"), say!("Distance or angle between them")), (Said::same("0–9"), say!("Type the size")), (say!("Enter"), say!("Keep it"))] },
            Job::Edges(_) => const { &[(say!("Click"), say!("Project this")), (Said::same("X"), say!("As construction lines")), (Said::same("Esc"), say!("Put it down"))] },
            Job::Bring(_) => const { &[(say!("Pull"), say!("Moves the drawing. Its ends snap to points")), (say!("Enter"), say!("Put it in")), (Said::same("Esc"), say!("Leave it out"))] },
            Job::Write(_) => const { &[(say!("Click"), say!("On an empty place it stands on a point")), (say!("Line"), say!("On a line or a curve it goes along")), (say!("Circle"), say!("Outside or inside, where you point"))] },
            Job::Repeat(_) => const { &[(say!("Click"), say!("Picks it, or lets go of it")), (say!("Enter"), say!("Repeats it"))] },
            Job::Aim(_) => const { &[(say!("Click"), say!("Takes this")), (Said::same("Esc"), say!("Leaves it as it is"))] },
            Job::Move(_) => const { &[(say!("Click"), say!("Picks it, or lets go of it")), (say!("Pull"), say!("Moves it. Its points snap to others")), (say!("Knob"), say!("Turns it about the round mark, which can be pulled too")), (say!("Enter"), say!("Keep it there"))] },
            Job::Ask(_) => &[],
        }
    }
    pub fn about(&self) -> Said {
        match self.job {
            Job::Round(ref r) => if r.flat { say!("Corners you click one after the other keep the same size.") } else { say!("Corners you click one after the other keep the same radius.") }, Job::Reach(_) => say!("The new end stays on the line it runs into. Where two lines cross, the sides you drag from and to stay."), Job::Halve(_) => say!("Both parts stay in one line, and a size of the whole line stays one."), Job::Offset(_) => say!("One number keeps the whole copy at this distance."), Job::Mirror(_) => say!("The copy follows the original when it changes."),
            Job::Size(_) => say!("Where you point decides if two points get a width, a height or the straight distance."), Job::Repeat(_) => say!("The copies follow the original and stay changeable."), Job::Move(_) => say!("What holds it together goes along: its constraints, its dimensions and its texts."), Job::Edges(_) => say!("They follow when the part or the other sketch changes."),
            Job::Ask(Rule::Together) => say!("Two points become one."), Job::Ask(Rule::On) => say!("A point stays on a line or a circle."), Job::Ask(Rule::Middle) => say!("A point stays in the middle of a line."), _ => Said::default(),
        }
    }
}
impl Trim {
    /// Cuts off what is under this place, up to the lines it crosses.
    fn cut(&mut self, a: &mut App, f: &Flat, p: Pt) {
        let Some(s) = a.session_mut() else { return };
        let Some(e) = hit(s, f, p, Look4 { lines: true, axes: Some(false) }).and_then(|q| q.ent()) else { return };
        let mut t = s.sk.clone();
        match t.trim(e, f.mm(p)) { Ok(r) => { if let [a, b] = r.ents[..] { self.two.push([a, b]); } self.gone.push(r.piece); self.n += 1; s.show(t); } Err(r) => { s.say(r.why.clone(), Tone::Bad); self.why = Some(r.why); } }
    }
}
/// How many things a rule is about.
fn needs(r: Rule) -> usize { match r { Rule::Level | Rule::Upright | Rule::Fix => 1, Rule::Alike => 3, _ => 2 } }
fn mirrored(sel: &[Thing]) -> Vec<EntityId> { sel.iter().filter_map(Thing::ent).filter(|e| e.axis().is_none()).collect() }

