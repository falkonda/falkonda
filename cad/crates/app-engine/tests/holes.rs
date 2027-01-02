//! Holes at the points of a sketch, holes that run together, holes for pipes and for screws in inches, and copies of a pattern that are not like the others. All volumes are worked out by hand.
use app_doc::names::{Face, Side};
use app_doc::steps::*;
use app_doc::tables::{INCHES, PIPES, pipe, screw};
use app_doc::{At, Key, Part};
use app_engine::{Built, Engine, Fault, Is, Order};
use app_sketch::Sketch as Paper;
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::Kernel;
use std::f64::consts::PI;

mod common;

fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
#[track_caller]
fn sound(p: &Part, b: &Built) {
    for d in &b.steps { assert_eq!(d.is, Is::Fine, "{:?}", p.step(d.id).unwrap().does); assert!(d.remarks.is_empty(), "{:?}", d.remarks); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
}
#[track_caller]
fn fine(e: &Engine, p: &Part) -> Built { let b = build(e, p); sound(p, &b); common::said(e, p, &b); b }
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
fn wall(b: &Built, step: u32, side: impl Fn(Side) -> bool) -> Face { *b.bodies.iter().flat_map(|s| s.faces.iter()).find(|f| f.step == step && side(f.side)).expect("no such face") }
#[track_caller]
fn fault(b: &Built, id: u32) -> Fault { match &b.step(id).unwrap().is { Is::Fails(f) => f.clone(), o => panic!("{o:?}") } }
#[track_caller]
fn near(a: f64, b: f64, off: f64) { assert!((a - b).abs() <= off, "{a} instead of {b}"); }
fn hole(p: &mut Part, id: u32) -> &mut Hole { if let Does::Hole(h) = &mut p.step_mut(id).unwrap().does { h } else { panic!() } }
/// A part of a cone, `a` and `b` wide.
fn cone(a: f64, b: f64, h: f64) -> f64 { PI * h / 12.0 * (a * a + a * b + b * b) }
fn tip(d: f64) -> f64 { cone(d, 0.0, d / 2.0 / 59f64.to_radians().tan()) }

/// A plate of 100 × 60 × 20 with its top at 20, and a drawing on that.
fn plate(e: &Engine, s: Paper) -> (Part, u32, u32) {
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 100.0.into(), l: 60.0.into(), h: 20.0.into(), ..Default::default() }));
    let top = On::Face(wall(&build(e, &p), a, |s| matches!(s, Side::End(_))));
    let k = p.add(Does::Sketch(Sketch { on: top, draw: Drawing(s), ..Default::default() }));
    (p, a, k)
}
const FULL: f64 = 100.0 * 60.0 * 20.0;
fn plain(of: u32, d: f64) -> Hole { Hole { of, fit: Fit::Plain, head: Head::None, d: d.into(), ..Default::default() } }
/// The numbers of the holes that a part has walls of.
fn numbers(b: &Built, h: u32) -> Vec<u32> { let mut v: Vec<u32> = b.bodies.iter().flat_map(|s| s.faces.iter()).filter(|f| f.step == h && f.side == Side::Bore).map(|f| f.copy).collect(); v.sort(); v.dedup(); v }

