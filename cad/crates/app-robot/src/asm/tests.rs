use super::*;
use crate::{Form, Kind, Shape, mjcf, read_text, sdf, urdf};
use app_doc::assembly::{Assembly, Comp, Of};
use app_joint::{Connector, Kind as Way};
use app_mesh::Mesh;
use std::sync::Arc;

fn block(size: [f64; 3], at: Vec3) -> Arc<Mesh> {
    let c = |i: usize| at + Vec3::new((i & 1) as f64 * size[0], (i >> 1 & 1) as f64 * size[1], (i >> 2) as f64 * size[2]);
    Arc::new(Mesh { corners: (0..8).map(c).collect(), triangles: vec![[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]] })
}
fn tube(r: f64, l: f64, at: Vec3, n: usize) -> Arc<Mesh> {
    let ring = |z: f64| (0..n).map(move |i| { let a = i as f64 / n as f64 * std::f64::consts::TAU; at + Vec3::new(r * a.cos(), r * a.sin(), z) });
    let k = n as u32;
    let mut t = vec![];
    for i in 0..k { let j = (i + 1) % k; t.extend([[i, j, i + k], [j, j + k, i + k]]); if i > 1 { t.extend([[0, i, i - 1], [k, k + i - 1, k + i]]); } }
    Arc::new(Mesh { corners: ring(0.0).chain(ring(l)).collect(), triangles: t })
}
fn ball(r: f64, at: Vec3) -> Arc<Mesh> {
    let (n, k) = (32, 16);
    let mut p = vec![];
    for i in 0..=k { let b = std::f64::consts::PI * f64::from(i) / f64::from(k); for j in 0..n { let a = std::f64::consts::TAU * f64::from(j) / f64::from(n); p.push(at + Vec3::new(b.sin() * a.cos(), b.sin() * a.sin(), -b.cos()) * r); } }
    let (n, k) = (n as u32, k as u32);
    let t = (0..k).flat_map(|i| (0..n).flat_map(move |j| { let (a, b) = (i * n + j, i * n + (j + 1) % n); [[a, b, a + n], [b, b + n, a + n]] })).collect();
    Arc::new(Mesh { corners: p, triangles: t })
}

#[test]
fn simple_shapes_are_found() {
    let at = |m: &Mesh| crate::fit::exact(m).map(|(p, s)| (p.at, s));
    let (p, s) = at(&block([10.0, 20.0, 30.0], Vec3::new(5.0, 0.0, 1.0))).unwrap();
    assert!((p - Vec3::new(10.0, 10.0, 16.0)).norm() < 1e-9);
    let Shape::Box(b) = s else { panic!("{s:?}") };
    assert!(b.iter().zip([0.01, 0.02, 0.03]).all(|(a, b)| (a - b).abs() < 1e-12), "{b:?}");
    // and one that is turned in space
    let turn = Place::turned(Vec3::new(1.0, 2.0, 3.0), Vec3::new(1.0, 1.0, 0.3), 37.0).unwrap();
    let turned = |m: Arc<Mesh>| Mesh { corners: m.corners.iter().map(|c| turn.point(*c)).collect(), ..(*m).clone() };
    let Some((_, Shape::Box(mut b))) = at(&turned(block([10.0, 20.0, 30.0], Vec3::ZERO))) else { panic!() };
    b.sort_by(f64::total_cmp);
    assert!(b.iter().zip([0.01, 0.02, 0.03]).all(|(a, b)| (a - b).abs() < 1e-8), "{b:?}");
    for m in [tube(4.0, 30.0, Vec3::ZERO, 48), Arc::new(turned(tube(4.0, 30.0, Vec3::ZERO, 48)))] { let Some((_, Shape::Cylinder { r, l })) = at(&m) else { panic!("{:?}", at(&m)) }; assert!((r - 0.004).abs() < 1e-8 && (l - 0.03).abs() < 1e-8, "{r} {l}"); }
    let Some((p, Shape::Ball { r })) = at(&ball(7.0, Vec3::new(1.0, 2.0, 3.0))) else { panic!() };
    assert!((r - 0.007).abs() < 1e-8 && (p - Vec3::new(1.0, 2.0, 3.0)).norm() < 1e-6);
    // a wedge is none of them, but something close lies around it, or its own skin does
    let mut w = (*block([10.0, 20.0, 30.0], Vec3::ZERO)).clone();
    w.corners[7].z = 5.0;
    assert!(at(&w).is_none());
    // whatever is around something leaves nothing outside
    for m in [w, turned(tube(5.0, 9.0, Vec3::ZERO, 7)), (*block([10.0, 10.5, 9.0], Vec3::ZERO)).clone()] {
        let h = crate::skin::hull(&m.corners).unwrap();
        let Some((p, s)) = crate::fit::around(&h) else { continue };
        for c in &m.corners { let q = p.inverse().point(*c) / MM; let out = match s { Shape::Box(b) => (q.x.abs() - b[0] / 2.0).max(q.y.abs() - b[1] / 2.0).max(q.z.abs() - b[2] / 2.0), Shape::Cylinder { r, l } => (q.x.hypot(q.y) - r).max(q.z.abs() - l / 2.0), Shape::Capsule { r, l } => (q - Vec3::new(0.0, 0.0, q.z.clamp(-l / 2.0, l / 2.0))).norm() - r, Shape::Ball { r } => q.norm() - r, _ => 0.0 }; assert!(out < 1e-9, "{s:?} {out}"); }
    }
}

