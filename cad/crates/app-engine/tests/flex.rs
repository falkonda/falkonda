//! Finished bodies that are bent, twisted, tapered and stretched, as steps.
use app_doc::names::Side;
use app_doc::steps::*;
use app_doc::{Body, Num, Part, Project, What};
use app_engine::script::{Said, read, write};
use app_engine::{Built, Engine, Is, Order};
use kern_occt::Occt;
use kern_script::Kernel;
use std::collections::BTreeSet;
use std::f64::consts::PI;

mod common;

fn built(p: &Part) -> Built { Engine::default().build(p, &Order::default()).unwrap() }
fn body(step: u32) -> Body { Body { step, piece: 0 } }
fn block(q: &mut Part, w: f64, l: f64, h: f64, result: Blend) -> u32 { q.add(Does::Simple(Simple { shape: Outline::Rect, w: w.into(), l: l.into(), h: h.into(), result, ..Default::default() })) }
fn flex(q: &mut Part, a: u32, how: Flexing, f: impl FnOnce(&mut Flex)) -> u32 { let mut x = Flex { bodies: vec![body(a)], how, ..Default::default() }; f(&mut x); q.add(Does::Flex(x)) }

/// Builds it, holds it against its script and its file, and gives the volume of each body.
#[track_caller]
fn fine(q: &Part) -> Vec<f64> {
    let e = Engine::default();
    let b = e.build(q, &Order::default()).unwrap();
    for s in &b.steps { assert!(matches!(s.is, Is::Fine), "{:?}", s.is); }
    for s in &b.bodies { assert!(Occt.check(&s.body).unwrap().is_empty()); }
    let own = b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).collect();
    let mut all = Project::new("t");
    all.add(What::Part(q.clone()));
    let text = all.write();
    assert!(text.starts_with("(cad-project 77 "), "{}", &text[..40]);
    assert_eq!(Project::read(&text).unwrap(), all);
    common::said(&e, q, &b);
    own
}
#[track_caller]
fn near(a: f64, b: f64, rel: f64) { assert!((a - b).abs() < rel * b, "{a} instead of {b}"); }
fn set(q: &mut Part, id: u32, k: &'static str, v: &str) { *q.step_mut(id).unwrap().numbers_mut().into_iter().find(|n| n.0.0 == k).unwrap().1 = Num::from(v); }

#[test]
fn a_bar_is_bent_and_its_numbers_change_later() {
    let mut q = Part::new("t");
    let a = block(&mut q, 10., 20., 100., Blend::New);
    let f = flex(&mut q, a, Flexing::Bend, |_| {});
    // about its middle a bar keeps its volume
    near(fine(&q)[0], 20000., 1e-9);
    let b = built(&q);
    let c = b.steps[1].did.curled.clone().unwrap();
    assert!(c.off.is_none() && c.most.is_none() && (c.flex.len - 100.).abs() < 1e-9);
    set(&mut q, f, "turn", "-45");
    near(fine(&q)[0], 20000., 1e-9);
    // the step before it changes: all of it is still bent
    set(&mut q, a, "h", "150");
    near(fine(&q)[0], 30000., 1e-9);
    assert!((built(&q).steps[1].did.curled.as_ref().unwrap().flex.len - 150.).abs() < 1e-9);
    // its inside keeps its length: what lies 5 mm further out on average is longer by that times the angle
    for (turn, sign) in [("90", 1.), ("-90", 1.)] {
        set(&mut q, f, "turn", turn);
        if let Does::Flex(x) = &mut q.step_mut(f).unwrap().does { x.keeps = Keeps::Inner; }
        near(fine(&q)[0], 200. * (150. + sign * 5. * PI / 2.), 1e-9);
        if let Does::Flex(x) = &mut q.step_mut(f).unwrap().does { x.keeps = Keeps::Outer; }
        near(fine(&q)[0], 200. * (150. - sign * 5. * PI / 2.), 1e-9);
    }
}

#[test]
fn every_way_and_every_direction() {
    for axis in [Axis::X, Axis::Y, Axis::Z] { for side in [0., 90., 30.] { for stays in [Stays::Start, Stays::Middle, Stays::End] {
        let mut q = Part::new("t");
        let long = |k: bool| if k { 100. } else { 10. };
        let a = block(&mut q, long(axis == Axis::X), long(axis == Axis::Y), long(axis == Axis::Z), Blend::New);
        let f = flex(&mut q, a, Flexing::Bend, |x| { x.axis = axis.clone(); x.side = side.into(); x.from = 20.0.into(); x.upto = 30.0.into(); x.stays = stays.clone(); });
        near(fine(&q)[0], 10000., 1e-9);
        for how in [Flexing::Twist, Flexing::Taper, Flexing::Stretch] {
            if let Does::Flex(x) = &mut q.step_mut(f).unwrap().does { x.how = how.clone(); x.one = side == 30.; }
            let b = built(&q);
            assert!(matches!(b.steps[1].is, Is::Fine), "{axis:?} {side} {how:?}: {:?}", b.steps[1].is);
            let v = Occt.mass(&b.bodies[0].body).unwrap().volume;
            match how {
                Flexing::Twist => near(v, 10000., 1e-9),
                Flexing::Stretch => near(v, 11000., 1e-9),
                // the width counts at the plane that stays
                _ => if side != 30. && stays == Stays::Start { near(v, 100. * (20. + 50. * (1. + 0.5 + 0.25) / 3. + 30. * 0.25), 1e-9) }
            }
        }
    } } }
    // and held against their scripts
    for how in [Flexing::Twist, Flexing::Taper, Flexing::Stretch] {
        let mut q = Part::new("t");
        let a = block(&mut q, 100., 12., 10., Blend::New);
        flex(&mut q, a, how, |x| { x.axis = Axis::X; x.from = 15.0.into(); x.turn = 30.0.into(); x.one = true; x.side = 90.0.into(); x.stays = Stays::Middle; });
        fine(&q);
    }
}

/// What a later step works on is found again, whatever becomes of the bend.
#[test]
fn faces_and_edges_keep_their_names() {
    let mut q = Part::new("t");
    let a = block(&mut q, 10., 30., 100., Blend::New);
    let h = q.add(Does::Hole(Hole { on: On::Right, spots: vec![Spot { x: 0.0.into(), y: 50.0.into() }], d: 8.0.into(), fit: Fit::Plain, ..Default::default() }));
    let names = |b: &Built| -> BTreeSet<String> { b.bodies[0].faces.iter().map(|f| format!("{}/{:?}", f.step, f.side)).collect() };
    let was = built(&q);
    for s in &was.steps { assert!(matches!(s.is, Is::Fine), "{:?}", s.is); }
    let was = names(&was);
    assert_eq!(was.len(), 8);
    let f = flex(&mut q, a, Flexing::Bend, |_| {});
    for (how, from) in [(Flexing::Bend, 0.), (Flexing::Bend, 20.), (Flexing::Twist, 0.), (Flexing::Taper, 0.), (Flexing::Taper, 20.), (Flexing::Stretch, 0.)] {
        if let Does::Flex(x) = &mut q.step_mut(f).unwrap().does { x.how = how.clone(); x.from = from.into(); x.turn = 60.0.into(); }
        let b = built(&q);
        assert!(matches!(b.steps[2].is, Is::Fine), "{:?}", b.steps[2].is);
        assert_eq!(names(&b), was, "{how:?} from {from}");
    }
    // the top end gets a round, and keeps it when the bend, the hole and the bar change
    if let Does::Flex(x) = &mut q.step_mut(f).unwrap().does { x.how = Flexing::Bend; x.from = 0.0.into(); }
    let top = *built(&q).bodies[0].faces.iter().find(|f| f.step == a && matches!(f.side, Side::End(_))).unwrap();
    q.add(Does::Round(Round { at: vec![Pick::Face(top)], r: 1.0.into(), ..Default::default() }));
    let one = fine(&q)[0];
    for (id, k, v) in [(f, "turn", "130"), (h, "d", "6"), (a, "h", "140"), (f, "from", "25"), (f, "turn", "-80")] {
        set(&mut q, id, k, v);
        let b = built(&q);
        for s in &b.steps { assert!(matches!(s.is, Is::Fine), "{k}={v}: {:?}", s.is); }
        assert!(b.bodies[0].faces.iter().filter(|f| f.step == 4).count() >= 4);
    }
    assert!(one < 30000.);
    fine(&q);
}

#[test]
fn says_when_it_would_run_into_itself() {
    let mut q = Part::new("t");
    let a = block(&mut q, 10., 20., 100., Blend::New);
    let f = flex(&mut q, a, Flexing::Bend, |x| x.turn = 400.0.into());
    let b = built(&q);
    let Is::Fails(e) = &b.steps[1].is else { panic!("it works") };
    assert!(e.why.starts_with("The body would run into itself from 360° on"), "{}", e.why.english());
    assert_eq!(b.steps[1].did.curled.as_ref().unwrap().most, Some(360.));
    // what it offers works
    e.fixes[0].apply(&mut q).unwrap();
    near(fine(&q)[0], 20000., 1e-9);
    let fails = |q: &Part| { let b = built(q); let Is::Fails(e) = &b.steps[1].is else { panic!("it works") }; e.clone() };
    set(&mut q, f, "turn", "90");
    set(&mut q, f, "from", "70");
    set(&mut q, f, "upto", "40");
    let e = fails(&q);
    assert!(e.why.contains("nothing between the two planes"), "{}", e.why.english());
    e.fixes[0].apply(&mut q).unwrap();
    fine(&q);
    if let Does::Flex(x) = &mut q.step_mut(f).unwrap().does { x.how = Flexing::Stretch; x.more = (-120.0).into(); }
    assert!(fails(&q).why.starts_with("Only 100 mm lie"), "{}", fails(&q).why.english());
    // a hole makes it smooth instead of exact, and it says how near
    let mut q = Part::new("t");
    let a = block(&mut q, 4., 30., 100., Blend::New);
    q.add(Does::Hole(Hole { on: On::Right, spots: vec![Spot { x: 0.0.into(), y: 50.0.into() }], d: 8.0.into(), fit: Fit::Plain, ..Default::default() }));
    flex(&mut q, a, Flexing::Bend, |_| {});
    let b = built(&q);
    let off = b.steps[2].did.curled.as_ref().unwrap().off.unwrap();
    assert!(off > 0. && off < 1e-7, "{off}");
}

/// The words of the language make the same step.
#[test]
fn words_make_steps() {
    let mut q = Part::new("t");
    block(&mut q, 10., 20., 100., Blend::New);
    let e = Engine::default();
    for (say, volume) in [("b=b.bend(90)", 20000.), ("b=b.bend(-60,to=Y,span=[20,80],hold=\"middle\")", 20000.), ("b=b.twist(45,span=[10,50])", 20000.), ("b=b.taper(0.5)", 100. / 3. * 350.), ("b=b.taper([0.5,1],to=Y)", 15000.), ("b=b.stretch(1.5,span=[0,50])", 25000.), ("b=b.bend(90,at=[5,0,0])", 200. * (100. + 5. * PI / 2.)), ("b=b.bend(30,axis=-Z)", 20000.)] {
        let b = e.build(&q, &Order::default()).unwrap();
        let s = write(&e, &q, &b);
        let Said::Part { part, .. } = read(&e, &q, &b, &s, say).unwrap_or_else(|e| panic!("{say}: {}", e.english())) else { panic!("{say}: nothing is ready") };
        let v = fine(&part);
        near(v[0], volume, 1e-9);
    }
}
