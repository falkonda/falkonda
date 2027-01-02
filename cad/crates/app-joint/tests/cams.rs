//! Cams, planets and other links that no ratio alone can tell.

mod common;
use app_joint::*;
use common::*;

/// How high a roller of radius `r` stands above the middle of a round disc of radius `d` that turns `e` beside its own middle.
fn lift(deg: f64, e: f64, d: f64, r: f64) -> f64 { let (s, c) = deg.to_radians().sin_cos(); e * s + ((d + r).powi(2) - (e * c).powi(2)).sqrt() }
fn law(e: f64, d: f64, r: f64) -> Law { Law::new((0..720).map(|i| lift(f64::from(i) / 2.0, e, d, r)).collect()).unwrap() }

/// A frame, a cam on an axle, and a rod above it that slides up and down.
fn cam() -> (Assembly, [CompId; 3], [JointId; 2], LinkId) {
    let mut a = Assembly::new();
    let c = ["Frame", "Cam", "Rod"].map(|n| a.part(n));
    a.set_ground(c[0], true).unwrap();
    let turn = a.tie(Kind::Turning.between(on(c[0], 0.0, 0.0, 0.0), on(c[1], 0.0, 0.0, 0.0)).name("Axle")).unwrap();
    let rod = a.tie(Kind::Sliding.between(Connector::new(c[0], Vec3::ZERO, Y, X), Connector::new(c[2], Vec3::ZERO, Y, X)).name("Rod")).unwrap();
    let l = a.couple(Couple::cam(turn, rod, law(5.0, 20.0, 4.0)).name("Cam")).unwrap();
    (a, c, [turn, rod], l)
}
fn stands(a: &Assembly, j: [JointId; 2], what: &str) { near(a.joint(j[1]).unwrap().now(), lift(a.joint(j[0]).unwrap().now(), 5.0, 20.0, 4.0), 1e-7, what); }

#[test]
fn a_cam_lifts_its_rod() {
    let (mut a, c, j, l) = cam();
    // the rod comes to the cam and not the other way round
    let s = a.follow(l);
    assert!(s.ok, "{s:?} {:?}", a.state());
    near(a.joint(j[0]).unwrap().now(), 0.0, 1e-9, "the cam stays");
    stands(&a, j, "at first");
    assert_eq!(a.state().free, 1);
    let w = a.ways();
    assert_eq!(w.len(), 1, "{w:?}");
    // forwards over several turns, and back
    for d in [30.0, 90.0, 179.0, 400.0, 1234.5, -77.0, 0.0] { a.drive(j[0], d).unwrap(); near(a.joint(j[0]).unwrap().now(), d, 1e-9, "asked"); stands(&a, j, "driven"); near(a.world(c[2]).at.y, lift(d, 5.0, 20.0, 4.0), 1e-7, "where the rod is"); }
    a.set_drive(j[0], None).unwrap();
    // as a movement
    let t = a.motion(&[Leg::new(j[0], 720.0).seconds(2.0)], 60.0).unwrap();
    let mut b = a.clone();
    for s in 0..=120 { t.show(&mut b, f64::from(s) / 60.0); stands(&b, j, "each picture of a film"); }
    // from one picture to the next it goes up to 11.25° and straight on
    for i in 0..=200 { t.show(&mut b, t.seconds() * f64::from(i) / 200.0); near(b.joint(j[1]).unwrap().now(), lift(b.joint(j[0]).unwrap().now(), 5.0, 20.0, 4.0), 0.03, "in between"); }
    // the wheel has no end, the rod goes from the lowest to the highest place
    let r = a.range(j[0]).unwrap();
    assert_eq!((r.lo, r.hi), (None, None));
    let r = a.range(j[1]).unwrap();
    near(r.lo.unwrap(), 19.0, 1e-4, "lowest");
    near(r.hi.unwrap(), 29.0, 1e-4, "highest");
    // pulled at the rod by hand, the cam turns
    let at = a.world(c[2]).at;
    let mut d = Drag::new(c[2], at);
    for i in 0..=30 { let s = d.step(&mut a, at + Y * (f64::from(i) * 0.1)); assert!(s.ok && s.off < 1e-3, "{i} {s:?}"); stands(&a, j, "pulled"); }
    // and too far it stops at the top
    for _ in 0..20 { d.step(&mut a, at + Y * 30.0); }
    near(a.joint(j[1]).unwrap().now(), 29.0, 1e-3, "at the top");
    // turned by its rim
    let mut d = Drag::new(c[1], a.world(c[1]).point(v(20.0, 0.0, 0.0)));
    for i in 0..=72 { let t = f64::from(i * 5).to_radians(); let s = d.step(&mut a, v(20.0 * t.cos(), 20.0 * t.sin(), 0.0)); assert!(s.ok && s.off < 0.05, "{i} {s:?}"); stands(&a, j, "turned"); }
}

