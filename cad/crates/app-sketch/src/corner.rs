//! Changing corners and ends: chamfers, lines that go on to the next one, two lines that meet, and lines cut in two. Each is tried on a copy first.

use ecad_say::{Said, say};
use crate::curve::{Curve, Recipe, Shape};
use crate::geom::{Free, Piece, crossings, meets};
use crate::model::{Ask, ConId, ConKind as K, Entity, EntityId, LEAST, NO_NUMBER, PointId, Sketch, Spline};
use crate::shapes::Made;
use crate::words::{Refusal, num, say};
use kern_math::Point2;
use std::sync::Arc;

/// How a corner is cut off straight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bevel {
    /// How far from the corner the cut begins on the first line, and on the second one too if nothing else is said.
    pub far: f64,
    pub other: Other,
    /// Takes the second line for the first.
    pub flip: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Other {
    /// As far as on the first line.
    #[default]
    Same,
    /// So far from the corner.
    Far(f64),
    /// The cut turns away from the first line by this angle, in degrees.
    Turn(f64),
}
impl Bevel { pub fn even(far: f64) -> Self { Self { far, other: Other::Same, flip: false } } }

/// Something that was made longer, or shortened to a corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Reached {
    /// The piece that is new, as points to look at.
    pub piece: Vec<Point2>,
    /// Where it ends now.
    pub end: PointId,
    pub cons: Vec<ConId>,
    /// Constraints that made no sense any more.
    pub dropped: Vec<ConId>,
}

/// Where something runs into the next line: the way there, how far along it, the place, and what is there.
struct Hit { way: Piece, t: f64, p: Point2, by: EntityId }

const NOTHING: Said = say!("There is nothing ahead of this end.");
const CURVED: Said = say!("A free curve cannot be cut off with a chamfer. Pick a corner between lines and arcs.");

impl Sketch {
    // ---- chamfers ----

