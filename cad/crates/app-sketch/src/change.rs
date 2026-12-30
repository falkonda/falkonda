//! Changing what is drawn: rounds, cuts, copies at a distance and mirror images. Each is tried on a copy first.

use crate::curve::Recipe;
use crate::geom::{Exact, Piece, area, left_of, meet, meets, wrap};
use crate::model::{ConId, ConKind as K, Constraint, Entity, EntityId, LEAST, NO_NUMBER, PointId, Sketch, Spline, TOO_SMALL};
use crate::shapes::{Made, check_way, led};
use crate::words::{Refusal, num, say};
use kern_math::{Point2, Vec2};
use std::f64::consts::TAU;
use std::sync::Arc;

/// What a cut has done.
#[derive(Clone, Debug, PartialEq)]
pub struct Trimmed {
    /// The piece that went, as points to look at.
    pub piece: Vec<Point2>,
    /// What is left of it: nothing, the same thing, or that and a second one.
    pub ents: Vec<EntityId>,
    /// New points where it ends now.
    pub pts: Vec<PointId>,
    pub cons: Vec<ConId>,
    /// Constraints that made no sense any more.
    pub dropped: Vec<ConId>,
}

/// Where a cut begins or ends: the place along the piece, and what it is cut by.
#[derive(Clone, Copy)]
struct Cut { t: f64, p: Point2, by: EntityId }
/// The piece that a cut takes away, as points to look at, and the cuts it lies between.
type Taken = (Vec<Point2>, Option<Cut>, Option<Cut>);

/// What there is to a corner that is to be rounded.
enum Corner { Smooth, NoRoom, Round { p: Point2, q: Point2, m: Point2, left: bool } }

/// Centre and touching points of a round between `g`, which comes in, and `h`, which goes out.
fn round_in(g: &Piece, h: &Piece, r: f64) -> Corner {
    let ((c, u), (_, v)) = (g.at(1.0), h.at(0.0));
    let (left, d) = (u.cross(v) >= 0.0, u.dot(v));
    if d > 0.9998 { return Corner::Smooth; }
    let (b, side) = (v - u, if left { r } else { -r });
    let l = b.norm();
    let k = r / if l == 0.0 { 1.0 } else { l } / ((1.0 + d) / 2.0).max(1e-4).sqrt();
    let Some(m) = meet(g, h, side, side, c + b * k) else { return Corner::NoRoom };
    let (p, q) = (g.foot(m), h.foot(m));
    let (s, t) = (g.along(p), h.along(q));
    let fits = s > 1e-6 && s <= 1.0 + 1e-9 && (-1e-9..1.0 - 1e-6).contains(&t) && (p.dist(m) - r).abs() < 1e-6 * r && (q.dist(m) - r).abs() < 1e-6 * r;
    if fits { Corner::Round { p, q, m, left } } else { Corner::NoRoom }
}

impl Sketch {
    /// A point and all others that are held at the same place.
    pub(crate) fn joined(&self, p: PointId) -> Vec<PointId> {
        let mut l = vec![p];
        loop {
            let before = l.len();
            for c in &self.cons {
                let K::Together(a, b) = c.kind else { continue };
                match (l.contains(&a), l.contains(&b)) { (true, false) => l.push(b), (false, true) => l.push(a), _ => {} }
            }
            if l.len() == before { return l; }
        }
    }

