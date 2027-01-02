//! A drawing projected onto the part: as lines, let in, and raised.
mod common;
use app_doc::names::Side;
use app_doc::steps::*;
use app_doc::{At, Key, Part};
use app_engine::{Built, Engine, Is, Order};
use app_sketch::{Point2, Sketch as Paper};
use kern_occt::Occt;
use kern_script::Kernel;
use std::f64::consts::PI;

fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn near(a: f64, b: f64, off: f64) { assert!((a - b).abs() < off, "{a} instead of {b}"); }
#[track_caller]
fn fine(b: &Built) { assert!(b.steps.iter().all(|d| d.is == Is::Fine && d.remarks.is_empty()), "{:?}", b.steps.iter().map(|d| (&d.is, &d.remarks)).collect::<Vec<_>>()); }
/// A shaft of 40 mm that lies along Y, 60 mm long.
fn shaft() -> (Part, u32) {
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { on: On::Front, shape: Outline::Circle, d: 40.0.into(), h: 60.0.into(), to: To::Both, ..Default::default() }));
    (p, a)
}
fn draw(p: &mut Part, on: On, f: impl FnOnce(&mut Paper)) -> u32 { let mut k = Paper::new(); f(&mut k); p.add(Does::Sketch(Sketch { on, draw: Drawing(k), ..Default::default() })) }
fn over(p: &mut Part, z: f64) -> On { On::Plane(p.add(Does::Plane(Plane { from: On::Top, d: z.into(), ..Default::default() }))) }

#[test]
fn a_circle_lies_on_a_shaft() {
    let e = Engine::default();
    // from above, and from the middle of the shaft: it goes to the side it is drawn on
    for (z, flip, side) in [(40.0, false, 1.0), (0.0, false, 1.0), (0.0, true, -1.0)] {
        let (mut p, a) = shaft();
        let on = if z == 0.0 { On::Top } else { over(&mut p, z) };
        let s = draw(&mut p, on, |k| { k.circle([3.0, 5.0], 8.0).unwrap(); });
        let q = p.add(Does::Project(Project { of: s, flip, ..Default::default() }));
        for r in [20.0, 25.0] {
            p.set_text(&At::Step(a, Key::new("d")), &format!("{}", 2.0 * r)).unwrap();
            let b = build(&e, &p);
            fine(&b);
            let l = &b.trails[&q];
            assert_eq!(l.len(), 1, "one closed curve");
            let c = &l[0].1;
            assert!(c.len() > 20 && c[0].dist(c[c.len() - 1]) < 1e-6);
            for v in c { near((v.x - 3.0).hypot(v.y - 5.0), 8.0, 1e-5); near(v.x.hypot(v.z), r, 1e-5); assert!(v.z * side > 0.0, "{v:?}"); }
            for v in app_engine::smooth(c) { near((v.x - 3.0).hypot(v.y - 5.0), 8.0, 0.005); near(v.x.hypot(v.z), r, 0.005); }
        }
    }
}

#[test]
fn it_is_let_in_and_raised() {
    let e = Engine::default();
    let whole = PI * 400.0 * 60.0;
    for z in [40.0, 20.2, 0.0] {
        for (how, sign) in [(Print::In, -1.0), (Print::Out, 1.0)] {
            let (mut p, _) = shaft();
            let on = if z == 0.0 { On::Top } else { over(&mut p, z) };
            let s = draw(&mut p, on, |k| { k.circle([3.0, 5.0], 8.0).unwrap(); k.circle([3.0, 5.0], 4.0).unwrap(); });
            let q = p.add(Does::Project(Project { of: s, how: how.clone(), h: 1.5.into(), ..Default::default() }));
            let b = build(&e, &p);
            fine(&b);
            assert_eq!(b.bodies.len(), 1);
            // as deep everywhere, seen from above: so its volume is exactly the area times the depth
            near(volume(&b) - whole, sign * PI * (64.0 - 16.0) * 1.5, 1e-2);
            // the floor has the form of the shaft, and a name of its own
            let floor = b.bodies[0].faces.iter().filter(|f| f.step == q && f.copy != 0).count();
            assert_eq!(floor, 1, "{:?}", b.bodies[0].faces);
            assert_eq!(b.bodies[0].faces.iter().filter(|f| f.step == q && f.copy == 0 && matches!(f.side, Side::Wall(_))).count(), 2);
            common::said(&e, &p, &b);
        }
    }
}

