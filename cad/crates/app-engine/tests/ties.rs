//! A drawing with edges of the part in it goes where these edges go.
use app_doc::names::{Side};
use app_doc::steps::*;
use app_doc::{At, Key, Part};
use app_engine::ties::{OFF, Shadow, of_edge, of_line, of_rim, on_paper, take};
use app_engine::{Built, Engine, Is, Order, flat, pick_edge};
use app_sketch::{ConKind, Entity, EntityId, Sketch as Paper};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::Kernel;

fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} instead of {b}"); }
/// Takes all edges at a level into a new sketch on the face with this side.
fn taken(p: &mut Part, b: &Built, z: f64, on: On, want: impl Fn(&app_doc::Edge) -> bool) -> u32 {
    let f = flat(Vec3::new(0.0, 0.0, z), Vec3::Z);
    let (mut sk, mut ties) = (Paper::new(), vec![]);
    for s in &b.bodies { for i in 0..s.body.edges().unwrap().len() {
        let Some((g, high)) = on_paper(s, i, &f).unwrap() else { continue };
        let Some(Pick::Edge(name)) = pick_edge(s, i) else { continue };
        if high.abs() > 1e-6 || !want(&name) { continue; }
        ties.push((take(&mut sk, &g, false).unwrap().number(), name.into()));
    } }
    p.add(Does::Sketch(Sketch { on, draw: Drawing(sk), ties, ..Default::default() }))
}