#[test]
fn a_cam_in_the_way() {
    let (mut a, _, j, l) = cam();
    assert!(a.follow(l).ok);
    a.set_limits(j[1], Some(0.0), Some(26.0)).unwrap();
    let e = a.drive(j[0], 90.0).unwrap_err();
    assert!(e.why.contains("“Rod” is at its limit"), "{}", e.why.english());
    near(lift(e.reach.unwrap(), 5.0, 20.0, 4.0), 26.0, 1e-4, "as far as it goes");
    // a rod held where no angle brings it
    let mut b = a.clone();
    b.set_limits(j[1], None, None).unwrap();
    b.set_drive(j[1], Some(40.0)).unwrap();
    assert!(!b.solve().ok);
    let c = b.state().clash.unwrap();
    assert!(c.links == [l] && c.why.contains("Rod"), "{c:?}");
    // off, it holds nothing
    b.set_link_on(l, false).unwrap();
    assert!(b.solve().ok);
    assert_eq!(b.state().free, 1);
}

#[test]
fn kept_as_text() {
    let (mut a, _, j, l) = cam();
    a.follow(l);
    let t = a.to_text();
    assert!(t.starts_with("assembly 2 "));
    let b = Assembly::from_text(&t).unwrap();
    assert_eq!(b, a);
    assert_eq!(b.to_text(), t);
    let mut g = Assembly::new();
    let c = ["Frame", "One", "Two", "Three"].map(|n| g.part(n));
    let k: Vec<JointId> = (1..4).map(|i| g.tie(Kind::Turning.between(on(c[0], 30.0 * i as f64, 0.0, 0.0), on(c[i], 0.0, 0.0, 0.0))).unwrap()).collect();
    let plain = g.link(k[0], k[1], 2.0, None).unwrap();
    assert!(g.to_text().starts_with("assembly 1 "), "older versions still read a plain one");
    for how in [How::Gears { a: 12.0, b: 30.0, teeth: true, inside: false }, How::Gears { a: 12.0, b: 30.5, teeth: false, inside: true }, How::Belt { a: 1.0, b: 2.0, teeth: true, crossed: false }, How::Belt { a: 1.0, b: 2.0, teeth: false, crossed: true }, How::Rack { turn: 12.5 }] {
        g.edit_link(plain, |c| { c.how = how.clone(); c.name = "Drive \"a\"".into(); }).unwrap();
        assert_eq!(Assembly::from_text(&g.to_text()).unwrap(), g);
    }
    g.edit_link(plain, |c| c.with = vec![(k[2].into(), -0.5)]).unwrap();
    g.set_link_on(plain, false).unwrap();
    assert_eq!(Assembly::from_text(&g.to_text()).unwrap(), g);
    // hurt text is refused and never breaks anything
    for i in 0..t.len().min(1500) { if t.is_char_boundary(i) { Assembly::from_text(&t[..i]).ok(); } }
    for (w, by) in [("cam 720", "cam 721"), ("cam 720", "cam 3"), ("cam 720", "cam 4000000000"), ("cam 720", "cam x")] { assert!(Assembly::from_text(&t.replacen(w, by, 1)).is_err()); }
    // without its joint a link is gone
    g.remove_joint(k[2]);
    assert!(g.links().is_empty());
    a.remove_joint(j[0]);
    assert!(a.links().is_empty());
}

