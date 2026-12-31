//! What things of a drawing are called, which rules make sense for them, and what to do when one cannot be.
use super::Thing;
use super::flat::{ahead, curve, is_dot, is_line};
use super::sizes::{is_size, kind_name, value, words};
use crate::kit::fmt;
use app_doc::app_sketch::{Added, Ask, Axis, ConId, ConKind, Constraint, Entity, EntityId, Names, Piece, Point2, PointId, Refusal, Region, Sketch, Span};
use kern_math::Vec2;

/// Everything two or three things can be to each other, in the order it is asked for most.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Rule { Level, Upright, Equal, Parallel, Square, Tangent, Bend, Same, Inline, Alike, Together, On, Middle, Fix }
impl Rule {
    pub fn of(k: &ConKind) -> Option<Self> {
        Some(match k {
            ConKind::Level(_) => Self::Level, ConKind::Upright(_) => Self::Upright, ConKind::Equal(..) => Self::Equal, ConKind::Parallel(..) => Self::Parallel, ConKind::Square(..) => Self::Square, ConKind::Tangent(..) => Self::Tangent, ConKind::Curvature(..) => Self::Bend, ConKind::Concentric(..) => Self::Same,
            ConKind::Inline(..) => Self::Inline, ConKind::Alike(..) => Self::Alike, ConKind::Together(..) => Self::Together, ConKind::On(..) => Self::On, ConKind::Middle(..) => Self::Middle, ConKind::Fix(_) => Self::Fix, _ => return None,
        })
    }
    pub fn icon(self) -> &'static str { match self { Self::Level => "level", Self::Upright => "upright", Self::Equal => "equal", Self::Parallel => "parallel", Self::Square => "square", Self::Tangent => "tangent", Self::Bend => "curvature", Self::Same => "concentric", Self::Inline => "inline", Self::Alike => "alike", Self::Together => "together", Self::On => "onit", Self::Middle => "middle", Self::Fix => "fix" } }
    /// On a button that makes it so.
    pub fn name(self) -> &'static str { match self { Self::Level => "Level", Self::Upright => "Upright", Self::Equal => "Equal", Self::Parallel => "Parallel", Self::Square => "Square", Self::Tangent => "Tangent", Self::Bend => "Equal curvature", Self::Same => "Same centre", Self::Inline => "In line", Self::Alike => "Mirror each other", Self::Together => "Join", Self::On => "On it", Self::Middle => "In the middle", Self::Fix => "Fixed" } }
    /// While it holds.
    pub fn holds(self) -> &'static str { match self { Self::Together => "Joined", Self::On => "On the line", Self::Alike => "Mirrored", r => r.name() } }
}
/// A rule that someone would want to see: not one that only keeps the parts of a helper together.
pub fn is_rule(sk: &Sketch, c: &Constraint) -> bool {
    !c.quiet && match c.kind { ConKind::On(p, _) => !sk.entities().iter().any(|e| e.help && matches!(e.what, Entity::Dot { p: q } if q == p)), k => Rule::of(&k).is_some() }
}
pub fn rules(sk: &Sketch) -> impl Iterator<Item = &Constraint> { sk.constraints().iter().filter(|c| is_rule(sk, c)) }

/// The rule or the size speaks about this thing. A tangent and a shared centre belong to the points there as well.
pub fn touches(sk: &Sketch, c: &Constraint, q: &Thing) -> bool {
    match q {
        Thing::Ent(id) => c.kind.entities().any(|e| e == *id),
        Thing::Point(p) => c.kind.points().any(|x| x == *p) || matches!(c.kind, ConKind::Tangent(..) | ConKind::Curvature(..) | ConKind::Concentric(..)) && c.kind.entities().filter_map(|e| sk.entity(e)).any(|e| e.points().any(|x| x == *p)),
        _ => false,
    }
}

// ---- names, as a person would point at things: left hole, top side ----

pub fn cap(s: &str) -> String { let mut c = s.chars(); c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect()) }
/// In the middle of a sentence. The axes need their article there.
pub fn low(s: &str) -> String { if s.ends_with(" axis") && s.len() == 6 { format!("the {s}") } else { let mut c = s.chars(); c.next().map_or_else(String::new, |f| f.to_lowercase().chain(c).collect()) } }
pub fn thing(n: &Names, id: EntityId) -> String { cap(n.of(id)) }
pub fn spot(n: &Names, p: PointId) -> String { cap(n.at(p)) }

