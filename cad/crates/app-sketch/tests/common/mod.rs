//! What several tests share: random numbers that are the same everywhere, and sketches to try things on.
#![allow(dead_code)]

pub use app_sketch::*;

/// The random numbers of the first version of these tests, so that both can be fed the same sketches.
pub struct Rnd(pub u64);

impl Rnd {
    pub fn next(&mut self) -> f64 { self.0 = self.0 * 16807 % 2147483647; self.0 as f64 / 2147483647.0 }
    pub fn between(&mut self, a: f64, b: f64) -> f64 { a + (b - a) * self.next() }
    /// A whole number below `n`.
    pub fn below(&mut self, n: usize) -> usize { (self.next() * n as f64) as usize }
    pub fn pick<T: Clone>(&mut self, l: &[T]) -> Option<T> { let i = self.below(l.len()); l.get(i).cloned() }
    pub fn place(&mut self, r: f64) -> Point2 { let x = self.between(-r, r); Point2::new(x, self.between(-r, r)) }
}

pub fn at(x: f64, y: f64) -> Point2 { Point2::new(x, y) }

/// Fails with what is meant when two numbers are further apart than `e`.
#[track_caller]
pub fn near(a: f64, b: f64, e: f64, what: &str) { assert!((a - b).abs() <= e, "{what}: {a} is not {b}"); }

pub const X: EntityId = EntityId::X;
pub const Y: EntityId = EntityId::Y;
pub use app_sketch::ConKind as K;
use std::f64::consts::TAU;

/// The arc about point `c` from one angle to another.
pub fn sweep(s: &mut Sketch, c: PointId, r: f64, from: f64, to: f64) -> EntityId {
    let o = s.point(c).unwrap();
    let rim = |w: f64| at(o.x + r * w.cos(), o.y + r * w.sin());
    s.arc(c, rim(from), rim(to)).unwrap()
}
pub fn ends(s: &Sketch, e: EntityId) -> [PointId; 2] { s.entity(e).unwrap().ends().unwrap() }
pub fn centre(s: &Sketch, e: EntityId) -> PointId { s.entity(e).unwrap().centre().unwrap() }
pub fn pt(s: &Sketch, p: PointId) -> Point2 { s.point(p).unwrap() }

/// A sketch that holds one of everything, and every kind of constraint on every kind of thing it takes.
pub fn zoo(r: &mut Rnd) -> (Sketch, Vec<Ask>) {
    let mut s = Sketch::new();
    let p = |s: &mut Sketch, r: &mut Rnd| s.add_point(r.place(60.0)).unwrap();
    let line = |s: &mut Sketch, r: &mut Rnd| { let a = p(s, r); let b = p(s, r); s.line(a, b).unwrap() };
    let real = [line(&mut s, r), line(&mut s, r), line(&mut s, r), line(&mut s, r)];
    let circle = |s: &mut Sketch, r: &mut Rnd| { let c = p(s, r); s.circle(c, r.between(4.0, 30.0)).unwrap() };
    let arc = |s: &mut Sketch, r: &mut Rnd| { let c = p(s, r); let q = r.between(5.0, 30.0); let a = r.between(0.0, 6.0); let b = a + r.between(0.4, 5.6); sweep(s, c, q, a, b) };
    let o = [circle(&mut s, r), circle(&mut s, r), arc(&mut s, r), arc(&mut s, r)];
    let q = [p(&mut s, r), p(&mut s, r), p(&mut s, r), p(&mut s, r)];
    let d = p(&mut s, r);
    let d = s.dot(d).unwrap();
    let l = [real[0], real[1], real[2], real[3], X, Y];
    let mut all: Vec<Ask> = vec![];
    for e in real { all.extend([K::Level(Span::Line(e)).into(), K::Upright(Span::Line(e)).into()]); }
    all.extend([K::Level(Span::Points(q[0], q[1])), K::Upright(Span::Points(q[0], q[1])), K::Together(q[0], q[1]), K::Fix(q[2])].map(Ask::from));
    for e in l.into_iter().chain(o).chain([d]) { all.push(K::On(r.pick(&q).unwrap(), e).into()); }
    for e in [real[0]].into_iter().chain(o) { all.push(K::Middle(r.pick(&q).unwrap(), e).into()); }
    for k in [K::Parallel, K::Square, K::Inline] { all.extend([k(real[0], real[1]), k(X, real[2]), k(real[3], Y)].map(Ask::from)); }
    for e in l { for f in [o[0], o[2]] { all.push(K::Tangent(e, f).into()); } }
    for (a, b) in [(0, 1), (0, 2), (2, 3), (3, 1)] { for side in [0, 1, -1] { all.push(Ask::from(K::Tangent(o[a], o[b])).side(side)); } }
    all.extend([K::Tangent(o[1], real[1]), K::Equal(real[0], real[1]), K::Equal(o[0], o[2]), K::Concentric(o[0], o[2])].map(Ask::from));
    for e in [real[2], X, Y] { all.push(K::Alike(q[0], q[1], e).into()); }
    let mut v = || r.between(3.0, 60.0);
    all.push(K::Len(real[0]).value(v()));
    for along in [None, Some(Axis::X), Some(Axis::Y)] { all.push(K::Dist { p: q[0], q: q[3], along }.value(v())); }
    for e in l { all.push(K::Gap(q[1], e).value(v())); }
    all.extend([K::Apart(real[0], real[1]).value(v()), K::Apart(X, real[1]).value(v())]);
    for e in o { all.extend([K::Dia(e).value(v()), K::Rad(e).value(v())]); }
    for (a, b) in [(real[0], real[1]), (X, real[2]), (real[1], Y)] { all.push(K::Angle(a, b).value(r.between(5.0, 170.0))); }
    // tangents where both share a point make another equation
    let (q, c) = (p(&mut s, r), p(&mut s, r));
    let a = p(&mut s, r);
    let e = s.arc(c, q, a).unwrap();
    let a = p(&mut s, r);
    let f = s.line(q, a).unwrap();
    let (c, a) = (p(&mut s, r), p(&mut s, r));
    let g = s.arc(c, a, q).unwrap();
    all.extend([K::Tangent(e, f), K::Tangent(e, g), K::Tangent(g, f)].map(Ask::from));
    (s, all)
}

