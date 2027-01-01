//! Every kind of step on the real kernel, against volumes worked out by hand.
use app_doc::names::{Body, Edge, Face, Side};
use app_doc::steps::*;
use app_doc::{At, Key, Part};
use app_engine::{Built, Engine, Is, Order, Solid as Real, pick_edge, pick_face};
use app_sketch::{Piece, Point2, Sketch as Paper};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::Kernel;
use std::f64::consts::PI;
use std::sync::Arc;

mod common;

fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).expect("nothing stops it") }
/// Builds it and expects every step to work, and the same from its script.
#[track_caller]
fn fine(p: &Part) -> Built {
    let e = Engine::default();
    let b = build(&e, p);
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{} ({:?})", s.name, s.does); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    let s = common::said(&e, p, &b);
    if std::env::var_os("SCRIPTS").is_some() { println!("{}", s.text()); }
    b
}
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} instead of {b}"); }
fn why(b: &Built, id: u32) -> String { match &b.step(id).unwrap().is { Is::Fails(f) => f.why.english().to_string(), o => format!("{o:?}") } }

fn block(p: &mut Part, w: f64, l: f64, h: f64) -> u32 { p.add(Does::Simple(Simple { w: w.into(), l: l.into(), h: h.into(), ..Default::default() })) }
/// The face with this name on the first body.
fn face(b: &Built, step: u32, side: Side) -> Face { let s = &b.bodies[0]; *s.faces.iter().find(|f| f.step == step && f.side == side).unwrap_or_else(|| panic!("no {side:?} of step {step} in {:?}", s.faces)) }
fn top(b: &Built, step: u32) -> On { On::Face(face(b, step, Side::End(1))) }
/// The edges whose middle passes a test.
fn edges(s: &Real, f: impl Fn(Vec3) -> bool) -> Vec<Pick> { Occt.edges(&s.body).unwrap().iter().enumerate().filter(|(_, e)| f(e.mid)).filter_map(|(i, _)| pick_edge(s, i)).collect() }

#[test]
fn block_hole_and_head() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    near(volume(&fine(&p)), 12000.0);
    let t = top(&fine(&p), a);
    let h = p.add(Does::Hole(Hole { on: t.clone(), spots: vec![Spot { x: 5.0.into(), y: 3.0.into() }], fit: Fit::Plain, head: Head::None, d: 8.0.into(), ..Default::default() }));
    near(volume(&fine(&p)), 12000.0 - PI * 16.0 * 10.0);
    let set = |p: &mut Part, f: &dyn Fn(&mut Hole)| if let Does::Hole(q) = &mut p.step_mut(h).unwrap().does { f(q) };
    set(&mut p, &|q| q.head = Head::Sunk);
    near(volume(&fine(&p)), 12000.0 - PI * (49.0 * 5.0 + 16.0 * 5.0));
    set(&mut p, &|q| q.head = Head::Cone);
    // The frustum of a cone from 7 to 4, 3 deep.
    near(volume(&fine(&p)), 12000.0 - PI * ((49.0 + 28.0 + 16.0) + 16.0 * 7.0));
    set(&mut p, &|q| { q.head = Head::None; q.h = Some(6.0.into()); });
    near(volume(&fine(&p)), 12000.0 - PI * 16.0 * (6.0 + 4.0 / 59f64.to_radians().tan() / 3.0));
    let b = fine(&p);
    assert_eq!((face(&b, h, Side::Bore).copy, face(&b, h, Side::Tip).copy), (0, 0));
    set(&mut p, &|q| *q = Hole { on: t.clone(), spots: vec![Spot::default()], circle: Some(Circle { d: 20.0.into(), n: 5.0.into(), turn: 0.0.into() }), ..Default::default() });
    let b = fine(&p);
    near(volume(&b), 12000.0 - 5.0 * PI * (16.0 * 4.4 + 2.25 * 2.25 * 5.6));
    let mut seats: Vec<u32> = b.bodies[0].faces.iter().filter(|f| f.side == Side::SeatFloor).map(|f| f.copy).collect();
    seats.sort();
    assert_eq!(seats, [0, 1, 2, 3, 4]);
    // One of them beside the part is said, all of them is an error.
    set(&mut p, &|q| q.spots[0].x = 15.0.into());
    let b = fine(&p);
    assert_eq!(b.step(h).unwrap().remarks[0].why, "Number 1 of 5 cuts nothing");
    set(&mut p, &|q| q.spots[0].x = 200.0.into());
    assert_eq!(why(&build(&Engine::default(), &p), h), "The holes are beside the part");
}

