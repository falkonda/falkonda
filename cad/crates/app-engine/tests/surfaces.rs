//! Surfaces: made along lines and out of faces, sewn, and made solid. Areas and volumes are known; each part is also written as a script and
//! as a file, and read back.
use app_doc::steps::*;
use app_doc::{Body, Edge, Face, Part, Project};
use app_engine::script::{Said, read, write};
use app_engine::{Built, Engine, Is, Order};
use app_sketch::{EntityId, Point2, Sketch as Paper};
use kern_occt::Occt;
use kern_script::kernel::{FaceInfo, FaceKind};
use kern_script::Kernel;
use std::f64::consts::PI;

mod common;

fn built(p: &Part) -> Built { Engine::default().build(p, &Order::default()).unwrap() }
fn amounts(b: &Built) -> Vec<(bool, f64)> { b.bodies.iter().map(|s| { let m = Occt.mass(&s.body).unwrap(); (s.body.sheet, if s.body.sheet { m.area } else { m.volume }) }).collect() }
#[track_caller]
fn why(p: &Part) -> app_engine::Fault { let b = built(p); let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!("it works") }; f.clone() }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 2e-6 * b.abs().max(1.0), "{a} instead of {b}"); }
fn p(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
fn paper(q: &mut Part, on: On, f: impl FnOnce(&mut Paper)) -> u32 { let mut s = Paper::new(); f(&mut s); q.add(Does::Sketch(Sketch { on, draw: Drawing(s), ..Default::default() })) }
fn row(s: &mut Paper, l: &[(f64, f64)]) { let mut last = None; for w in l.windows(2) { let a = last.map_or_else(|| p(w[0].0, w[0].1).into(), app_sketch::Place::from); let e = s.line(a, p(w[1].0, w[1].1)).unwrap(); last = s.entity(e).and_then(|e| e.ends()).map(|e| e[1]); } }
fn skin(of: u32) -> Extrude { Extrude { of, result: Blend::Skin, ..Default::default() } }
fn body(step: u32) -> Body { Body { step, piece: 0 } }
fn faces(b: &Built, body: usize, f: impl Fn(&FaceInfo) -> bool) -> Vec<Face> { let s = &b.bodies[body]; s.body.faces().unwrap().iter().zip(s.faces.iter()).filter(|x| f(x.0)).map(|x| *x.1).collect() }
fn up(f: &FaceInfo) -> bool { matches!(f.kind, FaceKind::Flat { normal } if normal.z > 0.9) }
fn left(f: &FaceInfo) -> bool { matches!(f.kind, FaceKind::Flat { normal } if normal.x < -0.9) }

/// Builds it, holds it against its script and its file, and gives how much there is of each body.
#[track_caller]
fn fine(p: &Part) -> Vec<(bool, f64)> {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{} ({:?})", s.name, s.does); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    let s = common::said(&e, p, &b);
    if std::env::var_os("SCRIPTS").is_some() { println!("{}", s.text()); }
    let mut all = Project::new("t");
    all.add(app_doc::What::Part(p.clone()));
    let t = all.write();
    let newest = p.steps.iter().any(|s| matches!(s.does, Does::Patch(_)));
    let new = p.steps.iter().any(|s| match &s.does { Does::Extend(_) => true, Does::Sheet(q) => q.d.0 != "0", Does::Split(q) => q.with.is_some(), _ => false });
    let strip = p.steps.iter().any(|s| matches!(s.does, Does::Ruled(_)));
    let smooth = p.steps.iter().any(|s| match &s.does { Does::Span(_) | Does::Net(_) | Does::Match(_) | Does::Untrim(_) => true, Does::Patch(q) => q.bend || !q.odd.is_empty() || !q.through.is_empty(), Does::Split(q) => q.of != 0, Does::Loft(q) => !q.a.is_empty() || !q.b.is_empty(), _ => false });
    assert!(t.starts_with(if smooth { "(cad-project 49" } else if strip { "(cad-project 26" } else if newest { "(cad-project 24" } else if new { "(cad-project 23" } else { "(cad-project 20" }) || !p.steps.iter().any(|s| s.skin() || matches!(s.does, Does::Sheet(_))), "{}", &t[..40]);
    assert_eq!(Project::read(&t).unwrap(), all, "{t}");
    amounts(&b)
}
#[track_caller]
fn area(p: &Part, want: f64) { let a = fine(p); let [(true, a)] = a[..] else { panic!("{a:?}") }; near(a, want); }
#[track_caller]
fn volume(p: &Part, want: f64) { let a = fine(p); let [(false, a)] = a[..] else { panic!("{a:?}") }; near(a, want); }

#[test]
fn lines_leave_a_surface_behind_them() {
    // pulled
    for on in [On::Top, On::Front, On::Right] {
        let mut q = Part::new("t");
        let s = paper(&mut q, on, |s| row(s, &[(0., 0.), (30., 0.), (30., 20.)]));
        q.add(Does::Extrude(skin(s)));
        area(&q, 500.0);
    }
    for to in [To::Both, To::Two(4.0.into())] {
        let two = to != To::Both;
        let mut q = Part::new("t");
        let s = paper(&mut q, On::Top, |s| { s.circle(p(3., 4.), 10.0).unwrap(); });
        q.add(Does::Extrude(Extrude { to, start: 3.0.into(), ..skin(s) }));
        area(&q, 20.0 * PI * if two { 14.0 } else { 10.0 });
    }
    // two ways are two surfaces
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.circle(p(0., 0.), 5.0).unwrap(); row(s, &[(20., 0.), (30., 0.)]); });
    q.add(Does::Extrude(skin(s)));
    let a = fine(&q);
    assert_eq!(a.len(), 2);
    near(a[0].1 + a[1].1, 100.0 * PI + 100.0);
    // turned
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Front, |s| row(s, &[(0., 0.), (10., 0.), (10., 20.)]));
    q.add(Does::Revolve(Revolve { of: s, axis: Axis::Line((s, EntityId::Y.number())), result: Blend::Skin, ..Default::default() }));
    area(&q, PI * (100.0 + 400.0));
    // carried along
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| row(s, &[(-5., 0.), (5., 0.)]));
    let w = paper(&mut q, On::Front, |s| { s.arc(p(-20., 0.), p(0., 0.), p(-20., 20.)).unwrap(); });
    q.add(Does::Sweep(Sweep { of: s, along: w, result: Blend::Skin, ..Default::default() }));
    area(&q, PI / 2.0 * (25.0 * 25.0 - 15.0 * 15.0) / 2.0);
    // a pipe without thickness
    let mut q = Part::new("t");
    let w = paper(&mut q, On::Top, |s| row(s, &[(0., 0.), (50., 0.)]));
    q.add(Does::Sweep(Sweep { along: w, wire: Some(6.0.into()), result: Blend::Skin, ..Default::default() }));
    area(&q, 300.0 * PI);
    // through lines
    let mut q = Part::new("t");
    let a = paper(&mut q, On::Top, |s| row(s, &[(0., 0.), (40., 0.)]));
    let on = q.add(Does::Plane(Plane { d: 30.0.into(), ..Default::default() }));
    let b = paper(&mut q, On::Plane(on), |s| row(s, &[(0., 0.), (20., 0.)]));
    q.add(Does::Loft(Loft { through: vec![a, b], result: Blend::Skin, ..Default::default() }));
    area(&q, 900.0);
}

#[test]
fn surfaces_become_solid() {
    for (stands, want) in [(Stands::Out, PI * 21.0 * 10.0), (Stands::In, PI * 19.0 * 10.0), (Stands::Middle, PI * 200.0)] {
        let mut q = Part::new("t");
        let s = paper(&mut q, On::Top, |s| { s.circle(p(3., 4.), 10.0).unwrap(); });
        let e = q.add(Does::Extrude(skin(s)));
        q.add(Does::Thicken(Thicken { bodies: vec![body(e)], t: 1.0.into(), stands, ..Default::default() }));
        volume(&q, want);
        // the body keeps its name, and goes on like any other
        assert_eq!(built(&q).bodies[0].id, body(e));
        let top = faces(&built(&q), 0, up);
        assert_eq!(top.len(), 1);
        q.add(Does::Chamfer(Chamfer { at: vec![Pick::Face(top[0])], r: 0.2.into(), ..Default::default() }));
        fine(&q);
    }
    // straight onto the part, or out of it
    for (result, want) in [(Blend::Join, 40.0 * 40.0 * 10.0 + 20.0 * 2.0 * 10.0), (Blend::Cut, 40.0 * 40.0 * 10.0 - 20.0 * 2.0 * 5.0)] {
        let cut = result == Blend::Cut;
        let mut q = Part::new("t");
        q.add(Does::Simple(Simple { w: 40.0.into(), l: 40.0.into(), ..Default::default() }));
        let s = paper(&mut q, On::Top, |s| row(s, &[(-10., 0.), (10., 0.)]));
        let e = q.add(Does::Extrude(Extrude { start: if cut { 5.0 } else { 10.0 }.into(), ..skin(s) }));
        q.add(Does::Thicken(Thicken { bodies: vec![body(e)], result, ..Default::default() }));
        volume(&q, want);
    }
}

