//! A cover that is drawn from its housing follows that, wherever the two stand.
use app_doc::app_joint::Place;
use app_doc::beside::others;
use app_doc::steps::*;
use app_doc::{At, Beside, Face, Key, Part, Side};
use app_engine::ties::{of_edge, take};
use app_engine::{Built, Engine, Is, Order, flat, pick_edge};
use app_sketch::Sketch as Paper;
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::Kernel;

fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} instead of {b}"); }
#[track_caller]
fn fine(b: &Built) { assert!(b.steps.iter().all(|d| d.is == Is::Fine && d.remarks.is_empty()), "{:?}", b.steps.iter().map(|d| (&d.is, &d.remarks)).collect::<Vec<_>>()); }
fn link(cover: &mut Part, housing: &Part) { let h = housing.clone(); cover.others = others(&|id| (id == 1).then_some(&h), 2); }
fn link_to(cover: &Part, housing: &Part) -> Part { let (h, c) = (housing.clone(), cover.clone()); let mut out = cover.clone(); out.others = others(&|id| match id { 1 => Some(&h), 2 => Some(&c), _ => None }, 2); out }

/// A hollow box, 60 by 40 by 20, with a hole through its floor.
fn housing() -> Part {
    let mut p = Part::new("Housing");
    let a = p.add(Does::Simple(Simple { w: 60.0.into(), l: 40.0.into(), h: 20.0.into(), ..Default::default() }));
    let top = Face { step: a, side: Side::End(1), copy: 0, comp: 0, near: [0.0, 0.0, 20.0] };
    p.add(Does::Shell(Shell { open: vec![top], t: 3.0.into(), ..Default::default() }));
    p
}
/// A cover on its rim: everything around the upper face is projected, inside and outside, and the outer outline is pulled up.
fn cover(e: &Engine, h: &Part, at: Place) -> (Part, u32) {
    let mut q = Beside { of: 1, asm: 3, own: 2, comp: 1, ..Default::default() };
    q.set_at(&at);
    let mut p = Part::new("Cover");
    p.steps.push(std::sync::Arc::new(app_doc::Step { id: q.number(), name: "Housing".into(), does: Does::Beside(q.clone()), ..Default::default() }));
    p.now = 1;
    link(&mut p, h);
    let mut p = link_to(&p, h);
    let b = build(e, &p);
    fine(&b);
    assert!(b.bodies.is_empty(), "it is not a body of the cover");
    let s = &b.near[&q.number()][0];
    let up = at.dir(Vec3::Z);
    let f = flat(at.point(Vec3::new(0.0, 0.0, 20.0)), up);
    let (mut sk, mut ties, mut on) = (Paper::new(), vec![], None);
    for (i, k) in s.body.edges().unwrap().iter().enumerate() {
        let Some(Pick::Edge(name)) = pick_edge(s, i) else { continue };
        let Some((l, high)) = of_edge(s, i, name, &f).unwrap() else { continue };
        if high.abs() > 1e-6 { continue; }
        for j in k.faces { if let kern_script::kernel::FaceKind::Flat { normal } = s.body.faces().unwrap()[j].kind && normal.dot(up) > 0.999 { on = Some(s.faces[j]); } }
        for (g, from) in l { ties.push((take(&mut sk, &g, false).unwrap().number(), from)); }
    }
    assert_eq!(ties.len(), 8);
    let k = p.add(Does::Sketch(Sketch { on: On::Face(on.unwrap()), draw: Drawing(sk), ties, ..Default::default() }));
    p.add(Does::Extrude(Extrude { of: k, h: 2.0.into(), result: Blend::New, ..Default::default() }));
    (link_to(&p, h), k)
}

fn follows(at: Place) {
    let (e, mut h) = (Engine::default(), housing());
    let (p, _) = cover(&e, &h, at);
    let b = build(&e, &p);
    fine(&b);
    // the rim: 60 * 40 - 54 * 34 = 564
    near(volume(&b), 564.0 * 2.0);
    h.set_text(&At::Step(1, Key::new("w")), "90").unwrap();
    h.set_text(&At::Step(1, Key::new("h")), "35").unwrap();
    h.set_text(&At::Step(2, Key::new("t")), "5").unwrap();
    let mut p = link_to(&p, &h);
    let b = build(&e, &p);
    fine(&b);
    near(volume(&b), 1200.0 * 2.0);
    // it stands on the rim, as high as that is now
    let low = b.bodies[0].body.bounds().unwrap();
    let lid = at.point(Vec3::new(0.0, 0.0, 36.0));
    assert!(low.center().dist(lid) < 1e-6, "{:?} instead of {lid:?}", low.center());
    b.refresh(&mut p);
    let again = build(&e, &p);
    fine(&again);
    near(volume(&again), volume(&b));
}

#[test]
fn it_follows_where_both_stand_alike() { follows(Place::HOME); }
#[test]
fn it_follows_where_the_other_is_turned_and_shifted() { follows(Place::turned(Vec3::new(5.0, -3.0, 2.0), Vec3::new(1.0, 2.0, -0.5), 73.0).unwrap()); follows(Place::shift(10.0, 0.0, -7.0)); }

