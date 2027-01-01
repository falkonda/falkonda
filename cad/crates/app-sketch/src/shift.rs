//! Moving, turning and scaling what is drawn, or a copy of it. What holds it together goes along.

use ecad_say::{Said, say};
use crate::model::{Axis, Ask, ConId, ConKind as K, Constraint, Entity, EntityId, NO_NUMBER, PointId, Sketch, Span};
use crate::words::{Refusal, num, say};
use kern_math::{Point2, Vec2};
use std::sync::Arc;

/// Where things go: first larger or smaller and turned about a place, then moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shift {
    pub by: Vec2,
    /// To the left, in degrees.
    pub turn: f64,
    /// 1 keeps their size.
    pub size: f64,
    pub about: Point2,
}
impl Default for Shift { fn default() -> Self { Self { by: Vec2::ZERO, turn: 0.0, size: 1.0, about: Point2::ZERO } } }
impl Shift {
    pub fn by(x: f64, y: f64) -> Self { Self { by: Vec2::new(x, y), ..Self::default() } }
    /// Where a place goes.
    pub fn at(&self, p: Point2) -> Point2 {
        let q = self.turn.rem_euclid(360.0);
        // quarters are exact
        let (s, c) = if q == 0.0 { (0.0, 1.0) } else if q == 90.0 { (1.0, 0.0) } else if q == 180.0 { (0.0, -1.0) } else if q == 270.0 { (-1.0, 0.0) } else { q.to_radians().sin_cos() };
        let v = (p - self.about) * self.size;
        self.about + Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c) + self.by
    }
    pub fn is_nothing(&self) -> bool { self.by == Vec2::ZERO && self.turn.rem_euclid(360.0) == 0.0 && self.size == 1.0 }
    /// How many quarters it turns, if it is nothing else.
    fn quarters(&self) -> Option<i64> { let q = self.turn / 90.0; ((q - q.round()).abs() < 1e-12).then_some((q.round() as i64).rem_euclid(4)) }
}

/// What a move has done.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shifted {
    /// The things that were moved, or their copies in the same order.
    pub ents: Vec<EntityId>,
    /// Every thing that went along, with what it is now. That is another one only for a copy.
    pub all: Vec<(EntityId, EntityId)>,
    /// Rules that could not go along: they held a direction, or something else that stays.
    pub dropped: usize,
    /// Sizes to what stays, which have another number now.
    pub changed: usize,
}

const HELD: Said = say!("Something of it follows the part. Let go of the original first, or make a copy.");

