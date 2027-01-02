//! Plastic parts that fit together. What counts is measured on the finished bodies: nothing overlaps, and the gap is the same all round.
use app_doc::names::{Body as Name, Edge, Face};
use app_doc::plastic::*;
use app_doc::steps::*;
use app_doc::{At, Part};
use app_engine::{Built, Engine, Is, Order};
use kern_math::Vec3;
use kern_occt::show::{Sits, lies, trace};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Cancel, Ctx};

mod common;

fn built(p: &Part) -> (Engine, Built) { let e = Engine::default(); let b = e.build(p, &Order::default()).unwrap(); (e, b) }
#[track_caller]
fn fine(p: &Part) -> Built {
    let (e, b) = built(p);
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{} ({:?})", s.name, s.does); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    common::said(&e, p, &b);
    b
}
/// Without the way back from the script, for the many small changes.
#[track_caller]
fn quick(p: &Part) -> Built {
    let (_, b) = built(p);
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{} ({:?})", s.name, s.does); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    b
}
fn volume(b: &Body) -> f64 { Occt.mass(b).unwrap().volume }
fn cx() -> Ctx { Ctx::new(0, Cancel::default()) }
/// How much of two bodies is in the same place.
fn both(a: &Body, b: &Body) -> f64 { let v = Occt.boolean(&cx(), BoolOp::Intersection, &[a], &[b]).unwrap(); if std::env::var_os("WHERE").is_some() { for x in &v { println!("in both: {} in {:?}", volume(x), x.bounds().unwrap()); } } v.iter().map(volume).sum() }
fn moved(b: &Body, d: Vec3) -> Body { let same: Vec<(u32, u32)> = kern_occt::show::features(b).into_iter().map(|f| (f, f)).collect(); Occt.transform(&cx(), b, &kern_math::Transform::translation(d), &same).unwrap() }
#[track_caller]
fn near(a: f64, b: f64, by: f64) { assert!((a - b).abs() <= by, "{a} instead of {b}"); }

fn block(q: &mut Part, w: f64, l: f64, h: f64, r: f64) { q.add(Does::Simple(Simple { w: w.into(), l: l.into(), h: h.into(), r: r.into(), ..Default::default() })); }
/// A closed hollow box, cut in two at `z`.
fn halves(w: f64, l: f64, h: f64, r: f64, wall: f64, z: f64) -> Part {
    let mut q = Part::new("t");
    q.material = "abs".into();
    block(&mut q, w, l, h, r);
    q.add(Does::Shell(Shell { t: wall.into(), ..Default::default() }));
    let p = q.add(Does::Plane(Plane { from: On::Top, d: z.into(), ..Default::default() }));
    let b = quick(&q).bodies[0].id;
    q.add(Does::Split(Split { bodies: vec![b], by: On::Plane(p), ..Default::default() }));
    q
}
fn lower(b: &Built) -> usize { if b.bodies[0].body.bounds().unwrap().min.z < b.bodies[1].body.bounds().unwrap().min.z { 0 } else { 1 } }
/// A flat face that looks this way, and is this high.
fn face(b: &Built, k: usize, n: Vec3, d: f64) -> Face { let i = lies(&b.bodies[k].body).unwrap().iter().position(|l| matches!(l.sits, Sits::Plane { o, n: m } if m.dot(n) > 0.999 && (o.dot(n) - d).abs() < 1e-4)).unwrap_or_else(|| panic!("no face {n:?} {d}")); b.bodies[k].faces[i] }
/// The edge whose middle is nearest.
fn edge(b: &Built, k: usize, p: Vec3) -> Edge {
    let s = &b.bodies[k];
    let e = s.body.edges().unwrap();
    let mid = |i: usize| { let t = trace(&s.body, i); if t.len() == 2 { (t[0] + t[1]) * 0.5 } else { t[t.len() / 2] } };
    let i = (0..e.len()).min_by(|x, y| mid(*x).dist(p).total_cmp(&mid(*y).dist(p))).unwrap();
    assert!(mid(i).dist(p) < 0.5, "{:?} is not near {p:?}", mid(i));
    Edge::new(s.faces[e[i].faces[0]], s.faces[e[i].faces[1]], [e[i].mid.x, e[i].mid.y, e[i].mid.z])
}
fn worked(b: &Built) -> &app_engine::Worked { b.steps.last().unwrap().did.worked.as_ref().unwrap() }
fn rim(b: &Built, z: f64) -> On { On::Face(face(b, lower(b), Vec3::Z, z)) }
fn with_lip(q: &mut Part, z: f64, p: Plastic) { let b = quick(q); q.add(Does::Plastic(Plastic { on: rim(&b, z), ..p })); }
fn inner(b: &Built, w: f64, l: f64, wall: f64, z: f64) -> Vec<Seat> {
    let (x, y) = (w / 2.0 - wall, l / 2.0 - wall);
    [Vec3::new(x, 0.0, z), Vec3::new(-x, 0.0, z), Vec3::new(0.0, y, z), Vec3::new(0.0, -y, z)].map(|p| Seat { edge: edge(b, lower(b), p), ..Default::default() }).to_vec()
}

