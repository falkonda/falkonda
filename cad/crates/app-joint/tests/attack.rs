//! Everything that could go wrong: nothing here may panic, hang or give something that is no number.

mod common;
use app_joint::*;
use common::*;

fn sane(a: &Assembly) {
    for c in a.components() { assert!(c.place.at.is_finite() && c.place.turn.iter().all(|v| v.is_finite()), "{c:?}"); }
    for j in a.joints() { for v in j.values() { assert!(v.now.is_finite(), "{j:?}"); } }
}
fn at(x: f64, y: f64, degrees: f64) -> Place { Place { at: v(x, y, 0.0), ..Place::turned(Vec3::ZERO, Z, degrees).unwrap() } }

/// A four-bar with its sizes and with pins that are not quite parallel.
fn bars(size: f64, tilt: f64) -> (Assembly, [CompId; 4], [JointId; 4]) {
    let mut a = Assembly::new();
    let c = ["Frame", "Crank", "Coupler", "Rocker"].map(|n| a.part(n));
    a.set_ground(c[0], true).unwrap();
    a.set_world(c[1], at(0.0, 0.0, 60.0)).unwrap();
    a.set_world(c[2], at(15.0 * size, 26.0 * size, 20.0)).unwrap();
    a.set_world(c[3], at(100.0 * size, 0.0, 100.0)).unwrap();
    let pin = |c: CompId, x: f64, k: f64| Connector::new(c, v(x * size, 0.0, 0.0), v(tilt * k, tilt * (1.0 - k), 1.0), X);
    let j = [
        a.tie(Kind::Turning.between(pin(c[0], 0.0, 0.0), pin(c[1], 0.0, 1.0)).name("Motor")).unwrap(),
        a.tie(Kind::Turning.between(pin(c[1], 30.0, 0.5), pin(c[2], 0.0, 0.0))).unwrap(),
        a.tie(Kind::Turning.between(pin(c[2], 90.0, -1.0), pin(c[3], 60.0, 0.0))).unwrap(),
        a.tie(Kind::Turning.between(pin(c[0], 100.0, 2.0), pin(c[3], 0.0, 0.0))).unwrap(),
    ];
    (a, c, j)
}

#[test]
fn sizes_from_a_hundredth_to_a_hundred_metres() {
    // the longest bar is 0.01 mm, 0.1 mm, ... 100 m
    for e in -4..=3 {
        let size = 10f64.powi(e);
        let (mut a, c, j) = bars(size, 0.0);
        assert!(a.solve().ok, "{size}");
        assert_eq!(a.state().free, 1, "{size}");
        for t in [90.0, 180.0, 400.0] { a.drive(j[0], t).unwrap(); holds(&a, 1e-11 * 100.0 * size, 1e-9, &format!("size {size} at {t}°")); }
        let (th, l) = (40f64.to_radians(), 100.0 * size);
        let tip = (30.0 * size * th.cos(), 30.0 * size * th.sin());
        let r = a.world(c[3]).point(v(60.0 * size, 0.0, 0.0));
        near((r.x - tip.0).hypot(r.y - tip.1), 90.0 * size, 1e-11 * l, "the coupler");
        // pulled along the way that a point of the coupler really goes, there and back
        let grip = v(40.0 * size, 20.0 * size, 0.0);
        let mut b = a.clone();
        let way: Vec<Vec3> = (0..=40).map(|i| { b.go(j[0], 400.0 + 2.0 * f64::from(i)).unwrap(); b.world(c[2]).point(grip) }).collect();
        a.set_drive(j[0], None).unwrap();
        let mut d = Drag::new(c[2], way[0]);
        for p in way.iter().chain(way.iter().rev()) { let s = d.step(&mut a, *p); assert!(s.ok && s.off < 1e-7 * l, "{size}: {s:?}"); holds(&a, 1e-9 * l, 1e-9, "dragged"); }
        near(a.joint(j[0]).unwrap().now(), 400.0, 1e-5, "back where it was");
    }
    // a tiny loop far from the origin, and next to a huge one
    let (mut a, c, j) = bars(1e-2, 0.0);
    let far = Place { at: v(9e5, -9e5, 3e5), ..Place::turned(Vec3::ZERO, v(1.0, 2.0, 3.0), 77.0).unwrap() };
    for c in c { let w = a.world(c).then(&far); a.set_world(c, w).unwrap(); }
    assert!(a.solve().ok);
    a.drive(j[0], 100.0).unwrap();
    holds(&a, 1e-8, 1e-6, "a kilometre away");
}

