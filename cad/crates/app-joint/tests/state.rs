//! What is loose, and which joints contradict each other.

mod common;
use app_joint::*;
use common::made::*;
use common::*;

fn free(a: &Assembly) -> usize { let s = a.state(); assert!(s.clash.is_none(), "{:?}", s.clash); s.free }

#[test]
fn ways_are_counted() {
    let mut a = Assembly::new();
    assert_eq!(a.state(), State::default());
    let (p, q) = (a.part("Plate"), a.part("Block"));
    a.set_ground(p, true).unwrap();
    assert_eq!((free(&a), a.state().loose), (6, vec![(q, 6)]));
    for (kind, n) in [(Kind::Rigid, 0), (Kind::Turning, 1), (Kind::Sliding, 1), (Kind::Cylinder, 2), (Kind::Flat, 3), (Kind::Ball, 3), (Kind::Screw { pitch: 2.0 }, 1), (Kind::Slot, 2)] {
        let j = a.tie(kind.between(on(p, 1.0, 2.0, 3.0), on(q, 0.0, 0.0, 0.0))).unwrap();
        assert!(a.solve().ok);
        assert_eq!(free(&a), n, "{kind:?}");
        a.set_on(j, false).unwrap();
        assert_eq!(free(&a), 6);
        a.remove_joint(j);
    }
    assert_eq!(free(&four_bar()), 1);
    let (a, top, _) = scissor(6);
    assert_eq!(free(&a), 1);
    assert_eq!(a.state().loose.iter().find(|l| l.0 == top), Some(&(top, 1)));
    // six for the platform, and each leg turns about itself in two parts that slide in each other without turning
    let (a, top, slides) = stewart();
    assert_eq!(free(&a), 12);
    assert_eq!(a.state().loose.iter().find(|l| l.0 == top), Some(&(top, 6)));
    let mut b = a.clone();
    for s in slides { let now = b.joint(s).unwrap().now(); b.set_drive(s, Some(now)).unwrap(); }
    assert_eq!(free(&b), 6, "only the legs still turn");
    assert_eq!(b.state().loose.iter().find(|l| l.0 == top), None);
}

