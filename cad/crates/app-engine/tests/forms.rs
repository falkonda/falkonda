//! Soft forms as steps of a part: closed solids that take holes and rounds, that go through the file and say the same as a script.
use app_doc::steps::*;
use app_doc::{Part, Project, What};
use app_engine::script::{Said, read, write};
use app_engine::{Built, Engine, Is, Order};
use kern_form::Cage;
use kern_form::cage::Way;
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::Kernel;
use std::sync::Arc;

mod common;

fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
#[track_caller]
fn fine(e: &Engine, p: &Part) -> Built {
    let b = build(e, p);
    for d in &b.steps { assert_eq!(d.is, Is::Fine, "{:?}", p.step(d.id).unwrap().name); }
    for s in &b.bodies { assert!(Occt.check(&s.body).unwrap().is_empty()); }
    common::said(e, p, &b);
    b
}
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
fn clay(c: &Cage, result: Blend) -> Does { Does::Clay(Clay { cage: Caged(Arc::new(c.clone())), result, ..Clay::default() }) }
fn why(b: &Built, id: u32) -> String { match &b.step(id).unwrap().is { Is::Fails(f) => f.why.english().to_string(), o => panic!("{o:?}") } }

/// A box of clay with one side pulled out and one edge sharp.
fn lump() -> Cage {
    let mut c = Cage::block(Vec3::new(60.0, 40.0, 30.0), [3, 2, 2]).unwrap();
    let f = (0..c.faces.len()).find(|f| c.center(*f).z > 14.0 && c.center(*f).x > 15.0).unwrap();
    c.pull(&[f], Way::Out(12.0)).unwrap();
    let e = c.edges().into_iter().find(|e| { let (a, b) = (c.points[e.0 as usize], c.points[e.1 as usize]); a.z < -14.0 && b.z < -14.0 && a.y < -19.0 && b.y < -19.0 }).unwrap();
    c.sharpen(&[e], 0.6).unwrap();
    c
}

#[test]
fn a_form_is_a_solid_like_any_other() {
    let e = Engine::default();
    let mut p = Part::new("clay");
    let id = p.add(clay(&lump(), Blend::New));
    let b = fine(&e, &p);
    let v = volume(&b);
    assert!(v > 30000.0 && v < 72000.0, "{v}");
    // through the file, exactly
    let mut f = Project::new("t");
    f.add(What::Part(p.clone()));
    let text = f.write();
    assert!(text.starts_with("(cad-project 48 "), "{}", &text[..40]);
    assert_eq!(Project::read(&text).unwrap(), f);
    // it takes a hole and stands on another plane; a second form is cut out of it
    p.add(Does::Simple(Simple { shape: Outline::Circle, d: 6.0.into(), h: 100.0.into(), result: Blend::Cut, ..Default::default() }));
    let w = volume(&fine(&e, &p));
    assert!(v - w > 300.0 && v - w < 900.0, "{}", v - w);
    p.add(clay(&Cage::ball(20.0, 2).unwrap().moved(&kern_math::Transform::translation(Vec3::new(-15.0, 0.0, 14.0))), Blend::Cut));
    assert!(volume(&fine(&e, &p)) < w - 500.0);
    if let Does::Clay(c) = &mut p.step_mut(id).unwrap().does { c.on = On::Front; }
    fine(&e, &p);
}

#[test]
fn a_form_with_an_opening_is_a_surface() {
    let e = Engine::default();
    let mut p = Part::new("hood");
    let mut c = Cage::ball(40.0, 2).unwrap();
    let low: Vec<usize> = (0..c.faces.len()).filter(|f| c.center(*f).z < -8.0).collect();
    c.delete_faces(&low).unwrap();
    p.add(clay(&c, Blend::New));
    let b = fine(&e, &p);
    assert!(b.bodies.len() == 1 && b.bodies[0].body.sheet);
}

#[test]
fn what_is_missing_is_said() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let id = p.add(clay(&Cage::default(), Blend::New));
    assert!(why(&build(&e, &p), id).contains("no form yet"));
    let mut p = Part::new("t");
    let id = p.add(clay(&lump(), Blend::Cut));
    assert!(why(&build(&e, &p), id).contains("nothing to cut"));
}

#[test]
fn typed_lines_become_forms() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let say = |p: &Part, line: &str| { let b = build(&e, p); read(&e, p, &b, &write(&e, p, &b), line) };
    let Ok(Said::Part { part, .. }) = say(&p, "grip=form(box(60,40,30),n=[3,2,2]).pull(10,top).solid()") else { panic!("{:?}", say(&p, "grip=form(box(60,40,30),n=[3,2,2]).pull(10,top).solid()").err()) };
    p = *part;
    let v = volume(&fine(&e, &p));
    let Ok(Said::Part { part, .. }) = say(&p, "grip-=form(sphere(10)).at(0,0,20).solid()") else { panic!("{:?}", say(&p, "grip-=form(sphere(10)).at(0,0,20).solid()").err()) };
    assert!(volume(&fine(&e, &part)) < v);
    let err = |l: &str| say(&p, l).err().unwrap_or_else(|| panic!("{l} was taken"));
    assert!(err("a=form(box(9,9,9))").contains(".solid()"));
    println!("{}\n{}", err("a=form(box(9,9,9)).pull(3,edges=2).solid()").english(), err("a=form(box(9,9,9)).delete(top).solid()").english());
    assert!(err("a=form(box(9,9,9)).delete(top).solid()").contains("open"));
}
