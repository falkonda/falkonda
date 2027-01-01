//! Meshes as steps: made of a solid, read from a file, repaired, made lighter, smoothed, cut and joined with solids, and made solid again.
use app_doc::steps::*;
use app_doc::{Body, Part, Project, What};
use app_engine::script::{Said, read, write};
use app_engine::{Built, Engine, Is, Order};
use kern_occt::kern_mesh::{Mesh, pack};
use kern_occt::{Occt, kern_mesh};
use kern_script::Kernel;
use std::f64::consts::PI;

mod common;

fn built(p: &Part) -> Built { Engine::default().build(p, &Order::default()).unwrap() }
fn body(step: u32) -> Body { Body { step, piece: 0 } }
fn block(q: &mut Part, w: f64, l: f64, h: f64, result: Blend) -> u32 { q.add(Does::Simple(Simple { shape: Outline::Rect, w: w.into(), l: l.into(), h: h.into(), result, ..Default::default() })) }
fn post(q: &mut Part, d: f64, h: f64, result: Blend) -> u32 { q.add(Does::Simple(Simple { shape: Outline::Circle, d: d.into(), h: h.into(), flip: result == Blend::Cut, result, ..Default::default() })) }
#[track_caller]
fn why(p: &Part) -> String { let b = built(p); let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!("it works") }; f.why.english().to_string() }

/// Builds it, holds it against its script and its file, and gives the volume of each body.
#[track_caller]
fn fine(q: &Part) -> Vec<f64> {
    let e = Engine::default();
    let b = e.build(q, &Order::default()).unwrap();
    for s in &b.steps { assert!(matches!(s.is, Is::Fine), "{:?}", s.is); }
    let volumes = |l: Vec<&kern_occt::Body>| -> Vec<f64> { let mut v: Vec<f64> = l.into_iter().map(|b| Occt.mass(b).unwrap().volume).collect(); v.sort_by(f64::total_cmp); v };
    let own = volumes(b.bodies.iter().map(|s| &s.body).collect());
    // the file says the same
    let mut all = Project::new("t");
    all.add(What::Part(q.clone()));
    let text = all.write();
    assert!(text.starts_with("(cad-project 50 "), "{}", &text[..40]);
    let back = Project::read(&text).unwrap();
    assert_eq!(back, all);
    // and so does the script
    common::said(&e, q, &b);
    own
}
#[track_caller]
fn near(a: f64, b: f64, rel: f64) { assert!((a - b).abs() < rel * b, "{a} instead of {b}"); }

fn file(m: &[&Mesh]) -> Does { Does::File(File { name: "scan.stl".into(), data: std::sync::Arc::new(MESH.to_string() + &m.iter().map(|m| pack(m) + "\n").collect::<String>()), seen: true }) }
fn cube() -> Mesh { let mut q = Part::new("t"); let a = block(&mut q, 20., 20., 20., Blend::New); q.add(Does::Meshed(Meshed { bodies: vec![body(a)], act: Netting::Make, ..Default::default() })); (**built(&q).bodies[0].body.mesh().unwrap()).clone() }

#[test]
fn a_solid_as_a_mesh() {
    let mut q = Part::new("t");
    let a = post(&mut q, 20., 10., Blend::New);
    q.add(Does::Meshed(Meshed { bodies: vec![body(a)], act: Netting::Make, off: 0.01.into(), ..Default::default() }));
    near(fine(&q)[0], PI * 1000., 3e-3);
    // cut and joined with solids, all of it stays a mesh
    post(&mut q, 5., 50., Blend::Cut);
    near(fine(&q)[0], PI * (100. - 6.25) * 10., 5e-3);
    block(&mut q, 40., 5., 5., Blend::Join);
    let b = built(&q);
    assert!(b.bodies.len() == 1 && b.bodies[0].body.mesh().is_some_and(|m| m.is_closed()));
    fine(&q);
    // a plane cuts it in two
    let one = q.clone();
    q.add(Does::Split(Split { bodies: vec![body(a)], by: On::Right, ..Default::default() }));
    let v = fine(&q);
    assert!(v.len() == 2 && (v[0] + v[1] - fine(&one)[0]).abs() < 1e-6, "{v:?}");
}