#[test]
fn a_lip_has_the_same_gap_all_round() {
    for (r, outside, way) in [(0.0, false, Way::Printed), (6.0, false, Way::Printed), (6.0, true, Way::Printed), (6.0, false, Way::Moulded), (0.0, true, Way::Moulded)] {
        let mut q = halves(80.0, 50.0, 30.0, r, 2.0, 15.0);
        with_lip(&mut q, 15.0, Plastic { flip: outside, way, ..Plastic::new(What::Lip) });
        let b = fine(&q);
        let (lo, hi) = (lower(&b), 1 - lower(&b));
        assert!(both(&b.bodies[lo].body, &b.bodies[hi].body) < 1e-6, "{r} {outside}");
        let w = worked(&b);
        let (g, h, t) = (w.size("gap").unwrap(), w.size("h").unwrap(), w.size("t").unwrap());
        near(t, (2.0 - g) / 2.0, 1e-9);
        // moved away by less than the gap, it touches in no direction; by more, it does in each
        let up = b.bodies[hi].body.clone();
        for k in 0..12 {
            let a = k as f64 * std::f64::consts::TAU / 12.0;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            let moved = |by: f64| moved(&up, d * by + Vec3::Z * 1e-4);
            assert!(both(&b.bodies[lo].body, &moved(0.97 * g)) < 1e-6, "{r} {outside} {k}");
            assert!(both(&b.bodies[lo].body, &moved(1.5 * g)) > 1e-6, "{r} {outside} {k}");
        }
        near(b.bodies[lo].body.bounds().unwrap().max.z, 15.0 + h, 1e-6);
    }
}

/// What the task asks for: two halves with four hooks, a lip and its groove.
#[test]
fn a_case_that_snaps_together() {
    for (material, way, wall, r, first) in [("abs", Way::Printed, 2.0, 5.0, true), ("absm", Way::Moulded, 2.5, 5.0, false), ("petg", Way::Printed, 3.0, 0.0, true), ("pcm", Way::Moulded, 2.0, 8.0, true)] {
        let (w, l) = (90.0, 60.0);
        let mut q = halves(w, l, 40.0, r, wall, 18.0);
        q.material = material.into();
        let b = quick(&q);
        let seats = inner(&b, w, l, wall, 18.0);
        let lip = Plastic { on: rim(&b, 18.0), way: way.clone(), ..Plastic::new(What::Lip) };
        let snap = Plastic { seats, way: way.clone(), ..Plastic::new(What::Snap) };
        // in either order
        if first { q.add(Does::Plastic(lip)); let b = quick(&q); let h = worked(&b).size("h").unwrap(); let up = inner(&b, w, l, wall, 18.0 + h); q.add(Does::Plastic(Plastic { seats: up, ..snap })); } else { q.add(Does::Plastic(snap)); q.add(Does::Plastic(lip)); }
        let b = fine(&q);
        assert_eq!(b.bodies.len(), 2);
        for s in &b.steps { assert!(s.remarks.is_empty(), "{material}: {:?}", s.remarks); }
        let (lo, hi) = (lower(&b), 1 - lower(&b));
        let (a, c) = (&b.bodies[lo].body, &b.bodies[hi].body);
        assert!(both(a, c) < 1e-6, "{material}");
        let did = b.steps.iter().filter_map(|s| s.did.worked.as_ref()).find(|w| w.size("y").is_some()).unwrap();
        let k = |k: &str| did.size(k).unwrap();
        println!("{material} {wall}: {:?}", did.sizes);
        for s in &did.says { println!("  {}: {} ({:?})", s.what.english(), s.is.english(), s.good); }
        // pulled straight apart the hooks hold, after the play of one gap
        let pulled = |by: f64| both(a, &moved(c, Vec3::Z * by));
        assert!(pulled(0.9 * k("gap")) < 1e-6, "{material}: it holds too early");
        let held = pulled(k("gap") + 0.1);
        near(held, 4.0 * k("w") * k("y") * 0.1, 0.03 * held);
        let strain = k("y") * k("t") / (1.09 * k("l") * k("l"));
        assert!(strain <= stuff(material, &way).most, "{material}: {strain}");
    }
}

