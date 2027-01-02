//! Ready-made shapes: rectangles, slots, polygons, and an arc through three places. Each is held together by constraints.

use ecad_say::say;
use crate::curve::{DEGREE, Recipe, even_knots};
use crate::geom::{Piece, Exact, left_of, through};
use crate::model::{Ask, ConId, ConKind as K, Entity, EntityId, LEAST, NO_NUMBER, Place, PointId, Sketch, Span, Spline, check_size};
use crate::words::{Refusal, say};
use kern_math::{Point2, Vec2};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// What a tool has drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Made {
    /// The new lines, arcs and circles, in the order they run.
    pub ents: Vec<EntityId>,
    /// Helper lines that hold it together.
    pub help: Vec<EntityId>,
    /// Its points. Each tool tells which ones these are.
    pub pts: Vec<PointId>,
    pub cons: Vec<ConId>,
    /// The middle of a shape that was drawn around one.
    pub centre: Option<PointId>,
    /// The circle that tells how big a polygon is.
    pub round: Option<EntityId>,
    /// The size that drives all of it: the radius of a round, the distance of a copy.
    pub size: Option<ConId>,
}

impl Sketch {
    /// Everything that was added since number `n`.
    pub(crate) fn since(&self, n: u32, pts: Vec<PointId>) -> Made {
        let new = |help: bool| self.ents.iter().filter(|e| e.id.0 > n && e.help == help).map(|e| e.id).collect();
        Made { ents: new(false), help: new(true), pts, cons: self.cons.iter().map(|c| c.id).filter(|c| c.0 > n).collect(), ..Made::default() }
    }

    /// Closes a row of points with lines.
    fn ring(&mut self, p: &[PointId]) -> Vec<EntityId> { (0..p.len()).map(|i| self.put(Entity::Line { a: p[i], b: p[(i + 1) % p.len()] }, false)).collect() }

    /// A rectangle from corner to corner. Its lines come in the order level, upright, level, upright; `pts` are the corners,
    /// beginning with `a`.
    pub fn rect(&mut self, a: impl Into<Place>, b: impl Into<Place>) -> Result<Made, Refusal> { self.box_from(a.into(), b.into(), false) }
    /// A rectangle from its middle to a corner. Its diagonal holds the middle, as a helper line. `pts` are the corners.
    pub fn rect_around(&mut self, centre: impl Into<Place>, corner: impl Into<Place>) -> Result<Made, Refusal> { self.box_from(centre.into(), corner.into(), true) }

    fn box_from(&mut self, a: Place, b: Place, around: bool) -> Result<Made, Refusal> {
        let (p, q, n) = (self.see(a)?, self.see(b)?, self.n);
        if (p.x - q.x).abs() < 1e-9 || (p.y - q.y).abs() < 1e-9 { return Err(say(say!("A rectangle needs a width and a height."))); }
        let o = if around { p * 2.0 - q } else { p };
        let a = self.take(a);
        let first = if around { self.push(o) } else { a };
        let c = [first, self.push(Point2::new(q.x, o.y)), self.take(b), self.push(Point2::new(o.x, q.y))];
        for (i, e) in self.ring(&c).into_iter().enumerate() { self.bind(if i % 2 == 0 { K::Level(Span::Line(e)) } else { K::Upright(Span::Line(e)) }); }
        if around {
            let e = self.put(Entity::Line { a: c[0], b: c[2] }, true);
            self.bind(K::Middle(a, e));
        }
        Ok(Made { centre: around.then_some(a), ..self.since(n, c.to_vec()) })
    }

