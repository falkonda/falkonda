//! Bodies from free curves, against volumes that are known exactly. Each is also written as a script and read back.
use app_doc::names::Side;
use app_doc::steps::*;
use app_doc::Part;
use app_engine::{Built, Engine, Is, Order, pick_edge};
use app_sketch::{Place, Point2, Sketch as Paper};
use kern_occt::Occt;
use kern_script::Kernel;
use std::f64::consts::PI;

mod common;

fn q(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
fn places(l: &[[f64; 2]]) -> Vec<Place> { l.iter().map(|p| (*p).into()).collect() }
/// Builds it and expects every step to work, and the same from its script.
#[track_caller]
fn fine(p: &Part) -> Built {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{} ({:?})", s.name, s.does); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    let s = common::said(&e, p, &b);
    if std::env::var_os("SCRIPTS").is_some() { println!("{}", s.text()); }
    b
}
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} instead of {b}"); }
fn sketch(p: &mut Part, on: On, f: impl FnOnce(&mut Paper)) -> (u32, f64) {
    let mut s = Paper::new();
    f(&mut s);
    let area = s.regions().list.first().map_or(0.0, |r| r.area);
    (p.add(Does::Sketch(Sketch { on, draw: Drawing(s), ..Default::default() })), area)
}
/// Pulled up by 10.
fn pulled(on: On, f: impl FnOnce(&mut Paper)) -> (Part, u32, f64) {
    let mut p = Part::new("t");
    let (of, area) = sketch(&mut p, on, f);
    let e = p.add(Does::Extrude(Extrude { of, h: 10.0.into(), ..Default::default() }));
    (p, e, area)
}

#[test]
fn an_ellipse_and_a_part_of_one() {
    for on in [On::Top, On::Front, On::Right] {
        let (p, e, area) = pulled(on, |s| { s.ellipse([5.0, 3.0], [17.0, 8.0], 6.0).unwrap(); });
        near(area, PI * 13.0 * 6.0);
        let b = fine(&p);
        near(volume(&b), PI * 13.0 * 6.0 * 10.0);
        // one wall and two ends, not a row of little ones
        assert_eq!(b.bodies[0].faces.len(), 3);
        assert!(b.bodies[0].faces.iter().any(|f| f.step == e && f.side == Side::Wall(1)), "{:?}", b.bodies[0].faces);
    }
    // half of one and the line that closes it, both ways round
    for up in [true, false] {
        let (p, _, area) = pulled(On::Top, |s| {
            let (a, b) = (s.add_point(q(12.0, 0.0)).unwrap(), s.add_point(q(-12.0, 0.0)).unwrap());
            let (f, t) = if up { (a, b) } else { (b, a) };
            s.ellipse_arc([0.0, 0.0], [0.0, 7.0], 12.0, f, t).unwrap();
            s.line(a, b).unwrap();
        });
        near(area, PI * 12.0 * 7.0 / 2.0);
        near(volume(&fine(&p)), PI * 12.0 * 7.0 * 5.0);
    }
    // a hole in a larger one
    let (p, _, _) = pulled(On::Top, |s| { s.ellipse([0.0, 0.0], [20.0, 0.0], 10.0).unwrap(); s.ellipse([2.0, 1.0], [2.0, 6.0], 3.0).unwrap(); });
    near(volume(&fine(&p)), PI * (200.0 - 15.0) * 10.0);
}

#[test]
fn conics() {
    // a corner of 20 by 20, cut off by a curve: a quarter of a circle, a parabola and a hyperbola
    let full = |r: f64| {
        let (p, _, area) = pulled(On::Top, |s| {
            let (a, b, o) = (s.add_point(q(20.0, 0.0)).unwrap(), s.add_point(q(0.0, 20.0)).unwrap(), s.add_point(q(0.0, 0.0)).unwrap());
            s.conic(a, [20.0, 20.0], b, r).unwrap();
            s.line(b, o).unwrap();
            s.line(o, a).unwrap();
        });
        near(volume(&fine(&p)), area * 10.0);
        area
    };
    near(full(std::f64::consts::SQRT_2 - 1.0), PI * 100.0);
    // under a parabola lie two thirds of its triangle
    near(full(0.5), 200.0 + 200.0 * 2.0 / 3.0);
    assert!(full(0.8) > full(0.5) && full(0.95) < 400.0);
}