#[test]
fn it_stays_as_it_is_when_the_other_part_is_gone() {
    let (e, h) = (Engine::default(), housing());
    let (mut p, k) = cover(&e, &h, Place::HOME);
    // on a plane of its own
    if let Some(Does::Sketch(q)) = p.step_mut(k).map(|s| &mut s.does) { q.on = On::Top; }
    p.others = Default::default();
    let b = build(&e, &p);
    near(volume(&b), 564.0 * 2.0);
    assert!(b.steps[0].remarks[0].why.contains("Housing is not in this project any more"), "{:?}", b.steps[0].remarks);
    assert!(b.steps[1].remarks[0].why.contains("8 projected lines"), "{:?}", b.steps[1].remarks);
}

#[test]
fn nothing_of_the_other_part_can_be_changed_from_here() {
    let (e, h) = (Engine::default(), housing());
    let (mut p, _) = cover(&e, &h, Place::HOME);
    let of = *build(&e, &p).near.values().next().unwrap()[0].faces.first().unwrap();
    let id = p.add(Does::Erase(Erase { faces: vec![of] }));
    let b = build(&e, &link_to(&p, &h));
    assert!(matches!(b.step(id).unwrap().is, Is::Fails(_)));
    near(volume(&b), 564.0 * 2.0);
}

#[test]
fn it_goes_up_to_a_face_of_the_other() {
    let (e, mut h) = (Engine::default(), housing());
    let (mut p, _) = cover(&e, &h, Place::shift(0.0, 0.0, 30.0));
    let b = build(&e, &p);
    // the underside of the housing, 30 above
    let foot = *b.near.values().next().unwrap()[0].faces.iter().min_by(|a, b| a.near[2].total_cmp(&b.near[2])).unwrap();
    p.add(Does::Simple(Simple { w: 4.0.into(), l: 4.0.into(), to: To::Face(foot), result: Blend::New, ..Default::default() }));
    let b = build(&e, &link_to(&p, &h));
    fine(&b);
    near(volume(&b), 564.0 * 2.0 + 16.0 * 30.0);
    h.set_text(&At::Step(1, Key::new("w")), "70").unwrap();
    fine(&build(&e, &link_to(&p, &h)));
}
/// A plane midway between two faces of the other part, and the axis where two of them cross.
#[test]
fn planes_and_axes_go_by_the_other_part() {
    let (e, mut h) = (Engine::default(), housing());
    let (p, _) = cover(&e, &h, Place::HOME);
    let id = p.besides().next().unwrap().0;
    let side = |b: &Built, n: Vec3| *b.near[&id][0].faces.iter().max_by(|a, b| Vec3::new(a.near[0], a.near[1], a.near[2]).dot(n).total_cmp(&Vec3::new(b.near[0], b.near[1], b.near[2]).dot(n))).unwrap();
    let b = build(&e, &p);
    let (left, right, back) = (side(&b, -Vec3::X), side(&b, Vec3::X), side(&b, Vec3::Y));
    let mut p = p;
    let m = p.add(Does::Plane(Plane { how: Lies::Midway, from: On::Face(left), to: Some(On::Face(right)), ..Default::default() }));
    let a = p.add(Does::Axle(Axle { how: Rod::Cross, a: Some(On::Face(right)), b: Some(On::Face(back)), ..Default::default() }));
    for s in [m, a] { assert!(p.step(s).unwrap().uses().contains(&id)); }
    for (w, l) in [(60.0, 40.0), (80.0, 50.0)] {
        let first = h.steps[0].id;
        if let Does::Simple(q) = &mut h.step_mut(first).unwrap().does { (q.w, q.l) = (w.into(), l.into()); }
        let b = build(&e, &link_to(&p, &h));
        fine(&b);
        assert!(b.planes[&m].origin().x.abs() < 1e-9 && b.planes[&m].z().cross(Vec3::X).norm() < 1e-9);
        let (o, d) = b.axles[&a];
        assert!((o.x - w / 2.0).abs() < 1e-9 && (o.y - l / 2.0).abs() < 1e-9 && d.dist(Vec3::Z) < 1e-9, "{o:?} {d:?}");
    }
}

/// It names one size of the other part, and that stays the same one when rows before it are moved or go.
#[test]
fn it_follows_one_size_of_the_other() {
    let (e, mut h) = (Engine::default(), housing());
    h.params.push(app_doc::Param { id: "wide".into(), v: "60".into(), note: String::new() });
    h.set_text(&At::Step(1, Key::new("w")), "wide").unwrap();
    let (mut p, _) = cover(&e, &h, Place::HOME);
    h.take_sizes("Name\twide\nA\t60\nB\t90\nC\t120\n").unwrap();
    let id = p.besides().next().unwrap().0;
    let c = h.no_of(2);
    if let Does::Beside(q) = &mut p.step_mut(id).unwrap().does { q.row = Some(c); }
    let rim = |w: f64| (w * 40.0 - (w - 6.0) * 34.0) * 2.0;
    near(volume(&build(&e, &link_to(&p, &h))), rim(120.0));
    h.move_variant(2, 0);
    near(volume(&build(&e, &link_to(&p, &h))), rim(120.0));
    h.remove_variant(1);
    near(volume(&build(&e, &link_to(&p, &h))), rim(120.0));
    h.set_text(&At::Row(0, "wide".into()), "100").unwrap();
    near(volume(&build(&e, &link_to(&p, &h))), rim(100.0));
}