#[test]
fn sketch_and_pull() {
    let mut p = Part::new("t");
    let mut s = Paper::new();
    let q = |x: f64, y: f64| Point2::new(x, y);
    for (a, b) in [(q(0.0, 0.0), q(30.0, 0.0)), (q(30.0, 0.0), q(30.0, 20.0)), (q(30.0, 20.0), q(0.0, 20.0)), (q(0.0, 20.0), q(0.0, 0.0))] { s.line(a, b).unwrap(); }
    s.circle(q(10.0, 10.0), 4.0).unwrap();
    let sk = p.add(Does::Sketch(Sketch { on: On::Front, draw: Drawing(s), ..Default::default() }));
    let e = p.add(Does::Extrude(Extrude { of: sk, h: 12.0.into(), ..Default::default() }));
    let area = 600.0 - PI * 16.0;
    let b = fine(&p);
    near(volume(&b), area * 12.0);
    // It rises towards the viewer, which is -Y in front.
    let c = Occt.bounds(&b.bodies[0].body).unwrap();
    assert!((c.min.y + 12.0).abs() < 1e-9 && c.max.y.abs() < 1e-9 && (c.max.z - 20.0).abs() < 1e-9);
    // Every line of the sketch has its wall.
    let lines: Vec<u32> = b.flats[&sk].plan.lines.iter().map(|l| l.0).collect();
    for l in &lines { face(&b, e, Side::Wall(*l)); }
    assert!(matches!(b.flats[&sk].plan.lines[4].1, Piece::Arc { full: true, .. }));
    let set = |p: &mut Part, f: &dyn Fn(&mut Extrude)| if let Does::Extrude(q) = &mut p.step_mut(e).unwrap().does { f(q) };
    set(&mut p, &|q| q.to = To::Both);
    let c = Occt.bounds(&fine(&p).bodies[0].body).unwrap();
    assert!((c.min.y + 6.0).abs() < 1e-9 && (c.max.y - 6.0).abs() < 1e-9);
    set(&mut p, &|q| q.to = To::Two(3.0.into()));
    near(volume(&fine(&p)), area * 15.0);
    set(&mut p, &|q| { q.to = To::Far; q.taper = 45.0.into(); q.h = 2.0.into(); });
    // Walls lean in, the hole widens: outside 30x20 to 26x16, inside from 4 to 6.
    let frustum = |a: f64, b: f64, h: f64| h / 3.0 * (a + b + (a * b).sqrt());
    let out = 2.0 * (600.0 + 416.0 + 4.0 * 28.0 * 18.0) / 6.0;
    near(volume(&fine(&p)), out - frustum(PI * 16.0, PI * 36.0, 2.0));
    set(&mut p, &|q| { q.taper = 0.0.into(); q.h = 0.0.into(); });
    let eng = Engine::default();
    let b = build(&eng, &p);
    assert_eq!(why(&b, e), "It has no height yet");
    let Is::Fails(f) = &b.step(e).unwrap().is else { panic!() };
    assert!(eng.helps(&p, e, &f.fixes[0], &Order::default()));
    f.fixes[0].apply(&mut p).unwrap();
    near(volume(&fine(&p)), area * 5.0);
}

#[test]
fn cutting_joining_and_pieces() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    let t = top(&fine(&p), a);
    let cut = p.add(Does::Simple(Simple { on: t.clone(), w: 6.0.into(), l: 50.0.into(), h: 4.0.into(), result: Blend::Cut, ..Default::default() }));
    near(volume(&fine(&p)), 12000.0 - 6.0 * 30.0 * 4.0);
    if let Does::Simple(q) = &mut p.step_mut(cut).unwrap().does { q.to = To::Through; }
    let b = fine(&p);
    assert_eq!(b.bodies.iter().map(|s| s.id).collect::<Vec<_>>(), [Body { step: a, piece: 0 }, Body { step: cut, piece: 0 }]);
    near(volume(&b), 34.0 * 300.0);
    // A bridge joins both again, and the first name stays.
    let c = p.add(Does::Simple(Simple { on: On::Top, w: 10.0.into(), l: 10.0.into(), h: 3.0.into(), ..Default::default() }));
    let b = fine(&p);
    assert_eq!(b.bodies.iter().map(|s| s.id).collect::<Vec<_>>(), [Body { step: a, piece: 0 }]);
    near(volume(&b), 34.0 * 300.0 + 6.0 * 10.0 * 3.0);
    // Something that touches nothing is a new body.
    if let Does::Simple(q) = &mut p.step_mut(c).unwrap().does { q.x = 100.0.into(); }
    assert_eq!(fine(&p).bodies.len(), 3);
    // Cut the wrong way: it says so, and turning it round helps.
    if let Does::Simple(q) = &mut p.step_mut(cut).unwrap().does { q.flip = true; q.to = To::Far; }
    let eng = Engine::default();
    let b = build(&eng, &p);
    assert_eq!(b.step(cut).unwrap().bodies[0].faces.len(), 6);
    assert_eq!(why(&b, cut), "It cuts nothing: the shape lies beside the part");
    let Is::Fails(f) = &b.step(cut).unwrap().is else { panic!() };
    assert_eq!(f.fixes[0].say, "Other way");
    assert!(eng.helps(&p, cut, &f.fixes[0], &Order::default()));
    // The other steps went on.
    assert_eq!(b.step(c).unwrap().is, Is::Fine);
}

#[test]
fn a_chamfer_with_two_sizes_knows_its_sides() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    let top = face(&fine(&p), a, Side::End(1));
    // 1 mm on the picked upper face, 3 mm down the walls
    let c = p.add(Does::Chamfer(Chamfer { at: vec![Pick::Face(top)], r: 1.0.into(), other: Some(3.0.into()), ..Default::default() }));
    let left = |p: &Part| { let b = fine(p); let s = &b.bodies[0]; let i = s.faces.iter().position(|f| f.step == a && f.side == Side::End(1)).expect("the upper face is still there"); s.body.faces().unwrap()[i].area };
    near(left(&p), 38.0 * 28.0);
    // swapped
    if let Some(Does::Chamfer(q)) = p.step_mut(c).map(|s| &mut s.does) { (q.r, q.other) = (3.0.into(), Some(1.0.into())); }
    near(left(&p), 34.0 * 24.0);
    // one edge alone: the volume does not depend on the side, but both sizes count
    let e = edges(&{ let mut q = Part::new("t"); block(&mut q, 40.0, 30.0, 10.0); fine(&q) }.bodies[0], |m| (m.z - 5.0).abs() < 1e-9);
    if let Some(Does::Chamfer(q)) = p.step_mut(c).map(|s| &mut s.does) { q.at = e[..1].to_vec(); }
    near(volume(&fine(&p)), 12000.0 - 0.5 * 3.0 * 1.0 * 10.0);
}

