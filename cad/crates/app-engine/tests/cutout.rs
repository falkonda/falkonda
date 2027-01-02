//! What has to be cut out of a sheet for a body.
use app_doc::metal::{Flange, Plate};
use app_doc::steps::Does;
use app_doc::Part;
use app_engine::cutout::{Care, Cutout, cutout};
use app_engine::metal::{area, points};
use app_engine::{Engine, Order, pick_edge};
use kern_math::{Frame, Vec3};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Cancel, Chamfer, Ctx};

fn cx() -> Ctx { Ctx::new(1, Cancel::default()) }
fn at(x: f64, y: f64, z: f64) -> Frame { Frame::new(Vec3::new(x, y, z), Vec3::Z, Vec3::X).unwrap() }
fn block(x: f64, y: f64, z: f64, s: [f64; 3]) -> Body { Occt.cuboid(&cx(), &at(x - 0.5 * s[0], y - 0.5 * s[1], z - 0.5 * s[2]), Vec3::new(s[0], s[1], s[2])).unwrap() }
fn pin(x: f64, y: f64, z: f64, r: f64, h: f64) -> Body { Occt.cylinder(&cx(), &at(x, y, z), r, h).unwrap() }
fn cut(b: Body, tools: &[Body]) -> Body { let l = Occt.boolean(&cx(), BoolOp::Difference, &[&b], &tools.iter().collect::<Vec<_>>()).unwrap(); assert_eq!(l.len(), 1); l.into_iter().next().unwrap() }
fn size(c: &Cutout) -> (f64, Vec<f64>) { let a = |l: &Vec<_>| area(&points(l, 1e-4)).abs(); let mut h: Vec<f64> = c.holes.iter().map(a).collect(); h.sort_by(f64::total_cmp); (a(&c.outer), h) }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 2e-3 * b.abs().max(1.0), "{a} instead of {b}"); }
const PI: f64 = std::f64::consts::PI;

