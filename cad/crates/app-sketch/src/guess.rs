//! What was obviously meant by freshly drawn things: nearly level becomes level, ends that nearly meet are joined, and so on.

use ecad_say::{Said, say};
use crate::bites::bites;
use crate::equations::{Job, NONE, System};
use crate::geom::{DEG, Piece, left_of, rank, round};
use crate::model::{ConKind as K, Drawn, Entity, EntityId, PointId, Sketch, Span};
use crate::state::Analysis;
use crate::wide::filled;
use kern_math::Vec2;
use std::time::Duration;

/// A constraint that seems to be meant.
#[derive(Clone, Debug, PartialEq)]
pub struct Guess {
    pub kind: K,
    /// A word for the screen: `Level`, `Joined`, `On the line`.
    pub say: Said,
}

/// A guess that was not tried yet.
#[derive(Clone)]
struct Idea {
    guess: Guess,
    /// The lower, the surer.
    q: f64,
    /// How far things have to move for it, in mm.
    way: f64,
}

/// Guessing in small bites, so that a window never waits for it.
pub struct GuessJob {
    /// The sketch with everything that was taken so far.
    now: Sketch,
    near: f64,
    ideas: Vec<Idea>,
    at: usize,
    /// What is free in it. Looked at again whenever something was taken.
    free: Option<Analysis>,
    /// Round things that are equal to another one already: one partner is enough.
    sized: Vec<EntityId>,
    out: Vec<Guess>,
}

impl Sketch {
    /// What was obviously meant by things that were just drawn. Each idea is tried on a copy, the surest first, and stays if it
    /// fits, says something new and hardly moves anything. Gives constraints to [`Sketch::add`] in this order.
    ///
    /// `near` tells how close counts as near, in mm. Without it a small part of the size of the sketch.
    pub fn guess(&self, fresh: &[EntityId], near: Option<f64>) -> Vec<Guess> { GuessJob::new(self, fresh, near).finish() }

    /// The first of all points that are held at the same place as each point.
    pub(crate) fn roots(&self) -> Vec<u32> {
        let mut root: Vec<u32> = (0..self.pts.len() as u32).collect();
        let find = |root: &[u32], mut p: u32| { while root[p as usize] != p { p = root[p as usize]; } p };
        for c in &self.cons {
            let K::Together(p, q) = c.kind else { continue };
            let (p, q) = (find(&root, p.0), find(&root, q.0));
            root[p.max(q) as usize] = p.min(q);
        }
        for p in 0..root.len() { root[p] = root[root[p] as usize]; }
        root
    }
}

impl GuessJob {
    /// See [`Sketch::guess`].
    pub fn new(sk: &Sketch, fresh: &[EntityId], near: Option<f64>) -> Self {
        let near = near.filter(|n| *n > 0.0 && n.is_finite()).unwrap_or(0.006 * sk.size());
        let mut ideas = ideas(sk, fresh, near);
        ideas.sort_by_key(|a| rank(a.q, 1e-9));
        ideas.truncate(40);
        Self { now: sk.clone(), near, ideas, at: 0, free: None, sized: vec![], out: vec![] }
    }

    /// Goes on for about this long. Gives how far it is; at 1 the answer is there.
    pub fn step(&mut self, time: Duration) -> f64 {
        bites(time, || self.bite());
        if self.at < self.ideas.len() { self.at as f64 / self.ideas.len() as f64 } else { 1.0 }
    }
    /// The answer, once it is there.
    pub fn result(&self) -> Option<&[Guess]> { (self.at >= self.ideas.len()).then_some(&self.out) }
    /// Does all that is left at once.
    pub fn finish(mut self) -> Vec<Guess> { while self.bite() {} self.out }

    /// Tries the next idea. False when there is none.
    fn bite(&mut self) -> bool {
        let Some(Idea { guess, way, .. }) = self.ideas.get(self.at).cloned() else { return false };
        self.at += 1;
        let one = match guess.kind { K::Equal(_, b) if self.now.entity(b).is_some_and(|e| e.is_round()) => Some(b), _ => None };
        if one.is_some_and(|b| self.sized.contains(&b)) { return true; }
        let mut t = self.now.clone();
        if t.tie(guess.kind).is_err() || !self.is_new(&t) { return true; }
        let s = System::new(&t, &Job::default());
        if s.fit && s.keep(&mut t) <= 2.0 * way + self.near {
            self.now = t;
            self.free = None;
            self.out.push(guess);
            self.sized.extend(one);
        }
        true
    }

