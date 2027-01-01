//! Curves where two things meet: two sketches, faces, planes and surfaces, what is led along them, and what is said when they do not.
use app_doc::steps::*;
use app_doc::{Body, Face, Part, Project};
use app_engine::script::write;
use app_engine::{Built, Engine, Is, Order};
use app_sketch::{Place, Point2, Sketch as Paper};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::kernel::{FaceInfo, FaceKind, Path, Seg3};
use kern_script::{Kernel, Options, Runner};

fn at(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
fn sketch(p: &mut Part, on: On, f: impl FnOnce(&mut Paper)) -> u32 { let mut s = Paper::new(); f(&mut s); p.add(Does::Sketch(Sketch { on, draw: Drawing(s), ..Default::default() })) }
fn pipe(p: &mut Part, on: On, d: f64, h: f64, result: Blend) -> u32 { p.add(Does::Simple(Simple { on, shape: Outline::Circle, d: d.into(), h: h.into(), to: To::Both, result, ..Default::default() })) }
fn built(p: &Part) -> Built { Engine::default().build(p, &Order::default()).unwrap() }
fn faces(b: &Built, f: impl Fn(&FaceInfo) -> bool) -> Vec<Face> { b.bodies.iter().flat_map(|s| s.body.faces().unwrap().iter().zip(s.faces.iter()).filter(|x| f(x.0)).map(|x| *x.1).collect::<Vec<_>>()).collect() }
fn curved(f: &FaceInfo) -> bool { !matches!(f.kind, FaceKind::Flat { .. }) }
fn why(p: &Part) -> String { let b = built(p); let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!("it works") }; f.why.english().to_string() }
fn lines(of: u32) -> Party { Party { of, ..Default::default() } }
fn skin(faces: Vec<Face>) -> Party { Party { faces, ..Default::default() } }
fn plane(on: On) -> Party { Party { by: Some(on), ..Default::default() } }
fn meet(p: &mut Part, a: Party, b: Party) -> u32 { p.add(Does::Meet(Meet { a, b, which: 0 })) }
fn way(b: &Built, id: u32) -> Path { b.step(id).unwrap().did.way.clone().unwrap() }
fn places(p: &Path) -> Vec<Vec3> {
    p.segs.iter().flat_map(|s| match s { Seg3::Line { a, b } => vec![*a, *b], Seg3::Arc { a, mid, b } => vec![*a, *mid, *b], Seg3::Nurbs(c) => c.points(16), _ => panic!("{s:?}") }).collect()
}
fn closed(p: &Path) -> bool { let l = places(p); l[0].dist(l[l.len() - 1]) < 1e-6 }
/// Builds it, and holds it against its script and its file.
#[track_caller]
fn fine(p: &Part) -> (Built, String) {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{} ({:?})", s.name, s.does); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    let text = write(&e, p, &b).text();
    let r = Runner::new(Occt).run(&text, &Options::default());
    if !b.bodies.is_empty() { assert!(r.ok(), "{text}\n{r}"); }
    let sum = |l: Vec<f64>| l.iter().sum::<f64>();
    let ours = sum(b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).collect());
    let theirs = sum(r.bodies.iter().flat_map(|x| x.1.iter()).map(|b| Occt.mass(b).unwrap().volume).collect());
    assert!((ours - theirs).abs() < 1e-6 * ours.max(1.0), "{ours} {theirs}\n{text}");
    let mut all = Project::new("t");
    all.add(app_doc::What::Part(p.clone()));
    let t = all.write();
    assert_eq!(Project::read(&t).unwrap(), all, "{t}");
    (b, text)
}

