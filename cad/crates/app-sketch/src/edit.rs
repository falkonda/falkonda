//! Adding constraints and changing sizes: tried on a copy first, and refused in words when something is in the way.

use ecad_say::{Said, say};
use crate::clash::{Quarrel, best, cannot, certain, enough, quarrel, smallest, suspects};
use crate::equations::{Job, System};
use crate::model::{Ask, ConId, ConKind as K, Constraint, Entity, EntityId, FAR, LEAST, NO_NUMBER, PointId, SIZE_GONE, Sketch, Span, TOO_FAR, TOO_SMALL};
use crate::state::Analysis;
use crate::words::{Refusal, num, say};

/// What came of adding a constraint.
#[derive(Clone, Debug, PartialEq)]
pub enum Added {
    /// It holds. `moved` is how far the point that moved most went, in mm.
    Holds { id: ConId, moved: f64 },
    /// A size that the others give already, because of `by`. It is there, follows the shape and only shows its number.
    Follows { id: ConId, value: f64, by: Vec<ConId> },
}

impl Added {
    pub fn id(&self) -> ConId { match *self { Self::Holds { id, .. } | Self::Follows { id, .. } => id } }
}

/// What the others say about a constraint already.
struct Known {
    /// They decide all of it.
    all: bool,
    /// They decide something else.
    off: bool,
    /// Who says so, by their places in the list.
    by: Vec<usize>,
}

const AXES_STAY: Said = say!("The axes stay where they are.");
const JOINT: Said = say!("Pick two curves that meet at an end. One of them has to be a free curve, like a spline.");
const TWO_POINTS: Said = say!("Pick two different points.");