/// A size and an angle: the angle lies at the side of the size, however the faces meet.
#[test]
fn a_chamfer_by_an_angle() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    let top = face(&fine(&p), a, Side::End(1));
    let c = p.add(Does::Chamfer(Chamfer { at: vec![Pick::Face(top)], r: 3.0.into(), angle: Some(30.0.into()), ..Default::default() }));
    let left = |p: &Part| { let b = fine(p); let s = &b.bodies[0]; let i = s.faces.iter().position(|f| f.step == a && f.side == Side::End(1)).expect("the upper face is still there"); s.body.faces().unwrap()[i].area };
    let down = 3.0 * 30f64.to_radians().tan();
    near(left(&p), 34.0 * 24.0);
    let alter = |p: &mut Part, f: &dyn Fn(&mut Chamfer)| if let Some(Does::Chamfer(q)) = p.step_mut(c).map(|s| &mut s.does) { f(q); };
    // measured down the walls it is the other way round
    alter(&mut p, &|q| q.turn = true);
    near(left(&p), (40.0 - 2.0 * down) * (30.0 - 2.0 * down));
    // the angle can be larger than half a right one, but it has to leave something to cut
    alter(&mut p, &|q| (q.turn, q.angle, q.r) = (false, Some(60.0.into()), 2.0.into()));
    near(left(&p), 36.0 * 26.0);
    alter(&mut p, &|q| q.angle = Some(90.0.into()));
    let w = why(&build(&Engine::default(), &p), c);
    assert!(w.contains("90°"), "{w}");
    // it is kept in the file
    alter(&mut p, &|q| (q.turn, q.angle) = (true, Some(20.0.into())));
    let mut f = app_doc::file::Project::new("t");
    f.add(app_doc::file::What::Part(p.clone()));
    let t = f.write();
    assert!(t.starts_with("(cad-project 36 "));
    assert_eq!(app_doc::file::Project::read(&t).unwrap().items[0].part().unwrap(), &p);
    // where faces meet at another angle: a wedge, whose edges turn by 150, 120 and 90 degrees
    let mut p = Part::new("t");
    let mut k = app_sketch::Sketch::new();
    let l = [[0.0, 0.0], [40.0, 0.0], [40.0 - 40.0 * 0.75, 30.0 * 3f64.sqrt() / 3.0]].map(|q| k.add_point(Point2::new(q[0], q[1])).unwrap());
    for i in 0..3 { k.line(l[i], l[(i + 1) % 3]).unwrap(); }
    let of = p.add(Does::Sketch(Sketch { draw: Drawing(k), ..Default::default() }));
    p.add(Does::Extrude(Extrude { of, h: 10.0.into(), result: Blend::New, ..Default::default() }));
    let b = fine(&p);
    let whole = volume(&b);
    let s = &b.bodies[0];
    let upright: Vec<usize> = (0..s.body.edges().unwrap().len()).filter(|i| { let q = &s.body.edges().unwrap()[*i].bounds; q.size().z > 9.0 }).collect();
    assert_eq!(upright.len(), 3);
    for i in upright {
        let turn = kern_occt::show::turns(&s.body, i).unwrap()[0];
        let mut q = p.clone();
        q.add(Does::Chamfer(Chamfer { at: vec![pick_edge(s, i).unwrap()], r: 2.0.into(), angle: Some(25.0.into()), ..Default::default() }));
        let (a, inside) = (25f64.to_radians(), std::f64::consts::PI - turn);
        let other = 2.0 * a.sin() / (turn - a).sin();
        near(volume(&fine(&q)), whole - 0.5 * 2.0 * other * inside.sin() * 10.0);
    }
}

/// Round rims, and an edge whose faces meet differently from place to place.
#[test]
fn a_chamfer_by_an_angle_on_round_walls() {
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { shape: Outline::Circle, d: 40.0.into(), h: 20.0.into(), ..Default::default() }));
    let top = face(&fine(&p), a, Side::End(1));
    let mut q = p.clone();
    q.add(Does::Chamfer(Chamfer { at: vec![Pick::Face(top)], r: 3.0.into(), angle: Some(30.0.into()), ..Default::default() }));
    let down = 3.0 * 30f64.to_radians().tan();
    near(volume(&fine(&q)), PI * 400.0 * (20.0 - down) + PI * down / 3.0 * (400.0 + 20.0 * 17.0 + 17.0 * 17.0));
    // a leaning cut through it: there an angle says too little
    let cut = p.add(Does::Plane(Plane { from: On::Top, d: 10.0.into(), angle: 20.0.into(), ..Default::default() }));
    p.add(Does::Split(Split { by: On::Plane(cut), ..Default::default() }));
    let b = fine(&p);
    let s = &b.bodies[0];
    let i = (0..s.body.edges().unwrap().len()).find(|i| kern_occt::show::turns(&s.body, *i).is_some_and(|t| t.iter().any(|v| (v - t[0]).abs() > 0.1))).expect("a leaning rim");
    let c = p.add(Does::Chamfer(Chamfer { at: vec![pick_edge(s, i).unwrap()], r: 1.0.into(), angle: Some(30.0.into()), ..Default::default() }));
    let w = why(&build(&Engine::default(), &p), c);
    assert!(w.contains("two sizes"), "{w}");
}

#[test]
fn rounds_and_chamfers() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    let b = fine(&p);
    let up = edges(&b.bodies[0], |m| (m.z - 5.0).abs() < 1e-9);
    assert_eq!(up.len(), 4);
    let r = p.add(Does::Round(Round { at: up[..2].to_vec(), r: 3.0.into(), ..Default::default() }));
    let b = fine(&p);
    near(volume(&b), 12000.0 - 2.0 * 9.0 * (1.0 - PI / 4.0) * 10.0);
    let rounds: Vec<Face> = b.bodies[0].faces.iter().filter(|f| f.step == r).copied().collect();
    assert_eq!(rounds.len(), 2);
    assert_ne!(rounds[0].side, rounds[1].side);
    // The whole upper face, with the corners just rounded.
    let c = p.add(Does::Chamfer(Chamfer { at: vec![Pick::Face(face(&b, a, Side::End(1)))], r: 1.0.into(), ..Default::default() }));
    let b = fine(&p);
    assert_eq!(b.bodies[0].faces.iter().filter(|f| f.step == c).count(), 6);
    // Too large: it says how much would do, and that really works.
    p.set_value(&At::Step(r, Key::new("r")), 45.0).unwrap();
    let eng = Engine::default();
    let b = build(&eng, &p);
    assert_eq!(why(&b, r), "A radius of 45 mm does not fit here");
    let Is::Fails(f) = &b.step(r).unwrap().is else { panic!() };
    println!("{f:?}");
    assert!(eng.helps(&p, r, &f.fixes[0], &Order::default()), "{f:?}");
    // The chamfer does not need the round, so it goes on.
    assert_eq!(b.step(c).unwrap().is, Is::Fine);
}