#[test]
fn hooks_on_a_flat_lid() {
    // a box that is open, and a plate that lies on it
    let mut q = Part::new("t");
    q.material = "petg".into();
    block(&mut q, 80.0, 50.0, 25.0, 4.0);
    let b = quick(&q);
    q.add(Does::Shell(Shell { t: 2.0.into(), open: vec![face(&b, 0, Vec3::Z, 25.0)], ..Default::default() }));
    let p = q.add(Does::Plane(Plane { from: On::Top, d: 25.0.into(), ..Default::default() }));
    q.add(Does::Simple(Simple { on: On::Plane(p), w: 80.0.into(), l: 50.0.into(), h: 2.0.into(), r: 4.0.into(), result: Blend::New, ..Default::default() }));
    let b = quick(&q);
    with_lip(&mut q, 25.0, Plastic::new(What::Lip));
    // a lip of the lower half goes into a plate of 2 only so far
    let (_, bad) = built(&q);
    println!("{:?}", bad.steps.last().unwrap().is);
    q.steps.pop();
    q.now = q.steps.len();
    q.add(Does::Plastic(Plastic { seats: inner(&b, 80.0, 50.0, 2.0, 25.0), ..Plastic::new(What::Snap) }));
    let b = fine(&q);
    let w = worked(&b);
    assert!(w.says.iter().any(|s| s.what == "Stands on"), "{w:?}");
    assert!(b.steps.last().unwrap().remarks.is_empty(), "{:?}", b.steps.last().unwrap().remarks);
    assert!(both(&b.bodies[0].body, &b.bodies[1].body) < 1e-6);
    // the lid got them
    println!("{w:?} {:?}", b.bodies.iter().map(|b| b.body.bounds().unwrap()).collect::<Vec<_>>());
    assert!(b.bodies[1 - lower(&b)].body.bounds().unwrap().min.z < 20.0);
}

#[test]
fn a_round_box_gets_hooks_too() {
    let mut q = Part::new("t");
    q.material = "pa12".into();
    q.add(Does::Simple(Simple { shape: Outline::Circle, d: 60.0.into(), h: 40.0.into(), ..Default::default() }));
    q.add(Does::Shell(Shell { t: 2.5.into(), ..Default::default() }));
    let p = q.add(Does::Plane(Plane { from: On::Top, d: 20.0.into(), ..Default::default() }));
    let b = quick(&q).bodies[0].id;
    q.add(Does::Split(Split { bodies: vec![b], by: On::Plane(p), ..Default::default() }));
    with_lip(&mut q, 20.0, Plastic::new(What::Lip));
    let b = quick(&q);
    let z = 20.0 + worked(&b).size("h").unwrap();
    let k = lower(&b);
    let s = &b.bodies[k];
    let e = s.body.edges().unwrap();
    let i = (0..e.len()).find(|i| matches!(e[*i].kind, kern_script::kernel::EdgeKind::Circle { r, .. } if (r - 27.5).abs() < 1e-6) && (e[*i].mid.z - z).abs() < 1e-6).unwrap();
    let edge = Edge::new(s.faces[e[i].faces[0]], s.faces[e[i].faces[1]], [e[i].mid.x, e[i].mid.y, e[i].mid.z]);
    let round = std::f64::consts::TAU * 27.5;
    q.add(Does::Plastic(Plastic { seats: (0..4).map(|k| Seat { edge, along: (round * (k as f64 - 1.5) / 4.0).into() }).collect(), ..Plastic::new(What::Snap) }));
    let b = fine(&q);
    assert!(b.steps.last().unwrap().remarks.is_empty(), "{:?}", b.steps.last().unwrap().remarks);
    assert!(both(&b.bodies[0].body, &b.bodies[1].body) < 1e-6);
}