#[test]
fn at_all_points_of_a_sketch() {
    let e = Engine::default();
    let mut s = Paper::new();
    let l: Vec<_> = [[-30.0, 10.0], [0.0, -5.0], [25.0, 15.0]].into_iter().map(|p| s.dot(p).unwrap()).collect();
    // an outline beside the points does not count while there are any
    s.circle([0.0, 0.0], 25.0).unwrap();
    let (mut p, _, k) = plate(&e, s);
    let h = p.add(Does::Hole(plain(k, 6.0)));
    let b = fine(&e, &p);
    near(FULL - volume(&b), 3.0 * PI * 9.0 * 20.0, 1e-6);
    let was = numbers(&b, h);
    assert_eq!(was.len(), 3);
    // one more point and one less: the others keep their names
    let change = |p: &mut Part, f: &dyn Fn(&mut Paper)| if let Does::Sketch(q) = &mut p.step_mut(k).unwrap().does { f(&mut q.draw.0) };
    change(&mut p, &|s| { s.dot([-10.0, 20.0]).unwrap(); s.remove(&[l[1]], &[]); });
    let b = fine(&e, &p);
    near(FULL - volume(&b), 3.0 * PI * 9.0 * 20.0, 1e-6);
    let now = numbers(&b, h);
    assert!(now.len() == 3 && now.contains(&was[0]) && now.contains(&was[2]) && !now.contains(&was[1]), "{was:?} {now:?}");
    // only one of them, and that is taken away too
    hole(&mut p, h).dots = vec![(l[2].number(), 0)];
    near(FULL - volume(&fine(&e, &p)), PI * 9.0 * 20.0, 1e-6);
    hole(&mut p, h).dots.push((l[1].number(), 0));
    let b = build(&e, &p);
    near(FULL - volume(&b), PI * 9.0 * 20.0, 1e-6);
    assert_eq!(b.step(h).unwrap().remarks[0].why, "One of its points is gone");
    b.step(h).unwrap().remarks[0].fixes[0].apply(&mut p).unwrap();
    fine(&e, &p);
    change(&mut p, &|s| { s.remove(&[l[2]], &[]); });
    let f = fault(&build(&e, &p), h);
    assert_eq!(f.why, "The points it was made at are gone");
    f.fixes[0].apply(&mut p).unwrap();
    near(FULL - volume(&fine(&e, &p)), 2.0 * PI * 9.0 * 20.0, 1e-6);
}

#[test]
fn at_circles_and_corners() {
    let e = Engine::default();
    let mut s = Paper::new();
    for x in [-20.0, 20.0] { s.circle([x, 0.0], 3.0).unwrap(); }
    s.rect([-40.0, -20.0], [40.0, 20.0]).unwrap();
    let (mut p, _, k) = plate(&e, s);
    // the middles of circles come first
    let h = p.add(Does::Hole(plain(k, 4.0)));
    near(FULL - volume(&fine(&e, &p)), 2.0 * PI * 4.0 * 20.0, 1e-6);
    if let Does::Sketch(q) = &mut p.step_mut(k).unwrap().does { let c: Vec<_> = q.draw.0.entities().iter().filter(|e| e.what.centre().is_some()).map(|e| e.id).collect(); q.draw.0.remove(&c, &[]); }
    // then the corners, each of them once
    near(FULL - volume(&fine(&e, &p)), 4.0 * PI * 4.0 * 20.0, 1e-6);
    // the middles of its sides were picked by hand
    let ids: Vec<u32> = if let Does::Sketch(q) = &p.step(k).unwrap().does { q.draw.0.entities().iter().filter(|e| e.what.ends().is_some()).map(|e| e.id.number()).collect() } else { vec![] };
    hole(&mut p, h).dots = vec![(ids[0], 3), (ids[1], 3)];
    near(FULL - volume(&fine(&e, &p)), 2.0 * PI * 4.0 * 20.0, 1e-6);
    // an empty sketch says so
    if let Does::Sketch(q) = &mut p.step_mut(k).unwrap().does { q.draw = Drawing(Paper::new()); }
    hole(&mut p, h).dots = vec![];
    assert_eq!(fault(&build(&e, &p), h).why, "Its sketch has no points. Draw points or circles where the holes should be");
}

#[test]
fn a_pattern_in_the_sketch_and_a_circle_around_each_point() {
    let e = Engine::default();
    let mut s = Paper::new();
    let c = s.circle([-30.0, 0.0], 2.0).unwrap().number();
    let (mut p, _, k) = plate(&e, s);
    if let Does::Sketch(q) = &mut p.step_mut(k).unwrap().does { q.repeats = vec![Repeat { id: 1, of: vec![c], many: "4".into(), apart: 20.0.into(), ..Default::default() }]; }
    let h = p.add(Does::Hole(plain(k, 5.0)));
    let b = fine(&e, &p);
    near(FULL - volume(&b), 4.0 * PI * 6.25 * 20.0, 1e-6);
    let was = numbers(&b, h);
    // one more copy leaves the names of the others alone
    if let Does::Sketch(q) = &mut p.step_mut(k).unwrap().does { q.repeats[0].many = "5".into(); q.repeats[0].apart = 15.0.into(); }
    let b = fine(&e, &p);
    assert!(was.iter().all(|n| numbers(&b, h).contains(n)) && numbers(&b, h).len() == 5);
    hole(&mut p, h).circle = Some(Circle { d: 8.0.into(), n: "3".into(), ..Default::default() });
    hole(&mut p, h).d = 2.0.into();
    near(FULL - volume(&fine(&e, &p)), 15.0 * PI * 20.0, 1e-6);
}