#[test]
fn smooth_rounds() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    let up = edges(&fine(&p).bodies[0], |m| (m.z - 5.0).abs() < 1e-9);
    p.add(Does::Round(Round { at: up, r: 5.0.into(), ..Default::default() }));
    let top = face(&fine(&p), a, Side::End(1));
    let r = p.add(Does::Round(Round { at: vec![Pick::Face(top)], r: 2.0.into(), smooth: true, vary: None, ends: false }));
    let plain = 12000.0 - 25.0 * (4.0 - PI) * 10.0;
    near(volume(&fine(&p)), plain - 0.4 * (100.0 + 2.0 * PI * (5.0 - 20.0 / 63.0)));
    // The same size as a round takes more away, and nothing of the other is remembered.
    if let Some(Does::Round(q)) = p.step_mut(r).map(|s| &mut s.does) { q.smooth = false; }
    near(volume(&fine(&p)), plain - 4.0 * ((1.0 - PI / 4.0) * 100.0 + 2.0 * PI * ((1.0 - PI / 4.0) * 5.0 - 2.0 * (5.0 / 6.0 - PI / 4.0))));
    if let Some(Does::Round(q)) = p.step_mut(r).map(|s| &mut s.does) { q.smooth = true; }
    p.set_value(&At::Step(r, Key::new("r")), 45.0).unwrap();
    assert_eq!(why(&build(&Engine::default(), &p), r), "A smooth fillet of 45 mm does not fit here");
}

#[test]
fn names_hold_when_sizes_change() {
    let mut p = Part::new("t");
    p.params.push(app_doc::Param { id: "w".into(), v: 40.0.into(), ..Default::default() });
    let a = p.add(Does::Simple(Simple { w: "w".into(), l: 30.0.into(), h: 10.0.into(), ..Default::default() }));
    let b = fine(&p);
    let right = edges(&b.bodies[0], |m| m.x > 19.0 && m.z > 9.0);
    let r = p.add(Does::Round(Round { at: right, r: 2.0.into(), ..Default::default() }));
    let b = fine(&p);
    let side = face(&b, a, Side::Wall(2));
    let h = p.add(Does::Hole(Hole { on: On::Face(side), spots: vec![Spot { x: 4.0.into(), y: 4.0.into() }], fit: Fit::Plain, head: Head::None, d: 3.0.into(), h: Some(5.0.into()), ..Default::default() }));
    fine(&p);
    for w in [10.0, 80.0, 333.0] {
        p.set_value(&At::Param("w".into()), w).unwrap();
        let b = fine(&p);
        near(volume(&b), w * 300.0 - 4.0 * (1.0 - PI / 4.0) * 30.0 - PI * 2.25 * (5.0 + 1.5 / 59f64.to_radians().tan() / 3.0));
        let s = &b.bodies[0];
        // The round is on the right side still, and so is the hole.
        let f = |st: u32| s.faces.iter().filter(|f| f.step == st).map(|f| f.near[0]).fold(f64::NEG_INFINITY, f64::max);
        assert!(f(r) > w / 2.0 - 3.0 && (f(h) - (w / 2.0 - 2.5)).abs() < 2.6, "{} {}", f(r), f(h));
        // Where things were found is written back without changing anything else.
        let before = p.clone();
        b.refresh(&mut p);
        assert_eq!(p.steps.iter().map(|s| s.uses()).collect::<Vec<_>>(), before.steps.iter().map(|s| s.uses()).collect::<Vec<_>>());
        near(volume(&fine(&p)), volume(&b));
    }
}

#[test]
fn shell_draft_and_plane() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    let b = fine(&p);
    let sh = p.add(Does::Shell(Shell { open: vec![face(&b, a, Side::End(1))], t: 2.0.into() }));
    let b = fine(&p);
    near(volume(&b), 12000.0 - 36.0 * 26.0 * 8.0);
    // Four walls and the floor inside, and the rim.
    let inside: std::collections::BTreeSet<Side> = b.bodies[0].faces.iter().filter(|f| f.step == sh).map(|f| f.side).collect();
    assert!(inside.len() == 6 && inside.iter().all(|s| matches!(s, Side::Inside(_))), "{inside:?}");
    p.set_value(&At::Step(sh, Key::new("t")), 16.0).unwrap();
    let w = why(&build(&Engine::default(), &p), sh);
    assert!(w.contains("wall") || w.contains("16"), "{w}");
    p.remove(&[sh]);
    let walls: Vec<Face> = (1..=4).map(|i| face(&fine(&p), a, Side::Wall(i))).collect();
    let d = p.add(Does::Draft(Draft { faces: walls, from: On::Top, angle: 45.0.into() }));
    near(volume(&fine(&p)), 10.0 / 6.0 * (40.0 * 30.0 + 20.0 * 10.0 + 4.0 * 30.0 * 20.0));
    p.remove(&[d]);
    // A plane above, tilted, with a cylinder on it.
    let pl = p.add(Does::Plane(Plane { d: 30.0.into(), about: Axis::X, angle: 90.0.into(), ..Default::default() }));
    p.add(Does::Simple(Simple { on: On::Plane(pl), shape: Outline::Circle, d: 10.0.into(), h: 7.0.into(), result: Blend::New, ..Default::default() }));
    let b = fine(&p);
    near(volume(&b), 12000.0 + PI * 25.0 * 7.0);
    let c = Occt.bounds(&b.bodies[1].body).unwrap();
    assert!((c.size().y - 7.0).abs() < 1e-6 && (c.size().z - 10.0).abs() < 1e-6, "{c:?}");
}

