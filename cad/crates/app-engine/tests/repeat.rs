//! Patterns in sketches: where the copies stand, and what is made out of them.
use app_doc::steps::*;
use app_doc::{At, Key, Part, Project, What};
use app_engine::repeat::{Copies, copy_of, full, is_copy, whole};
use app_engine::{Built, Engine, Is, Order};
use app_sketch::{ConKind, EntityId, Point2, Sketch as Paper};
use kern_occt::Occt;
use kern_script::Kernel;
use std::f64::consts::PI;

mod common;

fn q(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
fn build(p: &Part) -> Built { Engine::default().build(p, &Order::default()).unwrap() }
#[track_caller]
fn fine(p: &Part) -> Built {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    for d in &b.steps { assert_eq!(d.is, Is::Fine, "{:?}", p.step(d.id).unwrap().does); assert!(d.remarks.is_empty(), "{:?}", d.remarks); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    common::said(&e, p, &b);
    // what goes back into the part is the drawing alone, without its copies
    let mut back = p.clone();
    b.refresh(&mut back);
    for s in &back.steps { if let Some(k) = s.sketch() { assert!(k.entities().iter().all(|e| !is_copy(e.id.number()))); } }
    b
}
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn near(a: f64, b: f64, off: f64) { assert!((a - b).abs() <= off, "{a} instead of {b}"); }
fn row(of: &[EntityId], many: &str, apart: f64) -> Repeat { Repeat { id: 1, of: of.iter().map(|e| e.number()).collect(), many: many.into(), apart: apart.into(), ..Default::default() } }
fn copies(r: &Repeat) -> Copies { Copies::new(&Part::new("t").values(), r).unwrap() }
/// The middles of the copies of circles, in their order.
fn middles(s: &Paper, r: &Repeat) -> Vec<Point2> { let t = full(s, &[copies(r)]).unwrap(); t.entities().iter().filter(|e| is_copy(e.id.number())).filter_map(|e| t.point(e.what.centre()?)).collect() }
fn part(s: Paper, repeats: Vec<Repeat>, shapes: Vec<Region>, h: f64) -> (Part, u32) {
    let mut p = Part::new("t");
    let of = p.add(Does::Sketch(Sketch { draw: Drawing(s), repeats, ..Default::default() }));
    p.add(Does::Extrude(Extrude { of, shapes, h: h.into(), ..Default::default() }));
    (p, of)
}

#[test]
fn rows_and_rings_stand_where_they_should() {
    let mut s = Paper::new();
    let c = s.circle([10.0, 0.0], 2.0).unwrap();
    let l = s.line([0.0, 0.0], [30.0, 40.0]).unwrap();
    let r = row(&[c], "4", 5.0);
    assert_eq!(middles(&s, &r), [q(15.0, 0.0), q(20.0, 0.0), q(25.0, 0.0)]);
    assert_eq!(middles(&s, &Repeat { total: true, apart: 30.0.into(), toward: 180.0.into(), ..r.clone() }), [q(0.0, 0.0), q(-10.0, 0.0), q(-20.0, 0.0)]);
    // rows beside it, and one left out
    let g = Repeat { many: "2".into(), rows: "3".into(), gap: 7.0.into(), skip: vec![(1, 1)], ..r.clone() };
    assert_eq!(middles(&s, &g), [q(15.0, 0.0), q(10.0, 7.0), q(10.0, 14.0), q(15.0, 14.0)]);
    // along a line
    for (a, b) in middles(&s, &Repeat { along: l.number(), ..r.clone() }).iter().zip([q(13.0, 4.0), q(16.0, 8.0), q(19.0, 12.0)]) { near(a.dist(b), 0.0, 1e-12); }
    // round the origin, and only part of the way
    let ring = Repeat { ring: true, ..r.clone() };
    assert_eq!(middles(&s, &ring), [q(0.0, 10.0), q(-10.0, 0.0), q(0.0, -10.0)]);
    assert_eq!(middles(&s, &Repeat { over: 270.0.into(), ..ring.clone() }), [q(0.0, 10.0), q(-10.0, 0.0), q(0.0, -10.0)]);
    assert_eq!(middles(&s, &Repeat { over: (-90.0).into(), many: "2".into(), ..ring.clone() }), [q(0.0, -10.0)]);
    let o = s.circle([10.0, 20.0], 1.0).unwrap();
    for (a, b) in middles(&s, &Repeat { on: o.number(), ..ring.clone() }).iter().zip([q(30.0, 20.0), q(10.0, 40.0), q(-10.0, 20.0)]) { near(a.dist(b), 0.0, 1e-12); }
    // every line has a number of its own that says what it is
    let t = full(&s, &[copies(&g), copies(&Repeat { id: 3, ..ring.clone() })]).unwrap();
    let n: Vec<u32> = t.entities().iter().map(|e| e.id.number()).collect();
    assert!(n.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(n.iter().filter_map(|n| copy_of(*n)).collect::<Vec<_>>(), [(1, 1, 0), (1, 2, 0), (1, 4, 0), (1, 5, 0), (3, 1, 0), (3, 2, 0), (3, 3, 0)]);
}

#[test]
fn copies_that_keep_their_direction() {
    let mut s = Paper::new();
    let r = s.rect([20.0, -2.0], [26.0, 2.0]).unwrap();
    let k = |upright: bool| full(&s, &[copies(&Repeat { ring: true, upright, many: "4".into(), ..row(&r.ents, "4", 0.0) })]).unwrap();
    let wide = |t: &Paper| t.regions().list.iter().map(|r| { let p: Vec<Point2> = r.outline.sides.iter().map(|s| s.piece.start()).collect(); p.iter().map(|q| q.x).fold(f64::MIN, f64::max) - p.iter().map(|q| q.x).fold(f64::MAX, f64::min) }).map(|w| w.round() as i64).collect::<Vec<_>>();
    let mut a = wide(&k(false)); a.sort();
    assert_eq!(a, [4, 4, 6, 6]);
    assert_eq!(wide(&k(true)), [6; 4]);
}

#[test]
fn holes_in_a_plate_follow_their_count() {
    let mut s = Paper::new();
    s.rect([0.0, 0.0], [100.0, 60.0]).unwrap();
    let c = s.circle([10.0, 10.0], 2.0).unwrap();
    let d = s.add(ConKind::Dia(c).value(4.0)).unwrap().id();
    let g = Repeat { rows: "rows".into(), gap: 10.0.into(), ..row(&[c], "3", 10.0) };
    // the plate was picked when there were few holes, and stays picked with many
    let few = full(&s, &[copies(&Repeat { rows: "1".into(), ..g.clone() })]).unwrap().regions();
    let i = few.list.iter().position(|r| r.holes.len() == 3).unwrap();
    for shapes in [vec![], vec![app_engine::shape::mark(&few, i)]] {
        let mut p = Part::new("t");
        p.params.push(app_doc::Param { id: "rows".into(), v: "2".into(), ..Default::default() });
        let of = p.add(Does::Sketch(Sketch { draw: Drawing(s.clone()), repeats: vec![g.clone()], ..Default::default() }));
        p.add(Does::Extrude(Extrude { of, shapes, h: 3.0.into(), ..Default::default() }));
        near(volume(&fine(&p)), 3.0 * (6000.0 - 6.0 * PI * 4.0), 1e-5);
        p.set_text(&At::Step(of, Key("many", 1)), "9").unwrap();
        p.set_text(&At::Step(of, Key("rows", 1)), "5").unwrap();
        near(volume(&fine(&p)), 3.0 * (6000.0 - 45.0 * PI * 4.0), 1e-5);
        // the size of the first one is that of all
        p.set_text(&At::Step(of, Key("size", d.number())), "6").unwrap();
        near(volume(&fine(&p)), 3.0 * (6000.0 - 45.0 * PI * 9.0), 1e-5);
        // it comes back from its file
        let mut all = Project::new("t");
        all.add(What::Part(p.clone()));
        let text = all.write();
        assert!(text.starts_with("(cad-project 29 "), "{}", &text[..40]);
        assert_eq!(Project::read(&text).unwrap(), all);
    }
}

#[test]
fn all_copies_are_one_pick() {
    let mut s = Paper::new();
    let c = s.circle([10.0, 0.0], 2.0).unwrap();
    let (mut p, of) = part(s, vec![Repeat { ring: true, ..row(&[c], "6", 0.0) }], vec![Region { lines: vec![whole(1)], at: [0.0; 2] }], 1.0);
    near(volume(&fine(&p)), 5.0 * PI * 4.0, 1e-5);
    p.set_text(&At::Step(of, Key("many", 1)), "10").unwrap();
    near(volume(&fine(&p)), 9.0 * PI * 4.0, 1e-5);
}

#[test]
fn a_closed_outline_out_of_copies() {
    // one tooth repeated all round closes to a wheel
    let mut s = Paper::new();
    let n = 24;
    let at = |r: f64, w: f64| { let w = (w * 360.0 / n as f64).to_radians(); q(r * w.cos(), r * w.sin()) };
    let l = [s.line(at(20.0, 0.0), at(24.0, 0.3)).unwrap(), s.line(at(24.0, 0.3), at(24.0, 0.7)).unwrap(), s.line(at(24.0, 0.7), at(20.0, 1.0)).unwrap()];
    let (p, _) = part(s, vec![Repeat { ring: true, ..row(&l, &n.to_string(), 0.0) }], vec![], 5.0);
    let b = fine(&p);
    let w = (360.0 / n as f64).to_radians();
    let one = 0.5 * (2.0 * 20.0 * 24.0 * (0.3 * w).sin() + 24.0 * 24.0 * (0.4 * w).sin());
    near(volume(&b), 5.0 * n as f64 * one, 1e-6);
    assert_eq!(b.bodies.len(), 1);
}

#[test]
fn what_cannot_be_says_why() {
    let mut s = Paper::new();
    let c = s.circle([10.0, 0.0], 2.0).unwrap();
    let l = s.line([0.0, 0.0], [5.0, 5.0]).unwrap();
    let why = |r: Repeat| { let mut k = s.clone(); if r.along == l.number() { k.remove(&[l], &[]); } let b = build(&part(k, vec![r], vec![], 1.0).0); let Is::Fails(f) = &b.steps[0].is else { panic!("{:?}", b.steps[0].is) }; f.why.clone() };
    for (r, w) in [
        (row(&[c], "0", 5.0), "whole number"), (row(&[c], "2.5", 5.0), "whole number"), (row(&[c], "3000", 5.0), "at most"), (row(&[c], "3", 0.0), "distance"), (row(&[c], "gone", 5.0), "gone"),
        (Repeat { along: l.number(), ..row(&[c], "3", 5.0) }, "direction is gone"), (Repeat { ring: true, over: 0.0.into(), ..row(&[c], "3", 5.0) }, "angle"), (Repeat { ring: true, on: 999, ..row(&[c], "3", 5.0) }, "middle of the ring is gone"),
        (Repeat { id: 40, ..row(&[c], "3", 5.0) }, "too many patterns"),
    ] { let y = why(r); assert!(y.starts_with("A pattern does not work: ") && y.contains(w), "{y:?}"); }
}

#[test]
fn many_holes_are_quick() {
    let mut s = Paper::new();
    s.rect([-5.0, -5.0], [400.0, 200.0]).unwrap();
    let c = s.circle([0.0, 0.0], 2.0).unwrap();
    let r = Repeat { rows: "40".into(), gap: 5.0.into(), ..row(&[c], "50", 8.0) };
    let t = std::time::Instant::now();
    let f = full(&s, &[copies(&r)]).unwrap();
    let g = f.regions();
    let ms = t.elapsed().as_millis();
    println!("{} areas in {ms} ms", g.list.len());
    assert_eq!(g.list.len(), 2001);
    assert!(ms < 2000, "{ms} ms");
}

/// What the language would do otherwise is left out of the script, and said there. It made one body of balls that reach into each other, and
/// three edges of a corner with two sizes did not run at all.
#[test]
fn a_script_says_what_it_can_not() {
    let e = Engine::default();
    for (gap, apart) in [(12.0, false), (30.0, true)] {
        let mut p = Part::new("t");
        p.add(Does::Simple(Simple { w: 4.0.into(), l: 4.0.into(), h: 4.0.into(), ..Default::default() }));
        let ball = p.add(Does::Solid(Solid { shape: Round3::Ball, x: 50.0.into(), d: 20.0.into(), result: Blend::New, ..Default::default() }));
        let many = p.add(Does::Pattern(Pattern { what: vec![ball], how: Array::Grid(Grid { a: Axis::X, n: 3.0.into(), gap: gap.into(), ..Default::default() }), ..Default::default() }));
        let b = e.build(&p, &Order::default()).unwrap();
        assert_eq!(b.bodies.len(), 4);
        if apart { common::said(&e, &p, &b); } else { let s = app_engine::script::write(&e, &p, &b); assert!(s.unsaid == [many] && s.text().contains("reach into each other"), "{}", s.text()); }
    }
    let mut p = Part::new("t");
    p.add(Does::Simple(Simple { w: 20.0.into(), l: 20.0.into(), h: 20.0.into(), ..Default::default() }));
    let b = e.build(&p, &Order::default()).unwrap();
    let s = &b.bodies[0];
    let (top, corner) = (b.bodies[0].body.bounds().unwrap().max, |m: kern_math::Vec3, t: kern_math::Vec3| [m.x - t.x, m.y - t.y, m.z - t.z].iter().filter(|d| d.abs() < 1e-6).count() == 2);
    let at: Vec<Pick> = s.body.edges().unwrap().iter().enumerate().filter(|q| corner(q.1.mid, top)).filter_map(|q| app_engine::pick_edge(s, q.0)).collect();
    assert_eq!(at.len(), 3);
    let c = p.add(Does::Chamfer(Chamfer { at, r: 2.0.into(), other: Some(5.0.into()), ..Default::default() }));
    let b = e.build(&p, &Order::default()).unwrap();
    assert_eq!(b.steps[1].is, Is::Fine);
    let s = app_engine::script::write(&e, &p, &b);
    assert!(s.unsaid == [c] && s.text().contains("in two steps"), "{}", s.text());
}
