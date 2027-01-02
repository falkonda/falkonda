//! Letters on faces, against what their outlines say they take away or add.
use app_doc::names::{Face, Side};
use app_doc::steps::*;
use app_doc::{At, Key, Part, Project, What};
use app_engine::letters::{Letter, set, stroke};
use app_engine::shape::Shape;
use app_engine::{Built, Engine, Fault, Is, Mend, Order};
use app_sketch::{Piece, Point2};
use kern_occt::Occt;
use kern_script::Kernel;
use std::f64::consts::PI;

mod common;

fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
/// Every step works without a remark, the bodies are sound, and the script says the same.
#[track_caller]
fn fine(e: &Engine, p: &Part) -> Built {
    let b = build(e, p);
    for d in &b.steps { assert_eq!(d.is, Is::Fine, "{:?}", p.step(d.id).unwrap().does); assert!(d.remarks.is_empty(), "{:?}", d.remarks); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    common::said(e, p, &b);
    b
}
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
fn on(b: &Built, step: u32, side: impl Fn(Side) -> bool) -> On { On::Face(*b.bodies.iter().flat_map(|s| s.faces.iter()).find(|f| f.step == step && side(f.side)).expect("no such face")) }
fn top(b: &Built, step: u32) -> On { on(b, step, |s| matches!(s, Side::End(_))) }
fn wall(b: &Built, step: u32) -> On { on(b, step, |s| matches!(s, Side::Wall(_))) }
fn fault(b: &Built, id: u32) -> Fault { match &b.step(id).unwrap().is { Is::Fails(f) => f.clone(), o => panic!("{o:?}") } }
fn remarks(b: &Built, id: u32) -> Vec<String> { b.step(id).unwrap().remarks.iter().map(|f| f.why.english().to_string()).collect() }
fn alter(p: &mut Part, id: u32, f: impl Fn(&mut Letters)) { if let Does::Letters(q) = &mut p.step_mut(id).unwrap().does { f(q) } }
/// Gives the part a parameter, or the one it has another value.
fn param(p: &mut Part, name: &str, v: &str) {
    if !p.params.iter().any(|q| q.id == name) { let n = p.add_param(); p.rename_param(&n, name).unwrap(); }
    p.set_text(&At::Param(name.into()), v).unwrap();
}
/// The part after it was written into a file and read again.
fn again(p: &Part) -> Part { let mut f = Project::new("t"); f.add(What::Part(p.clone())); Project::read(&f.write()).unwrap().items[0].part().unwrap().clone() }
#[track_caller]
fn near(a: f64, b: f64, k: f64) { assert!((a - b).abs() <= k * b.abs(), "{a} instead of {b}"); }

fn block(p: &mut Part, w: f64, l: f64, h: f64) -> u32 { p.add(Does::Simple(Simple { w: w.into(), l: l.into(), h: h.into(), ..Default::default() })) }
fn rod(p: &mut Part, d: f64, h: f64) -> u32 { p.add(Does::Simple(Simple { shape: Outline::Circle, d: d.into(), h: h.into(), ..Default::default() })) }
fn say(on: On, words: &str) -> Letters { Letters { on, words: words.into(), ..Default::default() } }

/// The area between straight and round lines, exactly.
fn loop_area(r: &[(u32, Piece)]) -> f64 { r.iter().map(|(_, p)| match *p { Piece::Free(_) => p.trace(0.0, 1.0).windows(2).map(|w| w[0].cross(w[1]) / 2.0).sum(), Piece::Line { a, b } => a.cross(b) / 2.0, Piece::Arc { a, b, r, .. } => { let w = p.sweep(); a.cross(b) / 2.0 + r * r * (w - w.sin()) / 2.0 } }).sum::<f64>().abs() }
fn area(s: &Shape) -> f64 { loop_area(&s.outer) - s.holes.iter().map(|h| loop_area(h)).sum::<f64>() }
fn letters(l: &Letters) -> Vec<Letter> { set(&l.words, l.tall.0.parse().unwrap(), &l.stroke, &l.stand, Point2::ZERO, 0.0).unwrap() }
fn ink(l: &Letters) -> f64 { letters(l).iter().flat_map(|l| &l.shapes).map(area).sum() }

#[test]
fn engraved_and_raised_on_a_flat_face() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = block(&mut p, 60.0, 40.0, 10.0);
    let t = top(&build(&e, &p), a);
    let l = say(t, "M6 × 1\ngäoi 8%");
    let id = p.add(Does::Letters(l.clone()));
    let b = fine(&e, &p);
    near(24000.0 - volume(&b), ink(&l) * 0.4, 1e-6);
    // every letter has names of its own for its floor and its walls
    let mut floors: Vec<u32> = b.bodies[0].faces.iter().filter(|f| f.step == id && matches!(f.side, Side::End(_))).map(|f| f.copy).collect();
    floors.dedup();
    assert_eq!(floors.iter().collect::<std::collections::BTreeSet<_>>().len(), letters(&l).len());
    let names: Vec<&Face> = b.bodies[0].faces.iter().filter(|f| f.step == id).collect();
    assert!(names.iter().all(|f| matches!(f.side, Side::End(_) | Side::Wall(_))));
    assert!(names.iter().enumerate().all(|(i, f)| names[..i].iter().all(|g| (g.side, g.copy) != (f.side, f.copy))), "two faces with one name");
    // raised, by more, bold, and turned round
    alter(&mut p, id, |l| { l.result = Blend::Join; l.h = 1.5.into(); l.stroke = Stroke::Bold; l.turn = 30.0.into(); l.x = "3".into(); l.y = "-2".into(); });
    let q = Letters { stroke: Stroke::Bold, ..l.clone() };
    near(volume(&fine(&e, &p)) - 24000.0, ink(&q) * 1.5, 1e-6);
    // bodies of their own, for a second colour: they go into the part with a depth below nothing
    alter(&mut p, id, |l| { l.result = Blend::New; l.words = "Oi".into(); l.h = (-0.6).into(); });
    let b = fine(&e, &p);
    assert_eq!(b.bodies.len(), 4, "the part, O, and two for i");
    near(volume(&b) - 24000.0, ink(&Letters { words: "Oi".into(), ..q }) * 0.6, 1e-6);
}