#[test]
fn a_sketch_below_drills_the_other_way() {
    let e = Engine::default();
    let mut p = Part::new("t");
    p.add(Does::Simple(Simple { h: 10.0.into(), ..Default::default() }));
    let mut s = Paper::new();
    s.dot([3.0, 2.0]).unwrap();
    let k = p.add(Does::Sketch(Sketch { draw: Drawing(s), ..Default::default() }));
    let h = p.add(Does::Hole(plain(k, 4.0)));
    let f = fault(&build(&e, &p), h);
    assert_eq!(f.why, "The hole is beside the part");
    f.fixes[0].apply(&mut p).unwrap();
    let b = fine(&e, &p);
    near(20.0 * 12.0 * 10.0 - volume(&b), PI * 4.0 * 10.0, 1e-6);
    // from below as well with a depth and a head
    let q = hole(&mut p, h);
    (q.h, q.head, q.seat, q.deep) = (Some(6.0.into()), Head::Sunk, 7.0.into(), 2.0.into());
    near(20.0 * 12.0 * 10.0 - volume(&fine(&e, &p)), PI * (12.25 * 2.0 + 4.0 * 4.0) + tip(4.0), 1e-6);
}

#[test]
fn holes_that_run_together() {
    let e = Engine::default();
    let mut s = Paper::new();
    for x in [-30.0, 30.0] { s.dot([x, 0.0]).unwrap(); }
    let (mut p, _, k) = plate(&e, s);
    let h = p.add(Does::Hole(Hole { taper: Some(10.0.into()), ..plain(k, 12.0) }));
    let lean = 2.0 * 5f64.to_radians().tan();
    // right through, measured where it begins and where it ends
    near(FULL - volume(&fine(&e, &p)), 2.0 * cone(12.0, 12.0 - 20.0 * lean, 20.0), 1e-5);
    hole(&mut p, h).small = true;
    let b = fine(&e, &p);
    near(FULL - volume(&b), 2.0 * cone(12.0, 12.0 + 20.0 * lean, 20.0), 1e-5);
    // the drill goes a bit further
    let (d, end, down) = b.step(h).unwrap().did.drill.unwrap();
    near(d - (d - end) * 20.0 / down, 12.0, 1e-9);
    // with a bottom: the tip is as wide as the hole is there
    hole(&mut p, h).h = Some(15.0.into());
    near(FULL - volume(&fine(&e, &p)), 2.0 * (cone(12.0, 12.0 + 15.0 * lean, 15.0) + tip(12.0)), 1e-5);
    hole(&mut p, h).small = false;
    near(FULL - volume(&fine(&e, &p)), 2.0 * (cone(12.0, 12.0 - 15.0 * lean, 15.0) + tip(12.0 - 15.0 * lean)), 1e-5);
    // below a seat
    let q = hole(&mut p, h);
    (q.head, q.seat, q.deep) = (Head::Sunk, 16.0.into(), 4.0.into());
    near(FULL - volume(&fine(&e, &p)), 2.0 * (PI * 64.0 * 4.0 + cone(12.0, 12.0 - 11.0 * lean, 11.0) + tip(12.0 - 11.0 * lean)), 1e-5);
    let q = hole(&mut p, h);
    (q.head, q.h, q.small) = (Head::Cone, None, true);
    let b = fine(&e, &p);
    let (d, end, down) = b.step(h).unwrap().did.drill.unwrap();
    let t = (16.0 - d) / 2.0;
    near((d - end) / (down - t), lean, 1e-9);
    near(d - (20.0 - t) * lean, 12.0, 1e-9);
    near(FULL - volume(&b), 2.0 * (cone(16.0, d, t) + cone(d, 12.0, 20.0 - t)), 1e-5);
    // the pins of 1 : 50
    let q = hole(&mut p, h);
    (q.head, q.d, q.taper) = (Head::None, 6.0.into(), Some("2 * atan(1/100)".into()));
    near(FULL - volume(&fine(&e, &p)), 2.0 * cone(6.0, 6.4, 20.0), 1e-5);
}