#[test]
fn faces_become_surfaces_and_surfaces_are_sewn() {
    let mut q = Part::new("t");
    q.add(Does::Simple(Simple { w: 20.0.into(), l: 20.0.into(), h: 20.0.into(), ..Default::default() }));
    let b = built(&q);
    let on = [faces(&b, 0, up), faces(&b, 0, left)].concat();
    let c = q.add(Does::Sheet(Sheet { faces: on, ..Default::default() }));
    let a = fine(&q);
    assert_eq!(a.iter().map(|a| a.0).collect::<Vec<_>>(), [false, true]);
    near(a[1].1, 800.0);
    q.add(Does::Thicken(Thicken { bodies: vec![body(c)], t: 1.0.into(), ..Default::default() }));
    let a = fine(&q);
    near(a[1].1, 820.0);
    // a box out of a wall, a floor and a lid
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.rect(p(0., 0.), p(40., 30.)).unwrap(); });
    let wall = q.add(Does::Extrude(Extrude { h: 20.0.into(), ..skin(s) }));
    let floor = q.add(Does::Sheet(Sheet { of: s, ..Default::default() }));
    let on = q.add(Does::Plane(Plane { d: 20.0.into(), ..Default::default() }));
    let s2 = paper(&mut q, On::Plane(on), |s| { s.rect(p(0., 0.), p(40., 30.)).unwrap(); });
    let lid = q.add(Does::Sheet(Sheet { of: s2, ..Default::default() }));
    let mut tray = q.clone();
    q.add(Does::Sew(Sew { bodies: vec![body(wall), body(floor), body(lid)], ..Default::default() }));
    volume(&q, 24000.0);
    tray.remove(&[lid]);
    tray.add(Does::Sew(Sew { bodies: vec![body(wall), body(floor)], ..Default::default() }));
    area(&tray, 1200.0 + 2800.0);
    tray.add(Does::Thicken(Thicken { bodies: vec![body(wall)], ..Default::default() }));
    volume(&tray, 44.0 * 34.0 * 22.0 - 24000.0);
}

#[test]
fn a_cut_goes_through_a_surface_too() {
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.rect(p(-20., -20.), p(20., 20.)).unwrap(); });
    let f = q.add(Does::Sheet(Sheet { of: s, ..Default::default() }));
    let c = paper(&mut q, On::Top, |s| { s.circle(p(0., 0.), 5.0).unwrap(); });
    q.add(Does::Extrude(Extrude { of: c, to: To::Both, result: Blend::Cut, ..Default::default() }));
    area(&q, 1600.0 - 25.0 * PI);
    // what is added beside it stays by itself
    q.add(Does::Simple(Simple { on: On::Top, ..Default::default() }));
    let a = fine(&q);
    assert_eq!(a.len(), 2);
    // copies of it
    q.add(Does::Mirror(Mirror { bodies: vec![body(f)], about: On::Right, join: false, ..Default::default() }));
    assert_eq!(fine(&q).len(), 3);
}

#[test]
fn what_does_not_work_is_said() {
    let mut q = Part::new("t");
    let b = q.add(Does::Simple(Simple::default()));
    let mut r = q.clone();
    r.add(Does::Thicken(Thicken { bodies: vec![body(b)], ..Default::default() }));
    assert!(why(&r).why.contains("solid already"), "{:?}", why(&r));
    let mut r = q.clone();
    r.add(Does::Thicken(Thicken::default()));
    assert!(why(&r).why.contains("no surface yet"), "{:?}", why(&r));
    // branching lines
    let s = paper(&mut r, On::Top, |s| { s.line(p(-10., 0.), p(0., 0.)).unwrap(); s.line(p(0., 0.), p(0., 10.)).unwrap(); s.line(p(0., 0.), p(5., 10.)).unwrap(); });
    r.steps.remove(1);
    r.now = r.steps.len();
    r.add(Does::Extrude(skin(s)));
    assert!(why(&r).why.contains("branch"), "{:?}", why(&r));
    // too thick on one side, and the way out
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.circle(p(0., 0.), 5.0).unwrap(); });
    let e = q.add(Does::Extrude(skin(s)));
    q.add(Does::Thicken(Thicken { bodies: vec![body(e)], t: 6.0.into(), stands: Stands::In, ..Default::default() }));
    let f = why(&q);
    assert!(f.why.contains("tightly"), "{f:?}");
    f.fixes.iter().find(|f| f.say.contains("other side")).unwrap().apply(&mut q).unwrap();
    volume(&q, PI * (121.0 - 25.0) * 10.0);
    // surfaces that do not touch
    let mut q = Part::new("t");
    let a = paper(&mut q, On::Top, |s| row(s, &[(0., 0.), (10., 0.)]));
    let a = q.add(Does::Extrude(skin(a)));
    let b = paper(&mut q, On::Top, |s| row(s, &[(0., 9.), (10., 9.)]));
    let b = q.add(Does::Extrude(skin(b)));
    q.add(Does::Sew(Sew { bodies: vec![body(a), body(b)], ..Default::default() }));
    assert!(why(&q).why.contains("meet in an edge"), "{:?}", why(&q));
    // there is nothing to drill
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.rect(p(0., 0.), p(40., 30.)).unwrap(); });
    q.add(Does::Sheet(Sheet { of: s, ..Default::default() }));
    q.add(Does::Hole(Hole { spots: vec![Spot { x: 10.0.into(), y: 10.0.into() }], ..Default::default() }));
    assert!(why(&q).why.contains("thickness first"), "{:?}", why(&q));
}

#[test]
fn typed_in_the_console() {
    let mut q = Part::new("t");
    for l in ["b=box(20,20,20)", "s=b.faces(top or left).surface()", "s.thicken(1)"] {
        let e = Engine::default();
        let b = e.build(&q, &Order::default()).unwrap();
        match read(&e, &q, &b, &write(&e, &q, &b), l) { Ok(Said::Part { part, .. }) => q = *part, Ok(_) => panic!("{l} makes nothing"), Err(e) => panic!("{l}: {e:?}") }
    }
    near(fine(&q)[1].1, 820.0);
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.rect(p(0., 0.), p(40., 30.)).unwrap(); });
    q.add(Does::Extrude(Extrude { h: 20.0.into(), ..skin(s) }));
    q.add(Does::Sheet(Sheet { of: s, ..Default::default() }));
    let e = Engine::default();
    let b = e.build(&q, &Order::default()).unwrap();
    let w = write(&e, &q, &b);
    let names: Vec<String> = w.holds.iter().map(|h| h.0.clone()).collect();
    match read(&e, &q, &b, &w, &format!("c=sew({})", names.join(","))) { Ok(Said::Part { part, .. }) => q = *part, Ok(_) => panic!("nothing"), Err(e) => panic!("{e:?}") }
    area(&q, 4000.0);
}