#[test]
fn patterns_and_mirrors() {
    let mut p = Part::new("t");
    let a = block(&mut p, 60.0, 60.0, 10.0);
    let t = top(&fine(&p), a);
    let c = p.add(Does::Simple(Simple { on: t.clone(), shape: Outline::Circle, d: 6.0.into(), x: 20.0.into(), h: 4.0.into(), result: Blend::Cut, ..Default::default() }));
    let r = p.add(Does::Pattern(Pattern { what: vec![c], how: Array::Ring(Ring { n: 6.0.into(), ..Default::default() }), ..Default::default() }));
    let b = fine(&p);
    near(volume(&b), 36000.0 - 6.0 * PI * 9.0 * 4.0);
    // Every copy has its own name, made of the same sides.
    let mut floors: Vec<u32> = b.bodies[0].faces.iter().filter(|f| f.step == r && f.side == Side::End(1)).map(|f| f.copy).collect();
    floors.sort();
    assert_eq!(floors, [1, 2, 3, 4, 5]);
    if let Does::Pattern(q) = &mut p.step_mut(r).unwrap().does { q.how = Array::Grid(Grid { n: 3.0.into(), gap: (-20.0).into(), m: 2.0.into(), gap2: 15.0.into(), ..Default::default() }); }
    near(volume(&fine(&p)), 36000.0 - 6.0 * PI * 9.0 * 4.0);
    // A pattern of a pattern, by a mirror.
    let m = p.add(Does::Mirror(Mirror { what: vec![r], about: On::Front, ..Default::default() }));
    near(volume(&fine(&p)), 36000.0 - 9.0 * PI * 9.0 * 4.0);
    p.remove(&[m, r, c]);
    if let Does::Simple(q) = &mut p.step_mut(a).unwrap().does { q.x = 40.0.into(); }
    let id = Body { step: a, piece: 0 };
    let m = p.add(Does::Mirror(Mirror { bodies: vec![id], about: On::Right, join: false, ..Default::default() }));
    let b = fine(&p);
    assert_eq!(b.bodies.len(), 2);
    near(volume(&b), 72000.0);
    // Moved until they touch, they become one.
    if let Does::Simple(q) = &mut p.step_mut(a).unwrap().does { q.x = 25.0.into(); }
    if let Does::Mirror(q) = &mut p.step_mut(m).unwrap().does { q.join = true; }
    let b = fine(&p);
    assert_eq!((b.bodies.len(), b.bodies[0].id), (1, id));
    near(volume(&b), 110.0 * 600.0);
    // A round cannot be repeated by itself.
    let e = edges(&b.bodies[0], |m| m.x > 50.0 && m.z > 9.0);
    let q = p.add(Does::Round(Round { at: e, r: 1.0.into(), ..Default::default() }));
    let bad = p.add(Does::Pattern(Pattern { what: vec![q], ..Default::default() }));
    assert_eq!(why(&build(&Engine::default(), &p), bad), "Fillet cannot be repeated on its own, only shapes and holes can");
}

#[test]
fn whole_bodies() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    let s = p.add(Does::Split(Split { by: On::Right, ..Default::default() }));
    let b = fine(&p);
    assert_eq!(b.bodies.iter().map(|s| s.id).collect::<Vec<_>>(), [Body { step: a, piece: 0 }, Body { step: s, piece: 0 }]);
    near(volume(&b), 12000.0);
    assert_eq!(b.bodies.iter().map(|b| b.faces.iter().filter(|f| matches!(f.side, Side::Cut(_))).count()).collect::<Vec<_>>(), [1, 1]);
    let m = p.add(Does::Move(Move { bodies: vec![Body { step: s, piece: 0 }], x: 50.0.into(), turn: 90.0.into(), ..Default::default() }));
    let b = fine(&p);
    near(volume(&b), 12000.0);
    // What was moved is still called after the step that made it.
    assert!(b.bodies[1].faces.iter().all(|f| f.step == a || f.step == s), "{:?}", b.bodies[1].faces);
    let walls: std::collections::BTreeSet<Side> = b.bodies[1].faces.iter().filter(|f| f.step == a).map(|f| f.side).collect();
    assert_eq!(walls.len(), 5, "{walls:?}");
    let y = Occt.bounds(&b.bodies[1].body).unwrap();
    assert!((y.size().x - 30.0).abs() < 1e-9 && (y.size().y - 20.0).abs() < 1e-9, "{y:?}");
    p.remove(&[m]);
    let c = p.add(Does::Combine(Combine { to: vec![Body { step: a, piece: 0 }], with: vec![Body { step: s, piece: 0 }], ..Default::default() }));
    let b = fine(&p);
    assert_eq!((b.bodies.len(), b.bodies[0].id), (1, Body { step: a, piece: 0 }));
    near(volume(&b), 12000.0);
    p.remove(&[c]);
    if let Does::Split(q) = &mut p.step_mut(s).unwrap().does { q.one = true; }
    near(volume(&fine(&p)), 6000.0);
    if let Does::Split(q) = &mut p.step_mut(s).unwrap().does { q.by = On::Top; }
    assert_eq!(why(&build(&Engine::default(), &p), s), "The plane does not meet the part");
}

