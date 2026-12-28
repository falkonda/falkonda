//! Arms: where the hand is for given joints, and the joints for a given hand.

mod common;
use app_joint::*;
use common::made::arm;
use common::*;

/// An arm with six turning joints like those in factories: about z, y, y, x, y, x. Lengths in mm.
const LONG: [f64; 6] = [300.0, 80.0, 420.0, 60.0, 380.0, 95.0];
const ENDS: [(f64, f64); 6] = [(-170.0, 170.0), (-100.0, 130.0), (-200.0, 70.0), (-190.0, 190.0), (-120.0, 120.0), (-360.0, 360.0)];
fn six() -> (Assembly, Vec<CompId>, Vec<JointId>) {
    let mut a = Assembly::new();
    let c: Vec<CompId> = ["Base", "Column", "Upper arm", "Elbow", "Forearm", "Wrist", "Hand"].iter().map(|n| a.part(*n)).collect();
    a.set_ground(c[0], true).unwrap();
    // where each joint sits on the part before it, and its axis
    let at = [v(0.0, 0.0, LONG[0]), v(LONG[1], 0.0, 0.0), v(0.0, 0.0, LONG[2]), v(0.0, 0.0, LONG[3]), v(LONG[4], 0.0, 0.0), v(LONG[5], 0.0, 0.0)];
    let axis = [Z, Y, Y, X, Y, X];
    let j = (0..6).map(|i| {
        let x = if axis[i] == X { Y } else { X };
        a.tie(Kind::Turning.between(Connector::new(c[i], at[i], axis[i], x), Connector::new(c[i + 1], Vec3::ZERO, axis[i], x)).name(format!("Axis {}", i + 1)).limits(ENDS[i].0, ENDS[i].1)).unwrap()
    }).collect();
    assert!(a.solve().ok);
    (a, c, j)
}
/// The hand for six angles, multiplied out by hand.
fn hand(q: &[f64]) -> M {
    let about = |axis: usize, d: f64| common::about(axis, d);
    let steps = [(shift(0.0, 0.0, LONG[0]), 2), (shift(LONG[1], 0.0, 0.0), 1), (shift(0.0, 0.0, LONG[2]), 1), (shift(0.0, 0.0, LONG[3]), 0), (shift(LONG[4], 0.0, 0.0), 1), (shift(LONG[5], 0.0, 0.0), 0)];
    steps.iter().zip(q).fold(shift(0.0, 0.0, 0.0), |m, ((s, axis), q)| times(&times(&m, s), &about(*axis, *q)))
}
fn same(a: &M, b: &M, e: f64, turn: f64, what: &str) { for i in 0..3 { for k in 0..4 { near(a[i][k], b[i][k], if k == 3 { e } else { turn }, what); } } }

#[test]
fn six_axes_forward() {
    let (mut a, c, j) = six();
    let mut rnd = Rnd(9);
    for _ in 0..200 {
        let q: Vec<f64> = ENDS.iter().map(|e| rnd.between(e.0, e.1)).collect();
        for (j, q) in j.iter().zip(&q) { a.set_drive(*j, Some(*q)).unwrap(); }
        assert!(a.solve().ok);
        same(&of(&a.world(c[6])), &hand(&q), 1e-9, 1e-12, "the hand");
        for (j, q) in j.iter().zip(&q) { near(a.joint(*j).unwrap().now(), *q, 1e-12, "full turns are kept"); }
    }
}

#[test]
fn six_axes_backward() {
    let (a, c, j) = six();
    let mut rnd = Rnd(31);
    for round in 0..150 {
        // a place that can be reached for sure, wanted from the place it stands
        let q: Vec<f64> = ENDS.iter().map(|e| rnd.between(e.0 * 0.95, e.1 * 0.95)).collect();
        let want = hand(&q);
        let (p, x, z) = (v(want[0][3], want[1][3], want[2][3]), v(want[0][0], want[1][0], want[2][0]), v(want[0][2], want[1][2], want[2][2]));
        let mut b = a.clone();
        let r = b.reach(&Aim::new(c[6], Vec3::ZERO, p).along(X, x).side(Z, z)).unwrap();
        assert!(r.ok && r.say.is_empty(), "{round}: {r:?} for {q:?}");
        let got: Vec<f64> = j.iter().map(|j| b.joint(*j).unwrap().now()).collect();
        same(&hand(&got), &want, 1e-7, 1e-9, "the hand by the joints it found");
        holds(&b, 1e-9, 1e-9, "reaching");
        // without a direction it is found as well, and the joints have less far to go
        let mut d = a.clone();
        assert!(d.reach(&Aim::new(c[6], Vec3::ZERO, p)).unwrap().ok);
        let far = |b: &Assembly| j.iter().map(|j| b.joint(*j).unwrap().now().powi(2)).sum::<f64>().sqrt();
        assert!(far(&d) <= far(&b) * 1.3 + 1.0, "{round}: {} against {}", far(&d), far(&b));
    }
}

