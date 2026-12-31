//! Where a sketch cuts through the part: the lines it leaves there, and that they go along.
use app_doc::steps::*;
use app_doc::{At, Key, Part};
use app_engine::ties::{Cuts, take};
use app_engine::{Built, Engine, Is, Order};
use app_sketch::{Entity, EntityId, Sketch as Paper};
use kern_math::Frame;
use kern_occt::Occt;
use kern_script::Kernel;
use kern_script::kernel::{Cancel, Ctx};
use std::f64::consts::PI;

mod common;

fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
#[track_caller]
fn near(a: f64, b: f64, off: f64) { assert!((a - b).abs() < off, "{a} instead of {b}"); }
#[track_caller]
fn fine(b: &Built) { assert!(b.steps.iter().all(|d| d.is == Is::Fine && d.remarks.is_empty()), "{:?}", b.steps.iter().map(|d| (&d.is, &d.remarks)).collect::<Vec<_>>()); }
/// A sketch on a plane with everything that it cuts.
fn cut(p: &mut Part, b: &Built, on: On, f: Frame) -> u32 {
    let (mut sk, mut ties) = (Paper::new(), vec![]);
    for s in &b.bodies {
        for (_, (l, high)) in Cuts::new(&Ctx::new(0, Cancel::default()), s, &f).unwrap().seen(&s.faces, &f) {
            assert!(high.abs() < 1e-5);
            for (g, from) in l { ties.push((take(&mut sk, &g, false).unwrap().number(), from)); }
        }
    }
    p.add(Does::Sketch(Sketch { on, draw: Drawing(sk), ties, ..Default::default() }))
}
fn area(b: &Built, s: u32) -> f64 { b.flats[&s].plan.regions.list.iter().map(|r| r.area).sum() }
fn front() -> Frame { app_engine::flat(kern_math::Vec3::ZERO, -kern_math::Vec3::Y) }
/// The plane that a sketch on it really gets.
fn plane(e: &Engine, p: &Part, on: On) -> Frame { let mut q = p.clone(); let s = q.add(Does::Sketch(Sketch { on, ..Default::default() })); build(e, &q).flats[&s].frame }

