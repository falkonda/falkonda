//! Threads against volumes worked out by hand: along a helix every cut square to the axis takes away the same area.
use app_doc::names::{Face, Side};
use app_doc::steps::*;
use app_doc::{At, Key, Part};
use app_engine::{Built, Engine, Fault, Is, Order};
use kern_occt::Occt;
use kern_script::Kernel;
use std::f64::consts::PI;

mod common;

fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
#[track_caller]
fn fine(e: &Engine, p: &Part) -> Built {
    let b = build(e, p);
    for d in &b.steps { assert_eq!(d.is, Is::Fine, "{:?}", p.step(d.id).unwrap().does); assert!(d.remarks.is_empty(), "{:?}", d.remarks); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    common::said(e, p, &b);
    b
}
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
fn wall(b: &Built, step: u32, side: impl Fn(Side) -> bool) -> Face { *b.bodies.iter().flat_map(|s| s.faces.iter()).find(|f| f.step == step && side(f.side)).expect("no such face") }
fn fault(b: &Built, id: u32) -> Fault { match &b.step(id).unwrap().is { Is::Fails(f) => f.clone(), o => panic!("{o:?}") } }
fn set(p: &mut Part, id: u32, f: impl Fn(&mut Thread)) { if let Does::Thread(q) = &mut p.step_mut(id).unwrap().does { f(q) } }
fn rod(p: &mut Part, d: f64, h: f64) -> u32 { p.add(Does::Simple(Simple { shape: Outline::Circle, d: d.into(), h: h.into(), ..Default::default() })) }
#[track_caller]
fn near(a: f64, b: f64, k: f64) { assert!((a - b).abs() < k * b.abs(), "{a} instead of {b}"); }
/// How exact the winding faces are, as a part of what is taken away.
const EXACT: f64 = 5e-4;

#[test]
fn a_screw() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = rod(&mut p, 6.0, 12.0);
    let f = wall(&build(&e, &p), a, |s| matches!(s, Side::Wall(_)));
    let t = p.add(Does::Thread(Thread { on: vec![f], ..Default::default() }));
    // only drawn: nothing is cut, but it is known where it runs
    let b = build(&e, &p);
    assert_eq!(b.step(t).unwrap().is, Is::Fine);
    near(volume(&b), PI * 9.0 * 12.0, 1e-12);
    let w = b.step(t).unwrap().did.threads[0];
    assert_eq!((w.crest, w.pitch, w.len, w.hollow, w.open), (3.0, 1.0, 12.0, false, (true, true)));
    // for real
    set(&mut p, t, |q| q.real = true);
    near(PI * 9.0 * 12.0 - volume(&fine(&e, &p)), w.takes(3.0) * 12.0, EXACT);
    // the other way round it takes away as much
    set(&mut p, t, |q| q.left = true);
    near(PI * 9.0 * 12.0 - volume(&fine(&e, &p)), w.takes(3.0) * 12.0, EXACT);
}

#[test]
fn a_nut_and_a_blind_bore() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 16.0.into(), l: 16.0.into(), h: 10.0.into(), ..Default::default() }));
    let top = On::Face(wall(&build(&e, &p), a, |s| matches!(s, Side::End(_))));
    let h = p.add(Does::Hole(Hole { on: top, spots: vec![Spot::default()], fit: Fit::Plain, head: Head::None, d: 5.0.into(), ..Default::default() }));
    let was = volume(&build(&e, &p));
    let f = wall(&build(&e, &p), h, |s| s == Side::Bore);
    let t = p.add(Does::Thread(Thread { on: vec![f], size: "M6".into(), real: true, ..Default::default() }));
    let b = fine(&e, &p);
    let w = b.step(t).unwrap().did.threads[0];
    assert!(w.hollow && w.open == (true, true) && w.d.z < -0.9, "it begins at the top: {w:?}");
    near(was - volume(&b), w.takes(2.5) * 10.0, EXACT);

    // a blind one with a thread that is shorter than the bore
    if let Does::Hole(q) = &mut p.step_mut(h).unwrap().does { q.h = Some(8.0.into()); }
    set(&mut p, t, |q| q.len = Some(6.0.into()));
    let b = fine(&e, &p);
    let w = b.step(t).unwrap().did.threads[0];
    assert_eq!((w.open, w.len), ((true, false), 6.0));
    // longer than the bore is said, with what fits
    set(&mut p, t, |q| q.len = Some(9.0.into()));
    let q = fault(&build(&e, &p), t);
    assert_eq!((q.why.as_str(), q.fixes[0].say.as_str()), ("There is room for 8 mm of thread, not 9 mm", "Use 8 mm"));
    set(&mut p, t, |q| q.len = None);

    // a bore of another width does not go with it: either changes
    p.set_text(&At::Step(h, Key::new("d")), "6.8").unwrap();
    let q = fault(&build(&e, &p), t);
    assert_eq!((q.why.as_str(), q.fixes.iter().map(|f| f.say.as_str()).collect::<Vec<_>>()), ("An M6 thread needs a bore of ⌀5, and this one has ⌀6.8", vec!["Make the bore ⌀5", "Use M8"]));
    let mut r = p.clone();
    q.fixes[0].apply(&mut r).unwrap();
    assert_eq!(build(&e, &r).step(t).unwrap().is, Is::Fine);
    q.fixes[1].apply(&mut p).unwrap();
    assert_eq!(build(&e, &p).step(t).unwrap().is, Is::Fine);
}

/// Along an axis that lies, beginning at a shoulder's free end, and on two faces at once.
#[test]
fn bolts_that_lie() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 12.0.into(), l: 12.0.into(), h: 12.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let mut rods = vec![];
    for s in [1u32, 3] {
        // out of two sides of a cube
        let side = b.bodies[0].faces.iter().filter(|f| f.step == a && matches!(f.side, Side::Wall(_))).nth(s as usize - 1).copied().unwrap();
        rods.push(p.add(Does::Simple(Simple { on: On::Face(side), shape: Outline::Circle, y: 6.0.into(), d: 8.0.into(), h: 10.0.into(), ..Default::default() })));
    }
    let b = build(&e, &p);
    let was = volume(&b);
    let on: Vec<Face> = rods.iter().map(|r| wall(&b, *r, |s| matches!(s, Side::Wall(_)))).collect();
    let t = p.add(Does::Thread(Thread { on, size: "M8".into(), len: Some(7.0.into()), real: true, ..Default::default() }));
    let b = fine(&e, &p);
    let l = &b.step(t).unwrap().did.threads;
    assert_eq!(l.len(), 2);
    for w in l { assert!(w.open == (true, false) && w.d.z.abs() < 1e-9 && !w.hollow, "it begins at the free end: {w:?}"); }
    // it ends half a turn before its length at the closed end, with a slanted run-out that this does not count
    let least = 2.0 * l[0].takes(4.0) * (7.0 - 1.25);
    let most = 2.0 * l[0].takes(4.0) * 7.0;
    let is = was - volume(&b);
    assert!(is > least && is < most, "{is} is not between {least} and {most}");
}
