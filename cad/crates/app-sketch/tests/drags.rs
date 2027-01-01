//! Dragging: nothing may break, jump or turn over, and what is not pulled along stays.

mod common;
use common::*;
use std::f64::consts::{FRAC_1_SQRT_2, PI, TAU};

/// How far each arc runs.
fn turns(s: &Sketch) -> impl Iterator<Item = f64> { s.entities().iter().filter_map(|e| s.piece(e.id)).filter(|g| !g.is_line() && !g.is_full()).map(|g| g.sweep()) }

/// Every point and every thing, along a wild path and back. `wide` changes the path a little: 1 is the path as it is.
/// Gives the drags, the frames and the biggest jump in steps of the hand.
fn long_drag(wide: f64) -> (u32, u32, f64) {
    let mut r = Rnd(1108348784);
    let (mut drags, mut frames, mut most) = (0, 0, 0.0_f64);
    for (what, s0, steps, reach) in loose_shapes() {
        let free = s0.state().free;
        let pts = s0.used().into_iter().filter(|&p| p != PointId::ORIGIN).map(|p| (Drag::point(p), pt(&s0, p)));
        let ents = s0.entities().iter().map(|e| {
            let g = s0.piece(e.id);
            let from = match e.what { Entity::Dot { p } => pt(&s0, p), Entity::Circle { .. } => g.unwrap().start(), _ => g.unwrap().at(0.5).0 };
            (Drag::entity(e.id, from), from)
        });
        for (mut d, from) in pts.chain(ents) {
            let sides: Vec<Option<i8>> = s0.constraints().iter().map(|c| c.side).collect();
            let f = [r.between(0.5, 2.0), r.between(0.5, 2.0), r.between(0.0, 6.0)];
            let (mut s, mut jump, mut step, mut prev) = (s0.clone(), 0.0_f64, 0.0_f64, from);
            // a chain that was pulled straight may fold to either side after that
            let mut straight = false;
            for i in 1..=steps {
                let u = i as f64 / steps as f64;
                let w = wide * reach * (PI * u).sin();
                let to = if i == steps { from } else { from + at(w * (f[0] * 9.0 * u).sin(), w * (f[1] * 9.0 * u + f[2]).sin() - w * f[2].sin() * (1.0 - u)) };
                step = step.max(prev.dist(to));
                prev = to;
                let last = s.clone();
                let q = d.step(&mut s, to);
                assert!(q.ok && s.off() < 1e-6, "{what}, step {i}: {q:?} off {}", s.off());
                assert!(s.entities().iter().all(|e| s.radius(e.id).is_none_or(|r| r > 0.0)) && turns(&s).all(|w| w > 1e-3 && w < TAU - 1e-3), "{what}: a circle or an arc vanished");
                assert!((moved(&s, &last) - q.moved).abs() < 1e-9 || s.points() == last.points() || q.moved > moved(&s, &last));
                if what == "three bars" {
                    let p: Vec<Point2> = in_order(&s).into_iter().map(|p| pt(&s, p)).collect();
                    straight |= p.windows(3).any(|p| p[0].dist(p[2]) > 83.9);
                }
                jump = jump.max(moved(&s, &last));
                frames += 1;
            }
            assert!(s.constraints().iter().map(|c| c.side).eq(sides), "{what}: changed sides");
            if free == 0 { assert!(moved(&s, &s0) < 1e-6, "{what}: moved though nothing is loose"); }
            assert!(straight || moved(&s, &s0) < 0.05, "{what}: home within {:.4} mm", moved(&s, &s0));
            most = most.max(jump / step);
            drags += 1;
        }
    }
    assert_eq!(r.0, 33290823);
    (drags, frames, most)
}

/// The last digits of the hand's path must not decide anything: they are others on each kind of processor.
#[test]
fn long_drags() {
    let small = (0..30).map(|i| 1.0 + 2.3e-16 * i as f64).chain([1.0 - 1e-12, 1.0 + 1e-9, 1.0 - 1e-6, 1.0 + 1e-4, 0.999, 1.002, 1.01]);
    for wide in small {
        let (drags, frames, most) = long_drag(wide);
        assert_eq!((drags, frames), (98, 9880));
        assert!(most < 4.0, "path times {wide}: a jump of {most:.1} steps of the hand");
    }
}

/// Pulls something a very small way first and then further.
fn pull(s: &mut Sketch, e: EntityId, from: Point2, way: Point2, first: f64) {
    let mut d = Drag::entity(e, from);
    for f in [first, 2.0 * first, 0.3, 1.0, 3.0, 8.0, 14.0, 20.0] {
        let r = d.step(s, from + way * f);
        assert!(r.ok && s.off() < 1e-6, "step {f}: {r:?}");
    }
}

