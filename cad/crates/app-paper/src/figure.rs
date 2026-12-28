//! Sizes as they are drawn: the lines of a size for any place of its text, and the places that are worth a try.

use crate::block::Block;
use crate::drawing::Text;
use crate::sheet::{SizeId, ViewId};
use crate::trace::{Rect, Trace, polar};
use kern_math::Vec2;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// For lines of 0.5 mm; larger with the pen.
const ARROW: f64 = 3.0;
const TAIL: f64 = 2.5;
const LIFT: f64 = 1.0;
/// The first row of sizes outside of a view, and how far the next ones are.
const FIRST: f64 = 10.0;
const ROW: f64 = 7.0;

/// One end of a straight size: where it is along the size, how far the thing reaches across, and how far from it its line begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct End { pub x: f64, pub lo: f64, pub hi: f64, pub gap: [f64; 2] }

/// A circle one can point at, on the paper: only where one of its arcs is, told by the angle where it begins and how far it goes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rim { pub c: Vec2, pub r: f64, pub arcs: Vec<(f64, f64)> }

/// What a size holds on to, on the paper.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shape {
    Straight { d: Vec2, a: End, b: End },
    Round(Vec<Rim>),
    /// Places with what leads away from the part there. On a face seen from the front the line ends in a dot.
    Spots { at: Vec<(Vec2, Vec2)>, dot: bool },
    /// Around `c`, from one angle on. Along both rays the things that are measured begin and end this far out.
    Angle { c: Vec2, from: f64, sweep: f64, reach: [(f64, f64); 2] },
    /// One line with a number at its end.
    Row { d: Vec2, end: End },
    Free(Vec2),
}

/// How the words are joined to what they are about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tie { /** On a line. */ Shelf, /** At the side of a frame. */ Frame, /** By the triangle of a datum. */ Datum, /** The sign of a surface, which can stand on the part itself. */ Sign }

/// A size of which everything but the place is known.
#[derive(Clone, Debug)]
pub(crate) struct Ready {
    pub id: SizeId,
    pub view: ViewId,
    pub shape: Shape,
    pub words: Block,
    /// Frames that hang below its line.
    pub under: Block,
    /// The frame of a datum hangs below that, with its triangle.
    pub datum: Block,
    pub tie: Tie,
    pub value: f64,
    pub k: f64,
}

/// A box around words: its middle, half of its width and height, and how it is turned on the paper, clockwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slab { pub c: Vec2, pub w: f64, pub h: f64, pub turn: f64 }

/// A size as it stands on the paper.
#[derive(Clone, Debug, Default)]
pub(crate) struct Figure {
    /// The line that is measured along comes first, if there is one.
    pub lines: Vec<(Vec2, Vec2)>,
    pub main: bool,
    pub arcs: Vec<Trace>,
    /// The tip, and the direction it points in.
    pub arrows: Vec<(Vec2, Vec2)>,
    pub dots: Vec<Vec2>,
    pub fills: Vec<Vec<Vec2>>,
    pub words: Vec<Text>,
    pub frames: Vec<Vec<Vec2>>,
    pub slabs: Vec<Slab>,
    /// What makes this place worse than another one by itself.
    pub cost: f64,
}

/// The direction words are written in along a line: read from below or from the right. As an angle counted counter-clockwise.
pub(crate) fn reading(d: Vec2) -> f64 {
    let w = (-d.y).atan2(d.x);
    if w > FRAC_PI_2 + 0.4 { w - PI } else if w <= -FRAC_PI_2 + 0.4 { w + PI } else { w }
}

