//! Faces that are divided: by lines of a sketch, planes, faces and surfaces, what the parts are good for, and what is said when it does not work.
use app_doc::steps::*;
use app_doc::{At, Face, Key, Part, Project};
use app_engine::script::{Said, read, write};
use app_engine::{Built, Engine, Is, Order};
use app_sketch::{Point2, Sketch as Paper};
use kern_occt::Occt;
use kern_script::kernel::{FaceInfo, FaceKind};
use kern_script::{Kernel, Options, Runner};
use std::f64::consts::PI;

fn block(p: &mut Part, w: f64, l: f64, h: f64) -> u32 { p.add(Does::Simple(Simple { w: w.into(), l: l.into(), h: h.into(), ..Default::default() })) }
fn at(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
fn sketch(p: &mut Part, on: On, f: impl FnOnce(&mut Paper)) -> u32 { let mut s = Paper::new(); f(&mut s); p.add(Does::Sketch(Sketch { on, draw: Drawing(s), ..Default::default() })) }
fn built(p: &Part) -> Built { Engine::default().build(p, &Order::default()).unwrap() }
fn faces(b: &Built, f: impl Fn(&FaceInfo) -> bool) -> Vec<Face> { let s = &b.bodies[0]; s.body.faces().unwrap().iter().zip(s.faces.iter()).filter(|x| f(x.0)).map(|x| *x.1).collect() }
fn flat(f: &FaceInfo, x: f64, y: f64, z: f64) -> bool { matches!(f.kind, FaceKind::Flat { normal } if normal.dist(kern_math::Vec3::new(x, y, z)) < 1e-6) }
fn top(f: &FaceInfo) -> bool { flat(f, 0.0, 0.0, 1.0) }
fn curved(f: &FaceInfo) -> bool { !matches!(f.kind, FaceKind::Flat { .. }) }
fn areas(b: &Built, f: impl Fn(&FaceInfo) -> bool) -> Vec<f64> { let mut v: Vec<f64> = b.bodies[0].body.faces().unwrap().iter().filter(|x| f(x)).map(|f| f.area).collect(); v.sort_by(f64::total_cmp); v }
fn volume(b: &Built) -> f64 { b.bodies.iter().filter(|s| !s.body.sheet).map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
fn why(p: &Part) -> String { let b = built(p); let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!("it works") }; f.why.english().to_string() }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} instead of {b}"); }
/// No two faces have the same name, so that each can be chosen alone.
#[track_caller]
fn apart(b: &Built) { for s in &b.bodies { let mut l = s.faces.to_vec(); l.sort(); assert!(l.windows(2).all(|w| w[0] != w[1]), "{l:?}"); } }
/// Builds it, and holds it against its script and its file.
#[track_caller]
fn fine(p: &Part) -> (Built, String) {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{} ({:?})", s.name, s.does); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    let text = write(&e, p, &b).text();
    let r = Runner::new(Occt).run(&text, &Options::default());
    assert!(r.ok(), "{text}\n{r}");
    // the script divides the same faces into the same parts
    let of = |l: Vec<FaceInfo>| { let mut v: Vec<f64> = l.iter().map(|f| f.area).collect(); v.sort_by(f64::total_cmp); v };
    let ours = of(b.bodies.iter().filter(|s| !s.body.sheet).flat_map(|s| s.body.faces().unwrap().to_vec()).collect());
    let theirs = of(r.bodies.iter().flat_map(|x| x.1.iter()).filter(|b| !b.sheet).flat_map(|b| b.faces().unwrap().to_vec()).collect());
    assert_eq!(ours.len(), theirs.len(), "{text}");
    for (a, b) in ours.iter().zip(&theirs) { near(*a, *b); }
    let mut all = Project::new("t");
    all.add(app_doc::What::Part(p.clone()));
    let t = all.write();
    assert_eq!(Project::read(&t).unwrap(), all, "{t}");
    (b, text)
}

