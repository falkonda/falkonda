//! A drawing with edges of the part in it goes where these edges go.
use app_doc::names::{Side};
use app_doc::steps::*;
use app_doc::{At, Key, Part};
use app_engine::ties::{Shadow, of_edge, of_line, of_rim, on_paper, take};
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
fn written(p: &Part) -> Part { read_back(p, 12) }
/// Written in the format of this version and read again.
fn read_back(p: &Part, version: u32) -> Part {
    let mut q = app_doc::file::Project::new("t");
    q.add(app_doc::file::What::Part(p.clone()));
    let t = q.write();
    assert!(t.starts_with(&format!("(cad-project {version} ")), "{}", &t[..40]);
    app_doc::file::Project::read(&t).unwrap().items[0].part().unwrap().clone()
}

/// The kinds of the lines in a sketch.
fn kinds(p: &Part, s: u32) -> Vec<&'static str> {
    p.step(s).unwrap().sketch().unwrap().entities().iter().map(|d| match d.what { Entity::Line { .. } => "line", Entity::Circle { .. } => "circle", Entity::Arc { .. } => "arc", Entity::Ellipse { ends: None, .. } => "ellipse", Entity::Ellipse { .. } => "part", Entity::Spline(_) => "spline", _ => "?" }).collect()
}
/// How far the lines of a sketch are from the curve of an edge, seen from above.
fn astray(b: &Built, s: u32, body: usize, edge: usize) -> f64 {
    let (q, w) = (&b.flats[&s], kern_occt::show::trace(&b.bodies[body].body, edge));
    w.iter().map(|p| { let l = q.frame.to_local(*p); let l = app_sketch::Point2::new(l.x, l.y); q.plan.every.iter().map(|g| g.1.distance(l)).fold(f64::MAX, f64::min) }).fold(0.0, f64::max)
}

