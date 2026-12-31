//! Thin walls along lines, open or closed, and pulls that begin away from their sketch. The volumes are known; each part is also written as a
//! script and read back.
use app_doc::Part;
use app_doc::steps::*;
use app_engine::{Built, Engine, Fault, Is, Order};
use app_sketch::{ConKind, Entity, Point2, Sketch as Paper};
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
fn drawn(on: On, f: impl FnOnce(&mut Paper)) -> Part { let mut s = Paper::new(); f(&mut s); let mut q = Part::new("t"); q.add(Does::Sketch(Sketch { on, draw: Drawing(s), ..Default::default() })); q }
fn row(s: &mut Paper, l: &[(f64, f64)]) { let mut last = None; for w in l.windows(2) { let a = last.map_or_else(|| p(w[0].0, w[0].1).into(), app_sketch::Place::from); let e = s.line(a, p(w[1].0, w[1].1)).unwrap(); last = s.entity(e).and_then(|e| e.ends()).map(|e| e[1]); } }
/// The volume of one wall made from this drawing.
#[track_caller]
fn wall(mut q: Part, e: Extrude) -> f64 { q.add(Does::Extrude(Extrude { of: 1, ..e })); volume(&fine(&q)) }
fn thin(t: f64, stands: Stands) -> Extrude { Extrude { thin: Some(t.into()), stands, ..Default::default() } }

#[test]
fn along_open_lines() {
    let bent = || drawn(On::Top, |s| row(s, &[(0., 0.), (30., 0.), (30., 20.)]));
    near(wall(bent(), thin(2.0, Stands::Middle)), 1000.0);
    // to the left of the way the first line was drawn is the inside of the corner
    near(wall(bent(), thin(2.0, Stands::In)), (100.0 - 4.0) * 10.0);
    near(wall(bent(), thin(2.0, Stands::Out)), (100.0 + 4.0) * 10.0);
    for on in [On::Front, On::Right] { near(wall(drawn(on, |s| row(s, &[(0., 0.), (30., 0.), (30., 20.)])), thin(2.0, Stands::Middle)), 1000.0); }
    // lines that branch and cross
    near(wall(drawn(On::Top, |s| { s.line(p(-10., 0.), p(10., 0.)).unwrap(); s.line(p(0., -10.), p(0., 10.)).unwrap(); }), thin(2.0, Stands::Middle)), 760.0);
}

#[test]
fn along_closed_lines_and_curves() {
    let ring = || drawn(On::Top, |s| { s.circle(p(3., 4.), 10.0).unwrap(); });
    near(wall(ring(), thin(1.0, Stands::Out)), PI * 21.0 * 10.0);
    near(wall(ring(), thin(1.0, Stands::In)), PI * 19.0 * 10.0);
    // thicker than the circle: solid
    near(wall(ring(), thin(12.0, Stands::In)), PI * 1000.0);
    let wave = || drawn(On::Top, |s| { s.spline(&[p(0., 0.), p(10., 8.), p(25., -3.), p(40., 5.)].map(app_sketch::Place::At), false).unwrap(); });
    let q = wave();
    let long = { let s = q.steps[0].sketch().unwrap(); s.piece(s.entities()[0].id).unwrap().length() };
    near(wall(q, thin(1.0, Stands::Middle)), long * 10.0);
    // tilted walls get thinner on both sides
    let k = 10.0 * 2f64.to_radians().tan();
    let a = |z: f64| (30.0 - 2.0 * k * z) * (2.0 - 2.0 * k * z);
    near(wall(drawn(On::Top, |s| row(s, &[(0., 0.), (30., 0.)])), Extrude { taper: 2.0.into(), ..thin(2.0, Stands::Middle) }), (a(0.0) + 4.0 * a(0.5) + a(1.0)) * 10.0 / 6.0);
    // only the picked lines
    let q = drawn(On::Top, |s| row(s, &[(0., 0.), (30., 0.), (30., 20.), (0., 20.)]));
    let first = q.steps[0].sketch().unwrap().entities().iter().find(|e| matches!(e.what, Entity::Line { .. })).unwrap().id.number();
    near(wall(q, Extrude { lines: vec![first], ..thin(1.0, Stands::Middle) }), 300.0);
}