#[test]
fn bosses_meet_their_counterparts() {
    for (hold, way, screw) in [(Hold::Insert, Way::Printed, "M3"), (Hold::Direct, Way::Moulded, "M3"), (Hold::Direct, Way::Printed, "M2.5"), (Hold::Insert, Way::Printed, "M4")] {
        let mut q = halves(90.0, 60.0, 34.0, 4.0, 2.5, 18.0);
        let b = quick(&q);
        let floor = face(&b, lower(&b), Vec3::Z, 2.5);
        let spots = [(-35.0, -20.0), (35.0, -20.0), (35.0, 20.0), (-35.0, 20.0)].map(|(x, y): (f64, f64)| Spot { x: x.into(), y: y.into() }).to_vec();
        q.add(Does::Plastic(Plastic { on: On::Face(floor), spots, hold: hold.clone(), way, screw: screw.into(), ..Plastic::new(What::Boss) }));
        let b = fine(&q);
        assert!(b.steps.last().unwrap().remarks.is_empty(), "{:?}", b.steps.last().unwrap().remarks);
        let w = worked(&b);
        println!("{screw}: {:?}", w.sizes);
        for s in &w.says { println!("  {}: {} ({:?})", s.what.english(), s.is.english(), s.good); assert!(s.good != app_engine::Good::Bad); }
        let (lo, hi) = (&b.bodies[lower(&b)].body, &b.bodies[1 - lower(&b)].body);
        assert!(both(lo, hi) < 1e-6);
        // the way for the screw is free, and round it there is plastic
        let air = |b: &Body, x: f64, z: f64| !Occt.contains(b, Vec3::new(35.0 + x, 20.0, z)).unwrap();
        for z in [18.5, 22.0, 28.0, 31.0, 33.9] { assert!(air(hi, 0.0, z), "{z}"); }
        assert!(air(lo, 0.0, 17.0) && !air(lo, w.size("bore").unwrap() / 2.0 + 0.5, 15.0) && !air(hi, w.size("bore").unwrap() / 2.0 + 1.0, 18.5));
        near(lo.bounds().unwrap().max.z, 18.0, 1e-6);
    }
}

#[test]
fn a_film_that_folds() {
    for (material, way) in [("pp", Way::Moulded), ("tpu", Way::Printed), ("petg", Way::Printed)] {
        let mut q = Part::new("t");
        q.material = material.into();
        block(&mut q, 100.0, 40.0, 3.0, 0.0);
        let b = quick(&q);
        q.add(Does::Plastic(Plastic { on: On::Face(face(&b, 0, Vec3::Z, 3.0)), spots: vec![Spot { x: 5.0.into(), y: 3.0.into() }], way, ..Plastic::new(What::Hinge) }));
        let b = fine(&q);
        assert_eq!(b.bodies.len(), 1);
        let w = worked(&b);
        for s in &w.says { println!("{material} {}: {} ({:?})", s.what.english(), s.is.english(), s.good); }
        let film = w.size("film").unwrap();
        // across the plate, as thin as it says, and as wide
        for (x, z, is) in [(5.0, film - 0.02, true), (5.0, film + 0.02, false), (5.0 + w.size("land").unwrap() / 2.0 - 0.3, film + 0.03, false), (-20.0, 2.9, true), (30.0, 2.9, true)] { for y in [-19.5, 0.0, 19.5] { assert_eq!(Occt.contains(&b.bodies[0].body, Vec3::new(x, y, z)).unwrap(), is, "{material} {x} {y} {z}"); } }
        assert_eq!(w.says.last().unwrap().good == app_engine::Good::Bad, material == "petg", "{w:?}");
    }
}