impl Sketch {
    /// What is wrong with asking for this at all, in words. `None` if nothing is.
    pub(crate) fn refuse(&self, kind: &K, v: Option<f64>) -> Option<Said> {
        let e = |id: EntityId| self.entity(id);
        if kind.entities().any(|id| e(id).is_none()) { return Some(crate::model::GONE); }
        let line = |id| e(id).is_some_and(|e| e.is_line());
        let round = |id| e(id).is_some_and(|e| e.is_round());
        let curve = |id| e(id).is_some_and(|e| e.is_curve());
        // of a copy only its ends are on it, not the points of the original
        let own = |id, p: PointId| e(id).is_some_and(|e| if e.beside().is_some() { e.tips().any(|q| q == p) } else { e.points().any(|q| q == p) });
        let copy = |id| e(id).is_some_and(|e| e.beside().is_some());
        let centred = |id| e(id).is_some_and(|e| e.centre().is_some());
        let axis = |id: EntityId| id.axis().is_some();
        let point = |p: PointId| (p.0 as usize) < self.pts.len();
        let two = |p, q| point(p) && point(q) && p != q;
        let no = |bad: bool, why: Said| bad.then_some(why);
        let why = match *kind {
            K::Level(Span::Line(l)) | K::Upright(Span::Line(l)) => if line(l) { no(axis(l), AXES_STAY) } else { Some(say!("Pick a line or two points.")) },
            K::Level(Span::Points(p, q)) | K::Upright(Span::Points(p, q)) => no(!two(p, q), say!("Pick a line or two points.")),
            K::Together(p, q) => no(!two(p, q), TWO_POINTS),
            K::Fix(p) => no(!point(p), say!("Pick a point.")),
            K::On(p, l) if curve(l) => if !point(p) { Some(say!("Pick a point and a line or a circle.")) } else { no(own(l, p), say!("That point belongs to the curve already.")) },
            K::On(p, l) => if point(p) { no(e(l).and_then(|e| e.centre()) == Some(p), say!("The centre of a circle cannot lie on the circle.")) } else { Some(say!("Pick a point and a line or a circle.")) },
            K::Middle(_, l) if curve(l) => Some(say!("Pick a point and a line.")),
            K::Middle(p, l) => if !point(p) || axis(l) { Some(say!("Pick a point and a line.")) } else {
                no(e(l).is_some_and(|e| !matches!(e, Entity::Circle { .. }) && e.points().any(|q| q == p)), say!("An end of a line cannot be its middle."))
            },
            K::Parallel(a, b) | K::Square(a, b) | K::Inline(a, b) => if line(a) && line(b) && a != b { no(axis(a) && axis(b), AXES_STAY) } else { Some(say!("Pick two lines.")) },
            K::Tangent(a, b) if a != b && (curve(a) && (curve(b) || round(b) || line(b)) || curve(b) && (round(a) || line(a))) => None,
            K::Tangent(a, b) => if a != b && (round(a) && (round(b) || line(b)) || line(a) && round(b)) { None } else {
                Some(if line(a) && line(b) && a != b { say!("Two lines can only be in a row. Tangent needs a circle or an arc.") } else { say!("Pick a circle or an arc, and a line or another circle.") })
            },
            K::Curvature(a, b) => no(a == b || !curve(a) && !curve(b) || !(curve(a) || round(a) || line(a)) || !(curve(b) || round(b) || line(b)), JOINT),
            K::Equal(a, b) if a != b && copy(a) && copy(b) => None,
            K::Equal(a, b) => no(a == b || !(line(a) && line(b) && !axis(a) && !axis(b) || round(a) && round(b)), say!("Pick two lines, or two circles.")),
            K::Concentric(a, b) => no(a == b || !centred(a) || !centred(b), say!("Pick two circles or arcs.")),
            K::Alike(p, q, l) => no(!two(p, q) || !line(l), say!("Pick two points and the line between them.")),
            K::Len(l) => no(!line(l) || axis(l), say!("Pick a line.")),
            K::Dist { p, q, .. } => no(!two(p, q), TWO_POINTS),
            K::Gap(p, l) if curve(l) => no(!point(p) || own(l, p), say!("Pick a point and a line, or two lines.")),
            K::Gap(p, l) => no(!point(p) || !line(l), say!("Pick a point and a line, or two lines.")),
            K::Apart(a, b) if a != b && (copy(a) || copy(b)) => no(self.beside_each_other(a, b).is_none(), say!("The distance between two curves can only be set where one is a copy of the other.")),
            K::Apart(a, b) => no(a == b || !(line(a) && line(b) || round(a) && round(b)), say!("Pick a point and a line, or two lines.")),
            K::Dia(l) | K::Rad(l) => no(!round(l), say!("Pick a circle or an arc.")),
            K::Angle(a, b) => no(!line(a) || !line(b) || a == b || axis(a) && axis(b), say!("Pick two lines.")),
        };
        if why.is_some() || !kind.is_size() { return why; }
        let v = v?;
        if !v.is_finite() { return Some(NO_NUMBER); }
        if matches!(kind, K::Angle(..)) { return no(v.abs() > FAR, say!("That angle is far too large.")); }
        if v.abs() > FAR { return Some(TOO_FAR); }
        // a minus only makes sense where a size has two sides
        no(!(v >= LEAST || matches!(kind, K::Gap(..) | K::Apart(..)) && v.abs() >= LEAST || matches!(kind, K::Dist { along: Some(_), .. })), TOO_SMALL)
    }

    /// Numbers come in as people say them: an angle of 270 is 90 the other way round, and a minus means the other side.
    /// Gives the number without a sign, the side if that settles it, and whether it was turned round.
    fn tidy(&self, ask: &Ask, v: f64) -> (f64, Option<i8>, bool) {
        if matches!(ask.kind, K::Angle(..)) {
            let mut w = v % 360.0;
            if w > 180.0 { w -= 360.0; }
            if w < -180.0 { w += 360.0; }
            let side = if w < 0.0 { ask.side.filter(|&s| s != 0).or_else(|| self.corner_of(&ask.kind, ask.at, None)).map(|s| -s) } else { ask.side };
            return (w.abs(), side, false);
        }
        if v >= 0.0 { return (v, ask.side, false); }
        // the side it would be on without the minus
        let mut t = Self { cons: vec![], ..self.clone() };
        t.bind(Ask { value: Some(-v), ..ask.clone() });
        let mut s = System::default();
        s.compile(&t, &Job::default());
        match s.side[0] { Some(s) => (-v, Some(-s), true), None => (-v, ask.side, false) }
    }

