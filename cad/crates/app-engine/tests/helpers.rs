//! Axes, points and flat places that go by something of the part, and what stands on them.
use app_doc::names::{Edge, Face, Side};
use app_doc::steps::*;
use app_doc::Part;
use app_engine::{Built, Engine, Fault, Is, Order, pick_edge};
use app_sketch::Sketch as Paper;
use kern_math::{Frame, Vec3};
use kern_occt::Occt;
use kern_script::Kernel;
use std::f64::consts::PI;

mod common;

fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
fn build(p: &Part) -> Built { Engine::default().build(p, &Order::default()).unwrap() }
#[track_caller]
fn fine(p: &Part) -> Built {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    for d in &b.steps { assert_eq!(d.is, Is::Fine, "{:?}", p.step(d.id).unwrap().does); assert!(d.remarks.is_empty(), "{:?}", d.remarks); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    common::said(&e, p, &b);
    b
}
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn fault(b: &Built, id: u32) -> Fault { match &b.step(id).unwrap().is { Is::Fails(f) => f.clone(), o => panic!("{o:?}") } }
#[track_caller]
fn near(a: f64, b: f64, off: f64) { assert!((a - b).abs() <= off, "{a} instead of {b}"); }
#[track_caller]
fn same(a: Vec3, b: Vec3) { assert!(a.dist(b) < 1e-7, "{a:?} instead of {b:?}"); }
fn face(b: &Built, step: u32, side: impl Fn(Side) -> bool) -> Face { *b.bodies.iter().flat_map(|s| s.faces.iter()).find(|f| f.step == step && side(f.side)).expect("no such face") }
fn round(b: &Built, step: u32) -> Face { face(b, step, |s| !matches!(s, Side::Start(_) | Side::End(_))) }
/// The edge whose middle is nearest to a place.
#[track_caller]
fn edge(b: &Built, at: Vec3) -> Edge {
    let (s, i, d) = b.bodies.iter().flat_map(|s| s.body.edges().unwrap().iter().enumerate().map(move |(i, e)| (s, i, e.mid.dist(at)))).min_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
    assert!(d < 1e-6, "no edge at {at:?}, the next one is {d} away");
    let Some(Pick::Edge(e)) = pick_edge(s, i) else { panic!() };
    e
}
fn brick(p: &mut Part, w: f64, l: f64, h: f64) -> u32 { p.add(Does::Simple(Simple { w: w.into(), l: l.into(), h: h.into(), ..Default::default() })) }
fn rod(p: &mut Part, on: On, d: f64, h: f64) -> u32 { p.add(Does::Simple(Simple { on, shape: Outline::Circle, d: d.into(), h: h.into(), ..Default::default() })) }
fn point(p: &mut Part, x: f64, y: f64, z: f64) -> Spot3 { Spot3::Step(p.add(Does::Point(Point { x: x.into(), y: y.into(), z: z.into(), ..Default::default() }))) }
fn plane(p: &mut Part, q: Plane) -> u32 { p.add(Does::Plane(q)) }
fn flat(b: &Built, id: u32) -> Frame { b.planes[&id] }

#[test]
fn points_of_all_sorts() {
    let mut p = Part::new("t");
    let a = brick(&mut p, 40.0, 20.0, 10.0);
    let b = build(&p);
    let e = edge(&b, v(20.0, 0.0, 10.0));
    let mut ids = vec![];
    for at in [Spot3::Start(e.clone()), Spot3::End(e.clone()), Spot3::Middle(e.clone()), Spot3::Face(face(&b, a, |s| matches!(s, Side::End(_))))] { ids.push(p.add(Does::Point(Point { at: vec![at], z: 5.0.into(), ..Default::default() }))); }
    let between = p.add(Does::Point(Point { how: Mark::Between, at: vec![Spot3::Step(ids[0]), Spot3::Zero], ..Default::default() }));
    let b = fine(&p);
    let mut ends = [b.dots[&ids[0]], b.dots[&ids[1]]];
    ends.sort_by(|a, b| a.y.total_cmp(&b.y));
    same(ends[0], v(20.0, -10.0, 15.0));
    same(ends[1], v(20.0, 10.0, 15.0));
    same(b.dots[&ids[2]], v(20.0, 0.0, 15.0));
    same(b.dots[&ids[3]], v(0.0, 0.0, 15.0));
    same(b.dots[&between], b.dots[&ids[0]] * 0.5);
    // where an axis goes through a flat place, and where it never does
    let t = p.add(Does::Axle(Axle { how: Rod::Two, at: vec![Spot3::Zero, Spot3::Step(ids[2])], ..Default::default() }));
    let q = p.add(Does::Point(Point { how: Mark::Cross, of: Some(Axis::Step(t)), on: Some(On::Face(face(&b, a, |s| matches!(s, Side::End(_))))), ..Default::default() }));
    same(fine(&p).dots[&q], v(20.0 * 10.0 / 15.0, 0.0, 10.0));
    if let Does::Point(q) = &mut p.step_mut(q).unwrap().does { q.of = Some(Axis::X); }
    assert_eq!(fault(&build(&p), q).why, "The line runs along this plane, so it never goes through it");
}

#[test]
fn axes_of_all_sorts() {
    let mut p = Part::new("t");
    let a = brick(&mut p, 40.0, 20.0, 10.0);
    let c = rod(&mut p, On::Top, 6.0, 30.0);
    let b = build(&p);
    let along = p.add(Does::Axle(Axle { of: Some(Axis::Edge(edge(&b, v(20.0, 0.0, 10.0)))), ..Default::default() }));
    let middle = p.add(Does::Axle(Axle { of: Some(Axis::Face(round(&b, c))), ..Default::default() }));
    let cross = p.add(Does::Axle(Axle { how: Rod::Cross, a: Some(On::Face(face(&b, a, |s| matches!(s, Side::End(_))))), b: Some(On::Right), ..Default::default() }));
    let at = point(&mut p, 7.0, 8.0, 9.0);
    let square = p.add(Does::Axle(Axle { how: Rod::Square, at: vec![at.clone()], a: Some(On::Front), ..Default::default() }));
    let b = fine(&p);
    let axis = |id: u32| b.axles[&id];
    let on = |id: u32, q: Vec3, d: Vec3| { let (o, k) = axis(id); same(d * k.dot(d).signum(), k); near((q - o).cross(k).norm(), 0.0, 1e-7); };
    on(along, v(20.0, 0.0, 10.0), Vec3::Y);
    on(middle, Vec3::ZERO, Vec3::Z);
    on(cross, v(0.0, 0.0, 10.0), Vec3::Y);
    on(square, v(7.0, 8.0, 9.0), Vec3::Y);
    // two that are parallel, two points at one place, nothing picked yet
    for (q, why) in [
        (Axle { how: Rod::Cross, a: Some(On::Top), b: Some(On::Face(face(&b, a, |s| matches!(s, Side::End(_))))), ..Default::default() }, "These two are parallel, so they never meet"),
        (Axle { how: Rod::Two, at: vec![at.clone(), at], ..Default::default() }, "Both points are at the same place. Pick another one"),
        (Axle { how: Rod::Two, at: vec![Spot3::Zero], ..Default::default() }, "Pick one more point"),
        (Axle::default(), "Pick something round, an edge or a line first"),
    ] { let mut p = p.clone(); let id = p.add(Does::Axle(q)); assert_eq!(fault(&build(&p), id).why, why); }
}

#[test]
fn a_part_turned_around_an_axis_of_its_own() {
    let mut p = Part::new("t");
    let (a, b) = (point(&mut p, 30.0, 0.0, 0.0), point(&mut p, 30.0, 0.0, 10.0));
    let x = p.add(Does::Axle(Axle { how: Rod::Two, at: vec![a, b], ..Default::default() }));
    let mut s = Paper::new();
    s.circle([20.0, 0.0], 2.0).unwrap();
    let k = p.add(Does::Sketch(Sketch { on: On::Front, draw: Drawing(s), ..Default::default() }));
    p.add(Does::Revolve(Revolve { of: k, axis: Axis::Step(x), ..Default::default() }));
    near(volume(&fine(&p)), PI * 4.0 * 2.0 * PI * 10.0, 1e-4);
    // the point moves, and the ring with it
    for s in p.steps.clone() { if let Does::Point(q) = &mut p.step_mut(s.id).unwrap().does { q.x = 35.0.into(); } }
    near(volume(&fine(&p)), PI * 4.0 * 2.0 * PI * 15.0, 1e-4);
}

#[test]
fn through_three_points() {
    let mut p = Part::new("t");
    brick(&mut p, 40.0, 20.0, 10.0);
    let b = build(&p);
    let mid = |q: Vec3| Spot3::Middle(edge(&b, q));
    let id = plane(&mut p, Plane { how: Lies::Three, at: vec![mid(v(20.0, 0.0, 10.0)), mid(v(0.0, 10.0, 10.0)), mid(v(20.0, 10.0, 5.0))], ..Default::default() });
    let b = fine(&p);
    let f = flat(&b, id);
    for q in [v(20.0, 0.0, 10.0), v(0.0, 10.0, 10.0), v(20.0, 10.0, 5.0)] { near(f.to_local(q).z, 0.0, 1e-9); }
    assert!(f.z().z > 0.0);
    same(f.origin(), v(20.0, 0.0, 10.0));
    // a pull on it stands square to it
    rod(&mut p, On::Plane(id), 4.0, 5.0);
    near(volume(&fine(&p)) - 8000.0, PI * 4.0 * 5.0, 2.0 * PI * 4.0);
    if let Does::Plane(q) = &mut p.step_mut(id).unwrap().does { q.flip = true; }
    assert!(flat(&build(&p), id).z().z < 0.0);
    let (a, b, c) = (point(&mut p, 0.0, 0.0, 0.0), point(&mut p, 10.0, 0.0, 0.0), point(&mut p, 25.0, 0.0, 0.0));
    let q = plane(&mut p, Plane { how: Lies::Three, at: vec![a.clone(), b, c], ..Default::default() });
    assert_eq!(fault(&build(&p), q).why, "Its three points are in one line, and many planes go through that. Pick another point");
    if let Does::Plane(q) = &mut p.step_mut(q).unwrap().does { q.at[1] = Spot3::Zero; }
    assert_eq!(fault(&build(&p), q).why, "Two of its points are at the same place. Pick others");
    if let Does::Plane(q) = &mut p.step_mut(q).unwrap().does { q.at.truncate(1); }
    assert_eq!(fault(&build(&p), q).why, "Pick 2 points");
}

#[test]
fn touching_round_faces() {
    let mut p = Part::new("t");
    let c = rod(&mut p, On::Front, 20.0, 50.0);
    if let Does::Simple(q) = &mut p.step_mut(c).unwrap().does { q.to = To::Both; }
    let b = build(&p);
    let f = round(&b, c);
    let touch = |from: On, angle: f64, flip: bool| Plane { how: Lies::Touch, from, angle: angle.into(), touch: Some(f), flip, ..Default::default() };
    let id = plane(&mut p, touch(On::Top, 0.0, false));
    let under = plane(&mut p, touch(On::Top, 0.0, true));
    let beside = plane(&mut p, touch(On::Right, 0.0, false));
    let turned = plane(&mut p, touch(On::Top, 30.0, false));
    let b = fine(&p);
    let q = |id| { let f = flat(&b, id); (f.z(), f.origin().dot(f.z())) };
    same(q(id).0, Vec3::Z); near(q(id).1, 10.0, 1e-9);
    same(q(under).0, -Vec3::Z); near(q(under).1, 10.0, 1e-9);
    same(q(beside).0, Vec3::X); near(q(beside).1, 10.0, 1e-9);
    near(q(turned).0.dot(Vec3::Z), 30f64.to_radians().cos(), 1e-12); near(q(turned).1, 10.0, 1e-9);
    // a flat boss on a shaft: that is what it is for. The hole goes right through the middle
    p.add(Does::Hole(Hole { on: On::Plane(turned), spots: vec![Spot { x: 0.0.into(), y: 0.0.into() }], fit: Fit::Plain, head: Head::None, d: 6.0.into(), ..Default::default() }));
    let got = PI * 100.0 * 50.0 - volume(&fine(&p));
    // two round bars crossing square, by the usual series of that volume
    let (r, k) = (3.0f64, 10.0f64);
    let n = 20000;
    let want: f64 = (0..n).map(|i| { let x = r * ((i as f64 + 0.5) / n as f64 * 2.0 - 1.0); 4.0 * (r * r - x * x).sqrt() * (k * k - x * x).sqrt() * 2.0 * r / n as f64 }).sum();
    near(got, want, want * 2e-3);
}

#[test]
fn touching_cones_balls_and_rings() {
    let mut p = Part::new("t");
    let c = p.add(Does::Solid(Solid { shape: Round3::Cone, d: 40.0.into(), d2: 20.0.into(), h: 30.0.into(), ..Default::default() }));
    let b = build(&p);
    let id = plane(&mut p, Plane { how: Lies::Touch, from: On::Right, touch: Some(round(&b, c)), ..Default::default() });
    let b = fine(&p);
    let f = flat(&b, id);
    // it runs along the whole side
    for q in [v(20.0, 0.0, 0.0), v(10.0, 0.0, 30.0)] { near(f.to_local(q).z, 0.0, 1e-6); }
    assert!(f.z().x > 0.0 && f.z().z > 0.0);
    for (shape, d, d2, from, level) in [(Round3::Ball, 30.0, 0.0, On::Top, 15.0), (Round3::Ball, 30.0, 0.0, On::Right, 15.0), (Round3::Ring, 40.0, 8.0, On::Top, 4.0), (Round3::Ring, 40.0, 8.0, On::Right, 24.0)] {
        let mut p = Part::new("t");
        let c = p.add(Does::Solid(Solid { shape: shape.clone(), d: d.into(), d2: d2.into(), ..Default::default() }));
        let b = build(&p);
        let m = Occt.mass(&b.bodies[0].body).unwrap().center;
        let id = plane(&mut p, Plane { how: Lies::Touch, from, touch: Some(round(&b, c)), ..Default::default() });
        let f = flat(&fine(&p), id);
        near(f.to_local(m).z, -level, 1e-6);
    }
    // nothing round about it
    let mut p = Part::new("t");
    let a = brick(&mut p, 40.0, 20.0, 10.0);
    let top = face(&build(&p), a, |s| matches!(s, Side::End(_)));
    let q = plane(&mut p, Plane { how: Lies::Touch, touch: Some(top), ..Default::default() });
    assert_eq!(fault(&build(&p), q).why, "A plane can touch a cylinder, a cone, a sphere or a torus, and this face is none of them");
}

#[test]
fn halfway_and_square() {
    let mut p = Part::new("t");
    let a = brick(&mut p, 40.0, 20.0, 10.0);
    let b = build(&p);
    let (top, bottom) = (On::Face(face(&b, a, |s| matches!(s, Side::End(_)))), On::Face(face(&b, a, |s| matches!(s, Side::Start(_)))));
    let id = plane(&mut p, Plane { how: Lies::Midway, from: top.clone(), to: Some(bottom), ..Default::default() });
    near(flat(&fine(&p), id).origin().z, 5.0, 1e-9);
    // of two that meet: the half of their angle, both ways
    let id = plane(&mut p, Plane { how: Lies::Midway, from: On::Top, to: Some(On::Right), ..Default::default() });
    let one = flat(&fine(&p), id).z();
    if let Does::Plane(q) = &mut p.step_mut(id).unwrap().does { q.flip = true; }
    let two = flat(&fine(&p), id).z();
    near(one.dot(two), 0.0, 1e-12);
    near(one.x.abs(), 0.5f64.sqrt(), 1e-12);
    let q = plane(&mut p, Plane { how: Lies::Midway, from: top.clone(), to: Some(top), ..Default::default() });
    assert_eq!(fault(&build(&p), q).why, "Both are the same plane, so there is nothing between them");
    // square to a round edge at its end, to a straight one in its middle
    let mut p = Part::new("t");
    let mut s = Paper::new();
    s.arc([0.0, 0.0], [20.0, 0.0], [0.0, 20.0]).unwrap();
    s.line([0.0, 0.0], [20.0, 0.0]).unwrap();
    s.line([0.0, 0.0], [0.0, 20.0]).unwrap();
    let k = p.add(Does::Sketch(Sketch { draw: Drawing(s), ..Default::default() }));
    p.add(Does::Extrude(Extrude { of: k, h: 5.0.into(), ..Default::default() }));
    let b = build(&p);
    let r = 20.0 * 0.5f64.sqrt();
    let bow = edge(&b, v(r, r, 5.0));
    let id = plane(&mut p, Plane { how: Lies::Square, about: Axis::Edge(bow.clone()), at: vec![Spot3::Start(bow.clone())], ..Default::default() });
    let half = plane(&mut p, Plane { how: Lies::Square, about: Axis::Edge(bow.clone()), at: vec![Spot3::Middle(bow)], ..Default::default() });
    let b = fine(&p);
    let f = flat(&b, id);
    assert!(f.origin().dist(v(20.0, 0.0, 5.0)) < 1e-7 && f.z().y.abs() > 1.0 - 1e-9 || f.origin().dist(v(0.0, 20.0, 5.0)) < 1e-7 && f.z().x.abs() > 1.0 - 1e-9, "{f:?}");
    let f = flat(&b, half);
    same(f.origin(), v(r, r, 5.0));
    near(f.z().dot(v(1.0, 1.0, 0.0)), 0.0, 1e-9);
}