#[test]
fn what_no_tapered_hole_can_be() {
    let e = Engine::default();
    let mut s = Paper::new();
    s.dot([0.0, 0.0]).unwrap();
    let (mut p, _, k) = plate(&e, s);
    let h = p.add(Does::Hole(Hole { taper: Some(60.0.into()), ..plain(k, 12.0) }));
    let f = fault(&build(&e, &p), h);
    assert_eq!(f.why, "With this taper it comes to a point after 10.39 mm");
    f.fixes[0].apply(&mut p).unwrap();
    near(FULL - volume(&fine(&e, &p)), cone(12.0, 12.0 + 40.0 * 30f64.to_radians().tan(), 20.0), 1e-5);
    for bad in [0.0, -5.0, 170.0] {
        hole(&mut p, h).taper = Some(bad.into());
        let f = fault(&build(&e, &p), h);
        assert_eq!(f.why, "The taper has to be between 0.01° and 150°");
        f.fixes[0].apply(&mut p).unwrap();
        fine(&e, &p);
    }
}

#[test]
fn bores_for_every_pipe() {
    let e = Engine::default();
    for q in &PIPES {
        let mut s = Paper::new();
        s.dot([0.0, 0.0]).unwrap();
        let mut p = Part::new("t");
        let (w, t) = ((q.d * 2.0).ceil(), q.deep.ceil() + 10.0);
        p.add(Does::Simple(Simple { w: w.into(), l: w.into(), h: t.into(), ..Default::default() }));
        let k = p.add(Does::Sketch(Sketch { on: On::Top, draw: Drawing(s), ..Default::default() }));
        let h = p.add(Does::Hole(Hole { of: k, flip: true, fit: Fit::Pipe, screw: q.name.into(), ..Default::default() }));
        let b = fine(&e, &p);
        let gone = w * w * t - volume(&b);
        let want = if q.tapers() { cone(q.inner, q.inner - q.deep / 16.0, q.deep) + PI / 4.0 * q.bore(q.deep).powi(2) * (t - q.deep) } else { PI / 4.0 * q.tap * q.tap * t };
        near(gone / want, 1.0, 1e-7);
        // it is drawn as a thread
        let w = b.step(h).unwrap().did.threads.first().unwrap_or_else(|| panic!("{}", q.name));
        near(w.pitch, q.pitch, 1e-12);
        near(w.lean.abs(), if q.tapers() { 1.0 / 32.0 } else { 0.0 }, 1e-9);
    }
}

#[test]
fn a_pipe_that_is_not_deep_enough_or_not_known() {
    let e = Engine::default();
    let mut s = Paper::new();
    s.dot([0.0, 0.0]).unwrap();
    let (mut p, _, k) = plate(&e, s);
    let h = p.add(Does::Hole(Hole { of: k, fit: Fit::Pipe, screw: "1/4-18 NPT".into(), h: Some(6.0.into()), ..Default::default() }));
    let b = build(&e, &p);
    let r = &b.step(h).unwrap().remarks[0];
    assert!(r.why.starts_with("1/4-18 NPT needs"), "{}", r.why.english());
    r.fixes[0].apply(&mut p).unwrap();
    let b = fine(&e, &p);
    let (q, deep) = (pipe("1/4-18 NPT").unwrap(), hole(&mut p.clone(), h).h.clone().unwrap().0.parse::<f64>().unwrap());
    let end = q.bore(q.deep);
    near(FULL - volume(&b), cone(q.inner, end, q.deep) + PI / 4.0 * end * end * (deep - q.deep) + tip(end), 1e-5);
    hole(&mut p, h).screw = "G 7/3".into();
    let f = fault(&build(&e, &p), h);
    assert_eq!(f.why, "There is no pipe thread G 7/3 in the table");
    f.fixes[0].apply(&mut p).unwrap();
    near(FULL - volume(&build(&e, &p)), PI / 4.0 * pipe("G 1/4").unwrap().tap.powi(2) * deep + tip(pipe("G 1/4").unwrap().tap), 1e-5);
}