#[test]
fn a_broken_file_is_repaired() {
    let mut m = cube();
    m.t.remove(3);
    let l = m.t.len() - 1;
    m.t[l].swap(0, 1);
    let mut q = Part::new("t");
    let f = q.add(file(&[&m, &cube().moved(&kern_math::Transform::translation(kern_math::Vec3::new(50., 0., 0.)))]));
    let b = built(&q);
    assert_eq!(b.bodies.len(), 2);
    assert!(b.bodies[0].body.sheet && !b.bodies[1].body.sheet);
    // before that nothing is cut from it
    let mut bad = q.clone();
    bad.add(Does::Combine(Combine { to: vec![body(f)], with: vec![Body { step: f, piece: 1 }], result: Blend::Cut, keep: false }));
    assert!(why(&bad).contains("Repair mesh"), "{}", why(&bad));
    q.add(Does::Meshed(Meshed { bodies: vec![body(f), Body { step: f, piece: 1 }], ..Default::default() }));
    for v in fine(&q) { near(v, 8000., 1e-9); }
    // as a solid it has six faces again
    q.add(Does::Meshed(Meshed { bodies: vec![body(f), Body { step: f, piece: 1 }], act: Netting::Solid, ..Default::default() }));
    let b = built(&q);
    let s = b.bodies.iter().find(|s| s.id.step == f && s.id.piece == 0).unwrap();
    assert!(s.body.mesh().is_none() && s.body.faces().unwrap().len() == 6, "{}", s.body.faces().unwrap().len());
    fine(&q);
}

#[test]
fn lighter_and_smoother() {
    let mut q = Part::new("t");
    let a = q.add(Does::Solid(Solid { shape: Round3::Ball, d: 40.0.into(), ..Default::default() }));
    q.add(Does::Meshed(Meshed { bodies: vec![body(a)], act: Netting::Make, off: 0.01.into(), ..Default::default() }));
    let was = built(&q).bodies[0].body.mesh().unwrap().clone();
    q.add(Does::Meshed(Meshed { bodies: vec![body(a)], act: Netting::Fewer, n: 500.0.into(), ..Default::default() }));
    let now = built(&q).bodies[0].body.mesh().unwrap().clone();
    assert!(was.t.len() > 2000 && (400..=500).contains(&now.t.len()), "{} {}", was.t.len(), now.t.len());
    assert!(kern_mesh::off(&was, &now).most < 0.5);
    fine(&q);
    q.add(Does::Meshed(Meshed { bodies: vec![body(a)], act: Netting::Calm, most: Some(0.2.into()), ..Default::default() }));
    near(fine(&q)[0], 4. / 3. * PI * 8000., 3e-2);
}

#[test]
fn it_says_what_a_mesh_cannot_do() {
    let mut q = Part::new("t");
    let a = block(&mut q, 20., 20., 20., Blend::New);
    let mut bad = q.clone();
    bad.add(Does::Meshed(Meshed { bodies: vec![body(a)], ..Default::default() }));
    assert!(why(&bad).contains("Convert to mesh"), "{}", why(&bad));
    q.add(Does::Meshed(Meshed { bodies: vec![body(a)], act: Netting::Make, ..Default::default() }));
    let mut bad = q.clone();
    bad.add(Does::Meshed(Meshed { bodies: vec![body(a)], act: Netting::Make, ..Default::default() }));
    assert!(why(&bad).contains("already"), "{}", why(&bad));
    let b = built(&q);
    let f = b.bodies[0].faces[0];
    for d in [Does::Round(Round { at: vec![Pick::Face(f)], ..Default::default() }), Does::Shell(Shell { open: vec![f], ..Default::default() }), Does::Draft(Draft { faces: vec![f], ..Default::default() }), Does::Erase(Erase { faces: vec![f] }), Does::Push(Push { faces: vec![f], d: 1.0.into() }),
        Does::Thicken(Thicken { bodies: vec![body(a)], ..Default::default() }), Does::Sheet(Sheet { faces: vec![f], ..Default::default() }), Does::Thread(Thread { on: vec![f], ..Default::default() }), Does::Sketch(Sketch { on: On::Face(f), ..Default::default() })] {
        let mut bad = q.clone();
        bad.add(d.clone());
        let w = why(&bad);
        println!("{w}");
        assert!(!w.contains("panic") && w.len() > 10, "{d:?}: {w}");
    }
}

#[test]
fn typed_as_a_line() {
    let mut q = Part::new("t");
    for l in ["b=box(20,20,20)", "b.mesh(off=0.02)", "b.repair(holes=5)", "b.reduce(12)", "b.smooth(0.2,most=0.1)"] {
        let e = Engine::default();
        let b = e.build(&q, &Order::default()).unwrap();
        match read(&e, &q, &b, &write(&e, &q, &b), l) { Ok(Said::Part { part, .. }) => q = *part, Ok(_) => panic!("{l} makes nothing"), Err(e) => panic!("{l}: {}", e.english()) }
    }
    near(fine(&q)[0], 8000., 1e-6);
}