/// A four-bar whose sides are alike: 100 on the ground, 40 up on both sides.
fn four_bar() -> Assembly { parallelogram(70.0) }
fn parallelogram(t: f64) -> Assembly {
    let mut a = Assembly::new();
    let [g, l, r, k] = ["Frame", "Left", "Right", "Top"].map(|n| a.part(n));
    a.set_ground(g, true).unwrap();
    let turn = |x: f64, y: f64, t: f64| Place { at: v(x, y, 0.0), ..Place::turned(Vec3::ZERO, Z, t).unwrap() };
    a.set_world(l, turn(0.0, 0.0, t)).unwrap();
    a.set_world(r, turn(100.0, 0.0, t)).unwrap();
    a.set_world(k, turn(40.0 * t.to_radians().cos(), 40.0 * t.to_radians().sin(), 0.0)).unwrap();
    a.tie(Kind::Turning.between(on(g, 0.0, 0.0, 0.0), on(l, 0.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Turning.between(on(l, 40.0, 0.0, 0.0), on(k, 0.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Turning.between(on(k, 100.0, 0.0, 0.0), on(r, 40.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Turning.between(on(r, 0.0, 0.0, 0.0), on(g, 100.0, 0.0, 0.0))).unwrap();
    a
}

/// Where slopes alone say something else than what really moves.
#[test]
fn special_places() {
    // flat: two ways to go on, but each of them is one
    for t in [0.0, 180.0, 1e-7, 30.0] { assert_eq!(free(&parallelogram(t)), 1, "at {t}°"); }
    // two bars stretched between two pins look as if they gave way
    let mut a = Assembly::new();
    let [g, l, r] = ["Frame", "Left", "Right"].map(|n| a.part(n));
    a.set_ground(g, true).unwrap();
    a.set_world(r, Place { at: v(100.0, 0.0, 0.0), ..Place::turned(Vec3::ZERO, Z, 180.0).unwrap() }).unwrap();
    a.tie(Kind::Turning.between(on(g, 0.0, 0.0, 0.0), on(l, 0.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Turning.between(on(l, 50.0, 0.0, 0.0), on(r, 50.0, 0.0, 0.0))).unwrap();
    let last = a.tie(Kind::Turning.between(on(g, 100.0, 0.0, 0.0), on(r, 0.0, 0.0, 0.0))).unwrap();
    assert_eq!((free(&a), a.state().loose.len()), (0, 0));
    // a little shorter between the pins and they are a firm triangle, still without a way
    a.edit(last, |j| j.a.at.x = 99.0).unwrap();
    assert!(a.solve().ok);
    holds(&a, 1e-9, 1e-9, "a triangle");
    assert_eq!(free(&a), 0);
}

#[test]
fn contradictions_name_the_right_joints() {
    // a triangle that cannot close, next to a chain that has nothing to do with it
    let mut a = Assembly::new();
    let [g, l, r, x, y] = ["Frame", "Left", "Right", "Lamp", "Shade"].map(|n| a.part(n));
    a.set_ground(g, true).unwrap();
    let ok = [a.tie(Kind::Turning.between(on(g, 0.0, 50.0, 0.0), on(x, 0.0, 0.0, 0.0)).name("Lamp")).unwrap(), a.tie(Kind::Turning.between(on(x, 30.0, 0.0, 0.0), on(y, 0.0, 0.0, 0.0)).name("Shade")).unwrap()];
    let j = [
        a.tie(Kind::Turning.between(on(g, 0.0, 0.0, 0.0), on(l, 0.0, 0.0, 0.0)).name("One")).unwrap(),
        a.tie(Kind::Turning.between(on(l, 50.0, 0.0, 0.0), on(r, 30.0, 0.0, 0.0)).name("Two")).unwrap(),
        a.tie(Kind::Turning.between(on(g, 100.0, 0.0, 0.0), on(r, 0.0, 0.0, 0.0)).name("Three")).unwrap(),
    ];
    let before = a.clone();
    let s = a.solve();
    assert!(!s.ok && a == before, "nothing moves");
    let s = a.state();
    let c = s.clash.unwrap();
    assert_eq!(c.joints, j);
    near(c.miss.unwrap().mm, 20.0, 1e-6, "100 between the pins and 80 of bars");
    assert_eq!(c.why, "“Three” cannot hold together with “One” and “Two”: they miss each other by 20 mm.");
    assert_eq!(s.free, 4, "without the last one both chains hang free");
    // two hinges that are not in one line
    let mut a = Assembly::new();
    let (box_, lid) = (a.part("Box"), a.part("Lid"));
    a.set_ground(box_, true).unwrap();
    let one = a.tie(Kind::Turning.between(on(box_, 0.0, 0.0, 0.0), on(lid, 0.0, 0.0, 0.0)).name("Hinge 1")).unwrap();
    let two = a.tie(Kind::Turning.between(on(box_, 0.0, 0.0, 80.0), on(lid, 0.0, 3.0, 80.0)).name("Hinge 2")).unwrap();
    let c = a.state().clash.unwrap();
    assert_eq!((c.joints, c.why.starts_with("“Hinge 1” and “Hinge 2” cannot hold together: they miss each other by ")), (vec![one, two], true), "{}", c.why.english());
    // the same with a limit that is in the way
    a.edit(two, |j| j.b.at.y = 0.0).unwrap();
    assert!(a.solve().ok);
    a.set_limits(one, Some(10.0), Some(90.0)).unwrap();
    a.set_drive(two, Some(-5.0)).unwrap();
    let c = a.state().clash.unwrap();
    assert_eq!((c.joints.len(), c.why.english()), (2, "“Hinge 1” would have to go to -5° to fit, but its limit is 10°."));
    a.set_drive(two, None).unwrap();
    a.set_drive(one, Some(100.0)).unwrap();
    assert_eq!(a.state().clash.unwrap().why, "“Hinge 1” is held at 100°, but its limit is 90°.");
    let _ = ok;
}

#[test]
fn rigid_joints_and_links_that_contradict() {
    let mut a = Assembly::new();
    let c = ["Plate", "Bracket", "Rib", "Cap"].map(|n| a.part(n));
    a.set_ground(c[0], true).unwrap();
    let r = |a: &mut Assembly, p, q, x: f64| a.tie(Kind::Rigid.between(on(p, x, 0.0, 0.0), on(q, 0.0, 0.0, 0.0))).unwrap();
    let j = [r(&mut a, c[0], c[1], 10.0), r(&mut a, c[1], c[2], 10.0), r(&mut a, c[2], c[3], 10.0), r(&mut a, c[0], c[2], 20.0)];
    assert!(a.solve().ok, "saying it twice is fine");
    assert_eq!(free(&a), 0);
    a.edit(j[3], |j| j.a.at.x = 20.5).unwrap();
    let k = a.state().clash.unwrap();
    assert_eq!(k.joints, [j[0], j[1], j[3]]);
    assert!(k.why.ends_with("they miss each other by 0.5 mm."), "{}", k.why.english());
    // links that go round in a circle
    let mut a = Assembly::new();
    let c = ["Frame", "Small", "Middle", "Large"].map(|n| a.part(n));
    a.set_ground(c[0], true).unwrap();
    let j: Vec<JointId> = (1..4).map(|i| a.tie(Kind::Turning.between(on(c[0], 30.0 * i as f64, 0.0, 0.0), on(c[i], 0.0, 0.0, 0.0)).name(["", "S", "M", "L"][i])).unwrap()).collect();
    a.link(j[0], j[1], ratio::gears(10, 20), None).unwrap();
    let l = a.link(j[1], j[2], ratio::gears(20, 40), None).unwrap();
    assert_eq!(free(&a), 1);
    let three = a.link(j[0], j[2], 0.25, None).unwrap();
    assert_eq!(free(&a), 1, "it says the same again");
    a.remove_link(three);
    let three = a.link(j[0], j[2], 0.25, Some(10.0)).unwrap();
    let k = a.state().clash.unwrap();
    assert_eq!(k.links.len(), 3);
    assert!(k.why.starts_with("These links lead back to where they began"), "{}", k.why.english());
    a.remove_link(three);
    a.set_drive(j[0], Some(80.0)).unwrap();
    a.set_limits(j[2], Some(-15.0), Some(15.0)).unwrap();
    let k = a.state().clash.unwrap();
    assert!(k.why.contains("limit is 15°"), "{}", k.why.english());
    a.set_limits(j[2], None, None).unwrap();
    a.set_drive(j[2], Some(0.0)).unwrap();
    let k = a.state().clash.unwrap();
    assert!(k.joints.contains(&j[0]) && k.joints.contains(&j[2]) && k.links.contains(&l), "{k:?}");
}