#[test]
fn threads_of_pipes_cut_for_real() {
    let e = Engine::default();
    for name in ["G 1/4", "Rc 1/4", "1/4-18 NPT"] {
        let q = pipe(name).unwrap();
        let mut s = Paper::new();
        s.dot([0.0, 0.0]).unwrap();
        let (mut p, _, k) = plate(&e, s);
        let h = p.add(Does::Hole(Hole { of: k, fit: Fit::Pipe, screw: name.into(), ..Default::default() }));
        let b = build(&e, &p);
        let was = volume(&b);
        let bore = wall(&b, h, |s| s == Side::Bore);
        let t = p.add(Does::Thread(Thread { on: vec![bore], real: true, ..Default::default() }));
        let b = fine(&e, &p);
        let w = b.step(t).unwrap().did.threads[0];
        near(w.pitch, q.pitch, 1e-12);
        near(w.len, if q.tapers() { q.deep } else { 20.0 }, 1e-6);
        // as deep as the norm has its thread: a cone as well, by the area it has halfway
        let want = w.takes(w.face) * w.len;
        let k = (was - volume(&b)) / want;
        // the tap runs out into the wall of the drill, by up to one more turn
        if q.tapers() { assert!((0.98..1.0 + q.pitch / q.deep).contains(&k), "{name}: {k}"); } else { near(k, 1.0, 1e-3); }
    }
}

#[test]
fn screws_in_inches() {
    let e = Engine::default();
    for q in INCHES.iter() {
        assert_eq!(screw(q.name).map(|s| s.name), Some(q.name));
        for (fit, d) in [(Fit::Clear, q.clear), (Fit::Thread, q.tap)] {
            let mut s = Paper::new();
            s.dot([0.0, 0.0]).unwrap();
            let (mut p, _, k) = plate(&e, s);
            p.add(Does::Hole(Hole { of: k, fit, screw: q.name.into(), head: Head::None, ..Default::default() }));
            near(FULL - volume(&fine(&e, &p)), PI / 4.0 * d * d * 20.0, 1e-5);
        }
    }
    // the cone of a flat head has 82 degrees in inches
    let q = screw("1/4-20 UNC").unwrap();
    let mut s = Paper::new();
    s.dot([0.0, 0.0]).unwrap();
    let (mut p, _, k) = plate(&e, s);
    p.add(Does::Hole(Hole { of: k, screw: q.name.into(), head: Head::Cone, ..Default::default() }));
    let t = (q.cone - q.clear) / 2.0 / 41f64.to_radians().tan();
    near(FULL - volume(&fine(&e, &p)), cone(q.cone, q.clear, t) + PI / 4.0 * q.clear * q.clear * (20.0 - t), 1e-5);
}

fn grid(n: &str, m: &str) -> Array { Array::Grid(Grid { a: Axis::X, n: n.into(), gap: 20.0.into(), b: Axis::Y, m: m.into(), gap2: 20.0.into() }) }
/// A plate with one hole near its corner, to be repeated.
fn drilled(e: &Engine) -> (Part, u32) {
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 100.0.into(), l: 60.0.into(), h: 20.0.into(), ..Default::default() }));
    let top = On::Face(wall(&build(e, &p), a, |s| matches!(s, Side::End(_))));
    let h = p.add(Does::Hole(Hole { on: top, spots: vec![Spot { x: (-40.0).into(), y: (-20.0).into() }], fit: Fit::Plain, head: Head::None, d: 6.0.into(), ..Default::default() }));
    (p, h)
}
fn pattern(p: &mut Part, id: u32) -> &mut Pattern { if let Does::Pattern(q) = &mut p.step_mut(id).unwrap().does { q } else { panic!() } }