    /// Cuts corners off with a straight line. The first one gets the sizes, the others are kept equal to it. `pts` are the two ends of each
    /// cut and the sharp corner, which stays as a point with a helper line to both ends.
    ///
    /// Next to an arc the distance is measured straight. When there is no room, the refusal tells how much there is.
    pub fn bevel(&mut self, corners: &[PointId], how: Bevel) -> Result<Made, Refusal> {
        let (d, w) = (how.far, match how.other { Other::Same => how.far, Other::Far(e) | Other::Turn(e) => e });
        if !d.is_finite() || !w.is_finite() { return Err(say(NO_NUMBER)); }
        if !(d >= LEAST && w >= LEAST) { return Err(say(if matches!(how.other, Other::Turn(_)) { say!("Both numbers have to be more than zero.") } else { say!("A distance has to be more than zero.") })); }
        let mut t = self.clone();
        let (mut pts, mut first): (Vec<PointId>, Option<([EntityId; 2], ConId)>) = (vec![], None);
        for &p in corners {
            let same = t.joined(p);
            let mut two = t.meeting_at(&same)?;
            if how.flip { two.swap(0, 1); }
            // both run away from the corner
            let Some([g, h]) = two.map(|(i, begins)| t.piece_of(&t.ents[i].what).map(|g| if begins { g } else { g.flip() })).into_iter().collect::<Option<Vec<_>>>().and_then(|l| <[Piece; 2]>::try_from(l).ok()) else { continue };
            if g.is_free() || h.is_free() { return Err(say(CURVED)); }
            let (u, v) = (g.at(0.0).1, h.at(0.0).1);
            if u.dot(v) < -0.9998 { return Err(say(say!("This corner is smooth already."))); }
            if matches!(how.other, Other::Turn(_)) && !(g.is_line() && h.is_line()) { return Err(say(say!("An angle needs a corner between two straight lines."))); }
            // how far to go on each for a cut `k` times as large
            let ways = |k: f64| -> Option<[f64; 2]> {
                Some([d * k, match how.other {
                    Other::Same => d * k,
                    Other::Far(e) => e * k,
                    Other::Turn(w) => { let (w, c) = (w.to_radians(), u.cross(v).abs().atan2(u.dot(v))); let s = (c + w).sin(); if c + w >= std::f64::consts::PI - 1e-6 { return None; } d * k * w.sin() / s }
                }])
            };
            let cut = |k: f64| ways(k).and_then(|[d, e]| Some([out_to(&g, d)?, out_to(&h, e)?]));
            if ways(1.0).is_none() { return Err(say(say!("At this angle the cut never reaches the second line."))); }
            let Some([a, b]) = cut(1.0) else {
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..50 { let m = (lo + hi) / 2.0; if cut(m).is_some() { lo = m; } else { hi = m; } }
                let most = (lo * d * 100.0).floor() / 100.0;
                return Err(if most > 0.0 { Refusal { most: Some(most), ..say(say!("There is room for a chamfer of up to {} here.", num(most))) } } else { say(say!("There is no room for a chamfer here.")) });
            };
            let (a, b) = (t.push(a), t.push(b));
            let ids = two.map(|(i, _)| t.ents[i].id);
            let (corner, _) = t.shorten(two, [a, b]);
            for id in ids { t.bind(K::On(corner, id)); }
            let id = t.put(Entity::Line { a, b }, false);
            let legs = [a, b].map(|p| t.put(Entity::Line { a: corner, b: p }, true));
            match first {
                Some((lead, _)) => {
                    t.bind(K::Equal(lead[0], legs[0]));
                    if how.other == Other::Same { t.bind(K::Equal(legs[0], legs[1])); } else { t.bind(K::Equal(lead[1], legs[1])); }
                }
                None => {
                    let size = t.bind(K::Len(legs[0]).value(d));
                    match how.other {
                        Other::Same => t.bind(K::Equal(legs[0], legs[1])),
                        Other::Far(e) => t.bind(K::Len(legs[1]).value(e)),
                        Other::Turn(w) => { let (p, q, o) = (t.pt(a), t.pt(b), t.pt(corner)); t.bind(Ask::from(K::Angle(legs[0], id)).value(w).at(p + ((o - p).normalized().unwrap_or_default() + (q - p).normalized().unwrap_or_default()) * 0.1)) }
                    };
                    first = Some((legs, size));
                }
            }
            pts.extend([a, b, corner]);
        }
        t.remove(&[], &[]);
        if !t.solve().ok { return Err(say(say!("The rest of the sketch has no room for this chamfer."))); }
        let made = Made { size: first.map(|f| f.1), ..t.since(self.n, pts) };
        *self = t;
        Ok(made)
    }

    /// The two things that meet at a corner, and whether they begin there.
    pub(crate) fn meeting_at(&self, same: &[PointId]) -> Result<[(usize, bool); 2], Refusal> {
        let mut l = vec![];
        for (i, e) in self.ents.iter().enumerate().filter(|(_, e)| !e.help) {
            for (begins, q) in e.what.ends().into_iter().flat_map(|[a, b]| [(true, a), (false, b)]) { if same.contains(&q) { l.push((i, begins)); } }
        }
        if let [a, b] = l[..] && a.0 != b.0 { return Ok([a, b]); }
        Err(say(if l.len() > 2 { say!("More than two lines meet here.") } else { say!("Pick a corner where two lines meet.") }))
    }

    // ---- longer ----