/// Sun, planet on its arm, and a ring that stands still: 20, 20 and 60 teeth.
#[test]
fn a_planet_gearbox() {
    for flip in [false, true] {
        let mut a = Assembly::new();
        let [ring, sun, arm, planet] = ["Ring", "Sun", "Arm", "Planet"].map(|n| a.part(n));
        a.set_ground(ring, true).unwrap();
        a.set_place(planet, Place::shift(40.0, 0.0, 0.0)).unwrap();
        // the arm is told from the other side once, so its number counts backwards
        let js = a.tie(Kind::Turning.between(on(ring, 0.0, 0.0, 0.0), on(sun, 0.0, 0.0, 0.0)).name("Sun")).unwrap();
        let ja = if flip { a.tie(Kind::Turning.between(on(arm, 0.0, 0.0, 5.0), on(ring, 0.0, 0.0, 5.0)).name("Arm")) } else { a.tie(Kind::Turning.between(on(ring, 0.0, 0.0, 5.0), on(arm, 0.0, 0.0, 5.0)).name("Arm")) }.unwrap();
        let jp = a.tie(Kind::Turning.between(on(arm, 40.0, 0.0, 0.0), on(planet, 0.0, 0.0, 0.0)).name("Planet")).unwrap();
        for (gear, r) in [(sun, -1.0), (ring, 3.0)] {
            let p = a.pairs(gear, planet);
            let p = &p[0];
            assert_eq!(p.b.terms, [(jp.val(0), 1.0)]);
            assert_eq!(p.a.terms.len(), if gear == sun { 2 } else { 1 }, "{p:?}");
            let s = p.a.axis.dot(p.b.axis).signum();
            let mut c = Couple::new(p.a.terms[0].0, jp, r * s * p.a.terms[0].1);
            for (v, f) in &p.a.terms[1..] { c = c.with(*v, r * s * f); }
            a.couple(c).unwrap();
        }
        assert!(a.solve().ok);
        assert_eq!(a.state().free, 1, "one crank turns all");
        let say = if flip { -1.0 } else { 1.0 };
        for d in [40.0, 400.0, -1000.0] {
            a.drive(js, d).unwrap();
            // 1 + 60/20 = 4
            near(a.joint(ja).unwrap().now() * say, d / 4.0, 1e-7, "four times slower");
            // the planet rolls in the ring: seen from the ground it turns against its arm
            near(a.joint(jp).unwrap().now(), -3.0 * d / 4.0, 1e-7, "the planet on its pin");
        }
    }
}

#[test]
fn what_moves_against_what() {
    let mut a = Assembly::new();
    let c = ["Frame", "One", "Two", "Rack", "Loose"].map(|n| a.part(n));
    a.set_ground(c[0], true).unwrap();
    let one = a.tie(Kind::Turning.between(on(c[0], 0.0, 0.0, 0.0), on(c[1], 0.0, 0.0, 0.0))).unwrap();
    let two = a.tie(Kind::Cylinder.between(on(c[0], 30.0, 0.0, 0.0), on(c[2], 0.0, 0.0, 0.0))).unwrap();
    let rack = a.tie(Kind::Sliding.between(Connector::new(c[0], Vec3::ZERO, X, Y), Connector::new(c[3], Vec3::ZERO, X, Y))).unwrap();
    let p = a.pairs(c[1], c[2]);
    assert_eq!((p[0].a.terms[0].0, p[0].b.terms[0].0, p[0].b.unit), (one.val(0), two.val(1), Unit::Degrees));
    let p = a.pairs(c[1], c[3]);
    assert_eq!((p.len(), p[0].b.terms[0].0, p[0].b.unit), (1, rack.val(0), Unit::Mm));
    assert!(a.pairs(c[1], c[4]).is_empty() && a.pairs(c[0], c[1]).is_empty() && a.pairs(c[1], c[1]).is_empty());
    // what makes no sense is refused, and says so
    for (bad, why) in [
        (Couple::new(one, one, 1.0), "itself"), (Couple::new(one, rack, f64::NAN), "not a number"), (Couple::new(one, rack, 0.0), "too large or too small"),
        (Couple::new(one, rack, 1.0).how(How::Rack { turn: 0.0 }), "above zero"), (Couple::cam(rack, one, law(1.0, 5.0, 1.0)), "has to turn"), (Couple::new(one, rack, 1.0).with(rack, 1.0), "twice"),
    ] { let e = a.couple(bad).unwrap_err().why; assert!(e.contains(why), "{e:?}"); }
}

