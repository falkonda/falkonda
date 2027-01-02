//! Moulds of parts whose numbers can be worked out by hand, and a look at whether the proof itself notices a wrong mould.
use app_mould::extras::{Extras, Kind, add, trays};
use app_mould::{Ask, Mould, Skin, Stop, make, prove, pulled, volume};
use kern_math::{Transform, Vec3};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Cancel, Ctx};
use kern_script::{Options, Runner};

fn body(src: &str) -> Body { let src = format!("b={src}"); let r = Runner::new(Occt).run(&src, &Options::default()); assert!(r.ok(), "{src}\n{r}"); r.bodies.iter().find(|b| b.0 == "b").unwrap().1[0].clone() }
fn cx() -> Ctx { Ctx::new(1, Cancel::default()) }
fn size(b: &Body) -> f64 { b.bounds().unwrap().size().norm() }
fn made(b: &Body, kind: Kind) -> (Mould, Skin) { make(&cx(), b, &Ask::usual(size(b), kind)).unwrap_or_else(|e| panic!("{e:?}")) }
#[track_caller]
fn sound(b: &Body, m: &Mould) {
    let p = prove(b, m, m.plan.px / 1.3).unwrap();
    assert!((p.filled / p.block - 1.0).abs() < 1e-6, "{} of the block is filled", p.filled / p.block);
    assert!(p.hits.is_empty(), "{:?}", p.hits);
    // by another way: no two pieces have anything in common
    let all: Vec<&Body> = [b, &m.upper, &m.lower].into_iter().chain(&m.slides).collect();
    for (i, x) in all.iter().enumerate() { for y in &all[i + 1..] { let c: f64 = Occt.boolean(&cx(), BoolOp::Intersection, &[x], &[y]).unwrap().iter().map(volume).sum(); assert!(c < 1e-6 * p.block, "two pieces share {c} mm³"); } }
    // and the movement itself, by the exact shapes
    let far = size(&m.block);
    let c = pulled(&cx(), b, m, &[0.003 * far, 0.03 * far, 0.12 * far, 0.35 * far]).unwrap();
    assert!(c < 1e-6 * p.block, "on the way out two pieces share {c} mm³");
}

#[test]
fn a_block_leaves_a_pocket() {
    let b = body("box(40, 30, 10)");
    let (m, _) = made(&b, Kind::Inject);
    sound(&b, &m);
    assert!(m.slides.is_empty() && m.plan.parting.line.is_level());
    // the flattest way is the best one
    assert!(m.plan.f.z().z.abs() > 0.999);
    let a = Ask::usual(size(&b), Kind::Inject);
    let block = (40.0 + 2.0 * a.side) * (30.0 + 2.0 * a.side) * (10.0 + 2.0 * a.over);
    assert!((volume(&m.block) / block - 1.0).abs() < 1e-9);
    assert!((volume(&m.upper) + volume(&m.lower) + 12_000.0 - block).abs() < 1e-3);
}

#[test]
fn a_hole_through_the_side_takes_a_slide() {
    let b = body("box(40, 40, 30) - box(34, 34, 40).at(0,0,3) - cylinder(4,20).rotate(X,90).at(0, -10, 15)");
    let (m, _) = made(&b, Kind::Inject);
    sound(&b, &m);
    assert_eq!(m.slides.len(), 1, "{:?}", m.plan);
    assert!(m.plan.slides[0].way().y < -0.999);
}

#[test]
fn a_notch_bends_the_line() {
    let b = body("box(60, 40, 12) - box(56, 36, 20).at(0,0,2) - box(10, 60, 6).at(0,0,4)");
    let (m, _) = make(&cx(), &b, &Ask { pull: Some(Vec3::Z), ..Ask::usual(size(&b), Kind::Inject) }).unwrap();
    sound(&b, &m);
    assert!(m.slides.len() < 2);
}

#[test]
fn a_cup_with_a_round_bottom_takes_a_core() {
    // opens across the handle, so the inside has to leave upwards
    let b = body("cylinder(30,70) + box(12, 8, 40).at(33, 0, 15) - sphere(25).at(0,0,30) - cylinder(25,60).at(0,0,30)");
    let (m, _) = make(&cx(), &b, &Ask { pull: Some(Vec3::Y), ..Ask::usual(size(&b), Kind::Inject) }).unwrap();
    sound(&b, &m);
    assert_eq!(m.slides.len(), 1);
    assert!(m.plan.slides[0].way().z > 0.999);
}