#[test]
fn first_small_step() {
    let o = at(30.0, 20.0);
    for first in [1e-7, 1e-4, 0.02, 0.5] {
        for w in [0.0_f64, 0.7, 2.1, 3.9] {
            let u = at(w.cos(), w.sin());
            let (rim, far) = (o + u * 12.0, o + u * 20.0);
            let circle = || { let mut s = Sketch::new(); let c = s.circle(o, 12.0).unwrap(); let p = centre(&s, c); (s, c, p) };
            let (mut s, c, p) = circle();
            pull(&mut s, c, rim, u, first);
            near(s.radius(c).unwrap(), 32.0, 1e-3, "a free circle grows");
            assert!(pt(&s, p).dist(o) < 1e-3, "its centre stays");
            let (mut s, c, p) = circle();
            holds(s.add(K::Dia(c).value(24.0)));
            pull(&mut s, c, rim, u, first);
            near(s.radius(c).unwrap(), 12.0, 1e-9, "a sized circle keeps its size");
            assert!(pt(&s, p).dist(far) < 1e-3, "and comes along");
            let (mut s, c, p) = circle();
            holds(s.add(K::Fix(p)));
            holds(s.add(K::Dia(c).value(24.0)));
            pull(&mut s, c, rim, u, first);
            near(s.radius(c).unwrap(), 12.0, 1e-9, "a held circle");
            assert!(pt(&s, p).dist(o) < 1e-9, "stays where it is");
            let arc = || { let mut s = Sketch::new(); let e = s.arc(o, [42.0, 20.0], [30.0, 32.0]).unwrap(); let c = centre(&s, e); (s, e, c) };
            let v = at(FRAC_1_SQRT_2, FRAC_1_SQRT_2);
            let (mut s, e, c) = arc();
            pull(&mut s, e, o + v * 12.0, v, first);
            let [a, b] = ends(&s, e).map(|p| pt(&s, p));
            assert!(a.dist(at(42.0, 20.0)) < 1e-3 && b.dist(at(30.0, 32.0)) < 1e-3, "an arc keeps its ends");
            near(pt(&s, c).dist(o + v * 32.0), pt(&s, c).dist(a), 1e-3, "and runs through the pointer");
            let (mut s, e, c) = arc();
            holds(s.add(K::Rad(e).value(12.0)));
            pull(&mut s, e, o + v * 12.0, u, first);
            near(s.radius(e).unwrap(), 12.0, 1e-9, "a sized arc keeps its radius");
            assert!(pt(&s, c).dist(far) < 0.05, "and comes along whole");
        }
    }
}

/// A drag that makes no sense changes nothing.
#[test]
fn nonsense() {
    let s0 = sample_loose();
    let e = s0.entities()[0].id;
    for (mut d, to) in [
        (Drag::point(PointId::new(999)), at(5.0, 5.0)),
        (Drag::entity(EntityId::new(999), at(0.0, 0.0)), at(5.0, 5.0)),
        (Drag::entity(X, at(0.0, 0.0)), at(5.0, 5.0)),
        (Drag::entity(e, at(f64::NAN, 0.0)), at(5.0, 5.0)),
        (Drag::point(PointId::new(1)), at(f64::NAN, 5.0)),
        (Drag::point(PointId::new(1)), at(f64::INFINITY, 5.0)),
    ] {
        let mut s = s0.clone();
        let r = d.step(&mut s, to);
        assert!(r.ok && r.moved == 0.0, "{r:?}");
        assert_eq!(s, s0);
    }
    // the origin and held points do not move
    let mut s = s0.clone();
    assert!(Drag::point(PointId::ORIGIN).step(&mut s, at(9.0, 9.0)).ok);
    assert!(moved(&s, &s0) < 1e-9);
}

/// The sketch may be changed while something is dragged.
#[test]
fn changed_on_the_way() {
    let mut s = Sketch::new();
    let r = s.rect([10.0, 10.0], [70.0, 40.0]).unwrap();
    let mut d = Drag::point(r.pts[2]);
    assert!(d.step(&mut s, at(80.0, 50.0)).ok);
    assert!(pt(&s, r.pts[2]).dist(at(80.0, 50.0)) < 1e-4);
    holds(s.add(K::Len(r.ents[0])));
    s.circle([0.0, 0.0], 5.0).unwrap();
    assert!(d.step(&mut s, at(90.0, 60.0)).ok);
    near(s.measure(&K::Len(r.ents[0])).unwrap(), 70.0, 1e-4, "its width is held now");
    assert!(s.off() < 1e-9);
    s.remove(&[r.ents[1], r.ents[2]], &[]);
    let before = s.clone();
    assert!(d.step(&mut s, at(100.0, 60.0)).ok);
    assert_eq!(moved(&s, &before), 0.0, "a point that is gone was pulled");
}
