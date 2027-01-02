//! Moving, turning, scaling and copying, with all that holds things together.

mod common;
use common::*;

fn hold(s: &mut Sketch, k: impl Into<Ask>) -> ConId { holds(s.add(k)) }
fn whole(s: &mut Sketch) { assert!(s.off() < 1e-7, "off by {}", s.off()); let was = s.clone(); assert!(s.solve().ok); for (p, q) in was.points().iter().zip(s.points()) { assert!(p.dist(*q) < 1e-7); } assert_eq!(&Sketch::from_text(&s.to_text()).unwrap(), s); }
fn plate() -> (Sketch, Made) {
    let mut s = Sketch::new();
    let r = s.rect([10.0, 10.0], [50.0, 30.0]).unwrap();
    hold(&mut s, K::Len(r.ents[0]).value(40.0));
    hold(&mut s, K::Len(r.ents[1]).value(20.0));
    (s, r)
}

#[test]
fn a_move_keeps_what_holds_it() {
    let (mut s, r) = plate();
    let (dx, dy) = (hold(&mut s, K::Dist { p: r.pts[0], q: PointId::ORIGIN, along: Some(Axis::X) }), hold(&mut s, K::Dist { p: r.pts[0], q: PointId::ORIGIN, along: Some(Axis::Y) }));
    assert_eq!(s.state().free, 0);
    let out = s.shift(&r.ents, &Shift::by(5.0, 0.0), false).unwrap();
    assert_eq!((out.ents.as_slice(), out.dropped, out.changed), (&r.ents[..], 0, 1));
    assert_eq!((s.constraint(dx).unwrap().value, s.constraint(dy).unwrap().value, s.state().free), (15.0, 10.0, 0));
    assert!(pt(&s, r.pts[2]).dist(at(55.0, 30.0)) < 1e-9);
    whole(&mut s);
    // to the other side of the axis the number counts there
    s.shift(&r.ents, &Shift::by(-40.0, 0.0), false).unwrap();
    assert_eq!(s.constraint(dx).unwrap().value, 25.0);
    s.set(dx, 20.0).unwrap();
    assert!(pt(&s, r.pts[0]).dist(at(-20.0, 10.0)) < 1e-6);
    whole(&mut s);
}

#[test]
fn quarters_and_other_angles() {
    let (mut s, r) = plate();
    s.shift(&r.ents, &Shift { turn: 90.0, about: at(10.0, 10.0), ..Default::default() }, false).unwrap();
    assert!(pt(&s, r.pts[1]).dist(at(10.0, 50.0)) < 1e-12);
    assert_eq!((s.state().free, s.constraints().iter().filter(|c| matches!(c.kind, K::Level(_))).count()), (2, 2));
    whole(&mut s);
    // turned by any angle it stays a rectangle, held by that angle
    for w in [30.0, -30.0, 100.0, 200.0, -170.0] {
        let (mut s, r) = plate();
        let out = s.shift(&r.ents, &Shift { turn: w, ..Default::default() }, false).unwrap();
        assert_eq!((out.dropped, s.state().free, s.state().extra.len()), (0, 2, 0), "{w}");
        whole(&mut s);
        let a = s.constraints().iter().find(|c| matches!(c.kind, K::Angle(..))).unwrap().id;
        let v = s.constraint(a).unwrap().value;
        s.set(a, v - 5.0).unwrap();
        near(s.regions().list[0].area, 800.0, 1e-6, "area");
        assert!(s.constraints().iter().all(|c| !matches!(c.kind, K::Level(_) | K::Upright(_))));
    }
}

#[test]
fn larger_and_smaller() {
    let (mut s, r) = plate();
    let c = s.circle([20.0, 20.0], 3.0).unwrap();
    let d = hold(&mut s, K::Dia(c).sum(6.0, "bore"));
    let all: Vec<_> = r.ents.iter().copied().chain([c]).collect();
    s.shift(&all, &Shift { size: 2.5, about: at(10.0, 10.0), ..Default::default() }, false).unwrap();
    whole(&mut s);
    near(s.regions().list.iter().map(|r| r.area).sum::<f64>(), 800.0 * 6.25, 1e-6, "area");
    let d = s.constraint(d).unwrap();
    assert_eq!((d.value, d.text.as_deref()), (15.0, Some("(bore)*2.5")));
    assert!(s.shift(&all, &Shift { size: 0.0, ..Default::default() }, false).is_err() && s.shift(&all, &Shift { size: f64::NAN, ..Default::default() }, false).is_err());
    assert!(s.shift(&all, &Shift::by(2e6, 0.0), false).is_err());
}