#[test]
fn nearly_parallel_pins() {
    for tilt in [1e-12, 1e-10, 1e-8, 1e-6, 1e-4, 1e-2, 0.3] {
        let (mut a, _, j) = bars(1.0, tilt);
        let s = a.solve();
        sane(&a);
        // so little is forgiven, and more is a contradiction or a loop that only fits in one place
        if tilt <= 1e-10 { assert!(s.ok && a.state().free == 1, "{tilt}: {s:?}"); a.drive(j[0], 200.0).unwrap(); }
        if s.ok { assert!(a.off().mm <= 2e-4 && a.off().degrees <= 1e-3, "{tilt}: {:?}", a.off()); } else { let c = a.state().clash.unwrap(); assert!(!c.joints.is_empty() && c.why.contains("cannot hold together"), "{}", c.why.english()); }
        let before = a.clone();
        match a.drive(j[0], 100.0) { Ok(_) => sane(&a), Err(e) => { assert!(!e.why.is_empty()); assert_eq!(a, before); } }
        let mut b = a.clone();
        let c = b.components()[2].id;
        for i in 0..30 { let _ = Drag::new(c, v(50.0, 30.0, 0.0)).step(&mut b, v(50.0 - f64::from(i), 30.0, 5.0)); sane(&b); }
    }
    // two hinges of one door that are a little out of line
    for off in [1e-9, 1e-7, 1e-5, 1e-3, 0.1] {
        let mut a = Assembly::new();
        let (p, q) = (a.part("Frame"), a.part("Door"));
        a.set_ground(p, true).unwrap();
        a.tie(Kind::Turning.between(on(p, 0.0, 0.0, 0.0), on(q, 0.0, 0.0, 0.0))).unwrap();
        a.tie(Kind::Turning.between(on(p, 0.0, 0.0, 100.0), on(q, off, 0.0, 100.0))).unwrap();
        assert_eq!(a.solve().ok, off <= 1e-5, "{off}");
        let s = a.state();
        assert_eq!((s.clash.is_none(), s.free), (off <= 1e-5, 1), "{off}: {s:?}");
        if let Some(c) = s.clash { near(c.miss.unwrap().mm, off / 2.0, off * 0.51, "half of it on each side, or all on one"); }
    }
}