#[test]
fn air_goes_through() {
    for holes in [Holes::Slot, Holes::Round, Holes::Hex] { for turn in [None, Some(30.0)] {
        let mut q = halves(90.0, 60.0, 34.0, 4.0, 2.5, 18.0);
        let b = quick(&q);
        let top = face(&b, 1 - lower(&b), Vec3::Z, 34.0);
        let was: f64 = b.bodies.iter().map(|b| volume(&b.body)).sum();
        q.add(Does::Plastic(Plastic { on: On::Face(top), spots: vec![Spot { x: 10.0.into(), y: 0.0.into() }], holes: holes.clone(), sizes: turn.map(|t: f64| Own { of: "turn".into(), to: t.into() }).into_iter().collect(), ..Plastic::new(What::Vent) }));
        let b = fine(&q);
        let open: f64 = b.steps.last().unwrap().did.shapes.iter().map(|s| { let p = s.all().flat_map(|p| { let mut t = p.1.trace(0.0, 1.0); t.pop(); t }).collect::<Vec<_>>(); (0..p.len()).map(|i| p[i].cross(p[(i + 1) % p.len()])).sum::<f64>() / 2.0 }).sum();
        let gone = was - b.bodies.iter().map(|b| volume(&b.body)).sum::<f64>();
        println!("{holes:?} {turn:?}: {:?}", worked(&b).says);
        near(gone, open * 2.5, 0.01 * gone);
    } }
}

#[test]
fn feet_find_their_corners() {
    for (pit, n) in [(false, 4.0), (true, 4.0), (false, 3.0), (false, 1.0), (true, 6.0)] {
        let mut q = halves(90.0, 60.0, 34.0, 9.0, 2.5, 18.0);
        let b = quick(&q);
        let ground = face(&b, lower(&b), -Vec3::Z, 0.0);
        let was: f64 = b.bodies.iter().map(|b| volume(&b.body)).sum();
        q.add(Does::Plastic(Plastic { on: On::Face(ground), pit, sizes: vec![Own { of: "n".into(), to: n.into() }], ..Plastic::new(What::Foot) }));
        let b = fine(&q);
        let more = b.bodies.iter().map(|b| volume(&b.body)).sum::<f64>() - was;
        let d = worked(&b).size("d").unwrap();
        let area = n * std::f64::consts::PI * d * d / 4.0;
        if pit { near(-more, area * worked(&b).size("deep").unwrap(), 1e-3 * -more); } else { assert!(more > area * 1.6 && more < area * 2.0, "{more} {area}"); }
    }
}

#[test]
fn what_cannot_be_is_explained() {
    let why = |q: &Part| { let (_, b) = built(q); let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!("it works") }; f.clone() };
    let mut one = Part::new("t");
    block(&mut one, 60.0, 40.0, 20.0, 0.0);
    let b = quick(&one);
    let top = On::Face(face(&b, 0, Vec3::Z, 20.0));
    let add = |p: Plastic| { let mut q = one.clone(); q.add(Does::Plastic(p)); q };
    assert!(why(&add(Plastic { on: top.clone(), ..Plastic::new(What::Lip) })).why.contains("Split"));
    assert!(why(&add(Plastic { seats: vec![Seat { edge: edge(&b, 0, Vec3::new(30.0, 0.0, 20.0)), ..Default::default() }], ..Plastic::new(What::Snap) })).why.contains("two halves"));
    for what in [What::Boss, What::Hinge, What::Vent, What::Foot, What::Lip, What::Snap] { assert!(why(&add(Plastic::new(what))).why.starts_with("Click"), "nothing picked yet"); }
    // too thick a lip is made thinner by a click
    let mut q = halves(80.0, 50.0, 30.0, 3.0, 2.0, 15.0);
    with_lip(&mut q, 15.0, Plastic { sizes: vec![Own { of: "t".into(), to: 1.9.into() }], ..Plastic::new(What::Lip) });
    let f = why(&q);
    // what it came to can be read all the same
    near(worked(&built(&q).1).size("t").unwrap(), 1.9, 1e-9);
    f.fixes[0].apply(&mut q).unwrap();
    quick(&q);
    // a size that followed by itself can be set as well
    let id = q.steps.last().unwrap().id;
    q.set_value(&At::Step(id, Key::new("gap")), 0.3).unwrap();
    near(worked(&quick(&q)).size("gap").unwrap(), 0.3, 1e-9);
    let _ = Name { step: 0, piece: 0 };
}
