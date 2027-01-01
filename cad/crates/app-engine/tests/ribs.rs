//! Ribs that grow from a line until the part stops them. The volumes are known.
use app_doc::Part;
use app_doc::steps::*;
use app_engine::{Built, Engine, Is, Order};
use app_sketch::{Point2, Sketch as Paper};
use kern_occt::Occt;
use kern_script::Kernel;
use std::f64::consts::PI;

mod common;

fn built(p: &Part) -> (Engine, Built) { let e = Engine::default(); let b = e.build(p, &Order::default()).unwrap(); (e, b) }
#[track_caller]
fn fine(p: &Part) -> Built {
    let (e, b) = built(p);
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{} ({:?})", s.name, s.does); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    let s = common::said(&e, p, &b);
    if std::env::var_os("SCRIPTS").is_some() { println!("{}", s.text()); }
    b
}
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 2e-6 * b.abs().max(1.0), "{a} instead of {b}"); }
fn p(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
fn row(s: &mut Paper, l: &[(f64, f64)]) { let mut last = None; for w in l.windows(2) { let a = last.map_or_else(|| p(w[0].0, w[0].1).into(), app_sketch::Place::from); let e = s.line(a, p(w[1].0, w[1].1)).unwrap(); last = s.entity(e).and_then(|e| e.ends()).map(|e| e[1]); } }

fn sketch(q: &mut Part, on: On, f: impl FnOnce(&mut Paper)) -> u32 { let mut s = Paper::new(); f(&mut s); q.add(Does::Sketch(Sketch { on, draw: Drawing(s), ..Default::default() })) }
fn block(q: &mut Part, x: f64, y: f64, w: f64, l: f64, h: f64) { q.add(Does::Simple(Simple { w: w.into(), l: l.into(), h: h.into(), x: x.into(), y: y.into(), ..Default::default() })); }
/// A floor and a wall, 4 thick. Their inner corner runs along x = -26, z = 4.
fn bracket() -> Part { let mut q = Part::new("t"); block(&mut q, 0.0, 0.0, 60.0, 40.0, 4.0); block(&mut q, -28.0, 0.0, 4.0, 40.0, 40.0); q }
/// An open box with a room of 56 by 36 that begins at z = 3, and a plane at z = 15.
fn tray() -> (Part, u32) {
    let mut q = Part::new("t");
    block(&mut q, 0.0, 0.0, 60.0, 40.0, 3.0);
    let s = sketch(&mut q, On::Top, |s| row(s, &[(-30., -20.), (30., -20.), (30., 20.), (-30., 20.), (-30., -20.)]));
    q.add(Does::Extrude(Extrude { of: s, thin: Some(2.0.into()), stands: Stands::In, h: 20.0.into(), ..Default::default() }));
    let p = q.add(Does::Plane(Plane { from: On::Top, d: 15.0.into(), ..Default::default() }));
    (q, p)
}
/// What a rib adds.
#[track_caller]
fn adds(mut q: Part, e: Rib) -> f64 { let was = volume(&fine(&q)); q.add(Does::Rib(e)); let b = fine(&q); assert_eq!(b.bodies.len(), 1); volume(&b) - was }
fn why(mut q: Part, e: Rib) -> (String, Part) { q.add(Does::Rib(e)); let (_, b) = built(&q); let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!("it works") }; let mut r = q.clone(); f.fixes[0].apply(&mut r).unwrap(); (f.why.english().to_string(), r) }

#[test]
fn a_slant_in_a_corner() {
    // drawn too short on both ends; it runs on to the wall and to the floor
    let part = || { let mut q = bracket(); let of = sketch(&mut q, On::Front, |s| row(s, &[(-20., 28.), (0., 8.)])); (q, of) };
    let (q, of) = part();
    let rib = Rib { of, t: 3.0.into(), flip: true, ..Default::default() };
    near(adds(q, rib.clone()), 450.0 * 3.0);
    for stands in [Stands::In, Stands::Out] { near(adds(part().0, Rib { stands, ..rib.clone() }), 450.0 * 3.0); }
    // thinnest at the line, 5 degrees on each side
    let (c, h, k) = (30.0 * 2f64.sqrt(), 15.0 * 2f64.sqrt(), 5f64.to_radians().tan());
    near(adds(part().0, Rib { taper: 5.0.into(), ..rib.clone() }), 450.0 * 3.0 + 2.0 * k * c * h * h / 6.0);
    // to the other side there is only air, and the way out of it works
    let (w, r) = why(part().0, Rib { flip: false, ..rib });
    assert!(w.contains("no hold"), "{w}");
    fine(&r);
}