#[test]
fn no_length_and_no_distance() {
    // two hinges on one line with a link of no length between them: it spins by itself
    let mut a = Assembly::new();
    let [g, l, r] = ["Frame", "Ring", "Arm"].map(|n| a.part(n));
    a.set_ground(g, true).unwrap();
    let j = [a.tie(Kind::Turning.between(on(g, 0.0, 0.0, 0.0), on(l, 0.0, 0.0, 0.0))).unwrap(), a.tie(Kind::Turning.between(on(l, 0.0, 0.0, 0.0), on(r, 0.0, 0.0, 0.0))).unwrap()];
    a.set_world(r, at(0.0, 0.0, 30.0)).unwrap();
    assert!(a.solve().ok);
    assert_eq!(a.state().free, 2);
    let mut d = Drag::new(r, v(50.0, 0.0, 0.0));
    for i in 0..=36 { let t = f64::from(i * 10).to_radians(); let s = d.step(&mut a, v(50.0 * t.cos(), 50.0 * t.sin(), 0.0)); assert!(s.ok && s.off < 1e-3, "{s:?}"); holds(&a, 1e-9, 1e-9, "about one line"); }
    // back to the frame as well: a loop without any size
    let k = a.tie(Kind::Turning.between(on(g, 0.0, 0.0, 5.0), on(r, 0.0, 0.0, 5.0))).unwrap();
    assert!(a.solve().ok);
    assert_eq!(a.state().free, 2, "the ring still spins");
    a.drive(k, 100.0).unwrap();
    holds(&a, 1e-9, 1e-9, "a loop without size");
    a.set_drive(k, None).unwrap();
    a.drive(j[1], 20.0).unwrap();
    holds(&a, 1e-9, 1e-9, "the ring");
    // four bars, one of them of no length
    let mut a = Assembly::new();
    let c = ["Frame", "Crank", "Point", "Rocker"].map(|n| a.part(n));
    a.set_ground(c[0], true).unwrap();
    a.set_world(c[3], at(50.0, 0.0, 120.0)).unwrap();
    a.set_world(c[1], at(0.0, 0.0, 50.0)).unwrap();
    for (p, x, q, y) in [(c[0], 0.0, c[1], 0.0), (c[1], 40.0, c[2], 0.0), (c[2], 0.0, c[3], 40.0), (c[0], 50.0, c[3], 0.0)] { a.tie(Kind::Turning.between(on(p, x, 0.0, 0.0), on(q, y, 0.0, 0.0))).unwrap(); }
    assert!(a.solve().ok);
    holds(&a, 1e-9, 1e-9, "a triangle");
    assert_eq!(a.state().free, 1, "only the point turns");
    // a pull at the axis itself, and one that goes nowhere
    let mut a = Assembly::new();
    let (g, w) = (a.part("Frame"), a.part("Wheel"));
    a.set_ground(g, true).unwrap();
    a.tie(Kind::Turning.between(on(g, 0.0, 0.0, 0.0), on(w, 0.0, 0.0, 0.0))).unwrap();
    for (p, to) in [(Vec3::ZERO, v(10.0, 0.0, 0.0)), (v(10.0, 0.0, 0.0), v(10.0, 0.0, 0.0)), (v(10.0, 0.0, 0.0), v(-10.0, 0.0, 0.0)), (v(10.0, 0.0, 0.0), Vec3::ZERO), (v(1e-13, 0.0, 0.0), v(0.0, 50.0, 0.0))] {
        let mut b = a.clone();
        let mut d = Drag::new(w, p);
        for _ in 0..5 { let s = d.step(&mut b, to); assert!(s.ok && s.off.is_finite(), "{s:?}"); sane(&b); }
        holds(&b, 1e-12, 1e-12, "at the axis");
    }
}

#[test]
fn two_joints_on_one_line() {
    for (one, two, free) in [
        (Kind::Turning, Kind::Turning, 1), (Kind::Turning, Kind::Sliding, 0), (Kind::Sliding, Kind::Sliding, 1), (Kind::Turning, Kind::Cylinder, 1), (Kind::Cylinder, Kind::Cylinder, 2), (Kind::Sliding, Kind::Cylinder, 1),
        (Kind::Ball, Kind::Ball, 1), (Kind::Ball, Kind::Turning, 1), (Kind::Flat, Kind::Flat, 3), (Kind::Turning, Kind::Flat, 1), (Kind::Rigid, Kind::Turning, 0), (Kind::Rigid, Kind::Rigid, 0),
        (Kind::Screw { pitch: 2.0 }, Kind::Sliding, 0), (Kind::Screw { pitch: 2.0 }, Kind::Turning, 0), (Kind::Screw { pitch: 2.0 }, Kind::Cylinder, 1), (Kind::Screw { pitch: 2.0 }, Kind::Screw { pitch: 2.0 }, 1), (Kind::Screw { pitch: 2.0 }, Kind::Screw { pitch: -2.0 }, 0),
        (Kind::Slot, Kind::Slot, 2), (Kind::Slot, Kind::Turning, 1), (Kind::Slot, Kind::Sliding, 0), (Kind::Ball, Kind::Sliding, 0),
    ] {
        for (one, two) in [(one, two), (two, one)] {
            let mut a = Assembly::new();
            let (p, q) = (a.part("Plate"), a.part("Part"));
            a.set_ground(p, true).unwrap();
            a.tie(one.between(on(p, 0.0, 0.0, 0.0), on(q, 0.0, 0.0, 0.0))).unwrap();
            let k = a.tie(two.between(on(p, 0.0, 0.0, 10.0), on(q, 0.0, 0.0, 10.0))).unwrap();
            assert!(a.solve().ok, "{one:?} {two:?}");
            assert_eq!((a.state().free, a.state().clash), (free, None), "{one:?} and {two:?}");
            holds(&a, 1e-9, 1e-9, "two on one line");
            // dragged it only goes where both let it
            let s = Drag::new(q, v(5.0, 5.0, 5.0)).step(&mut a, v(-5.0, 9.0, 7.0));
            assert!(s.ok);
            holds(&a, 1e-9, 1e-9, &format!("{one:?} and {two:?} dragged"));
            a.set_on(k, false).unwrap();
            assert_eq!(a.state().free, one.free());
        }
    }
}