    /// Rounds corners. The first gets the radius as a size, the others are kept equal to it. `pts` are both ends and the centre
    /// of each round.
    ///
    /// If something was measured to the sharp corner, that corner stays as a point. When there is no room, the refusal tells
    /// the largest radius there is room for.
    pub fn fillet(&mut self, corners: &[PointId], r: f64) -> Result<Made, Refusal> {
        if !r.is_finite() { return Err(say(NO_NUMBER)); }
        if !(r >= LEAST) { return Err(say("A radius has to be more than zero.")); }
        let mut t = self.clone();
        let (mut pts, mut first) = (vec![], None);
        for &p in corners {
            let same = t.joined(p);
            // the two things that meet here, and whether they begin here
            let mut l = vec![];
            for (i, e) in t.ents.iter().enumerate().filter(|(_, e)| !e.help) {
                for (begins, q) in e.what.ends().into_iter().flat_map(|[a, b]| [(true, a), (false, b)]) { if same.contains(&q) { l.push((i, begins)); } }
            }
            let two = if let [(i, a), (j, b)] = l[..] { (i != j).then_some([(i, a), (j, b)]) } else { None };
            let Some(two) = two else { return Err(say(if l.len() > 2 { "More than two lines meet here." } else { "Pick a corner where two lines meet." })) };
            let [(i, from_i), (j, from_j)] = two;
            let (Some(g), Some(h)) = (t.piece_of(&t.ents[i].what), t.piece_of(&t.ents[j].what)) else { continue };
            let (g, h) = (if from_i { g.flip() } else { g }, if from_j { h } else { h.flip() });
            let (p, q, m, left) = match round_in(&g, &h, r) {
                Corner::Round { p, q, m, left } => (p, q, m, left),
                Corner::Smooth => return Err(say("This corner is smooth already.")),
                Corner::NoRoom => {
                    let (mut a, mut b) = (0.0, r.min(200.0 * t.size())); // where two lines are nearly in a row, a big one fits
                    for _ in 0..40 { let m = (a + b) / 2.0; if let Corner::Round { .. } = round_in(&g, &h, m) { a = m; } else { b = m; } }
                    let a = (a * 100.0).floor() / 100.0;
                    return Err(if a > 0.0 { Refusal { most: Some(a), ..say(format!("There is room for a radius of up to {} here.", num(a))) } } else { say("There is no room for a round here.") });
                }
            };
            let (a, b, c) = (t.push(p), t.push(q), t.push(m));
            let (corner, sharp) = t.shorten(two, [a, b]);
            if sharp || t.still_meant(&same) {
                let drawn = t.ents.iter().any(|e| e.what.points().any(|q| q == corner));
                for (i, _) in two { t.bind(K::On(corner, t.ents[i].id)); }
                if !drawn { t.put(Entity::Dot { p: corner }, true); }
            }
            let id = t.put(if left { Entity::Arc { c, a, b } } else { Entity::Arc { c, a: b, b: a } }, false);
            t.bind(K::Tangent(t.ents[i].id, id));
            t.bind(K::Tangent(id, t.ents[j].id));
            match first {
                Some((e, _)) => { t.bind(K::Equal(e, id)); }
                None => first = Some((id, t.bind(K::Rad(id).value(r)))),
            }
            pts.extend([a, b, c]);
        }
        t.remove(&[], &[]);
        if !t.solve().ok { return Err(say("The rest of the sketch has no room for this round.")); }
        let made = Made { size: first.map(|f| f.1), ..t.since(self.n, pts) };
        *self = t;
        Ok(made)
    }

    /// Makes a curve end somewhere else: only its part from `t0` to `t1` is left, exactly as it lies there. `ends` are the points where it then
    /// begins and stops. A spline gets new points between them that pull it; a part of an ellipse keeps those of the ellipse.
    fn keep_part(&mut self, i: usize, [t0, t1]: [f64; 2], ends: [PointId; 2]) { self.ents[i].what = self.part_of(i, [t0, t1], ends); }
    fn part_of(&mut self, i: usize, [t0, t1]: [f64; 2], [p, q]: [PointId; 2]) -> Entity {
        let old = self.ents[i].what.clone();
        if let Entity::Ellipse { c, a, b, .. } = old { return Entity::Ellipse { c, a, b, ends: Some([p, q]) }; }
        let Some(Piece::Free(f)) = self.piece_of(&old).map(|g| g.part(t0, t1, self.pt(p), self.pt(q))) else { return old };
        let Exact::Spline { degree, knots, poles, weights } = f.exact() else { return old };
        let n = poles.len();
        let pts = (0..n).map(|k| if k == 0 { p } else if k + 1 == n { q } else { self.push(poles[k]) }).collect();
        Entity::Spline(Arc::new(Spline { pts, recipe: Recipe::Pulled { degree, knots, weights, closed: false } }))
    }