/// Whatever is done to a surface either works, or says in plain words why not.
#[test]
fn every_other_step_meets_a_surface() {
    // a corner of three walls, bent once
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| row(s, &[(0., 0.), (30., 0.), (30., 20.)]));
    let e = q.add(Does::Extrude(skin(s)));
    let mid = q.add(Does::Plane(Plane { from: On::Right, d: 10.0.into(), ..Default::default() }));
    let b = built(&q);
    let f = b.bodies[0].faces[0];
    let find = |mid: kern_math::Vec3| { let s = &b.bodies[0]; app_engine::pick_edge(s, s.body.edges().unwrap().iter().position(|e| e.mid.dist(mid) < 1e-6).unwrap()).unwrap() };
    let (inner, rim) = (find(kern_math::Vec3::new(30.0, 0.0, 5.0)), find(kern_math::Vec3::new(15.0, 0.0, 10.0)));
    let all: Vec<(&str, Does, &[f64])> = vec![
        ("round", Does::Round(Round { at: vec![inner.clone()], r: 3.0.into(), ..Default::default() }), &[]),
        ("round the rim", Does::Round(Round { at: vec![rim], r: 1.0.into(), ..Default::default() }), &[]),
        ("chamfer", Does::Chamfer(Chamfer { at: vec![inner.clone()], r: 3.0.into(), ..Default::default() }), &[]),
        ("shell", Does::Shell(Shell { open: vec![f], t: 1.0.into(), ..Default::default() }), &[]),
        ("draft", Does::Draft(Draft { faces: vec![f], ..Default::default() }), &[]),
        ("erase", Does::Erase(Erase { faces: vec![f] }), &[200.0]),
        ("push", Does::Push(Push { faces: vec![f], ..Default::default() }), &[]),
        ("mirror", Does::Mirror(Mirror { bodies: vec![body(e)], about: On::Right, ..Default::default() }), &[500.0, 500.0]),
        ("pattern", Does::Pattern(Pattern { bodies: vec![body(e)], ..Default::default() }), &[500.0, 500.0, 500.0, 500.0]),
        ("move", Does::Move(Move { bodies: vec![body(e)], ..Default::default() }), &[500.0]),
        ("split", Does::Split(Split { bodies: vec![body(e)], by: On::Plane(mid), ..Default::default() }), &[400.0, 100.0]),
        ("sheet", Does::Sheet(Sheet { faces: vec![f], ..Default::default() }), &[500.0, 300.0]),
    ];
    for (n, d, want) in all {
        let mut r = q.clone();
        r.add(d);
        if want.is_empty() { assert!(why(&r).why.contains("thickness first"), "{n}: {:?}", why(&r)); continue; }
        let a = fine(&r);
        assert_eq!(a.len(), want.len(), "{n}: {a:?}");
        for (a, w) in a.iter().zip(want) { assert!(a.0, "{n}"); near(a.1, *w); }
    }
    // with another body
    for (join, back, want) in [(Blend::Cut, false, Some(400.0)), (Blend::Common, false, Some(100.0)), (Blend::Join, false, None), (Blend::Cut, true, None)] {
        let mut r = q.clone();
        let c = r.add(Does::Simple(Simple { w: 20.0.into(), l: 20.0.into(), h: 10.0.into(), result: Blend::New, ..Default::default() }));
        let (to, with) = if back { (c, e) } else { (e, c) };
        r.add(Does::Combine(Combine { to: vec![body(to)], with: vec![body(with)], result: join, ..Default::default() }));
        match want { Some(w) => area(&r, w), None => assert!(why(&r).why.contains("thickness first"), "{:?}", why(&r)) }
    }
}

/// A surface goes out as STEP and comes back as one.
#[test]
fn through_a_step_file() {
    let mut q = Part::new("t");
    q.add(Does::Simple(Simple { w: 20.0.into(), l: 20.0.into(), h: 20.0.into(), ..Default::default() }));
    let on = { let b = built(&q); [faces(&b, 0, up), faces(&b, 0, left)].concat() };
    q.add(Does::Sheet(Sheet { faces: on, ..Default::default() }));
    let b = built(&q);
    let cx = kern_script::kernel::Ctx::new(0, Default::default());
    let parts: Vec<_> = b.bodies.iter().map(|s| kern_script::kernel::Part { name: "x", bodies: std::slice::from_ref(&s.body) }).collect();
    let text = String::from_utf8(Occt.write(&cx, kern_script::kernel::Format::Step, &parts).unwrap()).unwrap();
    let mut r = Part::new("back");
    r.add(Does::File(File { name: "x.step".into(), data: std::sync::Arc::new(text), seen: true }));
    let a = amounts(&built(&r));
    assert_eq!(a.iter().map(|a| a.0).collect::<Vec<_>>(), [false, true], "{:?}", built(&r).steps[0].is);
    near(a[0].1, 8000.0);
    near(a[1].1, 800.0);
}

fn block(q: &mut Part, w: f64, h: f64) -> u32 { q.add(Does::Simple(Simple { w: w.into(), l: w.into(), h: h.into(), result: Blend::New, ..Default::default() })) }
/// Open edges of a body whose middle this chooses.
fn rims(b: &Built, body: usize, f: impl Fn(kern_math::Vec3) -> bool) -> Vec<app_doc::Edge> {
    let s = &b.bodies[body];
    s.body.edges().unwrap().iter().enumerate().filter(|(_, e)| e.faces[0] == e.faces[1] && f(e.mid)).map(|(i, _)| match app_engine::pick_edge(s, i).unwrap() { Pick::Edge(e) => e, p => panic!("{p:?}") }).collect()
}
/// A wavy surface through the whole of a block, which rises along Y.
fn wave(q: &mut Part, far: f64) -> u32 {
    let s = paper(q, On::Front, |s| { s.spline(&[p(-far, 10.), p(-far / 2.0, 14.), p(0., 10.), p(far / 2.0, 6.), p(far, 10.)].map(Into::into), false).unwrap(); });
    q.add(Does::Extrude(Extrude { h: (2.0 * far).into(), to: To::Both, ..skin(s) }))
}

#[test]
fn surfaces_lie_aside() {
    // the skin of a box, two corners, 1 further out
    let mut q = Part::new("t");
    block(&mut q, 20.0, 20.0);
    let on = { let b = built(&q); [faces(&b, 0, up), faces(&b, 0, left)].concat() };
    let c = q.add(Does::Sheet(Sheet { faces: on, d: 1.0.into(), ..Default::default() }));
    near(fine(&q)[1].1, 2.0 * 21.0 * 20.0);
    // the other way, by a sum
    let mut r = q.clone();
    r.params.push(app_doc::Param { id: "gap".into(), v: 2.0.into(), ..Default::default() });
    let Does::Sheet(k) = &mut r.step_mut(c).unwrap().does else { panic!() };
    k.d = "-gap".into();
    near(fine(&r)[1].1, 2.0 * 18.0 * 20.0);
    // out of a drawing
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.rect(p(0., 0.), p(40., 30.)).unwrap(); });
    q.add(Does::Sheet(Sheet { of: s, d: 7.0.into(), ..Default::default() }));
    area(&q, 1200.0);
    near(Occt.mass(&built(&q).bodies[0].body).unwrap().center.z, 7.0);
    // more than its curve allows
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.circle(p(0., 0.), 5.0).unwrap(); });
    q.add(Does::Extrude(skin(s)));
    let on = faces(&built(&q), 0, |_| true);
    q.add(Does::Sheet(Sheet { faces: on, d: (-6.0).into(), ..Default::default() }));
    assert!(why(&q).why.contains("used up"), "{:?}", why(&q));
}

#[test]
fn surfaces_go_on() {
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.rect(p(0., 0.), p(40., 30.)).unwrap(); });
    let e = q.add(Does::Sheet(Sheet { of: s, ..Default::default() }));
    let one = rims(&built(&q), 0, |m| m.x > 39.0);
    assert_eq!(one.len(), 1);
    let mut r = q.clone();
    let x = r.add(Does::Extend(Extend { edges: one.clone(), d: 5.0.into(), ..Default::default() }));
    area(&r, 45.0 * 30.0);
    assert_eq!(built(&r).bodies[0].id, body(e));
    // once more from where it ends now
    let on = rims(&built(&r), 0, |m| m.x > 44.0);
    r.add(Does::Extend(Extend { edges: on, d: (-10.0).into(), ..Default::default() }));
    area(&r, 35.0 * 30.0);
    r.remove(&[x]);
    // all round, and shorter
    for d in [3.0, -3.0] {
        let mut r = q.clone();
        r.add(Does::Extend(Extend { bodies: vec![body(e)], d: d.into(), ..Default::default() }));
        area(&r, (40.0 + 2.0 * d) * (30.0 + 2.0 * d));
    }
    // around a corner and along an arc
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { let l = s.line(p(-20., 0.), p(0., 0.)).unwrap(); let e = s.entity(l).and_then(|e| e.points().last()).unwrap(); s.arc(p(0., 10.), e, p(10., 10.)).unwrap(); });
    q.add(Does::Extrude(skin(s)));
    let on = rims(&built(&q), 0, |m| m.z > 9.0);
    assert_eq!(on.len(), 2);
    let mut r = q.clone();
    r.add(Does::Extend(Extend { edges: on, d: 2.0.into(), ..Default::default() }));
    area(&r, (20.0 + PI * 5.0) * 12.0);
    // what does not work
    let mut r = q.clone();
    r.add(Does::Extend(Extend::default()));
    assert!(why(&r).why.contains("Pick open edges"));
    let b = block(&mut r, 5.0, 5.0);
    let _ = b;
    r.steps.remove(2);
    r.now = r.steps.len();
    let mut t = r.clone();
    t.add(Does::Extend(Extend { bodies: vec![body(b)], ..Default::default() }));
    assert!(why(&t).why.contains("solid already"), "{:?}", why(&t));
}