/// A frame of two parts, with one thing for every kind of joint hanging on each other, some of them the wrong way round.
fn all() -> (Assembly, Vec<Skin>, Vec<(u32, Heavy)>) {
    let mut a = Assembly::new("Test bench");
    let (mut skins, mut weights) = (vec![], vec![]);
    let mut put = |a: &mut Assembly, name: &str, at: Place, m: Arc<Mesh>| {
        let id = a.insert(name, Comp { of: Of::Part(1), ..Comp::default() }, at);
        weights.push((id.number(), Heavy::of_triangles(crate::skin::corners(&m).map(|t| t.map(|p| p / MM)), 2700.0).unwrap()));
        skins.push(Skin { comp: id.number(), name: name.into(), color: [0.5, 0.5, 0.5, 1.0], mesh: m });
        id
    };
    let foot = put(&mut a, "Foot", Place::HOME, block([100.0, 100.0, 10.0], Vec3::ZERO));
    let post = put(&mut a, "Post", Place::shift(40.0, 40.0, 10.0), block([20.0, 20.0, 80.0], Vec3::ZERO));
    let mut last = post;
    let mut n = 0.0;
    let mut hang = |a: &mut Assembly, name: &str, kind: Way, back: bool| {
        n += 1.0;
        let turn = Place::turned(Vec3::ZERO, Vec3::new(1.0, n, 0.5), 20.0 * n).unwrap();
        let c = put(a, name, Place { at: Vec3::new(50.0 * n, 0.0, 100.0), ..turn }, block([30.0, 8.0, 12.0], Vec3::new(1.0, n, 0.0)));
        let (x, y) = (Connector::new(last, Vec3::new(10.0, 3.0 * n, 20.0), Vec3::new(0.1 * n, 1.0, 0.3), Vec3::X), Connector::new(c, Vec3::new(2.0, 1.0, n), Vec3::new(1.0, 0.2, 0.0), Vec3::Z));
        let ask = if back { kind.between(y, x) } else { kind.between(x, y) }.name(name).flip(n as u32 % 2 == 0).offset(3.0 * n).start(17.0 * n);
        a.mech.tie(ask).unwrap();
        last = c;
    };
    let kinds = [("Hinge", Way::Turning), ("Rail", Way::Sliding), ("Rod", Way::Cylinder), ("Table", Way::Flat), ("Head", Way::Ball), ("Screw", Way::Screw { pitch: 4.0 }), ("Pin", Way::Slot)];
    for back in [false, true] { for (name, k) in &kinds { hang(&mut a, &format!("{name}{}", if back { " back" } else { "" }), *k, back); } }
    let up = |c, z: f64| Connector::along(c, Vec3::new(0.0, 0.0, z), Vec3::Z);
    a.mech.tie(Way::Rigid.between(Connector::along(foot, Vec3::new(40.0, 40.0, 10.0), Vec3::Z), up(post, 0.0)).flip(false).start(0.0)).unwrap();
    assert!(a.mech.solve().ok);
    (a, skins, weights)
}