#[test]
fn turned_led_and_blended_shapes() {
    let q = |x: f64, y: f64| Point2::new(x, y);
    let rect = |a: Point2, b: Point2| { let mut s = Paper::new(); for (u, v) in [(a, q(b.x, a.y)), (q(b.x, a.y), b), (b, q(a.x, b.y)), (q(a.x, b.y), a)] { s.line(u, v).unwrap(); } s };
    let mut p = Part::new("t");
    let s = p.add(Does::Sketch(Sketch { on: On::Front, draw: Drawing(rect(q(10.0, 0.0), q(14.0, 6.0))), ..Default::default() }));
    let r = p.add(Does::Revolve(Revolve { of: s, axis: Axis::Z, ..Default::default() }));
    near(volume(&fine(&p)), PI * (196.0 - 100.0) * 6.0);
    if let Does::Revolve(e) = &mut p.step_mut(r).unwrap().does { e.angle = 90.0.into(); }
    let b = fine(&p);
    near(volume(&b), PI * 24.0 * 6.0);
    for side in [Side::Start(1), Side::End(1), Side::Wall(1), Side::Wall(2), Side::Wall(3), Side::Wall(4)] { face(&b, r, side); }
    if let Does::Revolve(e) = &mut p.step_mut(r).unwrap().does { e.axis = Axis::X; }
    near(volume(&fine(&p)), PI * 36.0 * 4.0 / 4.0);
    if let Does::Revolve(e) = &mut p.step_mut(r).unwrap().does { e.axis = Axis::Y; }
    assert_eq!(why(&build(&Engine::default(), &p), r), "The axis has to lie in the sketch");

    // A tube bent by a quarter.
    let mut p = Part::new("t");
    let mut c = Paper::new();
    c.circle(q(0.0, 0.0), 3.0).unwrap();
    c.circle(q(0.0, 0.0), 2.0).unwrap();
    let s = p.add(Does::Sketch(Sketch { on: On::Top, draw: Drawing(c), ..Default::default() }));
    let mut w = Paper::new();
    w.line(q(0.0, 0.0), q(0.0, 20.0)).unwrap();
    w.arc(q(10.0, 20.0), q(10.0, 30.0), q(0.0, 20.0)).unwrap();
    let l = p.add(Does::Sketch(Sketch { on: On::Front, draw: Drawing(w), ..Default::default() }));
    p.add(Does::Sweep(Sweep { of: s, along: l, ..Default::default() }));
    near(volume(&fine(&p)), PI * 5.0 * (20.0 + 10.0 * PI / 2.0));

    // From a square up to a larger one.
    let mut p = Part::new("t");
    let s = p.add(Does::Sketch(Sketch { on: On::Top, draw: Drawing(rect(q(-5.0, -5.0), q(5.0, 5.0))), ..Default::default() }));
    let pl = p.add(Does::Plane(Plane { d: 12.0.into(), ..Default::default() }));
    let t = p.add(Does::Sketch(Sketch { on: On::Plane(pl), draw: Drawing(rect(q(-10.0, -10.0), q(10.0, 10.0))), ..Default::default() }));
    p.add(Does::Loft(Loft { through: vec![s, t], ruled: true, ..Default::default() }));
    near(volume(&fine(&p)), 12.0 / 3.0 * (100.0 + 400.0 + 200.0));

    let mut p = Part::new("t");
    p.add(Does::Solid(Solid { d: 20.0.into(), ..Default::default() }));
    near(volume(&fine(&p)), 4.0 / 3.0 * PI * 1000.0);
    let mut p = Part::new("t");
    p.add(Does::Solid(Solid { shape: Round3::Ring, d: 40.0.into(), d2: 10.0.into(), ..Default::default() }));
    near(volume(&fine(&p)), 2.0 * PI * PI * 20.0 * 25.0);
    let mut p = Part::new("t");
    p.add(Does::Solid(Solid { shape: Round3::Cone, d: 20.0.into(), d2: 10.0.into(), h: 12.0.into(), ..Default::default() }));
    near(volume(&fine(&p)), PI * 12.0 / 3.0 * (100.0 + 50.0 + 25.0));
}

#[test]
fn a_file_comes_in_and_goes_on() {
    let mut p = Part::new("t");
    block(&mut p, 40.0, 30.0, 10.0);
    let b = fine(&p);
    let cx = kern_script::kernel::Ctx::new(1, Default::default());
    let bytes = Occt.write(&cx, kern_script::kernel::Format::Step, &[kern_script::kernel::Part { name: "t", bodies: &[b.bodies[0].body.clone()] }]).unwrap();
    let mut p = Part::new("t");
    let f = p.add(Does::File(File { name: "t.step".into(), data: std::sync::Arc::new(String::from_utf8(bytes).unwrap()), seen: true }));
    let b = fine(&p);
    near(volume(&b), 12000.0);
    let e = edges(&b.bodies[0], |m| m.z > 9.0 && m.x > 19.0);
    p.add(Does::Round(Round { at: e, r: 2.0.into(), ..Default::default() }));
    near(volume(&fine(&p)), 12000.0 - 4.0 * (1.0 - PI / 4.0) * 30.0);
    if let Does::File(q) = &mut p.step_mut(f).unwrap().does { q.data = std::sync::Arc::new("nothing".into()); }
    let b = build(&Engine::default(), &p);
    assert!(why(&b, f).starts_with("t.step cannot be read: "), "{}", why(&b, f));
    assert_eq!(b.steps[1].is, Is::Waits(f));
}

#[test]
fn what_is_still_right_is_kept() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    let eng = Engine::default();
    let b = build(&eng, &p);
    let r = p.add(Does::Round(Round { at: edges(&b.bodies[0], |m| m.z > 9.0), r: 2.0.into(), ..Default::default() }));
    build(&eng, &p);
    let n = eng.store.len().0;
    let b = build(&eng, &p);
    assert_eq!(eng.store.len().0, n);
    // Off, later and waiting.
    p.step_mut(a).unwrap().off = true;
    assert_eq!(build(&eng, &p).steps.iter().map(|s| s.is.clone()).collect::<Vec<_>>(), [Is::Off, Is::Waits(a)]);
    p.step_mut(a).unwrap().off = false;
    p.now = 1;
    assert_eq!(build(&eng, &p).steps[1].is, Is::Later);
    assert_eq!(build(&eng, &p).bodies.len(), 1);
    p.now = 2;
    // In a hurry a round is left out, unless it is there already or in the hand.
    let how = Order { quick: true, ..Default::default() };
    assert_eq!(eng.build(&p, &how).unwrap().steps[1].is, Is::Fine);
    p.set_value(&At::Step(a, Key::new("h")), 12.0).unwrap();
    assert_eq!(eng.build(&p, &how).unwrap().steps[1].is, Is::Skipped);
    assert_eq!(eng.build(&p, &Order { quick: true, hand: r, ..Default::default() }).unwrap().steps[1].is, Is::Fine);
    let how = Order::default();
    how.cancel.cancel();
    assert!(eng.build(&p, &how).is_none());
    // The picture of a body belongs to its names.
    let s = eng.seen(&b.bodies[0], app_engine::fine_for(50.0)).unwrap();
    assert_eq!(s.mesh.faces, b.bodies[0].faces.len());
    assert!(matches!(pick_face(&b.bodies[0], 0), Some(Pick::Face(_))));
    let _ = Edge::new(b.bodies[0].faces[0], b.bodies[0].faces[1], [0.0; 3]);
}

