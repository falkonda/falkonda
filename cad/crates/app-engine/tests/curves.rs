//! Lines in space and what is led along them: springs, cones, spirals, pipes. The volumes are known from the length of the way; each part
//! is also written as a script and read back.
use app_doc::Part;
use app_doc::steps::*;
use app_engine::{Built, Engine, Fault, Is, Order};
use app_sketch::{Point2, Sketch as Paper};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::Kernel;
use kern_script::kernel::{Path, Seg3};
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
fn why(p: &Part) -> Fault { built(p).1.steps.into_iter().find_map(|d| if let Is::Fails(f) = d.is { Some(f) } else { None }).expect("it works") }
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 2e-6 * b.abs().max(1.0), "{a} instead of {b}"); }
fn led(c: Curve, s: Sweep) -> Part {
    let mut p = Part::new("t");
    let along = p.add(Does::Curve(c));
    p.add(Does::Sweep(Sweep { along, ..s }));
    p
}
fn wire(d: f64) -> Sweep { Sweep { wire: Some(d.into()), ..Default::default() } }
fn stops(l: &[[f64; 3]]) -> Vec<Stop> { l.iter().map(|p| Stop { x: p[0].into(), y: p[1].into(), z: p[2].into(), ..Default::default() }).collect() }
/// How long a helix is that begins at `r` and grows by `grow` with each turn.
fn long(r: f64, pitch: f64, turns: f64, grow: f64) -> f64 {
    let n = 100_000;
    (0..n).map(|i| (2.0 * PI * (r + grow * turns * (i as f64 + 0.5) / n as f64)).hypot(pitch).hypot(grow) * turns / n as f64).sum()
}

#[test]
fn springs() {
    let base = Curve { d: 20.0.into(), h: 30.0.into(), pitch: 5.0.into(), ..Default::default() };
    let v = PI * long(10.0, 5.0, 6.0, 0.0);
    for on in [On::Top, On::Front, On::Right] {
        for left in [false, true] {
            for flip in [false, true] {
                let c = Curve { on: on.clone(), left, flip, x: 7.0.into(), y: 3.0.into(), turn: 40.0.into(), ..base.clone() };
                let b = fine(&led(c, wire(2.0)));
                near(volume(&b), v);
                // it goes to the side it should: all of it lies between the plane and the height, but for the thickness
                let m = b.bodies[0].body.mass().unwrap().center;
                let n = match on { On::Top => Vec3::Z, On::Front => -Vec3::Y, _ => Vec3::X };
                assert!((m.dot(n) - if flip { -15.0 } else { 15.0 }).abs() < 1e-3, "{m:?}");
                // and winds the right way: a quarter of a turn on, it is to the left of where it began
                let way = &b.trails.values().next().unwrap()[0].1;
                let mid = way.iter().fold(Vec3::ZERO, |a, p| a + *p) / way.len() as f64;
                let up = if flip { -n } else { n };
                let round = (way[0] - mid).cross(way[1] - way[0]).dot(up);
                assert!((round > 0.0) != left, "{on:?} {left} {flip}");
            }
        }
    }
    // the same by its turns, and as a tube
    let turns = Curve { counted: true, n: 6.0.into(), pitch: 99.0.into(), ..base.clone() };
    near(volume(&fine(&led(turns, Sweep { wall: Some(0.3.into()), ..wire(2.0) }))), v * (1.0 - 0.49));
}

