//! Whether the chain is found, and the right one.

use app_chain::find::{At, Face, Found, Hop, Shape, Unit, contacts, find};
use app_joint::{Assembly, CompId, Connector, Kind, Taken, Vec3};

fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
/// The six sides of a box, in the order -x, +x, -y, +y, -z, +z.
fn block(c: u32, lo: Vec3, hi: Vec3) -> Unit {
    let mut f = vec![];
    for k in 0..3 {
        for up in [false, true] {
            let axis = [Vec3::X, Vec3::Y, Vec3::Z];
            let (n, a, b) = (axis[k], axis[(k + 1) % 3], axis[(k + 2) % 3]);
            let s = hi - lo;
            let o = lo + if up { n * s.dot(n) } else { Vec3::ZERO };
            let (p, q) = (a * s.dot(a), b * s.dot(b));
            f.push(Face::new(Shape::Flat, o, if up { n } else { -n }, vec![[o, o + p, o + p + q], [o, o + p + q, o + q]]));
        }
    }
    Unit::new(CompId::new(c), f, [Vec3::X, Vec3::Y, Vec3::Z])
}
fn round(o: Vec3, n: Vec3, l: f64, r: f64, hollow: bool) -> Face {
    let x = n.any_perp().unwrap().normalized().unwrap();
    let y = n.cross(x);
    let p = |i: i32, h: f64| { let a = f64::from(i) * std::f64::consts::TAU / 24.0; o + n * h + (x * a.cos() + y * a.sin()) * r };
    Face::new(Shape::Round { r, hollow }, o, n, (0..24).flat_map(|i| [[p(i, 0.0), p(i + 1, 0.0), p(i + 1, l)], [p(i, 0.0), p(i + 1, l), p(i, l)]]).collect())
}
fn go(u: &[Unit], m: &Assembly, a: At, b: At, skip: &[(At, At)]) -> Result<Found, ecad_say::Said> { find(u, &contacts(u, &|| false), m, a, b, skip) }
/// The gap has to be what its sizes add up to, or the chain is wrong.
fn adds(f: &Found) { let s: f64 = f.hops.iter().map(|h| match h { Hop::Size { size, slope, .. } => size * slope, Hop::Joint { gap, .. } => *gap, _ => 0.0 }).sum(); assert!((s - f.now).abs() < 1e-6, "{s} {}: {:#?}", f.now, f.hops); }
fn sizes(f: &Found) -> Vec<(usize, f64, f64)> { f.hops.iter().filter_map(|h| if let Hop::Size { unit, size, slope, .. } = h { Some((*unit, (size * 1e6).round() / 1e6, (slope * 1e6).round() / 1e6)) } else { None }).collect() }
fn plays(f: &Found) -> usize { f.hops.iter().filter(|h| matches!(h, Hop::Play { .. })).count() }