impl Slab {
    pub(crate) fn corners(&self) -> [Vec2; 4] { let (x, y) = (polar(self.w, self.turn), polar(self.h, self.turn + FRAC_PI_2)); [self.c - x - y, self.c + x - y, self.c + x + y, self.c - x + y] }
    /// The part of a straight piece that lies inside, as numbers between 0 at its start and 1 at its end.
    fn span(&self, a: Vec2, b: Vec2) -> Option<(f64, f64)> {
        let (s, c) = self.turn.sin_cos();
        let own = |p: Vec2| { let q = p - self.c; [q.x * c + q.y * s, q.y * c - q.x * s] };
        let (p, q) = (own(a), own(b));
        let (mut lo, mut hi) = (0f64, 1f64);
        for (i, m) in [self.w, self.h].into_iter().enumerate() {
            let d = q[i] - p[i];
            if d.abs() < 1e-9 { if p[i].abs() > m { return None; } continue; }
            let (u, v) = ((-m - p[i]) / d, (m - p[i]) / d);
            (lo, hi) = (lo.max(u.min(v)), hi.min(u.max(v)));
            if lo >= hi { return None; }
        }
        Some((lo, hi))
    }
    /// How much of a straight piece lies inside.
    pub(crate) fn inside(&self, a: Vec2, b: Vec2) -> f64 { self.span(a, b).map_or(0.0, |(lo, hi)| (hi - lo) * a.dist(b) + 1e-6) }
    /// What of a straight piece stays when everything in some boxes is taken out of it.
    pub(crate) fn around(list: &[Slab], a: Vec2, b: Vec2) -> Vec<(Vec2, Vec2)> {
        let mut l: Vec<(f64, f64)> = list.iter().filter_map(|s| s.span(a, b)).collect();
        l.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let (mut out, mut x) = (vec![], 0.0);
        for (lo, hi) in l { if lo > x { out.push((a.lerp(b, x), a.lerp(b, lo))); } x = f64::max(x, hi); }
        if x < 1.0 { out.push((a.lerp(b, x), b)); }
        out
    }
    pub(crate) fn meets(&self, o: &Slab) -> bool {
        if self.c.dist(o.c) > self.w.hypot(self.h) + o.w.hypot(o.h) { return false; }
        let (p, q) = (self.corners(), o.corners());
        (0..4).any(|i| self.inside(q[i], q[(i + 1) % 4]) > 0.0 || o.inside(p[i], p[(i + 1) % 4]) > 0.0)
    }
}

/// The angle of an arc that is nearest to a given one, and how far off that is.
fn clamp(arcs: &[(f64, f64)], t: f64) -> (f64, f64) {
    arcs.iter().map(|(from, sweep)| {
        let d = (t - from).rem_euclid(TAU);
        if d <= *sweep { (t, 0.0) } else { let (over, under) = (d - sweep, TAU - d); if over < under { (from + sweep, over) } else { (*from, under) } }
    }).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((t, 0.0))
}

impl Figure {
    /// Writes a block with the left end of its line at `at`, in a direction.
    fn write(&mut self, b: &Block, at: Vec2, turn: f64, pen: f64) {
        if b.is_empty() { return; }
        let (s, c) = turn.sin_cos();
        let put = |p: Vec2| at + Vec2::new(c, -s) * p.x + Vec2::new(-s, -c) * p.y;
        for (p, t, h) in &b.words { self.words.push(Text { at: put(*p), text: t.clone(), h: *h, turn, pen: h / 10.0 }); }
        self.frames.extend(b.lines.iter().map(|l| l.iter().map(|p| put(*p)).collect::<Vec<_>>()));
        self.slabs.push(Slab { c: put(Vec2::new(0.5 * b.w, 0.5 * (b.up - b.low))), w: 0.5 * b.w + 0.6 * pen, h: 0.5 * (b.up + b.low) + 0.5 * pen, turn: -turn });
    }
    pub(crate) fn bounds(&self) -> Rect {
        let mut r = Rect::of(self.lines.iter().flat_map(|l| [l.0, l.1]).chain(self.slabs.iter().flat_map(|s| s.corners())).chain(self.arrows.iter().map(|a| a.0)).chain(self.fills.iter().flatten().copied()));
        for a in &self.arcs { r = r.with(&a.bounds()); }
        r
    }
}

impl Ready {
    fn lift(&self) -> f64 { if self.tie == Tie::Sign { 0.0 } else { (LIFT * self.k).max(self.words.low + 0.6 * self.k) } }
    /// The place on the paper the text's place is told from.
    pub(crate) fn anchor(&self) -> Vec2 {
        match &self.shape {
            Shape::Straight { d, a, b } => *d * (0.5 * (a.x + b.x)) + d.perp() * (0.25 * (a.lo + a.hi + b.lo + b.hi)),
            Shape::Round(l) => l.first().map_or(Vec2::ZERO, |r| r.c),
            Shape::Spots { at, .. } => at.first().map_or(Vec2::ZERO, |s| s.0),
            Shape::Angle { c, .. } | Shape::Free(c) => *c,
            Shape::Row { d, end } => *d * end.x + d.perp() * (0.5 * (end.lo + end.hi)),
        }
    }
    /// Where the text has to be so that the line of a straight size lies at `t` across it and the text `u` from the middle.
    fn seat(&self, d: Vec2, u: f64, t: f64) -> Vec2 {
        let (s, c) = reading(d).sin_cos();
        let a = self.anchor();
        d * u + d.perp() * (t - a.dot(d.perp())) + Vec2::new(-s, -c) * (self.lift() + 0.5 * self.words.up)
    }