/// In the plane through the axis everything runs around it, so the volume is that of a ring for each turn.
#[test]
fn what_stands_in_the_plane_of_the_axis() {
    let base = Curve { d: 20.0.into(), h: 12.0.into(), pitch: 4.0.into(), turn: 25.0.into(), ..Default::default() };
    let around = |area: f64, r: f64| area * 2.0 * PI * r * 3.0;
    for (on, left, flip) in [(On::Top, false, false), (On::Front, true, false), (On::Right, false, true), (On::Top, true, true)] {
        let c = Curve { on, left, flip, ..base.clone() };
        let b = fine(&led(c.clone(), Sweep { axial: true, ..wire(2.0) }));
        near(volume(&b), around(PI, 10.0));
        // put there, right is away from the axis
        let mut p = Part::new("t");
        let mut s = Paper::new();
        s.rect(Point2::new(0.0, -0.5), Point2::new(3.0, 0.5)).unwrap();
        let of = p.add(Does::Sketch(Sketch { on: On::Right, draw: Drawing(s), ..Default::default() }));
        let along = p.add(Does::Curve(c));
        p.add(Does::Sweep(Sweep { of, along, put: true, axial: true, ..Default::default() }));
        near(volume(&fine(&p)), around(3.0, 11.5));
    }
    // drawn through the axis it stays as it is, and nothing has to be said about it
    let mut p = Part::new("t");
    let along = p.add(Does::Curve(Curve { turn: 0.0.into(), ..base.clone() }));
    let mut s = Paper::new();
    let k: Vec<_> = [(9.0, -1.0), (12.0, 0.0), (9.0, 1.0)].into_iter().map(|(x, y)| s.add_point(Point2::new(x, y)).unwrap()).collect();
    for i in 0..3 { s.line(k[i], k[(i + 1) % 3]).unwrap(); }
    let of = p.add(Does::Sketch(Sketch { on: On::Front, draw: Drawing(s), ..Default::default() }));
    p.add(Does::Sweep(Sweep { of, along, axial: true, ..Default::default() }));
    let b = fine(&p);
    assert!(b.steps[2].remarks.is_empty(), "{:?}", b.steps[2].remarks);
    near(volume(&b), around(3.0, 10.0));
    // the same drawn where the helix ends, a quarter of a turn on: it goes back along it from there
    for (left, side) in [(false, 1.0), (true, -1.0)] {
        let mut p = Part::new("t");
        let along = p.add(Does::Curve(Curve { turn: 0.0.into(), left, counted: true, n: 3.25.into(), h: 13.0.into(), ..base.clone() }));
        let mut s = Paper::new();
        let k: Vec<_> = [(9.0, 12.0), (12.0, 13.0), (9.0, 14.0)].into_iter().map(|(x, y)| s.add_point(Point2::new(side * x, y)).unwrap()).collect();
        for i in 0..3 { s.line(k[i], k[(i + 1) % 3]).unwrap(); }
        let of = p.add(Does::Sketch(Sketch { on: On::Right, draw: Drawing(s), ..Default::default() }));
        for axial in [true, false] {
            let mut p = p.clone();
            p.add(Does::Sweep(Sweep { of, along, axial, ..Default::default() }));
            let b = fine(&p);
            if axial { near(volume(&b), around(3.0, 10.0) * 3.25 / 3.0); }
            let far = b.bodies[0].body.bounds().unwrap();
            assert!((far.max.z - 14.0).abs() < 0.01 && (far.min.z + 1.0).abs() < 0.01, "{far:?}");
        }
    }
    // a cone has no such plane that stays: there it is as if nothing was said
    let c = Curve { d2: Some(12.0.into()), ..base };
    assert_eq!(volume(&fine(&led(c.clone(), Sweep { axial: true, ..wire(2.0) }))), volume(&fine(&led(c, wire(2.0)))));
}

#[test]
fn cones_and_spirals() {
    let c = Curve { d: 30.0.into(), d2: Some(12.0.into()), h: 20.0.into(), counted: true, n: 4.5.into(), ..Default::default() };
    let v = PI * long(15.0, 20.0 / 4.5, 4.5, -2.0);
    for left in [false, true] { near(volume(&fine(&led(Curve { left, turn: 90.0.into(), ..c.clone() }, wire(2.0)))), v); }
    let c = Curve { how: Bow::Spiral, on: On::Front, d: 10.0.into(), pitch: 3.0.into(), n: 3.25.into(), ..Default::default() };
    for left in [false, true] { near(volume(&fine(&led(Curve { left, ..c.clone() }, wire(1.5)))), PI * 0.5625 * long(5.0, 0.0, 3.25, 3.0)); }
}

