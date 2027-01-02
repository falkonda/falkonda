//! The order in which a sheet is bent, against examples that others published.
mod common;
use app_doc::metal::{Curl, Flange, Form, Hem, Plate, Rule};
use app_doc::steps::{Does, Drawing, Num, On, Pick, Sketch as Drawn};
use app_doc::{Edge, Part};
use app_engine::metal::{Blank, unfold};
use app_engine::press::{self, PUNCHES, Plan, Thing};
use app_engine::{Built, Engine, Is, Order, pick_edge};
use app_sketch::Sketch;
use kern_math::Vec3;

fn n(v: f64) -> Num { v.into() }
fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
#[track_caller]
fn blank(b: &Built) -> Blank {
    for s in &b.steps { assert!(matches!(s.is, Is::Fine), "step {}: {:?}", s.id, s.is); }
    let s = &b.bodies[0];
    unfold(&s.body, &b.metals[&s.id], None).unwrap_or_else(|f| panic!("{f:?}"))
}
/// The edge whose middle is nearest to a place.
#[track_caller]
fn edge(b: &Built, at: [f64; 3]) -> Edge {
    let at = Vec3::new(at[0], at[1], at[2]);
    let (s, i, d) = b.bodies.iter().flat_map(|s| s.body.edges().unwrap().iter().enumerate().map(move |(i, e)| (s, i, e.mid.dist(at)))).min_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
    assert!(d < 1.3, "no edge near {at:?}, the next one is {d} away");
    let Some(Pick::Edge(e)) = pick_edge(s, i) else { panic!() };
    e
}
fn sheet(w: f64, l: f64, rule: Rule) -> Part { let mut p = Part::new("Sheet"); p.add(Does::Plate(Plate { w: n(w), l: n(l), rule, ..Default::default() })); p }
fn rule(t: f64, r: f64) -> Rule { Rule { t: n(t), r: n(r), ..Default::default() } }
/// The place in the middle of a bend, in the flat sheet.
fn mid(q: &Blank, i: usize) -> [f64; 2] { let l = q.bends[i].at[0]; let m = l.0 + (l.1 - l.0) * 0.5; [m.x, m.y] }
fn tell(q: &Blank, p: &Plan) { for (i, s) in p.strokes.iter().enumerate() { eprintln!("{i}: bends {:?} at {:?} {:.0} deg, {}{} {:?} V{} over {} spin {} stop {:?} hits {:?} {:?}", s.bends, mid(q, s.bends[0]), q.bends[s.bends[0]].th.to_degrees(), PUNCHES[s.punch].id, if s.back { " back" } else { "" }, s.windows, s.die, s.over, s.spin, s.stop, s.hits, p.say(i)); } }

/// A tray: nothing is in the way, and the short sides come first, as every handbook says for a box with four sides.
#[test]
fn a_tray_begins_with_its_short_sides() {
    let e = Engine::default();
    let mut p = sheet(200.0, 120.0, rule(1.5, 1.5));
    let b = build(&e, &p);
    p.add(Does::Flange(Flange { edges: [[0.0, -60.0, 1.5], [100.0, 0.0, 1.5], [0.0, 60.0, 1.5], [-100.0, 0.0, 1.5]].map(|q| edge(&b, q)).to_vec(), h: n(30.0), ..Default::default() }));
    let q = blank(&build(&e, &p));
    let plan = press::order(&q, None);
    tell(&q, &plan);
    assert!(plan.fits() && plan.strokes.len() == 4 && plan.tools() == 1);
    let long: Vec<f64> = plan.order().iter().map(|i| q.bends[*i].long()).collect();
    assert!(long[0] < long[2] && long[1] < long[3], "{long:?}");
}

/// The frame of Mate Precision, "The return flange goes deep": 14 x 14 inches, 1.5 high, with returns of 3 inches. A standard punch runs into the
/// returns, a gooseneck does not, and where returns stand across the bend it takes a punch with a window.
#[test]
fn a_deep_return_needs_a_gooseneck() {
    let e = Engine::default();
    let (w, h) = (355.6, 38.1);
    let mut p = sheet(w, w, rule(1.5, 1.5));
    let b = build(&e, &p);
    let a = 0.5 * w;
    let on = [[0.0, -a], [a, 0.0], [0.0, a], [-a, 0.0]];
    p.add(Does::Flange(Flange { edges: on.map(|q| edge(&b, [q[0], q[1], 1.5])).to_vec(), h: n(h), ..Default::default() }));
    let b = build(&e, &p);
    p.add(Does::Flange(Flange { edges: on.map(|q| edge(&b, [q[0] * (1.0 - 1.5 / a), q[1] * (1.0 - 1.5 / a), h])).to_vec(), h: n(76.2), from: n(80.0), upto: n(80.0), ..Default::default() }));
    let q = blank(&build(&e, &p));
    assert_eq!(q.bends.len(), 8);
    let straight = press::order(&q, press::punch("straight"));
    tell(&q, &straight);
    assert!(!straight.fits() && straight.strokes.iter().flat_map(|s| &s.hits).all(|h| h.0 == Thing::Punch));
    let plan = press::order(&q, None);
    tell(&q, &plan);
    assert!(plan.fits());
    assert!(plan.strokes.iter().any(|s| matches!(PUNCHES[s.punch].id, "goose" | "deep")));
    assert!(plan.strokes.iter().any(|s| !s.windows.is_empty()));
    // each return before its side
    for s in 0..2 { for i in &plan.strokes[2 * s].bends { assert!(q.bends[*i].long() < 250.0, "a side came before its return"); } }
}