    /// Adds a constraint without trying it: things stay where they are until the next [`Sketch::solve`]. For tools that know
    /// it holds. Only what makes no sense at all is refused.
    pub fn tie(&mut self, ask: impl Into<Ask>) -> Result<ConId, Refusal> {
        let mut ask: Ask = ask.into();
        ask.side = ask.side.filter(|&s| ask.kind.has_side(s));
        if !ask.kind.is_size() { (ask.value, ask.text, ask.name, ask.leader) = (None, None, None, None); }
        if let Some(l) = ask.leader {
            let l = self.constraint(l).filter(|l| l.kind.is_size() && l.leader.is_none()).ok_or_else(|| say(SIZE_GONE))?;
            if l.driven { return Err(say(say!("That size follows the others and has no number of its own to give."))); }
            (ask.value, ask.text) = (Some(l.value), None);
        }
        if let Some(why) = self.refuse(&ask.kind, ask.value) { return Err(say(why)); }
        // whether two things meet only other constraints can tell, which may still be missing where a text is read
        if let K::Curvature(a, b) = ask.kind { if self.meeting(a, b).is_empty() { return Err(say(JOINT)); } self.ready_for(&ask.kind); }
        let mut flip = false;
        if let Some(v) = ask.value {
            let (v, side, turned) = self.tidy(&ask, v);
            (ask.value, ask.side, flip) = (Some(v), side, turned);
        }
        let id = self.bind(ask);
        if let Some(c) = self.cons.last_mut() { c.flip = flip; }
        Ok(id)
    }

    /// Adds a constraint and moves things the least possible way until it holds.
    ///
    /// A size that the others give already is added as one that follows. What cannot hold is refused, with who is in the way.
    pub fn add(&mut self, ask: impl Into<Ask>) -> Result<Added, Refusal> {
        let ask = ask.into();
        let mut t = self.clone();
        t.ready_for(&ask.kind);
        let id = t.tie(ask)?;
        let i = t.cons.len() - 1;
        let (kind, size) = (t.cons[i].kind, t.cons[i].kind.is_size());
        let Known { all, off, mut by } = t.known(i);
        if all && !off && let Some(l) = enough(&t, &by, Some(i), |t, i| i.is_some_and(|i| { let k = t.known(i); k.all && !k.off })) { by = l; }
        let ids = |l: &[usize]| l.iter().map(|&k| self.cons[k].id).collect::<Vec<_>>();
        let names = |l: &[usize]| self.listed(l.iter().map(|&k| &self.cons[k]));
        let value = self.measure_with(&kind, t.cons[i].side);
        if all && !off { // nothing new
            if let Some(value) = value {
                let by = ids(&by);
                let c = &mut t.cons[i];
                (c.driven, c.value, c.flip, c.leader) = (true, value, false, None);
                *self = t;
                return Ok(Added::Follows { id, value, by });
            }
            let why = if by.is_empty() { say!("This is already so.") } else { say!("This is already so, because of {}.", names(&by)) };
            return Err(Refusal { why, clash: ids(&by), already: true, ..Refusal::default() });
        }
        if off {
            let l = t.blame(Quarrel { by: smallest(&t, &by, i, size), what: Some(i), ..Quarrel::default() }, i, None);
            let Some(v) = value.filter(|_| l.what == Some(i)) else { return Err(cannot(&t, &l, Some(i))) };
            let now = Said::measure(num(v) + if matches!(kind, K::Angle(..)) { "°" } else { "" });
            let why = if l.by.is_empty() { say!("This is {now} and cannot change.") } else { say!("This is already {now}, because of {}. Change one of them instead.", names(&l.by)) };
            return Err(Refusal { why, clash: ids(&l.by), value: Some(v), ..Refusal::default() });
        }
        let (t, moved) = t.reach(i, None).map_err(|flat| t.no(flat, i, None))?;
        *self = t;
        Ok(Added::Holds { id, moved })
    }