    /// The size with the middle of its text at `at` from its anchor.
    pub(crate) fn figure(&self, at: Vec2) -> Figure {
        let mut f = Figure::default();
        let k = self.k;
        let text = self.anchor() + at;
        let (w, up, lift) = (self.words.w, self.words.up, self.lift());
        match &self.shape {
            Shape::Straight { d, a, b } => {
                let (d, n) = (*d, d.perp());
                let turn = reading(d);
                let (s, c) = turn.sin_cos();
                let (e, high) = (Vec2::new(c, -s), Vec2::new(-s, -c));
                let line = text - high * (lift + 0.5 * up);
                let (t, u) = (line.dot(n), line.dot(d));
                let on = |x: f64| d * x + n * t;
                let l = b.x - a.x;
                let fits = l >= (2.0 * ARROW + 1.5) * k;
                let half = 0.5 * w.max(self.under.w);
                let (mut from, mut to) = if fits { (a.x, b.x) } else { (a.x - (ARROW + TAIL) * k, b.x + (ARROW + TAIL) * k) };
                if u < a.x || u > b.x { from = from.min(u - half - k); to = to.max(u + half + k); }
                f.lines.push((on(from), on(to)));
                f.main = true;
                f.arrows.push((on(a.x), if fits { -d } else { d }));
                f.arrows.push((on(b.x), if fits { d } else { -d }));
                for q in [a, b] {
                    let past = 2.0 * k;
                    if t + past > q.hi + q.gap[1] { f.lines.push((d * q.x + n * (q.hi + q.gap[1]), on(q.x) + n * past)); } else if t - past < q.lo - q.gap[0] { f.lines.push((d * q.x + n * (q.lo - q.gap[0]), on(q.x) - n * past)); }
                }
                f.write(&self.words, text - high * (0.5 * up) - e * (0.5 * w), turn, k);
                self.hang(&mut f, line - e * (0.5 * self.under.w.max(self.datum.w)), turn);
                // long lines away from the part are harder to follow, and a text beside its size too
                let away = if t > a.hi.max(b.hi) { t - 0.5 * (a.hi + b.hi) } else if t < a.lo.min(b.lo) { 0.5 * (a.lo + b.lo) - t } else { 0.0 };
                f.cost += 0.05 * away / k + if (u - 0.5 * (a.x + b.x)).abs() > 0.5 { 0.8 } else { 0.0 };
            }
            Shape::Round(rims) => {
                let side = |c: Vec2| if text.x >= c.x { 1.0 } else { -1.0 };
                let base = text.y + 0.5 * up + lift;
                let bend = |c: Vec2| Vec2::new(text.x - side(c) * (0.5 * w + k), base);
                let Some(rim) = rims.iter().min_by(|a, b| (bend(a.c).dist(a.c) - a.r).abs().total_cmp(&(bend(b.c).dist(b.c) - b.r).abs())) else { return f };
                let q = bend(rim.c);
                // a hollow round is pointed at from its middle, everything else from outside
                let turn = (q - rim.c).y.atan2((q - rim.c).x);
                let (near, far) = (clamp(&rim.arcs, turn), clamp(&rim.arcs, turn + PI));
                let (t, off) = if far.1 + 1e-9 < near.1 { far } else { near };
                let tip = rim.c + polar(rim.r, t);
                self.leader(&mut f, tip, q, side(rim.c), text, false);
                // it points at the middle, runs neither level nor upright, and is not longer than it has to be
                let lean = (t.rem_euclid(FRAC_PI_2) - FRAC_PI_2 * 0.5).abs() / (FRAC_PI_2 * 0.5);
                // at the end of an arc one cannot tell it from what comes next
                let end = rim.arcs.iter().any(|(from, sweep)| *sweep < TAU - 0.1 && { let u = (t - from + 1e-9).rem_euclid(TAU) / sweep; u < 1.01 && !(0.12..=0.88).contains(&u) });
                f.cost += 0.06 * q.dist(tip) / k + 1.2 * lean * lean + 8.0 * off + if end { 2.5 } else { 0.0 } + if q.dist(rim.c) < rim.r { 1.5 } else { 0.0 } + if q.dist(tip) < 4.0 * k { 6.0 } else { 0.0 };
            }
            Shape::Spots { at, dot } => {
                if self.tie == Tie::Datum {
                    let Some((p, n)) = at.iter().min_by(|a, b| a.0.dist(text).total_cmp(&b.0.dist(text))) else { return f };
                    let (tip, x) = (*p + *n * (2.6 * k), n.perp() * (1.6 * k));
                    f.fills.push(vec![*p - x, *p + x, tip]);
                    f.write(&self.words, Vec2::new(text.x - 0.5 * w, text.y + 0.5 * (up - self.words.low)), 0.0, k);
                    // to the middle of the nearest side of the frame
                    let (h, v) = (Vec2::new(0.5 * w, 0.0), Vec2::new(0.0, 0.5 * (up + self.words.low)));
                    let side = [text - h, text + h, text - v, text + v].into_iter().min_by(|a, b| a.dist(tip).total_cmp(&b.dist(tip))).unwrap_or(text);
                    f.lines.push((tip, side));
                    let d = (side - tip).normalized().unwrap_or(*n);
                    f.cost += 0.08 * side.dist(tip) / k + 3.0 * (1.0 - d.dot(*n)) + if side.dist(tip) < k { 4.0 } else { 0.0 };
                    return f;
                }
                if self.tie == Tie::Sign {
                    // standing on the part itself, where that looks up
                    let foot = Vec2::new(text.x - 0.5 * w + 2.9 * k, text.y + 0.5 * up);
                    if at.iter().any(|(p, n)| n.y < -0.99 && p.dist(foot) < 0.6 * k) { f.write(&self.words, Vec2::new(text.x - 0.5 * w, foot.y), 0.0, k); return f; }
                }
                let side = |p: Vec2| if text.x >= p.x { 1.0 } else { -1.0 };
                let base = if self.tie == Tie::Frame { text.y } else { text.y + 0.5 * up + lift };
                let bend = |p: Vec2| Vec2::new(text.x - side(p) * (0.5 * w + if self.tie == Tie::Frame { 3.0 * k } else { k }), base);
                let bad = |(p, n): &(Vec2, Vec2)| { let q = bend(*p); let d = (q - *p).normalized().unwrap_or(*n); q.dist(*p) + 12.0 * k * (0.6 - d.dot(*n)).max(0.0) };
                let Some(spot) = at.iter().min_by(|a, b| bad(a).total_cmp(&bad(b))) else { return f };
                let q = bend(spot.0);
                self.leader(&mut f, spot.0, q, side(spot.0), text, *dot);
                let d = (q - spot.0).normalized().unwrap_or(spot.1);
                f.cost += 0.06 * q.dist(spot.0) / k + 3.0 * (0.8 - d.dot(spot.1)).max(0.0) + if q.dist(spot.0) < 4.0 * k { 6.0 } else { 0.0 } + 1.5 * d.x.abs().max(d.y.abs()).powi(8);
            }
            Shape::Angle { c, from, sweep, reach } => {
                let p = text - *c;
                let r = (p.norm() - lift - 0.5 * up).max(2.0 * k);
                let mut m = p.y.atan2(p.x);
                let mid = from + 0.5 * sweep;
                m += TAU * ((mid - m) / TAU).round();
                let on = |t: f64, r: f64| *c + polar(r, t);
                let fits = r * sweep >= (2.0 * ARROW + 1.5) * k;
                let more = if fits { 0.0 } else { (ARROW + TAIL) * k / r };
                let wide = (0.5 * w + k) / r;
                let (mut lo, mut hi) = (from - more, from + sweep + more);
                if m < *from { lo = lo.min(m - wide); } else if m > from + sweep { hi = hi.max(m + wide); }
                f.arcs.push(Trace::Arc { c: *c, r, from: lo, sweep: (hi - lo).min(TAU) });
                // an arrow lies on the chord of the arc, so that it does not point away from it
                let lean = 0.5 * ARROW * k / r;
                for (t, s) in [(*from, -1.0), (from + sweep, 1.0)] { let s = if fits { s } else { -s }; let d = polar(1.0, t - s * lean + FRAC_PI_2) * s; f.arrows.push((on(t, r), d)); }
                for (t, (near, far)) in [(*from, reach[0]), (from + sweep, reach[1])] { let (a, b) = if r + 2.0 * k > far + k { (far + k, r + 2.0 * k) } else if r - 2.0 * k < near - k { (near - k, r - 2.0 * k) } else { continue }; f.lines.push((on(t, a), on(t, b))); }
                let turn = reading(polar(1.0, m + FRAC_PI_2));
                let (s, co) = turn.sin_cos();
                f.write(&self.words, text - Vec2::new(-s, -co) * (0.5 * (up - self.words.low)) - Vec2::new(co, -s) * (0.5 * w), turn, k);
                f.cost += 0.05 * r / k + if (m - mid).abs() > 0.5 * sweep { 1.0 } else { 0.0 } + if r > reach[0].1.max(reach[1].1) + 40.0 * k { 3.0 } else { 0.0 };
            }
            Shape::Row { d, end } => {
                let (d, n) = (*d, d.perp());
                let turn = reading(n);
                let (s, c) = turn.sin_cos();
                let (t, x) = (text.dot(n), text.dot(d));
                let up_side = t > 0.5 * (end.lo + end.hi);
                let sign = if up_side { 1.0 } else { -1.0 };
                let start = if up_side { end.hi + end.gap[1] } else { end.lo - end.gap[0] };
                let stop = t - sign * (0.5 * w + k);
                let on = |x: f64, t: f64| d * x + n * t;
                if (x - end.x).abs() < 0.3 * k { f.lines.push((on(end.x, start), on(end.x, stop))); } else {
                    // neighbours that are too close step aside
                    let (p, q) = (stop - sign * 7.0 * k, stop - sign * 3.0 * k);
                    f.lines.extend([(on(end.x, start), on(end.x, p)), (on(end.x, p), on(x, q)), (on(x, q), on(x, stop))]);
                    f.cost += 1.0;
                }
                f.write(&self.words, text - Vec2::new(-s, -c) * (0.5 * (up - self.words.low)) - Vec2::new(c, -s) * (0.5 * w), turn, k);
                f.cost += 0.05 * (stop - start).abs() / k;
            }
            Shape::Free(_) => f.write(&self.words, Vec2::new(text.x - 0.5 * w, text.y + 0.5 * (up - self.words.low)), 0.0, k),
        }
        f
    }