/// The arc at the other end of a slot, if this one is an end of one.
pub fn slot_end(sk: &Sketch, id: EntityId) -> Option<EntityId> {
    let Entity::Arc { a, b, .. } = sk.entity(id)? else { return None };
    let next = |p: PointId| sk.entities().iter().find_map(|o| {
        let Entity::Line { a: x, b: y } = o.what else { return None };
        let far = if x == p { y } else if y == p { x } else { return None };
        (!o.help && sk.constraints().iter().any(|c| matches!(c.kind, ConKind::Tangent(e, f) | ConKind::Curvature(e, f) if e == id && f == o.id || f == id && e == o.id))).then_some((o.id, far))
    });
    let (l, r) = (next(a)?, next(b)?);
    if l.0 == r.0 { return None; }
    sk.entities().iter().find(|o| o.id != id && matches!(o.what, Entity::Arc { a: x, b: y, .. } if (x == l.1 || y == l.1) && (x == r.1 || y == r.1))).map(|o| o.id)
}
fn slot_at(sk: &Sketch, p: PointId) -> Option<EntityId> { sk.entities().iter().find(|e| matches!(e.what, Entity::Arc { c, .. } if c == p) && slot_end(sk, e.id).is_some()).map(|e| e.id) }
/// Sizes that a tool has made are called by what they mean there.
fn made_name(sk: &Sketch, c: &Constraint) -> Option<&'static str> {
    if sk.constraints().iter().any(|q| q.leader == Some(c.id)) { return Some(if matches!(c.kind, ConKind::Rad(_)) { "Radius of the corners" } else { "Offset" }); }
    let shares = |a: EntityId, b: EntityId| { let (Some(a), Some(b)) = (sk.entity(a).and_then(|e| e.ends()), sk.entity(b).and_then(|e| e.ends())) else { return false }; a.iter().any(|p| b.contains(p)) };
    match c.kind {
        ConKind::Rad(e) if slot_end(sk, e).is_some() => Some("Slot radius"),
        ConKind::Dist { p, q, along: None } => { let o = slot_end(sk, slot_at(sk, p)?)?; (sk.entity(o)?.centre() == Some(q)).then_some("Slot length") }
        ConKind::Apart(e, f) if is_line(sk, e) => sk.entities().iter().any(|a| matches!(a.what, Entity::Arc { .. }) && shares(e, a.id) && shares(f, a.id) && slot_end(sk, a.id).is_some()).then_some("Slot width"),
        ConKind::Dia(e) if sk.drawn(e).is_some_and(|d| d.help) => {
            let own: Vec<&Constraint> = sk.constraints().iter().filter(|q| q.kind.entities().any(|x| x == e)).collect();
            if own.iter().any(|q| matches!(q.kind, ConKind::Tangent(..))) { Some("Across the flats") } else if own.iter().filter(|q| matches!(q.kind, ConKind::On(..))).count() > 2 { Some("Across the corners") } else { None }
        }
        _ => None,
    }
}

/// The line that a distance between two points runs along, if there is just one.
pub fn line_of(sk: &Sketch, c: &Constraint) -> Option<EntityId> {
    let ConKind::Dist { p, q, along } = c.kind else { return None };
    let (a, b) = (sk.point(p)?, sk.point(q)?);
    let (d, l) = (ahead(a, b), a.dist(b));
    if l < 1e-6 || along.is_some_and(|x| (if x == Axis::X { d.y } else { d.x }).abs() > 1e-6) { return None; }
    let covers = |r: Point2| { let w = r - a; let t = w.dot(d); w.cross(d).abs() < 1e-6 && t > -1e-6 && t < l + 1e-6 };
    let mut on = sk.entities().iter().filter(|e| !e.help).filter(|e| if let Entity::Line { a, b } = e.what { sk.point(a).is_some_and(covers) && sk.point(b).is_some_and(covers) } else { false });
    let one = on.next()?.id;
    on.next().is_none().then_some(one)
}
/// The size that a thing has by itself: the length of a line, how big a circle is.
pub fn size_of(sk: &Sketch, id: EntityId) -> Option<&Constraint> {
    let all = || sk.constraints().iter().filter(|c| is_size(c));
    all().find(|c| matches!(c.kind, ConKind::Len(e) | ConKind::Dia(e) | ConKind::Rad(e) if e == id))
        .or_else(|| if sk.entity(id).is_some_and(|e| e.beside().is_some()) { all().find(|c| matches!(c.kind, ConKind::Apart(a, b) if a == id || b == id)) } else { None })
        .or_else(|| if is_line(sk, id) { all().find(|c| line_of(sk, c) == Some(id)) } else { None })
}
/// That size, whether it is held or not.
pub fn as_size(sk: &Sketch, id: EntityId) -> Option<ConKind> { match sk.entity(id)? { Entity::Line { .. } => Some(ConKind::Len(id)), Entity::Circle { .. } => Some(ConKind::Dia(id)), Entity::Arc { .. } => Some(ConKind::Rad(id)), /* how far a copy of a curve is from that */ Entity::Beside(b) => Some(ConKind::Apart(b.of?, id)), _ => None } }