    /// Whether the last constraint of `t` says something that nothing says yet. One look at what is free answers it.
    fn is_new(&mut self, t: &Sketch) -> bool {
        let a = self.free.get_or_insert_with(|| Analysis::new(&mut System::new(&self.now, &Job::default()), None));
        let mut s = System::default();
        s.compile(t, &Job::default());
        let Some(&[from, to]) = s.first.last_chunk() else { return false };
        let mut f = vec![0.0; a.free.len()];
        for q in from as usize..to as usize {
            s.look_one(q, true);
            f.fill(0.0);
            let mut l = 0.0;
            for (v, g) in filled(s.of(q), s.slopes(q)) {
                if a.id[v as usize] == NONE { continue; }
                let c = a.id[v as usize];
                l += g * g;
                match a.row_of(c) { None => f[a.free_id[c as usize] as usize] += g, Some(r) => for &(k, w) in &r.free { f[k as usize] += g * w; } }
            }
            if !s.eqs[q].quiet && f.iter().all(|f| f.abs() < 1e-6 * l.sqrt()) { return false; }
        }
        to > from
    }
}

/// Everything that nearly holds for the fresh things.
fn ideas(t: &Sketch, fresh: &[EntityId], near: f64) -> Vec<Idea> {
    let mut out = vec![];
    // `off` is 1 where it is too far off to be meant
    let mut idea = |rank: f64, off: f64, way: f64, say: Said, kind: K| if off <= 1.0 { out.push(Idea { guess: Guess { kind, say }, q: rank + off, way }); };
    let all: Vec<(&Drawn, Piece)> = t.ents.iter().filter_map(|e| Some((e, t.piece_of(&e.what)?))).collect();
    let is_fresh = |e: &Drawn| fresh.contains(&e.id);
    let ends = |e: &Drawn| e.what.ends().into_iter().flatten();
    let root = t.roots();
    let spot = |p: PointId| root[p.0 as usize];
    let touch = |e: &Drawn, f: &Drawn| ends(e).find_map(|p| ends(f).find(|&q| spot(p) == spot(q)).map(|q| (p, q)));
    // the way a thing leaves its end `p`, and how long it is, or how big
    let away = |e: &Drawn, g: &Piece, p: PointId| if ends(e).next() == Some(p) { g.at(0.0).1 } else { -g.at(1.0).1 };
    let len = |e: &Drawn, g: &Piece| if e.what.is_round() { t.radius_of(&e.what) } else { g.length() };
    let angle = |u: Vec2, v: Vec2| u.cross(v).atan2(u.dot(v)).abs() * DEG;
    let mut busy = vec![0u32; t.pts.len()];
    for p in all.iter().flat_map(|(e, _)| ends(e)) { busy[spot(p) as usize] += 1; }
    let used = t.used();

    for (i, (e, g)) in all.iter().enumerate().filter(|(_, (e, _))| is_fresh(e)) {
        // a loose end: another point close by, or something it stops at
        for p in ends(e).filter(|&p| busy[spot(p) as usize] < 2) {
            let (at, mut best) = (t.pt(p), near);
            let mut to = None;
            for &q in &used {
                let d = at.dist(t.pt(q));
                if spot(q) != spot(p) && d < best && !e.what.points().any(|o| o == q) { (best, to) = (d, Some(q)); }
            }
            if let Some(q) = to { idea(0.0, best / near, best, say!("Joined"), K::Together(q, p)); continue; }
            let mut to = None;
            for (f, h) in all.iter().filter(|(f, _)| f.id != e.id) {
                let q = h.foot(at);
                let d = q.dist(at);
                if d < best - if to.is_some() { 1e-9 } else { 0.0 } && h.within(q, 0.0) { (best, to) = (d, Some(f)); }
            }
            if let Some(f) = to { idea(0.1, best / near, best, match f.what.word() { "circle" => say!("On the circle"), "arc" => say!("On the arc"), "ellipse" => say!("On the ellipse"), "spline" | "conic" => say!("On the curve"), _ => say!("On the line") }, K::On(p, f.id)); }
        }
        let r = len(e, g);
        if let Piece::Line { a, b } = *g {
            let w = (b - a).y.atan2((b - a).x) * DEG;
            let tilt = (w - 180.0 * round(w / 180.0)).abs();
            idea(1.0, tilt / 3.0, r * tilt / DEG, say!("Level"), K::Level(Span::Line(e.id)));
            idea(1.0, (90.0 - tilt) / 3.0, r * (90.0 - tilt) / DEG, say!("Upright"), K::Upright(Span::Line(e.id)));
        }
        for (j, (f, h)) in all.iter().enumerate() {
            if j == i || (is_fresh(f) && j > i) { continue; }
            let (t0, s) = (touch(e, f), len(f, h));
            let (big, small, d) = (r.max(s), r.min(s), (r - s).abs());
            let (a, b) = (f.id, e.id);
            let bend = t0.map(|(p, q)| angle(away(e, g, p), away(f, h, q)));
            match ((e.what.centre(), g), (f.what.centre(), h)) {
                ((None, &Piece::Line { a: e0, b: e1 }), (None, &Piece::Line { a: f0, b: f1 })) => match bend {
                    Some(w) => {
                        let w = (90.0 - w).abs();
                        idea(3.0, w / 3.0, small * w / DEG, say!("Square"), K::Square(a, b));
                        idea(7.0, d / (0.015 * big), d, say!("Same length"), K::Equal(a, b));
                    }
                    None => if all.iter().any(|(o, _)| o.id != a && o.id != b && touch(o, e).is_some() && touch(o, f).is_some()) {
                        let w = angle(e1 - e0, f1 - f0);
                        let w = w.min(180.0 - w);
                        idea(6.0, w / 2.0, small * w / DEG, say!("Parallel"), K::Parallel(a, b));
                    },
                },
                ((_, Piece::Free(_)), _) | (_, (_, Piece::Free(_))) => {
                    if let Some(w) = bend { let w = 180.0 - w; idea(2.0, w / 6.0, small * w / DEG, say!("Tangent"), K::Tangent(a, b)); }
                    if let (Some(c), Some(m)) = (e.what.centre(), f.what.centre()) && c != m { let apart = t.pt(c).dist(t.pt(m)); idea(4.0, apart / near, apart, say!("Same centre"), K::Concentric(a, b)); }
                }
                (one, other) => {
                    if let Some(w) = bend { let w = 180.0 - w; idea(2.0, w / 6.0, small * w / DEG, say!("Tangent"), K::Tangent(a, b)); }
                    let whole = t0.is_none() && [e, f].iter().any(|e| matches!(e.what, Entity::Circle { .. }));
                    let gap = match (one, other) {
                        ((Some(c), _), (Some(m), _)) => {
                            let apart = t.pt(c).dist(t.pt(m));
                            if c != m { idea(4.0, apart / near, apart, say!("Same centre"), K::Concentric(a, b)); }
                            if apart > near || t0.is_some() { idea(5.0, d / (0.03 * big), d, say!("Same size"), K::Equal(a, b)); }
                            (apart >= near).then(|| (apart - r - s).abs().min((apart - d).abs()))
                        }
                        ((Some(c), _), (_, &Piece::Line { a, b })) if h.within(h.foot(t.pt(c)), 0.0) => Some((left_of(t.pt(c), a, b).abs() - r).abs()),
                        ((_, &Piece::Line { a, b }), (Some(c), _)) if g.within(g.foot(t.pt(c)), 0.0) => Some((left_of(t.pt(c), a, b).abs() - s).abs()),
                        _ => None,
                    };
                    if let Some(gap) = gap.filter(|_| whole) { idea(2.5, gap / near, gap, say!("Tangent"), K::Tangent(a, b)); }
                }
            }
        }
    }
    out
}