#[test]
fn a_drawing_follows_the_part() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 40.0.into(), l: 30.0.into(), h: 10.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let top = On::Face(*b.bodies[0].faces.iter().find(|f| f.step == a && matches!(f.side, Side::End(_))).unwrap());
    let h = p.add(Does::Hole(Hole { on: top.clone(), spots: vec![Spot { x: 5.0.into(), y: 0.0.into() }], fit: Fit::Plain, head: Head::None, d: 8.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    // the outline of the block and the rim of the hole
    let s = taken(&mut p, &b, 10.0, top, |_| true);
    let Does::Sketch(k) = &p.step(s).unwrap().does else { panic!() };
    assert_eq!((k.ties.len(), k.draw.0.entities().len(), k.draw.0.state().free), (5, 5, 0), "four lines that meet and a circle, and none of them can move");
    p.add(Does::Extrude(Extrude { of: s, h: 5.0.into(), result: Blend::New, ..Default::default() }));
    let hole = |d: f64| std::f64::consts::PI * d * d / 4.0;
    let ring = |b: &Built| Occt.mass(&b.bodies[1].body).unwrap().volume;
    let b = build(&e, &p);
    near(ring(&b), (1200.0 - hole(8.0)) * 5.0);

    // the block grows, the hole moves and gets wider: the drawing does the same
    p.set_text(&At::Step(a, Key::new("w")), "60").unwrap();
    p.set_text(&At::Step(h, Key::new("x")), "-12").unwrap();
    p.set_text(&At::Step(h, Key::new("d")), "11").unwrap();
    let b = build(&e, &p);
    assert!(b.steps.iter().all(|d| d.is == Is::Fine && d.remarks.is_empty()), "{:?}", b.steps.iter().map(|d| (&d.is, &d.remarks)).collect::<Vec<_>>());
    near(ring(&b), (1800.0 - hole(11.0)) * 5.0);
    // and it is written down, so that the next build begins there
    b.refresh(&mut p);
    let k = p.step(s).unwrap().sketch().unwrap();
    let c = k.entities().iter().find_map(|d| if let Entity::Circle { c, r } = d.what { Some((k.point(c).unwrap(), r)) } else { None }).unwrap();
    assert!((c.0.x + 12.0).abs() < 1e-9 && (c.1 - 5.5).abs() < 1e-9, "{c:?}");
    let again = build(&e, &p);
    near(ring(&again), ring(&b));

    // what is drawn onto it follows as well
    let mut q = p.clone();
    {
        let k = q.step_mut(s).unwrap().sketch_mut().unwrap();
        let line = k.entities().iter().find(|d| matches!(d.what, Entity::Line { a, b } if (k.point(a).unwrap().x - k.point(b).unwrap().x).abs() < 1e-9 && k.point(a).unwrap().x > 0.0)).unwrap().id;
        let own = k.circle([22.0, 4.0], 3.0).unwrap();
        let c = k.entity(own).unwrap().centre().unwrap();
        for w in [ConKind::Gap(c, line).value(8.0), ConKind::Dia(own).value(6.0)] { k.add(w).unwrap(); }
    }
    q.set_text(&At::Step(a, Key::new("w")), "80").unwrap();
    let b = build(&e, &q);
    b.refresh(&mut q);
    let k = q.step(s).unwrap().sketch().unwrap();
    let Some(Entity::Circle { c, .. }) = k.entities().iter().filter(|d| matches!(d.what, Entity::Circle { .. })).next_back().map(|d| d.what.clone()) else { panic!() };
    assert!((k.point(c).unwrap().x - 32.0).abs() < 1e-6, "{:?}", k.point(c));

    // the hole goes: its line stays, and holds on to nothing
    p.remove(&[h]);
    let Does::Sketch(k) = &p.step(s).unwrap().does else { panic!() };
    assert_eq!((k.ties.len(), k.draw.0.entities().len()), (4, 5));
    assert!(build(&e, &p).steps.iter().all(|d| d.is == Is::Fine && d.remarks.is_empty()));
}

/// An edge that is not there any more is said, with a way out, and the drawing stays as it was.
#[test]
fn a_lost_edge_is_said() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 40.0.into(), l: 30.0.into(), h: 10.0.into(), r: 5.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let top = On::Face(*b.bodies[0].faces.iter().find(|f| f.step == a && matches!(f.side, Side::End(_))).unwrap());
    let s = taken(&mut p, &b, 10.0, top, |_| true);
    let n = p.step(s).unwrap().sketch().unwrap().entities().len();
    assert_eq!(n, 8, "four sides and four round corners");
    p.add(Does::Extrude(Extrude { of: s, h: 5.0.into(), ..Default::default() }));
    p.set_text(&At::Step(a, Key::new("l")), "50").unwrap();
    near(volume(&build(&e, &p)), (2000.0 - (4.0 - std::f64::consts::PI) * 25.0) * 15.0);
    // without round corners four of the edges are gone
    p.set_text(&At::Step(a, Key::new("r")), "0").unwrap();
    let b = build(&e, &p);
    let r = &b.step(s).unwrap().remarks;
    assert!(r[0].why.contains("projected lines follow is gone"), "{r:?}");
    r[0].fixes[0].apply(&mut p).unwrap();
    assert!(build(&e, &p).step(s).unwrap().remarks.is_empty());
    let _ = EntityId::new(1);
}

fn side(b: &Built, step: u32, want: impl Fn(Side) -> bool) -> (usize, app_doc::Face) { b.bodies[0].faces.iter().copied().enumerate().find(|(_, f)| f.step == step && want(f.side)).expect("such a face") }
/// Puts shadows into a new sketch.
fn cast(p: &mut Part, on: On, all: &[Shadow]) -> u32 {
    let (mut sk, mut ties) = (Paper::new(), vec![]);
    for (g, from) in all.iter().flat_map(|s| &s.0) { ties.push((take(&mut sk, g, false).unwrap().number(), from.clone())); }
    p.add(Does::Sketch(Sketch { on, draw: Drawing(sk), ties, ..Default::default() }))
}
fn fine(b: &Built) { assert!(b.steps.iter().all(|d| d.is == Is::Fine && d.remarks.is_empty()), "{:?}", b.steps.iter().map(|d| (&d.is, &d.remarks)).collect::<Vec<_>>()); }
fn written(p: &Part) -> Part {
    let mut q = app_doc::file::Project::new("t");
    q.add(app_doc::file::What::Part(p.clone()));
    let t = q.write();
    assert!(t.starts_with("(cad-project 12 "), "{}", &t[..40]);
    app_doc::file::Project::read(&t).unwrap().items[0].part().unwrap().clone()
}

/// A round rim seen at an angle is an ellipse: a row of arcs that stays close to it, closed, without corners, and that follows.
#[test]
fn a_tilted_rim_becomes_a_row_of_arcs() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { shape: Outline::Circle, d: 40.0.into(), h: 10.0.into(), ..Default::default() }));
    let plane = p.add(Does::Plane(Plane { from: On::Top, d: 30.0.into(), about: Axis::X, angle: 60.0.into() }));
    let b = build(&e, &p);
    let f = b.planes[&plane];
    let (top, _) = side(&b, a, |s| matches!(s, Side::End(_)));
    let i = b.bodies[0].body.edges().unwrap().iter().position(|q| q.faces.contains(&top)).unwrap();
    let Some(Pick::Edge(name)) = pick_edge(&b.bodies[0], i) else { panic!() };
    let s = of_edge(&b.bodies[0], i, name, &f).unwrap().unwrap();
    assert!(s.0.len() > 4 && s.0.len() < 80, "{} arcs", s.0.len());
    for (k, (g, _)) in s.0.iter().enumerate() {
        let next = &s.0[(k + 1) % s.0.len()].0;
        assert!(g.end().dist(next.start()) < 1e-8 && g.at(1.0).1.dot(next.at(0.0).1) > 1.0 - 1e-6, "a corner after arc {k}");
    }
    let id = cast(&mut p, On::Plane(plane), &[s]);
    p.add(Does::Extrude(Extrude { of: id, h: 5.0.into(), result: Blend::New, ..Default::default() }));
    let ellipse = |r: f64| std::f64::consts::PI * r * r * 0.5 * 5.0;
    let got = |b: &Built| Occt.mass(&b.bodies[1].body).unwrap().volume;
    let b = build(&e, &p);
    fine(&b);
    assert!((got(&b) - ellipse(20.0)).abs() < 110.0 * OFF * 5.0, "{} and not {}", got(&b), ellipse(20.0));
    // it is read from a file as it was written, and grows with the disc
    let mut p = written(&p);
    p.set_text(&At::Step(a, Key::new("d")), "50").unwrap();
    let b = build(&e, &p);
    fine(&b);
    assert!((got(&b) - ellipse(25.0)).abs() < 140.0 * OFF * 5.0, "{} and not {}", got(&b), ellipse(25.0));
}