#[test]
fn ground_everywhere_or_nowhere() {
    let (mut a, c, j) = bars(1.0, 0.0);
    assert!(a.solve().ok);
    let whole = a.clone();
    // all on the ground and all fits: nothing to do and nothing to drag
    for c in c { a.set_ground(c, true).unwrap(); }
    let s = a.solve();
    assert!(s.ok && s.moved == 0.0 && a.state().free == 0 && a.state().clash.is_none(), "{s:?} {:?}", a.state());
    let s = Drag::new(c[2], v(50.0, 0.0, 0.0)).step(&mut a, v(80.0, 0.0, 0.0));
    assert!(s.ok && s.moved == 0.0 && (s.off - 30.0).abs() < 1e-12, "{s:?}");
    // all on the ground and one is in the wrong place
    a.set_world(c[3], at(100.0, 5.0, 100.0)).unwrap();
    assert!(!a.solve().ok);
    let k = a.state().clash.unwrap();
    assert!(k.joints.len() == 1 && k.why.contains("its two sides miss each other by"), "{}", k.why.english());
    // nothing on the ground: six more, and the oldest part stays
    let mut a = whole.clone();
    a.set_ground(c[0], false).unwrap();
    assert_eq!(a.state().free, 7);
    let was = a.world(c[0]);
    a.drive(j[0], 120.0).unwrap();
    holds(&a, 1e-9, 1e-9, "without ground");
    assert_eq!(a.world(c[0]), was);
    let p = a.world(c[0]).at;
    let mut d = Drag::new(c[0], p);
    for i in 0..10 { let s = d.step(&mut a, v(f64::from(i), 7.0, -3.0)); assert!(s.ok && s.off < 1e-9); holds(&a, 1e-9, 1e-9, "all along"); }
    // held by hand it is like the ground
    let mut b = a.clone();
    let p = b.world(c[1]).point(v(30.0, 0.0, 0.0));
    let frame = b.world(c[0]);
    Drag::new(c[1], p).hold(c[0]).step(&mut b, p + v(0.0, -5.0, 0.0));
    assert_eq!(b.world(c[0]), frame);
    // the ground as one side of a joint
    let mut a = Assembly::new();
    let w = a.part("Wheel");
    a.tie(Kind::Turning.between(on(CompId::GROUND, 5.0, 0.0, 0.0), on(w, 0.0, 0.0, 0.0))).unwrap();
    assert!(a.solve().ok);
    assert_eq!((a.state().free, a.world(w).at), (1, v(5.0, 0.0, 0.0)));
    assert!(a.tie(Kind::Turning.between(on(CompId::GROUND, 5.0, 0.0, 0.0), on(CompId::GROUND, 0.0, 0.0, 0.0))).is_err());
}

