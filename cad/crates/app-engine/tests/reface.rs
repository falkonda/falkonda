//! Faces that are deleted, and faces that give way to another one: in a part, in its script, and when it does not work.
use app_doc::steps::*;
use app_doc::{Part, Project};
use app_engine::script::{Said, read, write};
use app_engine::{Built, Engine, Is, Order};
use kern_occt::Occt;
use kern_script::kernel::{FaceInfo, FaceKind};
use kern_script::{Kernel, Options, Runner};
use std::f64::consts::PI;

fn block(p: &mut Part, w: f64, l: f64, h: f64) -> u32 { p.add(Does::Simple(Simple { w: w.into(), l: l.into(), h: h.into(), ..Default::default() })) }
fn faces(b: &Built, body: usize, f: impl Fn(&FaceInfo) -> bool) -> Vec<app_doc::Face> { let s = &b.bodies[body]; s.body.faces().unwrap().iter().zip(s.faces.iter()).filter(|x| f(x.0)).map(|x| *x.1).collect() }
fn built(p: &Part) -> Built { Engine::default().build(p, &Order::default()).unwrap() }
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
fn why(p: &Part) -> String { let b = built(p); let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!("it works") }; f.why.english().to_string() }
fn curved(f: &FaceInfo) -> bool { !matches!(f.kind, FaceKind::Flat { .. }) }
fn top(f: &FaceInfo) -> bool { matches!(f.kind, FaceKind::Flat { normal } if normal.z > 0.9) }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-7 * b.abs().max(1.0), "{a} instead of {b}"); }
/// Builds it, and holds the shape against that of its script and of its file. Gives the script too.
#[track_caller]
fn fine(p: &Part) -> (Built, String) {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{} ({:?})", s.name, s.does); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    let text = write(&e, p, &b).text();
    let r = Runner::new(Occt).run(&text, &Options::default());
    assert!(r.ok(), "{text}\n{r}");
    near(r.bodies.iter().flat_map(|x| x.1.iter()).map(|b| Occt.mass(b).unwrap().volume).sum(), volume(&b));
    let mut all = Project::new("t");
    all.add(app_doc::What::Part(p.clone()));
    let t = all.write();
    assert_eq!(Project::read(&t).unwrap(), all, "{t}");
    (b, text)
}
/// Types lines one after the other, as in the console.
#[track_caller]
fn typed(lines: &[&str]) -> Part {
    let mut p = Part::new("t");
    for l in lines {
        let e = Engine::default();
        let b = e.build(&p, &Order::default()).unwrap();
        match read(&e, &p, &b, &write(&e, &p, &b), l) { Ok(Said::Part { part, .. }) => p = *part, Ok(_) => panic!("{l} makes nothing"), Err(e) => panic!("{l}: {e:?}") }
    }
    p
}

#[test]
fn a_deleted_hole_and_a_deleted_round() {
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let on = faces(&built(&p), 0, top)[0];
    p.add(Does::Hole(Hole { on: On::Face(on), spots: vec![Spot::default()], ..Default::default() }));
    let at = faces(&built(&p), 0, curved);
    assert!(!at.is_empty() && volume(&built(&p)) < 12000.0);
    // without its bore the seat becomes a blind pocket, 8 mm wide and 4.4 deep
    let side = |s: app_doc::Side| at.iter().copied().filter(|f| f.side == s).collect::<Vec<_>>();
    let mut q = p.clone();
    q.add(Does::Erase(Erase { faces: side(app_doc::Side::Bore) }));
    near(volume(&fine(&q).0), 12000.0 - PI * 16.0 * 4.4);
    // the wall of the seat cannot go alone, and one click takes the rest as well
    p.add(Does::Erase(Erase { faces: side(app_doc::Side::Seat) }));
    let b = built(&p);
    let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!("one face of a hole cannot go alone") };
    assert_eq!((f.why.english(), f.fixes[0].say.english()), ("The faces around cannot close the gap", "Take all its 3 faces"));
    f.fixes[0].apply(&mut p).unwrap();
    let (b, text) = fine(&p);
    near(volume(&b), 12000.0);
    assert!(text.contains(".remove("), "{text}");
    // the faces around keep their names, so later steps still find them
    assert_eq!(faces(&b, 0, top)[0], on);
    p.add(Does::Round(Round { at: vec![Pick::Face(on)], r: 2.0.into(), ..Default::default() }));
    let at = faces(&fine(&p).0, 0, curved);
    p.add(Does::Erase(Erase { faces: at }));
    near(volume(&fine(&p).0), 12000.0);
}