    /// Lets the two things at a corner end where the round begins. Lengths, middles and equal lengths that meant a whole line go
    /// on meaning it up to the sharp corner. Gives the point that was the corner, and whether anything was measured to it.
    fn shorten(&mut self, two: [(usize, bool); 2], new: [PointId; 2]) -> (PointId, bool) {
        let mut corner = PointId::ORIGIN;
        let mut lines = [None; 2];
        for (k, (i, begins)) in two.into_iter().enumerate() {
            let (id, is_line) = (self.ents[i].id, self.ents[i].what.is_line());
            let Some([a, b]) = self.ents[i].what.ends() else { continue };
            let (near, far) = if begins { (a, b) } else { (b, a) };
            if k == 0 { corner = near; }
            if let Entity::Spline(_) = self.ents[i].what {
                let t = self.piece(id).map_or(0.0, |g| g.nearest(self.pt(new[k])));
                let old = self.help_of(&self.ents[i].what);
                if begins { self.keep_part(i, [t, 1.0], [new[k], b]); } else { self.keep_part(i, [0.0, t], [a, new[k]]); }
                self.remove(&old, &[]);
                // the helper lines were drawn before this one: it may have moved up in the list
            } else { self.ents[i].what.set_end(begins, new[k]); }
            if is_line { lines[k] = Some((id, far)); }
        }
        let mut sharp = false;
        for (e, far) in lines.into_iter().flatten() {
            let mut whole = None;
            for k in 0..self.cons.len() {
                let kind = self.cons[k].kind;
                if !matches!(kind, K::Len(_) | K::Middle(..) | K::Equal(..)) || !kind.entities().any(|f| f == e) { continue; }
                sharp = true;
                self.cons[k].kind = if let K::Len(_) = kind { K::Dist { p: far, q: corner, along: None } } else {
                    let h = *whole.get_or_insert_with(|| self.put(Entity::Line { a: far, b: corner }, true));
                    kind.map(Some, |f| Some(if f == e { h } else { f })).unwrap_or(kind)
                };
            }
        }
        (corner, sharp)
    }

    /// Whether any of these points is held, drawn or measured to in some way.
    fn still_meant(&self, same: &[PointId]) -> bool {
        let drawn = |p: &PointId| self.ents.iter().any(|e| e.what.points().any(|q| q == *p));
        same.iter().any(|p| self.is_fixed(*p) || drawn(p)) || self.cons.iter().any(|c| !matches!(c.kind, K::Together(..)) && c.kind.points().any(|p| same.contains(&p)))
    }

    /// The piece of a line, a circle or an arc that a cut at this place would take away, as points to look at.
    pub fn trim_preview(&self, id: EntityId, at: Point2) -> Result<Vec<Point2>, Refusal> { self.cut_at(id, at).map(|c| c.0) }

    /// The piece under a place, and the cuts it lies between.
    fn cut_at(&self, id: EntityId, at: Point2) -> Result<Taken, Refusal> {
        let Some(g) = self.piece(id) else { return Err(say("Pick a line, a circle, an arc or a curve to cut.")) };
        self.check(at)?;
        let (tol, len, s, full) = (1e-6 * self.size(), g.length(), g.nearest(at), g.is_full());
        let mut cuts: Vec<Cut> = vec![];
        for o in self.ents.iter().filter(|o| o.id != id && !o.help) {
            let Some(h) = self.piece_of(&o.what) else { continue };
            cuts.extend(meets(&g, &h, tol).map(|p| Cut { t: if full { g.nearest(p) } else { g.along(p) }, p, by: o.id }));
            if h.is_full() { continue; }
            for p in [h.start(), h.end()] { if g.foot(p).dist(p) < tol && g.within(p, -tol) { cuts.push(Cut { t: g.nearest(p), p, by: o.id }); } }
        }
        // where a curve crosses itself
        for (s, e, p) in g.crosses_itself(tol) { cuts.extend([s, e].map(|t| Cut { t, p, by: id })); }
        cuts.retain(|c| full || c.t * len > 2.0 * tol && (1.0 - c.t) * len > 2.0 * tol);
        cuts.sort_by(|a, b| a.t.total_cmp(&b.t));
        let far: Vec<bool> = (0..cuts.len()).map(|i| i == 0 || (cuts[i].t - cuts[i - 1].t) * len > 2.0 * tol).collect();
        let mut far = far.into_iter();
        cuts.retain(|_| far.next() == Some(true));
        let (mut lo, mut hi) = (cuts.iter().copied().rfind(|c| c.t <= s), cuts.iter().copied().find(|c| c.t > s));
        if full { if cuts.len() > 1 { (lo, hi) = (lo.or(cuts.last().copied()), hi.or(cuts.first().copied())); } else { (lo, hi) = (None, None); } }
        let (from, mut to) = (lo.map_or(0.0, |c| c.t), hi.map_or(1.0, |c| c.t));
        if full && lo.is_some() && to <= from { to += 1.0; }
        Ok((g.trace(from, to), lo, hi))
    }