    /// A line from its tip over a bend to the words.
    fn leader(&self, f: &mut Figure, tip: Vec2, bend: Vec2, side: f64, text: Vec2, dot: bool) {
        let (k, w) = (self.k, self.words.w);
        f.lines.push((tip, bend));
        if dot { f.dots.push(tip); } else { f.arrows.push((tip, (tip - bend).normalized().unwrap_or(Vec2::new(-side, 0.0)))); }
        let left = text.x - 0.5 * w;
        if self.tie == Tie::Frame {
            f.lines.push((bend, Vec2::new(text.x - side * 0.5 * w, bend.y)));
            f.write(&self.words, Vec2::new(left, text.y + 0.5 * (self.words.up - self.words.low)), 0.0, k);
            return;
        }
        let long = w.max(self.under.w).max(if self.datum.is_empty() { 0.0 } else { self.datum.w });
        f.lines.push((bend, bend + Vec2::new(side * (if side > 0.0 { long } else { w } + 2.0 * k), 0.0)));
        f.write(&self.words, Vec2::new(left, bend.y - self.lift()), 0.0, k);
        self.hang(f, Vec2::new(left, bend.y), 0.0);
    }

    /// Frames, and the letter of a datum, below the line of a size. `at` is the left end on that line.
    fn hang(&self, f: &mut Figure, at: Vec2, turn: f64) {
        let k = self.k;
        let (s, c) = turn.sin_cos();
        let put = |x: f64, y: f64| at + Vec2::new(c, -s) * x + Vec2::new(s, c) * y;
        let mut y = 0.0;
        if !self.under.is_empty() { y += 1.2 * k; f.write(&self.under, put(0.0, y + self.under.up), turn, k); y += self.under.up + self.under.low; }
        if !self.datum.is_empty() {
            let x = 0.5 * self.datum.w;
            f.fills.push(vec![put(x - 1.6 * k, y), put(x + 1.6 * k, y), put(x, y + 2.6 * k)]);
            f.lines.push((put(x, y + 2.6 * k), put(x, y + 4.0 * k)));
            f.write(&self.datum, put(0.0, y + 4.0 * k + self.datum.up), turn, k);
        }
    }