/// The bracket of de Vin and others, "The generation of bending sequences in a CAPP system", figure 5: two ears in one line are bent first and in one stroke,
/// then both bends of one end directly after each other, the inner one first, then those of the other end.
#[test]
fn the_bracket_of_a_paper() {
    let e = Engine::default();
    let mut p = Part::new("Bracket");
    let mut s = Sketch::new();
    for w in [[-145.0, 105.0], [-145.0, 45.0], [-100.0, 0.0], [100.0, 0.0], [145.0, 45.0], [145.0, 105.0]].windows(2) { s.line(w[0], w[1]).unwrap(); }
    let of = p.add(Does::Sketch(Drawn { on: On::Front, draw: Drawing(s), ..Default::default() }));
    p.add(Does::Plate(Plate { form: Form::Path, of, wide: n(30.0), rule: rule(2.0, 2.0), ..Default::default() }));
    let b = build(&e, &p);
    // the ears stand on the upper half of both ends, on the same side
    p.add(Does::Flange(Flange { edges: [-1.0, 1.0].map(|x| edge(&b, [x * 145.0, 15.0, 75.0])).to_vec(), h: n(20.0), ..Default::default() }));
    let q = blank(&build(&e, &p));
    let plan = press::order(&q, None);
    tell(&q, &plan);
    assert!(plan.fits() && plan.strokes.len() == 5);
    assert_eq!((plan.strokes[0].parts.len(), plan.strokes[0].spin), (2, 0.0), "both ears in one stroke, before all else");
    // the ends of the sheet: an inner bend, the outer one of the same end, and the same at the other end
    let middle = 0.5 * q.size.x;
    let far = |i: usize| (mid(&q, plan.strokes[i].bends[0])[0] - middle).abs();
    let left = |i: usize| mid(&q, plan.strokes[i].bends[0])[0] < middle;
    assert!(left(1) == left(2) && left(3) == left(4) && left(1) != left(3), "both bends of an end after each other");
    assert!(far(3) < far(4), "the inner one first at the second end, else nothing is left to lean against");
    assert!(plan.strokes.iter().all(|s| s.stop.is_some()));
    // their order, which has the inner one first at both ends, fits too; ours turns the sheet once less
    let paper: Vec<usize> = [4, 1, 3, 0, 2].iter().flat_map(|i| q.bends[*i].faces.clone()).collect();
    let theirs = press::follow(&q, &paper, None);
    assert!(theirs.fits() && theirs.strokes.iter().all(|s| s.stop.is_some()));
    let turns = |p: &Plan| p.strokes.iter().filter(|s| s.spin > 0.0).count();
    assert!(turns(&plan) < turns(&theirs));
    // the same one after the other, if somebody wants the ears last
    let last: Vec<usize> = plan.strokes[1..].iter().flat_map(|s| s.faces.clone()).collect();
    let other = press::follow(&q, &last, None);
    tell(&q, &other);
    assert!(other.strokes.len() == 6 && other.strokes[4..].iter().all(|s| s.parts.len() == 1), "ears that stand apart are bent one by one");
}

/// Hems are bent sharp first and pressed flat then, and a roll is none of a press.
#[test]
fn a_hem_is_pressed_flat() {
    let e = Engine::default();
    let mut p = sheet(100.0, 60.0, rule(1.0, 1.0));
    let b = build(&e, &p);
    p.add(Does::Hem(Hem { edges: vec![edge(&b, [0.0, 30.0, 1.0])], curl: Curl::Closed, ..Default::default() }));
    let q = blank(&build(&e, &p));
    let plan = press::order(&q, None);
    tell(&q, &plan);
    assert!(plan.fits() && plan.strokes[0].flat && PUNCHES[plan.strokes[0].punch].id == "acute");
}