#[test]
fn a_circle_marks_a_part_that_can_be_used_alone() {
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let on = faces(&built(&p), top)[0];
    let k = sketch(&mut p, On::Face(on), |s| { s.circle(at(5.0, 2.0), 4.0).unwrap(); });
    p.add(Does::Score(Score { faces: vec![on], of: k, ..Default::default() }));
    let (b, text) = fine(&p);
    let v = areas(&b, top);
    assert!(v.len() == 2 && b.bodies[0].body.faces().unwrap().len() == 7, "{v:?}");
    near(v[0], PI * 16.0);
    near(volume(&b), 12000.0);
    assert!(text.contains(".score("), "{text}");
    // the round part rises, a boss, and then the rest sinks
    let part = |b: &Built, small: bool| faces(b, |f| top(f) && (f.area < 100.0) == small);
    let (inside, rest) = (part(&b, true), part(&b, false));
    assert!(inside.len() == 1 && rest.len() == 1 && inside[0] != rest[0]);
    let up = p.add(Does::Push(Push { faces: inside.clone(), d: 3.0.into() }));
    near(volume(&fine(&p).0), 12000.0 + PI * 48.0);
    p.set_value(&At::Step(up, Key::new("d")), -4.0).unwrap();
    near(volume(&fine(&p).0), 12000.0 - PI * 64.0);
    // the block gets higher and wider, and the part is still found
    p.set_value(&At::Step(1, Key::new("h")), 14.0).unwrap();
    p.set_value(&At::Step(1, Key::new("w")), 60.0).unwrap();
    near(volume(&fine(&p).0), 60.0 * 30.0 * 14.0 - PI * 64.0);
}

#[test]
fn lines_go_on_to_the_border() {
    let cut = |f: &dyn Fn(&mut Paper)| {
        let mut p = Part::new("t");
        block(&mut p, 40.0, 30.0, 10.0);
        let on = faces(&built(&p), top)[0];
        let k = sketch(&mut p, On::Face(on), f);
        p.add(Does::Score(Score { faces: vec![on], of: k, ..Default::default() }));
        let b = fine(&p).0;
        apart(&b);
        areas(&b, top)
    };
    // drawn over the border, up to it, and only a piece in the middle
    for (a, b) in [(-30.0, 30.0), (-20.0, 20.0), (-3.0, 5.0)] {
        let v = cut(&|s| { s.line(at(a, 5.0), at(b, 5.0)).unwrap(); });
        assert_eq!(v.len(), 2, "{a} {b}");
        near(v[0], 400.0);
    }
    // a T, whose stem ends on the bar, and a cross
    let v = cut(&|s| { s.line(at(-5.0, 0.0), at(5.0, 0.0)).unwrap(); s.line(at(0.0, 0.0), at(0.0, 4.0)).unwrap(); });
    assert_eq!(v.iter().map(|a| a.round()).collect::<Vec<_>>(), [300.0, 300.0, 600.0]);
    assert_eq!(cut(&|s| { s.line(at(-5.0, 0.0), at(5.0, 0.0)).unwrap(); s.line(at(0.0, -4.0), at(0.0, 4.0)).unwrap(); }).len(), 4);
    // an arc goes on straight from its ends
    assert_eq!(cut(&|s| { s.arc(at(0.0, 0.0), at(5.0, 0.0), at(-5.0, 0.0)).unwrap(); }).len(), 2);
}

#[test]
fn a_shaft_is_marked_all_around_or_on_one_side() {
    let mut p = Part::new("t");
    p.add(Does::Simple(Simple { shape: Outline::Circle, d: 20.0.into(), h: 30.0.into(), ..Default::default() }));
    let round = faces(&built(&p), curved);
    let k = sketch(&mut p, On::Front, |s| { s.circle(at(0.0, 15.0), 4.0).unwrap(); });
    let id = p.add(Does::Score(Score { faces: round.clone(), of: k, ..Default::default() }));
    apart(&built(&p));
    assert_eq!(areas(&fine(&p).0, curved).len(), 3);
    for flip in [false, true] {
        let Does::Score(q) = &mut p.step_mut(id).unwrap().does else { panic!() };
        (q.one, q.flip) = (true, flip);
        let b = fine(&p).0;
        assert_eq!(areas(&b, curved).len(), 2);
        // the part lies on the side it was asked for
        let small = b.bodies[0].body.faces().unwrap().iter().zip(b.bodies[0].faces.iter()).filter(|x| curved(x.0) && x.0.area < 100.0).map(|x| x.1.near).next().unwrap();
        assert_eq!(small[1] > 0.0, !flip, "{small:?}");
    }
    // a ring, by a plane
    p.remove(&[id, k]);
    let mid = p.add(Does::Plane(Plane { from: On::Top, d: 12.0.into(), ..Default::default() }));
    p.add(Does::Score(Score { faces: round, by: Some(On::Plane(mid)), ..Default::default() }));
    let (b, text) = fine(&p);
    let v = areas(&b, curved);
    near(v[0], PI * 20.0 * 12.0);
    assert!(text.contains(".score(Z,") && text.contains("pos=12"), "{text}");
}