/// A band, once drawn where the way begins and once anywhere.
#[test]
fn a_sketch_on_the_way() {
    let bar = |p: &mut Part, on: On, x: f64, y: f64| {
        let mut s = Paper::new();
        s.rect(Point2::new(x - 1.5, y - 0.5), Point2::new(x + 1.5, y + 0.5)).unwrap();
        s.circle([x + 0.7, y], 0.2).unwrap();
        p.add(Does::Sketch(Sketch { on, draw: Drawing(s), ..Default::default() }))
    };
    let area = 3.0 - PI * 0.04;
    // the hole is not in the middle, so the shape is a little further in
    let off = -PI * 0.04 * 0.7 / area;
    for left in [false, true] {
        let c = Curve { left, d: 20.0.into(), h: 12.0.into(), pitch: 4.0.into(), ..Default::default() };
        let v = |b: &Built| volume(b) / (area * long(10.0, 4.0, 3.0, 0.0));
        let mut p = Part::new("t");
        let along = p.add(Does::Curve(c.clone()));
        let of = bar(&mut p, On::Right, 5.0, 5.0);
        // anywhere: refused, and one click puts it there
        p.add(Does::Sweep(Sweep { of, along, ..Default::default() }));
        let f = why(&p);
        assert_eq!(f.fixes[0].say, "Put the shape there");
        f.fixes[0].apply(&mut p).unwrap();
        assert!(matches!(&p.steps[2].does, Does::Sweep(e) if e.put));
        // its zero is on the way now, so all of it is 5 further out and 5 up
        let b = fine(&p);
        let k = 1.0 - (5.0 + off) * -1.0 * (4.0 * PI * PI * 10.0) / (4.0 * PI * PI * 100.0 + 16.0);
        assert!((v(&b) - k).abs() < 1e-6, "{} {k}", v(&b));
        let far = b.bodies[0].body.bounds().unwrap();
        assert!((far.max.x - 16.5).abs() < 0.05, "{far:?}");
        // through the axis: turned by as much as the helix climbs
        let mut p = Part::new("t");
        let along = p.add(Does::Curve(c));
        let of = bar(&mut p, On::Front, 10.0, 0.0);
        p.add(Does::Sweep(Sweep { of, along, ..Default::default() }));
        let b = fine(&p);
        assert_eq!(b.steps[2].remarks[0].why, "The shape was turned by 3.6° to stand square to the way");
        assert!((b.bodies[0].body.bounds().unwrap().max.x - 11.5).abs() < 0.02);
    }
    // the round one and the flat one take a band as well
    let c = Curve { d: 40.0.into(), d2: Some(24.0.into()), h: 18.0.into(), pitch: 6.0.into(), ..Default::default() };
    let mut p = Part::new("t");
    let along = p.add(Does::Curve(c));
    let of = bar(&mut p, On::Top, 0.0, 0.0);
    p.add(Does::Sweep(Sweep { of, along, put: true, ..Default::default() }));
    let b = fine(&p);
    assert!((volume(&b) / (area * long(20.0, 6.0, 3.0, -8.0 / 3.0)) - 1.0).abs() < 2e-3);
}

#[test]
fn through_places() {
    let p = [[0.0, 0.0, 0.0], [30.0, 0.0, 10.0], [40.0, 25.0, 30.0], [10.0, 40.0, 20.0]];
    for closed in [false, true] {
        let b = fine(&led(Curve { how: Bow::Through, stops: stops(&p), closed, ..Default::default() }, wire(4.0)));
        let l: f64 = b.trails.values().next().unwrap()[0].1.windows(2).map(|p| p[0].dist(p[1])).sum();
        assert!((volume(&b) / (PI * 4.0 * l) - 1.0).abs() < 1e-3, "{}", volume(&b) / (PI * 4.0 * l));
        assert_eq!(b.bodies.len(), 1);
        for p in p { let p = Vec3::new(p[0], p[1], p[2]); assert!(b.trails.values().next().unwrap()[0].1.iter().any(|q| q.dist(p) < 1e-9)); }
    }
}