#[test]
fn a_surface_cuts_in_two() {
    for one in [None, Some(false), Some(true)] {
        let mut q = Part::new("t");
        let b = block(&mut q, 40.0, 20.0);
        let w = wave(&mut q, 30.0);
        let c = q.add(Does::Split(Split { with: Some(body(w)), one: one.is_some(), flip: one == Some(true), ..Default::default() }));
        let a = fine(&q);
        let solid: Vec<f64> = a.iter().filter(|a| !a.0).map(|a| a.1).collect();
        assert_eq!(a.len() - solid.len(), 1, "the surface stays");
        // the wave is the same above and below the middle
        assert_eq!(solid.len(), if one.is_some() { 1 } else { 2 });
        for v in solid { near(v, 16000.0); }
        let r = built(&q);
        assert!(r.bodies.iter().any(|x| x.id == body(b)));
        // both new faces have names of their own, and are found again
        let new: Vec<Face> = r.bodies.iter().filter(|b| !b.body.sheet).flat_map(|b| b.faces.iter().filter(|f| f.step == c).copied()).collect();
        assert_eq!(new.len(), if one.is_some() { 1 } else { 2 }, "{new:?}");
        if one.is_none() {
            assert_ne!(new[0], new[1]);
            for f in new {
                let mut t = q.clone();
                t.add(Does::Round(Round { at: vec![Pick::Face(f)], r: 0.5.into(), ..Default::default() }));
                let v: Vec<f64> = amounts(&built(&t)).iter().filter(|a| !a.0).map(|a| a.1).collect();
                assert_eq!(v.iter().filter(|v| (**v - 16000.0).abs() > 1.0).count(), 1, "{v:?}");
            }
        }
    }
}

#[test]
fn surfaces_are_trimmed() {
    // a flat one by a tube: the disc and what is around it
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.rect(p(-20., -20.), p(20., 20.)).unwrap(); });
    let f = q.add(Does::Sheet(Sheet { of: s, ..Default::default() }));
    let c = paper(&mut q, On::Top, |s| { s.circle(p(0., 0.), 5.0).unwrap(); });
    let t = q.add(Does::Extrude(Extrude { to: To::Both, ..skin(c) }));
    for flip in [false, true] {
        let mut r = q.clone();
        r.add(Does::Split(Split { bodies: vec![body(f)], with: Some(body(t)), one: true, flip, ..Default::default() }));
        let a = fine(&r);
        assert_eq!(a.len(), 2);
        near(a[0].1, if flip { 25.0 * PI } else { 1600.0 - 25.0 * PI });
    }
    q.add(Does::Split(Split { bodies: vec![body(f)], with: Some(body(t)), ..Default::default() }));
    let a = fine(&q);
    assert_eq!(a.len(), 3, "{a:?}");
    near(a[0].1, 1600.0 - 25.0 * PI);
    near(a[2].1, 25.0 * PI);
}

#[test]
fn a_curved_face_cuts_too() {
    let mut q = Part::new("t");
    let b = block(&mut q, 40.0, 20.0);
    let c = q.add(Does::Simple(Simple { shape: Outline::Circle, d: 10.0.into(), h: 20.0.into(), result: Blend::New, ..Default::default() }));
    let on = faces(&built(&q), 1, |f| matches!(f.kind, FaceKind::Cylinder { .. }));
    let by = On::Face(on[0]);
    let mut r = q.clone();
    r.add(Does::Split(Split { bodies: vec![body(b)], by: by.clone(), ..Default::default() }));
    let a = fine(&r);
    assert_eq!(a.len(), 3, "{a:?}");
    near(a[0].1, 32000.0 - 500.0 * PI);
    near(a[2].1, 500.0 * PI);
    // not itself
    q.add(Does::Split(Split { bodies: vec![body(c)], by, ..Default::default() }));
    assert!(why(&q).why.contains("its own body"), "{:?}", why(&q));
}

#[test]
fn a_split_says_what_is_missing() {
    let mut q = Part::new("t");
    let b = block(&mut q, 40.0, 20.0);
    let w = wave(&mut q, 15.0);
    let mut r = q.clone();
    r.add(Does::Split(Split { with: Some(body(w)), ..Default::default() }));
    assert!(why(&r).why.contains("ends inside") && why(&r).why.contains("Extend"), "{:?}", why(&r));
    // longer on all sides, it does
    q.add(Does::Extend(Extend { bodies: vec![body(w)], ..Default::default() }));
    q.add(Does::Split(Split { with: Some(body(w)), ..Default::default() }));
    assert_eq!(fine(&q).len(), 3);
    let mut r = q.clone();
    r.add(Does::Split(Split { with: Some(body(b)), ..Default::default() }));
    assert!(why(&r).why.contains("solid already"), "{:?}", why(&r));
    // beside it
    let mut r = Part::new("t");
    block(&mut r, 40.0, 5.0);
    let w = wave(&mut r, 30.0);
    r.add(Does::Split(Split { with: Some(body(w)), ..Default::default() }));
    assert!(why(&r).why.contains("does not go through"), "{:?}", why(&r));
}

#[test]
fn more_typed_in_the_console() {
    let say = |q: &mut Part, l: &str| {
        let e = Engine::default();
        let b = e.build(q, &Order::default()).unwrap();
        match read(&e, q, &b, &write(&e, q, &b), l) { Ok(Said::Part { part, .. }) => *q = *part, Ok(_) => panic!("{l} makes nothing"), Err(e) => panic!("{l}: {e:?}") }
    };
    let mut q = Part::new("t");
    for l in ["b=box(20,20,20)", "s=b.faces(top or left).surface().offset(2)", "s.extend(3,front)", "t=s.offset(1)"] { say(&mut q, l); }
    let a = fine(&q);
    near(a[1].1, 2.0 * 22.0 * 23.0);
    near(a[2].1, 2.0 * 23.0 * 23.0);
    let mut q = Part::new("t");
    for l in ["b=box(20,20,20)", "low,high=b.split(Z,5)"] { say(&mut q, l); }
    assert_eq!(fine(&q).iter().map(|a| a.1.round()).collect::<Vec<_>>(), [6000.0, 2000.0]);
    for (l, v) in [("b=b.split(Z,5)[0]", 2000.0), ("b=b.split(Z,5)[1]", 6000.0), ("b=b.split(Y,4)[0]", 5600.0), ("b=b.split(Y,4)[1]", 2400.0), ("b=b.split(-Y,4)[0]", 5600.0), ("b=b.split(-Y,4)[1]", 2400.0)] {
        let mut q = Part::new("t");
        say(&mut q, "b=box(20,20,20)");
        say(&mut q, l);
        near(fine(&q)[0].1, v);
    }
    let mut q = Part::new("t");
    block(&mut q, 40.0, 20.0);
    wave(&mut q, 30.0);
    say(&mut q, "low,high=b.split(b2)");
    assert_eq!(fine(&q).len(), 3);
}