#[test]
fn turned_around() {
    // a cup from an open line: a floor and a wall
    let mut q = drawn(On::Front, |s| row(s, &[(0., 0.), (10., 0.), (10., 20.)]));
    q.add(Does::Revolve(Revolve { of: 1, axis: Axis::Line((1, app_sketch::EntityId::Y.number())), thin: Some(1.0.into()), stands: Stands::In, ..Default::default() }));
    near(volume(&fine(&q)), PI * (100.0 * 20.0 - 81.0 * 19.0));
}

#[test]
fn begins_away_from_its_sketch() {
    let block = || drawn(On::Top, |s| { s.rect(p(0., 0.), [20.0, 10.0]).unwrap(); });
    for (to, long) in [(To::Far, 5.0), (To::Both, 5.0), (To::Two(3.0.into()), 8.0)] {
        for flip in [false, true] {
            let mut q = block();
            q.add(Does::Extrude(Extrude { of: 1, h: 5.0.into(), start: 7.0.into(), to: to.clone(), flip, ..Default::default() }));
            let b = fine(&q);
            near(volume(&b), 200.0 * long);
            let mid = match to { To::Far => 9.5, To::Both => 7.0, _ => 8.0 };
            near(Occt.mass(&b.bodies[0].body).unwrap().center.z, if flip { -mid } else { mid });
        }
    }
    // with a draft the size counts where it begins
    let mut q = block();
    q.add(Does::Extrude(Extrude { of: 1, h: 5.0.into(), start: 7.0.into(), taper: 10.0.into(), ..Default::default() }));
    let k = 5.0 * 10f64.to_radians().tan();
    near(volume(&fine(&q)), { let a = |z: f64| (20.0 - 2.0 * k * z) * (10.0 - 2.0 * k * z); (a(0.0) + 4.0 * a(0.5) + a(1.0)) * 5.0 / 6.0 });
    // a cut that leaves a skin above it, and one that begins behind everything
    let mut q = block();
    q.add(Does::Extrude(Extrude { of: 1, ..Default::default() }));
    let mut s = Paper::new();
    s.circle(p(5., 5.), 2.0).unwrap();
    q.add(Does::Sketch(Sketch { draw: Drawing(s), ..Default::default() }));
    q.add(Does::Extrude(Extrude { of: 3, to: To::Through, start: 4.0.into(), flip: true, result: Blend::Cut, ..Default::default() }));
    near(volume(&fine(&q)), 2000.0 - PI * 4.0 * 6.0);
    if let Does::Extrude(e) = &mut q.step_mut(4).unwrap().does { e.start = 40.0.into(); }
    assert_eq!(why(&q).why, "It begins behind the part");
}

fn why(p: &Part) -> Fault { built(p).1.steps.into_iter().find_map(|d| if let Is::Fails(f) = d.is { Some(f) } else { None }).expect("it works") }

#[test]
fn what_cannot_be_says_why_and_mends_itself() {
    let mut q = drawn(On::Top, |s| { let a = s.line(p(0., 0.), p(10., 0.)).unwrap(); let o = s.entity(a).unwrap().ends().unwrap()[0]; s.line(o, p(-5., 8.)).unwrap(); s.line(o, p(-5., -8.)).unwrap(); });
    q.add(Does::Extrude(Extrude { of: 1, ..thin(1.0, Stands::Out) }));
    let f = why(&q);
    assert_eq!(f.why, "Where lines branch there is no inside and no outside");
    f.fixes[0].apply(&mut q).unwrap();
    fine(&q);
    // a wall follows the lines when these change
    let mut q = drawn(On::Top, |s| { let e = s.line(p(0., 0.), p(10., 0.)).unwrap(); s.add(ConKind::Len(e).value(10.0)).unwrap(); });
    q.add(Does::Extrude(Extrude { of: 1, ..thin(1.0, Stands::Middle) }));
    near(volume(&fine(&q)), 100.0);
    let s = q.step_mut(1).unwrap().sketch_mut().unwrap();
    let c = s.constraints().iter().find(|c| c.kind.is_size()).unwrap().id;
    s.set(c, 25.0).unwrap();
    near(volume(&fine(&q)), 250.0);
}