#[test]
fn copies_left_out_and_moved() {
    let e = Engine::default();
    let (mut p, h) = drilled(&e);
    let t = p.add(Does::Pattern(Pattern { what: vec![h], how: grid("4", "3"), ..Default::default() }));
    let one = PI * 9.0 * 20.0;
    let b = fine(&e, &p);
    near(FULL - volume(&b), 12.0 * one, 1e-5);
    let was = numbers(&b, t);
    assert_eq!(was.len(), 11);
    pattern(&mut p, t).skip = vec![(1, 1), (2, 1)];
    let b = fine(&e, &p);
    near(FULL - volume(&b), 10.0 * one, 1e-5);
    // those that stay keep their names
    let now = numbers(&b, t);
    assert!(now.len() == 9 && now.iter().all(|n| was.contains(n)), "{was:?} {now:?}");
    let l = &b.step(t).unwrap().did.places;
    assert_eq!((l.len(), l.iter().filter(|q| !q.2).map(|q| q.0).collect::<Vec<_>>()), (12, vec![(1, 1), (2, 1)]));
    let at = l.iter().find(|q| q.0 == (3, 2)).unwrap().1;
    near(at.x, 20.0, 1e-3); near(at.y, 20.0, 1e-3);
    // one stands elsewhere: right at the edge half of it is left
    pattern(&mut p, t).other = vec![Other { at: (3, 0), x: 30.0.into(), ..Default::default() }];
    near(FULL - volume(&fine(&e, &p)), 9.5 * one, 1e-4);
    // everything left out is no mistake, but it is said
    pattern(&mut p, t).skip = (0..12).map(|i| (i % 4, i / 4)).collect();
    let b = build(&e, &p);
    assert_eq!(b.step(t).unwrap().remarks[0].why, "All copies are left out");
    near(FULL - volume(&b), one, 1e-5);
}

#[test]
fn a_ring_with_gaps() {
    let e = Engine::default();
    let (mut p, h) = drilled(&e);
    if let Does::Hole(q) = &mut p.step_mut(h).unwrap().does { q.spots = vec![Spot { x: 20.0.into(), y: 0.0.into() }]; }
    let t = p.add(Does::Pattern(Pattern { what: vec![h], how: Array::Ring(Ring { axis: Axis::Z, n: "6".into(), ..Default::default() }), skip: vec![(2, 0)], ..Default::default() }));
    let one = PI * 9.0 * 20.0;
    near(FULL - volume(&fine(&e, &p)), 5.0 * one, 1e-5);
    // around an axis that has a step of its own and stands elsewhere
    let a = p.add(Does::Axle(Axle { how: Rod::Along, of: Some(Axis::Z), ..Default::default() }));
    let at = p.steps.iter().position(|s| s.id == t).unwrap();
    p.move_step(a, at);
    if let Array::Ring(r) = &mut pattern(&mut p, t).how { r.axis = Axis::Step(a); }
    near(FULL - volume(&fine(&e, &p)), 5.0 * one, 1e-5);
}

#[test]
fn a_copy_with_sizes_of_its_own() {
    let e = Engine::default();
    let (mut p, h) = drilled(&e);
    let t = p.add(Does::Pattern(Pattern { what: vec![h], how: grid("4", "1"), other: vec![Other { at: (2, 0), own: vec![Instead { of: h, key: "d".into(), no: 0, is: 10.0.into() }], ..Default::default() }], ..Default::default() }));
    let was = { let mut q = p.clone(); pattern(&mut q, t).other.clear(); numbers(&build(&e, &q), t) };
    let b = build(&e, &p);
    sound(&p, &b);
    near(FULL - volume(&b), (3.0 * PI * 9.0 + PI * 25.0) * 20.0, 1e-5);
    assert_eq!(numbers(&b, t), was);
    // it goes along with everything else about the hole
    p.set_text(&At::Step(h, Key("d", 0)), "8").unwrap();
    if let Does::Hole(q) = &mut p.step_mut(h).unwrap().does { q.h = Some(5.0.into()); }
    let b = build(&e, &p);
    sound(&p, &b);
    near(FULL - volume(&b), 3.0 * (PI * 16.0 * 5.0 + tip(8.0)) + PI * 25.0 * 5.0 + tip(10.0), 1e-5);
    // a size that does not work is said, and which copy it is about
    pattern(&mut p, t).other[0].own[0].is = (-1.0).into();
    let f = fault(&build(&e, &p), t);
    assert!(f.why.starts_with("One copy has a size that does not work:"), "{}", f.why.english());
}