    /// Cuts the piece under a place back to its neighbours. What the line was tied to stays as far as it still makes sense.
    pub fn trim(&mut self, id: EntityId, at: Point2) -> Result<Trimmed, Refusal> {
        let (piece, lo, hi) = self.cut_at(id, at)?;
        let mut t = self.clone();
        let had: Vec<ConId> = self.cons.iter().map(|c| c.id).collect();
        let dropped = |t: &Self| had.iter().copied().filter(|&c| t.constraint(c).is_none()).collect();
        if lo.is_none() && hi.is_none() {
            t.remove(&[id], &[]);
            let dropped = dropped(&t);
            *self = t;
            return Ok(Trimmed { piece, ents: vec![], pts: vec![], cons: vec![], dropped });
        }
        let no = || say("The rest of the sketch does not allow this cut.");
        let (Some(i), tol) = (t.index(id), 1e-6 * self.size()) else { return Err(no()) };
        let old = t.ents[i].what.clone();
        let mut pts = vec![];
        let mut place = |t: &mut Self, c: Cut| {
            let ends = t.entity(c.by).into_iter().flat_map(|e| e.tips());
            if let Some(p) = ends.into_iter().find(|&p| t.pt(p).dist(c.p) < 4.0 * tol) { return p; }
            let p = t.push(c.p);
            pts.push(p);
            if c.by != id { t.bind(K::On(p, c.by)); }
            p
        };
        // where the rest begins again, and where it stops
        let (begin, stop) = (hi.map(|c| place(&mut t, c)), lo.map(|c| place(&mut t, c)));
        let (from, to) = (hi.map_or(0.0, |c| c.t), lo.map_or(1.0, |c| c.t));
        let handles = if let Entity::Spline(_) = old { t.help_of(&old) } else { vec![] };
        if !matches!(old, Entity::Circle { .. }) {
            let gone: Vec<ConId> = t.cons.iter().filter(|c| match c.kind { K::Len(e) | K::Middle(_, e) => e == id, K::Equal(a, b) => old.is_line() && (a == id || b == id), _ => false }).map(|c| c.id).collect();
            t.remove(&[], &gone);
        }
        match (old.clone(), stop, begin) {
            (Entity::Circle { c, .. }, Some(b), Some(a)) => {
                // the middle of a circle is its centre, that of an arc is not
                let own: Vec<ConId> = t.cons.iter().filter(|k| k.kind == K::Middle(c, id)).map(|k| k.id).collect();
                t.remove(&[], &own);
                for k in &mut t.cons { if let K::Middle(p, e) = k.kind && e == id { k.kind = K::Together(p, c); } }
                t.ents[i].what = Entity::Arc { c, a, b };
            }
            // a closed curve opens
            (Entity::Ellipse { ends: None, .. } | Entity::Spline(_), Some(b), Some(a)) if old.ends().is_none() => t.keep_part(i, [from, to], [a, b]),
            (Entity::Ellipse { .. } | Entity::Spline(_), Some(stop), Some(begin)) => {
                let Some([a, b]) = old.ends() else { return Err(no()) };
                let help = t.ents[i].help;
                let one = t.part_of(i, [0.0, to], [a, stop]);
                let other = t.part_of(i, [from, 1.0], [begin, b]);
                t.ents[i].what = one;
                let two = t.put(other, help);
                t.hand_on(id, two, b);
            }
            (Entity::Ellipse { .. } | Entity::Spline(_), stop, begin) => {
                let Some([a, b]) = old.ends() else { return Err(no()) };
                t.keep_part(i, [from, to], [begin.unwrap_or(a), stop.unwrap_or(b)]);
            }
            // cut out of the middle: the far piece is a new one in the same row
            (Entity::Line { a, b } | Entity::Arc { a, b, .. }, Some(stop), Some(begin)) => {
                let help = t.ents[i].help;
                let (one, other) = if let Entity::Arc { c, .. } = old { (Entity::Arc { c, a, b: stop }, Entity::Arc { c, a: begin, b }) } else { (Entity::Line { a, b: stop }, Entity::Line { a: begin, b }) };
                t.ents[i].what = one;
                let two = t.put(other, help);
                t.hand_on(id, two, b);
                t.bind(if old.is_line() { K::Inline(id, two) } else { K::Equal(id, two) });
            }
            (_, stop, begin) => if let Entity::Line { a, b } | Entity::Arc { a, b, .. } = &mut t.ents[i].what {
                if let Some(p) = begin { *a = p; } else if let Some(p) = stop { *b = p; }
            },
        }
        t.remove(&handles, &[]);
        if old.is_curve() { let two = t.ents.iter().rfind(|e| e.id.0 > self.n && e.what.is_curve()).map(|e| e.id); t.sort_out(id, two); }
        // nothing may be left that begins where it ends
        if t.ents.iter().filter(|e| e.id == id || e.id.0 > self.n).any(|e| e.what.ends().is_some_and(|[a, b]| a == b)) { return Err(no()); }
        t.remove(&[], &[]);
        if !t.solve().ok { return Err(no()); }
        let made = t.since(self.n, pts);
        let dropped = dropped(&t);
        *self = t;
        Ok(Trimmed { piece, ents: std::iter::once(id).chain(made.ents).chain(made.help).collect(), pts: made.pts, cons: made.cons, dropped })
    }