/// Things joined at random, with constraints that hold because their sizes are read off a shape that is there.
pub fn random_sketch(r: &mut Rnd, n: usize, share: f64) -> Sketch {
    let mut s = Sketch::new();
    let (mut all, mut lines, mut round) = (vec![PointId::ORIGIN], vec![], vec![]);
    for _ in 0..n {
        let fresh = |s: &mut Sketch, all: &mut Vec<PointId>, r: &mut Rnd| { let p = s.add_point(r.place(80.0)).unwrap(); all.push(p); p };
        let p = |s: &mut Sketch, all: &mut Vec<PointId>, r: &mut Rnd| if r.next() < share && all.len() > 1 { r.pick(all).unwrap() } else { fresh(s, all, r) };
        let t = r.next();
        if t < 0.6 {
            let a = p(&mut s, &mut all, r);
            let mut b = p(&mut s, &mut all, r);
            if a == b { b = fresh(&mut s, &mut all, r); }
            lines.push(s.line(a, b).unwrap());
        } else if t < 0.8 {
            let c = p(&mut s, &mut all, r);
            round.push(s.circle(c, r.between(3.0, 30.0)).unwrap());
        } else {
            let c = p(&mut s, &mut all, r);
            let (q, a) = (r.between(5.0, 30.0), r.between(0.0, 6.0));
            let b = a + r.between(0.5, 5.5);
            let e = sweep(&mut s, c, q, a, b);
            all.extend(ends(&s, e));
            round.push(e);
        }
    }
    let mut i = 0.0;
    while i < n as f64 * 1.4 {
        i += 1.0;
        let t = r.next();
        let (l, m, o) = (r.pick(&lines), r.pick(&lines), r.pick(&round));
        let (p, q) = (r.pick(&all).unwrap(), r.pick(&all).unwrap());
        let k = match (l, m, o) {
            (Some(l), _, _) if t < 0.3 => K::Len(l),
            _ if t < 0.5 && p != q => K::Dist { p, q, along: r.pick(&[None, Some(Axis::X), Some(Axis::Y)]).unwrap() },
            (Some(l), Some(m), _) if t < 0.7 && l != m => K::Angle(l, m),
            (_, _, Some(o)) if t < 0.85 => if r.below(2) == 0 { K::Dia(o) } else { K::Rad(o) },
            (Some(l), _, _) if !ends(&s, l).contains(&p) => K::Gap(p, l),
            _ => continue,
        };
        let v = s.measure(&k).unwrap();
        if v > 1e-3 { s.tie(k.value(v)).unwrap(); }
    }
    s
}