/// A patch closes openings: alone, sewn on, smooth, over a hole, and between two surfaces.
#[test]
fn openings_are_filled() {
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.rect(p(0., 0.), p(40., 30.)).unwrap(); });
    let e = q.add(Does::Extrude(Extrude { h: 20.0.into(), ..skin(s) }));
    let top = rims(&built(&q), 0, |m| m.z > 19.0);
    assert_eq!(top.len(), 4);
    let patch = |edges: &[Edge], sew: bool| Does::Patch(Patch { edges: edges.to_vec(), sew, ..Default::default() });
    // alone it is another surface
    let mut r = q.clone();
    r.add(patch(&top, false));
    let a = fine(&r);
    assert!(a.len() == 2 && a.iter().all(|x| x.0), "{a:?}");
    near(a[1].1, 1200.0);
    // one end, then the other: solid, under the name it had
    let mut r = q.clone();
    r.add(patch(&top, true));
    area(&r, 2.0 * 70.0 * 20.0 + 1200.0);
    let low = rims(&built(&r), 0, |m| m.z < 1.0);
    r.add(patch(&low, true));
    volume(&r, 24000.0);
    assert_eq!(built(&r).bodies[0].id, body(e));
    // both at once
    let mut r = q.clone();
    r.add(Does::Patch(Patch { bodies: vec![body(e)], ..Default::default() }));
    volume(&r, 24000.0);
    // it goes along when the height changes, and a step after it finds its face
    if let Does::Extrude(x) = &mut r.step_mut(e).unwrap().does { x.h = 25.0.into(); }
    volume(&r, 30000.0);
    let lid = faces(&built(&r), 0, up);
    r.add(Does::Shell(Shell { open: lid, t: 2.0.into() }));
    volume(&r, 30000.0 - 36.0 * 26.0 * 23.0);
    // what does not work
    let mut r = q.clone();
    r.add(patch(&top[..3], true));
    assert!(why(&r).why.contains("do not close up"), "{:?}", why(&r));
    // the edge of a solid belongs to two faces: a patch that runs on smoothly has none to follow
    let mut r = Part::new("t");
    let s = paper(&mut r, On::Top, |s| { s.rect(p(0., 0.), p(40., 30.)).unwrap(); });
    r.add(Does::Extrude(Extrude { of: s, h: 20.0.into(), ..Default::default() }));
    let b = built(&r).bodies[0].clone();
    let lid: Vec<Edge> = b.body.edges().unwrap().iter().enumerate().filter(|(_, x)| x.mid.z > 19.0).filter_map(|(i, _)| match app_engine::pick_edge(&b, i) { Some(Pick::Edge(x)) => Some(x), _ => None }).collect();
    r.add(Does::Patch(Patch { edges: lid, smooth: true, ..Default::default() }));
    assert!(why(&r).why.contains("Choose Position"), "{:?}", why(&r));
    let mut r = q.clone();
    r.add(Does::Patch(Patch::default()));
    assert!(why(&r).why.contains("Pick the open edges"));
    let mut r = q.clone();
    r.add(Does::Patch(Patch { bodies: vec![body(e)], smooth: true, bulge: 0.0.into(), ..Default::default() }));
    assert!(why(&r).why.contains("more than zero"));
}

#[test]
fn a_patch_swells() {
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.circle(p(0., 0.), 10.0).unwrap(); });
    q.add(Does::Extrude(Extrude { h: 20.0.into(), ..skin(s) }));
    let top = rims(&built(&q), 0, |m| m.z > 19.0);
    let high = |r: &Part| Occt.bounds(&built(r).bodies[0].body).unwrap().max.z;
    for (bulge, want) in [(100.0, 30.0), (50.0, 25.0)] {
        let mut r = q.clone();
        r.add(Does::Patch(Patch { edges: top.clone(), smooth: true, bulge: bulge.into(), ..Default::default() }));
        assert!(matches!(fine(&r)[..], [(true, _)]));
        assert!((high(&r) - want).abs() < 0.05, "{}", high(&r));
        let low = rims(&built(&r), 0, |m| m.z < 1.0);
        r.add(Does::Patch(Patch { edges: low, ..Default::default() }));
        assert!(matches!(fine(&r)[..], [(false, v)] if v > 2000.0 * PI * 1.1));
    }
}

#[test]
fn a_patch_between_two_surfaces() {
    // Two flat strips beside each other, and what lies between two of their edges and two lines is not closed.
    let mut q = Part::new("t");
    let mut of = vec![];
    for x in [0.0, 30.0] { let s = paper(&mut q, On::Top, |s| { s.rect(p(x, 0.), p(x + 10.0, 20.)).unwrap(); }); of.push(q.add(Does::Sheet(Sheet { of: s, ..Default::default() }))); }
    let b = built(&q);
    let mut edges = rims(&b, 0, |m| m.x > 9.0);
    edges.extend(rims(&b, 1, |m| m.x < 31.0));
    let mut r = q.clone();
    r.add(Does::Patch(Patch { edges, ..Default::default() }));
    assert!(why(&r).why.contains("gap at"), "{:?}", why(&r));
    // Three sides of a box from two surfaces: the fourth and the lid close it.
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| row(s, &[(0., 0.), (30., 0.), (30., 20.)]));
    let a = q.add(Does::Extrude(Extrude { h: 10.0.into(), ..skin(s) }));
    let s = paper(&mut q, On::Top, |s| row(s, &[(30., 20.), (0., 20.), (0., 0.)]));
    let c = q.add(Does::Extrude(Extrude { h: 10.0.into(), ..skin(s) }));
    let b = built(&q);
    let mut edges = rims(&b, 0, |m| m.z > 9.0);
    edges.extend(rims(&b, 1, |m| m.z > 9.0));
    assert_eq!(edges.len(), 4);
    q.add(Does::Patch(Patch { edges, ..Default::default() }));
    area(&q, 100.0 * 10.0 + 600.0);
    let _ = (a, c, of);
}

/// Strips along edges: on a solid, sewn to a surface, counted from a direction, from the other face, and what is refused.
#[test]
fn strips_stand_on_edges() {
    let ruled = |edges: &[Edge]| Ruled { edges: edges.to_vec(), ..Default::default() };
    let of = |b: &Built, f: &dyn Fn(kern_math::Vec3) -> bool| -> Vec<Edge> { let s = &b.bodies[0]; s.body.edges().unwrap().iter().enumerate().filter(|(_, x)| f(x.mid)).filter_map(|(i, _)| match app_engine::pick_edge(s, i) { Some(Pick::Edge(x)) => Some(x), _ => None }).collect() };
    let mut q = Part::new("t");
    block(&mut q, 40.0, 20.0);
    let top = of(&built(&q), &|m| m.z > 19.0);
    assert_eq!(top.len(), 4);
    // level around the lid, upright on it, down the walls, and as a cone
    let ring = 60.0 * 60.0 - 40.0 * 40.0;
    let lean = |to: f64, up: f64| 4.0 * (40.0 + to) * to.hypot(up);
    let (s30, c30) = (30f64.to_radians().sin() * 10.0, 30f64.to_radians().cos() * 10.0);
    for (x, want, z) in [
        (Ruled { ..ruled(&top) }, ring, 20.0),
        (Ruled { angle: 90.0.into(), ..ruled(&top) }, 1600.0, 30.0),
        (Ruled { dir: Some(Axis::Z), ..ruled(&top) }, 1600.0, 30.0),
        (Ruled { dir: Some(Axis::Z), angle: 30.0.into(), ..ruled(&top) }, lean(s30, c30), 20.0 + c30),
        (Ruled { dir: Some(Axis::Z), flip: true, angle: 30.0.into(), ..ruled(&top) }, lean(s30, c30), 20.0),
        (Ruled { other: true, ..ruled(&top) }, 1600.0, 30.0),
    ] {
        let mut r = q.clone();
        r.add(Does::Ruled(x.clone()));
        let a = fine(&r);
        let [(false, v), (true, a)] = a[..] else { panic!("{a:?} for {x:?}") };
        near(v, 32000.0);
        near(a, want);
        let b = Occt.bounds(&built(&r).bodies[1].body).unwrap();
        assert!((b.max.z - z).abs() < 1e-4, "{} for {x:?}", b.max.z);
    }
    // it follows a change of the block, and the direction of an edge or a face serves as well
    let mut r = q.clone();
    let side = of(&built(&q), &|m| m.x > 19.0 && m.y > 19.0);
    r.add(Does::Ruled(Ruled { dir: Some(Axis::Edge(side[0])), ..ruled(&top) }));
    if let Does::Simple(x) = &mut r.step_mut(1).unwrap().does { x.w = 60.0.into(); }
    near(fine(&r)[1].1, 200.0 * 10.0);
    // on a surface it is sewn to it, as one body
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.circle(p(0., 0.), 10.0).unwrap(); });
    let e = q.add(Does::Extrude(Extrude { h: 20.0.into(), ..skin(s) }));
    let top = rims(&built(&q), 0, |m| m.z > 19.0);
    let wall = 400.0 * PI;
    let mut r = q.clone();
    r.add(Does::Ruled(Ruled { angle: 90.0.into(), d: 5.0.into(), ..ruled(&top) }));
    area(&r, wall + PI * (225.0 - 100.0));
    assert_eq!(built(&r).bodies[0].id, body(e));
    r.add(Does::Thicken(Thicken { bodies: vec![body(e)], t: 1.0.into(), ..Default::default() }));
    assert!(matches!(fine(&r)[..], [(false, _)]));
    let mut r = q.clone();
    r.add(Does::Ruled(Ruled { angle: 90.0.into(), d: 5.0.into(), sew: false, ..ruled(&top) }));
    let a = fine(&r);
    assert!(a.len() == 2 && a[1].0);
    near(a[1].1, PI * 125.0);
    // both ends by the surface
    let mut r = q.clone();
    r.add(Does::Ruled(Ruled { bodies: vec![body(e)], d: 5.0.into(), ..Default::default() }));
    area(&r, wall * 1.5);
    // refused, with a number that works
    let mut r = q.clone();
    r.add(Does::Ruled(Ruled { angle: (-90.0).into(), d: 15.0.into(), ..ruled(&top) }));
    let f = why(&r);
    assert!(!f.fixes.is_empty(), "{f:?}");
    f.fixes[0].apply(&mut r).unwrap();
    fine(&r);
    for (x, say) in [(Ruled::default(), "Pick edges"), (Ruled { d: 0.0.into(), ..ruled(&top) }, "more than zero"), (Ruled { angle: 200.0.into(), ..ruled(&top) }, "half a turn")] {
        let mut r = q.clone();
        r.add(Does::Ruled(x));
        assert!(why(&r).why.contains(say), "{:?}", why(&r));
    }
}