#[test]
fn a_text_goes_with_the_part() {
    let e = Engine::default();
    let mut p = Part::new("Clamp");
    param(&mut p, "thick", "10");
    let a = block(&mut p, 80.0, 30.0, 10.0);
    if let Does::Simple(s) = &mut p.step_mut(a).unwrap().does { s.h = "thick".into(); }
    let t = top(&build(&e, &p), a);
    let id = p.add(Does::Letters(say(t, "{part} {thick}")));
    let six = |b: &Built, w: &str, h: f64| near(80.0 * 30.0 * h - volume(b), ink(&say(On::Top, w)) * 0.4, 1e-6);
    six(&fine(&e, &p), "Clamp 10", 10.0);
    param(&mut p, "thick", "6");
    // it lies on the top that has moved, and says the new size
    six(&fine(&e, &p), "Clamp 6", 6.0);
    alter(&mut p, id, |l| l.words = "{thik}".into());
    assert_eq!(fault(&build(&e, &p), id).why, "No parameter is called thik");
    alter(&mut p, id, |l| l.words = "  ".into());
    assert_eq!(fault(&build(&e, &p), id).why, "Type the words first");
    alter(&mut p, id, |l| { l.words = "ok".into(); l.h = 0.0.into(); });
    let f = fault(&build(&e, &p), id);
    assert_eq!((f.why.english(), f.fixes[0].does.clone()), ("The letters have no depth yet", Mend::Set(At::Step(id, Key("h", 0)), 0.4)));
}

/// What a letter takes away from a round face of radius `r`: a little less than on a flat one, as it gets narrower inside.
fn inside(l: &Letters, r: f64, h: f64) -> f64 { ink(l) * h * (1.0 - h / (2.0 * r)) }

