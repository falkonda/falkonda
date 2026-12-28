//! Hidden lines checked by something that knows nothing of how they were found: rays from places on every line to the eye, tried against
//! every triangle.
use crate::common::*;
use app_paper::*;
use kern_math::{Vec2, Vec3};

/// All triangles of some bodies as one sees them from somewhere, in squares so that not every ray has to try all of them.
struct Rays { tri: Vec<[Vec3; 3]>, l: Look, o: Vec2, h: f64, cells: Vec<Vec<u32>>, sag: f64 }
const N: usize = 96;
impl Rays {
    fn new(bodies: &[Body], l: &Look) -> Self {
        let tri: Vec<[Vec3; 3]> = bodies.iter().flat_map(|b| b.tri.iter().map(|t| t.map(|i| b.place.map_or(b.at[i as usize], |p| p.point(b.at[i as usize]))))).collect();
        let b = Rect::of(tri.iter().flatten().map(|p| l.at(*p))).grown(0.1);
        let mut r = Self { tri, l: *l, o: b.min, h: b.w().max(b.h()) / N as f64, cells: vec![vec![]; N * N], sag: 0.008 };
        for (i, t) in r.tri.iter().enumerate() {
            let q = Rect::of(t.map(|p| l.at(p)));
            let (a, c) = (r.cell(q.min), r.cell(q.max));
            for y in a.1..=c.1 { for x in a.0..=c.0 { r.cells[y * N + x].push(i as u32); } }
        }
        r
    }
    fn cell(&self, p: Vec2) -> (usize, usize) { let k = |x: f64| ((x / self.h).max(0.0) as usize).min(N - 1); (k(p.x - self.o.x), k(p.y - self.o.y)) }
    /// How near to the eye the first thing lies that a ray from there meets.
    fn first(&self, q: Vec2) -> Option<f64> {
        let (x, y) = self.cell(q);
        self.cells[y * N + x].iter().filter_map(|i| {
            let t = self.tri[*i as usize];
            let [a, b, c] = t.map(|p| self.l.at(p));
            let k = (b - a).cross(c - a);
            if k.abs() < 1e-12 { return None; }
            let (u, v) = ((q - a).cross(c - a) / k, (b - a).cross(q - a) / k);
            (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| self.l.near(t[0]) * (1.0 - u - v) + self.l.near(t[1]) * u + self.l.near(t[2]) * v)
        }).max_by(f64::total_cmp)
    }
    /// Whether a ray to the eye meets a triangle.
    fn hit(&self, p: Vec3) -> bool {
        let (x, y) = self.cell(self.l.at(p));
        let d = self.l.to;
        self.cells[y * N + x].iter().any(|i| {
            let [a, b, c] = self.tri[*i as usize];
            let (e, f) = (b - a, c - a);
            let h = d.cross(f);
            let k = e.dot(h);
            if k.abs() < 1e-12 { return false; }
            let s = p - a;
            let u = s.dot(h) / k;
            let q = s.cross(e);
            let v = d.dot(q) / k;
            u >= 0.0 && v >= 0.0 && u + v <= 1.0 && f.dot(q) / k > 0.0
        })
    }
}

/// Whether a point on a line of the body is in sight. `None` where a little to the side the answer is another one: there nobody can tell
/// from triangles.
fn sight(r: &Rays, p: Vec3) -> Option<bool> {
    let l = &r.l;
    let mut first = None;
    for size in [0.02, 0.04, 0.08] {
        let free = (0..24).filter(|k| {
            let t = std::f64::consts::TAU * (*k as f64 + 0.3) / 24.0;
            // nothing nearer to the eye than a hair in front of the point itself
            !r.hit(p + l.right * (size * t.cos()) + l.up * (size * t.sin()) + l.to * (3.0 * size + 2.0 * r.sag))
        }).count();
        // beside a border half of the places around are free; a line that is hidden right behind a border sees less
        let any = match free { 0..=4 => false, 11.. => true, _ => return None };
        match first { None => first = Some(any), Some(f) if f != any => return None, _ => {} }
    }
    first
}