    /// Tangents at the end `b` of something that was cut in two belong to the second part now.
    fn hand_on(&mut self, id: EntityId, two: EntityId, b: PointId) {
        let near = self.joined(b);
        for k in 0..self.cons.len() {
            let K::Tangent(e, f) = self.cons[k].kind else { continue };
            if e != id && f != id { continue; }
            let by = self.entity(if e == id { f } else { e });
            if by.is_some_and(|o| o.tips().any(|q| near.contains(&q))) { self.cons[k].kind = if e == id { K::Tangent(two, f) } else { K::Tangent(e, two) }; }
        }
    }

    /// What was held on a curve before it was cut goes to the part it is on, `id` or `two`, or goes away with the piece.
    fn sort_out(&mut self, id: EntityId, two: Option<EntityId>) {
        let (parts, near) = ([Some(id), two], 1e-6 * self.size());
        let cons = std::mem::take(&mut self.cons);
        let mut kept = Vec::with_capacity(cons.len());
        for c in cons {
            let swap = |e: EntityId, to: EntityId| if parts.contains(&Some(e)) { to } else { e };
            let on = |to: EntityId| match c.kind { K::On(p, e) => K::On(p, swap(e, to)), K::Gap(p, e) => K::Gap(p, swap(e, to)), K::Tangent(a, b) => K::Tangent(swap(a, to), swap(b, to)), k => k };
            if !matches!(c.kind, K::On(..) | K::Gap(..) | K::Tangent(..)) || on(id) == c.kind && !c.kind.entities().any(|e| parts.contains(&Some(e))) { kept.push(c); continue; }
            for e in parts.into_iter().flatten() {
                let one = Constraint { kind: on(e), ..c.clone() };
                // its own end is on it anyway
                if self.refuse(&one.kind, Some(one.value)).is_some() { continue; }
                self.cons = vec![one];
                if self.off() < near { kept.append(&mut self.cons); break; }
            }
        }
        self.cons = kept;
    }