#[test]
fn a_copy_follows_the_sizes_of_the_original() {
    let (mut s, r) = plate();
    let out = s.shift(&r.ents, &Shift::by(60.0, 5.0), true).unwrap();
    assert_eq!(out.ents.len(), 4);
    whole(&mut s);
    let w = s.constraints().iter().find(|c| c.value == 40.0 && c.leader.is_none()).unwrap().id;
    s.set(w, 30.0).unwrap();
    near(s.piece(out.ents[0]).unwrap().length(), 30.0, 1e-9, "the copy too");
    assert_eq!((s.regions().list.len(), s.state().free), (2, 4));
    // a copy of the copy has the same leader, a larger one its own number
    let two = s.shift(&out.ents, &Shift::by(0.0, 60.0), true).unwrap();
    assert!(s.constraints().iter().filter_map(|c| c.leader).all(|l| s.constraint(l).unwrap().leader.is_none()));
    let big = s.shift(&two.ents, &Shift { by: at(100.0, 0.0), size: 2.0, turn: 45.0, ..Default::default() }, true).unwrap();
    whole(&mut s);
    s.set(w, 35.0).unwrap();
    near(s.piece(two.ents[0]).unwrap().length(), 35.0, 1e-9, "the second copy");
    near(s.piece(big.ents[0]).unwrap().length(), 60.0, 1e-9, "the larger one");
}

#[test]
fn what_stays_is_left_alone() {
    // a line that shares its end with another one comes off
    let mut s = Sketch::new();
    let l = s.line([0.0, 0.0], [20.0, 0.0]).unwrap();
    let m = s.line(ends(&s, l)[1], [20.0, 15.0]).unwrap();
    hold(&mut s, K::Square(l, m));
    hold(&mut s, K::Len(m).value(15.0));
    let out = s.shift(&[m], &Shift::by(5.0, 5.0), false).unwrap();
    assert!(pt(&s, ends(&s, l)[1]).dist(at(20.0, 0.0)) < 1e-12 && pt(&s, ends(&s, m)[0]).dist(at(25.0, 5.0)) < 1e-12);
    assert_eq!(out.dropped, 0, "still square");
    let out = s.shift(&[m], &Shift { turn: 10.0, ..Default::default() }, false).unwrap();
    assert_eq!(out.dropped, 1);
    whole(&mut s);
    // a circle about the origin
    let mut s = Sketch::new();
    let c = s.circle(PointId::ORIGIN, 5.0).unwrap();
    s.shift(&[c], &Shift::by(7.0, 0.0), false).unwrap();
    assert!(pt(&s, centre(&s, c)).dist(at(7.0, 0.0)) < 1e-12 && s.point(PointId::ORIGIN).unwrap() == Point2::ZERO);
    // what follows the part does not move, but can be copied
    s.set_fixed(centre(&s, c), true);
    let was = s.clone();
    assert!(s.shift(&[c], &Shift::by(1.0, 0.0), false).unwrap_err().why.contains("follows the part"));
    assert_eq!(s, was);
    s.shift(&[c], &Shift::by(20.0, 0.0), true).unwrap();
    assert_eq!(s.entities().len(), 2);
}