    /// The way that something would go on beyond one of its ends, from there outwards. `None` if it has no ends.
    fn ahead(&self, id: EntityId, begins: bool) -> Option<Piece> {
        let what = self.entity(id)?;
        let [a, b] = what.ends()?;
        match what {
            Entity::Line { .. } => {
                let (from, back) = if begins { (self.pt(a), self.pt(b)) } else { (self.pt(b), self.pt(a)) };
                let u = (from - back).normalized()?;
                // as far as anything is drawn
                let far = self.ents.iter().filter_map(|e| self.piece_of(&e.what)).flat_map(|g| { let (p, q) = g.bounds(); [p.dist(from), q.dist(from), p.dist(from) + p.dist(q)] }).fold(1.0, f64::max);
                Some(Piece::Line { a: from, b: from + u * far })
            }
            Entity::Arc { .. } | Entity::Ellipse { .. } => {
                if a == b { return None; }
                // what is missing of the circle
                let rest = self.piece_of(&match what { Entity::Arc { c, .. } => Entity::Arc { c, a: b, b: a }, Entity::Ellipse { c, a: p, b: q, .. } => Entity::Ellipse { c, a: p, b: q, ends: Some([b, a]) }, w => w })?;
                Some(if begins { rest.flip() } else { rest })
            }
            Entity::Spline(_) => {
                let c = self.curve_of(&what)?;
                let [lo, hi] = c.domain();
                // beyond its own length it runs off to anywhere
                let mut more = hi - lo;
                for _ in 0..12 {
                    let (from, to) = if begins { (lo - more, lo) } else { (hi, hi + more) };
                    if let Some(s) = c.beyond(from, to) && let g = Piece::Free(Free::whole(Curve::new(s))) && g.length() < 1.5 * c.length(lo, hi) { return Some(if begins { g.flip() } else { g }); }
                    more *= 0.6;
                }
                None
            }
            Entity::Beside(b) => {
                if a == b.ends?[1] { return None; }
                // as far as its original goes, all the way round if that closes
                let (c, [from, to]) = self.base_of(&b);
                let [lo, hi] = c.domain();
                let [s, e] = match c.round() { Some(w) => [to, from + w], None if begins => [lo, from], None => [to, hi] };
                if e - s < 1e-9 * (hi - lo) || !crate::beside::runs(&c, [s, e], b.r) { return None; }
                let g = Piece::Free(crate::beside::made(c, [s, e], b.r));
                let g = if let Piece::Free(f) = g { Piece::Free(if begins { Free { b: self.pt(a), ..f } } else { Free { a: self.pt(b.ends?[1]), ..f } }) } else { g };
                Some(if begins { g.flip() } else { g })
            }
            _ => None,
        }
    }

    /// What lies next ahead of the end that is nearer to a place.
    fn next_ahead(&self, id: EntityId, at: Point2) -> Result<(bool, Hit), Refusal> {
        self.check(at)?;
        let Some(g) = self.piece(id) else { return Err(say(say!("Pick a line, an arc or a curve that has an end."))) };
        if self.entity(id).and_then(|e| e.ends()).is_none_or(|[a, b]| a == b) { return Err(say(say!("This has no end that could go on."))); }
        let begins = g.after(g.length() / 2.0) > g.nearest(at);
        let tol = 1e-6 * self.size();
        let Some(way) = self.ahead(id, begins) else { return Err(say(NOTHING)) };
        let len = way.length();
        let mut best: Option<(f64, Point2, EntityId)> = None;
        for o in self.ents.iter().filter(|o| o.id != id && !o.help) {
            let Some(h) = self.piece_of(&o.what) else { continue };
            let tips = if h.is_full() { vec![] } else { [h.start(), h.end()].into_iter().filter(|&p| way.foot(p).dist(p) < tol && way.within(p, tol)).collect() };
            for p in meets(&way, &h, tol).chain(tips) {
                let t = way.nearest(p);
                // where it ends now does not count, nor where an arc would close
                if way.at(t).0.dist(way.start()) < 4.0 * tol || !way.is_line() && (1.0 - t) * len < 4.0 * tol { continue; }
                if best.is_none_or(|b| t < b.0) { best = Some((t, p, o.id)); }
            }
        }
        best.map(|(t, p, by)| (begins, Hit { way, t, p, by })).ok_or_else(|| say(NOTHING))
    }