#[test]
fn a_plate_with_holes() {
    let c = cutout(&cut(block(0.0, 0.0, 0.0, [80.0, 50.0, 5.0]), &[pin(10.0, 0.0, -10.0, 4.0, 30.0), block(-20.0, 0.0, -10.0, [10.0, 6.0, 60.0])]), None).unwrap();
    let (o, h) = size(&c);
    near(o, 4000.0); assert_eq!(h.len(), 2); near(h[0], 16.0 * PI); near(h[1], 60.0);
    near(c.thick, 5.0); near(c.size.x, 80.0); near(c.size.y, 50.0);
    assert!(c.cares.is_empty() && c.marks.is_empty(), "{:?}", c.cares);
}
#[test]
fn whichever_way_it_stands() {
    let b = cut(block(0.0, 0.0, 0.0, [80.0, 50.0, 5.0]), &[pin(10.0, 5.0, -10.0, 4.0, 30.0)]);
    let f = Frame::new(Vec3::new(3.0, 9.0, -4.0), Vec3::new(1.0, 2.0, 0.5), Vec3::new(0.0, 1.0, 1.0)).unwrap();
    let c = cutout(&Occt.transform(&cx(), &b, &kern_math::Transform::from_frame(&f), &[(1, 1)]).unwrap(), None).unwrap();
    near(size(&c).0, 4000.0); near(size(&c).1[0], 16.0 * PI); near(c.size.x, 80.0); near(c.thick, 5.0);
}
#[test]
fn a_sink_is_cut_as_its_narrow_hole() {
    let sink = Occt.cone(&cx(), &at(0.0, 0.0, 3.0), 3.0, 5.5, 2.5).unwrap();
    let c = cutout(&cut(block(0.0, 0.0, 0.0, [80.0, 50.0, 10.0]), &[pin(0.0, 0.0, -10.0, 3.0, 30.0), sink]), None).unwrap();
    let (o, h) = size(&c);
    near(o, 4000.0); assert_eq!(h.len(), 1, "{h:?}"); near(h[0], 9.0 * PI);
    assert!(c.cares.iter().any(|c| matches!(c, Care::Milled(1))) && c.marks.is_empty(), "{:?}", c.cares);
}
#[test]
fn a_blind_hole_is_not_cut_and_a_pocket_lets_its_holes_through() {
    let c = cutout(&cut(block(0.0, 0.0, 0.0, [80.0, 50.0, 10.0]), &[pin(30.0, 0.0, 2.0, 3.0, 20.0), block(-10.0, 0.0, 11.0, [30.0, 20.0, 20.0]), pin(-10.0, 0.0, -20.0, 2.0, 60.0)]), None).unwrap();
    let (_, h) = size(&c);
    assert_eq!(h.len(), 1, "{h:?}"); near(h[0], 4.0 * PI);
    assert!(c.cares.contains(&Care::Milled(2)), "{:?}", c.cares);
}
#[test]
fn shallow_lines_are_engraved_and_seen_from_above() {
    // written on the lower side, off the middle
    let c = cutout(&cut(block(0.0, 0.0, 0.0, [80.0, 50.0, 6.0]), &[block(20.0, 10.0, -3.1, [20.0, 4.0, 0.6]), pin(30.0, -15.0, -20.0, 2.0, 60.0)]), None).unwrap();
    assert_eq!(c.marks.len(), 1); assert!(c.cares.is_empty(), "{:?}", c.cares);
    near(area(&points(&c.marks[0], 1e-4)).abs(), 80.0);
    // which hand it has: from the hole to the writing to the middle turns the other way, seen from below
    let mid = |l: &Vec<_>| { let p = points(l, 1e-3); p.iter().fold(kern_math::Vec2::ZERO, |a, b| a + *b) / p.len() as f64 };
    let (m, h, o) = (mid(&c.marks[0]), mid(&c.holes[0]), mid(&c.outer));
    assert!((h - o).cross(m - o) < 0.0, "it is mirrored: {m:?} {h:?} {o:?}");
}
#[test]
fn round_edges_do_not_make_it_smaller() {
    let b = block(0.0, 0.0, 0.0, [80.0, 50.0, 8.0]);
    let all: Vec<(usize, Chamfer)> = Occt.edges(&b).unwrap().iter().enumerate().filter(|(_, e)| e.mid.z.abs() > 3.9 || (e.mid.z).abs() < 1e-6 && e.len > 9.0).map(|(i, _)| (i, Chamfer { d1: 1.0, d2: 1.0, face: None })).collect();
    let c = cutout(&Occt.chamfer(&cx(), &b, &all).unwrap(), None).unwrap();
    near(size(&c).0, 4000.0);
    assert!(c.cares.contains(&Care::Rim), "{:?}", c.cares);
}
/// What stands on a plate makes the whole sheet as thick: said if it is little, refused if most would be milled away.
#[test]
fn what_stands_on_a_plate_is_said() {
    let on = |h: f64| Occt.boolean(&cx(), BoolOp::Union, &[&block(0.0, 0.0, 6.0, [80.0, 60.0, 12.0]), &block(0.0, 0.0, 12.0 + 0.5 * h, [30.0, 30.0, h])], &[]).unwrap().remove(0);
    let c = cutout(&on(2.0), None).unwrap();
    near(c.thick, 14.0);
    assert_eq!(c.cares, [Care::Raised]);
    assert!(cutout(&on(10.0), None).unwrap_err().why.contains("not as thick as the whole"));
}
#[test]
fn what_is_no_sheet_says_so() {
    for (b, w) in [(block(0.0, 0.0, 0.0, [20.0, 20.0, 20.0]), "bar"), (block(0.0, 0.0, 0.0, [200.0, 300.0, 80.0]), "too thick"), (Occt.sphere(&cx(), &at(0.0, 0.0, 0.0), 10.0).unwrap(), "flat")] {
        let e = cutout(&b, None).unwrap_err(); let e = format!("{e:?}"); assert!(e.contains(w), "{e:?}");
    }
}
#[test]
fn a_disc_is_flat_too() { let c = cutout(&pin(0.0, 0.0, 0.0, 30.0, 4.0), None).unwrap(); near(size(&c).0, 900.0 * PI); near(c.size.x, 60.0); }
#[test]
fn a_bent_one_is_laid_flat() {
    let e = Engine::default();
    let mut p = Part::new("Sheet");
    p.add(Does::Plate(Plate { w: 60.0.into(), l: 40.0.into(), ..Default::default() }));
    let b = e.build(&p, &Order::default()).unwrap();
    let s = &b.bodies[0];
    let i = s.body.edges().unwrap().iter().enumerate().filter(|(_, e)| e.len > 39.0 && e.len < 41.0).max_by(|a, b| (a.1.mid.x, a.1.mid.z).partial_cmp(&(b.1.mid.x, b.1.mid.z)).unwrap()).unwrap().0;
    let Some(app_doc::steps::Pick::Edge(g)) = pick_edge(s, i) else { panic!() };
    p.add(Does::Flange(Flange { edges: vec![g], ..Default::default() }));
    let b = e.build(&p, &Order::default()).unwrap();
    let s = &b.bodies[0];
    let known = cutout(&s.body, b.metals.get(&s.id)).unwrap();
    assert_eq!(known.bends.len(), 1); assert_eq!(known.cares, [Care::Bent(1)]);
    // without its history, as from a STEP file
    let c = cutout(&s.body, None).unwrap();
    assert!(c.cares.contains(&Care::Guessed) && c.bends.len() == 1, "{:?}", c.cares);
    near(c.size.x, known.size.x);
}