    /// Places for the text that are worth a try: `on` is the box around the view, `more` asks for places further away as well.
    pub(crate) fn seats(&self, on: &Rect, more: bool) -> Vec<Vec2> {
        let k = self.k;
        let (w, up, lift) = (self.words.w, self.words.up, self.lift());
        let mut out = vec![];
        let corners = [on.min, on.max, Vec2::new(on.min.x, on.max.y), Vec2::new(on.max.x, on.min.y)];
        let ends = |n: Vec2| corners.iter().map(|c| c.dot(n)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, x| (a.0.min(x), a.1.max(x)));
        match &self.shape {
            Shape::Straight { d, a, b } => {
                let l = b.x - a.x;
                let next = 0.5 * l + if l >= (2.0 * ARROW + 1.5) * k { 1.5 * k } else { (ARROW + 1.5) * k } + 0.5 * w.max(self.under.w);
                let tight = w + 1.0 * k > l;
                let shifts: Vec<f64> = if tight { vec![next, -next] } else { vec![0.0, 0.25 * l, -0.25 * l] };
                let (lo, hi) = ends(d.perp());
                let rows = if more { 14 } else { 7 };
                for j in 0..rows { for t in [hi + (FIRST + ROW * j as f64) * k, lo - (FIRST + ROW * j as f64) * k] { for u in &shifts { out.push(self.seat(*d, *u, t)); } } }
                // close to one of both things, for small ones far inside of a view, and right between them where they face each other
                let mut near: Vec<f64> = [8.0, 14.0, 21.0].iter().flat_map(|g| [a.hi + g * k, b.hi + g * k, a.lo - g * k, b.lo - g * k]).collect();
                let (x, y) = (a.lo.max(b.lo), a.hi.min(b.hi));
                if y - x > 6.0 * k { near.extend([0.5, 0.25, 0.75].map(|u| x + (y - x) * u)); }
                // how large all of it is stands outside
                let all = ends(*d);
                if l > 0.98 * (all.1 - all.0) { near.clear(); }
                near.retain(|t| *t < hi - 2.0 * k && *t > lo + 2.0 * k);
                crate::tools::tidy(&mut near, 0.5 * k);
                for t in near { for u in &shifts { out.push(self.seat(*d, *u, t)); } }
            }
            Shape::Round(rims) => {
                let first = self.anchor();
                let many = (72 / rims.len().max(1)).clamp(12, 36);
                for r in rims.iter().take(24) {
                    // all around, and on each arc itself, since a flat one can lie between two of those
                    let on_it = r.arcs.iter().filter(|a| a.1 < PI).flat_map(|a| [0.5, 0.3, 0.7].map(|u| a.0 + u * a.1));
                    for t in (0..many).map(|i| TAU * (i as f64 + 0.5) / many as f64).chain(on_it) {
                    if clamp(&r.arcs, t).1 > 0.02 { continue; }
                    let (d, side) = (polar(1.0, t), if t.cos() >= 0.0 { 1.0 } else { -1.0 });
                    // to just outside of the view, and some places inside of it
                    let out_of = { let x = if d.x > 1e-9 { (on.max.x - r.c.x) / d.x } else if d.x < -1e-9 { (on.min.x - r.c.x) / d.x } else { f64::INFINITY }; let y = if d.y > 1e-9 { (on.max.y - r.c.y) / d.y } else if d.y < -1e-9 { (on.min.y - r.c.y) / d.y } else { f64::INFINITY }; x.min(y) - r.r };
                    let mut far = vec![9.0 * k, 15.0 * k, 22.0 * k];
                    far.extend([5.0, 11.0, 18.0, 26.0].map(|x| out_of.max(0.0) + x * k));
                    if more { far.extend([35.0, 46.0, 58.0].map(|x| out_of.max(0.0) + x * k)); }
                    let flat = r.r > 30.0 * k && r.arcs.iter().all(|a| a.1 < PI);
                    if !flat && 2.0 * r.r > 2.2 * w + 6.0 * k { far.push(-0.45 * r.r); }
                    // the middle of a flat arc can be far off the paper: then from the hollow side, close to it
                    if flat { far.extend([-9.0, -15.0, -22.0, -30.0].map(|x| x * k)); }
                    for l in far { if !(l.is_finite() && l < 260.0 * k) { continue; } out.push(r.c + d * (r.r + l) + Vec2::new(side * (0.5 * w + k), -(lift + 0.5 * up)) - first); }
                    // over the middle to the hollow side of a round
                    if !flat && r.arcs.iter().all(|a| a.1 < PI) { for l in [5.0, 9.0, 14.0, 20.0, 28.0] { out.push(r.c - d * (l * k) + Vec2::new(-side * (0.5 * w + k), -(lift + 0.5 * up)) - first); } }
                } }
            }
            Shape::Spots { at, .. } => {
                let first = self.anchor();
                for (p, n) in at.iter().take(24) {
                    if self.tie == Tie::Sign && n.y < -0.99 { out.push(*p + Vec2::new(0.5 * w - 2.9 * k, -0.5 * up) - first); }
                    for turn in [0.0, 0.6, -0.6, 1.0, -1.0, 1.3, -1.3] {
                        let t = n.y.atan2(n.x) + turn;
                        let (d, side) = (polar(1.0, t), if t.cos() >= 0.0 { 1.0 } else { -1.0 });
                        let far: &[f64] = if more { &[7.0, 11.0, 16.0, 23.0, 32.0, 43.0, 56.0, 70.0] } else { &[7.0, 11.0, 16.0, 23.0, 32.0] };
                        for l in far {
                            let q = *p + d * (l * k);
                            let t = match self.tie { Tie::Datum => q + Vec2::new(d.x * 0.5 * w, d.y * 0.5 * up), Tie::Frame => q + Vec2::new(side * (0.5 * w + 3.0 * k), 0.0), _ => q + Vec2::new(side * (0.5 * w + k), -(lift + 0.5 * up)) };
                            out.push(t - first);
                        }
                    }
                }
            }
            Shape::Angle { from, sweep, reach, .. } => {
                let high = lift + 0.5 * up;
                let base = reach[0].1.max(reach[1].1);
                for r in [10.0, 14.0, 19.0, 25.0, 32.0, 40.0].iter().map(|r| r * k).chain([8.0, 14.0, 21.0, 28.0].iter().map(|r| base + r * k)) {
                    let next = 0.5 * sweep + (0.5 * w + (ARROW + 2.0) * k) / r;
                    let fits = r * sweep > w + 2.0 * k;
                    for m in if fits { vec![0.0, 0.25 * sweep, -0.25 * sweep] } else { vec![next, -next, 0.0] } { out.push(polar(r + high, from + 0.5 * sweep + m)); }
                }
            }
            Shape::Row { d, end } => {
                let (lo, hi) = ends(d.perp());
                let a = self.anchor();
                for t in [hi + 8.0 * k + 0.5 * w, lo - 8.0 * k - 0.5 * w] { for x in [0.0, 5.5, -5.5, 11.0, -11.0] { out.push(*d * (end.x + x * k) + d.perp() * t - a); } }
            }
            // free words stand above each other in the corner
            Shape::Free(_) => for i in 0..if more { 40 } else { 16 } { out.push(Vec2::new(0.5 * w, -0.5 * (up - self.words.low) - self.words.low - i as f64 * 1.7 * 3.5 * k)); },
        }
        out
    }