    /// What [`Sketch::extend`] would add, as points to look at.
    pub fn extend_preview(&self, id: EntityId, at: Point2) -> Result<Vec<Point2>, Refusal> { self.next_ahead(id, at).map(|(_, h)| h.way.trace(0.0, h.t)) }

    /// Lets a line, an arc or an open curve go on to the next thing it runs into, beyond the end that is nearer to `at`. Its new end stays there.
    /// A spline goes on the way it bends at its end.
    pub fn extend(&mut self, id: EntityId, at: Point2) -> Result<Reached, Refusal> {
        let (begins, hit) = self.next_ahead(id, at)?;
        let no = || say(say!("The rest of the sketch does not allow this."));
        let mut t = self.clone();
        let had: Vec<ConId> = self.cons.iter().map(|c| c.id).collect();
        let (Some(i), tol) = (t.index(id), 1e-6 * self.size()) else { return Err(no()) };
        t.lose_length(id);
        let p = match t.entity(hit.by).into_iter().flat_map(|e| e.tips()).find(|&p| t.pt(p).dist(hit.p) < 4.0 * tol) {
            Some(p) => p,
            None => { let p = t.push(hit.p); t.bind(K::On(p, hit.by)); p } // only now: what holds a point that nothing uses yet would go
        };
        let old = t.ents[i].what.clone();
        if let Entity::Spline(_) = old {
            let (Some(c), Some([a, b])) = (t.curve_of(&old), old.ends()) else { return Err(no()) };
            let ([lo, hi], more) = (c.domain(), if let Piece::Free(f) = &hit.way { (f.to - f.from).abs() * hit.t } else { 0.0 });
            let Some(shape) = (if begins { c.beyond(lo - more, hi) } else { c.beyond(lo, hi + more) }) else { return Err(no()) };
            let help = t.help_of(&old);
            let Shape::Spline { degree, knots, poles, weights } = shape else { return Err(no()) };
            let n = poles.len();
            let ends = if begins { [p, b] } else { [a, p] };
            let pts = (0..n).map(|k| if k == 0 { ends[0] } else if k + 1 == n { ends[1] } else { t.push(poles[k]) }).collect();
            t.ents[i].what = Entity::Spline(Arc::new(Spline { pts, recipe: Recipe::Pulled { degree, knots, weights, closed: false } }));
            t.remove(&help, &[]);
        } else { t.ents[i].what.set_end(begins, p); }
        if t.entity(id).and_then(|e| e.ends()).is_none_or(|[a, b]| a == b) { return Err(no()); }
        t.settle_ends(&[id]);
        if !t.solve().ok { return Err(no()); }
        let r = Reached { piece: hit.way.trace(0.0, hit.t), end: p, cons: t.since(self.n, vec![]).cons, dropped: had.into_iter().filter(|&c| t.constraint(c).is_none()).collect() };
        *self = t;
        Ok(r)
    }

    // ---- two that meet ----