impl Sketch {
    /// Moves, turns or scales things, or makes a copy of them there. All else stays where it is, also what shared a point with them.
    ///
    /// Their own rules and sizes go along. A level line that is turned gets an angle instead, and the others of its kind keep square or
    /// parallel to it. Sizes to other things take their new number, and other rules that are not true any more go. The sizes of a copy
    /// follow those of the original, unless it is larger or smaller.
    pub fn shift(&mut self, ids: &[EntityId], m: &Shift, copy: bool) -> Result<Shifted, Refusal> {
        if ![m.by.x, m.by.y, m.turn, m.size, m.about.x, m.about.y].iter().all(|v| v.is_finite()) { return Err(say(NO_NUMBER)); }
        if !(m.size > 1e-6) { return Err(say(say!("It needs a size of more than zero."))); }
        let mut set: Vec<EntityId> = vec![];
        for &id in ids { if let Some(e) = self.drawn(id) { for e in std::iter::once(id).chain(self.help_of(&e.what)) { if !set.contains(&e) { set.push(e); } } } }
        // copies at a distance go along with what they run beside
        if !copy { for e in &self.ents { if e.what.beside().and_then(|b| b.of).is_some_and(|o| set.contains(&o)) && !set.contains(&e.id) { set.push(e.id); } } }
        set.sort();
        if set.is_empty() { return Err(say(say!("Pick what to move."))); }
        let mut t = self.clone();

        // the points: those that nothing else uses move themselves
        let mut twin: Vec<Option<PointId>> = vec![None; self.pts.len()];
        let mut others = vec![copy; self.pts.len()];
        for e in self.ents.iter().filter(|e| set.binary_search(&e.id).is_err()) { for p in e.what.points() { others[p.0 as usize] = true; } }
        others[0] = true;
        for e in set.iter().filter_map(|&e| self.drawn(e)) {
            for p in e.what.points() {
                if twin[p.0 as usize].is_some() { continue; }
                let to = m.at(self.pt(p));
                self.check(to)?;
                if !copy && p != PointId::ORIGIN && self.is_fixed(p) { return Err(say(HELD)); }
                twin[p.0 as usize] = Some(if others[p.0 as usize] { t.push(to) } else { t.pts[p.0 as usize] = to; p });
            }
        }
        let there = |p: PointId| twin.get(p.0 as usize).copied().flatten();
        // the things
        let mut new: Vec<(EntityId, EntityId)> = vec![];
        for &id in &set {
            let Some(e) = self.drawn(id) else { continue };
            let mut what = e.what.map(|p| there(p).unwrap_or(p));
            if let Entity::Circle { r, .. } = &mut what { *r *= m.size; crate::model::check_size(*r)?; }
            if let Entity::Beside(b) = &mut what {
                let b = Arc::make_mut(b);
                b.r *= m.size;
                if copy { b.of = b.of.and_then(|o| new.iter().find(|n| n.0 == o)).map(|n| n.1); } else if b.of.is_some_and(|o| set.binary_search(&o).is_err()) { b.of = None; }
            }
            if copy { new.push((id, t.put(what, e.help))); } else { if let Some(i) = t.index(id) { t.ents[i].what = what; } new.push((id, id)); }
        }
        let made = |e: EntityId| new.binary_search_by_key(&e, |n| n.0).ok().map(|i| new[i].1);

        // what holds them
        let mut out = Shifted { ents: ids.iter().filter_map(|&e| made(e)).collect(), ..Shifted::default() };
        let old = if copy { self.cons.clone() } else { std::mem::take(&mut t.cons) };
        let (mut sizes, mut lead): (Vec<(ConId, ConId)>, Option<(EntityId, bool)>) = (vec![], None);
        let near = 1e-7 * t.size();
        let mut later = vec![];
        for c in &old {
            let refs = c.kind.entities().map(|e| set.binary_search(&e).is_ok()).chain(c.kind.points().map(|p| there(p).is_some()));
            let (any, all) = refs.fold((false, true), |(any, all), r| (any || r, all && r));
            if !any { if !copy { t.cons.push(c.clone()); } continue; }
            // a copy that is not turned runs the way the original does, also beside what stays
            let way = copy && !all && !c.driven && m.quarters() == Some(0) && matches!(c.kind, K::Angle(..) | K::Parallel(..) | K::Square(..));
            if !all && !way {
                if !copy { later.push(c.clone()); }
                continue;
            }
            if copy && (matches!(c.kind, K::Fix(_)) || c.driven && c.kind.is_size()) { continue; }
            let Some(kind) = c.kind.map(there, |e| made(e).or(way.then_some(e))) else { continue };
            let kind = match Self::turned(kind, m, &t, &mut lead) { Some(Ok(k)) => k, Some(Err(ask)) => { if let Some(a) = ask { t.bind(a); } else { out.dropped += 1; } continue; } None => { out.dropped += 1; continue; } };
            let id = if copy { ConId(t.new_number()) } else { c.id };
            let mut n = Constraint { id, kind, ..c.clone() };
            if kind.is_size() && !matches!(kind, K::Angle(..)) && m.size != 1.0 {
                n.value *= m.size;
                n.text = n.text.map(|s| format!("({s})*{}", num(m.size)));
            }
            // which way it was counted turns as well
            if matches!(kind, K::Dist { along: Some(_), .. }) { n.side = None; }
            if copy {
                n.name = None;
                if kind.is_size() {
                    sizes.push((c.id, id));
                    let own = c.leader.and_then(|l| sizes.iter().find(|s| s.0 == l)).map(|s| s.1);
                    // an angle is the same however large it is
                    n.leader = if m.size == 1.0 || matches!(kind, K::Angle(..)) { Some(c.leader.unwrap_or(c.id)) } else { own };
                    if n.leader.is_some() { n.text = None; }
                }
            }
            t.cons.push(n);
        }
        // between them and what stays: a size takes its new number, a rule stays if it is still true
        for mut c in later {
            let kept = std::mem::take(&mut t.cons);
            t.cons = vec![Constraint { leader: None, driven: false, ..c.clone() }];
            let fine = t.refuse(&c.kind, None).is_none() && t.off() < near;
            t.cons = kept;
            if fine { t.cons.push(c); continue; }
            let now = t.measure_with(&c.kind, None).filter(|v| c.kind.is_size() && *v > 1e-6);
            match now {
                Some(v) if c.driven => { c.value = v; c.side = None; t.cons.push(c); }
                Some(v) => { out.changed += 1; t.cons.push(Constraint { value: v, text: None, side: None, leader: None, ..c }); }
                None => out.dropped += 1,
            }
        }
        // whoever took its number from a size that has another one now, or that went
        t.cons.sort_by_key(|c| c.id);
        let values: Vec<(ConId, f64)> = t.cons.iter().map(|c| (c.id, c.value)).collect();
        for c in &mut t.cons { if let Some(l) = c.leader && values.iter().find(|v| v.0 == l).is_none_or(|v| (v.1 - c.value).abs() > 1e-9) { c.leader = None; } }
        t.remove(&[], &[]);
        let want: Vec<(PointId, Point2)> = new.iter().filter_map(|n| t.entity(n.1)).flat_map(|e| e.points()).map(|p| (p, t.pt(p))).collect();
        if !t.solve().ok || want.iter().any(|&(p, q)| t.pt(p).dist(q) > 1e-4 * t.size().min(1e3)) { return Err(say(say!("The rest of the sketch does not allow this."))); }
        *self = t;
        out.all = new;
        Ok(out)
    }