/// The solids again with many more triangles, for the rays.
fn close(b: &Body, name: &str) -> Body { if name == "hill" { hill(120) } else { fine(name).unwrap_or_else(|| b.clone()) } }

/// The place on the body that a place of a line shows: the one nearest to the eye if there are several.
fn place(b: &Body, of: &Of, q: Vec2, l: &Look) -> Option<Vec3> {
    let Of::Edge { edge, .. } = of else { return None };
    let e = &b.edges[*edge as usize];
    let put = |p: Vec3| b.place.map_or(p, |t| t.point(p));
    let mut best: Option<(f64, Vec3)> = None;
    for w in e.pts.windows(2) {
        let (a, c) = (put(w[0]), put(w[1]));
        let (x, y) = (l.at(a), l.at(c));
        let d = y - x;
        if d.norm() < 1e-9 { continue; }
        let t = ((q - x).dot(d) / d.norm2()).clamp(0.0, 1.0);
        let off = (x + d * t).dist(q);
        if off < 0.03 && best.is_none_or(|b| off < b.0 - 1e-6 || (off < b.0 + 1e-6 && l.near(a.lerp(c, t)) > l.near(b.1))) { best = Some((off, a.lerp(c, t))); }
    }
    best.map(|b| b.1)
}

#[test]
fn every_line_is_in_sight_or_hidden_as_it_says() {
    let mut r = Rnd(20261224);
    let (mut asked, mut unsure) = (0, 0);
    for (name, b) in zoo() {
        let (more, s) = (close(&b, name), Solids::new(std::slice::from_ref(&b)));
        for turn in 0..12 {
            let l = if turn < 6 { Look::SIX[turn] } else { r.look() };
            let (f, rays) = (s.view(&l, How::default()), Rays::new(std::slice::from_ref(&more), &l));
            for i in &f.lines {
                let n = (i.trace.len() / 2.0).ceil().clamp(2.0, 9.0) as usize;
                for k in 0..n {
                    let t = (k as f64 + r.between(0.2, 0.8)) / n as f64;
                    let q = i.trace.at(t);
                    // any of its edges that is in sight makes a line visible
                    let all: Vec<Option<bool>> = i.of.iter().filter_map(|o| place(&b, o, q, &l)).map(|p| sight(&rays, p)).collect();
                    if all.is_empty() { continue; }
                    asked += 1;
                    if all.contains(&None) { unsure += 1; continue; }
                    let seen = all.contains(&Some(true));
                    let says = i.kind != Kind::Hidden;
                    assert_eq!(seen, says, "{name}, view {turn} {l:?}: {:?} at {t} = {q:?}\n{:?}", i.kind, i);
                }
            }
        }
    }
    println!("{asked} places, {unsure} of them undecided");
    assert!(asked > 5000 && unsure * 12 < asked, "{asked} {unsure}");
}