    /// A spline that is to be tangent to something at one of its points gets a handle there: then only that turns, and no point has to give way.
    fn ready_for(&mut self, kind: &K) {
        if let K::Curvature(a, b) = *kind {
            // it says all a tangent says and more
            self.cons.retain(|c| !matches!(c.kind, K::Tangent(e, f) if [e, f] == [a, b] || [f, e] == [a, b]));
            for (one, other) in [(a, b), (b, a)] {
                let Some(Entity::Spline(s)) = self.entity(one) else { continue };
                if s.is_through() && !s.is_closed() && let Some(p) = [s.pts[0], s.pts[s.count() - 1]].into_iter().find(|p| self.meeting(one, other).contains(p)) { let _ = self.set_bend(one, p, true); }
            }
            return;
        }
        let K::Tangent(a, b) = *kind else { return };
        for (one, other) in [(a, b), (b, a)] {
            let (Some(Entity::Spline(s)), Some(o)) = (self.entity(one), self.entity(other)) else { continue };
            if !s.is_through() { continue; }
            // the points of the other thing: its ends, those a spline runs through, and what is held on it
            let mut on: Vec<PointId> = match &o { Entity::Spline(o) if o.is_through() => o.pts[..o.count()].to_vec(), o => o.tips().collect() };
            on.extend(self.cons.iter().filter_map(|c| match c.kind { K::On(p, e) if e == other => Some(p), _ => None }));
            let on: Vec<PointId> = on.into_iter().flat_map(|p| self.joined(p)).collect();
            if let Some(&p) = s.pts[..s.count()].iter().find(|p| on.contains(p)) { let _ = self.set_handle(one, p, true); }
        }
    }

    fn known(&self, i: usize) -> Known {
        let mut s = System::default();
        s.compile(self, &Job::default());
        let its = s.first[i] as usize..s.first[i + 1] as usize;
        let late: Vec<bool> = (0..s.eqs.len()).map(|e| its.contains(&e)).collect();
        let a = Analysis::new(&mut s, Some(&late));
        s.look_all(false);
        let mine: Vec<usize> = its.filter(|&e| !s.eqs[e].quiet || self.cons[i].quiet).collect();
        let known: Vec<_> = mine.iter().map(|&e| a.repeat.iter().find(|q| q.eq as usize == e && q.real)).collect();
        Known {
            all: !mine.is_empty() && known.iter().all(Option::is_some),
            off: known.iter().zip(&mine).any(|(q, &e)| q.is_some() && s.c[e].abs() > 1e-6 * s.size),
            by: Analysis::because(&s, known.iter().flatten().copied(), i),
        }
    }