/// Seen from its side a disc is a rectangle: both rims are lines, and the wall has an outline.
#[test]
fn a_cylinder_from_its_side() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { shape: Outline::Circle, d: 40.0.into(), h: 10.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let plane = p.add(Does::Plane(Plane { from: On::Front, d: 30.0.into(), ..Default::default() }));
    let f = build(&e, &p).planes[&plane];
    let mut all: Vec<Shadow> = (0..2).map(|i| { let Some(Pick::Edge(n)) = pick_edge(&b.bodies[0], i) else { panic!() }; of_edge(&b.bodies[0], i, n, &f).unwrap().unwrap() }).collect();
    let (i, wall) = side(&b, a, |s| matches!(s, Side::Wall(_)));
    all.push(of_rim(&b.bodies[0], i, wall, &f).unwrap().unwrap());
    let id = cast(&mut p, On::Plane(plane), &all);
    assert_eq!(p.step(id).unwrap().sketch().unwrap().entities().len(), 4);
    p.add(Does::Extrude(Extrude { of: id, h: 2.0.into(), result: Blend::New, ..Default::default() }));
    let got = |b: &Built| Occt.mass(&b.bodies[1].body).unwrap().volume;
    near(got(&build(&e, &p)), 800.0);
    let mut p = written(&p);
    for (k, v) in [("d", "30"), ("h", "25")] { p.set_text(&At::Step(a, Key::new(k)), v).unwrap(); }
    let b = build(&e, &p);
    fine(&b);
    near(got(&b), 1500.0);
}

/// Lines of one sketch in another one, straight on and at an angle.
#[test]
fn a_sketch_goes_into_another() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let mut k = Paper::new();
    let c = k.circle([5.0, 3.0], 10.0).unwrap();
    let dia = k.tie(ConKind::Dia(c).value(20.0)).unwrap();
    let from = p.add(Does::Sketch(Sketch { draw: Drawing(k), ..Default::default() }));
    let level = p.add(Does::Plane(Plane { from: On::Top, d: 30.0.into(), ..Default::default() }));
    let tilted = p.add(Does::Plane(Plane { from: On::Top, d: 30.0.into(), about: Axis::X, angle: 45.0.into() }));
    let b = build(&e, &p);
    let flat = b.flats[&from].clone();
    let (n, g) = flat.plan.lines[0].clone();
    let mut made = vec![];
    for plane in [level, tilted] {
        let s = of_line(from, n, &g, &flat.frame, &b.planes[&plane]).unwrap();
        assert_eq!(s.0.len() == 1, plane == level);
        let id = cast(&mut p, On::Plane(plane), &[s]);
        made.push(p.add(Does::Extrude(Extrude { of: id, h: 1.0.into(), result: Blend::New, ..Default::default() })));
    }
    let area = |b: &Built, k: usize| Occt.mass(&b.bodies[k].body).unwrap().volume;
    let mut p = written(&p);
    for r in [10.0, 13.0] {
        p.step_mut(from).unwrap().sketch_mut().unwrap().set(dia, 2.0 * r).unwrap();
        let b = build(&e, &p);
        fine(&b);
        let want = std::f64::consts::PI * r * r;
        near(area(&b, 0), want);
        assert!((area(&b, 1) - want * std::f64::consts::FRAC_1_SQRT_2).abs() < 0.5, "{}", area(&b, 1));
    }
    // without the first sketch the others keep what they have
    p.remove(&[from]);
    assert_eq!(p.steps.len(), 6);
    fine(&build(&e, &p));
}