#[test]
fn what_is_closed_in_is_told_and_not_made() {
    // a bottle: wide inside, narrow neck, and no slide gets round the corner
    let b = body("cylinder(30,80) + cylinder(10,110) - cylinder(27,74).at(0,0,3) - cylinder(7,120).at(0,0,3)");
    match make(&cx(), &b, &Ask::usual(size(&b), Kind::Inject)) {
        Err(Stop::Held { at, room }) => { assert!(!at.is_empty() && room > 10_000.0); for p in at { assert!(b.bounds().unwrap().contains(p)); } }
        Err(e) => panic!("{e:?}"),
        Ok(_) => panic!("a bottle can't come out of a mould with a solid core"),
    }
}

/// A proof that never says no proves nothing.
#[test]
fn the_proof_notices_a_wrong_mould() {
    let b = body("box(40, 30, 10)");
    let (m, _) = made(&b, Kind::Inject);
    // the halves the other way round
    let turned = Mould { upper: m.lower.clone(), lower: m.upper.clone(), ..m.clone() };
    assert!(!prove(&b, &turned, m.plan.px).unwrap().hits.is_empty());
    // one half pushed sideways by a tenth of a millimetre
    let off = Occt.transform(&cx(), &m.upper, &Transform::translation(Vec3::new(0.1, 0.0, 0.0)), &{ let mut l: Vec<(u32, u32)> = m.upper.face_tags.iter().chain(&m.upper.edge_tags).flatten().map(|f| (*f, *f)).collect(); l.sort_unstable(); l.dedup(); l }).unwrap();
    assert!(!prove(&b, &Mould { upper: off, ..m.clone() }, m.plan.px).unwrap().hits.is_empty(), "a tenth of a millimetre was not seen");
    // a piece too few
    let side = Occt.cuboid(&cx(), &m.plan.f, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    let small = Mould { lower: side, ..m.clone() };
    let p = prove(&b, &small, m.plan.px).unwrap();
    assert!((p.filled / p.block - 1.0).abs() > 0.1);
    // a slide that is pulled the wrong way
    let c = body("box(40, 40, 30) - box(34, 34, 40).at(0,0,3) - cylinder(4,20).rotate(X,90).at(0, -10, 15)");
    let (m, _) = made(&c, Kind::Inject);
    let mut w = m.clone();
    w.plan.slides[0].f = kern_math::Frame::from_z(Vec3::ZERO, Vec3::Y).unwrap();
    assert!(!prove(&c, &w, m.plan.px).unwrap().hits.is_empty());
}

#[test]
fn pins_channels_and_trays() {
    let b = body("box(50, 30, 12) - box(46, 26, 20).at(0,0,2)");
    for kind in [Kind::Inject, Kind::Silicone, Kind::Print] {
        let (mut m, skin) = made(&b, kind);
        let whole = m.clone();
        let a = add(&cx(), &skin, &mut m, &Extras { kind, pins: true, feed: true, vents: true, from: None, vent: 0.02 }).unwrap();
        assert!(prove(&b, &m, m.plan.px / 1.3).unwrap().hits.is_empty(), "{kind:?}");
        assert!(a.pins.len() == 4 && a.gate.is_some() && a.missed.is_empty(), "{kind:?} {a:?}");
        // the four don't stand in a rectangle: turned by half a turn the halves don't fit
        let mid = a.pins.iter().fold(Vec3::ZERO, |s, p| s + p.0) / 4.0;
        assert!(a.pins.iter().any(|p| !a.pins.iter().any(|q| (p.0 + q.0 - mid * 2.0).norm() < 0.3 * p.1)));
        // the way in is open from outside to the part
        let (p, out) = a.gate.unwrap();
        for k in 1..8 { let q = p.lerp(out, k as f64 / 8.0); if kind != Kind::Inject { assert!(!Occt.contains(&m.upper, q).unwrap() && !Occt.contains(&m.lower, q).unwrap(), "{kind:?}: the channel is closed at {k}"); } }
        if kind == Kind::Silicone {
            // a tray and its half fill a box, and what it is filled with is the half
            let t = trays(&cx(), &m, 2.0).unwrap();
            for (t, h) in t.iter().zip([&m.upper, &m.lower]) { let s = Skin::new(t).unwrap().bounds.size(); assert!((volume(t) + volume(h) - s.x * s.y * s.z).abs() < 1e-6 * volume(h) + 1e-3); }
        }
        assert!(a.room > 0.0 || kind == Kind::Silicone, "{}", a.room);
        assert!((volume(&whole.block) - volume(&m.block)).abs() < 1e-9);
    }
}