    /// Lines and arcs in a row, end to end: each with whether it is walked backwards, and whether the row closes.
    /// `None` if they do not make one row.
    pub(crate) fn row(&self, ids: &[EntityId]) -> Option<(Vec<(usize, bool)>, bool)> {
        let mut left: Vec<usize> = vec![];
        for i in ids.iter().filter_map(|&id| self.index(id)) { if self.ents[i].what.ends().is_some() && !left.contains(&i) { left.push(i); } }
        if left.is_empty() { return None; }
        // points at the same place get the same number
        let mut place = vec![None; self.pts.len()];
        let mut ends = |i: usize| self.ents[i].what.ends().map_or([PointId::ORIGIN; 2], |l| l.map(|p| {
            if place[p.0 as usize].is_none() { for q in self.joined(p) { place[q.0 as usize] = Some(p); } }
            place[p.0 as usize].unwrap_or(p)
        }));
        let l: Vec<(usize, [PointId; 2])> = left.iter().map(|&i| (i, ends(i))).collect();
        let count = |p: PointId| l.iter().flat_map(|e| e.1).filter(|&q| q == p).count();
        if l.iter().flat_map(|e| e.1).any(|p| count(p) > 2) { return None; }
        let open = |p: PointId| count(p) == 1;
        let closed = !l.iter().flat_map(|e| e.1).any(open);
        let mut rest = l.clone();
        let mut k = if closed { 0 } else { rest.iter().position(|(_, [a, b])| open(*a) || open(*b))? };
        let (mut out, mut back) = (vec![], !closed && !open(rest[k].1[0]));
        loop {
            let (i, [a, b]) = rest.remove(k);
            out.push((i, back));
            let p = if back { a } else { b };
            let Some(next) = rest.iter().position(|(_, [a, b])| *a == p || *b == p) else { break };
            back = rest[next].1[0] != p;
            k = next;
        }
        rest.is_empty().then_some((out, closed))
    }

