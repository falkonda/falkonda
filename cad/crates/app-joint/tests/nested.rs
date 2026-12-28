//! Sub-assemblies: one piece by default, flexible when asked to, opened to work inside.

mod common;
use app_joint::*;
use common::*;

/// A hand on an arm: the palm is bolted to the arm, and two fingers slide on the palm against each other.
fn hand() -> (Assembly, [CompId; 6], [JointId; 4]) {
    let mut a = Assembly::new();
    let (base, arm, hand) = (a.part("Base"), a.part("Arm"), a.part("Hand"));
    let [palm, left, right] = ["Palm", "Left finger", "Right finger"].map(|n| a.part_in(hand, n).unwrap());
    a.set_ground(base, true).unwrap();
    a.set_hollow(hand, true).unwrap();
    a.set_place(hand, Place::shift(100.0, 0.0, 0.0)).unwrap();
    a.set_place(left, Place::shift(20.0, 10.0, 0.0)).unwrap();
    a.set_place(right, Place::shift(20.0, -10.0, 0.0)).unwrap();
    let j = [
        a.tie(Kind::Turning.between(on(base, 0.0, 0.0, 0.0), on(arm, 0.0, 0.0, 0.0)).name("Shoulder")).unwrap(),
        a.tie(Kind::Rigid.between(on(arm, 100.0, 0.0, 0.0), on(palm, 0.0, 0.0, 0.0))).unwrap(),
        a.tie(Kind::Sliding.between(Connector::new(palm, v(20.0, 0.0, 0.0), Y, X), Connector::new(left, Vec3::ZERO, Y, X)).name("Left").limits(0.0, 30.0)).unwrap(),
        a.tie(Kind::Sliding.between(Connector::new(palm, v(20.0, 0.0, 0.0), -Y, X), Connector::new(right, Vec3::ZERO, -Y, X)).name("Right")).unwrap(),
    ];
    a.link(j[2], j[3], 1.0, None).unwrap();
    assert!(a.solve().ok);
    (a, [base, arm, hand, palm, left, right], j)
}

#[test]
fn one_piece_or_flexible() {
    let (mut a, [_, arm, hand, palm, left, right], j) = hand();
    assert_eq!(a.state().free, 1, "the fingers sleep");
    let before: Vec<Place> = [palm, left, right].map(|c| a.component(c).unwrap().place).into();
    a.drive(j[0], 90.0).unwrap();
    assert_eq!([palm, left, right].map(|c| a.component(c).unwrap().place).to_vec(), before, "inside nothing changed, to the last bit");
    close(a.world(left).at, v(-10.0, 120.0, 0.0), 1e-12, "but all of it went along");
    close(a.component(hand).unwrap().place.at, v(0.0, 100.0, 0.0), 1e-12, "the hand itself");
    holds(&a, 1e-12, 1e-12, "as one piece");
    let e = a.drive(j[2], 20.0).unwrap_err();
    assert_eq!(e.why, "“Left” cannot move: the hand is one piece, not flexible.");
    // flexible, its own joints take part, and the arm goes on moving all of it
    a.set_flexible(hand, true).unwrap();
    assert_eq!(a.state().free, 1, "the shoulder is held, the hand can open");
    a.drive(j[2], 25.0).unwrap();
    close(a.world(left).at, v(-25.0, 120.0, 0.0), 1e-12, "open");
    close(a.world(right).at, v(25.0, 120.0, 0.0), 1e-12, "the other finger by the link");
    a.drive(j[0], 0.0).unwrap();
    close(a.world(left).at, v(120.0, 25.0, 0.0), 1e-12, "back in front");
    holds(&a, 1e-12, 1e-12, "flexible");
    // pulled at a finger both the arm turns and the hand opens
    for j in [j[0], j[2]] { a.set_drive(j, None).unwrap(); }
    let p = v(125.0, 25.0, 3.0);
    let mut d = Drag::new(left, p);
    let to = Place::turned(Vec3::ZERO, Z, 30.0).unwrap().point(v(125.0, 12.0, 3.0));
    let s = d.step(&mut a, to);
    assert!(s.ok && s.off < 1e-6, "{s:?}");
    assert!(a.joint(j[0]).unwrap().now() > 20.0 && a.joint(j[2]).unwrap().now() < 24.0);
    holds(&a, 1e-9, 1e-9, "pulled at a finger");
    let _ = arm;
}