/// Four lines round a box, held level and upright.
pub fn quad(s: &mut Sketch, a: Point2, b: Point2) -> ([PointId; 4], [EntityId; 4]) {
    let p = [a, at(b.x, a.y), b, at(a.x, b.y)].map(|p| s.add_point(p).unwrap());
    let l = [0, 1, 2, 3].map(|i| s.line(p[i], p[(i + 1) % 4]).unwrap());
    for (i, e) in l.into_iter().enumerate() { s.tie(if i % 2 == 0 { K::Level(Span::Line(e)) } else { K::Upright(Span::Line(e)) }).unwrap(); }
    (p, l)
}

/// Whether two angles are the same but for full turns.
pub fn same_way(a: f64, b: f64, e: f64) -> bool { let d = (a - b).rem_euclid(TAU); d < e || d > TAU - e }

/// Keeps only these constraints, and everything else as it is. A size that took its number from one that goes keeps its number.
/// [`Sketch::remove`] would take that away, too, and what holds points that nothing is drawn with.
pub fn only(s: &Sketch, keep: &[ConId]) -> Sketch {
    let kept = |w: &str| keep.iter().any(|k| k.to_string() == w);
    let mut t = String::new();
    for l in s.to_text().lines().filter(|l| !l.starts_with('k') || kept(l.split(' ').next().unwrap())) {
        match l.split_once(" as ").map(|(l, r)| (l, r.split_once(' ').unwrap_or((r, "")))) {
            Some((l, (leader, rest))) if !kept(leader) => { t += l; if !rest.is_empty() { t += " "; t += rest; } }
            _ => t += l,
        }
        t += "\n";
    }
    Sketch::from_text(&t).unwrap_or_else(|e| panic!("{e:?}\n{t}"))
}
/// The number of the constraint that holds now.
#[track_caller]
pub fn holds(r: Result<Added, Refusal>) -> ConId { match r { Ok(Added::Holds { id, .. }) => id, r => panic!("{r:?}") } }
/// Asks for something that must be refused, with this sentence and so many in the way, and changes nothing.
#[track_caller]
pub fn refused(s: &mut Sketch, ask: impl Into<Ask>, clash: usize, why: &str) -> Refusal {
    let before = s.clone();
    let e = s.add(ask).expect_err(why);
    assert_eq!((e.why.english(), e.clash.len()), (why, clash));
    assert_eq!(*s, before, "refused but changed");
    e
}

/// The outline of an arm link: two round ends 150 apart, two waist arcs that run smoothly into both. Nothing is loose.
pub fn sample() -> Sketch {
    let mut s = Sketch::new();
    let (r1, r2, w) = (36.0, 24.0, 300.0);
    let (a, b): (f64, f64) = (w + r1, w + r2);
    let x: f64 = (a * a - b * b + 150.0 * 150.0) / 300.0;
    let y = (a * a - x * x).sqrt();
    let mut p = |x: f64, y: f64| s.add_point(at(x, y)).unwrap();
    let (far, up, low) = (p(150.0, 0.0), p(x, y), p(x, -y));
    let [au, al, bu, bl] = [(0.0, r1, 1.0), (0.0, r1, -1.0), (150.0, r2, 1.0), (150.0, r2, -1.0)].map(|(c, r, side)| { let u = x - c; let l = (u * u + y * y).sqrt(); p(c + u / l * r, side * y / l * r) });
    let left = s.arc(PointId::ORIGIN, au, al).unwrap();
    let right = s.arc(far, bl, bu).unwrap();
    let top = s.arc(up, au, bu).unwrap();
    let bottom = s.arc(low, bl, al).unwrap();
    for w in [top, bottom] { for o in [left, right] { s.tie(K::Tangent(o, w)).unwrap(); } }
    s.tie(K::Level(Span::Points(PointId::ORIGIN, far))).unwrap();
    s.tie(K::Dist { p: PointId::ORIGIN, q: far, along: None }.value(150.0)).unwrap();
    for (k, v) in [(K::Dia(left), 72.0), (K::Dia(right), 48.0), (K::Rad(top), w), (K::Rad(bottom), w)] { s.tie(k.value(v)).unwrap(); }
    assert!(s.solve().ok);
    s
}