    /// Puts a copy of things there, without any rules, under numbers that the caller gives. They have to be larger than all that are there, and to grow.
    /// For copies that are never changed by hand, such as those of a pattern.
    pub fn stamp(&mut self, ids: &[EntityId], m: &Shift, number: impl Fn(usize) -> u32) -> Result<(), Refusal> {
        let mut twin: std::collections::HashMap<PointId, PointId> = Default::default();
        for (i, &id) in ids.iter().enumerate() {
            let Some(e) = self.drawn(id).cloned() else { continue };
            for p in e.what.points() {
                if twin.contains_key(&p) { continue; }
                let to = m.at(self.pt(p));
                self.check(to)?;
                twin.insert(p, self.push(to));
            }
            let mut what = e.what.map(|p| twin.get(&p).copied().unwrap_or(p));
            if let Entity::Circle { r, .. } = &mut what { *r *= m.size; }
            if let Entity::Beside(b) = &mut what { let b = Arc::make_mut(b); (b.r, b.of) = (b.r * m.size, None); }
            let id = EntityId(number(i));
            if self.ents.last().is_some_and(|l| l.id >= id) { return Err(say(NO_NUMBER)); }
            self.ents.push(crate::model::Drawn { id, what, help: e.help });
        }
        Ok(())
    }

    /// What becomes of a rule when all it speaks of is turned. An `Ask` is something new in its place, `None` in it means it goes.
    #[allow(clippy::type_complexity)]
    fn turned(k: K, m: &Shift, t: &Self, lead: &mut Option<(EntityId, bool)>) -> Option<Result<K, Option<Ask>>> {
        let odd = m.quarters().map(|q| q % 2 == 1);
        let level = match k { K::Level(_) => true, K::Upright(_) => false, K::Dist { along: Some(_), .. } => true, _ => return Some(Ok(k)) };
        match odd {
            Some(false) => Some(Ok(k)),
            Some(true) => Some(Ok(match k { K::Level(s) => K::Upright(s), K::Upright(s) => K::Level(s), K::Dist { p, q, along } => K::Dist { p, q, along: along.map(|a| if a == Axis::X { Axis::Y } else { Axis::X }) }, k => k })),
            None => {
                let (K::Level(Span::Line(e)) | K::Upright(Span::Line(e))) = k else { return Some(Err(None)) };
                let Some((first, was)) = *lead else {
                    *lead = Some((e, level));
                    let kind = K::Angle(EntityId::X, e);
                    let side = t.corner_of(&kind, None, None);
                    return Some(Err(Some(Ask { side, ..Ask::from(kind).value(t.measure_with(&kind, side)?) })));
                };
                Some(Ok(if was == level { K::Parallel(first, e) } else { K::Square(first, e) }))
            }
        }
    }
}