/// What a size is called in lists and sentences.
pub fn long_name(sk: &Sketch, n: &Names, c: &Constraint) -> String {
    if let Some(s) = c.name.as_deref().filter(|s| !s.is_empty()) { return s.into(); }
    if let Some(s) = made_name(sk, c) { return s.into(); }
    let brief = |p: PointId| if slot_at(sk, p).is_some() { "Slot".to_string() } else { let s = n.at(p); cap(s.strip_prefix("centre of the ").unwrap_or(s)) };
    // a corner says nothing by itself
    let plain = |p: PointId| { let s = n.at(p).to_lowercase(); s.contains("corner") || s.starts_with("point") || s.contains("origin") };
    match c.kind {
        ConKind::Len(e) | ConKind::Dia(e) | ConKind::Rad(e) => thing(n, e),
        ConKind::Gap(p, e) => format!("{} to {}", brief(p), low(n.of(e))),
        ConKind::Apart(a, b) => if is_line(sk, a) { format!("{} to {}", thing(n, a), low(n.of(b))) } else if sk.radius(a).is_none() { "Offset".into() } else { "Ring".into() },
        ConKind::Angle(a, b) => if a.axis().is_some() { format!("{}, angle", thing(n, b)) } else { format!("{} to {}", thing(n, a), low(n.of(b))) },
        ConKind::Dist { along: Some(_), .. } => line_of(sk, c).map_or_else(|| kind_name(&c.kind).into(), |e| thing(n, e)),
        ConKind::Dist { p, q, along: None } => {
            if !plain(p) && !plain(q) { format!("{} to {}", brief(p), low(&brief(q))) }
            else if p == PointId::ORIGIN && !plain(q) { format!("{} to origin", brief(q)) }
            else if let Some(e) = line_of(sk, c) { thing(n, e) }
            else { let d = match (sk.point(p), sk.point(q)) { (Some(a), Some(b)) => ahead(a, b), _ => Vec2::ZERO }; if d.y.abs() < 1e-6 { "Width" } else if d.x.abs() < 1e-6 { "Height" } else { "Distance" }.into() }
        }
        k => Rule::of(&k).map_or("", Rule::holds).into(),
    }
}
/// Everything a rule holds together, in words. `not` is left out, since it stands above already.
pub fn members(n: &Names, c: &Constraint, not: Option<&Thing>) -> String {
    let mut l: Vec<String> = c.kind.points().filter(|p| !matches!(not, Some(Thing::Point(q)) if q == p)).map(|p| n.at(p).to_string()).collect();
    l.extend(c.kind.entities().filter(|e| !matches!(not, Some(Thing::Ent(q)) if q == e)).map(|e| n.of(e).to_string()));
    if not.is_some() { return if l.is_empty() { String::new() } else { format!("with {}", l.iter().map(|s| low(s)).collect::<Vec<_>>().join(" and ")) }; }
    let mut it = l.into_iter();
    let Some(first) = it.next() else { return String::new() };
    it.fold(cap(&first), |s, x| format!("{s} and {}", low(&x)))
}
pub fn area(a: f64) -> String { if a >= 1e4 { format!("{} cm²", fmt(a / 100.0, 1)) } else { format!("{} mm²", fmt(a, if a < 100.0 { 1 } else { 0 })) } }
/// What the pointer is over, in a few words.
pub fn say(sk: &Sketch, n: &Names, list: &[Region], keys: &[app_doc::steps::Region], q: &Thing) -> String {
    match q {
        Thing::Point(p) => spot(n, *p),
        Thing::Shape(k) => keys.iter().position(|x| x.lines == k.lines).and_then(|i| list.get(i)).map_or(String::new(), |r| format!("Closed shape, {}", area(r.area))),
        Thing::Cons(_) => String::new(),
        Thing::Text(_) => "Text".into(),
        Thing::Repeat(_) => "Pattern".into(),
        Thing::Con(id) => sk.constraint(*id).map_or(String::new(), |c| if is_size(c) { format!("{} {}", long_name(sk, n, c), words(&c.kind, value(sk, c, false))) } else { let m = members(n, c, None); format!("{}{}", Rule::of(&c.kind).map_or("", Rule::holds), if m.is_empty() { m } else { format!(", {}", low(&m)) }) }),
        Thing::Ent(id) => {
            if id.axis().is_some() { return format!("The {}", n.of(*id)); }
            if is_dot(sk, *id) { return "Point".into(); }
            let v = size_of(sk, *id).map(|c| words(&c.kind, value(sk, c, false))).or_else(|| as_size(sk, *id).and_then(|k| Some(words(&k, sk.measure(&k)?))));
            v.map_or_else(|| thing(n, *id), |v| format!("{}, {v}", thing(n, *id)))
        }
    }
}