#[test]
fn deep_inside() {
    // a box in a box in a box, a wheel in the innermost
    let mut a = Assembly::new();
    let base = a.part("Base");
    a.set_ground(base, true).unwrap();
    let mut boxes: Vec<CompId> = vec![];
    for i in 0..4 { let c = match boxes.last() { Some(&h) => a.part_in(h, format!("Box {i}")).unwrap(), None => a.part("Box 0") }; a.set_place(c, Place { at: v(5.0, 0.0, 1.0), ..Place::turned(Vec3::ZERO, Z, 30.0).unwrap() }).unwrap(); boxes.push(c); }
    let wheel = a.part_in(boxes[3], "Wheel").unwrap();
    let axle = a.tie(Kind::Turning.between(on(boxes[3], 3.0, 0.0, 0.0), on(wheel, 0.0, 0.0, 0.0)).name("Axle")).unwrap();
    let door = a.tie(Kind::Turning.between(on(base, 5.0, 0.0, 1.0), on(boxes[0], 0.0, 0.0, 0.0)).name("Door")).unwrap();
    // the wheel is put on its axle only once every box around it is flexible
    for (i, &b) in boxes.iter().enumerate() {
        assert!(a.solve().ok);
        // a box without joints is loose in a flexible one around it
        assert_eq!(a.state().free, 1 + 6 * i, "{i} boxes");
        assert_eq!(a.component(wheel).unwrap().place, Place::HOME);
        a.set_flexible(b, true).unwrap();
    }
    assert!(a.solve().ok);
    assert_eq!(a.state().free, 1 + 3 * 6 + 1);
    for w in boxes.windows(2) { a.tie(Kind::Rigid.between(Connector::from_frame(w[0], &a.component(w[1]).unwrap().place.frame().unwrap()), on(w[1], 0.0, 0.0, 0.0))).unwrap(); }
    assert!(a.solve().ok);
    assert_eq!(a.state().free, 2);
    a.drive(axle, 77.0).unwrap();
    a.drive(door, -40.0).unwrap();
    holds(&a, 1e-11, 1e-11, "four deep");
    // a holder that is held fast itself keeps what it holds, ground or not
    a.set_ground(boxes[1], true).unwrap();
    a.set_drive(door, None).unwrap();
    assert!(a.solve().ok);
    assert_eq!(a.state().free, 1, "on the ground means held in its holder, so only the door moves while the wheel is held");
}

#[test]
fn opened_to_work_inside() {
    let (mut a, [_, _, hand, palm, left, right], j) = hand();
    a.drive(j[0], 50.0).unwrap();
    let outside = a.world(hand);
    a.open(Some(hand)).unwrap();
    assert_eq!(a.opened(), Some(hand));
    // everything in the hand is loose in it, only joined to each other
    assert_eq!(a.state().free, 7);
    a.set_ground(palm, true).unwrap();
    assert_eq!(a.state().free, 1);
    a.drive(j[2], 5.0).unwrap();
    close(a.component(right).unwrap().place.at, v(20.0, -5.0, 0.0), 1e-12, "seen from the hand");
    assert_eq!(a.world(hand), outside, "the hand itself waits");
    let e = a.drive(j[0], 0.0).unwrap_err();
    assert_eq!(e.why, "“Shoulder” cannot move: it is not inside the hand, which is open.");
    // moved about in there, and then the hand comes after it
    a.set_ground(palm, false).unwrap();
    a.set_place(palm, Place { at: v(7.0, 2.0, 0.0), ..Place::turned(Vec3::ZERO, Z, 10.0).unwrap() }).unwrap();
    assert!(a.solve().ok);
    a.open(None).unwrap();
    assert!(a.solve().ok);
    holds(&a, 1e-11, 1e-11, "closed again");
    close(a.world(palm).at, outside.at, 1e-10, "the palm is on the arm");
    assert!(a.world(palm).angle_to(&outside) < 1e-10 && a.world(hand).at.dist(outside.at) > 1.0);
    let _ = left;
}

#[test]
fn moved_from_one_holder_to_another() {
    let (mut a, [base, arm, hand, palm, left, right], j) = hand();
    a.drive(j[0], 33.0).unwrap();
    let was = a.world(left);
    a.nest(left, Some(arm)).unwrap();
    close(a.world(left).at, was.at, 1e-12, "it stays where it is");
    assert!(a.world(left).angle_to(&was) < 1e-12);
    assert_eq!(a.nest(arm, Some(left)).unwrap_err().why, "The arm cannot go into itself.");
    assert_eq!(a.nest(arm, Some(arm)).unwrap_err().why, "The arm cannot go into itself.");
    a.nest(left, None).unwrap();
    assert_eq!(a.held(None).map(|c| c.id).collect::<Vec<_>>(), [base, arm, hand, left]);
    // away with the hand: all it holds and every joint on that goes with it
    assert_eq!(a.remove(hand), [j[1], j[2], j[3]]);
    assert_eq!(a.components().iter().map(|c| c.id).collect::<Vec<_>>(), [base, arm, left]);
    assert!(a.links().is_empty() && a.component(palm).is_none() && a.component(right).is_none());
    assert!(a.remove(hand).is_empty());
    assert!(a.solve().ok);
}