#[test]
fn no_edge_is_missing_and_none_is_there_twice() {
    let mut r = Rnd(4711);
    let mut asked = 0;
    for (name, b) in zoo() {
        let (more, s) = (close(&b, name), Solids::new(std::slice::from_ref(&b)));
        for turn in 0..10 {
            let l = if turn < 4 { Look::SIX[turn] } else { r.look() };
            let (f, rays) = (s.view(&l, How::default()), Rays::new(std::slice::from_ref(&more), &l));
            for (n, e) in b.edges.iter().enumerate() {
                for _ in 0..4 {
                    let i = (r.next() * (e.pts.len() - 1) as f64) as usize;
                    let p = e.pts[i].lerp(e.pts[i + 1], r.next());
                    let q = l.at(p);
                    if l.at(e.pts[i]).dist(l.at(e.pts[i + 1])) < 1e-6 { continue; }
                    let near = |k: &dyn Fn(Kind) -> bool| f.lines.iter().filter(|i| k(i.kind)).map(|i| i.trace.nearest(q).1).fold(f64::INFINITY, f64::min);
                    asked += 1;
                    match (e.bend, sight(&rays, p)) {
                        (Bend::Sharp, Some(true)) => assert!(near(&|k| k == Kind::Visible) < 0.06, "{name} view {turn} {l:?}: edge {n} {:?} {:?} is in sight at {q:?} and not drawn", e.curve, e.faces),
                        (Bend::Sharp, _) => assert!(near(&|k| k != Kind::Thin) < 0.06, "{name} view {turn} {l:?}: edge {n} {:?} {:?} is missing at {q:?}: {:#?}", e.curve, e.faces, f.lines.iter().filter(|i| i.of.iter().any(|o| matches!(o, Of::Edge { edge, .. } if *edge as usize == n))).collect::<Vec<_>>()),
                        (Bend::Smooth, Some(true)) => assert!(near(&|_| true) < 0.06, "{name} view {turn}: smooth edge {n} is missing at {q:?}"),
                        _ => {}
                    }
                }
            }
            twice(&f, name, turn);
        }
    }
    assert!(asked > 4000, "{asked}");
}

/// No two lines run on each other.
fn twice(f: &Flat, name: &str, turn: usize) {
    for (n, i) in f.lines.iter().enumerate() {
        assert!(i.trace.is_finite() && i.trace.len() > 0.0);
        for (m, j) in f.lines.iter().enumerate() {
            if n == m { continue; }
            let on = (0..5).filter(|k| { let t = (*k as f64 + 0.5) / 5.0; let (q, d) = (i.trace.at(t), i.trace.speed(t)); let (u, off) = j.trace.nearest(q); off < 1e-4 && d.cross(j.trace.speed(u)).abs() < 0.02 * d.norm() * j.trace.speed(u).norm() }).count();
            assert!(on < 3, "{name} view {turn}: {:?} and {:?} lie on each other", i, j);
        }
    }
}

#[test]
fn the_outline_goes_all_the_way_around() {
    // where rays begin to hit the body there has to be a visible line
    let mut r = Rnd(99);
    for (name, b) in zoo() {
        let (more, s) = (close(&b, name), Solids::new(std::slice::from_ref(&b)));
        for turn in 0..8 {
            let l = if turn < 4 { Look::SIX[turn] } else { r.look() };
            let (f, rays) = (s.view(&l, How::default()), Rays::new(std::slice::from_ref(&more), &l));
            let area = f.bounds.unwrap();
            let hit = |q: Vec2| rays.hit(l.space(q, -1000.0));
            for _ in 0..30 {
                let (mut a, mut c) = (v2(r.between(area.min.x, area.max.x), r.between(area.min.y, area.max.y)), v2(r.between(area.min.x, area.max.x), r.between(area.min.y, area.max.y)));
                if hit(a) == hit(c) { c = area.mid() + (a - area.mid()) * 50.0; }
                if hit(a) == hit(c) { continue; }
                for _ in 0..50 { let m = a.lerp(c, 0.5); if hit(m) == hit(a) { a = m } else { c = m } }
                let off = f.lines.iter().filter(|i| i.kind == Kind::Visible).map(|i| i.trace.nearest(a).1).fold(f64::INFINITY, f64::min);
                assert!(off < 0.06, "{name} view {turn}: the outline is missing at {a:?}, {off} away");
            }
        }
    }
}