// ---- what can be asked for ----

/// A rule that makes sense for what is picked.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish { pub rule: Rule, pub cons: Vec<Ask>, pub name: &'static str, pub hint: String }
fn wish(rule: Rule, l: Vec<ConKind>) -> Wish { Wish { rule, cons: l.into_iter().map(Ask::from).collect(), name: rule.name(), hint: String::new() } }

/// The rules that make sense for these things, in the order they are asked for most.
pub fn asks(sk: &Sketch, sel: &[Thing]) -> Vec<Wish> {
    let (mut l, mut r, mut p, mut out): (Vec<EntityId>, Vec<(EntityId, PointId)>, Vec<PointId>, Vec<Wish>) = (vec![], vec![], vec![], vec![]);
    let mut free: Vec<(EntityId, Entity)> = vec![];
    for q in sel {
        match q {
            Thing::Point(q) => p.push(*q),
            Thing::Ent(id) => match sk.entity(*id) { Some(e) if e.is_line() => l.push(*id), Some(e) if e.is_curve() => free.push((*id, e)), Some(e) => match e.centre().filter(|_| e.is_round()) { Some(c) => r.push((*id, c)), None => return out }, None => return out },
            _ => return out,
        }
    }
    let real = l.iter().all(|e| e.axis().is_none());
    if let Some((f, e)) = free.first() {
        // where they meet they can also bend equally
        let smooth = |o: EntityId| std::iter::once(wish(Rule::Tangent, vec![ConKind::Tangent(o, *f)])).chain((!sk.meeting(o, *f).is_empty()).then(|| wish(Rule::Bend, vec![ConKind::Curvature(o, *f)])));
        let same = |o: EntityId| wish(Rule::Same, vec![ConKind::Concentric(o, *f)]);
        match (&p[..], &l[..], &r[..], &free[1..]) {
            ([a], [], [], []) if !e.points().any(|q| q == *a) => {
                out.push(wish(Rule::On, vec![ConKind::On(*a, *f)]));
                if let Some(c) = e.centre() { out.push(Wish { name: "At its centre", ..wish(Rule::Together, vec![ConKind::Together(*a, c)]) }); }
            }
            ([], [o], [], []) => { out.extend(smooth(*o)); if let Some(c) = e.centre() { out.push(Wish { name: "Centre on it", ..wish(Rule::On, vec![ConKind::On(c, *o)]) }); } }
            ([], [], [(o, _)], []) => { out.extend(smooth(*o)); if e.centre().is_some() { out.push(same(*o)); } }
            ([], [], [], [(o, w)]) => { out.extend(smooth(*o)); if e.centre().is_some() && w.centre().is_some() { out.push(same(*o)); } }
            _ => {}
        }
        return out;
    }
    // the first one stays the model for all others
    let each = |v: &[EntityId], f: fn(EntityId, EntityId) -> ConKind| -> Vec<ConKind> { v[1..].iter().map(|b| f(v[0], *b)).collect() };
    match (&p[..], &l[..], &r[..]) {
        ([], [e], []) => if real { out.push(wish(Rule::Level, vec![ConKind::Level(Span::Line(*e))])); out.push(wish(Rule::Upright, vec![ConKind::Upright(Span::Line(*e))])); },
        ([], [_, _, ..], []) => {
            if real { out.push(wish(Rule::Equal, each(&l, ConKind::Equal))); }
            out.push(wish(Rule::Parallel, each(&l, ConKind::Parallel)));
            if l.len() == 2 { out.push(wish(Rule::Square, each(&l, ConKind::Square))); }
            out.push(wish(Rule::Inline, each(&l, ConKind::Inline)));
        }
        ([], [], [_, _, ..]) => {
            let v: Vec<EntityId> = r.iter().map(|x| x.0).collect();
            out.push(wish(Rule::Equal, each(&v, ConKind::Equal)));
            out.push(wish(Rule::Same, each(&v, ConKind::Concentric)));
            if v.len() == 2 { out.push(wish(Rule::Tangent, each(&v, ConKind::Tangent))); }
        }
        ([], [e], [(f, c)]) => { out.push(wish(Rule::Tangent, vec![ConKind::Tangent(*e, *f)])); out.push(Wish { name: "Centre on it", ..wish(Rule::On, vec![ConKind::On(*c, *e)]) }); }
        ([a, b, ..], [], []) => {
            if p.len() == 2 { out.push(wish(Rule::Together, vec![ConKind::Together(*a, *b)])); }
            out.push(wish(Rule::Level, p[1..].iter().map(|q| ConKind::Level(Span::Points(*a, *q))).collect()));
            out.push(wish(Rule::Upright, p[1..].iter().map(|q| ConKind::Upright(Span::Points(*a, *q))).collect()));
        }
        ([a], [], []) => if *a != PointId::ORIGIN { out.push(wish(Rule::Fix, vec![ConKind::Fix(*a)])); },
        ([a], [e], []) => { out.push(wish(Rule::On, vec![ConKind::On(*a, *e)])); if real { out.push(wish(Rule::Middle, vec![ConKind::Middle(*a, *e)])); } }
        ([a], [], [(f, c)]) => { out.push(wish(Rule::On, vec![ConKind::On(*a, *f)])); out.push(Wish { name: "At its centre", ..wish(Rule::Together, vec![ConKind::Together(*a, *c)]) }); }
        ([a, b], [e], []) => out.push(wish(Rule::Alike, vec![ConKind::Alike(*a, *b, *e)])),
        _ => {}
    }
    if p.is_empty() {
        let v: Vec<EntityId> = r.iter().map(|x| x.0).collect();
        // of three lines the axis is the one in the middle, else the last one picked
        let two = match (&l[..], &v[..]) { ([], [a, b]) => Some((*a, *b, None)), ([m], [a, b]) => Some((*a, *b, Some(*m))), ([a, b, c], []) => Some(if a.axis().is_some() { (*b, *c, Some(*a)) } else if b.axis().is_some() { (*a, *c, Some(*b)) } else { (*a, *b, Some(*c)) }), ([a, b], []) if real => Some((*a, *b, None)), _ => None };
        if let Some((a, b, m)) = two && let Some((cons, hint)) = mirror_of(sk, a, b, m) { out.push(Wish { hint: if m.is_some() { String::new() } else { hint }, ..wish(Rule::Alike, cons) }); }
    }
    out
}
/// Two alike things and the line between them: the one that was picked, or the axis or the helper line that is nearest to it.
fn mirror_of(sk: &Sketch, a: EntityId, b: EntityId, line: Option<EntityId>) -> Option<(Vec<ConKind>, String)> {
    let (x, y) = (sk.entity(a)?, sk.entity(b)?);
    let ways: Vec<Vec<(PointId, PointId)>> = if x.is_line() { let ([p, q], [s, t]) = (x.ends()?, y.ends()?); vec![vec![(p, s), (q, t)], vec![(p, t), (q, s)]] } else { vec![vec![(x.centre()?, y.centre()?)]] };
    let lines: Vec<EntityId> = line.map_or_else(|| [EntityId::X, EntityId::Y].into_iter().chain(sk.entities().iter().filter(|e| e.help && matches!(e.what, Entity::Line { .. })).map(|e| e.id)).collect(), |l| vec![l]);
    let mut best: Option<(f64, EntityId, &Vec<(PointId, PointId)>)> = None;
    for m in lines {
        if m == a || m == b { continue; }
        let Some(g) = curve(sk, m) else { continue };
        for w in &ways {
            if w.iter().any(|(p, q)| p == q) { continue; }
            let off: f64 = w.iter().map(|(p, q)| { let (p, q) = (sk.point(*p).unwrap_or(Point2::ZERO), sk.point(*q).unwrap_or(Point2::ZERO)); (g.foot(p) * 2.0 - p).dist(q) }).sum();
            if best.is_none_or(|b| off < b.0) { best = Some((off, m, w)); }
        }
    }
    let (_, m, w) = best?;
    let mut cons: Vec<ConKind> = w.iter().map(|(p, q)| ConKind::Alike(*p, *q, m)).collect();
    if !x.is_line() { cons.push(ConKind::Equal(a, b)); }
    Some((cons, match m.axis() { Some(Axis::X) => "about the X axis".into(), Some(Axis::Y) => "about the Y axis".into(), None => "about the helper line".into() }))
}

