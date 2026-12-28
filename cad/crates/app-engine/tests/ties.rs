//! A drawing with edges of the part in it goes where these edges go.
use app_doc::names::{Side};
use app_doc::steps::*;
use app_doc::{At, Key, Part};
use app_engine::ties::{on_paper, take};
use app_engine::{Built, Engine, Is, Order, flat, pick_edge};
use app_sketch::{ConKind, Entity, EntityId, Sketch as Paper};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::Kernel;

fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} instead of {b}"); }
/// Takes all edges at a level into a new sketch on the face with this side.
fn taken(p: &mut Part, b: &Built, z: f64, on: On, want: impl Fn(&app_doc::Edge) -> bool) -> u32 {
    let f = flat(Vec3::new(0.0, 0.0, z), Vec3::Z);
    let (mut sk, mut ties) = (Paper::new(), vec![]);
    for s in &b.bodies { for i in 0..s.body.edges().unwrap().len() {
        let Some((g, high)) = on_paper(s, i, &f).unwrap() else { continue };
        let Some(Pick::Edge(name)) = pick_edge(s, i) else { continue };
        if high.abs() > 1e-6 || !want(&name) { continue; }
        ties.push((take(&mut sk, &g, false).unwrap().number(), name));
    } }
    p.add(Does::Sketch(Sketch { on, draw: Drawing(sk), ties, ..Default::default() }))
}

#[test]
fn a_drawing_follows_the_part() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 40.0.into(), l: 30.0.into(), h: 10.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let top = On::Face(*b.bodies[0].faces.iter().find(|f| f.step == a && matches!(f.side, Side::End(_))).unwrap());
    let h = p.add(Does::Hole(Hole { on: top.clone(), spots: vec![Spot { x: 5.0.into(), y: 0.0.into() }], fit: Fit::Plain, head: Head::None, d: 8.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    // the outline of the block and the rim of the hole
    let s = taken(&mut p, &b, 10.0, top, |_| true);
    let Does::Sketch(k) = &p.step(s).unwrap().does else { panic!() };
    assert_eq!((k.ties.len(), k.draw.0.entities().len(), k.draw.0.state().free), (5, 5, 0), "four lines that meet and a circle, and none of them can move");
    p.add(Does::Extrude(Extrude { of: s, h: 5.0.into(), result: Blend::New, ..Default::default() }));
    let hole = |d: f64| std::f64::consts::PI * d * d / 4.0;
    let ring = |b: &Built| Occt.mass(&b.bodies[1].body).unwrap().volume;
    let b = build(&e, &p);
    near(ring(&b), (1200.0 - hole(8.0)) * 5.0);

    // the block grows, the hole moves and gets wider: the drawing does the same
    p.set_text(&At::Step(a, Key::new("w")), "60").unwrap();
    p.set_text(&At::Step(h, Key::new("x")), "-12").unwrap();
    p.set_text(&At::Step(h, Key::new("d")), "11").unwrap();
    let b = build(&e, &p);
    assert!(b.steps.iter().all(|d| d.is == Is::Fine && d.remarks.is_empty()), "{:?}", b.steps.iter().map(|d| (&d.is, &d.remarks)).collect::<Vec<_>>());
    near(ring(&b), (1800.0 - hole(11.0)) * 5.0);
    // and it is written down, so that the next build begins there
    b.refresh(&mut p);
    let k = p.step(s).unwrap().sketch().unwrap();
    let c = k.entities().iter().find_map(|d| if let Entity::Circle { c, r } = d.what { Some((k.point(c).unwrap(), r)) } else { None }).unwrap();
    assert!((c.0.x + 12.0).abs() < 1e-9 && (c.1 - 5.5).abs() < 1e-9, "{c:?}");
    let again = build(&e, &p);
    near(ring(&again), ring(&b));

    // what is drawn onto it follows as well
    let mut q = p.clone();
    {
        let k = q.step_mut(s).unwrap().sketch_mut().unwrap();
        let line = k.entities().iter().find(|d| matches!(d.what, Entity::Line { a, b } if (k.point(a).unwrap().x - k.point(b).unwrap().x).abs() < 1e-9 && k.point(a).unwrap().x > 0.0)).unwrap().id;
        let own = k.circle([22.0, 4.0], 3.0).unwrap();
        let c = k.entity(own).unwrap().centre().unwrap();
        for w in [ConKind::Gap(c, line).value(8.0), ConKind::Dia(own).value(6.0)] { k.add(w).unwrap(); }
    }
    q.set_text(&At::Step(a, Key::new("w")), "80").unwrap();
    let b = build(&e, &q);
    b.refresh(&mut q);
    let k = q.step(s).unwrap().sketch().unwrap();
    let Some(Entity::Circle { c, .. }) = k.entities().iter().filter(|d| matches!(d.what, Entity::Circle { .. })).next_back().map(|d| d.what) else { panic!() };
    assert!((k.point(c).unwrap().x - 32.0).abs() < 1e-6, "{:?}", k.point(c));

    // the hole goes: its line stays, and holds on to nothing
    p.remove(&[h]);
    let Does::Sketch(k) = &p.step(s).unwrap().does else { panic!() };
    assert_eq!((k.ties.len(), k.draw.0.entities().len()), (4, 5));
    assert!(build(&e, &p).steps.iter().all(|d| d.is == Is::Fine && d.remarks.is_empty()));
}

/// An edge that is not there any more is said, with a way out, and the drawing stays as it was.
#[test]
fn a_lost_edge_is_said() {
    let e = Engine::default();
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { w: 40.0.into(), l: 30.0.into(), h: 10.0.into(), r: 5.0.into(), ..Default::default() }));
    let b = build(&e, &p);
    let top = On::Face(*b.bodies[0].faces.iter().find(|f| f.step == a && matches!(f.side, Side::End(_))).unwrap());
    let s = taken(&mut p, &b, 10.0, top, |_| true);
    let n = p.step(s).unwrap().sketch().unwrap().entities().len();
    assert_eq!(n, 8, "four sides and four round corners");
    p.add(Does::Extrude(Extrude { of: s, h: 5.0.into(), ..Default::default() }));
    p.set_text(&At::Step(a, Key::new("l")), "50").unwrap();
    near(volume(&build(&e, &p)), (2000.0 - (4.0 - std::f64::consts::PI) * 25.0) * 15.0);
    // without round corners four of the edges are gone
    p.set_text(&At::Step(a, Key::new("r")), "0").unwrap();
    let b = build(&e, &p);
    let r = &b.step(s).unwrap().remarks;
    assert!(r[0].why.contains("edges that it follows are gone"), "{r:?}");
    r[0].fixes[0].apply(&mut p).unwrap();
    assert!(build(&e, &p).step(s).unwrap().remarks.is_empty());
    let _ = EntityId::new(1);
}