#[test]
fn two_sketches_make_the_curve_they_are_views_of() {
    let mut p = Part::new("t");
    // from above it swings, from the front it is an arc of a circle
    let a = sketch(&mut p, On::Top, |s| { let l: Vec<Place> = [[0.0, 0.0], [15.0, 8.0], [30.0, -6.0], [50.0, 4.0]].map(Into::into).to_vec(); s.spline(&l, false).unwrap(); });
    let b = sketch(&mut p, On::Front, |s| { s.arc([25.0, -20.0], [55.0, 10.0], [-5.0, 10.0]).unwrap(); });
    let m = meet(&mut p, lines(a), lines(b));
    p.add(Does::Sweep(Sweep { along: m, wire: Some(3.0.into()), ..Default::default() }));
    let (b, text) = fine(&p);
    assert!(text.contains("# Intersection curve: where Sketch meets Sketch 2"), "{text}");
    let w = way(&b, m);
    assert_eq!(w.segs.len(), 1);
    let l = places(&w);
    let r = 30f64.hypot(30.0);
    for q in &l { assert!(((q.x - 25.0).hypot(q.z + 20.0) - r).abs() < 1e-6, "{q:?}"); }
    let mut e = [l[0].x, l[l.len() - 1].x];
    e.sort_by(f64::total_cmp);
    assert!(e[0].abs() < 1e-6 && (e[1] - 50.0).abs() < 1e-6, "{e:?}");
    // the smooth curve of the first sketch goes through its points, so its view from above does as well
    for q in [at(15.0, 8.0), at(30.0, -6.0)] { let d = app_engine::smooth(&l).iter().map(|v| (v.x - q.x).hypot(v.y - q.y)).fold(f64::INFINITY, f64::min); assert!(d < 0.6, "{d}"); }
    assert_eq!(b.step(m).unwrap().did.choice.len(), 1);
}

#[test]
fn sketches_far_apart_and_at_an_angle_still_meet() {
    for (d, tilt) in [(0.0, 0.0), (400.0, 0.0), (-250.0, 20.0)] {
        let mut p = Part::new("t");
        let h = p.add(Does::Plane(Plane { from: On::Front, d: d.into(), about: Axis::X, angle: Num::from(tilt), ..Default::default() }));
        let a = sketch(&mut p, On::Top, |s| { s.circle(at(0.0, 0.0), 20.0).unwrap(); });
        let b = sketch(&mut p, On::Plane(h), |s| { s.line([-40.0, 5.0], [40.0, 25.0]).unwrap(); });
        let m = meet(&mut p, lines(a), lines(b));
        let (b, _) = fine(&p);
        let w = way(&b, m);
        assert!(closed(&w), "{d} {tilt}");
        for q in places(&w) { assert!((q.x.hypot(q.y) - 20.0).abs() < 1e-6, "{q:?}"); }
    }
}

#[test]
fn a_bead_goes_around_where_two_pipes_meet() {
    let mut p = Part::new("t");
    let a = pipe(&mut p, On::Top, 30.0, 100.0, Blend::New);
    let c = pipe(&mut p, On::Front, 18.0, 100.0, Blend::New);
    let b = built(&p);
    let of = |id: u32| faces(&b, |f| curved(f)).into_iter().filter(|f| f.step == id).collect::<Vec<_>>();
    let m = meet(&mut p, skin(of(a)), skin(of(c)));
    let bead = p.add(Does::Sweep(Sweep { along: m, wire: Some(2.0.into()), result: Blend::New, ..Default::default() }));
    let (b, _) = fine(&p);
    assert_eq!(b.step(m).unwrap().did.choice.len(), 2);
    let first = places(&way(&b, m));
    assert!(closed(&way(&b, m)));
    for q in &first { assert!((q.x.hypot(q.y) - 15.0).abs() < 1e-6 && (q.x.hypot(q.z) - 9.0).abs() < 1e-6, "{q:?}"); }
    // the other one lies on the other side
    if let Does::Meet(q) = &mut p.step_mut(m).unwrap().does { q.which = 1; }
    let (b, _) = fine(&p);
    let other = places(&way(&b, m));
    assert!(first[0].y * other[0].y < 0.0);
    // a longer pipe leaves both in their places
    if let Does::Simple(q) = &mut p.step_mut(a).unwrap().does { q.h = 140.0.into(); }
    let (b, _) = fine(&p);
    assert!(places(&way(&b, m))[0].y * other[0].y > 0.0);
    // with only one left that one is taken, and it says so
    if let Does::Meet(q) = &mut p.step_mut(m).unwrap().does { q.which = 7; }
    let b = built(&p);
    assert!(b.step(m).unwrap().remarks.iter().any(|r| r.why.contains("only 2 curves")), "{:?}", b.step(m).unwrap().remarks);
    // and the pipe cannot go without the curve and the bead
    let mut q = p.clone();
    q.remove(&[c]);
    assert!(q.step(m).is_none() && q.step(bead).is_none() && q.step(a).is_some());
}