#[test]
fn a_block_with_a_hole_is_cut_lengthwise() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 40.0.into(), l: 30.0.into(), h: 10.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let top = On::Face(*b.bodies[0].faces.iter().find(|f| f.near[2] > 9.9).unwrap());
    let h = p.add(Does::Hole(Hole { on: top, spots: vec![Spot { x: 5.0.into(), y: 0.0.into() }], fit: Fit::Plain, head: Head::None, d: 8.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let f = plane(&e, &p, On::Front);
    assert!(f.z().cross(front().z()).norm() < 1e-9);
    let s = cut(&mut p, &b, On::Front, f);
    let b = build(&e, &p);
    fine(&b);
    let k = p.step(s).unwrap().sketch().unwrap();
    // two pieces of the top and of the bottom, two walls outside and both sides of the hole
    assert_eq!((k.entities().len(), k.state().free, b.flats[&s].plan.regions.list.len()), (8, 0, 2));
    near(area(&b, s), 320.0, 1e-6);
    // the part changes, and all lines go where it goes
    p.set_text(&At::Step(a, Key::new("w")), "60").unwrap();
    p.set_text(&At::Step(h, Key::new("x")), "-12").unwrap();
    p.set_text(&At::Step(h, Key::new("d")), "11").unwrap();
    let b = build(&e, &p);
    fine(&b);
    near(area(&b, s), 490.0, 1e-6);
    common::said(&e, &p, &b);
    // it is in the file, and a file without it stays readable by older ones
    let mut file = app_doc::Project::new("t");
    file.add(app_doc::What::Part(p.clone()));
    let text = file.write();
    assert!(app_doc::Project::read(&text).unwrap() == file);
    assert!(text.starts_with("(cad-project 30 "), "{}", &text[..40]);
    // the hole passes beside the plane: its lines have nothing to follow
    p.set_text(&At::Step(h, Key::new("y")), "10").unwrap();
    let b = build(&e, &p);
    assert_eq!(b.step(s).unwrap().remarks.len(), 1);
}

#[test]
fn round_things_give_exact_circles() {
    let e = Engine::default();
    let mut p = Part::new("t");
    p.add(Does::Simple(Simple { shape: Outline::Circle, d: 20.0.into(), h: 50.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let at = |p: &mut Part, d: f64, turn: f64| p.add(Does::Plane(Plane { from: On::Top, d: d.into(), angle: turn.into(), ..Default::default() }));
    let q = at(&mut p, 25.0, 0.0);
    let f = plane(&e, &p, On::Plane(q));
    let s = cut(&mut p, &b, On::Plane(q), f);
    let b = build(&e, &p);
    fine(&b);
    let k = p.step(s).unwrap().sketch().unwrap();
    assert!(matches!(k.entities()[..], [ref d] if matches!(d.what, Entity::Circle { r, .. } if (r - 10.0).abs() < 1e-9)), "{:?}", k.entities());
    near(area(&b, s), PI * 100.0, 1e-6);
    assert!(k.entity(EntityId::new(1)).is_some());
}

#[test]
fn a_rounded_block_and_a_ball() {
    let e = Engine::default();
    let mut p = Part::new("t");
    p.add(Does::Simple(Simple { w: 40.0.into(), l: 30.0.into(), h: 20.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let edges: Vec<app_doc::steps::Pick> = (0..12).filter_map(|i| app_engine::pick_edge(&b.bodies[0], i)).collect();
    p.add(Does::Round(Round { at: edges, r: 3.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    let f = plane(&e, &p, On::Front);
    let s = cut(&mut p, &b, On::Front, f);
    let b = build(&e, &p);
    fine(&b);
    assert_eq!(b.flats[&s].plan.regions.list.len(), 1);
    near(area(&b, s), 800.0 - (4.0 - PI) * 9.0, 1e-4);
    // what was cut is itself a drawing that can be used
    p.add(Does::Extrude(Extrude { of: s, h: 5.0.into(), result: Blend::New, ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    near(Occt.mass(&b.bodies[1].body).unwrap().volume, 5.0 * (800.0 - (4.0 - PI) * 9.0), 1e-3);
}

#[test]
fn a_leaning_plane_a_ball_a_ring_and_a_surface() {
    let e = Engine::default();
    // an ellipse
    let mut p = Part::new("t");
    p.add(Does::Simple(Simple { shape: Outline::Circle, d: 20.0.into(), h: 80.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let q = p.add(Does::Plane(Plane { from: On::Top, d: 40.0.into(), angle: 30.0.into(), ..Default::default() }));
    let f = plane(&e, &p, On::Plane(q));
    let s = cut(&mut p, &b, On::Plane(q), f);
    let b = build(&e, &p);
    fine(&b);
    near(area(&b, s), PI * 100.0 / 30f64.to_radians().cos(), 1e-6);
    assert!(matches!(p.step(s).unwrap().sketch().unwrap().entities()[..], [ref d] if matches!(d.what, Entity::Ellipse { ends: None, .. })), "{:?}", p.step(s).unwrap().sketch().unwrap().entities());

    // a ball of 15, and a ring around it, cut 9 above the middle and through the middle
    let mut p = Part::new("t");
    let mut k = Paper::new();
    let (a, b1, c) = (k.add_point(app_sketch::Point2::new(0.0, -15.0)).unwrap(), k.add_point(app_sketch::Point2::new(0.0, 15.0)).unwrap(), k.add_point(app_sketch::Point2::new(0.0, 0.0)).unwrap());
    k.arc(c, a, b1).unwrap();
    k.line(b1, a).unwrap();
    k.circle([30.0, 0.0], 4.0).unwrap();
    let of = p.add(Does::Sketch(Sketch { on: On::Front, draw: Drawing(k), ..Default::default() }));
    p.add(Does::Revolve(Revolve { of, axis: Axis::Z, ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    let q = p.add(Does::Plane(Plane { from: On::Top, d: 9.0.into(), ..Default::default() }));
    for (on, want, n) in [(On::Plane(q), PI * 144.0, 1), (On::Top, PI * 34.0 * 34.0, 3), (On::Front, PI * 225.0 + 2.0 * PI * 16.0, 4)] {
        let f = plane(&e, &p, on.clone());
        let mut r = p.clone();
        let s = cut(&mut r, &b, on, f);
        let b = build(&e, &r);
        fine(&b);
        assert_eq!(b.flats[&s].plan.lines.len(), n, "{:?}", b.flats[&s].plan.lines);
        near(area(&b, s), want, 1e-3);
    }
}

#[test]
fn a_surface_is_cut_as_well() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 40.0.into(), l: 30.0.into(), h: 10.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let faces: Vec<_> = b.bodies[0].faces.iter().filter(|f| f.near[0].abs() > 19.0 || f.near[2] > 9.0).copied().collect();
    p.add(Does::Sheet(Sheet { faces, ..Default::default() }));
    let b = build(&e, &p);
    let sheet = b.bodies.iter().find(|s| s.faces.len() == 3).expect("no surface");
    let f = plane(&e, &p, On::Front);
    let l = Cuts::new(&Ctx::new(0, Cancel::default()), sheet, &f).unwrap().seen(&sheet.faces, &f);
    let mut long: Vec<f64> = l.iter().flat_map(|l| &l.1.0).map(|g| g.0.start().dist(g.0.end())).collect();
    long.sort_by(f64::total_cmp);
    assert_eq!(long.iter().map(|l| l.round()).collect::<Vec<_>>(), [10.0, 10.0, 40.0]);
    assert!(p.step(a).is_some());
}