#[test]
fn strips_typed_in_the_console() {
    let say = |q: &mut Part, l: &str| {
        let e = Engine::default();
        let b = e.build(q, &Order::default()).unwrap();
        match read(&e, q, &b, &write(&e, q, &b), l) { Ok(Said::Part { part, .. }) => *q = *part, Ok(_) => panic!("{l} makes nothing"), Err(e) => panic!("{l}: {e:?}") }
    };
    for (l, want) in [("f=ruled(b.edges(top),5)", 500.0), ("f=ruled(b.edges(top),5,angle=90)", 400.0), ("f=ruled(b.edges(top),5,along=-Z,angle=0)", 400.0), ("f=ruled(b.edges(top),5,other=True)", 400.0)] {
        let mut q = Part::new("t");
        say(&mut q, "b=box(20,20,20)");
        say(&mut q, l);
        near(fine(&q)[1].1, want);
    }
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.circle(p(0., 0.), 10.0).unwrap(); });
    q.add(Does::Extrude(Extrude { h: 20.0.into(), ..skin(s) }));
    let e = Engine::default();
    let name = { let b = built(&q); let w = write(&e, &q, &b); w.out[0].clone() };
    say(&mut q, &format!("{name}=sew({name},ruled({name}.edges(top),5,angle=90))"));
    say(&mut q, &format!("{name}=sew({name},ruled({name},5))"));
    // both ends of it go on: the foot down, the ring outward
    area(&q, 400.0 * PI + 125.0 * PI + 100.0 * PI + 175.0 * PI);
    say(&mut q, &format!("{name}=sew({name},patch({name}))"));
    assert!(matches!(fine(&q)[..], [(false, _)]));
}

/// How two faces of one body meet at an edge that lies here: gap in mm, angle in degrees, jump of the curvature as a part of it.
fn meets(b: &Built, body: usize, at: impl Fn(kern_math::Vec3) -> bool) -> Vec<[f64; 3]> {
    let s = &b.bodies[body].body;
    s.edges().unwrap().iter().enumerate().filter(|(_, e)| e.faces[0] != e.faces[1] && at(e.mid)).map(|(i, _)| { let q = Occt.seam(s, i).unwrap(); [q.gap, q.angle.to_degrees(), q.jump] }).collect()
}
#[track_caller]
fn flows(b: &Built, body: usize, at: impl Fn(kern_math::Vec3) -> bool) {
    let l = meets(b, body, at);
    assert!(!l.is_empty(), "no edge there");
    for m in l { assert!(m[0] < 1e-3 && m[1] < 0.05 && m[2] < 0.01, "{m:?}"); }
}
fn rail(edges: Vec<Edge>, how: Joint) -> Rail { Rail { edges, how, ..Default::default() } }
fn drawn(of: u32) -> Rail { Rail { of, ..Default::default() } }
/// A round tube as a surface, from this height on.
fn tube(q: &mut Part, r: f64, z: f64, h: f64) -> u32 {
    let on = if z == 0.0 { On::Top } else { On::Plane(q.add(Does::Plane(Plane { d: z.into(), ..Default::default() }))) };
    let s = paper(q, on, |s| { s.circle(p(0., 0.), r).unwrap(); });
    q.add(Does::Extrude(Extrude { h: h.into(), ..skin(s) }))
}

#[test]
fn a_surface_joins_two_others() {
    let mut q = Part::new("t");
    let (a, _) = (tube(&mut q, 10.0, 0.0, 20.0), tube(&mut q, 6.0, 45.0, 10.0));
    let b = built(&q);
    let (low, high) = (rims(&b, 0, |m| m.z > 19.0), rims(&b, 1, |m| m.z < 46.0));
    let span = |how: Joint, sew: bool| Span { a: rail(low.clone(), how.clone()), b: rail(high.clone(), how), sew, ..Default::default() };
    let mut r = q.clone();
    r.add(Does::Span(span(Joint::Bend, true)));
    let one = fine(&r);
    assert!(matches!(one[..], [(true, _)]), "{one:?}");
    let b = built(&r);
    assert_eq!(b.bodies[0].id, body(a), "the first one keeps its name");
    flows(&b, 0, |m| (m.z - 20.0).abs() < 1e-3 || (m.z - 45.0).abs() < 1e-3);
    // tight: a straight cone
    let mut r = q.clone();
    r.add(Does::Span(span(Joint::Touch, false)));
    let three = fine(&r);
    assert_eq!(three.len(), 3);
    near(three[2].1, PI * 16.0 * (25.0f64 * 25.0 + 16.0).sqrt());
    // one pull changes it, and too much of it is said
    let mut r = q.clone();
    let mut s = span(Joint::Flow, true);
    s.b.pull = 160.0.into();
    let n = r.add(Does::Span(s.clone()));
    assert!((fine(&r)[0].1 - one[0].1).abs() > 0.1);
    s.b.pull = 2000.0.into();
    r.step_mut(n).unwrap().does = Does::Span(s);
    let f = why(&r);
    assert!(f.why.contains("pull"), "{f:?}");
    f.fixes[0].apply(&mut r).unwrap();
    fine(&r);
    // the lower tube grows: the joint goes along
    let mut r = q.clone();
    r.add(Does::Span(span(Joint::Bend, true)));
    if let Does::Extrude(x) = &mut r.step_mut(a).unwrap().does { x.h = 25.0.into(); }
    fine(&r);
    flows(&built(&r), 0, |m| (m.z - 25.0).abs() < 1e-3);
    let mut r = q.clone();
    r.add(Does::Span(Span { a: rail(low, Joint::Bend), ..Default::default() }));
    assert!(why(&r).why.contains("where it ends"), "{:?}", why(&r));
}