#[test]
fn splines() {
    let l = [[0.0, 0.0], [30.0, -4.0], [42.0, 14.0], [25.0, 24.0], [6.0, 19.0]];
    for closed in [true, false] { for pull in [true, false] {
        let (p, _, area) = pulled(On::Front, |s| {
            let made = if pull { s.spline_pulled(&places(&l), 3, closed) } else { s.spline(&places(&l), closed) }.unwrap();
            if !closed { s.line(made.pts[4], made.pts[0]).unwrap(); }
        });
        assert!(area > 100.0, "{area}");
        let b = fine(&p);
        near(volume(&b), area * 10.0);
        assert_eq!(b.bodies[0].faces.len(), if closed { 3 } else { 4 });
    } }
    // with a direction set at one point it is another curve, and still an exact one
    let mut areas = vec![];
    for turn in [false, true] {
        let (p, _, area) = pulled(On::Top, |s| {
            let m = s.spline(&places(&l), true).unwrap();
            if turn {
                let line = s.set_handle(m.ents[0], m.pts[2], true).unwrap().unwrap();
                let tip = s.entity(line).unwrap().ends().unwrap()[1];
                s.move_point(tip, q(47.0, 14.0)).unwrap();
            }
        });
        near(volume(&fine(&p)), area * 10.0);
        areas.push(area);
    }
    assert!((areas[0] - areas[1]).abs() > 1.0, "{areas:?}");
}

#[test]
fn turned_and_led_along_a_curve() {
    let mut p = Part::new("t");
    let (of, _) = sketch(&mut p, On::Front, |s| { s.ellipse([30.0, 0.0], [38.0, 0.0], 5.0).unwrap(); });
    p.add(Does::Revolve(Revolve { of, axis: Axis::Z, ..Default::default() }));
    near(volume(&fine(&p)), 2.0 * PI * 30.0 * PI * 8.0 * 5.0);

    // what is led square along a flat curve is as large as its area times its way
    let mut p = Part::new("t");
    let (of, _) = sketch(&mut p, On::Top, |s| { s.circle([0.0, 0.0], 2.0).unwrap(); });
    let mut way = 0.0;
    let (along, _) = sketch(&mut p, On::Front, |s| {
        let m = s.spline(&places(&[[0.0, 0.0], [4.0, 20.0], [18.0, 34.0], [40.0, 36.0]]), false).unwrap();
        // it leaves square to the circle
        let line = s.set_handle(m.ents[0], m.pts[0], true).unwrap().unwrap();
        let tip = s.entity(line).unwrap().ends().unwrap()[1];
        s.move_point(tip, q(0.0, 7.0)).unwrap();
        way = s.piece(m.ents[0]).unwrap().length();
    });
    p.add(Does::Sweep(Sweep { of, along, ..Default::default() }));
    let v = volume(&fine(&p));
    assert!((v - PI * 4.0 * way).abs() < 1e-3 * v, "{v} instead of {}", PI * 4.0 * way);

    // from an ellipse up to a circle: straight sides between them
    let mut p = Part::new("t");
    let (a, _) = sketch(&mut p, On::Top, |s| { s.ellipse([0.0, 0.0], [20.0, 0.0], 8.0).unwrap(); });
    let up = p.add(Does::Plane(Plane { d: 12.0.into(), ..Default::default() }));
    let (b, _) = sketch(&mut p, On::Plane(up), |s| { s.ellipse([0.0, 0.0], [10.0, 0.0], 4.0).unwrap(); });
    p.add(Does::Loft(Loft { through: vec![a, b], ruled: true, ..Default::default() }));
    let v = volume(&fine(&p));
    // a cone without its tip: half as large at the top
    assert!((v - 12.0 / 3.0 * PI * (160.0 + 40.0 + 80.0)).abs() < 1e-3 * v, "{v}");
}

#[test]
fn edges_of_curves_are_rounded() {
    let l = [[0.0, 0.0], [30.0, -4.0], [42.0, 14.0], [25.0, 24.0], [6.0, 19.0]];
    type Drawn = Box<dyn Fn(&mut Paper)>;
    let all: [Drawn; 3] = [Box::new(|s| { s.ellipse([0.0, 0.0], [20.0, 0.0], 12.0).unwrap(); }), Box::new(move |s| { s.spline(&places(&l), true).unwrap(); }), Box::new(move |s| { s.spline_pulled(&places(&l), 3, true).unwrap(); })];
    for f in all {
        let (mut p, _, area) = pulled(On::Top, f);
        let b = fine(&p);
        let s = &b.bodies[0];
        let rim: Vec<Pick> = Occt.edges(&s.body).unwrap().iter().enumerate().filter(|(_, e)| (e.mid.z - 10.0).abs() < 1e-6).filter_map(|(i, _)| pick_edge(s, i)).collect();
        assert!(!rim.is_empty());
        p.add(Does::Round(Round { at: rim, r: 1.0.into(), ..Default::default() }));
        let v = volume(&fine(&p));
        assert!(v < area * 10.0 - 5.0 && v > area * 9.0, "{v} of {}", area * 10.0);
    }
}