#[test]
fn a_plane_and_an_edge_give_exact_lines() {
    let mut p = Part::new("t");
    pipe(&mut p, On::Top, 20.0, 60.0, Blend::New);
    let h = p.add(Does::Plane(Plane { d: 0.0.into(), angle: 40.0.into(), ..Default::default() }));
    let round = faces(&built(&p), curved);
    let m = meet(&mut p, skin(round.clone()), plane(On::Plane(h)));
    let n = meet(&mut p, skin(round), plane(On::Top));
    let (b, _) = fine(&p);
    assert!(closed(&way(&b, m)));
    assert!(closed(&way(&b, n)) && way(&b, n).segs.iter().all(|s| matches!(s, Seg3::Arc { .. })));
    // a face and the one beside it: the edge between them
    let top = faces(&b, |f| matches!(f.kind, FaceKind::Flat { normal } if normal.z > 0.9));
    let side = faces(&b, curved);
    let e = meet(&mut p, skin(side), plane(On::Face(top[0])));
    let (b, _) = fine(&p);
    let l = places(&way(&b, e));
    assert!(l.iter().all(|q| (q.z - 30.0).abs() < 1e-9 && (q.x.hypot(q.y) - 10.0).abs() < 1e-9));
    assert!(closed(&way(&b, e)) && way(&b, e).segs.iter().all(|s| matches!(s, Seg3::Arc { .. })));
}

#[test]
fn a_sketch_is_put_onto_a_surface() {
    let mut p = Part::new("t");
    let k = sketch(&mut p, On::Front, |s| { let l: Vec<Place> = [[-30.0, 0.0], [-10.0, 6.0], [10.0, -4.0], [30.0, 3.0]].map(Into::into).to_vec(); s.spline(&l, false).unwrap(); });
    let w = p.add(Does::Extrude(Extrude { of: k, h: 60.0.into(), to: To::Both, result: Blend::Skin, ..Default::default() }));
    let c = sketch(&mut p, On::Top, |s| { s.circle(at(2.0, 3.0), 12.0).unwrap(); });
    let m = meet(&mut p, lines(c), Party { with: Some(Body { step: w, piece: 0 }), ..Default::default() });
    let b = built(&p);
    assert_eq!(b.step(m).unwrap().is, Is::Fine);
    let l = places(&way(&b, m));
    assert!(closed(&way(&b, m)));
    let hi = l.iter().map(|q| q.z).fold(f64::NEG_INFINITY, f64::max);
    assert!(l.iter().all(|q| ((q.x - 2.0).hypot(q.y - 3.0) - 12.0).abs() < 1e-6) && hi > 3.0);
}

#[test]
fn what_cannot_meet_is_said() {
    let mut p = Part::new("t");
    let a = sketch(&mut p, On::Top, |s| { s.circle(at(0.0, 0.0), 5.0).unwrap(); });
    let b = sketch(&mut p, On::Top, |s| { s.line([-20.0, 0.0], [20.0, 1.0]).unwrap(); });
    let c = sketch(&mut p, On::Front, |s| { s.line([50.0, 0.0], [70.0, 10.0]).unwrap(); });
    let case = |a: Party, b: Party| { let mut q = p.clone(); meet(&mut q, a, b); why(&q) };
    assert!(case(lines(a), lines(b)).contains("look the same way"));
    assert!(case(lines(a), lines(a)).contains("the same sketch"));
    assert!(case(lines(a), lines(c)).contains("two sketches do not meet"));
    assert!(case(plane(On::Top), plane(On::Front)).contains("without an end"));
    assert!(case(lines(a), plane(On::Front)).contains("upright on this plane"));
    assert!(case(lines(a), Party::default()).contains("second one"));
    assert!(case(Party::default(), lines(a)).contains("first one"));
}