    /// A copy at a distance all along: outside for closed shapes and to the left of open ones. A minus goes the other way, or
    /// `toward` picks the side of that place. One number drives the whole copy: see [`Made::size`]. `pts` are its corners.
    pub fn offset(&mut self, ids: &[EntityId], d: f64, toward: Option<Point2>) -> Result<Made, Refusal> {
        check_way(d)?;
        // so close nobody could tell the copy from the first one, and the lines between their corners would have no direction
        if d.abs() < 1e-6 * self.size() { return Err(say(TOO_SMALL)); }
        if let Some(at) = toward { self.check(at)?; }
        if ids.iter().any(|&i| self.entity(i).is_some_and(|e| e.is_curve())) { return Err(say("A free curve cannot be copied at a distance yet. Pick lines, arcs and circles.")); }
        let mut t = self.clone();
        if let [id] = ids && let Some(Entity::Circle { c, r }) = t.entity(*id) {
            let d = match toward { Some(at) if at.dist(t.pt(c)) < r => -d.abs(), Some(_) => d.abs(), None => d };
            if r + d <= 1e-6 { return Err(say("That is more than the circle has inside.")); }
            let help = t.drawn(*id).is_some_and(|e| e.help);
            let copy = t.put(Entity::Circle { c, r: r + d }, help);
            let size = t.bind(K::Apart(*id, copy).value(d.abs()));
            return self.become_copy(t, vec![], Some(size));
        }
        let Some((row, closed)) = t.row(ids) else { return Err(say("Pick lines and arcs that run in one row.")) };
        let s: Vec<Piece> = row.iter().filter_map(|&(i, back)| t.piece_of(&t.ents[i].what).map(|g| if back { g.flip() } else { g })).collect();
        let n = s.len();
        // how far to the left of the way it runs
        let mut side = if closed && area(s.iter()) > 0.0 { -d } else { d };
        if let Some(at) = toward {
            let mut best = f64::INFINITY;
            for g in &s {
                let l = g.distance(at);
                if l < best - 1e-9 { best = l; side = if g.left_of(at) < 0.0 { -d.abs() } else { d.abs() }; }
            }
        }
        if s.iter().any(|g| matches!(*g, Piece::Arc { r, left, .. } if r - if left { side } else { -side } < 1e-6 * r)) { return Err(say("An arc is too tight for this distance.")); }
        // the corners of the copy, and which of them are smooth
        let beside = |(p, u): (Point2, Vec2)| p + u.perp() * side;
        let (mut smooth, mut c) = (vec![false; n], vec![Point2::ZERO; n + 1]);
        for i in 0..if closed { n } else { n - 1 } {
            let (g, h) = (&s[i], &s[(i + 1) % n]);
            let ((p, u), (_, v)) = (g.at(1.0), h.at(0.0));
            smooth[i] = u.dot(v) > 1.0 - 1e-9;
            c[i + 1] = if smooth[i] { beside((p, u)) } else {
                meet(g, h, side, side, p + (u + v).perp() / 2.0 * side).ok_or_else(|| say("The copies of two neighbours do not meet."))?
            };
        }
        if closed { c[0] = c[n]; } else { (c[0], c[n]) = (beside(s[0].at(0.0)), beside(s[n - 1].at(1.0))); }
        for (i, g) in s.iter().enumerate() {
            let gone = match g.between(c[i], c[i + 1]) {
                Piece::Line { a: p, b: q } => (q - p).dot(g.end() - g.start()) <= 0.0,
                new => {
                    let (w, v) = (g.sweep(), new.sweep());
                    let turn = w.signum();
                    !g.is_full() && (wrap(v - w) * turn < -w.abs() || v * turn > TAU - 1e-6)
                }
            };
            if gone { return Err(say("A side would vanish at this distance.")); }
        }
        let pts: Vec<PointId> = c[..if closed { n } else { n + 1 }].iter().map(|&p| t.push(p)).collect();
        let made: Vec<EntityId> = row.iter().enumerate().map(|(i, &(k, back))| {
            let (from, to) = (pts[i], pts[if closed { (i + 1) % n } else { i + 1 }]);
            let (a, b, e) = if back { (to, from, t.ents[k].clone()) } else { (from, to, t.ents[k].clone()) };
            t.put(if let Entity::Arc { c, .. } = e.what { Entity::Arc { c, a, b } } else { Entity::Line { a, b } }, e.help)
        }).collect();
        // the first and every one after a sharp corner keep the distance, the others follow smoothly
        let mut lead = None;
        for i in 0..n {
            let e = t.ents[row[i].0].clone();
            if i == 0 || !smooth[i - 1] {
                let k = t.bind(led(K::Apart(e.id, made[i]), d.abs(), lead));
                lead = lead.or(Some(k));
            } else if e.what.is_line() {
                t.hush(K::Parallel(e.id, made[i]));
            }
            if !smooth[i] { continue; }
            // Where the way only runs on, a tangent says nothing. A help line to the new corner keeps it right beside the old one.
            let (f, new) = (t.ents[row[(i + 1) % n].0].clone(), pts[(i + 1) % pts.len()]);
            match (e.what, f.what) {
                (Entity::Line { a, b }, Entity::Line { .. }) => {
                    let (far, corner) = if row[i].1 { (b, a) } else { (a, b) };
                    let h = t.put(Entity::Line { a: corner, b: new }, true);
                    if self.clone().add(K::Parallel(e.id, f.id)).is_err_and(|e| e.already) { t.hush(K::Square(e.id, h)); } else {
                        // the two may bend here later: the help line halves the corner, so one line is the mirror image of the other
                        let q = t.push(t.pt(corner) * 2.0 - t.pt(far));
                        t.put(Entity::Dot { p: q }, true);
                        t.hush(K::Alike(far, q, h));
                        t.hush(K::On(q, f.id));
                    }
                }
                (Entity::Arc { c, a, b }, Entity::Arc { c: o, .. }) if t.pt(c).dist(t.pt(o)) < 1e-7 * t.size() => {
                    let h = t.put(Entity::Line { a: if row[i].1 { a } else { b }, b: new }, true);
                    t.hush(K::On(c, h));
                }
                _ => t.hush(K::Tangent(made[i], made[(i + 1) % n])),
            }
        }
        // the ends stay level with the old ones
        if !closed {
            for (k, last) in [(0, false), (n - 1, true)] {
                let e = t.ents[row[k].0].clone();
                let Some([a, b]) = e.what.ends() else { continue };
                let from = if row[k].1 == last { a } else { b };
                let h = t.put(Entity::Line { a: from, b: pts[if last { n } else { 0 }] }, true);
                t.hush(if let Entity::Arc { c, .. } = e.what { K::On(c, h) } else { K::Square(e.id, h) });
            }
        }
        self.become_copy(t, pts, lead)
    }