#[test]
fn by_a_face_and_by_a_surface() {
    // the wall of the upper part goes on over the front of the lower one
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let on = faces(&built(&p), top)[0];
    p.add(Does::Simple(Simple { on: On::Face(on), w: 10.0.into(), l: 30.0.into(), h: 10.0.into(), result: Blend::Join, ..Default::default() }));
    let b = built(&p);
    let wall = faces(&b, |f| flat(f, 1.0, 0.0, 0.0) && f.area < 301.0);
    let front = faces(&b, |f| flat(f, 0.0, -1.0, 0.0));
    let wall = *wall.iter().max_by(|a, b| a.near[2].total_cmp(&b.near[2])).unwrap();
    let was = b.bodies[0].body.faces().unwrap().len();
    p.add(Does::Score(Score { faces: front, by: Some(On::Face(wall)), ..Default::default() }));
    assert_eq!(fine(&p).0.bodies[0].body.faces().unwrap().len(), was + 1);
    // a bent surface
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let on = faces(&built(&p), top)[0];
    let k = sketch(&mut p, On::Top, |s| { s.circle(at(20.0, 0.0), 8.0).unwrap(); });
    let tube = p.add(Does::Extrude(Extrude { of: k, h: 30.0.into(), result: Blend::Skin, ..Default::default() }));
    p.add(Does::Score(Score { faces: vec![on], with: Some(app_doc::Body { step: tube, piece: 0 }), ..Default::default() }));
    let b = fine(&p).0;
    near(areas(&b, |f| top(f) && f.area < 150.0)[0], PI * 32.0);
    assert_eq!(b.bodies.len(), 2);
}

#[test]
fn later_steps_keep_the_lines() {
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let on = faces(&built(&p), top)[0];
    let k = sketch(&mut p, On::Face(on), |s| { s.line(at(0.0, -20.0), at(0.0, 20.0)).unwrap(); });
    p.add(Does::Score(Score { faces: vec![on], of: k, ..Default::default() }));
    let half = faces(&built(&p), top)[0];
    // a hole in one half, a round on an upright edge, a copy, and another size
    p.add(Does::Hole(Hole { on: On::Face(half), spots: vec![Spot { x: 10.0.into(), ..Default::default() }], fit: Fit::Plain, head: Head::None, d: 4.0.into(), ..Default::default() }));
    assert_eq!(areas(&fine(&p).0, top).len(), 2);
    p.add(Does::Move(Move { bodies: vec![app_doc::Body { step: 1, piece: 0 }], size: 200.0.into(), ..Default::default() }));
    assert_eq!(areas(&fine(&p).0, top).len(), 2);
    p.add(Does::Mirror(Mirror { bodies: vec![app_doc::Body { step: 1, piece: 0 }], about: On::Right, ..Default::default() }));
    assert!(volume(&built(&p)) > 0.0);
}