/// What came out of asking for several things at once: all of them, or none.
#[derive(Clone, Debug)]
pub enum Tried { Fine(Sketch, Vec<ConId>), Already(Vec<ConId>), No(Refusal) }
pub fn attempt(sk: &Sketch, cons: &[Ask]) -> Tried {
    let (mut t, mut ids, mut by) = (sk.clone(), vec![], vec![]);
    for c in cons { match t.add(c.clone()) { Ok(Added::Holds { id, .. } | Added::Follows { id, .. }) => ids.push(id), Err(r) if r.already => by.extend(r.clash), Err(r) => return Tried::No(r) } }
    if ids.is_empty() { by.sort(); by.dedup(); Tried::Already(by) } else { Tried::Fine(t, ids) }
}

/// A way out of a refusal, tried out already.
#[derive(Clone, Debug)]
pub struct Exit { pub say: String, pub hint: &'static str, /** What gives way. */ pub con: ConId, pub sk: Sketch, pub ids: Vec<ConId> }
/// Something that was asked for and cannot be.
#[derive(Clone, Debug)]
pub struct Fight { pub name: String, pub why: String, pub clash: Vec<ConId>, pub ways: Vec<Exit>, /** Where it stands on the drawing. */ pub at: Point2 }
impl Fight {
    /// Why it cannot be, and the ways out. One is only offered after it worked on a copy.
    pub fn new(sk: &Sketch, n: &Names, name: String, cons: &[Ask], r: &Refusal, at: Point2) -> Self {
        let mut l: Vec<&Constraint> = r.clash.iter().filter_map(|id| sk.constraint(*id)).collect();
        l.sort_by_key(|c| !is_size(c));
        let mut ways = vec![];
        for c in l {
            if ways.len() == 2 { break; }
            let mut t = sk.clone();
            let size = is_size(c);
            if size { t.let_follow(c.id); } else { t.remove(&[], &[c.id]); }
            let Tried::Fine(sk, ids) = attempt(&t, cons) else { continue };
            let say = if size { format!("Let {} follow", words(&c.kind, value(&t, c, false))) } else { format!("Take out {}", t.describe(&c.kind, None)) };
            ways.push(Exit { say, hint: if size { "It stays as a number that only measures" } else { "" }, con: c.id, sk, ids });
        }
        let why = facts(sk, n, &r.clash);
        Self { name, why: if why.is_empty() { r.why.clone() } else { why }, clash: r.clash.clone(), ways, at }
    }
}

/// What a rule or a size says, as part of a sentence.
fn fact(sk: &Sketch, n: &Names, c: &Constraint) -> String {
    let (e, p) = (|id: EntityId| format!("the {}", n.of(id)), |id: PointId| format!("the {}", n.at(id)));
    let v = words(&c.kind, value(sk, c, false));
    let span = |s: Span, one: &str, two: &str| match s { Span::Line(l) => format!("{} is {one}", e(l)), Span::Points(a, b) => format!("{} and {} {two}", p(a), p(b)) };
    match c.kind {
        ConKind::Len(l) | ConKind::Dia(l) | ConKind::Rad(l) => format!("{} is {v}", e(l)),
        ConKind::Angle(a, b) => format!("{} and {} stand at {v}", e(a), e(b)),
        ConKind::Dist { p: a, q: b, .. } => line_of(sk, c).map_or_else(|| format!("{} and {} are {v} apart", p(a), p(b)), |l| format!("{} is {v}", e(l))),
        ConKind::Gap(a, l) => format!("{} and {} are {v} apart", p(a), e(l)),
        ConKind::Apart(a, b) => format!("{} and {} are {v} apart", e(a), e(b)),
        ConKind::Level(s) => span(s, "level", "are at the same height"),
        ConKind::Upright(s) => span(s, "upright", "stand above each other"),
        ConKind::Fix(a) => format!("{} is fixed", p(a)),
        ConKind::On(a, l) => format!("{} lies on {}", p(a), e(l)),
        ConKind::Middle(a, l) => format!("{} is in the middle of {}", p(a), e(l)),
        ConKind::Alike(a, b, _) => format!("{} and {} mirror each other", p(a), p(b)),
        ConKind::Together(a, b) => format!("{} and {} are joined", p(a), p(b)),
        ConKind::Parallel(a, b) => format!("{} and {} are parallel", e(a), e(b)),
        ConKind::Square(a, b) => format!("{} and {} are square", e(a), e(b)),
        ConKind::Inline(a, b) => format!("{} and {} are in line", e(a), e(b)),
        ConKind::Tangent(a, b) => format!("{} and {} touch smoothly", e(a), e(b)),
        ConKind::Curvature(a, b) => format!("{} and {} bend equally where they meet", e(a), e(b)),
        ConKind::Equal(a, b) => format!("{} and {} are equal", e(a), e(b)),
        ConKind::Concentric(a, b) => format!("{} and {} share a centre", e(a), e(b)),
    }
}
/// Up to three facts in one sentence. Nothing if there are more, since nobody would read them.
pub fn facts(sk: &Sketch, n: &Names, ids: &[ConId]) -> String {
    let mut l: Vec<String> = vec![];
    for c in ids.iter().filter_map(|id| sk.constraint(*id)).filter(|c| !c.quiet && (is_size(c) || is_rule(sk, c))) { let s = fact(sk, n, c); if !l.contains(&s) { l.push(s); } }
    match &l[..] { [] => String::new(), [a] => format!("{}.", cap(a)), [a, b] => format!("{} and {b}.", cap(a)), [a, b, c] => format!("{}, {b} and {c}.", cap(a)), _ => String::new() }
}

/// How a rule that makes sense stands with what holds already.
#[derive(Clone, Debug)]
pub enum How { /** It works. */ Fine(Sketch, Vec<ConId>), /** It holds already, as a rule of its own. */ Has(ConId), /** It is so already, because of others. */ So(Vec<ConId>), /** It fights, but there is a way out. */ No(Fight) }
#[derive(Clone, Debug)]
pub struct Offer { pub wish: Wish, pub how: How }
/// Two rules that say the same, whichever thing was picked first.
fn alike(a: &ConKind, b: &ConKind) -> bool {
    if a == b { return true; }
    use ConKind as K;
    match (*a, *b) {
        (K::Parallel(a, b), K::Parallel(c, d)) | (K::Square(a, b), K::Square(c, d)) | (K::Inline(a, b), K::Inline(c, d)) | (K::Tangent(a, b), K::Tangent(c, d)) | (K::Curvature(a, b), K::Curvature(c, d)) | (K::Equal(a, b), K::Equal(c, d)) | (K::Concentric(a, b), K::Concentric(c, d)) | (K::Apart(a, b), K::Apart(c, d)) | (K::Angle(a, b), K::Angle(c, d)) => a == d && b == c,
        (K::Together(a, b), K::Together(c, d)) | (K::Level(Span::Points(a, b)), K::Level(Span::Points(c, d))) | (K::Upright(Span::Points(a, b)), K::Upright(Span::Points(c, d))) => a == d && b == c,
        (K::Alike(a, b, l), K::Alike(c, d, m)) => a == d && b == c && l == m,
        (K::Dist { p: a, q: b, along: x }, K::Dist { p: c, q: d, along: y }) => a == d && b == c && x == y,
        _ => false,
    }
}
/// The constraint that is there already for this, if there is one.
pub fn there<'a>(sk: &'a Sketch, k: &ConKind) -> Option<&'a Constraint> { sk.constraints().iter().find(|c| alike(&c.kind, k)) }
pub fn offers(sk: &Sketch, n: &Names, sel: &[Thing], at: Point2) -> Vec<Offer> {
    asks(sk, sel).into_iter().filter_map(|w| {
        let how = match attempt(sk, &w.cons) {
            Tried::Fine(t, ids) => How::Fine(t, ids),
            Tried::Already(by) => rules(sk).find(|c| w.cons.iter().any(|k| alike(&c.kind, &k.kind))).map_or(How::So(by), |c| How::Has(c.id)),
            Tried::No(r) => { let f = Fight::new(sk, n, w.name.into(), &w.cons, &r, at); if f.ways.is_empty() { return None; } How::No(f) }
        };
        Some(Offer { wish: w, how })
    }).collect()
}