    /// A long hole with round ends about `a` and `b`; `r` is half its width. `pts` are the two centres, then the four places
    /// where straight and round meet.
    pub fn slot(&mut self, a: impl Into<Place>, b: impl Into<Place>, r: f64) -> Result<Made, Refusal> {
        let (a, b) = (a.into(), b.into());
        let (p, q, n) = (self.see(a)?, self.see(b)?, self.n);
        let l = p.dist(q);
        if l < 1e-9 { return Err(say(say!("Pull the two ends of the slot apart."))); }
        check_size(r)?;
        let v = (q - p).perp() / l * r;
        let (a, b) = (self.take(a), self.take(b));
        let c = [p - v, q - v, q + v, p + v].map(|p| self.push(p));
        let e = [
            self.put(Entity::Line { a: c[0], b: c[1] }, false),
            self.put(Entity::Arc { c: b, a: c[1], b: c[2] }, false),
            self.put(Entity::Line { a: c[2], b: c[3] }, false),
            self.put(Entity::Arc { c: a, a: c[3], b: c[0] }, false),
        ];
        for i in 0..4 { self.bind(K::Tangent(e[i], e[(i + 1) % 4])); }
        self.bind(K::Equal(e[1], e[3]));
        Ok(self.since(n, [a, b].into_iter().chain(c).collect()))
    }

    /// Equal sides around a middle. `p` is a corner, or with `flats` the middle of a side, as for the size of a spanner.
    /// `pts` are the corners. The corners lie on a helper circle, and with `flats` the sides touch a second one.
    pub fn polygon(&mut self, centre: impl Into<Place>, p: impl Into<Place>, sides: u32, flats: bool) -> Result<Made, Refusal> {
        let (centre, p) = (centre.into(), p.into());
        let (c, q, before) = (self.see(centre)?, self.see(p)?, self.n);
        if !(3..=64).contains(&sides) { return Err(say(say!("A polygon has 3 to 64 sides."))); }
        let (r, half) = (c.dist(q), PI / f64::from(sides));
        if r < 1e-9 { return Err(say(say!("Pull the corner away from the middle."))); }
        let centre = self.take(centre);
        let w = (q.y - c.y).atan2(q.x - c.x) - if flats { half } else { 0.0 };
        let big = if flats { r / half.cos() } else { r };
        let pts: Vec<PointId> = (0..sides).map(|i| {
            if i == 0 && !flats { return self.take(p); }
            let (y, x) = (w + f64::from(i) * TAU / f64::from(sides)).sin_cos();
            self.push(c + Vec2::new(x, y) * big)
        }).collect();
        let l = self.ring(&pts);
        let around = self.put(Entity::Circle { c: centre, r: big }, true);
        for &q in &pts { self.bind(K::On(q, around)); }
        for &e in &l[1..] { self.bind(K::Equal(l[0], e)); }
        let mut round = around;
        if flats {
            round = self.put(Entity::Circle { c: centre, r }, true);
            self.bind(K::Tangent(l[0], round));
        }
        Ok(Made { centre: Some(centre), round: Some(round), ..self.since(before, pts) })
    }

    /// An arc from `a` to `b` through a third place. A point that is there already is held on it. `pts` are both ends and the centre.
    pub fn arc_through(&mut self, a: impl Into<Place>, b: impl Into<Place>, mid: impl Into<Place>) -> Result<Made, Refusal> {
        let (a, b, mid) = (a.into(), b.into(), mid.into());
        let (p, q, m, n) = (self.see(a)?, self.see(b)?, self.see(mid)?, self.n);
        let l = p.dist(q);
        if l < 1e-9 { return Err(say(say!("The two ends of an arc need some distance."))); }
        let Some(c) = through(p, q, m).filter(|c| c.dist(p) <= 1e5 * l) else { return Err(say(say!("Three points in one line make no arc."))) };
        let (a, b, c) = (self.take(a), self.take(b), self.push(c));
        // counter-clockwise from its beginning an arc bulges to the right
        let right = left_of(m, p, q) < 0.0;
        let id = self.put(if right { Entity::Arc { c, a, b } } else { Entity::Arc { c, a: b, b: a } }, false);
        if let Place::Point(m) = mid { self.bind(K::On(m, id)); }
        Ok(self.since(n, vec![a, b, c]))
    }
}