#[test]
fn typed_in_the_console() {
    let run = |lines: &[&str]| {
        let mut p = Part::new("t");
        for l in lines {
            let e = Engine::default();
            let b = e.build(&p, &Order::default()).unwrap();
            match read(&e, &p, &b, &write(&e, &p, &b), l) { Ok(Said::Part { part, .. }) => p = *part, Ok(_) => panic!("{l} makes nothing"), Err(e) => return Err(e) }
        }
        Ok(fine(&p).0.bodies[0].body.faces().unwrap().len())
    };
    assert_eq!(run(&["b=box(40,30,10)", "b.score(circle(5),top)"]), Ok(7));
    assert_eq!(run(&["b=box(40,30,10)", "b.score(rect(8,8).at(3,2,10),top)"]), Ok(7));
    assert_eq!(run(&["b=box(40,30,10)", "b.score(Z,front,pos=5)"]), Ok(7));
    assert_eq!(run(&["b=box(40,30,10)", "b.faces(front or back).score(X)"]), Ok(8));
    assert_eq!(run(&["b=box(40,30,10)", "b+=box(10,30,10).at(0,0,10)", "b.score(b.faces(right,z=20),front)"]).is_ok(), false);
    for (l, say) in [("b.score()", "b.score("), ("b.score(circle(5))", "Which faces"), ("b.score(circle(5),nothing)", "nothing")] { let e = run(&["b=box(40,30,10)", l]).unwrap_err(); assert!(e.contains(say), "{e:?}"); }
}

#[test]
fn what_does_not_work_is_said() {
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let on = faces(&built(&p), top);
    let far = sketch(&mut p, On::Top, |s| { s.circle(at(100.0, 0.0), 4.0).unwrap(); });
    let inside = sketch(&mut p, On::Top, |s| { s.circle(at(0.0, 0.0), 4.0).unwrap(); });
    let with = |q: Score| { let mut p = p.clone(); p.add(Does::Score(q)); why(&p) };
    assert_eq!(with(Score::default()), "Pick the faces first");
    assert_eq!(with(Score { faces: on.clone(), ..Default::default() }), "Pick what divides them: lines of a sketch, a plane, a face or a surface");
    assert_eq!(with(Score { faces: on.clone(), of: far, ..Default::default() }), "The lines do not cross these faces");
    assert_eq!(with(Score { faces: on.clone(), by: Some(On::Top), ..Default::default() }), "The plane does not cross these faces");
    // from the ground down there is nothing; the other way is offered
    let mut q = p.clone();
    q.add(Does::Score(Score { faces: on, of: inside, one: true, ..Default::default() }));
    let b = built(&q);
    let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!() };
    assert_eq!(f.fixes[0].say, "Other way");
    f.fixes[0].apply(&mut q).unwrap();
    assert_eq!(areas(&fine(&q).0, top).len(), 2);
}

#[test]
fn parts_keep_their_names() {
    // two circles and a line across; the named parts stay the same ones when the lines are moved a little
    let make = |x: f64, w: f64| {
        let mut p = Part::new("t");
        block(&mut p, w, 30.0, 10.0);
        let on = faces(&built(&p), top)[0];
        let k = sketch(&mut p, On::Face(on), |s| { s.circle(at(-8.0 + x, 2.0), 3.0).unwrap(); s.circle(at(8.0 + x, 2.0), 4.0).unwrap(); s.line(at(-40.0, -6.0 + x), at(40.0, -6.0 + x)).unwrap(); });
        p.add(Does::Score(Score { faces: vec![on], of: k, ..Default::default() }));
        let b = fine(&p).0;
        apart(&b);
        // from small to large: the first circle, the second one, below the line, the rest
        let mut v: Vec<(f64, Face)> = b.bodies[0].body.faces().unwrap().iter().zip(b.bodies[0].faces.iter()).filter(|x| top(x.0)).map(|x| (x.0.area, *x.1)).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        (v.into_iter().map(|x| x.1).collect::<Vec<_>>(), on)
    };
    let (a, on) = make(0.0, 40.0);
    assert_eq!(a.len(), 4);
    assert!(a[2..].contains(&on));
    assert_eq!(make(0.5, 40.0).0, a);
    assert_eq!(make(-1.0, 50.0).0, a);
    // a part is divided once more
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let on = faces(&built(&p), top)[0];
    let k = sketch(&mut p, On::Face(on), |s| { s.circle(at(0.0, 0.0), 8.0).unwrap(); });
    p.add(Does::Score(Score { faces: vec![on], of: k, ..Default::default() }));
    let disc = faces(&built(&p), |f| top(f) && f.area < 300.0)[0];
    p.add(Does::Score(Score { faces: vec![disc], by: Some(On::Right), ..Default::default() }));
    let v = areas(&fine(&p).0, top);
    assert_eq!(v.len(), 3);
    near(v[0], PI * 32.0);
}