    /// Where two things meet when both go on far enough, near the places they were picked at.
    fn corner_place(&self, [(a, p), (b, q)]: [(EntityId, Point2); 2]) -> Result<(Point2, [(Piece, bool, f64); 2]), Refusal> {
        for p in [p, q] { self.check(p)?; }
        if a == b { return Err(say(say!("Pick two different lines."))); }
        let (Some(g), Some(h)) = (self.piece(a), self.piece(b)) else { return Err(say(say!("Pick two lines, arcs or curves."))) };
        if [a, b].into_iter().any(|e| self.entity(e).and_then(|e| e.ends()).is_none_or(|[a, b]| a == b)) { return Err(say(say!("Only things with ends can make a corner."))); }
        let tol = 1e-6 * self.size();
        let x = crossings(&g, &h, tol).filter(|x| self.check(*x).is_ok()).min_by(|x, y| (x.dist(p) + x.dist(q)).total_cmp(&(y.dist(p) + y.dist(q)))).ok_or_else(|| say(say!("These two never meet.")))?;
        // the picked side of each stays: whether it then begins at the corner
        let side = |g: Piece, at: Point2| { let t = if g.is_free() { g.nearest(x) } else { g.along(x) }; let begins = g.nearest(at) >= t; (g, begins, t) };
        let l = [side(g, p), side(h, q)];
        if l.iter().all(|(g, begins, _)| (if *begins { g.start() } else { g.end() }).dist(x) < tol) { return Err(say(say!("These two meet here already."))); }
        if l.iter().any(|(g, begins, _)| (if *begins { g.end() } else { g.start() }).dist(x) < 4.0 * tol) { return Err(say(say!("Nothing would be left of one of them."))); }
        Ok((x, l))
    }
    /// How both would run after [`Sketch::corner`], as points to look at.
    pub fn corner_preview(&self, a: (EntityId, Point2), b: (EntityId, Point2)) -> Result<[Vec<Point2>; 2], Refusal> {
        let (x, l) = self.corner_place([a, b])?;
        Ok(l.map(|(g, begins, t)| if begins { g.part(t, 1.0, x, g.end()) } else { g.part(0.0, t, g.start(), x) }.trace(0.0, 1.0)))
    }
    /// Lets two things end in a common corner: each is made longer or cut off there. Where they cross, the part that was picked stays.
    pub fn corner(&mut self, a: (EntityId, Point2), b: (EntityId, Point2)) -> Result<Reached, Refusal> {
        let (x, l) = self.corner_place([a, b])?;
        let mut t = self.clone();
        let (had, tol): (Vec<ConId>, f64) = (self.cons.iter().map(|c| c.id).collect(), 1e-6 * self.size());
        let ids = [a.0, b.0];
        let tip = ids.iter().filter_map(|&e| t.entity(e)).flat_map(|e| e.tips().collect::<Vec<_>>()).find(|&p| t.pt(p).dist(x) < tol);
        let p = tip.unwrap_or_else(|| t.push(x));
        let mut piece = vec![];
        for (id, (g, begins, at)) in ids.into_iter().zip(l) {
            let Some(i) = t.index(id) else { continue };
            if (if begins { g.start() } else { g.end() }).dist(x) > tol { t.lose_length(id); }
            let old = t.ents[i].what.clone();
            let Some([s, e]) = old.ends() else { continue };
            // a copy only goes as far as its original does
            if old.beside().is_some() && (at < -1e-9 || at > 1.0 + 1e-9) && !t.ahead(id, begins).is_some_and(|w| w.distance(x) < tol) { return Err(say(say!("An offset curve ends where its original does. Make that longer first."))); }
            if let Entity::Spline(_) = old {
                let help = t.help_of(&old);
                if begins { t.keep_part(i, [at, 1.0], [p, e]); } else { t.keep_part(i, [0.0, at], [s, p]); }
                t.remove(&help, &[]);
            } else { t.ents[i].what.set_end(begins, p); }
            if at < 0.0 { piece.extend([x, g.start()]); } else if at > 1.0 { piece.extend([g.end(), x]); }
        }
        t.settle_ends(&ids);
        if !t.solve().ok { return Err(say(say!("The rest of the sketch does not allow this corner."))); }
        let r = Reached { piece, end: p, cons: t.since(self.n, vec![]).cons, dropped: had.into_iter().filter(|&c| t.constraint(c).is_none()).collect() };
        *self = t;
        Ok(r)
    }

    // ---- cut in two ----

    /// All places where others cross this, or end on it: good ones to cut it at.
    pub fn crossed_at(&self, id: EntityId) -> Vec<Point2> {
        let (Some(g), tol) = (self.piece(id), 1e-6 * self.size()) else { return vec![] };
        self.ents.iter().filter(|o| o.id != id && !o.help).filter_map(|o| self.piece_of(&o.what)).flat_map(|h| {
            let tips = if h.is_full() { vec![] } else { [h.start(), h.end()].into_iter().filter(|&p| g.distance(p) < tol).collect() };
            meets(&g, &h, tol).chain(tips).collect::<Vec<_>>()
        }).filter(|&p| g.is_full() || p.dist(g.start()) > 2.0 * tol && p.dist(g.end()) > 2.0 * tol).collect()
    }