impl Sketch {
    /// An ellipse about `c`. `a` is where one half axis ends, and `half` how long the other one is. Helper lines show both half axes: they
    /// carry the sizes. `pts` are the centre and the ends of the half axes.
    pub fn ellipse(&mut self, c: impl Into<Place>, a: impl Into<Place>, half: f64) -> Result<Made, Refusal> {
        let (c, a) = (c.into(), a.into());
        let (o, p, n) = (self.see(c)?, self.see(a)?, self.n);
        if o.dist(p) < LEAST { return Err(say(say!("Pull the end of the ellipse away from its middle."))); }
        check_size(half)?;
        let (c, a) = (self.take(c), self.take(a));
        let b = self.push(o + (p - o).perp() / o.dist(p) * half);
        let id = self.put(Entity::Ellipse { c, a, b, ends: None }, false);
        self.dress(id);
        Ok(Made { centre: Some(c), ..self.since(n, vec![c, a, b]) })
    }
    /// The part of an ellipse that runs counter-clockwise from `from` to `to`. Places beside the ellipse are moved onto it. `pts` are the centre,
    /// the ends of the half axes and both ends.
    pub fn ellipse_arc(&mut self, c: impl Into<Place>, a: impl Into<Place>, half: f64, from: impl Into<Place>, to: impl Into<Place>) -> Result<Made, Refusal> {
        let (from, to, n) = (from.into(), to.into(), self.n);
        let (p, q) = (self.see(from)?, self.see(to)?);
        let mut t = self.clone();
        let made = t.ellipse(c, a, half)?;
        let Some((id, g)) = made.ents.first().and_then(|&id| Some((id, t.piece(id)?))) else { return Err(say(NO_NUMBER)) };
        let on = |s: Place, p: Point2| if let Place::Point(_) = s { s } else { Place::At(g.foot(p)) };
        let (p, q) = (on(from, p), on(to, q));
        let ends = [t.take(p), t.take(q)];
        if t.pt(ends[0]).dist(t.pt(ends[1])) < LEAST { return Err(say(say!("The two ends of an arc need some distance."))); }
        if let Some(Entity::Ellipse { ends: e, .. }) = t.index(id).map(|i| &mut t.ents[i].what) { *e = Some(ends); }
        *self = t;
        Ok(Made { centre: made.centre, ..self.since(n, made.pts.into_iter().chain(ends).collect()) })
    }

    /// A smooth curve through points, open or closed. `pts` are these points.
    pub fn spline(&mut self, through: &[Place], closed: bool) -> Result<Made, Refusal> {
        let n = through.len();
        if n < if closed { 3 } else { 2 } { return Err(say(if closed { say!("A closed curve needs three points.") } else { say!("A curve needs two points.") })); }
        self.free(through, Recipe::Through { n, handle: vec![None; n], bend: [None; 2], closed })
    }
    /// A smooth curve pulled by points: it begins at the first and ends at the last one, and only leans towards the others. `degree` tells how many
    /// of them have a say in each place, less one: 3 is usual. `pts` are these points.
    pub fn spline_pulled(&mut self, poles: &[Place], degree: usize, closed: bool) -> Result<Made, Refusal> {
        let n = poles.len();
        if !(1..=DEGREE).contains(&degree) { return Err(say(say!("The degree of a curve is 1 to 25."))); }
        if n < 2 || closed && n < 3 { return Err(say(if closed { say!("A closed curve needs three points.") } else { say!("A curve needs two points.") })); }
        let degree = degree.min(n - 1);
        self.free(poles, Recipe::Pulled { degree, knots: even_knots(n, degree, closed), weights: vec![], closed })
    }
    /// An exact spline with its own knots and weights, as other programs keep them. Without weights all poles pull equally.
    pub fn nurbs(&mut self, poles: &[Place], degree: usize, knots: &[f64], weights: &[f64]) -> Result<Made, Refusal> {
        let recipe = Recipe::Pulled { degree, knots: knots.to_vec(), weights: weights.to_vec(), closed: false };
        if let Some(why) = recipe.wrong(poles.len()) { return Err(say(why)); }
        self.free(poles, recipe)
    }
    /// An exact curve that came from somewhere else, between two places that are its ends. All the way round it needs none: then the end is ignored.
    pub fn free_piece(&mut self, e: &Exact, a: impl Into<Place>, b: impl Into<Place>) -> Result<Made, Refusal> {
        let (a, b) = (a.into(), b.into());
        match e {
            Exact::Ellipse { c, u, v, from, to } => {
                let (left, half) = (u.cross(*v) > 0.0, v.norm());
                if to - from > TAU - 1e-9 { self.ellipse(*c, *c + *u, half) } else if left { self.ellipse_arc(*c, *c + *u, half, a, b) } else { self.ellipse_arc(*c, *c + *u, half, b, a) }
            }
            Exact::Spline { degree, knots, poles, weights } => {
                let l = poles.len() - 1;
                // one that closes has one point for both ends
                if let (Place::At(p), Place::At(q)) = (a, b) && p.dist(q) < 1e-7 {
                    let mut t = self.clone();
                    let p = t.add_point(p)?;
                    let made = t.free_piece(e, p, p)?;
                    *self = t;
                    return Ok(made);
                }
                let p: Vec<Place> = poles.iter().enumerate().map(|(i, p)| if i == 0 { a } else if i == l { b } else { (*p).into() }).collect();
                self.nurbs(&p, *degree, knots, weights)
            }
        }
    }