/// Four lines around and one through the middle, picked in no order.
#[test]
fn a_net_of_lines_becomes_a_surface() {
    let mut q = Part::new("t");
    let side = |q: &mut Part, y: f64, h: f64| { let on = On::Plane(q.add(Does::Plane(Plane { from: On::Front, d: (-y).into(), ..Default::default() }))); paper(q, on, |s| { s.spline(&[p(0., 0.), p(20., h), p(40., 0.)].map(Into::into), false).unwrap(); }) };
    let l: Vec<u32> = [(0.0, 4.0), (30.0, 6.0), (60.0, 4.0)].map(|(y, h)| side(&mut q, y, h)).into();
    let across = [0.0, 40.0].map(|x| { let on = On::Plane(q.add(Does::Plane(Plane { from: On::Right, d: x.into(), ..Default::default() }))); paper(&mut q, on, |s| { s.line(p(0., 0.), p(60., 0.)).unwrap(); }) });
    let mut r = q.clone();
    r.add(Does::Net(Net { a: [l[2], l[0], l[1]].map(drawn).into(), b: across.map(drawn).into(), sew: true }));
    let v = fine(&r);
    assert!(matches!(v[..], [(true, a)] if a > 2400.0), "{v:?}");
    let top = Occt.bounds(&built(&r).bodies[0].body).unwrap().max.z;
    assert!((top - 6.0).abs() < 1e-3, "{top}");
    // the other way round it is the same one
    let mut t = q.clone();
    t.add(Does::Net(Net { a: across.map(drawn).into(), b: [l[1], l[2], l[0]].map(drawn).into(), sew: true }));
    assert!((fine(&t)[0].1 - v[0].1).abs() < 0.05 * v[0].1);
    // only the lines that go one way
    let mut t = q.clone();
    t.add(Does::Net(Net { a: l.iter().copied().map(drawn).collect(), b: vec![], sew: true }));
    assert!((fine(&t)[0].1 - v[0].1).abs() < 0.02 * v[0].1);
    let mut t = q.clone();
    t.add(Does::Net(Net { a: vec![drawn(l[0])], b: vec![], sew: true }));
    assert!(why(&t).why.contains("two lines or more"), "{:?}", why(&t));
}

#[test]
fn an_edge_moves_onto_another() {
    // two bent strips that miss each other by 2 mm
    let mut q = Part::new("t");
    let arc = |q: &mut Part, x: f64, z: f64| { let s = paper(q, On::Front, |s| { s.spline(&[p(x, z), p(x + 10.0, z + 3.0), p(x + 20.0, z + 4.0)].map(Into::into), false).unwrap(); }); q.add(Does::Extrude(Extrude { h: 30.0.into(), ..skin(s) })) };
    let (a, b) = (arc(&mut q, 0.0, 0.0), arc(&mut q, 22.0, 5.0));
    let r = built(&q);
    let (to, own) = (rims(&r, 0, |m| (m.x - 20.0).abs() < 1e-6), rims(&r, 1, |m| (m.x - 22.0).abs() < 1e-6));
    assert_eq!((to.len(), own.len()), (1, 1));
    let with = |how: Joint, sew: bool, reach: f64| Match { edges: own.clone(), to: rail(to.clone(), how), reach: reach.into(), sew };
    for (how, sew) in [(Joint::Bend, true), (Joint::Flow, false), (Joint::Touch, true)] {
        let mut t = q.clone();
        t.add(Does::Match(with(how.clone(), sew, 100.0)));
        assert_eq!(fine(&t).len(), if sew { 1 } else { 2 });
        let done = built(&t);
        assert_eq!(done.bodies.iter().any(|x| x.id == body(a)), !sew);
        assert!(done.bodies.iter().any(|x| x.id == body(b)));
        if sew { let m = meets(&done, 0, |m| (m.x - 20.0).abs() < 1e-3); assert!(m.len() == 1 && m[0][0] < 1e-3 && (how == Joint::Touch || m[0][1] < 0.05 && m[0][2] < 0.01), "{m:?}"); }
    }
    let mut t = q.clone();
    t.add(Does::Match(with(Joint::Bend, false, 40.0)));
    fine(&t);
    let mut t = q.clone();
    t.add(Does::Match(with(Joint::Bend, false, 0.0)));
    assert!(why(&t).why.contains("reaches back"), "{:?}", why(&t));
}

#[test]
fn what_was_cut_away_comes_back() {
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.rect(p(-20., -20.), p(20., 20.)).unwrap(); s.circle(p(8., 0.), 5.0).unwrap(); s.circle(p(-8., 0.), 3.0).unwrap(); });
    let f = q.add(Does::Sheet(Sheet { of: s, shapes: vec![], ..Default::default() }));
    let _ = f;
    let b = built(&q);
    let first = b.bodies.iter().position(|b| Occt.mass(&b.body).unwrap().area > 1000.0).unwrap();
    let small = rims(&b, first, |m| m.x < -4.0 && m.x > -12.0 && m.y.abs() < 4.0);
    assert_eq!(small.len(), 1);
    let id = b.bodies[first].id;
    let of = |q: &Part| { let v: Vec<f64> = fine(q).iter().map(|a| a.1).collect(); v.into_iter().fold(0.0, f64::max) };
    let was = of(&q);
    let mut r = q.clone();
    r.add(Does::Untrim(Untrim { edges: small, bodies: vec![] }));
    near(of(&r), was + 9.0 * PI);
    let mut r = q.clone();
    r.add(Does::Untrim(Untrim { edges: vec![], bodies: vec![id] }));
    assert!(of(&r) > 1599.0, "{}", of(&r));
}

#[test]
fn a_patch_joins_each_edge_in_its_own_way() {
    let mut q = Part::new("t");
    tube(&mut q, 10.0, 0.0, 20.0);
    let top = rims(&built(&q), 0, |m| m.z > 19.0);
    let mut r = q.clone();
    r.add(Does::Patch(Patch { edges: top.clone(), smooth: true, bend: true, ..Default::default() }));
    assert!(matches!(fine(&r)[..], [(true, _)]));
    flows(&built(&r), 0, |m| (m.z - 20.0).abs() < 1e-3);
    // through a line
    let mut r = q.clone();
    let l = paper(&mut r, On::Front, |s| { s.spline(&[p(-6., 24.), p(0., 25.), p(6., 24.)].map(Into::into), false).unwrap(); });
    r.add(Does::Patch(Patch { edges: top, smooth: true, through: vec![l], ..Default::default() }));
    fine(&r);
    // it touches the line all along: small balls on it reach the surface
    let b = built(&r);
    for (x, z) in [(-6., 24.), (0., 25.), (6., 24.)] {
        let ball = Occt.sphere(&kern_script::kernel::Ctx::new(0, Default::default()), &kern_math::Frame::WORLD.with_origin(kern_math::Vec3::new(x, 0.0, z)), 0.002).unwrap();
        assert!(Occt.distance(&kern_script::kernel::Ctx::new(0, Default::default()), &b.bodies[0].body, &ball).unwrap() < 1e-6, "{x}");
    }
    // a box without a lid: two sides upright into it, two tight
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.rect(p(0., 0.), p(40., 30.)).unwrap(); });
    q.add(Does::Extrude(Extrude { h: 20.0.into(), ..skin(s) }));
    let top = rims(&built(&q), 0, |m| m.z > 19.0);
    let odd: Vec<_> = rims(&built(&q), 0, |m| m.z > 19.0 && (m.x < 1.0)).into_iter().map(|e| (e, Joint::Flow)).collect();
    assert_eq!(odd.len(), 1);
    q.add(Does::Patch(Patch { edges: top, odd, sew: false, ..Default::default() }));
    fine(&q);
}

#[test]
fn a_loft_goes_over_into_faces() {
    let mut q = Part::new("t");
    tube(&mut q, 10.0, 0.0, 20.0);
    let low = rims(&built(&q), 0, |m| m.z > 19.0);
    let on = |q: &mut Part, z: f64| On::Plane(q.add(Does::Plane(Plane { d: z.into(), ..Default::default() })));
    let (m, n) = (on(&mut q, 35.0), on(&mut q, 50.0));
    let l: Vec<u32> = [(m, 14.0), (n, 8.0)].into_iter().map(|(o, r)| paper(&mut q, o, |s| { s.circle(p(0., 0.), r).unwrap(); })).collect();
    for result in [Blend::Skin, Blend::New] {
        let mut r = q.clone();
        r.add(Does::Loft(Loft { through: l.clone(), a: rail(low.clone(), Joint::Bend), result: result.clone(), ..Default::default() }));
        let v = fine(&r);
        assert_eq!(v.len(), 2);
        assert_eq!(v[1].0, result == Blend::Skin);
    }
}