/// A table over a floor: a line that runs over its edge lies on both, and only where it is seen from above.
#[test]
fn what_is_hidden_gets_no_line() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let floor = p.add(Does::Simple(Simple { w: 100.0.into(), l: 60.0.into(), h: 5.0.into(), ..Default::default() }));
    let high = over(&mut p, 20.0);
    p.add(Does::Simple(Simple { on: high, w: 40.0.into(), l: 40.0.into(), h: 5.0.into(), result: Blend::New, ..Default::default() }));
    let top = over(&mut p, 50.0);
    let s = draw(&mut p, top, |k| { let (a, b) = (k.add_point(Point2::new(-30.0, 0.0)).unwrap(), k.add_point(Point2::new(30.0, 0.0)).unwrap()); k.line(a, b).unwrap(); });
    let q = p.add(Does::Project(Project { of: s, ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    let mut got: Vec<(f64, f64, f64)> = b.trails[&q].iter().map(|(_, l)| { assert_eq!(l.len(), 2); (l[0].x.min(l[1].x), l[0].x.max(l[1].x), l[0].z) }).collect();
    got.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (g, w) in got.iter().zip([(-30.0, -20.0, 5.0), (-20.0, 20.0, 25.0), (20.0, 30.0, 5.0)]) { near(g.0, w.0, 1e-4); near(g.1, w.1, 1e-4); near(g.2, w.2, 1e-6); }
    assert_eq!(got.len(), 3);

    // when the floor alone is asked for, it lies there in one piece
    let f = *b.bodies[0].faces.iter().find(|f| f.step == floor && matches!(f.side, Side::End(_))).unwrap();
    let set = |p: &mut Part, g: &dyn Fn(&mut Project)| { let Does::Project(k) = &mut p.step_mut(q).unwrap().does else { panic!() }; g(k); };
    set(&mut p, &|k| k.onto = vec![f]);
    let b = build(&e, &p);
    fine(&b);
    let l = &b.trails[&q];
    assert_eq!(l.len(), 1);
    near(l[0].1[0].dist(l[0].1[1]), 60.0, 1e-6);
    near(l[0].1[0].z, 5.0, 1e-6);
}

/// The same with a shape: it goes into the table, or under it into the floor.
#[test]
fn a_shape_goes_into_the_face_that_is_asked_for() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let floor = p.add(Does::Simple(Simple { w: 100.0.into(), l: 60.0.into(), h: 5.0.into(), ..Default::default() }));
    let high = over(&mut p, 20.0);
    p.add(Does::Simple(Simple { on: high, w: 40.0.into(), l: 40.0.into(), h: 5.0.into(), result: Blend::New, ..Default::default() }));
    let top = over(&mut p, 50.0);
    let s = draw(&mut p, top, |k| { k.circle([0.0, 0.0], 10.0).unwrap(); });
    let q = p.add(Does::Project(Project { of: s, how: Print::In, h: 1.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    let one = |b: &Built, i: usize| Occt.mass(&b.bodies[i].body).unwrap().volume;
    near(one(&b, 0), 30000.0, 1e-6);
    near(one(&b, 1), 8000.0 - PI * 100.0, 1e-6);
    let f = *b.bodies[0].faces.iter().find(|f| f.step == floor && matches!(f.side, Side::End(_))).unwrap();
    for (how, d) in [(Print::In, -1.0), (Print::Out, 1.0)] {
        let Does::Project(k) = &mut p.step_mut(q).unwrap().does else { panic!() };
        (k.onto, k.how) = (vec![f], how);
        let b = build(&e, &p);
        fine(&b);
        near(one(&b, 0), 30000.0 + d * PI * 100.0, 1e-6);
        near(one(&b, 1), 8000.0, 1e-6);
    }
}

/// Drawn right on the face it is meant for, it lies there, and goes in or out from there.
#[test]
fn a_drawing_on_the_face_itself() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 60.0.into(), l: 40.0.into(), h: 10.0.into(), ..Default::default() }));
    let top = *build(&e, &p).bodies[0].faces.iter().find(|f| f.step == a && matches!(f.side, Side::End(_))).unwrap();
    let s = draw(&mut p, On::Face(top), |k| { k.circle([0.0, 0.0], 6.0).unwrap(); });
    let q = p.add(Does::Project(Project { of: s, ..Default::default() }));
    for onto in [vec![], vec![top]] {
        for (how, d) in [(Print::Lines, 0.0), (Print::In, -1.0), (Print::Out, 1.0)] {
            let Does::Project(k) = &mut p.step_mut(q).unwrap().does else { panic!() };
            (k.onto, k.how, k.h) = (onto.clone(), how, 2.0.into());
            let b = build(&e, &p);
            fine(&b);
            near(volume(&b), 24000.0 + d * PI * 72.0, 1e-6);
            if d == 0.0 { for v in &b.trails[&q][0].1 { near(v.z, 10.0, 1e-9); } }
        }
    }
}