    /// Cuts something in two where a place is, without a gap. Both parts go on as one: two lines in one line, arcs of one circle, and curves
    /// that touch. A size of the whole line stays one of the whole. A circle or a closed curve is cut on the far side too.
    ///
    /// `pts` are the new points and `ents` the new parts; the first part keeps its number.
    pub fn split(&mut self, id: EntityId, at: Point2) -> Result<Made, Refusal> {
        let Some(g) = self.piece(id) else { return Err(say(say!("Pick a line, a circle, an arc or a curve to split."))) };
        self.check(at)?;
        let (tol, len, full) = (1e-6 * self.size(), g.length(), g.is_full());
        let s = g.nearest(at);
        let x = g.at(s).0;
        if !full && [g.start(), g.end()].iter().any(|p| p.dist(x) < 4.0 * tol) { return Err(say(say!("It ends here already."))); }
        let mut t = self.clone();
        let Some(i) = t.index(id) else { return Err(say(say!("Pick a line, a circle, an arc or a curve to split."))) };
        // a point that is there already, or one that stays on what crosses here
        let mut new = vec![];
        let there = self.ents.iter().filter(|o| o.id != id && !o.help).filter_map(|o| Some((o, self.piece_of(&o.what)?))).filter(|(_, h)| h.distance(x) < tol).collect::<Vec<_>>();
        let p = there.iter().flat_map(|(o, _)| o.what.tips()).find(|&p| t.pt(p).dist(x) < tol).unwrap_or_else(|| {
            let p = t.push(x);
            if let Some((o, _)) = there.first() { t.bind(K::On(p, o.id)); }
            new.push(p);
            p
        });
        let (old, help) = (t.ents[i].what.clone(), t.ents[i].help);
        let handles = if let Entity::Spline(_) = old { t.help_of(&old) } else { vec![] };
        let mut far = |t: &mut Self| {
            let u = if let Piece::Arc { .. } = g { s + 0.5 } else { let k = [0.0, s].map(|e| if let Piece::Free(f) = &g { f.curve.length(f.from.min(f.to), f.from + (f.to - f.from) * e) } else { 0.0 }); g.after((k[1] + len / 2.0) % len) };
            let u = u % 1.0;
            let q = t.push(g.at(u).0);
            new.push(q);
            (u, q)
        };
        let two = match (&old, old.ends()) {
            (&Entity::Line { a, b }, _) => {
                t.keep_whole(id, a, b);
                t.ents[i].what = Entity::Line { a, b: p };
                let two = t.put(Entity::Line { a: p, b }, help);
                t.hand_on(id, two, b);
                t.bind(K::Parallel(id, two));
                two
            }
            (&Entity::Circle { c, .. }, _) => {
                let q = far(&mut t).1;
                let own: Vec<ConId> = t.cons.iter().filter(|k| k.kind == K::Middle(c, id)).map(|k| k.id).collect();
                t.ents[i].what = Entity::Arc { c, a: p, b: q };
                t.remove(&[], &own);
                for k in &mut t.cons { if let K::Middle(p, e) = k.kind && e == id { k.kind = K::Together(p, c); } }
                t.put(Entity::Arc { c, a: q, b: p }, help)
            }
            (&Entity::Arc { c, a, b }, _) => {
                t.ents[i].what = Entity::Arc { c, a, b: p };
                let two = t.put(Entity::Arc { c, a: p, b }, help);
                t.lose_length(id);
                t.hand_on(id, two, b);
                two
            }
            (Entity::Ellipse { .. } | Entity::Spline(_) | Entity::Beside(_), Some([a, b])) if a != b => {
                let (one, other) = (t.part_of(i, [0.0, s], [a, p]), t.part_of(i, [s, 1.0], [p, b]));
                t.ents[i].what = one;
                let two = t.put(other, help);
                t.hand_on(id, two, b);
                two
            }
            (Entity::Ellipse { .. } | Entity::Spline(_) | Entity::Beside(_), _) => {
                let (u, q) = far(&mut t);
                let (one, other) = (t.part_of(i, [s, u], [p, q]), t.part_of(i, [u, s], [q, p]));
                t.ents[i].what = one;
                t.put(other, help)
            }
            _ => return Err(say(say!("Pick a line, a circle, an arc or a curve to split."))),
        };
        t.remove(&handles, &[]);
        if old.is_curve() { t.sort_out(id, Some(two)); }
        if let Entity::Spline(_) = old { t.bind(K::Tangent(id, two)); }
        if old.beside().is_some() { t.bind(crate::model::Ask::from(K::Equal(id, two)).quiet()); }
        t.settle_ends(&[id, two]);
        if !t.solve().ok { return Err(say(say!("The rest of the sketch does not allow this."))); }
        let made = t.since(self.n, new);
        *self = t;
        Ok(made)
    }

