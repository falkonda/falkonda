//! Leading numbers many times a second: speeds are those that places really have, and nothing is left to chance.

mod common;
use app_joint::*;
use common::*;

fn four_bar() -> (Assembly, [CompId; 4], [JointId; 4]) {
    let mut a = Assembly::new();
    let c = ["Frame", "Crank", "Coupler", "Rocker"].map(|n| a.part(n));
    a.set_ground(c[0], true).unwrap();
    a.set_world(c[1], Place { at: Vec3::ZERO, ..Place::turned(Vec3::ZERO, Vec3::Z, 60.0).unwrap() }).unwrap();
    a.set_world(c[2], Place { at: Vec3::new(15.0, 26.0, 0.0), ..Place::turned(Vec3::ZERO, Vec3::Z, 20.0).unwrap() }).unwrap();
    a.set_world(c[3], Place { at: Vec3::new(100.0, 0.0, 0.0), ..Place::turned(Vec3::ZERO, Vec3::Z, 100.0).unwrap() }).unwrap();
    let pin = |c: CompId, x: f64| Connector::along(c, Vec3::new(x, 0.0, 0.0), Vec3::Z);
    let j = [
        a.tie(Kind::Turning.between(pin(c[0], 0.0), pin(c[1], 0.0)).name("Motor")).unwrap(),
        a.tie(Kind::Turning.between(pin(c[1], 30.0), pin(c[2], 0.0))).unwrap(),
        a.tie(Kind::Turning.between(pin(c[2], 90.0), pin(c[3], 60.0))).unwrap(),
        a.tie(Kind::Turning.between(pin(c[0], 100.0), pin(c[3], 0.0)).name("Rocker")).unwrap(),
    ];
    assert!(a.solve().ok);
    (a, c, j)
}
/// Speeds of points against how far the points go in a short time.
fn check(a: &Assembly, r: &mut Ride, rates: &[f64], e: f64) {
    let (now, h) = (r.now(), 1e-5);
    let go = r.swings(rates);
    let comps: Vec<CompId> = a.components().iter().map(|c| c.id).collect();
    let at = |r: &mut Ride, k: f64| -> Vec<Place> { assert!(r.take(&now.iter().zip(rates).map(|(n, v)| n + k * h * v).collect::<Vec<_>>())); comps.iter().map(|c| r.place(a, *c).unwrap()).collect() };
    let (p, q) = (at(r, -1.0), at(r, 1.0));
    let mid = at(r, 0.0);
    for (i, c) in comps.iter().enumerate() {
        for x in [Vec3::ZERO, Vec3::new(10.0, -20.0, 5.0)] {
            let want = (q[i].point(x) - p[i].point(x)) / (2.0 * h);
            let got = go[r.body(a, *c).unwrap()].at(mid[i].point(x));
            close(got, want, e, &a.component(*c).unwrap().name);
        }
    }
}

#[test]
fn speeds_are_what_the_places_do() {
    let (a, _, j) = four_bar();
    let mut r = a.ride(&[j[0].into()]).unwrap();
    assert_eq!((r.vals().len(), r.asked()), (1, 1));
    let from = r.now()[0];
    for i in 0..72 { assert!(r.take(&[from + 5.0 * f64::from(i)])); check(&a, &mut r, &[100.0], 1e-3); }
    // a chain in space, with links and sliding
    let mut a = Assembly::new();
    let c = ["Base", "Arm", "Hand", "Slide"].map(|n| a.part(n));
    a.set_ground(c[0], true).unwrap();
    let j1 = a.tie(Kind::Turning.between(Connector::along(c[0], Vec3::new(1.0, 2.0, 3.0), Vec3::new(1.0, 1.0, 0.0)), Connector::along(c[1], Vec3::ZERO, Vec3::Z))).unwrap();
    let j2 = a.tie(Kind::Turning.between(Connector::along(c[1], Vec3::new(50.0, 0.0, 0.0), Vec3::Y), Connector::along(c[2], Vec3::ZERO, Vec3::X))).unwrap();
    let j3 = a.tie(Kind::Sliding.between(Connector::along(c[2], Vec3::new(5.0, 6.0, 7.0), Vec3::new(1.0, 2.0, 3.0)), Connector::along(c[3], Vec3::ZERO, Vec3::Z)).limits(-50.0, 50.0)).unwrap();
    assert!(a.solve().ok);
    a.link(j1, j3, 0.1, Some(0.0)).unwrap();
    assert!(a.solve().ok);
    // the second was not asked for but can move
    let mut r = a.ride(&[j1.into()]).unwrap();
    assert_eq!((r.vals().collect::<Vec<_>>(), r.asked()), (vec![j1.into(), j2.into()], 1));
    near(r.ends()[0].1, 500.0, 1e-6, "the end that comes by the link");
    for q in [[0.0, 0.0], [40.0, -100.0], [-200.0, 300.0]] { assert!(r.take(&q)); check(&a, &mut r, &[90.0, -45.0], 1e-3); }
    let mut b = a.clone();
    r.show(&mut b);
    near(b.joint(j3).unwrap().now(), -20.0, 1e-9, "the slide goes along");
}

#[test]
fn says_what_cannot_be_led() {
    let (mut a, _, j) = four_bar();
    assert_eq!(a.ride(&[j[0].into(), j[3].into()]).err().unwrap().why, "“Motor” and “Rocker” move together, so only one of them can be turned.");
    // held: only the others can go
    a.set_drive(j[3], Some(a.joint(j[3]).unwrap().now())).unwrap();
    assert!(a.ride(&[j[0].into()]).is_err());
    // the one that is asked for may be held itself
    let r = a.ride(&[j[3].into()]).unwrap();
    assert_eq!(r.vals().len(), 1);
    // led by its rocker the crank gets no further than where both are in line
    let mut r = r;
    let now = r.now()[0];
    assert!(!r.take(&[now + 170.0]));
    assert!(r.now()[0] > now && r.now()[0] < now + 170.0);
    assert!(!r.take(&[f64::NAN]) && !r.take(&[]));
}

#[test]
fn whatever_is_loose_is_led_too() {
    // five bars in a ring have two ways
    let mut a = Assembly::new();
    let c: Vec<CompId> = (0..5).map(|i| a.part(format!("Bar {i}"))).collect();
    a.set_ground(c[0], true).unwrap();
    let corner = |i: usize| { let t = (i as f64 * 72.0).to_radians(); Vec3::new(50.0 * t.cos(), 50.0 * t.sin(), 0.0) };
    let j: Vec<JointId> = (0..5).map(|i| a.tie(Kind::Turning.between(Connector::along(c[i], corner(i), Vec3::Z), Connector::along(c[(i + 1) % 5], corner(i), Vec3::Z))).unwrap()).collect();
    assert!(a.solve().ok);
    let mut r = a.ride(&[j[1].into()]).unwrap();
    assert_eq!(r.vals().len(), 2);
    let now = r.now();
    assert!(r.take(&[now[0] + 10.0, now[1] - 5.0]));
    check(&a, &mut r, &[20.0, 30.0], 1e-3);
    // nothing asked for: all of it is there
    assert_eq!(a.ride(&[]).unwrap().vals().len(), 2);
}