#[test]
fn every_step_in_depth_has_a_line() {
    // wherever what one sees suddenly lies further away, inside of the outline too, there has to be a visible line
    let mut r = Rnd(515);
    let mut found = 0;
    for (name, b) in zoo() {
        let (more, s) = (close(&b, name), Solids::new(std::slice::from_ref(&b)));
        for turn in 0..12 {
            let l = if turn < 4 { Look::SIX[turn] } else { r.look() };
            let (f, rays) = (s.view(&l, How::default()), Rays::new(std::slice::from_ref(&more), &l));
            let area = f.bounds.unwrap();
            for _ in 0..60 {
                let mut a = v2(r.between(area.min.x, area.max.x), r.between(area.min.y, area.max.y));
                let t = r.between(0.0, std::f64::consts::TAU);
                let mut c = a + v2(t.cos(), t.sin()) * 6.0;
                let step = |a: Vec2, c: Vec2| match (rays.first(a), rays.first(c)) { (Some(a), Some(c)) => (a - c).abs(), (None, None) => 0.0, _ => f64::INFINITY };
                // the half with the higher step, again and again: a slope becomes nothing, a step stays
                for _ in 0..24 { let m = a.lerp(c, 0.5); if step(a, m) > step(m, c) { c = m } else { a = m } }
                if step(a, c) < 0.3 { continue; }
                found += 1;
                let off = f.lines.iter().filter(|i| i.kind == Kind::Visible).map(|i| i.trace.nearest(a).1).fold(f64::INFINITY, f64::min);
                assert!(off < 0.06, "{name} view {turn} {l:?}: a line is missing at {a:?}, {off} away, step {}", step(a, c));
            }
        }
    }
    println!("{found} steps, each with its line");
    assert!(found > 1500, "{found}");
}

#[test]
fn no_line_falls_into_crumbs() {
    // small breaks in a line are what one sees of a wrong decision
    let mut r = Rnd(7);
    for (name, b) in zoo() {
        let s = Solids::new(std::slice::from_ref(&b));
        for turn in 0..20 {
            let l = if turn < 6 { Look::SIX[turn] } else { r.look() };
            let f = s.view(&l, How::default());
            // the outline of a round may really end in short tails, but an edge has none
            let short: Vec<_> = f.lines.iter().filter(|i| i.trace.len() < 0.02 && i.of.iter().any(|o| matches!(o, Of::Edge { .. }))).collect();
            assert!(short.is_empty(), "{name} view {turn}: {} of {} lines are shorter than 0.02: {short:#?}", short.len(), f.lines.len());
        }
    }
}

#[test]
fn round_faces_have_their_outline_where_the_depth_jumps() {
    // an outline that is in sight has something nearer on one side of it than on the other; behind something there is no such step
    let mut r = Rnd(31);
    let (mut asked, mut right) = (0, 0);
    for (name, b) in zoo() {
        let (more, s) = (close(&b, name), Solids::new(std::slice::from_ref(&b)));
        for turn in 0..12 {
            let l = if turn < 4 { Look::SIX[turn] } else { r.look() };
            let (f, rays) = (s.view(&l, How::default()), Rays::new(std::slice::from_ref(&more), &l));
            for i in f.lines.iter().filter(|i| i.of.iter().all(|o| matches!(o, Of::Outline { .. }))) {
                for _ in 0..6 {
                    let t = r.between(0.05, 0.95);
                    let (q, Some(n)) = (i.trace.at(t), i.trace.speed(t).perp().normalized()) else { continue };
                    // only where no other line is close by
                    if f.lines.iter().any(|j| !std::ptr::eq(i, j) && j.trace.nearest(q).1 < 0.35) { continue; }
                    // a step stays as high when one looks closer, a slope does not
                    let step = |d: f64| match (rays.first(q + n * d), rays.first(q - n * d)) { (Some(a), Some(c)) => (a - c).abs(), (None, None) => 0.0, _ => f64::INFINITY };
                    let (far, close) = (step(0.12), step(0.03));
                    let jump = close > 0.4 && (close > 0.6 * far || close == f64::INFINITY);
                    asked += 1;
                    if jump == (i.kind == Kind::Visible) { right += 1; } else { println!("{name} view {turn}: {:?} at {q:?}, steps {far} {close}", i.kind); }
                }
            }
        }
    }
    println!("{right} of {asked} places on outlines are right");
    assert!(asked > 500 && right as f64 > 0.995 * asked as f64, "{right} of {asked}");
}