    /// Solves after constraint number `i` changed, and says how far things moved. `old` is what it was before: a long way from there
    /// goes in smaller steps. If it only does with something shrunk to nothing, the error says what that is.
    fn reach(&self, i: usize, old: Option<&Constraint>) -> Result<(Self, f64), Option<&'static str>> {
        let mut t = self.clone();
        let flat = match best(self, None, i, false) { Ok(s) => { let moved = s.keep(&mut t); return Ok((t, moved)); } Err(flat) => flat };
        if let Some(old) = old && flat.is_none() && old.side == self.cons[i].side && suspects(self, None, Some(i)).far {
            let (from, goal) = (old.value, self.cons[i].value);
            t.cons[i].flip = old.flip;
            if (1..=12).all(|k| { t.cons[i].value = from + (goal - from) * f64::from(k) / 12.0; t.solve().ok }) { let moved = self.farthest(&t); return Ok((t, moved)); }
        }
        Err(flat)
    }

    /// Why constraint number `i` cannot hold, after [`Sketch::reach`] found no way.
    fn no(&self, flat: Option<&'static str>, i: usize, old: Option<&Constraint>) -> Refusal {
        let q = if flat.is_none() { quarrel(self, None, Some(i)) } else { Quarrel { by: smallest(self, &[], i, false), what: Some(i), flat, far: false } };
        cannot(self, &self.blame(q, i, old), Some(i))
    }
    /// Names only those who are in the way of constraint number `i` all by themselves: it is refused in the same way with only them.
    fn blame(&self, q: Quarrel, i: usize, old: Option<&Constraint>) -> Quarrel {
        certain(self, q, Some(i), |t, i| i.is_some_and(|i| {
            if old.is_none() { let k = t.known(i); if k.off || k.all { return k.off; } }
            t.reach(i, old).is_err()
        }))
    }

    /// Changes the number of a size, and says how far things moved. A sum that was typed for it goes.
    ///
    /// A size that follows the others holds again if that is possible, and one that takes its number from another changes that one.
    pub fn set(&mut self, id: ConId, v: f64) -> Result<f64, Refusal> { self.change(id, v, None) }
    /// The same with the sum that was typed for the number.
    pub fn set_sum(&mut self, id: ConId, v: f64, text: impl Into<String>) -> Result<f64, Refusal> { self.change(id, v, Some(text.into())) }

    fn change(&mut self, id: ConId, v: f64, text: Option<String>) -> Result<f64, Refusal> {
        let id = self.constraint(id).and_then(|c| c.leader).unwrap_or(id);
        let Some(i) = self.con_index(id).filter(|&i| self.cons[i].kind.is_size()) else { return Err(say(SIZE_GONE)) };
        let old = &self.cons[i];
        let ask = Ask { kind: old.kind, value: Some(v), text, name: old.name.clone(), side: old.side, at: None, quiet: old.quiet, leader: None };
        let mut t = self.clone();
        if old.driven {
            let mut c = t.cons.remove(i);
            let text = ask.text.clone();
            let moved = match t.add(ask)? {
                Added::Holds { moved, .. } => { if let Some(new) = t.cons.pop() { c = crate::model::Constraint { id, ..new }; } moved }
                Added::Follows { .. } => { t.cons.pop(); c.text = text; 0.0 }
            };
            t.cons.insert(i, c);
            t.n = self.n;
            let (holds, v, mut more) = (!t.cons[i].driven, t.cons[i].value, false);
            for c in t.cons.iter_mut().filter(|c| holds && c.leader == Some(id)) { (c.driven, c.value, more) = (false, v, true); }
            if more { // those that share its number hold again too
                if !t.solve().ok { return Err(t.state().clash.unwrap_or_else(|| say(say!("This does not fit here.")))); }
                return Ok(self.become_solved(t));
            }
            *self = t;
            return Ok(moved);
        }
        if let Some(why) = self.refuse(&ask.kind, Some(v)) { return Err(say(why)); }
        let (goal, side, flip) = self.tidy(&ask, v);
        let c = &mut t.cons[i];
        (c.value, c.side, c.flip, c.text) = (goal, side, flip, ask.text);
        let (t, moved) = t.reach(i, Some(old)).map_err(|flat| t.no(flat, i, Some(old)))?;
        *self = t;
        Ok(moved)
    }

    /// How far the point that moved most is from here in a changed copy.
    fn farthest(&self, t: &Self) -> f64 { t.pts.iter().zip(&self.pts).fold(0.0, |m: f64, (p, q)| m.max(p.dist(*q))) }
    /// Takes over a solved copy and says how far its points are from here.
    fn become_solved(&mut self, t: Self) -> f64 {
        let moved = self.farthest(&t);
        *self = t;
        moved
    }

    /// Changes several sizes at once and says how far things moved, for when a number changed that their sums use. The sums stay.
    /// Sizes that follow others or take their number from another, and those that are not there, are left out.
    pub fn set_all(&mut self, list: &[(ConId, f64)]) -> Result<f64, Refusal> {
        let list: Vec<(usize, f64)> = list.iter().filter_map(|&(id, v)| self.con_index(id).map(|i| (i, v))).filter(|&(i, _)| self.cons[i].kind.is_size() && !self.cons[i].driven && self.cons[i].leader.is_none()).collect();
        for &(i, v) in &list { if let Some(why) = self.refuse(&self.cons[i].kind, Some(v)) { return Err(say(why)); } }
        if let [(i, v)] = list[..] {
            let (id, text) = (self.cons[i].id, self.cons[i].text.clone());
            return match text { Some(text) => self.set_sum(id, v, text), None => self.set(id, v) };
        }
        let mut t = self.clone();
        for &(i, v) in &list {
            let c = &self.cons[i];
            let (v, side, flip) = self.tidy(&Ask { side: c.side, ..Ask::from(c.kind) }, v);
            (t.cons[i].value, t.cons[i].side, t.cons[i].flip) = (v, side, flip);
        }
        let mut u = t.clone();
        if u.solve().ok { return Ok(self.become_solved(u)); }
        // a long way goes in smaller steps
        let straight = list.iter().all(|&(i, _)| t.cons[i].side == self.cons[i].side);
        let mut u = self.clone();
        if straight && (1..=12).all(|k| {
            for &(i, _) in &list { let (a, b) = (self.cons[i].value, t.cons[i].value); u.cons[i].value = a + (b - a) * f64::from(k) / 12.0; }
            u.solve().ok
        }) { return Ok(self.become_solved(u)); }
        Err(t.state().clash.unwrap_or_else(|| say(say!("These sizes do not fit together."))))
    }
}