#[test]
fn around_a_shaft_and_in_a_bore() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = rod(&mut p, 40.0, 30.0);
    let solid = PI * 400.0 * 30.0;
    let w = wall(&build(&e, &p), a);
    let l = Letters { y: 15.0.into(), ..say(w.clone(), "BREMSE 8") };
    let id = p.add(Does::Letters(l.clone()));
    let b = fine(&e, &p);
    // straight walls, so the letters themselves are as wide at the bottom as at the top, and a flat outline covers a bit more of a round face
    near(solid - volume(&b), ink(&l) * 0.4, 0.01);
    let floors = b.bodies[0].faces.iter().filter(|f| f.step == id && matches!(f.side, Side::End(_))).count();
    assert_eq!(floors, 7);
    assert!(b.bodies[0].faces.iter().filter(|f| f.step == id).all(|f| matches!(f.side, Side::End(_) | Side::Wall(_))));
    // raised, half way round, over the place where the wall is sewn together
    for x in [0.0, 31.4, 62.8, -40.0] {
        alter(&mut p, id, |l| { l.result = Blend::Join; l.h = 0.8.into(); l.x = x.into(); });
        near(volume(&fine(&e, &p)) - solid, ink(&l) * 0.8, 0.03);
    }
    // along the shaft
    alter(&mut p, id, |l| { l.turn = 90.0.into(); l.tall = 3.0.into(); l.result = Blend::Cut; });
    let small = Letters { tall: 3.0.into(), ..l.clone() };
    near(solid - volume(&fine(&e, &p)), ink(&small) * 0.8, 0.02);
    // in a bore
    let mut p = Part::new("t");
    let a = block(&mut p, 60.0, 60.0, 20.0);
    let t = top(&build(&e, &p), a);
    let h = p.add(Does::Hole(Hole { on: t, spots: vec![Spot::default()], fit: Fit::Plain, head: Head::None, d: 40.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let was = volume(&b);
    let id = p.add(Does::Letters(Letters { y: 10.0.into(), ..say(on(&b, h, |s| s == Side::Bore), "No 5") }));
    let l = Letters { ..say(On::Top, "No 5") };
    near(was - volume(&fine(&e, &p)), ink(&l) * 0.4, 0.01);
    alter(&mut p, id, |l| l.result = Blend::Join);
    near(volume(&fine(&e, &p)) - was, ink(&l) * 0.4, 0.01);
    assert!(inside(&l, 20.0, 0.4) < ink(&l) * 0.4);
}

#[test]
fn on_cones_balls_and_rings() {
    let e = Engine::default();
    for (s, k) in [(Solid { shape: Round3::Cone, d: 50.0.into(), d2: 20.0.into(), h: 30.0.into(), ..Default::default() }, 0.03), (Solid { d: 50.0.into(), ..Default::default() }, 0.03), (Solid { shape: Round3::Ring, d: 70.0.into(), d2: 24.0.into(), ..Default::default() }, 0.05)] {
        for on_side in [On::Top, On::Front] {
            let mut p = Part::new("t");
            let a = p.add(Does::Solid(Solid { on: on_side.clone(), ..s.clone() }));
            let b = build(&e, &p);
            let was = volume(&b);
            let round = b.bodies[0].body.clone();
            // the round face, not the flat ends of a cone
            let i = kern_occt::show::lies(&round).unwrap().iter().position(|l| !matches!(l.sits, kern_occt::show::Sits::Plane { .. })).unwrap();
            let f = b.bodies[0].faces[i];
            assert_eq!(f.step, a);
            // a cone that lies grows to the front, and its lines run from there to the back
            let place = match (s.shape == Round3::Cone, &on_side) { (false, _) => 0.0, (true, On::Top) => 14.0, _ => -14.0 };
            let l = Letters { x: if on_side == On::Front && s.shape == Round3::Cone { place } else { 0.0 }.into(), y: if on_side == On::Top { place } else { 0.0 }.into(), ..say(On::Face(f), "ALU 7") };
            let id = p.add(Does::Letters(l.clone()));
            near(was - volume(&fine(&e, &p)), ink(&l) * 0.4, k);
            alter(&mut p, id, |l| { l.result = Blend::Join; l.stand = Stand::Left; if place < 0.0 { l.x = (place - 10.0).into(); } });
            near(volume(&fine(&e, &p)) - was, ink(&l) * 0.4, k);
        }
    }
}

#[test]
fn what_does_not_fit_says_what_would() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = rod(&mut p, 10.0, 60.0);
    let w = wall(&build(&e, &p), a);
    let id = p.add(Does::Letters(Letters { y: 30.0.into(), tall: 12.0.into(), ..say(w, "WWW") }));
    let f = fault(&build(&e, &p), id);
    assert_eq!(f.why, "The letters are too large for this round face");
    f.fixes[0].apply(&mut p).unwrap();
    fine(&e, &p);
    alter(&mut p, id, |l| { l.tall = 3.0.into(); l.h = 5.5.into(); });
    assert_eq!(fault(&build(&e, &p), id).why, "The letters are too deep for this round face");

    // beside the part, over its edge, and right through it
    let mut p = Part::new("t");
    let a = block(&mut p, 40.0, 20.0, 2.0);
    let t = top(&build(&e, &p), a);
    let id = p.add(Does::Letters(say(t.clone(), "Hello")));
    fine(&e, &p);
    alter(&mut p, id, |l| l.y = 40.0.into());
    assert_eq!(fault(&build(&e, &p), id).why, "The letters lie beside the part");
    alter(&mut p, id, |l| { l.y = 0.0.into(); l.x = 14.0.into(); });
    let b = build(&e, &p);
    assert_eq!(b.step(id).unwrap().is, Is::Fine);
    assert!(remarks(&b, id).iter().any(|r| r.contains("hangs over an edge") || r.contains("beside the part")), "{:?}", remarks(&b, id));
    assert!(b.step(id).unwrap().remarks[0].at.is_some());
    alter(&mut p, id, |l| { l.x = 0.0.into(); l.h = 3.0.into(); });
    let b = build(&e, &p);
    assert_eq!(remarks(&b, id), ["The letters go right through, and pieces of the part come loose"]);
    assert_eq!(b.bodies.len(), 3, "the part and what was inside of e and o");
    alter(&mut p, id, |l| l.h = 1.98.into());
    assert_eq!(remarks(&build(&e, &p), id), ["Under the letters the part is only 0.02 mm thick"]);

    // on nothing at all they can only be raised
    let mut p = Part::new("t");
    let id = p.add(Does::Letters(say(On::Top, "Hi")));
    let f = fault(&build(&e, &p), id);
    assert_eq!(f.why, "There is nothing to engrave yet");
    f.fixes[0].apply(&mut p).unwrap();
    let b = fine(&e, &p);
    assert_eq!(b.bodies.len(), 3);
    assert_eq!(id, 1);
}

#[test]
fn other_steps_go_on_after_it() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = block(&mut p, 60.0, 30.0, 10.0);
    let t = top(&build(&e, &p), a);
    let id = p.add(Does::Letters(say(t.clone(), "Top 5")));
    // a hole in the same face, a round around it, and the text once more on the other side of a mirror
    p.add(Does::Hole(Hole { on: t.clone(), spots: vec![Spot { x: 24.0.into(), y: 9.0.into() }], fit: Fit::Plain, head: Head::None, d: 5.0.into(), ..Default::default() }));
    let b = fine(&e, &p);
    let side = *b.bodies[0].faces.iter().find(|f| f.step == a && matches!(f.side, Side::Wall(_))).unwrap();
    p.add(Does::Chamfer(Chamfer { at: vec![Pick::Face(side)], r: 1.0.into(), ..Default::default() }));
    let was = volume(&fine(&e, &p));
    alter(&mut p, id, |l| l.y = 8.0.into());
    p.add(Does::Mirror(Mirror { about: On::Front, what: vec![id], ..Default::default() }));
    near(was - volume(&fine(&e, &p)), ink(&say(t, "Top 5")) * 0.4, 1e-6);
    // written into a file and read again
    assert_eq!(again(&p).steps, p.steps);
    assert!(stroke(&Stroke::Thin, 6.0) < stroke(&Stroke::Bold, 6.0));
}