    /// Where the text goes when somebody drops it at a place, given from the anchor: small slips from the middle are put right.
    pub(crate) fn drop(&self, at: Vec2) -> Vec2 {
        match &self.shape {
            Shape::Straight { d, a, b } => { let (s, c) = reading(*d).sin_cos(); let line = self.anchor() + at - Vec2::new(-s, -c) * (self.lift() + 0.5 * self.words.up); let u = line.dot(*d) - 0.5 * (a.x + b.x); self.seat(*d, if u.abs() < 1.5 * self.k { 0.0 } else { u }, line.dot(d.perp())) }
            _ => at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::Bit;

    fn ready(shape: Shape, t: &str) -> Ready { Ready { id: SizeId(1), view: ViewId(1), shape, words: Block::new(&[vec![Bit::Text(t.into())]], 3.5), under: Block::default(), datum: Block::default(), tie: Tie::Shelf, value: 0.0, k: 1.0 } }
    fn end(x: f64, lo: f64, hi: f64) -> End { End { x, lo, hi, gap: [1.0; 2] } }

    #[test]
    fn a_straight_size_stands_as_the_rules_say() {
        let r = ready(Shape::Straight { d: Vec2::new(1.0, 0.0), a: end(10.0, 20.0, 40.0), b: end(60.0, 20.0, 40.0) }, "50");
        let f = r.figure(r.seat(Vec2::new(1.0, 0.0), 0.0, 50.0));
        // the line 10 mm below, arrows at its ends, two lines from 1 mm off the part to 2 mm past it
        assert_eq!(f.lines[0], (Vec2::new(10.0, 50.0), Vec2::new(60.0, 50.0)));
        assert_eq!(f.lines[1], (Vec2::new(10.0, 41.0), Vec2::new(10.0, 52.0)));
        assert_eq!(f.arrows[0], (Vec2::new(10.0, 50.0), Vec2::new(-1.0, 0.0)));
        // the text one millimetre above the line, in the middle
        let t = &f.words[0];
        assert!((t.at.y - 49.0).abs() < 1e-9 && (t.at.x + 0.5 * t.width() - 35.0).abs() < 1e-9 && t.turn == 0.0);
        // upright it is read from the right
        let r = ready(Shape::Straight { d: Vec2::new(0.0, 1.0), a: end(10.0, 0.0, 5.0), b: end(60.0, 0.0, 5.0) }, "50");
        for row in [-9.0, 14.0] { let f = r.figure(r.seat(Vec2::new(0.0, 1.0), 0.0, row)); assert!((f.words[0].turn - FRAC_PI_2).abs() < 1e-9 && (f.words[0].at.x - (-row - 1.0)).abs() < 1e-9, "{:?}", f.words[0]); }
        // too short for arrows inside: they come from outside and the text stands beside
        let r = ready(Shape::Straight { d: Vec2::new(1.0, 0.0), a: end(10.0, 0.0, 5.0), b: end(14.0, 0.0, 5.0) }, "4");
        let s = r.seats(&Rect::new(0.0, 0.0, 50.0, 5.0), false);
        let f = r.figure(s[0]);
        assert_eq!(f.arrows[0].1, Vec2::new(1.0, 0.0));
        assert!(f.lines[0].0.x < 5.0 && f.slabs[0].inside(f.lines[1].0, f.lines[1].1) == 0.0 && f.slabs[0].inside(f.lines[0].0, f.lines[0].1) == 0.0);
    }

    #[test]
    fn a_line_to_a_circle_points_at_its_middle() {
        let r = ready(Shape::Round(vec![Rim { c: Vec2::new(50.0, 50.0), r: 5.0, arcs: vec![(0.0, TAU)] }]), "⌀10");
        for at in r.seats(&Rect::new(0.0, 0.0, 100.0, 100.0), true) {
            let f = r.figure(at);
            let (a, b) = f.lines[0];
            assert!((a.dist(Vec2::new(50.0, 50.0)) - 5.0).abs() < 1e-9 && (b - a).cross(Vec2::new(50.0, 50.0) - a).abs() < 1e-6 * (1.0 + a.dist(b)), "{f:?}");
            assert!(f.slabs[0].inside(f.lines[1].0, f.lines[1].1) == 0.0);
        }
        // a flat arc of a few degrees has places too, all of them near it and not at its middle
        let r = ready(Shape::Round(vec![Rim { c: Vec2::new(50.0, 400.0), r: 350.0, arcs: vec![(-FRAC_PI_2 - 0.02, 0.04)] }]), "R350");
        let l = r.seats(&Rect::new(0.0, 0.0, 100.0, 100.0), false);
        assert!(!l.is_empty());
        for at in l { let f = r.figure(at); assert!(f.lines[0].0.dist(f.lines[0].1) < 100.0 && (f.lines[0].0.y - 50.0).abs() < 1.0, "{f:?}"); }
        // only on the arc that is there
        let r = ready(Shape::Round(vec![Rim { c: Vec2::ZERO, r: 5.0, arcs: vec![(0.0, FRAC_PI_2)] }]), "R5");
        for at in r.seats(&Rect::new(-50.0, -50.0, 100.0, 100.0), true) { let p = r.figure(at).lines[0].0; assert!(p.x >= -1e-9 && p.y >= -1e-9); }
    }

    #[test]
    fn boxes_know_what_runs_through_them() {
        let s = Slab { c: Vec2::new(10.0, 10.0), w: 5.0, h: 2.0, turn: FRAC_PI_2 };
        assert!((s.inside(Vec2::new(0.0, 10.0), Vec2::new(20.0, 10.0)) - 4.0).abs() < 1e-5 && s.inside(Vec2::new(0.0, 16.0), Vec2::new(20.0, 16.0)) == 0.0);
        assert_eq!(Slab::around(&[s, Slab { c: Vec2::new(17.0, 10.0), w: 1.0, h: 1.0, turn: 0.0 }], Vec2::new(0.0, 10.0), Vec2::new(20.0, 10.0)), [(0.0, 8.0), (12.0, 16.0), (18.0, 20.0)].map(|(a, b)| (Vec2::new(a, 10.0), Vec2::new(b, 10.0))));
        assert!(s.meets(&Slab { c: Vec2::new(13.0, 10.0), w: 1.5, h: 1.0, turn: 0.3 }) && !s.meets(&Slab { c: Vec2::new(14.0, 10.0), w: 1.5, h: 1.0, turn: 0.0 }));
    }
}