#[test]
fn a_bent_line_and_an_arc() {
    let mut q = bracket();
    let of = sketch(&mut q, On::Front, |s| row(s, &[(-10., 24.), (-10., 14.), (4., 14.), (4., 10.)]));
    // up from the bend it never meets the wall
    assert!(why(q, Rib { of, flip: true, ..Default::default() }).0.contains("no hold"));
    let mut q = bracket();
    let of = sketch(&mut q, On::Front, |s| row(s, &[(-20., 24.), (-10., 24.), (-10., 14.), (4., 14.), (4., 10.)]));
    near(adds(q, Rib { of, flip: true, ..Default::default() }), (16.0 * 20.0 + 14.0 * 10.0) * 2.0);
    let mut q = bracket();
    let of = sketch(&mut q, On::Front, |s| { s.arc(p(4., 34.), p(-26., 34.), p(4., 4.)).unwrap(); });
    near(adds(q, Rib { of, flip: true, ..Default::default() }), (900.0 - 225.0 * PI) * 2.0);
}

#[test]
fn a_grid_in_a_box() {
    let cross = |s: &mut Paper| { s.line(p(-10., 0.), p(10., 0.)).unwrap(); s.line(p(0., -5.), p(0., 5.)).unwrap(); };
    let (mut q, at) = tray();
    let of = sketch(&mut q, On::Plane(at), cross);
    let rib = Rib { of, grows: Grows::Down, ..Default::default() };
    near(adds(q.clone(), rib.clone()), (56.0 + 36.0 - 2.0) * 2.0 * 12.0);
    // branching lines have no side
    let (mut star, at) = tray();
    let of2 = sketch(&mut star, On::Plane(at), |s| { let c = s.add_point(p(0., 0.)).unwrap(); for q in [p(10., 0.), p(-10., 5.), p(-10., -5.)] { s.line(c, q).unwrap(); } });
    let (w, r) = why(star, Rib { of: of2, grows: Grows::Along, ..Default::default() });
    assert!(w.contains("branch"), "{w}");
    fine(&r);
    // only one of the two
    let one = q.step(of).unwrap().sketch().unwrap().entities()[0].id.number();
    near(adds(q.clone(), Rib { lines: vec![one], ..rib.clone() }), 56.0 * 2.0 * 12.0);
    // up there is nothing
    assert!(why(q, Rib { flip: true, ..rib }).0.contains("no hold"));
}

#[test]
fn it_stays_in_its_own_room() {
    let (mut q, at) = tray();
    block(&mut q, 0.0, 0.0, 2.0, 38.0, 20.0);
    let of = sketch(&mut q, On::Plane(at), |s| { s.line(p(-20., 0.), p(-10., 0.)).unwrap(); });
    near(adds(q.clone(), Rib { of, grows: Grows::Down, ..Default::default() }), 27.0 * 2.0 * 12.0);
    // with draft it gets wider towards the floor
    let k = 2f64.to_radians().tan();
    near(adds(q, Rib { of, grows: Grows::Down, taper: 2.0.into(), ..Default::default() }), 27.0 * (2.0 * 12.0 + k * 144.0));
}

#[test]
fn between_round_walls() {
    let mut q = Part::new("t");
    let of = sketch(&mut q, On::Top, |s| { s.circle(p(0., 0.), 12.0).unwrap(); });
    q.add(Does::Extrude(Extrude { of, h: 3.0.into(), ..Default::default() }));
    q.add(Does::Extrude(Extrude { of, thin: Some(2.0.into()), stands: Stands::In, h: 20.0.into(), ..Default::default() }));
    let at = q.add(Does::Plane(Plane { from: On::Top, d: 13.0.into(), ..Default::default() }));
    let of = sketch(&mut q, On::Plane(at), |s| { s.line(p(-2., 0.), p(3., 0.)).unwrap(); });
    let strip = 2.0 * (99f64.sqrt() + 100.0 * 0.1f64.asin());
    near(adds(q, Rib { of, grows: Grows::Down, ..Default::default() }), strip * 10.0);
}