#[test]
fn changed_while_dragging() {
    let (mut a, c, j) = bars(1.0, 0.0);
    assert!(a.solve().ok);
    let p = a.world(c[2]).point(v(45.0, 0.0, 0.0));
    let mut d = Drag::new(c[2], p);
    let to = |i: i32| p + v(-f64::from(i) * 0.5, f64::from(i) * 0.2, 0.0);
    for i in 0..60 {
        match i {
            10 => a.set_on(j[3], false).unwrap(),
            20 => a.set_on(j[2], false).unwrap(),
            25 => a.set_ground(c[0], false).unwrap(),
            30 => { a.set_ground(c[0], true).unwrap(); a.set_on(j[2], true).unwrap(); }
            35 => a.set_limits(j[0], Some(0.0), Some(200.0)).unwrap(),
            40 => { let now = a.joint(j[1]).unwrap().now(); a.set_drive(j[1], Some(now)).unwrap(); }
            45 => { a.remove_joint(j[1]); }
            50 => { a.remove(c[1]); }
            55 => { a.remove(c[2]); }
            _ => (),
        }
        let s = d.step(&mut a, to(i));
        assert!(s.ok && s.off.is_finite() && s.at.is_finite(), "{i}: {s:?}");
        holds(&a, 1e-9, 1e-9, &format!("step {i}"));
        if i >= 55 { assert_eq!(s.moved, 0.0); }
    }
    // a drag of a number whose joint goes away
    let (mut a, _, j) = bars(1.0, 0.0);
    assert!(a.solve().ok);
    let mut d = Drag::value(j[0]);
    assert!(d.step(&mut a, 50.0).ok);
    a.set_on(j[0], false).unwrap();
    assert_eq!(d.step(&mut a, 60.0).moved, 0.0);
    a.set_on(j[0], true).unwrap();
    assert!(a.solve().ok);
    assert!(d.step(&mut a, 60.0).off < 1e-9);
    a.remove_joint(j[0]);
    assert_eq!(d.step(&mut a, 70.0).moved, 0.0);
    // joints that contradict each other only stop what they hold
    let (mut a, c, j) = bars(1.0, 0.0);
    let (lamp, shade) = (a.part("Lamp"), a.part("Shade"));
    a.tie(Kind::Turning.between(on(c[0], 0.0, 50.0, 0.0), on(lamp, 0.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Turning.between(on(lamp, 30.0, 0.0, 0.0), on(shade, 0.0, 0.0, 0.0))).unwrap();
    assert!(a.solve().ok);
    a.edit(j[2], |j| j.a.at.x = 900.0).unwrap();
    let before = a.clone();
    assert!(!a.solve().ok && !Drag::new(c[2], p).step(&mut a, v(9.0, 9.0, 0.0)).ok);
    assert_eq!(a, before);
    let p = a.world(shade).point(v(20.0, 0.0, 0.0));
    let s = Drag::new(shade, p).step(&mut a, p + v(-10.0, 10.0, 0.0));
    assert!(s.ok && s.off < 1e-5, "{s:?}");
    for c in c { assert_eq!(a.world(c), before.world(c), "what cannot hold stays as it is"); }
}

#[test]
fn what_is_no_number_is_refused() {
    let bad = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, -1e300];
    let (mut a, c, j) = bars(1.0, 0.0);
    assert!(a.solve().ok);
    let l = a.link(j[0], j[3], 0.5, None).unwrap();
    a.remove_link(l);
    let before = a.clone();
    for x in bad {
        assert!(a.set_place(c[1], Place::shift(x, 0.0, 0.0)).is_err());
        assert!(a.set_world(c[1], Place { turn: [x, 0.0, 0.0, 0.0], at: Vec3::ZERO }).is_err());
        assert!(a.tie(Kind::Ball.between(on(c[0], x, 0.0, 0.0), on(c[1], 0.0, 0.0, 0.0))).is_err());
        assert!(a.add(Kind::Ball.between(on(c[0], x, 0.0, 0.0), on(c[1], 0.0, 0.0, 0.0))).is_err());
        assert!(a.fits(&Kind::Ball.between(on(c[0], x, 0.0, 0.0), on(c[1], 0.0, 0.0, 0.0))).is_empty());
        assert!(a.add(Kind::Screw { pitch: x }.between(on(c[0], 0.0, 0.0, 0.0), on(c[1], 0.0, 0.0, 0.0))).is_err());
        assert!(a.add(Kind::Turning.between(on(c[0], 0.0, 0.0, 0.0), on(c[1], 0.0, 0.0, 0.0)).offset(x)).is_err());
        assert!(a.set_limits(j[0], Some(x), None).is_err() && a.set_rest(j[0], Some(x)).is_err() && a.set_drive(j[0], Some(x)).is_err());
        assert!(a.edit(j[0], |j| j.start = x).is_err());
        assert!(a.link(j[0], j[1], x, None).is_err() && a.link(j[0], j[1], 1.0, Some(x)).is_err());
        assert!(a.go(j[0], x).is_err());
        assert!(a.reach(&Aim::new(c[2], v(x, 0.0, 0.0), Vec3::ZERO)).is_err() && a.reach(&Aim::new(c[2], Vec3::ZERO, v(0.0, x, 0.0))).is_err());
        assert!(a.reachable(c[2], v(0.0, 0.0, x), 10).is_err());
        let mut d = Drag::new(c[2], v(x, 0.0, 0.0));
        assert_eq!(d.step(&mut a, v(1.0, 1.0, 1.0)).moved, 0.0);
        let mut d = Drag::new(c[2], v(50.0, 0.0, 0.0));
        for t in [Target::Point(v(x, 0.0, 0.0)), Target::Line { from: v(0.0, x, 0.0), along: Z }, Target::Line { from: Vec3::ZERO, along: v(x * 1e9, 0.0, 0.0) }, Target::Value(x)] { assert_eq!(d.step(&mut a, t).moved, 0.0, "{t:?}"); }
        assert_eq!(Drag::value(j[0]).step(&mut a, x).moved, 0.0);
    }
    assert!(a.reach(&Aim::new(c[2], Vec3::ZERO, Vec3::ZERO).along(Vec3::ZERO, Z)).is_err());
    assert!(a.link(j[0], j[0], 1.0, None).is_err() && a.link(j[0], j[1], 0.0, None).is_err());
    assert_eq!(a, before, "nothing of all that has left a trace");
}

/// Thousands of calls that nobody would make, one after the other, on one assembly.
#[test]
fn anything_in_any_order() {
    let mut rnd = Rnd(4242);
    let kinds = [Kind::Rigid, Kind::Turning, Kind::Sliding, Kind::Cylinder, Kind::Flat, Kind::Ball, Kind::Screw { pitch: 0.0 }, Kind::Screw { pitch: -3.0 }, Kind::Slot];
    let mut a = Assembly::new();
    let mut undo: Vec<Assembly> = vec![];
    let mut held: Option<Drag> = None;
    let (mut done, mut refused, mut slow) = (0, 0, [0.0f64; 26]);
    for round in 0..4000 {
        let c = if a.components().is_empty() { CompId::new(1) } else { let i = rnd.below(a.components().len() + 1); a.components().get(i).map_or(CompId::new(rnd.below(3) as u32), |c| c.id) };
        let d = if a.components().is_empty() { c } else { let i = rnd.below(a.components().len()); a.components()[i].id };
        let j = if a.joints().is_empty() { JointId::new(1) } else { let i = rnd.below(a.joints().len()); a.joints()[i].id };
        let val = j.val(rnd.below(3) as u8);
        // round numbers meet more often than others
        let number = |rnd: &mut Rnd| match rnd.below(12) { 0 => f64::NAN, 1 => 1e9, 2 => 0.0, 3 => 1e-9, 4..8 => (rnd.between(-9.0, 9.0)).round() * 10.0, _ => rnd.between(-200.0, 200.0) };
        let spot = |rnd: &mut Rnd| if rnd.next() < 0.5 { rnd.vec(50.0) } else { v((rnd.between(-3.0, 3.0)).round() * 10.0, (rnd.between(-3.0, 3.0)).round() * 10.0, 0.0) };
        let axis = |rnd: &mut Rnd| match rnd.below(6) { 0 => rnd.vec(1.0), 1 => X, 2 => Y, 3 => -Z, _ => Z };
        let what = rnd.below(26);
        let t = std::time::Instant::now();
        let ok = match what {
            0 | 1 => { if a.components().len() < 14 { a.part(format!("P{round}")); } true }
            2 => a.components().len() < 14 && a.part_in(c, "In").is_ok(),
            3..=7 => {
                let (p, q) = (Connector::new(c, spot(&mut rnd), axis(&mut rnd), axis(&mut rnd)), Connector::new(d, spot(&mut rnd), axis(&mut rnd), axis(&mut rnd)));
                let mut ask = rnd.pick(&kinds).between(p, q);
                if rnd.next() < 0.2 { ask = ask.limits(number(&mut rnd), number(&mut rnd)); }
                if a.joints().len() > 16 { false } else if rnd.next() < 0.3 { a.tie(ask).is_ok() } else { a.add(ask).is_ok() }
            }
            8 => a.set_ground(c, rnd.next() < 0.5).is_ok(),
            9 => a.set_flexible(c, rnd.next() < 0.7).is_ok(),
            10 => a.nest(c, if rnd.next() < 0.5 { Some(d) } else { None }).is_ok(),
            11 => a.set_world(c, Place { at: spot(&mut rnd), ..rnd.place(10.0) }).is_ok(),
            12 => a.solve().ok,
            13 => a.drive(val, number(&mut rnd)).is_ok(),
            14 => a.set_drive(val, None).is_ok(),
            15 => a.set_limits(val, Some(number(&mut rnd)), None).is_ok(),
            16 => a.set_on(j, rnd.next() < 0.6).is_ok(),
            17 => a.link(val, j.val(0), number(&mut rnd), None).is_ok() || a.link(val, a.joints().first().map_or(j, |j| j.id), rnd.between(-2.0, 2.0), None).is_ok(),
            18 => { if rnd.next() < 0.3 { a.remove(c); } a.remove_joint(j) }
            19 => { let s = a.state(); assert!(s.free <= 6 * a.components().len()); s.clash.is_none() }
            20 => { let n = a.state().free; let w = a.ways(); assert_eq!(w.iter().map(|w| w.n).sum::<usize>(), n, "round {round}\n{}", a.to_text()); if let Some(w) = w.first() { let mut f = Follow::new(&a, w); for i in 0..4 { sane(f.at(f64::from(i) / 4.0)); } } true }
            21 => a.reach(&Aim::new(c, spot(&mut rnd), spot(&mut rnd)).along(axis(&mut rnd), axis(&mut rnd))).is_ok(),
            22 => a.range(val).is_ok(),
            23 => a.motion(&[Leg::new(val, number(&mut rnd))], 10.0).is_ok(),
            24 => a.open(if rnd.next() < 0.3 { Some(c) } else { None }).is_ok(),
            _ => { let mut d = held.take().filter(|_| rnd.next() < 0.8).unwrap_or_else(|| Drag::new(c, spot(&mut rnd))); for _ in 0..3 { let s = d.step(&mut a, spot(&mut rnd)); assert!(s.off.is_finite() && s.at.is_finite()); } held = Some(d); true }
        };
        if ok { done += 1; } else { refused += 1; }
        slow[what] = slow[what].max(t.elapsed().as_secs_f64());
        sane(&a);
        if round % 50 == 0 { assert_eq!(Assembly::from_text(&a.to_text()).unwrap(), a); undo.push(a.clone()); }
        // away from dead ends
        if round % 400 == 399 { a = undo[rnd.below(undo.len())].clone(); }
    }
    println!("the slowest call of each kind, in ms: {:?}", slow.map(|s| (s * 1e3).round()));
    assert!(done > 1000 && refused > 300, "{done} {refused}");
}