/// A housing open to the right with three blocks in it: 20 + 30 + 9.8 in 60.
#[test]
fn blocks_in_a_housing() {
    let mut u = vec![block(1, v(-5.0, -5.0, 0.0), v(65.0, 0.0, 10.0)), block(2, v(0.0, 0.0, 0.0), v(20.0, 10.0, 10.0)), block(3, v(20.0, 0.0, 0.0), v(50.0, 10.0, 10.0)), block(4, v(50.0, 0.0, 0.0), v(59.8, 10.0, 10.0))];
    // its two walls
    for (lo, hi) in [(v(-5.0, 0.0, 0.0), v(0.0, 10.0, 10.0)), (v(60.0, 0.0, 0.0), v(65.0, 10.0, 10.0))] { u[0].faces.extend(block(1, lo, hi).faces); }
    let m = Assembly::new();
    let f = go(&u, &m, (3, 1), (0, 12), &[]).unwrap();
    assert!((f.now - 0.2).abs() < 1e-9);
    adds(&f);
    assert_eq!(sizes(&f), [(3, 9.8, -1.0), (2, 30.0, -1.0), (1, 20.0, -1.0), (0, 60.0, 1.0)]);
    // asked the other way round it is the same chain
    let g = go(&u, &m, (0, 12), (3, 1), &[]).unwrap();
    adds(&g);
    assert!((g.now - 0.2).abs() < 1e-9 && sizes(&g).len() == 4);
    // somebody says that two of them do not touch: then nothing leads there any more
    assert!(go(&u, &m, (3, 1), (0, 12), &[((1, 1), (2, 0))]).is_err());
    // a size of one part alone
    let f = go(&u, &m, (1, 0), (1, 1), &[]).unwrap();
    adds(&f);
    assert_eq!(sizes(&f), [(1, 20.0, 1.0)]);
    // not parallel
    assert!(go(&u, &m, (1, 0), (1, 3), &[]).unwrap_err().contains("parallel"));
}
/// Two plates with two pins: does the second pin go in, and how far can the edges be off?
#[test]
fn plates_on_pins() {
    let mut p = block(1, v(0.0, 0.0, 0.0), v(60.0, 40.0, 5.0));
    let mut q = block(2, v(0.0, 0.0, 5.0), v(60.0, 40.0, 10.0));
    let at = [v(10.0, 20.0, 0.0), v(50.0, 20.0, 0.0)];
    for o in at { p.faces.push(round(o, Vec3::Z, 5.0, 3.0, true)); q.faces.push(round(o + v(0.0, 0.0, 5.0), Vec3::Z, 5.0, 3.1, true)); }
    let pin = |c: u32, o: Vec3| Unit::new(CompId::new(c), vec![round(o, Vec3::Z, 10.0, 3.0, false)], [Vec3::X, Vec3::Y, Vec3::Z]);
    let u = [p, q, pin(3, at[0]), pin(4, at[1])];
    let m = Assembly::new();
    // the edges of the two plates at the left: 0 apart, over the nearer pin
    let f = go(&u, &m, (0, 0), (1, 0), &[]).unwrap();
    adds(&f);
    assert_eq!((sizes(&f), plays(&f)), (vec![(0, 10.0, -1.0), (1, 10.0, 1.0)], 2));
    // the second pin in the hole of the second plate: both distances of holes, three plays, and two diameters
    let f = go(&u, &m, (1, 7), (3, 0), &[]).unwrap();
    assert!(f.sides && (f.now - 0.1).abs() < 1e-9, "{f:?}");
    adds(&f);
    let s = sizes(&f);
    assert!(s.iter().any(|s| s.0 == 0 && s.1 == 40.0), "{s:?}");
    assert!(s.iter().any(|s| s.0 == 1 && s.1 == 40.0) && s.contains(&(1, 6.2, 0.5)) && s.contains(&(3, 6.0, -0.5)), "{s:?}");
    assert_eq!(plays(&f), 3);
}
/// A bearing on a shaft, far from everything else: only a joint holds them.
#[test]
fn over_a_joint() {
    let (a, b) = (block(1, v(0.0, 0.0, 0.0), v(10.0, 10.0, 10.0)), block(2, v(15.0, 0.0, 0.0), v(25.0, 10.0, 10.0)));
    let mut m = Assembly::new();
    let (p, q) = (m.part("a"), m.part("b"));
    let u = [Unit { comp: p, ..a }, Unit { comp: q, ..b }];
    assert!(go(&u, &m, (0, 1), (1, 0), &[]).unwrap_err().contains("Nothing leads"));
    m.tie(Kind::Rigid.between(Connector::new(p, v(10.0, 5.0, 5.0), Vec3::X, Vec3::Y).from(Taken::Flat), Connector::new(q, v(15.0, 5.0, 5.0), Vec3::X, Vec3::Y).from(Taken::Flat)).offset(5.0)).unwrap();
    let f = go(&u, &m, (0, 0), (1, 1), &[]).unwrap();
    adds(&f);
    assert!((f.now - 25.0).abs() < 1e-9);
    assert!(f.hops.iter().any(|h| matches!(h, Hop::Joint { gap, .. } if (gap - 5.0).abs() < 1e-9)), "{f:?}");
    assert_eq!(sizes(&f), [(0, 10.0, 1.0), (1, 10.0, 1.0)]);
}
/// A hinge lets the other way open: along its axis nothing is known.
#[test]
fn a_slide_says_nothing_along_itself() {
    let mut m = Assembly::new();
    let (p, q) = (m.part("a"), m.part("b"));
    let u = [Unit { comp: p, ..block(1, v(0.0, 0.0, 0.0), v(10.0, 10.0, 10.0)) }, Unit { comp: q, ..block(2, v(15.0, 0.0, 0.0), v(25.0, 10.0, 10.0)) }];
    m.tie(Kind::Sliding.between(Connector::new(p, v(10.0, 5.0, 5.0), Vec3::X, Vec3::Y), Connector::new(q, v(15.0, 5.0, 5.0), Vec3::X, Vec3::Y))).unwrap();
    assert!(go(&u, &m, (0, 1), (1, 0), &[]).is_err());
    assert!(go(&u, &m, (0, 2), (1, 2), &[]).is_ok());
}
/// A shaft beside a wall: the radius counts half of the diameter.
#[test]
fn a_shaft_beside_a_wall() {
    let mut p = block(1, v(0.0, 0.0, 0.0), v(60.0, 40.0, 5.0));
    p.faces.push(round(v(30.0, 20.0, 0.0), Vec3::Z, 5.0, 4.01, true));
    p.faces.extend(block(1, v(55.0, 0.0, 5.0), v(60.0, 40.0, 30.0)).faces);
    let s = Unit::new(CompId::new(2), vec![round(v(30.0, 20.0, 0.0), Vec3::Z, 30.0, 4.0, false), round(v(30.0, 20.0, 10.0), Vec3::Z, 5.0, 20.0, false)], [Vec3::X, Vec3::Y, Vec3::Z]);
    let u = [p, s];
    let f = go(&u, &Assembly::new(), (1, 1), (0, 7), &[]).unwrap();
    adds(&f);
    assert!((f.now - 5.0).abs() < 1e-9);
    assert_eq!(plays(&f), 1);
    // the wheel on the shaft: its diameter, and that it runs true
    let x = sizes(&f);
    assert!(x.contains(&(1, 40.0, -0.5)) && x.iter().any(|s| s.0 == 1 && s.1 == 0.0) && x.contains(&(0, 25.0, 1.0)), "{x:?}");
}