/// A mounting plate with rounded corners, two holes and a slot. Three things are still open: how wide the plate is, how high
/// the slot sits, and how big the second hole is.
pub fn sample_loose() -> Sketch {
    let mut s = Sketch::new();
    let r = s.rect(PointId::ORIGIN, [120.0, 64.0]).unwrap();
    let (p, l) = (r.pts, r.ents);
    s.tie(K::Dist { p: p[0], q: p[3], along: None }.value(64.0)).unwrap();
    s.fillet(&p, 9.0).unwrap();
    let (h, o) = (s.circle([22.0, 44.0], 6.0).unwrap(), s.circle([98.0, 44.0], 4.5).unwrap());
    let (c, d) = (centre(&s, h), centre(&s, o));
    for k in [K::Dia(h).value(12.0), K::Gap(c, l[3]).value(22.0), K::Gap(c, l[2]).value(20.0), K::Level(Span::Points(c, d)).into(), K::Gap(d, l[1]).value(22.0)] { s.tie(k).unwrap(); }
    let m = s.slot([38.0, 18.0], [78.0, 18.0], 5.0).unwrap();
    let (a, b) = (m.pts[0], m.pts[1]);
    for k in [K::Level(Span::Points(a, b)).into(), K::Dist { p: a, q: b, along: None }.value(40.0), K::Rad(m.ents[1]).value(5.0), K::Gap(a, l[3]).value(38.0)] { s.tie(k).unwrap(); }
    assert!(s.solve().ok);
    s
}

/// Some lines, circles, arcs, rectangles and slots across each other.
pub fn clutter(r: &mut Rnd, n: usize) -> Sketch {
    let mut s = Sketch::new();
    for _ in 0..n {
        let k = r.next();
        if k < 0.45 { let (a, b) = (r.place(50.0), r.place(50.0)); s.line(a, b).unwrap(); }
        else if k < 0.65 { let c = r.place(50.0); s.circle(c, r.between(4.0, 35.0)).unwrap(); }
        else if k < 0.8 { loose_arc(&mut s, r); }
        else if k < 0.92 {
            let (a, b) = (r.place(50.0), r.place(50.0));
            let q = s.rect(a, b).unwrap();
            if r.next() < 0.5 { let _ = s.fillet(&q.pts, 3.0); }
        } else { let (a, b) = (r.place(50.0), r.place(50.0)); s.slot(a, b, r.between(3.0, 12.0)).unwrap(); }
    }
    s
}
/// An arc somewhere.
pub fn loose_arc(s: &mut Sketch, r: &mut Rnd) -> EntityId {
    let c = r.place(50.0);
    let (q, a) = (r.between(5.0, 35.0), r.between(0.0, 6.0));
    let b = a + r.between(0.4, 5.8);
    let c = s.add_point(c).unwrap();
    sweep(s, c, q, a, b)
}

/// Every sketch in a list of a few that are loose in different ways.
pub fn loose_shapes() -> [(&'static str, Sketch, usize, f64); 6] {
    let made = |f: &dyn Fn(&mut Sketch)| { let mut s = Sketch::new(); f(&mut s); assert!(s.solve().ok); s };
    [
        ("sample", sample(), 40, 60.0),
        ("sample_loose", sample_loose(), 120, 90.0),
        ("slot", made(&|s| { s.slot([10.0, 10.0], [50.0, 25.0], 6.0).unwrap(); }), 100, 80.0),
        ("hexagon", made(&|s| { s.polygon([30.0, 30.0], [50.0, 30.0], 6, false).unwrap(); }), 100, 80.0),
        ("rounded rectangle", made(&|s| { let r = s.rect([10.0, 10.0], [70.0, 40.0]).unwrap(); s.fillet(&r.pts, 5.0).unwrap(); }), 100, 80.0),
        ("three bars", made(&|s| {
            let p = [(40.0, 5.0), (70.0, 30.0), (110.0, 25.0)].map(|(x, y)| s.add_point(at(x, y)).unwrap());
            for (a, b) in [(PointId::ORIGIN, p[0]), (p[0], p[1]), (p[1], p[2])] { let l = s.line(a, b).unwrap(); s.tie(K::Len(l).value(42.0)).unwrap(); }
        }), 100, 150.0),
    ]
}
/// How far the point that moved most has moved.
pub fn moved(a: &Sketch, b: &Sketch) -> f64 { a.points().iter().zip(b.points()).map(|(p, q)| p.dist(*q)).fold(0.0, f64::max) }
/// Points that moved.
pub fn movers(a: &Sketch, b: &Sketch) -> Vec<PointId> { a.used().into_iter().filter(|&p| pt(a, p).dist(pt(b, p)) > 1e-6).collect() }

/// Its points in the order in which the first version goes through them.
pub fn in_order(s: &Sketch) -> Vec<PointId> {
    let mut l = vec![PointId::ORIGIN];
    for p in s.entities().iter().flat_map(|e| e.what.points()) { if !l.contains(&p) { l.push(p); } }
    l
}