    /// Gives a spline that only follows something the form that this has now. An end that was cut off since, and so is not fixed any more, stays
    /// as near as it can to where it is. Tells whether anything changed.
    pub fn follow_curve(&mut self, id: EntityId, e: &Exact) -> Result<bool, Refusal> {
        let gone = || say(say!("The curve cannot follow any more."));
        let (Some(i), Some(Entity::Spline(old)), Exact::Spline { .. }) = (self.index(id), self.entity(id), e) else { return Err(gone()) };
        if old.is_through() || old.is_closed() { return Err(gone()); }
        let (p, q) = (old.pts[0], old.pts[old.pts.len() - 1]);
        let whole = e.piece();
        let held = |p: PointId| p != PointId::ORIGIN && self.fixed.binary_search(&p).is_ok();
        let (a, b) = (if held(p) { 0.0 } else { whole.nearest(self.pt(p)) }, if held(q) { 1.0 } else { whole.nearest(self.pt(q)) });
        if b - a < 1e-9 { return Err(gone()); }
        let now = if (a, b) == (0.0, 1.0) { e.clone() } else {
            let g = whole.part(a, b, whole.at(a).0, whole.at(b).0);
            let Piece::Free(f) = g else { return Err(gone()) };
            f.exact()
        };
        let Exact::Spline { degree, knots, poles, weights } = now else { return Err(gone()) };
        let recipe = Recipe::Pulled { degree, knots, weights, closed: false };
        if let Some(why) = recipe.wrong(poles.len()) { return Err(say(why)); }
        for p in &poles { self.check(*p)?; }
        let n = poles.len();
        let closes = poles[0].dist(poles[n - 1]) < 1e-7;
        // the points between the ends are used again as far as they go
        let mut spare = old.pts[1..old.pts.len() - 1].iter().copied();
        // a cut is found anew each time, and never quite the same
        let like = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(p, q)| (p - q).abs() < 1e-7 * (1.0 + p.abs()));
        let mut moved = !matches!((&old.recipe, &recipe), (Recipe::Pulled { degree: d, knots: k, weights: w, .. }, Recipe::Pulled { degree, knots, weights, .. }) if d == degree && like(k, knots) && like(w, weights));
        let mut pts = Vec::with_capacity(n);
        for (k, at) in poles.into_iter().enumerate() {
            let id = if k == 0 { Some(p) } else if k + 1 < n { spare.next() } else if closes { pts.push(p); break; } else { Some(q).filter(|q| *q != p) };
            let id = match id {
                Some(id) => { if self.pt(id).dist(at) > 1e-7 { self.pts[id.0 as usize] = at; moved = true; } id }
                None => { moved = true; let id = self.push(at); self.set_fixed(id, true); id }
            };
            pts.push(id);
        }
        moved |= pts != old.pts;
        if moved { self.ents[i].what = Entity::Spline(Arc::new(Spline { pts, recipe })); }
        Ok(moved)
    }

    /// A conic from `a` to `b`: it leaves both straight towards `tip`. `rho` between 0 and 1 tells how near it comes to that: below a half it is a part
    /// of an ellipse, at a half a parabola, above a hyperbola. `pts` are `a`, `tip` and `b`.
    pub fn conic(&mut self, a: impl Into<Place>, tip: impl Into<Place>, b: impl Into<Place>, rho: f64) -> Result<Made, Refusal> {
        if !(0.01..=0.99).contains(&rho) { return Err(say(say!("How full a conic is lies between 0.01 and 0.99."))); }
        let p = [a.into(), tip.into(), b.into()];
        self.free(&p, Recipe::Pulled { degree: 2, knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], weights: vec![1.0, rho / (1.0 - rho), 1.0], closed: false })
    }
    /// How full a conic is: see [`Sketch::conic`].
    pub fn rho(&self, id: EntityId) -> Option<f64> {
        let Some(Entity::Spline(s)) = self.entity(id) else { return None };
        let Recipe::Pulled { weights, .. } = &s.recipe else { return None };
        s.is_conic().then(|| { let w = weights[1] / (weights[0] * weights[2]).sqrt(); w / (1.0 + w) })
    }
    /// Makes a conic fuller or flatter, and solves.
    pub fn set_rho(&mut self, id: EntityId, rho: f64) -> Result<(), Refusal> {
        if !(0.01..=0.99).contains(&rho) { return Err(say(say!("How full a conic is lies between 0.01 and 0.99."))); }
        if self.rho(id).is_none() { return Err(say(say!("Pick a conic."))); }
        let mut t = self.clone();
        if let Some(Entity::Spline(s)) = t.index(id).map(|i| &mut t.ents[i].what) && let Recipe::Pulled { weights, .. } = &mut Arc::make_mut(s).recipe { *weights = vec![1.0, rho / (1.0 - rho), 1.0]; }
        if !t.solve().ok { return Err(say(say!("The rest of the sketch does not allow this."))); }
        *self = t;
        Ok(())
    }

    fn free(&mut self, places: &[Place], recipe: Recipe) -> Result<Made, Refusal> {
        let at: Vec<Point2> = places.iter().map(|&p| self.see(p)).collect::<Result<_, _>>()?;
        let n = self.n;
        let through = matches!(recipe, Recipe::Through { .. });
        let far = 1e-9 * (1.0 + at.iter().fold(0.0, |m: f64, p| m.max(p.dist(at[0]))));
        if through && at.windows(2).any(|w| w[0].dist(w[1]) <= far) { return Err(say(say!("Two points of a curve in a row are at the same place."))); }
        if at.iter().all(|p| p.dist(at[0]) <= far) { return Err(say(say!("Pull the points of the curve apart."))); }
        let pts: Vec<PointId> = places.iter().map(|&p| self.take(p)).collect();
        if recipe.doubles(&pts) { return Err(say(say!("A curve needs a different point each time. To close it, use a closed curve."))); }
        self.put(Entity::Spline(Arc::new(Spline { pts: pts.clone(), recipe })), false);
        Ok(self.since(n, pts))
    }

    /// Gives a point of a spline a handle that sets the direction there, or takes it away. A new one shows where the curve goes already.
    /// Gives the helper line along it.
    pub fn set_handle(&mut self, id: EntityId, p: PointId, on: bool) -> Result<Option<EntityId>, Refusal> {
        let no = || say(say!("Pick a point that a spline runs through."));
        let (Some(i), Some(Entity::Spline(s))) = (self.index(id), self.entity(id)) else { return Err(no()) };
        let Recipe::Through { n, closed, .. } = s.recipe else { return Err(no()) };
        let Some(k) = s.pts[..n].iter().position(|&q| q == p) else { return Err(no()) };
        match (s.handle(p), on) {
            (Some(h), true) => Ok(self.ents.iter().find(|e| e.what == Entity::Line { a: p, b: h }).map(|e| e.id)),
            (None, false) => Ok(None),
            (Some(h), false) => {
                self.set_bend(id, p, false)?;
                let Some(i) = self.index(id) else { return Err(no()) };
                let line: Vec<EntityId> = self.ents.iter().filter(|e| e.help && e.what == Entity::Line { a: p, b: h }).map(|e| e.id).collect();
                self.ents[i].what.let_go([p, h]);
                self.remove(&line, &[]);
                if !self.cons.is_empty() { self.solve(); }
                Ok(None)
            }
            (None, true) => {
                let at: Vec<Point2> = s.pts.iter().map(|&q| self.pt(q)).collect();
                let h = self.push(s.recipe.handle_at(&at, k, n, closed));
                if let Entity::Spline(s) = &mut self.ents[i].what {
                    let s = Arc::make_mut(s);
                    s.pts.push(h);
                    let l = s.pts.len() - 1;
                    if let Recipe::Through { handle, .. } = &mut s.recipe { handle[k] = Some(l); }
                    s.in_order();
                }
                Ok(Some(self.put(Entity::Line { a: p, b: h }, true)))
            }
        }
    }
    /// Lets a point say how much a spline bends at its end `p`, or takes that away. Where there is no handle it gets one. A new one changes
    /// nothing. Gives the helper line from the end of the handle to it.
    pub fn set_bend(&mut self, id: EntityId, p: PointId, on: bool) -> Result<Option<EntityId>, Refusal> {
        let no = || say(say!("Pick an end of a spline that runs through its points."));
        let (Some(i), Some(Entity::Spline(s))) = (self.index(id), self.entity(id)) else { return Err(no()) };
        if !s.is_through() { return Err(no()); }
        let last = match s.pts[..s.count()].iter().position(|&q| q == p) { Some(_) if s.is_closed() && on => return Err(no()), Some(0) => false, Some(k) if k + 1 == s.count() => true, _ => return if on { Err(no()) } else { Ok(None) } };
        if !on {
            let Some([_, h, b]) = s.bends().find(|b| b[0] == p) else { return Ok(None) };
            let line: Vec<EntityId> = self.ents.iter().filter(|e| e.help && e.what == Entity::Line { a: h, b }).map(|e| e.id).collect();
            self.ents[i].what.let_go([h, b]);
            self.remove(&line, &[]);
            return Ok(None);
        }
        self.set_handle(id, p, true)?;
        let Some(Entity::Spline(s)) = self.entity(id) else { return Err(no()) };
        let Some(h) = s.handle(p) else { return Err(no()) };
        let line = |t: &Self, b: PointId| t.ents.iter().find(|e| e.what == Entity::Line { a: h, b }).map(|e| e.id);
        if let Some(b) = s.bend(p) { return Ok(line(self, b)); }
        let at: Vec<Point2> = s.pts.iter().map(|&q| self.pt(q)).collect();
        let Some(at) = s.recipe.bend_at(&at, last) else { return Err(no()) };
        let b = self.push(at);
        if let Entity::Spline(s) = &mut self.ents[i].what {
            let s = Arc::make_mut(s);
            s.pts.push(b);
            let l = s.pts.len() - 1;
            if let Recipe::Through { bend, .. } = &mut s.recipe { bend[usize::from(last)] = Some(l); }
            s.in_order();
        }
        Ok(Some(self.put(Entity::Line { a: h, b }, true)))
    }
    /// Puts one more point on a spline through points, where the curve is nearest to `at`. Without handles the curve gives a little there.
    pub fn insert_point(&mut self, id: EntityId, at: Point2) -> Result<PointId, Refusal> {
        self.check(at)?;
        let no = || say(say!("Pick a spline that runs through its points."));
        let (Some(i), Some(Entity::Spline(s)), Some(c)) = (self.index(id), self.entity(id), self.entity(id).and_then(|e| self.curve_of(&e))) else { return Err(no()) };
        if !s.is_through() { return Err(no()); }
        let p: Vec<Point2> = s.pts.iter().map(|&q| self.pt(q)).collect();
        let [a, b] = c.domain();
        let t = c.nearest(at, a, b);
        let n = s.count();
        let k = (0..n).filter(|&k| s.recipe.knot(&p, k).is_some_and(|u| u <= t)).count();
        let q = c.at(t);
        if p[..n].iter().any(|p| p.dist(q) < 1e-6 * c.reach()) { return Err(say(say!("There is a point already."))); }
        let new = self.push(q);
        if let Entity::Spline(s) = &mut self.ents[i].what {
            let s = Arc::make_mut(s);
            s.pts.insert(k, new);
            if let Recipe::Through { n, handle, bend, .. } = &mut s.recipe { *n += 1; handle.insert(k, None); for h in handle.iter_mut().chain(bend).flatten() { *h += 1; } }
        }
        Ok(new)
    }
    /// Takes a point off a spline. The curve goes on without it.
    pub fn drop_point(&mut self, id: EntityId, p: PointId) -> Result<(), Refusal> {
        let (Some(i), Some(Entity::Spline(s))) = (self.index(id), self.entity(id)) else { return Err(say(say!("Pick a point of a spline."))) };
        let Some(k) = s.pts[..s.count()].iter().position(|&q| q == p) else { return Err(say(say!("Pick a point of a spline."))) };
        let least = if s.is_closed() { 3 } else { 2 };
        if s.count() <= least { return Err(say(if least == 3 { say!("A curve needs three points.") } else { say!("A curve needs two points.") })); }
        self.set_handle_off(id, p)?;
        if let Entity::Spline(s) = &mut self.ents[i].what {
            let s = Arc::make_mut(s);
            s.pts.remove(k);
            let left = s.pts.len();
            match &mut s.recipe {
                Recipe::Through { n, handle, bend, .. } => { *n -= 1; handle.remove(k); for h in handle.iter_mut().chain(bend).flatten() { *h -= 1; } }
                Recipe::Pulled { degree, knots, weights, closed } => {
                    if !weights.is_empty() { weights.remove(k); }
                    *degree = (*degree).min(left - 1);
                    *knots = even_knots(left, *degree, *closed);
                }
                Recipe::Ellipse => {}
            }
        }
        self.remove(&[], &[]);
        Ok(())
    }
    fn set_handle_off(&mut self, id: EntityId, p: PointId) -> Result<(), Refusal> { if self.entity(id).is_some_and(|e| matches!(e, Entity::Spline(ref s) if s.is_through())) { self.set_handle(id, p, false)?; } Ok(()) }

    /// Draws the helper lines that are still missing: along the half axes of an ellipse, and along the handles of a spline.
    pub(crate) fn dress(&mut self, id: EntityId) {
        let l: Vec<[PointId; 2]> = match self.entity(id) { Some(Entity::Ellipse { c, a, b, .. }) => vec![[c, a], [c, b]], Some(Entity::Spline(s)) => s.stems(), _ => return };
        for [a, b] in l { if !self.ents.iter().any(|e| e.what == Entity::Line { a, b }) { self.put(Entity::Line { a, b }, true); } }
    }
}

/// Whether a distance can be used that may point either way.
pub(crate) fn check_way(d: f64) -> Result<(), Refusal> { if d.is_nan() { Err(say(NO_NUMBER)) } else { check_size(d.abs()) } }

/// A size that takes its number from another one if there is one.
pub(crate) fn led(kind: K, v: f64, leader: Option<ConId>) -> Ask { Ask { leader, ..kind.value(v) } }