#[test]
fn bodies_grow_around_their_middle() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    p.add(Does::Move(Move { bodies: vec![Body { step: a, piece: 0 }], size: 150.0.into(), ..Default::default() }));
    let was = { let mut q = p.clone(); q.now = 2; Occt.bounds(&build(&Engine::default(), &q).bodies[0].body).unwrap() };
    let b = build(&Engine::default(), &p);
    assert!(b.steps.iter().all(|s| s.is == Is::Fine), "{:?}", b.steps.iter().map(|s| &s.is).collect::<Vec<_>>());
    near(volume(&b), 12000.0 * 1.5f64.powi(3));
    let now = Occt.bounds(&b.bodies[0].body).unwrap();
    assert!(((now.min + now.max) - (was.min + was.max)).norm() < 1e-6, "{was:?} {now:?}");
    // Nothing is left of a body without a size.
    if let Does::Move(m) = &mut Arc::make_mut(p.steps.last_mut().unwrap()).does { m.size = 0.0.into(); }
    assert!(matches!(build(&Engine::default(), &p).steps.last().unwrap().is, Is::Fails(_)));
}

#[test]
fn a_file_with_only_a_surface_is_shown() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../app-exchange/tests/data/sldprt/plane_front_blind.STEP")).unwrap();
    let mut open = text.replace("CLOSED_SHELL", "OPEN_SHELL");
    let i = open.find("MANIFOLD_SOLID_BREP").unwrap();
    let j = i + open[i..].find(';').unwrap();
    let shell = open[i..j].rsplit('#').next().unwrap().trim_end_matches([' ', ')']).to_string();
    open.replace_range(i..j, &format!("SHELL_BASED_SURFACE_MODEL ( 'S', ( #{shell} ) )"));
    let mut p = Part::new("t");
    p.add(Does::File(File { name: "skin.step".into(), data: Arc::new(open), seen: true }));
    let b = build(&Engine::default(), &p);
    assert_eq!((b.steps[0].is.clone(), b.bodies.len()), (Is::Fine, 1));
}

/// Its bodies are shown while it is being read, as finely as they stay, and none of them is divided a second time for the end.
#[test]
fn a_large_file_is_seen_while_it_is_read() {
    use app_engine::Glimpse;
    use kern_math::Transform;
    let boxes: Vec<String> = (0..520).map(|i| format!("box(1,1,{}).at({},{},0)", 1 + i % 3, 2 * (i % 25), 2 * (i / 25))).collect();
    let r = kern_script::Runner::new(Occt).run(&format!("export([{}],\"b.step\")", boxes.join(",")), &kern_script::Options::default());
    assert!(r.ok(), "{r}");
    let mut p = Part::new("t");
    let f = p.add(Does::File(File { name: "b.step".into(), data: Arc::new(String::from_utf8(r.exports[0].bytes.clone()).unwrap()), seen: true }));
    let met: Arc<std::sync::Mutex<Vec<Glimpse>>> = Arc::default();
    let e = Engine::default();
    let b = e.build(&p, &Order { eyes: Some(Arc::new({ let met = met.clone(); move |g| met.lock().unwrap().push(g) })), ..Order::default() }).unwrap();
    let met = std::mem::take(&mut *met.lock().unwrap());
    let Glimpse::All(all) = &met[0] else { panic!("the room it takes comes first") };
    assert!((all.size() - Vec3::new(49.0, 41.0, 3.0)).norm() < 1e-9, "{all:?}");
    let mut names = vec![];
    for g in &met[1..] {
        let Glimpse::Body(seen, places) = g else { panic!("it comes once") };
        for (n, at) in places {
            let own = b.bodies.iter().find(|s| s.id == *n).unwrap();
            assert!(*at == Transform::IDENTITY && (seen.mesh.bounds.min - own.body.reach().min).norm() < 1e-6);
            names.push(n.piece);
        }
    }
    names.sort_unstable();
    assert!(names == (0..520).collect::<Vec<_>>() && b.bodies.iter().all(|s| s.id.step == f));
    assert_eq!(e.unseen(&b.bodies, e.fine(49.0, 3120)), 0);
    // much smaller or larger things are shown in their own way
    assert_ne!(e.fine(490.0, 3120), e.fine(49.0, 3120));
}