    /// Mirror images of things about a line or an axis. They follow the originals. `pts` are the new points.
    pub fn mirror(&mut self, ids: &[EntityId], axis: EntityId) -> Result<Made, Refusal> {
        let mut t = self.clone();
        let Some((line, [a, b])) = t.entity(axis).and_then(|e| t.line_of(&e).map(|l| (e, l))) else { return Err(say("Pick a line to mirror about.")) };
        if ids.iter().all(|&i| i == axis) { return Err(say("Pick what to mirror.")); }
        let w = 2.0 * (b.y - a.y).atan2(b.x - a.x);
        let (turn, tol) = (Vec2::new(w.cos(), w.sin()), 1e-7 * t.size());
        let own: Vec<PointId> = line.ends().map_or(vec![], |l| l.to_vec());
        let on = |t: &Self, p: PointId| left_of(t.pt(p), a, b).abs() < tol;
        let (mut twin, mut pts) = (vec![None; t.pts.len()], vec![]);
        let mut image = |t: &mut Self, p: PointId| *twin[p.0 as usize].get_or_insert_with(|| {
            if on(t, p) { // it is its own image
                if !own.contains(&p) && !t.is_fixed(p) { t.hush(K::On(p, axis)); }
                return p;
            }
            let v = t.pt(p) - a;
            let q = t.push(a + Vec2::new(turn.x * v.x + turn.y * v.y, turn.y * v.x - turn.x * v.y));
            pts.push(q);
            t.bind(K::Alike(p, q, axis));
            q
        });
        for (k, &id) in ids.iter().enumerate() {
            let Some(e) = t.drawn(id).cloned().filter(|_| id != axis && !ids[..k].contains(&id)) else { continue };
            // a half circle that ends on the mirror line has its image on the other side
            let same = match e.what { Entity::Dot { .. } => false, Entity::Arc { a, b, .. } if a != b => false, _ => e.what.points().all(|p| on(&t, p)) };
            if same { continue; }
            let new = match e.what {
                Entity::Line { a, b } => Entity::Line { a: image(&mut t, a), b: image(&mut t, b) },
                Entity::Circle { c, r } => Entity::Circle { c: image(&mut t, c), r },
                Entity::Arc { c, a, b } => Entity::Arc { c: image(&mut t, c), a: image(&mut t, b), b: image(&mut t, a) },
                Entity::Dot { p } => Entity::Dot { p: image(&mut t, p) },
                // counter-clockwise in the mirror is the other way round
                Entity::Ellipse { c, a, b, ends } => Entity::Ellipse { c: image(&mut t, c), a: image(&mut t, a), b: image(&mut t, b), ends: ends.map(|[p, q]| [image(&mut t, q), image(&mut t, p)]) },
                Entity::Spline(ref s) => Entity::Spline(Arc::new(s.map(|p| image(&mut t, p)))),
                Entity::Axis(_) => continue,
            };
            let f = t.put(new, e.help);
            t.dress(f);
            if let Entity::Circle { .. } = e.what { t.hush(K::Equal(id, f)); }
        }
        self.become_copy(t, pts, None)
    }

    /// Adds a constraint that may repeat others without anyone hearing of it.
    fn hush(&mut self, kind: K) { self.bind(crate::model::Ask::from(kind).quiet()); }

    /// Solves what was made on a copy and takes it over.
    fn become_copy(&mut self, mut t: Self, pts: Vec<PointId>, size: Option<ConId>) -> Result<Made, Refusal> {
        if !t.solve().ok { return Err(say("This does not fit here.")); }
        let made = Made { size, ..t.since(self.n, pts) };
        *self = t;
        Ok(made)
    }
}