/// Everything there is, moved in every way: it comes out as the same shape, holds, and going back gives the first one.
#[test]
fn everything_can_be_moved() {
    let mut r = Rnd(4711);
    for round in 0..60 {
        let mut s = Sketch::new();
        s.rect([0.0, 0.0], [30.0, 20.0]).unwrap();
        s.slot([40.0, 0.0], [60.0, 10.0], 4.0).unwrap();
        s.polygon([0.0, 50.0], [12.0, 50.0], 6, true).unwrap();
        s.ellipse([50.0, 50.0], [70.0, 55.0], 8.0).unwrap();
        let q = s.spline(&[[0.0, 80.0], [10.0, 95.0], [30.0, 75.0], [50.0, 90.0]].map(Place::from), false).unwrap();
        s.set_handle(q.ents[0], q.pts[1], true).unwrap();
        s.conic([80.0, 0.0], [100.0, 0.0], [100.0, 20.0], 0.4).unwrap();
        let ids: Vec<_> = s.entities().iter().map(|e| e.id).collect();
        let m = Shift { by: r.place(80.0), turn: [0.0, 90.0, 180.0, r.between(-180.0, 180.0)][round % 4], size: if r.next() < 0.5 { 1.0 } else { r.between(0.2, 3.0) }, about: r.place(50.0) };
        let copy = r.next() < 0.5;
        let before: Vec<_> = ids.iter().map(|&e| s.piece(e)).collect();
        let out = s.shift(&ids, &m, copy).unwrap_or_else(|e| panic!("{m:?} {copy}: {}", e.why.english()));
        whole(&mut s);
        assert!(s.state().clash.is_none());
        for (g, &e) in before.iter().zip(&out.ents) {
            let (Some(g), Some(h)) = (g, s.piece(e)) else { continue };
            near(h.length(), g.length() * m.size, 1e-6 * g.length() * m.size.max(1.0), "length");
            for i in 0..=8 { let p = m.at(g.at(f64::from(i) / 8.0).0); assert!(h.distance(p) < 1e-6 * m.size.max(1.0), "{m:?}"); }
        }
    }
}

#[test]
fn sizes_along_the_axes_turn_with_it() {
    for turn in [0.0, 90.0, 180.0, 270.0, -90.0, 450.0] {
        for copy in [false, true] {
            let mut s = Sketch::new();
            let l = s.line([5.0, 5.0], [35.0, 17.0]).unwrap();
            let [a, b] = s.entity(l).unwrap().points().collect::<Vec<_>>()[..] else { panic!() };
            let x = hold(&mut s, K::Dist { p: a, q: b, along: Some(Axis::X) }.value(-30.0));
            hold(&mut s, K::Dist { p: b, q: a, along: Some(Axis::Y) });
            let out = s.shift(&[l], &Shift { turn, about: at(3.0, 4.0), by: at(0.0, 50.0), ..Default::default() }, copy).unwrap();
            assert_eq!((out.dropped, s.state().free), (0, if copy { 4 } else { 2 }), "{turn} {copy}");
            whole(&mut s);
            s.set(x, 40.0).unwrap();
            let e = ends(&s, out.ents[0]);
            let d = (pt(&s, e[1]) - pt(&s, e[0])).norm();
            near(d, 40f64.hypot(12.0), 1e-6, "longer");
        }
    }
}

#[test]
fn a_copy_runs_the_same_way_as_the_original() {
    let mut s = Sketch::new();
    let base = s.line([0.0, 0.0], [50.0, 0.0]).unwrap();
    let l = s.line([10.0, 5.0], [30.0, 25.0]).unwrap();
    let m = s.line([60.0, 5.0], [80.0, 25.0]).unwrap();
    let w = hold(&mut s, K::Angle(EntityId::X, l));
    hold(&mut s, K::Parallel(l, m));
    let c = s.shift(&[l], &Shift::by(0.0, -60.0), true).unwrap().ents[0];
    let d = s.shift(&[m], &Shift::by(0.0, 60.0), true).unwrap().ents[0];
    whole(&mut s);
    s.set(w, 30.0).unwrap();
    for e in [l, m, c, d] { let [a, b] = ends(&s, e); let v = pt(&s, b) - pt(&s, a); near(v.y / v.x, 30f64.to_radians().tan(), 1e-6, "all of them"); }
    // turned, it goes its own way
    let t = s.shift(&[l], &Shift { turn: 20.0, ..Default::default() }, true).unwrap().ents[0];
    s.set(w, 40.0).unwrap();
    let [a, b] = ends(&s, t); let v = pt(&s, b) - pt(&s, a); near(v.y / v.x, 50f64.to_radians().tan(), 1e-6, "turned");
    let _ = base;
}