// ---- where the marks of a rule stand ----

/// Marks at the same place stand in a row.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Spot { Ent(EntityId), Point(PointId), Joint(PointId), Touch(ConId) }
/// A place, and the way out from it. Up is positive.
#[derive(Clone, Copy, Debug)]
pub struct Anchor { pub key: Spot, pub at: Point2, pub n: Vec2 }
/// Where two curves come nearest to each other.
fn touch(g: &Piece, h: &Piece) -> Point2 {
    let (g, h) = if g.is_free() { (g, h) } else { (h, g) };
    let far = |t: f64| h.distance(g.at(t).0);
    let mut t = (0..=96).map(|i| i as f64 / 96.0).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(0.0);
    let mut w = 1.0 / 96.0;
    while w > 1e-7 { let l = [(t - w).max(0.0), t, (t + w).min(1.0)]; t = l.into_iter().min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(t); w *= 0.6; }
    g.at(t).0
}
/// At the middle of a line, beside a point, or at the corner a rule is about. `side` tells on which side of a line there is room.
pub fn anchors(sk: &Sketch, c: &Constraint, side: &dyn Fn(EntityId) -> f64) -> Vec<Anchor> {
    const BESIDE: Vec2 = Vec2 { x: 0.74, y: 0.67 };
    let on = |id: EntityId| -> Option<Anchor> {
        if id.axis().is_some() { return None; }
        let g = sk.piece(id)?;
        if g.is_line() { return Some(Anchor { key: Spot::Ent(id), at: (g.start() + g.end()) * 0.5, n: ahead(g.start(), g.end()).perp() * side(id) }); }
        if g.is_free() { let (at, d) = g.at(0.5); return Some(Anchor { key: Spot::Ent(id), at, n: d.perp() }); }
        let c = sk.point(sk.entity(id)?.centre()?)?;
        let at = if g.is_full() { c + Vec2::new(-0.707, 0.707) * sk.radius(id)? } else { g.at(0.5).0 };
        Some(Anchor { key: Spot::Ent(id), at, n: ahead(at, c) })
    };
    let at = |p: PointId| Some(Anchor { key: Spot::Point(p), at: sk.point(p)?, n: BESIDE });
    let many = |l: &[Option<Anchor>]| l.iter().flatten().copied().collect::<Vec<_>>();
    match c.kind {
        ConKind::Level(Span::Points(p, q)) | ConKind::Upright(Span::Points(p, q)) | ConKind::Together(p, q) | ConKind::Alike(p, q, _) => many(&[at(p), at(q)]),
        ConKind::Fix(p) | ConKind::On(p, _) | ConKind::Middle(p, _) => many(&[at(p)]),
        ConKind::Level(Span::Line(e)) | ConKind::Upright(Span::Line(e)) => many(&[on(e)]),
        ConKind::Concentric(a, _) => many(&[sk.entity(a).and_then(|e| e.centre()).and_then(at)]),
        ConKind::Tangent(a, b) | ConKind::Curvature(a, b) | ConKind::Square(a, b) => {
            let (Some(x), Some(y)) = (sk.entity(a), sk.entity(b)) else { return vec![] };
            let smooth = !matches!(c.kind, ConKind::Square(..));
            // at the corner where both meet
            let joint = x.ends().and_then(|l| l.into_iter().find(|p| y.ends().is_some_and(|m| m.contains(p))));
            if let Some(p) = joint && let Some(z) = sk.point(p) {
                let away = |e: &Entity| e.ends().and_then(|[a, b]| sk.point(if a == p { b } else { a })).map_or(Vec2::ZERO, |q| ahead(z, q));
                let bow = if smooth { [&x, &y].iter().find_map(|e| e.centre()).and_then(|c| sk.point(c)) } else { None };
                let n = match bow { Some(m) => ahead(z, m), None => (away(&x) + away(&y)).normalized().unwrap_or(BESIDE) };
                return vec![Anchor { key: Spot::Joint(p), at: z, n }];
            }
            if !smooth { return many(&[on(a), on(b)]); }
            if (x.is_curve() || y.is_curve()) && let (Some(g), Some(h)) = (curve(sk, a), curve(sk, b)) { return vec![Anchor { key: Spot::Touch(c.id), at: touch(&g, &h), n: BESIDE }]; }
            // where a line touches a circle, or two circles each other
            let (l, r) = if x.is_line() { (a, b) } else { (b, a) };
            let (Some(f), Some(m)) = (curve(sk, l), sk.entity(r).and_then(|e| e.centre()).and_then(|p| sk.point(p))) else { return vec![] };
            let at = if f.is_line() { f.foot(m) } else { let o = sk.entity(l).and_then(|e| e.centre()).and_then(|p| sk.point(p)).unwrap_or(m); m + ahead(m, o) * sk.radius(r).unwrap_or(0.0) };
            vec![Anchor { key: Spot::Touch(c.id), at, n: BESIDE }]
        }
        ConKind::Parallel(a, b) | ConKind::Inline(a, b) | ConKind::Equal(a, b) => many(&[on(a), on(b)]),
        _ => vec![],
    }
}