#[test]
fn pipes() {
    let p = [[0.0, 0.0, 0.0], [40.0, 0.0, 0.0], [40.0, 0.0, 30.0], [40.0, 50.0, 30.0]];
    let c = Curve { how: Bow::Through, stops: stops(&p), straight: true, r: 8.0.into(), ..Default::default() };
    let tube = Sweep { wall: Some(1.0.into()), ..wire(6.0) };
    near(volume(&fine(&led(c.clone(), tube.clone()))), PI * 5.0 * (120.0 - 32.0 + 8.0 * PI));
    // with sharp corners, which are cut in half
    near(volume(&fine(&led(Curve { r: 0.0.into(), ..c.clone() }, wire(6.0)))), PI * 9.0 * 120.0);
    // a ring
    let q = [[0.0, 0.0, 0.0], [40.0, 0.0, 0.0], [40.0, 30.0, 0.0], [0.0, 30.0, 0.0]];
    near(volume(&fine(&led(Curve { stops: stops(&q), closed: true, ..c.clone() }, tube.clone()))), PI * 5.0 * (140.0 - 64.0 + 16.0 * PI));
    // and one that is not flat
    near(volume(&fine(&led(Curve { closed: true, r: 5.0.into(), ..c.clone() }, tube))), PI * 5.0 * { let k = 5000f64.sqrt(); let _ = k; ring(&p, 5.0) });
    let f = why(&led(Curve { r: 20.0.into(), ..c }, wire(6.0)));
    assert_eq!((f.why.english(), f.fixes[0].say.english()), ("The corners are too round for the pieces between them", "Use 15 mm"));
}
/// The length of a closed line with corners of radius `r`.
fn ring(p: &[[f64; 3]], r: f64) -> f64 {
    let v: Vec<Vec3> = p.iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect();
    let n = v.len();
    (0..n).map(|i| {
        let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
        let w = (b - a).angle(c - b);
        b.dist(c) - 2.0 * r * (w / 2.0).tan() + r * w
    }).sum()
}

#[test]
fn what_cannot_be() {
    let c = Curve::default();
    let said = |c: Curve, s: Sweep| { let f = why(&led(c, s)); (String::from(f.why), f.fixes.into_iter().map(|f| String::from(f.say)).collect::<Vec<_>>().join("|")) };
    // a wire that is too thick, and one that fits: what is offered works
    let hook = Curve { how: Bow::Through, straight: true, r: 3.0.into(), stops: stops(&[[0.0, 0.0, 0.0], [30.0, 0.0, 0.0], [30.0, 0.0, 30.0]]), ..c.clone() };
    for (c, d, why, fit) in [
        (c.clone(), 6.0, "Neighbouring turns run into each other: the shape is 6.0174 high and the pitch is 5", 4.7),
        (Curve { d: 4.0.into(), pitch: 9.0.into(), ..c.clone() }, 6.0, "The shape reaches the axis of the helix", 3.8),
        (Curve { how: Bow::Spiral, ..c.clone() }, 6.0, "Neighbouring turns run into each other: the shape is 6.019 wide there and the turns are 5 apart", 4.7),
        (hook, 8.0, "The path bends at [27,0,0] with radius 3, tighter than the shape allows", 5.7),
    ] {
        assert_eq!(said(c.clone(), wire(d)), (why.into(), format!("Use {fit} mm")));
        fine(&led(c, wire(fit)));
    }
    assert_eq!(said(Curve { pitch: 0.01.into(), ..c.clone() }, wire(1.0)), ("It would go round 3000 times. 400 is the most".into(), "Use 1.5 mm for one turn".into()));
    assert_eq!(said(Curve { how: Bow::Through, ..c.clone() }, wire(1.0)).0, "It needs at least 2 points");
    assert_eq!(said(Curve { how: Bow::Through, stops: stops(&[[0.0; 3], [1.0; 3], [1.0; 3]]), ..c.clone() }, wire(1.0)).0, "Points 2 and 3 are at the same place");
    assert_eq!(said(c, Sweep { wall: Some(3.0.into()), ..wire(4.0) }), ("A wall of 3 mm leaves no room in a tube of 4 mm".into(), "Use 0.5 mm".into()));
}