#[test]
fn what_does_not_work_is_said() {
    let e = Engine::default();
    let (mut p, a) = shaft();
    let top = over(&mut p, 40.0);
    let s = draw(&mut p, top, |k| { k.circle([0.0, 0.0], 5.0).unwrap(); });
    let q = p.add(Does::Project(Project { of: s, flip: true, ..Default::default() }));
    let b = build(&e, &p);
    let Is::Fails(f) = &b.step(q).unwrap().is else { panic!() };
    assert_eq!(f.why, "The drawing meets nothing on this side");
    f.fixes[0].apply(&mut p).unwrap();
    fine(&build(&e, &p));
    // beside the part there is nothing to turn round
    let far = draw(&mut p, On::Top, |k| { k.circle([90.0, 0.0], 5.0).unwrap(); });
    let r = p.add(Does::Project(Project { of: far, ..Default::default() }));
    let b = build(&e, &p);
    let Is::Fails(f) = &b.step(r).unwrap().is else { panic!() };
    assert_eq!((f.why.english(), f.fixes.len()), ("The drawing lies beside the part", 0));
    p.remove(&[r]);

    // it is read from a file as it was written
    let mut d = app_doc::file::Project::new("t");
    d.add(app_doc::file::What::Part(p.clone()));
    let t = d.write();
    assert!(t.starts_with("(cad-project 12 "));
    let back = app_doc::file::Project::read(&t).unwrap().items[0].part().unwrap().clone();
    assert_eq!(back.steps, p.steps);
    // and goes with its sketch
    p.remove(&[s]);
    assert!(p.step(q).is_none() && p.step(a).is_some());
}

/// Between exact places the drawn line bends, but it goes straight up to a corner and round it.
#[test]
fn a_drawn_line_keeps_its_corners() {
    let v = |x: f64, y: f64| kern_math::Vec3::new(x, y, 0.0);
    let l = app_engine::smooth(&[v(0.0, 0.0), v(5.0, 0.0), v(10.0, 0.0), v(10.0, 5.0), v(10.0, 10.0)]);
    assert!(l.iter().all(|p| p.y.abs() < 1e-12 || (p.x - 10.0).abs() < 1e-12), "{l:?}");
    assert_eq!(l.len(), 25);
}

/// Letters are full of short and tightly bent pieces, and each of them becomes a line on a round part.
#[test]
fn the_lines_of_a_text() {
    let e = Engine::default();
    for (words, tall) in [("Hello", 6.0), ("Falkonda 0123456789", 2.0), ("&@g§ä", 5.0), ("aeos", 1.5)] {
        let (mut p, _) = shaft();
        let on = over(&mut p, 40.0);
        let mut k = Paper::new();
        let at = k.add_point(Point2::new(-15.0, 0.0)).unwrap();
        let at = k.dot(at).unwrap().number();
        let t = Lettering { id: 1, on: at, words: words.into(), tall: tall.into(), ..Default::default() };
        let s = p.add(Does::Sketch(Sketch { on, draw: Drawing(k), texts: vec![t], ..Default::default() }));
        let q = p.add(Does::Project(Project { of: s, ..Default::default() }));
        let b = build(&e, &p);
        assert!(b.steps.iter().all(|d| d.is == Is::Fine), "{words}: {:?}", b.steps.iter().map(|d| (&d.is, &d.remarks)).collect::<Vec<_>>());
        fine(&b);
        assert!(b.trails[&q].len() > 20, "{words}: {}", b.trails[&q].len());
        for v in b.trails[&q].iter().flat_map(|l| &l.1) { near(v.x.hypot(v.z), 20.0, 1e-3); }
    }
}