#[test]
fn bodies_grow_by_direction() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    let on = top(&fine(&p), a);
    let c = p.add(Does::Simple(Simple { shape: Outline::Circle, on, d: 12.0.into(), h: 8.0.into(), result: Blend::Join, ..Default::default() }));
    let b = fine(&p);
    p.add(Does::Round(Round { at: edges(&b.bodies[0], |m| (m.z - 5.0).abs() < 1e-9 && m.x > 0.0), r: 4.0.into(), ..Default::default() }));
    let b = fine(&p);
    p.add(Does::Hole(Hole { on: On::Face(face(&b, c, Side::End(1))), fit: Fit::Plain, head: Head::None, d: 5.0.into(), spots: vec![Spot::default()], ..Default::default() }));
    let was = fine(&p);
    let names = |b: &Real| { let mut v: Vec<(u32, u32, Side)> = b.faces.iter().map(|f| (f.step, f.copy, f.side)).collect(); v.sort(); v };
    let body = Body { step: a, piece: 0 };
    p.params.push(app_doc::Param { id: "tall".into(), v: 200.0.into(), ..Default::default() });
    let m = p.add(Does::Move(Move { bodies: vec![body], each: true, sx: 150.0.into(), sz: "tall".into(), ..Default::default() }));
    let b = fine(&p);
    near(volume(&b), volume(&was) * 3.0);
    let mid = |b: &Real| Occt.mass(&b.body).unwrap().center;
    assert!(mid(&b.bodies[0]).dist(mid(&was.bodies[0])) < 1e-6);
    // every face is still called what it was
    assert_eq!(names(&b.bodies[0]), names(&was.bodies[0]));
    // and carries what comes later
    let on = face(&b, c, Side::End(1));
    let r = p.add(Does::Round(Round { at: vec![Pick::Face(on)], r: 1.0.into(), ..Default::default() }));
    assert!(volume(&fine(&p)) < volume(&b));
    p.remove(&[r]);
    let set = |p: &mut Part, f: &dyn Fn(&mut Move)| if let Does::Move(q) = &mut p.step_mut(m).unwrap().does { f(q) };
    set(&mut p, &|q| { q.turn = 90.0.into(); q.x = 5.0.into(); });
    let s = Occt.bounds(&fine(&p).bodies[0].body).unwrap().size();
    assert!((s - Vec3::new(30.0, 60.0, 36.0)).norm() < 1e-6, "{s:?}");
    // the original of a copy stays, with its names
    set(&mut p, &|q| { q.copy = true; q.x = 100.0.into(); });
    let b = fine(&p);
    assert_eq!((b.bodies.len(), names(&b.bodies[0])), (2, names(&was.bodies[0])));
    near(volume(&b), volume(&was) * 4.0);
    assert_eq!(b.bodies[1].faces.iter().map(|f| f.side).collect::<std::collections::BTreeSet<_>>(), b.bodies[0].faces.iter().map(|f| f.side).collect());
    // the same in all directions is the same as one size
    set(&mut p, &|q| *q = Move { bodies: vec![body], each: true, sx: 150.0.into(), sy: 150.0.into(), sz: 150.0.into(), ..Default::default() });
    let even = Occt.bounds(&fine(&p).bodies[0].body).unwrap();
    set(&mut p, &|q| *q = Move { bodies: vec![body], size: 150.0.into(), ..Default::default() });
    let one = Occt.bounds(&fine(&p).bodies[0].body).unwrap();
    assert!((even.min - one.min).norm() + (even.max - one.max).norm() < 1e-9);
    set(&mut p, &|q| { q.each = true; q.sy = 0.0.into(); });
    assert_eq!(why(&build(&Engine::default(), &p), m), "The size has to be more than 0 percent");
}

/// What fits before fits afterwards.
#[test]
fn bodies_grow_together_by_direction() {
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 30.0, 10.0);
    let s = p.add(Does::Split(Split { by: On::Right, ..Default::default() }));
    let l = vec![Body { step: a, piece: 0 }, Body { step: s, piece: 0 }];
    p.add(Does::Move(Move { bodies: l.clone(), each: true, sx: 70.0.into(), sy: 130.0.into(), sz: 200.0.into(), ..Default::default() }));
    p.add(Does::Combine(Combine { to: vec![l[0]], with: vec![l[1]], ..Default::default() }));
    let b = fine(&p);
    assert_eq!((b.bodies.len(), b.bodies[0].faces.len()), (1, 6));
    near(volume(&b), 12000.0 * 0.7 * 1.3 * 2.0);
}

/// Cut off down to a face that was there before: nothing new is left to see but less of the part.
#[test]
fn a_cut_may_end_in_an_old_face() {
    for beside in [false, true] {
        let mut p = Part::new("t");
        block(&mut p, 40.0, 40.0, 10.0);
        // on the block, or standing beside it on the same floor and only touching it
        let (x, z, h) = if beside { (30.0, 0.0, 15.0) } else { (0.0, 10.0, 5.0) };
        let on = p.add(Does::Plane(Plane { d: Num::from(z), ..Default::default() }));
        p.add(Does::Simple(Simple { on: On::Plane(on), x: x.into(), w: 20.0.into(), l: 20.0.into(), h: h.into(), result: Blend::Join, ..Default::default() }));
        let was = volume(&fine(&p));
        let (a, b) = if beside { (Point2::new(20.0, -5.0), Point2::new(50.0, 20.0)) } else { (Point2::new(-30.0, 10.0), Point2::new(30.0, 20.0)) };
        let mut d = Paper::new();
        let c = [a, Point2::new(b.x, a.y), b, Point2::new(a.x, b.y)].map(|q| d.add_point(q).unwrap());
        for i in 0..4 { d.line(c[i], c[(i + 1) % 4]).unwrap(); }
        let s = p.add(Does::Sketch(Sketch { on: On::Front, draw: Drawing(d), ..Default::default() }));
        let cut = p.add(Does::Extrude(Extrude { of: s, to: To::Both, h: 100.0.into(), result: Blend::Cut, ..Default::default() }));
        let b = fine(&p);
        near(volume(&b), 16000.0);
        assert!(was > 17000.0 && b.bodies.len() == 1 && b.bodies[0].faces.len() == 6 && b.step(cut).unwrap().remarks.is_empty(), "{:?}", b.step(cut).unwrap().remarks);
        // beside the part there is nothing to cut
        let far = p.add(Does::Simple(Simple { on: On::Top, x: 200.0.into(), w: 5.0.into(), l: 5.0.into(), h: 50.0.into(), to: To::Both, result: Blend::Cut, ..Default::default() }));
        assert_eq!(why(&build(&Engine::default(), &p), far), "It cuts nothing: the shape lies beside the part");
    }
}