/// A build that is given up half way says so. It is never taken for a step that fails, and nothing of it stays.
#[test]
fn given_up_half_way() {
    let p = led(Curve { how: Bow::Through, straight: true, stops: stops(&[[-30.0, 0.0, 0.0], [0.0, 20.0, 0.0], [40.0, -10.0, 15.0]]), ..Default::default() }, wire(3.0));
    let t = std::time::Instant::now();
    fine(&p);
    let long = t.elapsed();
    let e = Engine::default();
    for i in 0..300 {
        let e = if i % 2 == 0 { &e } else { &Engine::default() };
        let how = Order::default();
        let stop = how.cancel.clone();
        let wait = long * (i % 50) / 50;
        let b = std::thread::scope(|s| { s.spawn(move || { let t = std::time::Instant::now(); while t.elapsed() < wait { std::hint::spin_loop(); } stop.cancel(); }); e.build(&p, &how) });
        if let Some(b) = b { for d in &b.steps { assert_eq!(d.is, Is::Fine, "after {wait:?}"); } }
    }
}

fn formula(x: &str, y: &str, z: &str, low: f64, high: f64) -> Curve { Curve { how: Bow::Formula, fx: x.into(), fy: y.into(), fz: z.into(), low: low.into(), high: high.into(), ..Default::default() } }

#[test]
fn formulas() {
    // a spring from a formula is the same as one from its numbers
    let v = PI * long(10.0, 5.0, 3.0, 0.0);
    let b = fine(&led(formula("10*cos(t)", "10*sin(t)", "5*t/360", 0.0, 1080.0), wire(2.0)));
    assert!((volume(&b) / v - 1.0).abs() < 1e-5, "{} instead of {v}", volume(&b));
    // round and round a ring, which closes; also on another plane and with parameters
    for on in [On::Top, On::Right] {
        let mut p = led(Curve { on, ..formula("(big + 5*cos(12*t))*cos(t)", "(big + 5*cos(12*t))*sin(t)", "5*sin(12*t)", 0.0, 360.0) }, wire(1.5));
        p.params.push(app_doc::Param { id: "big".into(), v: 30.0.into(), ..Default::default() });
        let b = fine(&p);
        let way: f64 = (0..200_000).map(|i| { let f = |i: usize| { let t = 2.0 * PI * i as f64 / 2e5; let r = 30.0 + 5.0 * (12.0 * t).cos(); Vec3::new(r * t.cos(), r * t.sin(), 5.0 * (12.0 * t).sin()) }; f(i).dist(f(i + 1)) }).sum();
        assert!((volume(&b) / (PI * 0.75 * 0.75 * way) - 1.0).abs() < 1e-5, "{}", volume(&b) / (PI * 0.75 * 0.75 * way));
        // the parameter keeps its place in the sums when it is called something else, and t is nobody's
        assert_eq!(p.users_of("big"), [1]);
        p.rename_param("big", "wide").unwrap();
        assert_eq!(p.step(1).unwrap().laws()[0].1.0, "(wide + 5*cos(12*t))*cos(t)");
        assert!(p.rename_param("wide", "t").unwrap_err().contains("runs along it") && p.remove_param("wide").is_err());
        fine(&p);
    }
}

#[test]
fn formulas_with_corners() {
    // arches: a wire goes through their points, where it turns back sharply, only if it can
    let b = built(&led(formula("t", "abs(t)", "0", -20.0, 30.0), wire(2.0))).1;
    assert!(b.steps.iter().all(|s| s.is == Is::Fine), "{:?}", b.steps[1].is);
    near(volume(&b), PI * 50.0 * 2f64.sqrt());
}

#[test]
fn what_is_wrong_with_a_formula() {
    let said = |c: Curve| why(&led(c, wire(1.0))).why;
    assert_eq!(said(formula("t", "foo*t", "0", 0.0, 1.0)), "Y: No parameter is called foo");
    assert_eq!(said(formula("t", "1/t", "0", 0.0, 50.0)), "Y does not work at t = 0: Cannot divide by zero");
    assert_eq!(said(formula("t", "floor(t/10)", "0", 5.0, 15.0)), "It jumps at t = 10");
    assert!(said(formula("t", "tan(t)", "0", 0.0, 100.0)).starts_with("It runs away at t = 89.99"));
    assert_eq!(said(formula("1", "2", "3", 0.0, 100.0)), "It stays at one place, whatever t is");
    assert_eq!(said(formula("t", "2", "3", 7.0, 7.0)), "It begins and ends at the same t. Give it a way to run");
    assert!(said(formula("t", "sin(1e", "0", 0.0, 1.0)).starts_with("Y: "));
    assert_eq!(said(formula("t", "10*sin(1000000*t)", "0", 0.0, 100.0)), "It has too much detail to be made. Let t run less far");
}