#[test]
fn every_kind_of_joint_moves_there_as_it_does_here() {
    let (mut a, skins, weights) = all();
    let mass: f64 = weights.iter().map(|w| w.1.mass).sum();
    let r0 = out(&a, &skins, &weights, &How::default()).unwrap();
    assert!((r0.mass() - mass).abs() < 1e-12);
    // foot and post are one link
    assert_eq!(r0.links.iter().filter(|l| !l.between).count(), 15);
    assert!(r0.link("Foot").is_some() && r0.link("Post").is_none(), "the heavier one gives its name");
    let vals: Vec<app_joint::Val> = a.mech.joints().iter().flat_map(|j| (0..j.values().len()).map(|k| j.id.val(k as u8))).collect();
    let mut s = 5u64;
    for _ in 0..20 {
        for v in &vals { s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); a.mech.go(*v, ((s >> 33) % 100) as f64 - 50.0).unwrap(); }
        a.poses = vec![a.pose("there")];
        let r = out(&a, &skins, &weights, &How::default()).unwrap();
        let mut q = r.zero();
        for (j, v) in &r.stances[0].at { q[*j] = v.clone(); }
        let at = r.places(&q);
        for c in a.mech.components() {
            let Some(l) = r.link(&c.name.replace(' ', "_")) else { continue };
            let w = a.mech.world(c.id);
            assert!((at[l].at * MM - w.at).norm() < 1e-7 && at[l].angle_to(&w) < 1e-6, "{}: {:?} {:?}", c.name, at[l].at * MM, w.at);
        }
        // and all three simulators say the same of it
        for (f, t) in [(Form::Urdf, urdf::write(&r, &|p| p.display().to_string()).0), (Form::Sdf, sdf::write(&r, &|p| p.display().to_string()).0), (Form::Mjcf, mjcf::write(&r, &|p| p.display().to_string()).0)] {
            let b = read_text(&t).unwrap_or_else(|e| panic!("{f:?}: {}", e.english()));
            assert!((b.mass() - mass).abs() < 0.01, "{f:?}");
        }
    }
}
#[test]
fn loops_and_gears_and_loose_things() {
    // a four-bar linkage, a gear on its crank, and a ball that lies about
    let mut a = Assembly::new("Four bars");
    let mut skins = vec![];
    let mut bar = |a: &mut Assembly, name: &str, at: Place, l: f64| { let id = a.insert(name, Comp { of: Of::Part(1), ..Comp::default() }, at); skins.push(Skin { comp: id.number(), name: name.into(), color: [1.0; 4], mesh: block([l, 5.0, 3.0], Vec3::ZERO) }); id };
    let base = bar(&mut a, "Base", Place::HOME, 100.0);
    let crank = bar(&mut a, "Crank", Place::turned(Vec3::ZERO, Vec3::Z, 90.0).unwrap(), 40.0);
    let rod = bar(&mut a, "Rod", Place::shift(0.0, 40.0, 0.0), 100.0);
    let arm = bar(&mut a, "Arm", Place { at: Vec3::new(100.0, 0.0, 0.0), ..Place::turned(Vec3::ZERO, Vec3::Z, 90.0).unwrap() }, 40.0);
    let gear = bar(&mut a, "Gear", Place::shift(-30.0, 0.0, 0.0), 10.0);
    let lost = bar(&mut a, "Lost", Place::shift(0.0, 0.0, 200.0), 10.0);
    a.runs.loose.push(lost.number());
    let at = |c, x: f64| Connector::along(c, Vec3::new(x, 0.0, 0.0), Vec3::Z);
    let j = |a: &mut Assembly, n: &str, x, y| a.mech.tie(Way::Turning.between(x, y).name(n).flip(false).start(0.0)).unwrap();
    let c = j(&mut a, "crank", at(base, 0.0), at(crank, 0.0));
    j(&mut a, "one", at(crank, 40.0), at(rod, 0.0));
    j(&mut a, "two", at(base, 100.0), at(arm, 0.0));
    j(&mut a, "three", at(rod, 100.0), at(arm, 40.0));
    let g = j(&mut a, "gear", at(base, -30.0), at(gear, 0.0));
    a.mech.link(c, g, -2.0, Some(180.0)).unwrap();
    assert!(a.mech.solve().ok);
    let r = out(&a, &skins, &[], &How::default()).unwrap();
    assert_eq!((r.links.len(), r.joints.len(), r.loops.len(), r.loose.len()), (6, 4, 1, 1), "{:?}", r.joints.iter().map(|j| &j.name).collect::<Vec<_>>());
    let (of, by, plus) = r.joints[r.joint("gear").unwrap()].follows.unwrap();
    assert_eq!((r.joints[of].name.as_str(), by), ("crank", -2.0));
    assert!((plus - std::f64::consts::PI).abs() < 1e-12);
    assert!(r.notes.iter().any(|n| n.contains("made of")), "nobody said of what: {:?}", r.notes);
    // both sides of the loop are in one place as it is drawn
    let mut q = r.zero();
    for (j, v) in &r.stances[0].at { q[*j] = v.clone(); }
    let w = r.places(&q);
    let l = &r.loops[0];
    assert!((l.at[0].then(&w[l.a]).at - l.at[1].then(&w[l.b]).at).norm() < 1e-9);
    // everything that turns by itself has a motor, and nothing else
    assert_eq!(r.motors.len(), 3);
    assert!(out(&a, &skins, &[], &How { motors: false, ..How::default() }).unwrap().motors.is_empty());
    let free = out(&a, &skins, &[], &How { free: true, ..How::default() }).unwrap();
    assert_eq!(free.loose.len(), 2);
    assert!(r.joints.iter().all(|j| j.kind == Kind::Turn));
}
#[test]
fn what_nobody_can_use_is_said() {
    assert!(out(&Assembly::new("Empty"), &[], &[], &How::default()).is_err());
    let mut a = Assembly::new("Only a group");
    a.insert("Group", Comp::default(), Place::HOME);
    assert!(out(&a, &[], &[], &How::default()).is_err());
}
#[test]
fn a_planetary_gear_turns_as_a_whole() {
    let build = |ring: bool| {
        let mut a = Assembly::new("Planets");
        let mut skins = vec![];
        let mut put = |a: &mut Assembly, name: &str, at: Place| { let id = a.insert(name, Comp { of: Of::Part(1), ..Comp::default() }, at); skins.push(Skin { comp: id.number(), name: name.into(), color: [1.0; 4], mesh: block([10.0, 5.0, 3.0], Vec3::ZERO) }); id };
        let base = put(&mut a, "Base", Place::HOME);
        let (sun, arm, planet) = (put(&mut a, "Sun", Place::HOME), put(&mut a, "Carrier", Place::HOME), put(&mut a, "Planet", Place::shift(20.0, 0.0, 0.0)));
        let at = |c, x: f64| Connector::along(c, Vec3::new(x, 0.0, 0.0), Vec3::Z);
        let j = |a: &mut Assembly, n: &str, x, y| a.mech.tie(Way::Turning.between(x, y).name(n).flip(false).start(0.0)).unwrap();
        let (s, c, p) = (j(&mut a, "sun", at(base, 0.0), at(sun, 0.0)), j(&mut a, "carrier", at(base, 0.0), at(arm, 0.0)), j(&mut a, "planet", at(arm, 20.0), at(planet, 0.0)));
        // 20 teeth in the middle and on the planet, 60 in the ring that stands still
        let mut tie = |from, by: f64, with: Vec<(app_joint::Val, f64)>| a.mech.couple(app_joint::Couple { from, to: p.val(0), ratio: by, offset: Some(0.0), how: Default::default(), with, name: String::new() }).unwrap();
        tie(s.val(0), -1.0, vec![(c.val(0), 1.0)]);
        if ring { tie(c.val(0), -3.0, vec![]); }
        (a, skins)
    };
    let (a, skins) = build(true);
    let r = out(&a, &skins, &[], &How::default()).unwrap();
    let of = |n: &str| r.joints[r.joint(n).unwrap()].follows;
    let sun = r.joint("sun").unwrap();
    let near = |f: Option<(usize, f64, f64)>, by: f64| f.is_some_and(|f| f.0 == sun && (f.1 - by).abs() < 1e-12 && f.2.abs() < 1e-12);
    assert!(near(of("carrier"), 0.25) && near(of("planet"), -0.75) && of("sun").is_none(), "{:?} {:?} {:?}", of("sun"), of("carrier"), of("planet"));
    assert_eq!((r.motors.len(), r.ties.len()), (1, 0));
    // without the ring two turn as they like, and the planet goes by both
    let (a, skins) = build(false);
    let r = out(&a, &skins, &[], &How::default()).unwrap();
    assert_eq!((r.motors.len(), r.ties.len()), (2, 1));
    let (t, notes) = crate::mjcf::write(&r, &|p| p.to_string_lossy().into_owned());
    assert!(!notes.iter().any(|n| n.contains("together")), "{notes:?}");
    let b = crate::read_text(&t).unwrap();
    let mut q = b.zero();
    q[b.joint("sun").unwrap()][0] = 0.5;
    q[b.joint("carrier").unwrap()][0] = 0.2;
    b.along(&mut q);
    assert!((q[b.joint("planet").unwrap()][0] + 0.3).abs() < 1e-12, "{t}");
    assert!(crate::urdf::write(&r, &|p| p.to_string_lossy().into_owned()).1.iter().any(|n| n.contains("planet is moved by")));
}
