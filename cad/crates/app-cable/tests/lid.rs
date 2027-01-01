//! A case with two boards and a lid that opens: the cable from the board below to the one in the lid.
use app_cable::chain::Limits;
use app_cable::lay::*;
use app_cable::world::{Body, World};
mod help;
use help::{block, v};
use kern_math::{Transform, Vec3};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// 120 wide, 80 deep, 40 high, walls of 2, and a lid of 2 that hangs at the back at the upper edge.
fn case() -> World {
    let mut b = vec![];
    let mut put = |group, lo, hi| { let tag = b.len(); b.push(Body { group, at: Transform::IDENTITY, skin: block(lo, hi), sheet: false, tag }); };
    put(0, [0.0, 0.0, 0.0], [120.0, 80.0, 2.0]);
    put(0, [0.0, 0.0, 2.0], [2.0, 80.0, 40.0]);
    put(0, [118.0, 0.0, 2.0], [120.0, 80.0, 40.0]);
    put(0, [2.0, 0.0, 2.0], [118.0, 2.0, 40.0]);
    put(0, [2.0, 78.0, 2.0], [118.0, 80.0, 40.0]);
    // the board below with a plug, and the one under the lid
    put(0, [10.0, 10.0, 6.0], [110.0, 70.0, 7.6]);
    put(0, [55.0, 30.0, 7.6], [65.0, 36.0, 13.6]);
    put(1, [0.0, 0.0, 40.0], [120.0, 80.0, 42.0]);
    put(1, [20.0, 15.0, 34.0], [100.0, 60.0, 35.6]);
    put(1, [40.0, 40.0, 28.0], [50.0, 46.0, 34.0]);
    World { bodies: b }
}
fn lid(deg: f64) -> Vec<Transform> { vec![Transform::IDENTITY, Transform::rotation(v(0.0, 80.0, 41.0), Vec3::X, -deg.to_radians()).unwrap()] }
fn moves(most: f64, n: usize) -> Moves { let mut m = Moves::still(lid(0.0)); for i in 1..=n { m.push(lid(most * i as f64 / n as f64), i - 1); } m }

#[test]
fn a_lid_that_opens() {
    let w = case();
    let ask = Ask { holds: vec![Hold { group: 0, p: v(60.0, 33.0, 13.6), way: Some(Vec3::Z), flat: None }, Hold { group: 1, p: v(45.0, 43.0, 28.0), way: Some(-Vec3::Z), flat: None }], limits: Limits { r: 1.25, bend: 7.5, gap: 0.5, sag: Vec3::ZERO }, long: vec![] };
    let m = moves(110.0, 22);
    let t = Instant::now();
    let l = lay(&w, &ask, &m, &AtomicBool::new(false)).unwrap();
    println!("{:?}: long {} least {} bend {} gap {}", t.elapsed(), l.length(), l.spans[0].least, l.bend(), l.gap());
    for f in l.faults() { println!("{f:?}"); }
    let t = Instant::now();
    for d in [0.0, 33.3, 71.0, 110.0] { let s = l.shape(&w, &lid(d)); println!("{d}: {:.3} {:?}", app_cable::chain::length(&s[0]), t.elapsed()); }
    assert_eq!(l.faults().count(), 0);
}

/// Looks at a finished cable from outside, at positions between those it was made for: how much it is off its length, its tightest bend and how
/// near it comes to anything, measured only at places that are not beside a plug.
fn seen(w: &World, l: &Laid, r: f64, at: &[Transform], skip: f64) -> (f64, f64, f64) {
    let s = l.shape(w, at).concat();
    let long = app_cable::chain::length(&s);
    let bend = s.windows(9).map(|p| { let (a, b, c) = (p[0], p[4], p[8]); let area = (b - a).cross(c - a).norm(); if area < 1e-9 { f64::INFINITY } else { a.dist(b) * b.dist(c) * c.dist(a) / (2.0 * area) } }).fold(f64::INFINITY, f64::min);
    let stand = w.stand(at, kern_math::Aabb3::from_points(s.iter().copied()).inflate(20.0));
    let mut gone = 0.0;
    let mut gap = f64::INFINITY;
    for q in s.windows(2) { gone += q[0].dist(q[1]); if gone > skip && gone < long - skip { let p = q[0].lerp(q[1], 0.5); if let Some(n) = stand.nearest(p, 10.0) { if n.d - r < gap { gap = n.d - r; if std::env::var("SEE").is_ok() && gap < 0.0 { println!("   {gap} at {p:?} body {} after {gone}", n.body); } } } } }
    (long, bend, gap)
}

#[test]
fn whatever_it_says_is_true() {
    let w = case();
    let mut seed = 7u64;
    let mut dice = |a: f64, b: f64| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); a + (b - a) * ((seed >> 33) as f64 / (1u64 << 31) as f64) };
    let (mut good, mut bad, mut wrong, mut worst) = (0, 0, 0, std::time::Duration::ZERO);
    for k in 0..60 {
        let r = [0.6, 1.0, 1.5, 2.5][k % 4];
        let bend = r * 2.0 * dice(3.0, 6.0);
        let (x0, y0, x1, y1) = (dice(15.0, 105.0), dice(15.0, 60.0), dice(25.0, 95.0), dice(18.0, 57.0));
        // not through the plug that stands there already
        if (50.0..70.0).contains(&x0) && (25.0..41.0).contains(&y0) || (35.0..55.0).contains(&x1) && (35.0..51.0).contains(&y1) { continue; }
        let ask = Ask { holds: vec![Hold { group: 0, p: v(x0, y0, 7.6), way: Some(Vec3::Z), flat: None }, Hold { group: 1, p: v(x1, y1, 34.0), way: Some(-Vec3::Z), flat: None }], limits: Limits { r, bend, gap: 0.5, sag: Vec3::ZERO }, long: vec![] };
        let t = Instant::now();
        let l = lay(&w, &ask, &moves(110.0, 22), &AtomicBool::new(false)).unwrap();
        worst = worst.max(t.elapsed());
        let f: Vec<_> = l.faults().collect();
        if !f.is_empty() { bad += 1; println!("{k}: r {r} bend {bend:.1} from {x0:.0} {y0:.0} to {x1:.0} {y1:.0} long {} in {:?}: {f:?}", l.length(), t.elapsed()); continue; }
        good += 1;
        for d in 0..=44 {
            let (long, b, gap) = seen(&w, &l, r, &lid(d as f64 * 2.5), 2.0 * (r + 0.5));
            if (long - l.length()).abs() > 0.005 * long || b < 0.95 * bend || gap < 0.0 { wrong += 1; println!("{k} at {}: {long} {} bend {b} {bend} gap {gap}", d as f64 * 2.5, l.length()); }
        }
    }
    println!("{good} good, {bad} with a fault, {wrong} wrong, slowest {worst:?}");
    assert_eq!(wrong, 0);
}