#[test]
fn lines_of_a_sketch_split() {
    let mut q = Part::new("t");
    block(&mut q, 40.0, 20.0);
    let s = paper(&mut q, On::Top, |s| row(s, &[(-10., -5.), (0., 7.), (10., 5.)]));
    for (one, flip) in [(false, false), (true, false), (true, true)] {
        let mut r = q.clone();
        r.add(Does::Split(Split { of: s, one, flip, ..Default::default() }));
        let v = fine(&r);
        assert_eq!(v.len(), if one { 1 } else { 2 });
        if !one { near(v.iter().map(|a| a.1).sum::<f64>(), 32000.0); }
    }
    // a round piece of a surface
    let mut q = Part::new("t");
    let s = paper(&mut q, On::Top, |s| { s.rect(p(-20., -20.), p(20., 20.)).unwrap(); });
    let f = q.add(Does::Sheet(Sheet { of: s, ..Default::default() }));
    let c = paper(&mut q, On::Top, |s| { s.circle(p(0., 0.), 5.0).unwrap(); });
    let v: Vec<f64> = [false, true].map(|flip| { let mut r = q.clone(); r.add(Does::Split(Split { bodies: vec![body(f)], of: c, one: true, flip, ..Default::default() })); let a = fine(&r); assert_eq!(a.len(), 1); a[0].1 }).into();
    near(v[0] + v[1], 1600.0);
    near(v[0].min(v[1]), 25.0 * PI);
}

#[test]
fn joins_typed_in_the_console() {
    let say = |q: &mut Part, l: &str| -> Result<(), String> {
        let e = Engine::default();
        let b = e.build(q, &Order::default()).unwrap();
        match read(&e, q, &b, &write(&e, q, &b), l) { Ok(Said::Part { part, .. }) => { *q = *part; Ok(()) } Ok(_) => Err(format!("{l} makes nothing")), Err(e) => Err(e.english().to_string()) }
    };
    let mut q = Part::new("t");
    tube(&mut q, 10.0, 0.0, 20.0);
    tube(&mut q, 6.0, 45.0, 10.0);
    let names: Vec<String> = { let e = Engine::default(); let b = e.build(&q, &Order::default()).unwrap(); write(&e, &q, &b).text().lines().filter_map(|l| l.split_once('=').map(|l| l.0.to_string())).collect() };
    println!("{names:?}");
    let [a, b] = &names[..] else { panic!("{names:?}") };
    let mut r = q.clone();
    say(&mut r, &format!("neck=blend({a}.edges(top),{b}.edges(bottom),join=[\"curvature\",\"tangent\"],strength=[1,1.2])")).unwrap();
    assert_eq!(fine(&r).len(), 3);
    assert!(matches!(&r.steps.last().unwrap().does, Does::Span(s) if s.b.how == Joint::Flow && s.a.how == Joint::Bend && !s.sew));
    let mut r = q.clone();
    say(&mut r, &format!("{a}=sew({a},{b},blend({a}.edges(top),{b}.edges(bottom)))")).unwrap();
    assert_eq!(fine(&r).len(), 1);
    say(&mut r, &format!("{a}=sew({a},patch({a}.edges(top),join=\"curvature\"))")).unwrap();
    fine(&r);
    assert!(matches!(&r.steps.last().unwrap().does, Does::Patch(s) if s.bend));
    let mut r = q.clone();
    say(&mut r, &format!("{b}={b}.match({a}.edges(top),bottom,join=\"touch\")")).unwrap();
    assert_eq!(fine(&r).len(), 2);
    assert!(say(&mut r, &format!("n=blend({a}.edges(top))")).unwrap_err().contains("From where"));
    assert!(say(&mut r, "n=blend(path([0,0,0],[1,0,0]),path([0,9,0],[1,9,0]))").unwrap_err().contains("make a sketch"));
    assert!(say(&mut r, &format!("n=patch({a}.edges(top),join=\"smooth\")")).unwrap_err().contains("curvature"));
}

/// All joins between two faces that are meant to be smooth: how many, and the worst gap, angle and jump of the curvature.
fn joins(b: &Built) -> (usize, [f64; 3]) {
    let mut w = (0, [0.0f64; 3]);
    for i in 0..b.bodies.len() { for m in meets(b, i, |_| true).into_iter().filter(|m| m[1] < 5.0) { w.0 += 1; for k in 0..3 { w.1[k] = w.1[k].max(m[k]); } } }
    w
}

/// A computer mouse: a wall around it, a domed top through a net of lines that is trimmed, and a blend between both.
fn mouse() -> Part {
    let mut q = Part::new("Mouse");
    let ring = |k: f64| [(58., 0.), (44., 26.), (8., 30.), (-34., 27.), (-54., 0.), (-34., -27.), (8., -30.), (44., -26.)].map(|(x, y): (f64, f64)| p(x * k, y * k));
    let foot = paper(&mut q, On::Top, |s| { s.spline(&ring(1.0).map(Into::into), true).unwrap(); });
    let wall = q.add(Does::Extrude(Extrude { h: 12.0.into(), ..skin(foot) }));
    let plane = |q: &mut Part, from: On, d: f64| On::Plane(q.add(Does::Plane(Plane { from, d: d.into(), ..Default::default() })));
    let along: Vec<u32> = [(-32.0, 26.0), (0.0, 34.0), (32.0, 26.0)].into_iter().map(|(y, h)| { let on = plane(&mut q, On::Front, -y); paper(&mut q, on, |s| { s.spline(&[p(-60., h - 10.0), p(-15., h), p(60., h - 12.0)].map(Into::into), false).unwrap(); }) }).collect();
    let across: Vec<u32> = [(-60.0, 10.0), (60.0, 12.0)].into_iter().map(|(x, l)| { let on = plane(&mut q, On::Right, x); paper(&mut q, on, |s| { s.spline(&[p(-32., 26.0 - l), p(0., 34.0 - l), p(32., 26.0 - l)].map(Into::into), false).unwrap(); }) }).collect();
    let top = q.add(Does::Net(Net { a: along.into_iter().map(drawn).collect(), b: across.into_iter().map(drawn).collect(), sew: true }));
    let hat = paper(&mut q, On::Top, |s| { s.spline(&ring(0.72).map(Into::into), true).unwrap(); });
    q.add(Does::Split(Split { bodies: vec![body(top)], of: hat, one: true, ..Default::default() }));
    let small = { let b = built(&q); let i = b.bodies.iter().position(|x| x.id == body(top)).unwrap(); Occt.bounds(&b.bodies[i].body).unwrap().size().x < 100.0 };
    { let b = built(&q); eprintln!("{}", write(&Engine::default(), &q, &b).text()); }
    if !small { if let Does::Split(s) = &mut q.steps.last_mut().map(std::sync::Arc::make_mut).unwrap().does { s.flip = true; } }
    let b = built(&q);
    let at = |id: u32| b.bodies.iter().position(|x| x.id == body(id)).unwrap();
    let (low, high) = (rims(&b, at(wall), |m| m.z > 11.0), rims(&b, at(top), |_| true));
    q.add(Does::Span(Span { a: rail(low, Joint::Bend), b: rail(high, Joint::Bend), ..Default::default() }));
    q
}
/// A mudguard: an arch along the wheel, and a lip on each side that hangs down from it.
fn mudguard() -> Part {
    let mut q = Part::new("Mudguard");
    let arch = |s: &mut Paper, r: f64| { s.arc(p(0., 0.), p(r, 0.), p(-r * 0.8, r * 0.6)).unwrap(); };
    let line = paper(&mut q, On::Front, |s| arch(s, 330.0));
    let top = q.add(Does::Extrude(Extrude { h: 60.0.into(), to: To::Both, ..skin(line) }));
    for y in [-45.0, 45.0] {
        let on = On::Plane(q.add(Does::Plane(Plane { from: On::Front, d: (-y).into(), ..Default::default() })));
        let low = paper(&mut q, on, |s| arch(s, 300.0));
        let b = built(&q);
        let side = rims(&b, 0, |m| (m.y - y / 1.5).abs() < 1e-3);
        assert_eq!(side.len(), 1);
        q.add(Does::Span(Span { a: rail(side, Joint::Bend), b: drawn(low), ..Default::default() }));
    }
    let _ = top;
    q
}
#[test]
fn a_mouse_and_a_mudguard_are_smooth() {
    for (q, want) in [(mouse(), 2), (mudguard(), 2)] {
        let v = fine(&q);
        assert_eq!(v.len(), 1, "{}: {v:?}", q.name);
        let (n, w) = joins(&built(&q));
        println!("{}: {n} joins, gap {:.2e} mm, angle {:.2e}°, curvature {:.4} %", q.name, w[0], w[1], w[2] * 100.0);
        assert!(n >= want && w[0] < 1e-3 && w[1] < 0.05 && w[2] < 0.01, "{}: {n} {w:?}", q.name);
    }
}