#[test]
fn a_replaced_face_meets_a_plane_or_another_face() {
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let at = faces(&built(&p), 0, top);
    let plane = p.add(Does::Plane(Plane { d: 25.0.into(), angle: 10.0.into(), ..Default::default() }));
    let mut q = p.clone();
    q.add(Does::Swap(Swap { faces: at.clone(), by: Some(On::Plane(plane)) }));
    let (b, text) = fine(&q);
    near(volume(&b), 40.0 * 30.0 * 25.0);
    assert!(text.contains(".replace(rect(1,1)"), "{text}");
    // the new face belongs to this step, and a later one finds it
    let new = faces(&b, 0, |f| f.bounds.max.z > 25.0 && f.bounds.min.z > 15.0);
    assert_eq!(new[0].step, q.steps.last().unwrap().id);
    q.add(Does::Round(Round { at: vec![Pick::Face(new[0])], r: 1.0.into(), ..Default::default() }));
    fine(&q);
    // up to a ball above, which stays a body of its own
    p.add(Does::Solid(Solid { shape: Round3::Ball, d: 80.0.into(), z: 60.0.into(), result: Blend::New, ..Default::default() }));
    let b = built(&p);
    let ball = faces(&b, 1, |_| true)[0];
    let was = volume(&b) - 12000.0;
    p.add(Does::Swap(Swap { faces: at, by: Some(On::Face(ball)) }));
    let (b, text) = fine(&p);
    assert!(volume(&b) - was > 1200.0 * 20.0 && volume(&b) - was < 1200.0 * 30.0, "{}", volume(&b) - was);
    assert!(text.contains(".faces("), "{text}");
}

#[test]
fn faces_move_out_and_in() {
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let on = faces(&built(&p), 0, top)[0];
    p.add(Does::Hole(Hole { on: On::Face(on), spots: vec![Spot::default()], fit: Fit::Plain, head: Head::None, d: 6.0.into(), ..Default::default() }));
    p.add(Does::Push(Push { faces: vec![on], d: 5.0.into() }));
    let (b, text) = fine(&p);
    near(volume(&b), 15.0 * (1200.0 - PI * 9.0));
    assert!(text.contains(".offset(5,"), "{text}");
    // the moved face keeps its name, and the bore gets wider
    assert_eq!(faces(&b, 0, top)[0], on);
    p.add(Does::Push(Push { faces: faces(&b, 0, curved), d: (-1.5).into() }));
    let (b, text) = fine(&p);
    near(volume(&b), 15.0 * (1200.0 - PI * 20.25));
    assert!(text.contains(".offset(-1.5,"), "{text}");
    // a round goes along, and one that comes later finds its face
    p.add(Does::Round(Round { at: vec![Pick::Face(on)], r: 1.0.into(), ..Default::default() }));
    let was = volume(&fine(&p).0);
    let id = p.add(Does::Push(Push { faces: vec![on], d: 3.0.into() }));
    near(volume(&fine(&p).0), was + 3.0 * (1200.0 - PI * 20.25));
    // nothing moves by nothing
    p.set_value(&app_doc::At::Step(id, app_doc::Key::new("d")), 0.0).unwrap();
    near(volume(&built(&p)), was);
}

#[test]
fn a_face_that_moves_too_far_says_how_far_it_can() {
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let on = faces(&built(&p), 0, top);
    p.add(Does::Push(Push { faces: on, d: (-12.0).into() }));
    let b = built(&p);
    let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!("there would be nothing left") };
    println!("{:?} / {:?}", f.why, f.fixes[0].say);
    f.fixes[0].apply(&mut p).unwrap();
    assert!(volume(&fine(&p).0) < 1200.0);
}

#[test]
fn typed_in_the_console() {
    let v = |l: &[&str]| volume(&fine(&typed(l)).0);
    near(v(&["b=box(40,30,10)", "b.hole(6)", "b.remove(round)"]), 12000.0);
    near(v(&["b=box(40,30,10)", "b.fillet(2,Z)", "b.faces(round).remove()"]), 12000.0);
    near(v(&["b=box(40,30,10)", "b.replace(rect(1,1).at(0,0,15),top)"]), 18000.0);
    near(v(&["b=box(40,30,10)", "c=box(5,5,5).at(100,0,20)", "b.replace(c.faces(bottom),top)"]), 24125.0);
    near(v(&["b=box(40,30,10)", "b.offset(5,top)"]), 18000.0);
    near(v(&["b=box(40,30,10)", "b.faces(top).offset(-5)"]), 6000.0);
    near(v(&["b=box(40,30,10)", "b.offset(1)"]), 42.0 * 32.0 * 12.0);
    let p = typed(&["b=box(40,30,10)"]);
    let e = Engine::default();
    let b = e.build(&p, &Order::default()).unwrap();
    let no = |l: &str| read(&e, &p, &b, &write(&e, &p, &b), l).err().unwrap();
    println!("{:?}\n{:?}\n{:?}\n{:?}", no("b.offset(top)"), no("b.remove()"), no("b.replace()"), no("b.replace(b.faces(Z),top)"));
}

#[test]
fn what_does_not_work_is_said() {
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let at = faces(&built(&p), 0, top);
    let with = |d: Does| { let mut q = p.clone(); q.add(d); why(&q) };
    assert_eq!(with(Does::Erase(Erase::default())), "Pick the faces first");
    assert_eq!(with(Does::Push(Push::default())), "Pick the faces first");
    assert_eq!(with(Does::Erase(Erase { faces: at.clone() })), "The faces around cannot close the gap");
    assert_eq!(with(Does::Swap(Swap { faces: at.clone(), by: None })), "Pick the face or plane that takes their place");
    assert_eq!(with(Does::Swap(Swap { faces: at.clone(), by: Some(On::Face(at[0])) })), "A face cannot take its own place. Pick another one");
    assert_eq!(with(Does::Swap(Swap { faces: at, by: Some(On::Right) })), "The new face stands upright on the old one");
}