    // ---- what is held on them ----

    /// Drops what was said about the length or the middle of something that gets another end.
    fn lose_length(&mut self, id: EntityId) {
        let line = self.entity(id).is_some_and(|e| e.is_line());
        let gone: Vec<ConId> = self.cons.iter().filter(|c| match c.kind { K::Len(e) | K::Middle(_, e) => e == id, K::Equal(a, b) => line && (a == id || b == id), _ => false }).map(|c| c.id).collect();
        self.remove(&[], &gone);
    }
    /// Lets what was said about a whole line from `a` to `b` go on speaking about all of it.
    fn keep_whole(&mut self, id: EntityId, a: PointId, b: PointId) {
        let mut whole = None;
        for k in 0..self.cons.len() {
            let kind = self.cons[k].kind;
            if !matches!(kind, K::Len(_) | K::Middle(..) | K::Equal(..)) || !kind.entities().any(|f| f == id) { continue; }
            self.cons[k].kind = if let K::Len(_) = kind { K::Dist { p: a, q: b, along: None } } else {
                let h = *whole.get_or_insert_with(|| self.put(Entity::Line { a, b }, true));
                kind.map(Some, |f| Some(if f == id { h } else { f })).unwrap_or(kind)
            };
        }
    }
    /// After these got other ends: drops what says that an end lies on its own line, and points that nothing uses.
    fn settle_ends(&mut self, ids: &[EntityId]) {
        let own = |t: &Self, p: PointId, e: EntityId| ids.contains(&e) && t.entity(e).is_some_and(|e| e.ends().is_some_and(|l| l.contains(&p)));
        let gone: Vec<ConId> = self.cons.iter().filter(|c| matches!(c.kind, K::On(p, e) | K::Gap(p, e) if own(self, p, e))).map(|c| c.id).collect();
        self.remove(&[], &gone);
    }
}

/// The place so far from the beginning of a line or an arc, measured straight. Something of it has to be left.
fn out_to(g: &Piece, d: f64) -> Option<Point2> {
    let (o, end) = (g.start(), 1.0 - 1e-6);
    // an arc comes back from half way round
    let top = if let Piece::Arc { .. } = g { (std::f64::consts::PI / g.sweep().abs()).min(end) } else { end };
    if g.at(top).0.dist(o) < d { return None; }
    if g.is_line() { return Some(o + g.at(0.0).1 * d); }
    let (mut lo, mut hi) = (0.0, top);
    for _ in 0..60 { let m = (lo + hi) / 2.0; if g.at(m).0.dist(o) < d { lo = m; } else { hi = m; } }
    Some(g.at(hi).0)
}