/// A cam in the simulation: speeds have to be those of the law, also where the rod drives nothing for a while.
#[test]
fn a_cam_rides() {
    let (mut a, c, j, l) = cam();
    a.follow(l);
    for asked in [vec![j[0].val(0)], vec![]] {
        let mut r = a.ride(&asked).unwrap();
        assert_eq!(r.vals().collect::<Vec<_>>(), [j[0].val(0)], "the cam leads");
        for i in 0..200 {
            let d = f64::from(i) * 3.7;
            assert!(r.take(&[d]), "{d}");
            near(r.place(&a, c[2]).unwrap().at.y, lift(d, 5.0, 20.0, 4.0), 1e-7, "place");
            let w = r.swings(&[100.0]);
            let h = 1e-3;
            near(w[r.body(&a, c[2]).unwrap()].slide.y, (lift(d + h, 5.0, 20.0, 4.0) - lift(d - h, 5.0, 20.0, 4.0)) / (2.0 * h) * 100.0, 1e-3, "speed");
        }
        // a small number, or many turns at once, both ways
        for d in [1e-6, 100_000.0, -5.0] { assert!(r.take(&[d]), "{d}"); near(r.place(&a, c[2]).unwrap().at.y, lift(d, 5.0, 20.0, 4.0), 1e-6, "far"); }
    }
}

/// A follower that swings, led by a cam that a pair of gears turns, and a rod on top: law, ratio and a closed chain together.
#[test]
fn a_cam_behind_gears_moves_a_chain() {
    let mut a = Assembly::new();
    let [frame, wheel, cam, arm, rod, slide] = ["Frame", "Wheel", "Cam", "Arm", "Rod", "Slide"].map(|n| a.part(n));
    a.set_ground(frame, true).unwrap();
    let jw = a.tie(Kind::Turning.between(on(frame, -50.0, 0.0, 0.0), on(wheel, 0.0, 0.0, 0.0)).name("Wheel")).unwrap();
    let jc = a.tie(Kind::Turning.between(on(frame, 0.0, 0.0, 0.0), on(cam, 0.0, 0.0, 0.0)).name("Cam")).unwrap();
    let ja = a.tie(Kind::Turning.between(on(frame, 60.0, 0.0, 0.0), on(arm, 0.0, 0.0, 0.0)).name("Arm")).unwrap();
    a.set_place(rod, Place::shift(30.0, 0.0, 0.0)).unwrap();
    a.set_place(slide, Place::shift(30.0, 40.0, 0.0)).unwrap();
    a.tie(Kind::Turning.between(on(arm, -30.0, 0.0, 0.0), on(rod, 0.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Turning.between(on(rod, 0.0, 40.0, 0.0), on(slide, 0.0, 0.0, 0.0))).unwrap();
    let js = a.tie(Kind::Sliding.between(Connector::new(frame, v(30.0, 0.0, 0.0), Y, X), Connector::new(slide, Vec3::ZERO, Y, X)).name("Slide")).unwrap();
    assert!(a.solve().ok);
    a.link(jw, jc, ratio::gears(20, 60), Some(0.0)).unwrap();
    let f = |d: f64| -12.0 * (1.0 - d.to_radians().cos()) / 2.0;
    let l = a.couple(Couple::cam(jc, ja, Law::new((0..720).map(|i| f(f64::from(i) / 2.0)).collect()).unwrap())).unwrap();
    assert!(a.follow(l).ok);
    assert_eq!(a.state().free, 1);
    for d in [90.0, 540.0, 700.0, -300.0] {
        a.drive(jw, d).unwrap();
        near(a.joint(ja).unwrap().now(), f(-d / 3.0), 1e-6, "the arm");
        let t = f(-d / 3.0).to_radians();
        // the end of the arm, and the slide 40 mm away from it above
        let (x, y) = (60.0 - 30.0 * t.cos(), -30.0 * t.sin());
        near(a.joint(js).unwrap().now(), y + (1600.0 - (x - 30.0).powi(2)).sqrt(), 1e-6, "the slide");
        holds(&a, 1e-7, 1e-6, "all of it");
    }
}