/// How long it takes: `cargo test --release -p app-engine --test words -- --ignored --nocapture speed`.
#[test]
#[ignore = "measures"]
fn speed() {
    for (name, round) in [("flat", false), ("round", true)] {
        for words in ["M6", "Upper link 7075", "The quick brown fox jumps\nover the lazy dog 0123456789"] {
            let e = Engine::default();
            let mut p = Part::new("t");
            let a = if round { rod(&mut p, 80.0, 60.0) } else { block(&mut p, 160.0, 60.0, 10.0) };
            let b = build(&e, &p);
            let l = Letters { y: if round { 30.0 } else { 0.0 }.into(), ..say(if round { wall(&b, a) } else { top(&b, a) }, words) };
            let id = p.add(Does::Letters(l));
            let b = build(&e, &p);
            let first = b.step(id).unwrap().ms;
            // the letters alone, without the part
            alter(&mut p, id, |l| { l.h = 0.5.into(); l.result = Blend::New; });
            let alone = build(&e, &p).step(id).unwrap().ms;
            alter(&mut p, id, |l| { l.h = 0.6.into(); l.result = Blend::Join; });
            let b = build(&e, &p);
            println!("{name:6} {:3} signs, {:4} faces: engraved {first:7.1} ms, the letters alone {alone:7.1} ms, raised {:7.1} ms, {:?}", words.chars().count(), b.bodies[0].faces.len(), b.step(id).unwrap().ms, b.step(id).unwrap().remarks);
        }
    }
}