#[test]
fn out_of_reach_is_told() {
    let (a, c, j) = arm();
    let tip = v(87.0, 0.0, 0.0);
    let ask = |a: &Assembly, aim: Aim| { let mut b = a.clone(); let r = b.reach(&aim).unwrap(); holds(&b, 1e-9, 1e-9, "at the end of its reach"); (b, r) };
    let (_, r) = ask(&a, Aim::new(c[4], tip, v(420.0, 0.0, 95.0)));
    assert!(!r.ok);
    near(r.off, 53.0, 1e-4, "367 of 420");
    assert_eq!(r.say, "Out of reach by 53 mm.");
    let (b, r) = ask(&a, Aim::new(c[4], tip, v(200.0, 100.0, 150.0)));
    assert!(r.ok, "{r:?}");
    close(b.world(c[4]).point(tip), v(200.0, 100.0, 150.0), 1e-8, "there");
    // straight down on the table, as far as the wrist bends
    let (b, r) = ask(&a, Aim::new(c[4], tip, v(220.0, 0.0, 40.0)).along(X, -Z));
    assert!(r.ok, "{r:?}");
    close(b.world(c[4]).dir(X), -Z, 1e-9, "pointing down");
    // there it cannot also point sideways: the arm has no joint for that
    let (b, r) = ask(&a, Aim::new(c[4], tip, v(220.0, 0.0, 40.0)).along(X, Y));
    assert!(!r.ok);
    near(r.tilt, 90.0, 1e-3, "square to it");
    close(b.world(c[4]).point(tip), v(220.0, 0.0, 40.0), 1e-6, "but the tip is there");
    assert_eq!(r.say, "It gets there, but the gripper tilts by 90°.");
    // behind the limit of the turntable
    let mut l = a.clone();
    l.set_limits(j[0], Some(-60.0), Some(30.0)).unwrap();
    let to = v(330.0 * 70f64.to_radians().cos(), 330.0 * 70f64.to_radians().sin(), 95.0);
    let (_, r) = ask(&l, Aim::new(c[4], tip, to));
    assert!(r.stops.contains(&j[0].val(0)) && r.say.ends_with("“Turntable” is at its limit."), "{r:?}");
    // on the ground nothing moves
    let (_, r) = ask(&a, Aim::new(c[0], tip, to));
    assert_eq!(r.say, "The base stands on the ground and cannot move.");
}

#[test]
fn the_space_an_arm_can_reach() {
    let (a, c, _) = arm();
    let s = a.reachable(c[4], v(87.0, 0.0, 0.0), 5000).unwrap();
    assert_eq!(s.points.len(), 5000);
    let top = v(0.0, 0.0, 95.0);
    for p in &s.points { assert!(p.dist(top) <= 367.0 + 1e-9); assert!(p.z >= s.lo.z - 1e-9 && p.x <= s.hi.x + 1e-9 && p.y >= s.lo.y - 1e-9); }
    // straight out and straight up all its length counts
    near(s.hi.x, 367.0, 0.05, "to the front");
    near(s.hi.z, 95.0 + 367.0, 0.05, "up");
    near(s.lo.x, -367.0, 0.05, "to the back, bent over");
    assert!(!s.endless);
    // in a loop: the piston of an engine goes as far as twice the crank
    let (a, top, _) = common::made::stewart();
    let s = a.reachable(top, Vec3::ZERO, 400).unwrap();
    assert!(s.points.len() > 300 && s.hi.z > 170.0 && s.hi.z < 262.0, "{:?} {:?}", s.lo, s.hi);
}