/// A pipe that runs straight, swings, and runs straight again, with a corner of its own.
#[test]
fn a_line_of_straight_and_smooth_pieces() {
    let mut all = stops(&[[0.0, 0.0, 0.0], [40.0, 0.0, 0.0], [40.0, 40.0, 0.0], [60.0, 80.0, 30.0], [60.0, 80.0, 70.0]]);
    all[2].leg = Some(Leg::Smooth);
    all[1].round = Some(9.0.into());
    let c = Curve { how: Bow::Through, stops: all, straight: true, r: 4.0.into(), ..Default::default() };
    let b = fine(&led(c.clone(), wire(5.0)));
    let w = b.steps[0].did.way.clone().unwrap();
    assert!(matches!(w.segs[..], [Seg3::Line { .. }, Seg3::Arc { .. }, Seg3::Line { .. }, Seg3::Nurbs(_), Seg3::Line { .. }]), "{w:?}");
    // the length of the corner is that of its own radius
    near(app_engine::length(&Path { segs: w.segs[..3].to_vec() }), 80.0 - 18.0 + 9.0 * PI / 2.0);
    // closed as well
    let mut c = Curve { closed: true, ..c };
    c.stops[4].leg = Some(Leg::Smooth);
    fine(&led(c, wire(5.0)));
}

/// Points that hold on to a corner of the part and to the end of a drawn line go with them.
#[test]
fn points_that_hold_on_follow() {
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 40.0.into(), l: 20.0.into(), h: 10.0.into(), ..Default::default() }));

    let mut s = Paper::new();
    let line = s.line([60.0, 0.0], [80.0, 30.0]).unwrap().number();
    let k = p.add(Does::Sketch(Sketch { draw: Drawing(s), ..Default::default() }));
    let b = Engine::default().build(&p, &Order::default()).unwrap();
    let s = &b.bodies[0];
    let corner = Vec3::new(20.0, 10.0, 10.0);
    let (i, last) = (0..s.body.edges().unwrap().len()).find_map(|i| { let e = app_engine::ends(&s.body, i)?; e.iter().position(|q| q.dist(corner) < 1e-6).map(|k| (i, k == 1)) }).unwrap();
    let Some(Pick::Edge(e)) = app_engine::pick_edge(s, i) else { panic!() };
    let tie = |t: Tip, z: f64| Stop { tie: Some(t), z: z.into(), ..Default::default() };
    let c = p.add(Does::Curve(Curve { how: Bow::Through, straight: true, stops: vec![tie(Tip { edge: Some(e), last, ..Default::default() }, 5.0), tie(Tip { of: k, line, last: true, ..Default::default() }, 0.0)], ..Default::default() }));
    let ends = |p: &Part| { let b = Engine::default().build(p, &Order::default()).unwrap(); let w = b.step(c).unwrap().did.way.clone().unwrap(); let Seg3::Line { a, b } = w.segs[0] else { panic!("{w:?}") }; [a, b] };
    let [x, y] = ends(&p);
    assert!(x.dist(Vec3::new(20.0, 10.0, 15.0)) < 1e-9 && y.dist(Vec3::new(80.0, 30.0, 0.0)) < 1e-9, "{x:?} {y:?}");
    if let Does::Simple(q) = &mut p.step_mut(a).unwrap().does { q.w = 60.0.into(); q.h = 25.0.into(); }
    let [x, _] = ends(&p);
    assert!(x.dist(Vec3::new(30.0, 10.0, 30.0)) < 1e-9, "{x:?}");
    // without the block that point is gone, and one alone is no line
    let mut q = p.clone();
    q.remove(&[a]);
    assert!(q.step(c).is_none() && q.step(k).is_some());
}