#[test]
fn a_copy_with_another_drawing() {
    let e = Engine::default();
    let mut p = Part::new("t");
    p.add(Does::Simple(Simple { w: 100.0.into(), l: 60.0.into(), h: 5.0.into(), ..Default::default() }));
    let mut s = Paper::new();
    let c = s.circle([-40.0, 0.0], 4.0).unwrap();
    let d = s.tie(app_sketch::ConKind::Dia(c)).unwrap();
    let k = p.add(Does::Sketch(Sketch { draw: Drawing(s), ..Default::default() }));
    let x = p.add(Does::Extrude(Extrude { of: k, h: 12.0.into(), ..Default::default() }));
    let no = d.number();
    let t = p.add(Does::Pattern(Pattern { what: vec![x], how: grid("4", "1"), other: vec![Other { at: (1, 0), own: vec![Instead { of: k, key: "size".into(), no, is: 12.0.into() }, Instead { of: x, key: "h".into(), no: 0, is: 20.0.into() }], ..Default::default() }], ..Default::default() }));
    let b = build(&e, &p);
    sound(&p, &b);
    near(volume(&b), 100.0 * 60.0 * 5.0 + 3.0 * PI * 16.0 * 7.0 + PI * 36.0 * 15.0, 1e-4);
    let _ = (t, Vec3::ZERO);
}

/// Every size of the tables in a nut and on a shaft, as a printer would need it.
#[test]
fn every_size_can_be_cut() {
    use rayon::prelude::*;
    let jobs: Vec<(&'static str, bool)> = INCHES.iter().map(|s| s.name).chain(PIPES.iter().map(|p| p.name)).flat_map(|n| [(n, true), (n, false)]).collect();
    let bad: Vec<String> = jobs.par_iter().filter_map(|(name, hollow)| {
        let e = Engine::default();
        let mut p = Part::new("t");
        let tube = pipe(name);
        let (d, pitch) = tube.map_or_else(|| screw(name).map(|s| (s.d, s.pitch)).unwrap(), |q| (q.d, q.pitch));
        let h = tube.map_or(8.0 * pitch, |q| q.deep).max(4.0 * pitch);
        let tapers = tube.is_some_and(|q| q.tapers());
        let on = if *hollow {
            p.add(Does::Simple(Simple { shape: Outline::Circle, d: (d * 1.6).into(), h: h.into(), ..Default::default() }));
            let mut s = Paper::new();
            s.dot([0.0, 0.0]).unwrap();
            let k = p.add(Does::Sketch(Sketch { draw: Drawing(s), ..Default::default() }));
            let h = p.add(Does::Hole(Hole { of: k, flip: true, head: Head::None, fit: if tube.is_some() { Fit::Pipe } else { Fit::Thread }, screw: (*name).into(), ..Default::default() }));
            wall(&build(&e, &p), h, |s| s == Side::Bore)
        } else if let (true, Some(q)) = (tapers, tube) {
            // the end of a pipe, as wide as the norm has it there
            let small = q.d - q.gauge / 16.0;
            let c = p.add(Does::Solid(Solid { shape: Round3::Cone, d: small.into(), d2: Num(format!("{}", small + h / 16.0)), h: h.into(), ..Default::default() }));
            wall(&build(&e, &p), c, |s| !matches!(s, Side::Start(_) | Side::End(_)))
        } else {
            let c = p.add(Does::Simple(Simple { shape: Outline::Circle, d: Num(format!("{d}")), h: h.into(), ..Default::default() }));
            wall(&build(&e, &p), c, |s| matches!(s, Side::Wall(_)))
        };
        let was = volume(&build(&e, &p));
        let t = p.add(Does::Thread(Thread { on: vec![on], size: (*name).into(), real: true, ..Default::default() }));
        let b = build(&e, &p);
        let what = if *hollow { "bore" } else { "shaft" };
        let done = b.step(t).unwrap();
        if done.is != Is::Fine || !done.remarks.is_empty() { return Some(format!("{name} {what}: {:?} {:?}", done.is, done.remarks)); }
        if b.bodies.iter().any(|s| !Occt.check(&s.body).unwrap().is_empty()) { return Some(format!("{name} {what}: broken")); }
        let w = done.did.threads[0];
        let k = (was - volume(&b)) / w.takes(w.face) / w.len;
        // the sum does not know that a cone gets narrower
        (!(if tapers { 0.95..1.05 } else { 0.998..1.002 }).contains(&k)).then(|| format!("{name} {what}: takes away {k:.3} of what it should"))
    }).collect();
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), jobs.len(), bad.join("\n"));
}
