//! Chains through joints that turn, against published ones and against formulas.

use app_chain::find::{Face, Shape, Unit};
use app_chain::turn::{Hold, Nudge, Turned};
use app_chain::{Chain, Link};
use app_joint::{Assembly, CompId, Connector, Kind, Vec3};

fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
/// A small flat face, looking along `n`.
fn flat(o: Vec3, n: Vec3) -> Face { let (a, b) = (v(0.0, 2.0, 0.0), v(0.0, 0.0, 2.0)); Face::new(Shape::Flat, o, n, vec![[o, o + a, o + b]]) }
fn unit(c: CompId, f: Face) -> Unit { Unit::new(c, vec![f], [Vec3::X, Vec3::Y, Vec3::Z]) }
fn links(t: &Turned, tol: impl Fn(&Nudge) -> f64) -> Chain { Chain { gap: t.gap, links: t.nudges.iter().map(|n| Link::both(n.size, tol(n), n.slope)).collect(), ..Chain::default() } }

/// A crank `r`, a rod `l` and a slider that runs `a` beside the axis. `stretched`: crank and rod in one line, else the crank stands at an angle.
fn crank(l: f64, r: f64, a: f64, angle: Option<f64>) -> (Turned, CompId, CompId) {
    let phi = angle.unwrap_or_else(|| (a / (l + r)).asin());
    let (c, s) = (phi.cos(), phi.sin());
    let p = v(r * c, r * s, 0.0);
    let q = v(r * c + (l * l - (a - r * s).powi(2)).sqrt(), a, 0.0);
    let rod = (q - p).normalized().unwrap();
    let mut m = Assembly::new();
    let (f, k, o, g) = (m.part("Frame"), m.part("Crank"), m.part("Rod"), m.part("Slider"));
    m.set_ground(f, true).unwrap();
    // all stand where they are and are told in the world, so that every component begins at 0
    let z = Vec3::Z;
    let j = |m: &mut Assembly, kind: Kind, x: CompId, y: CompId, at: Vec3, z: Vec3, w: Vec3| m.tie(kind.between(Connector::new(x, at, z, w), Connector::new(y, at, z, w)).flip(false)).unwrap();
    let c0 = Vec3::new(c, s, 0.0);
    let hinge = j(&mut m, Kind::Turning, f, k, Vec3::ZERO, z, c0);
    j(&mut m, if angle.is_some() { Kind::Turning } else { Kind::Rigid }, k, o, p, z, rod);
    j(&mut m, Kind::Turning, o, g, q, z, rod);
    j(&mut m, Kind::Sliding, f, g, q, Vec3::X, Vec3::Y);
    assert!(m.solve().ok);
    let units = [unit(f, flat(v(0.0, 50.0, 0.0), Vec3::X)), unit(g, flat(q, -Vec3::X))];
    let lead = if angle.is_some() { vec![hinge.val(0)] } else { vec![] };
    (Turned::new(&m, &units, (0, 0), (1, 0), &lead).expect("a ring that turns"), k, o)
}
/// "Tolerance analysis of slider-crank ...", IJACSA 7 (5), 2016: L 178, r 39, A 13, each ±0.70, at its furthest.
#[test]
fn slider_crank_at_its_furthest() {
    let (t, _, _) = crank(178.0, 39.0, 13.0, None);
    assert!((t.gap - 216.610_249).abs() < 5.1e-7, "{}", t.gap);
    let c = links(&t, |n| if [178.0, 39.0, 13.0].iter().any(|s| (s - n.size).abs() < 1e-6) { 0.7 } else { 0.0 });
    assert_eq!(c.links.iter().filter(|l| l.up > 0.0).count(), 3);
    let b = t.bend(&c, 50_000, &|| false);
    let (lo, hi) = b.as_ref().map_or(c.worst(), |b| (b.lo, b.hi));
    // published: 215.1642861 and 218.053365. The sizes grow along the line they stand in
    eprintln!("{lo} {hi} {:?}", c.worst());
    assert!((lo - 215.164_286_1).abs() < 5.1e-8 + 1e-7 && (hi - 218.053_365).abs() < 5.1e-7, "{lo} {hi}");
}
/// At any angle, against the formula: x = r cos φ + √(L² − (A − r sin φ)²).
#[test]
fn slider_crank_at_an_angle() {
    let (l, r, a, phi) = (120.0f64, 40.0f64, 12.0f64, 1.1f64);
    let x = |l: f64, r: f64, a: f64| r * phi.cos() + (l * l - (a - r * phi.sin()).powi(2)).sqrt();
    let (t, k, o) = crank(l, r, a, Some(phi));
    assert!((t.gap - x(l, r, a)).abs() < 1e-7);
    let slope = |is: &dyn Fn(&Nudge) -> bool| t.nudges.iter().filter(|n| is(n)).map(|n| n.slope).collect::<Vec<_>>();
    let root = (l * l - (a - r * phi.sin()).powi(2)).sqrt();
    let near = |s: Vec<f64>, d: f64| assert!(s.len() == 1 && (s[0] - d).abs() < 1e-5, "{s:?} {d}");
    near(slope(&|n| n.comp == k && (n.size - r).abs() < 1e-6), phi.cos() + (a - r * phi.sin()) * phi.sin() / root);
    near(slope(&|n| n.comp == o && (n.size - l).abs() < 1e-6), l / root);
    near(slope(&|n| (n.size - a).abs() < 1e-6), -(a - r * phi.sin()) / root);
    // far out it bends: the ends against all corners
    let tol = |n: &Nudge| if [l, r, a].iter().any(|s| (s - n.size).abs() < 1e-6) { 3.0 } else { 0.0 };
    let c = links(&t, tol);
    let started = std::time::Instant::now();
    let b = t.bend(&c, 50_000, &|| false).expect("bends");
    eprintln!("{} tries in {:?}", b.tries.len(), started.elapsed());
    let all: Vec<f64> = (0..27).map(|i| x(l + 3.0 * f64::from(i % 3 - 1), r + 3.0 * f64::from(i / 3 % 3 - 1), a + 3.0 * f64::from(i / 9 - 1))).collect();
    let (lo, hi) = all.iter().fold((f64::INFINITY, 0.0f64), |(p, q), v| (p.min(*v), q.max(*v)));
    assert!((b.lo - lo).abs() < 1e-6 && (b.hi - hi).abs() < 1e-6, "{} {lo} {} {hi}", b.lo, b.hi);
}
/// The one-way clutch of the books: a roller between a hub with a flat and a ring. How deep it wedges hangs on three sizes, and the roller counts twice.
/// Wang, "Statistical tolerance analysis based on ...", J. Mech. Des. 130, 061701 (2008): hub 27.645 ± 0.05, roller radius 11.43 ± 0.01, ring radius 50.8 ± 0.0125.
#[test]
fn one_way_clutch() {
    let (a, r, e) = (27.645f64, 11.43f64, 50.8f64);
    let b = ((e - r).powi(2) - (a + r).powi(2)).sqrt();
    assert!((b - 4.8105).abs() < 5e-5, "{b}");
    // the roller runs along the flat, a + r above it, and its middle stays e - r away from the middle of the ring
    let mut m = Assembly::new();
    let (hub, rod, roll) = (m.part("Hub"), m.part("Ring"), m.part("Roller"));
    m.set_ground(hub, true).unwrap();
    let q = v(b, a + r, 0.0);
    let d = q.normalized().unwrap();
    let j = |m: &mut Assembly, kind: Kind, x: CompId, y: CompId, at: Vec3, z: Vec3, w: Vec3| m.tie(kind.between(Connector::new(x, at, z, w), Connector::new(y, at, z, w)).flip(false)).unwrap();
    let run = j(&mut m, Kind::Slot, hub, roll, q, Vec3::Z, Vec3::X);
    j(&mut m, Kind::Turning, hub, rod, Vec3::ZERO, Vec3::Z, d);
    let wedge = j(&mut m, Kind::Turning, rod, roll, q, Vec3::Z, d);
    assert!(m.solve().ok);
    let mut ball = flat(q, Vec3::X);
    ball.shape = Shape::Ball { r: 1e-9, hollow: false };
    let units = [unit(hub, flat(Vec3::ZERO, Vec3::X)), unit(roll, ball)];
    let mut t = Turned::new(&m, &units, (0, 0), (1, 0), &[]).expect("a ring that turns");
    // what the sizes of the real parts move: the roller both
    let n = |size: f64, moves: Vec<(Hold, Vec3)>| Nudge { comp: hub, size, from: moves[0].0, to: moves[0].0, moves, dir: Vec3::Y, aligned: false, slope: 0.0 };
    t.nudges = vec![n(a, vec![(Hold::Side(run, false), Vec3::Y)]), n(r, vec![(Hold::Side(run, false), Vec3::Y), (Hold::Side(wedge, false), -d)]), n(e, vec![(Hold::Side(wedge, false), d)])];
    t.slacks.clear();
    for i in 0..3 { let s = t.slope_of(3, i, false).unwrap(); t.nudges[i].slope = s; }
    let c = Chain { gap: t.gap, links: t.nudges.iter().zip([0.05, 0.01, 0.0125]).map(|(n, w)| Link::both(n.size, w, n.slope)).collect(), ..Chain::default() };
    assert!((c.gap - b).abs() < 1e-6);
    let x = t.bend(&c, 50_000, &|| false).expect("bends");
    // published: 4.0838 and 5.4405
    assert!((x.lo - 4.0838).abs() < 5e-5 && (x.hi - 5.4405).abs() < 5e-5, "{} {}", x.lo, x.hi);
    let f = |a: f64, r: f64, e: f64| ((e - r).powi(2) - (a + r).powi(2)).sqrt();
    let mut s = 3u64;
    let mut one = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 11) as f64 / (1u64 << 53) as f64 };
    let mut bell = |t: f64| t / 3.0 * (-2.0 * one().max(1e-300).ln()).sqrt() * (std::f64::consts::TAU * one()).cos();
    let mut out: Vec<f64> = (0..400_000).map(|_| f(a + bell(0.05), r + bell(0.01), e + bell(0.0125))).collect();
    out.sort_by(f64::total_cmp);
    let (lo, hi) = Chain { bent: Some(x), ..c.clone() }.usual();
    eprintln!("root of squares {:?}, usual {lo} {hi}, formula {} {}", c.rss(), out[540], out[400_000 - 541]);
    assert!((lo - out[540]).abs() < 0.02 && (hi - out[400_000 - 541]).abs() < 0.02, "{lo} {hi}");
}