/// A round rim seen at an angle is an ellipse, exactly, and stays one however the plane leans.
#[test]
fn a_tilted_rim_is_an_ellipse() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { shape: Outline::Circle, d: 40.0.into(), h: 10.0.into(), ..Default::default() }));
    let plane = p.add(Does::Plane(Plane { from: On::Top, d: 30.0.into(), about: Axis::X, angle: 60.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let (top, _) = side(&b, a, |s| matches!(s, Side::End(_)));
    let i = b.bodies[0].body.edges().unwrap().iter().position(|q| q.faces.contains(&top)).unwrap();
    let Some(Pick::Edge(name)) = pick_edge(&b.bodies[0], i) else { panic!() };
    let s = of_edge(&b.bodies[0], i, name, &b.planes[&plane]).unwrap().unwrap();
    assert_eq!(s.0.len(), 1);
    let id = cast(&mut p, On::Plane(plane), &[s]);
    assert_eq!(kinds(&p, id), ["ellipse"]);
    // nothing but its middle and the ends of its axes was put there
    assert_eq!(p.step(id).unwrap().sketch().unwrap().fixed().len(), 3 + 1);
    p.add(Does::Extrude(Extrude { of: id, h: 5.0.into(), result: Blend::New, ..Default::default() }));
    let mut p = read_back(&p, 35);
    for (d, angle) in [(40.0, 60.0), (50.0, 60.0), (50.0, 20.0), (30.0, -35.0), (30.0, 0.0), (44.0, 80.0)] {
        p.set_text(&At::Step(a, Key::new("d")), &format!("{d}")).unwrap();
        p.set_text(&At::Step(plane, Key::new("angle")), &format!("{angle}")).unwrap();
        let b = build(&e, &p);
        fine(&b);
        near(Occt.mass(&b.bodies[1].body).unwrap().volume, std::f64::consts::PI * d * d / 4.0 * f64::to_radians(angle).cos() * 5.0);
        assert!(astray(&b, id, 0, i) < 1e-7, "{}", astray(&b, id, 0, i));
    }
    // straight from the side nothing round is left
    p.set_text(&At::Step(plane, Key::new("angle")), "90").unwrap();
    assert_eq!(build(&e, &p).step(id).unwrap().remarks.len(), 1);
}

/// Files from before version 35 have rows of arcs along such curves. They stay, and follow.
#[test]
fn rows_of_arcs_in_old_files_still_follow() {
    let e = Engine::default();
    let all = app_doc::file::Project::read(include_str!("old/arcs.cad")).unwrap();
    for (i, (first, key, to, grown)) in all.items.iter().zip([(3141.795176, "d", "50", 1.5625), (1813.874887, "d", "30", 2.25), (2060.972290, "", "", 1.0)]) {
        let mut p = i.part().unwrap().clone();
        let volume = |p: &Part| { let b = build(&e, p); fine(&b); Occt.mass(&b.bodies.last().unwrap().body).unwrap().volume };
        assert!((volume(&p) - first).abs() < 0.02, "{}: {} and not {first}", p.name, volume(&p));
        if !key.is_empty() { let id = p.steps[0].id; p.set_text(&At::Step(id, Key::new(key)), to).unwrap(); assert!((volume(&p) / first / grown - 1.0).abs() < 2e-3, "{}: {}", p.name, volume(&p)); }
        let s = p.steps.iter().rev().find(|s| s.sketch().is_some()).unwrap().id;
        assert!(kinds(&p, s).iter().all(|k| *k == "arc") && kinds(&p, s).len() >= 20);
    }
}

/// What is left of an ellipse after trimming goes along: its ends keep their place along it, or on what cut them off.
#[test]
fn a_trimmed_ellipse_follows() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { shape: Outline::Circle, d: 40.0.into(), h: 10.0.into(), ..Default::default() }));
    let plane = p.add(Does::Plane(Plane { from: On::Top, d: 30.0.into(), about: Axis::X, angle: 60.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let (top, _) = side(&b, a, |s| matches!(s, Side::End(_)));
    let i = b.bodies[0].body.edges().unwrap().iter().position(|q| q.faces.contains(&top)).unwrap();
    let Some(Pick::Edge(name)) = pick_edge(&b.bodies[0], i) else { panic!() };
    let s = of_edge(&b.bodies[0], i, name, &b.planes[&plane]).unwrap().unwrap();
    let id = cast(&mut p, On::Plane(plane), &[s]);
    let k = p.step_mut(id).unwrap().sketch_mut().unwrap();
    let round = k.entities()[0].id;
    let Some(g) = k.piece(round) else { panic!() };
    let Entity::Ellipse { c: middle, .. } = k.entities()[0].what else { panic!() };
    let (m, mid) = (k.point(middle).unwrap(), g.at(0.125).0);
    let dir = (mid - m).normalized().unwrap();
    let line = k.line(m - dir * 60.0, m + dir * 60.0).unwrap();
    k.trim(round, g.at(0.3).0).unwrap();
    assert!(k.entities().iter().any(|d| d.id == round && matches!(d.what, Entity::Ellipse { ends: Some(_), .. })), "{:?}", k.entities());
    k.tie(app_sketch::Ask::from(ConKind::On(middle, line))).unwrap();
    let mut p = read_back(&p, 35);
    for (d, angle) in [(40.0, 60.0), (60.0, 60.0), (24.0, 30.0), (40.0, 60.0)] {
        p.set_text(&At::Step(a, Key::new("d")), &format!("{d}")).unwrap();
        p.set_text(&At::Step(plane, Key::new("angle")), &format!("{angle}")).unwrap();
        let b = build(&e, &p);
        fine(&b);
        let area: f64 = b.flats[&id].plan.regions.list.iter().map(|r| r.area).sum();
        // a line through the middle leaves half of it
        near(area, std::f64::consts::PI * d * d / 8.0 * f64::to_radians(angle).cos());
    }
}

/// Splines keep their poles when they are seen from another place, and where walls cross a few poles are enough.
#[test]
fn free_edges_are_projected_as_they_are() {
    use app_sketch::Point2;
    let e = Engine::default();
    let mut p = Part::new("t");
    let mut k = Paper::new();
    let at = |x: f64, y: f64| Point2::new(x, y);
    k.spline(&[at(0.0, 0.0).into(), at(30.0, -6.0).into(), at(34.0, 14.0).into(), at(10.0, 22.0).into()], true).unwrap();
    let from = p.add(Does::Sketch(Sketch { draw: Drawing(k), ..Default::default() }));
    let up = p.add(Does::Extrude(Extrude { of: from, h: 12.0.into(), result: Blend::New, ..Default::default() }));
    let plane = p.add(Does::Plane(Plane { from: On::Top, d: 30.0.into(), about: Axis::Y, angle: 40.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let f = b.planes[&plane];
    let (top, _) = side(&b, up, |s| matches!(s, Side::End(_)));
    let i = b.bodies[0].body.edges().unwrap().iter().position(|q| q.faces.contains(&top)).unwrap();
    let Some(Pick::Edge(name)) = pick_edge(&b.bodies[0], i) else { panic!() };
    let s = of_edge(&b.bodies[0], i, name, &f).unwrap().unwrap();
    let flat = b.flats[&from].clone();
    let (n, g) = flat.plan.lines[0].clone();
    let t = of_line(from, n, &g, &flat.frame, &f).unwrap();
    assert!(s.0.len() == 1 && t.0.len() == 1);
    let edge = cast(&mut p, On::Plane(plane), &[s]);
    let line = cast(&mut p, On::Plane(plane), &[t]);
    assert_eq!([kinds(&p, edge), kinds(&p, line)], [["spline"], ["spline"]]);
    let mut p = read_back(&p, 35);
    for h in [12.0, 20.0] {
        p.set_text(&At::Step(up, Key::new("h")), &format!("{h}")).unwrap();
        let b = build(&e, &p);
        fine(&b);
        let own: f64 = b.flats[&from].plan.regions.list.iter().map(|r| r.area).sum();
        for s in [edge, line] { near(b.flats[&s].plan.regions.list.iter().map(|r| r.area).sum::<f64>(), own * 40f64.to_radians().cos()); }
        assert!(astray(&b, edge, 0, i) < 1e-7);
    }
}

/// The lines where round walls cross, from every side: always one curve for one edge, never far from it, and no kink where there is none.
#[test]
fn crossing_walls_from_all_sides() {
    let e = Engine::default();
    let mut p = Part::new("t");
    p.add(Does::Simple(Simple { shape: Outline::Circle, d: 20.0.into(), h: 60.0.into(), ..Default::default() }));
    let mut k = Paper::new();
    k.circle([1.0, 30.0], 6.0).unwrap();
    let of = p.add(Does::Sketch(Sketch { on: On::Front, draw: Drawing(k), ..Default::default() }));
    p.add(Does::Extrude(Extrude { of, h: 40.0.into(), result: Blend::Join, ..Default::default() }));
    let mut seen = 0;
    for (about, angle) in [(Axis::X, 0.0), (Axis::X, 25.0), (Axis::X, 90.0), (Axis::Y, 50.0), (Axis::Y, 90.0), (Axis::Y, -70.0)] {
        let mut p = p.clone();
        let plane = p.add(Does::Plane(Plane { from: On::Top, d: 70.0.into(), about, angle: angle.into(), ..Default::default() }));
        let b = build(&e, &p);
        let s = &b.bodies[0];
        for i in 0..s.body.edges().unwrap().len() {
            let Some(Pick::Edge(name)) = pick_edge(s, i) else { continue };
            let Some(l) = of_edge(s, i, name, &b.planes[&plane]).unwrap() else { continue };
            assert_eq!(l.0.len(), 1, "edge {i} at {angle}");
            let mut q = p.clone();
            let id = cast(&mut q, On::Plane(plane), &[l]);
            let q = build(&e, &q);
            fine(&q);
            assert!(astray(&q, id, 0, i) < 2e-5, "edge {i} at {angle}: {}", astray(&q, id, 0, i));
            seen += 1;
        }
    }
    assert!(seen > 20, "{seen}");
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
    let tilted = p.add(Does::Plane(Plane { from: On::Top, d: 30.0.into(), about: Axis::X, angle: 45.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let flat = b.flats[&from].clone();
    let (n, g) = flat.plan.lines[0].clone();
    let mut made = vec![];
    for plane in [level, tilted] {
        let s = of_line(from, n, &g, &flat.frame, &b.planes[&plane]).unwrap();
        assert_eq!(s.0.len(), 1);
        let id = cast(&mut p, On::Plane(plane), &[s]);
        made.push(p.add(Does::Extrude(Extrude { of: id, h: 1.0.into(), result: Blend::New, ..Default::default() })));
    }
    let area = |b: &Built, k: usize| Occt.mass(&b.bodies[k].body).unwrap().volume;
    let mut p = read_back(&p, 35);
    for r in [10.0, 13.0] {
        p.step_mut(from).unwrap().sketch_mut().unwrap().set(dia, 2.0 * r).unwrap();
        let b = build(&e, &p);
        fine(&b);
        let want = std::f64::consts::PI * r * r;
        near(area(&b, 0), want);
        near(area(&b, 1), want * std::f64::consts::FRAC_1_SQRT_2);
    }
    // without the first sketch the others keep what they have
    p.remove(&[from]);
    assert_eq!(p.steps.len(), 6);
    fine(&build(&e, &p));
}

mod common;

/// Curves in space, seen from above, from the side and at an angle, as lines of a sketch.
mod ways {
    use super::*;
    use app_engine::ties::of_way;
    use app_sketch::{Piece, Point2};
    use std::f64::consts::PI;

    fn formula(fx: &str, fy: &str, fz: &str, high: &str) -> Curve { Curve { how: Bow::Formula, fx: fx.into(), fy: fy.into(), fz: fz.into(), low: "0".into(), high: high.into(), ..Default::default() } }
    /// A sketch on this plane with all of the curve.
    fn brought(e: &Engine, p: &mut Part, b: &Built, from: u32, on: On) -> Option<(u32, usize)> {
        let way = b.step(from).unwrap().did.way.clone().unwrap();
        let s = of_way(from, &way, &frame(e, p, on.clone()))?;
        let n = s.0.len();
        Some((cast(p, on, &[s]), n))
    }
    #[track_caller]
    fn all_fine(e: &Engine, p: &Part) -> Built { let b = build(e, p); fine(&b); b }
    fn area(b: &Built, s: u32) -> f64 { b.flats[&s].plan.regions.list.iter().map(|r| r.area).sum() }
    fn frame(e: &Engine, p: &Part, on: On) -> kern_math::Frame { let mut q = p.clone(); let s = q.add(Does::Sketch(Sketch { on, ..Default::default() })); build(e, &q).flats[&s].frame }
    /// How far the places of a curve in space are from the lines of a sketch.
    fn off(b: &Built, from: u32, s: u32) -> f64 {
        let f = &b.flats[&s];
        let l: Vec<Piece> = f.plan.sketch.entities().iter().filter_map(|d| f.plan.sketch.piece(d.id)).collect();
        b.trails[&from].iter().flat_map(|t| &t.1).map(|p| { let q = f.frame.to_local(*p); l.iter().map(|g| g.distance(Point2::new(q.x, q.y))).fold(f64::INFINITY, f64::min) }).fold(0.0, f64::max)
    }

    #[test]
    fn a_formula_shapes_a_part() {
        let e = Engine::default();
        let mut p = Part::new("t");
        p.params.push(app_doc::Param { id: "lobe".into(), v: 3.0.into(), ..Default::default() });
        p.params.push(app_doc::Param { id: "n".into(), v: 8.0.into(), ..Default::default() });
        let c = p.add(Does::Curve(formula("(20 + lobe*cos(n*t))*cos(t)", "(20 + lobe*cos(n*t))*sin(t)", "4*sin(t)", "360")));
        let b = build(&e, &p);
        let (s, n) = brought(&e, &mut p, &b, c, On::Top).unwrap();
        assert_eq!((n, p.step(s).unwrap().sketch().unwrap().state().free), (2, 0));
        p.add(Does::Extrude(Extrude { of: s, h: 5.0.into(), ..Default::default() }));
        // the area of such a flower is known
        let want = |k: f64| PI * (400.0 + k * k / 2.0);
        for (k, n) in [(3.0, 8), (6.0, 8), (1.0, 5), (4.0, 24), (4.0, 3)] {
            p.params[0].v = k.into();
            p.params[1].v = (n as f64).into();
            let b = all_fine(&e, &p);
            assert!((volume(&b) / (want(k) * 5.0) - 1.0).abs() < 2e-6, "{} instead of {}", volume(&b), want(k) * 5.0);
            assert!(off(&b, c, s) < 1e-6, "{}", off(&b, c, s));
            super::common::said(&e, &p, &b);
            b.refresh(&mut p);
        }
        let mut file = app_doc::Project::new("t");
        file.add(app_doc::What::Part(p.clone()));
        let text = file.write();
        assert!(text.starts_with("(cad-project 32 ") && app_doc::Project::read(&text).unwrap() == file);
        // without the curve the sketch keeps what it has
        p.remove(&[c]);
        all_fine(&e, &p);
    }

    #[test]
    fn all_curves_from_all_sides() {
        let e = Engine::default();
        let q = |l: &[[f64; 3]]| l.iter().map(|p| Stop { x: p[0].into(), y: p[1].into(), z: p[2].into(), ..Default::default() }).collect::<Vec<_>>();
        let zig = [[0.0, 0.0, 0.0], [30.0, 0.0, 5.0], [30.0, 20.0, 12.0], [-5.0, 25.0, 3.0]];
        let helix = Curve { d: 20.0.into(), h: 30.0.into(), pitch: 5.0.into(), ..Default::default() };
        let all = [
            helix.clone(),
            Curve { h: 3.0.into(), ..helix.clone() },
            Curve { d2: Some(8.0.into()), left: true, ..helix.clone() },
            Curve { how: Bow::Spiral, n: 4.0.into(), pitch: 5.0.into(), ..helix.clone() },
            Curve { how: Bow::Through, stops: q(&zig), ..Default::default() },
            Curve { how: Bow::Through, stops: q(&zig), closed: true, ..Default::default() },
            Curve { how: Bow::Through, stops: q(&zig), straight: true, r: 4.0.into(), ..Default::default() },
            Curve { how: Bow::Through, stops: q(&zig), straight: true, closed: true, r: 3.0.into(), ..Default::default() },
            Curve { how: Bow::Through, stops: q(&zig), straight: true, closed: true, ..Default::default() },
            formula("t", "abs(t - 10)", "t/3", "30"),
        ];
        for (i, c) in all.into_iter().enumerate() {
            let mut p = Part::new("t");
            let id = p.add(Does::Curve(c));
            let tilted = p.add(Does::Plane(Plane { from: On::Top, d: 30.0.into(), about: Axis::X, angle: 35.0.into(), ..Default::default() }));
            for on in [On::Top, On::Front, On::Right, On::Plane(tilted)] {
                let b = build(&e, &p);
                let (s, _) = brought(&e, &mut p, &b, id, on.clone()).unwrap_or_else(|| panic!("curve {i} on {on:?}"));
                let b = all_fine(&e, &p);
                assert!(off(&b, id, s) < 2e-4, "curve {i} on {on:?}: {}", off(&b, id, s));
                assert_eq!(p.step(s).unwrap().sketch().unwrap().state().free, 0);
            }
        }
    }

    #[test]
    fn a_helix_from_above_is_a_circle() {
        let e = Engine::default();
        let mut p = Part::new("t");
        let c = p.add(Does::Curve(Curve { d: 20.0.into(), h: 30.0.into(), pitch: 5.0.into(), ..Default::default() }));
        let b = build(&e, &p);
        let (s, _) = brought(&e, &mut p, &b, c, On::Top).unwrap();
        let k = p.step(s).unwrap().sketch().unwrap();
        assert!(matches!(k.entities()[..], [ref d] if matches!(d.what, Entity::Circle { .. })));
        p.set_text(&At::Step(c, Key::new("d")), "26").unwrap();
        near(area(&all_fine(&e, &p), s), PI * 169.0);
    }

    /// A copy beside a formula: a rim that goes along with everything, also when the curve gets more bends.
    #[test]
    fn a_rim_beside_a_formula() {
        let e = Engine::default();
        let mut p = Part::new("t");
        p.params.push(app_doc::Param { id: "lobe".into(), v: 2.0.into(), ..Default::default() });
        p.params.push(app_doc::Param { id: "n".into(), v: 5.0.into(), ..Default::default() });
        let c = p.add(Does::Curve(formula("(20 + lobe*cos(n*t))*cos(t)", "(20 + lobe*cos(n*t))*sin(t)", "0", "360")));
        let b = build(&e, &p);
        let (s, _) = brought(&e, &mut p, &b, c, On::Top).unwrap();
        let k = p.step_mut(s).unwrap().sketch_mut().unwrap();
        let row: Vec<_> = k.entities().iter().map(|e| e.id).collect();
        let size = k.offset(&row, 1.0, None).unwrap().size.unwrap().number();
        assert_eq!(k.state().free, 0);
        p.add(Does::Extrude(Extrude { of: s, h: 5.0.into(), ..Default::default() }));
        for (lobe, n, w) in [(2.0, 5, 1.0), (3.0, 5, 1.0), (1.0, 9, 1.5), (0.5, 12, 0.4), (2.0, 3, 3.0)] {
            p.params[0].v = lobe.into();
            p.params[1].v = f64::from(n).into();
            p.set_text(&At::Step(s, Key("size", size)), &w.to_string()).unwrap();
            let b = all_fine(&e, &p);
            let q = &b.flats[&s].plan.sketch;
            let long: f64 = row.iter().map(|e| q.piece(*e).unwrap().length()).sum();
            let want = 5.0 * (long * w + PI * w * w);
            assert!((volume(&b) / want - 1.0).abs() < 1e-6, "{lobe} {n} {w}: {} instead of {want}", volume(&b));
            super::common::said(&e, &p, &b);
            b.refresh(&mut p);
        }
    }

    /// A projected circle with a piece cut off is an arc, and still follows.
    #[test]
    fn what_is_left_of_a_circle_follows() {
        let e = Engine::default();
        let mut p = Part::new("t");
        let c = p.add(Does::Curve(Curve { d: 20.0.into(), h: 30.0.into(), pitch: 5.0.into(), ..Default::default() }));
        let b = build(&e, &p);
        let (s, _) = brought(&e, &mut p, &b, c, On::Top).unwrap();
        let k = p.step_mut(s).unwrap().sketch_mut().unwrap();
        let l = k.line([-40.0, 6.0], [40.0, 6.0]).unwrap();
        for p in k.entity(l).unwrap().points().collect::<Vec<_>>() { k.set_fixed(p, true); }
        let id = k.entities()[0].id;
        k.trim(id, Point2::new(0.0, 10.0)).unwrap();
        for (d, x) in [("20", 0.0), ("30", 0.0), ("30", 5.0), ("16", -3.0)] {
            p.set_text(&At::Step(c, Key::new("d")), d).unwrap();
            p.set_text(&At::Step(c, Key::new("x")), &x.to_string()).unwrap();
            let b = all_fine(&e, &p);
            let r = d.parse::<f64>().unwrap() / 2.0;
            let q = &b.flats[&s].plan.sketch;
            let Some(Piece::Arc { a, b: z, c: m, r: now, full: false, .. }) = q.piece(id) else { panic!() };
            assert!(m.dist(Point2::new(x, 0.0)) < 1e-6 && (now - r).abs() < 1e-6, "{m:?} {now}");
            let half = (r * r - 36.0).sqrt();
            assert!((a.dist(z) - 2.0 * half).abs() < 1e-6 && (a.y - 6.0).abs() < 1e-6 && (z.y - 6.0).abs() < 1e-6, "{a:?} {z:?}");
            b.refresh(&mut p);
        }
    }

    #[test]
    fn a_cut_off_curve_stays_cut_off() {
        let e = Engine::default();
        let mut p = Part::new("t");
        p.params.push(app_doc::Param { id: "a".into(), v: 5.0.into(), ..Default::default() });
        let c = p.add(Does::Curve(formula("t/9", "a*sin(t)", "0", "360")));
        let b = build(&e, &p);
        let (s, _) = brought(&e, &mut p, &b, c, On::Top).unwrap();
        let k = p.step_mut(s).unwrap().sketch_mut().unwrap();
        // a line across it at 25, and what lies behind that goes
        let l = k.line([25.0, -20.0], [25.0, 20.0]).unwrap();
        for p in k.entity(l).unwrap().points().collect::<Vec<_>>() { k.set_fixed(p, true); }
        let id = k.entities()[0].id;
        k.trim(id, Point2::new(35.0, -3.0)).unwrap();
        let end = |b: &Built| { let q = &b.flats[&s].plan.sketch; let g = q.piece(id).unwrap(); (g.start(), g.end()) };
        for a in [5.0, 8.0, 2.0] {
            p.params[0].v = a.into();
            let b = all_fine(&e, &p);
            let (q, r) = end(&b);
            assert!(q.dist(Point2::ZERO) < 1e-6 && (r.x - 25.0).abs() < 1e-6, "{q:?} {r:?}");
            assert!((r.y - a * 225f64.to_radians().sin()).abs() < 1e-3, "{r:?} at {a}");
            b.refresh(&mut p);
        }
    }
}
