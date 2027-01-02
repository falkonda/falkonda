//! Gears, belts, racks and screws.

mod common;
use app_joint::*;
use common::*;

/// `n` wheels in a row on one frame.
fn wheels(n: usize) -> (Assembly, Vec<CompId>, Vec<JointId>) {
    let mut a = Assembly::new();
    let g = a.part("Frame");
    a.set_ground(g, true).unwrap();
    let c: Vec<CompId> = (0..n).map(|i| a.part(format!("Wheel {}", i + 1))).collect();
    let j = c.iter().enumerate().map(|(i, &c)| a.tie(Kind::Turning.between(on(g, 40.0 * i as f64, 0.0, 0.0), on(c, 0.0, 0.0, 0.0)).name(format!("Axle {}", i + 1))).unwrap()).collect();
    (a, c, j)
}

#[test]
fn a_gear_train() {
    let teeth = [12u32, 48, 15, 60];
    let (mut a, c, j) = wheels(4);
    // the second and the third sit on one shaft
    a.link(j[0], j[1], ratio::gears(teeth[0], teeth[1]), None).unwrap();
    a.link(j[1], j[2], 1.0, None).unwrap();
    a.link(j[2], j[3], ratio::gears(teeth[2], teeth[3]), None).unwrap();
    assert_eq!(a.state().free, 1);
    a.drive(j[0], 16.0 * 360.0 + 8.0).unwrap();
    near(a.joint(j[3]).unwrap().now(), 360.5, 1e-10, "sixteen times slower");
    holds(&a, 1e-10, 1e-10, "geared");
    // turned at the last wheel by hand, the first one runs
    a.set_drive(j[0], None).unwrap();
    let first = a.joint(j[0]).unwrap().now();
    let grip = v(120.0, 10.0, 0.0);
    let mut d = Drag::new(c[3], grip);
    for i in 0..=90 { let t = f64::from(i).to_radians(); let s = d.step(&mut a, v(120.0 - 10.0 * t.sin(), 10.0 * t.cos(), 0.0)); assert!(s.ok && s.off < 0.01, "{s:?}"); }
    near(a.joint(j[0]).unwrap().now() - first, 16.0 * 90.0, 0.5, "the first wheel");
    let w = a.ways();
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].say, "Wheel 1 can turn, and 3 other parts go with it.");
    // a limit on the last wheel holds the first one too
    a.set_limits(j[3], Some(0.0), Some(460.0)).unwrap();
    let r = a.range(j[0]).unwrap();
    near(r.lo.unwrap(), 0.0, 1e-9, "down");
    near(r.hi.unwrap(), 7360.0, 1e-9, "up");
    assert_eq!(r.hi_stops, [j[3].val(0)]);
    let e = a.drive(j[0], 8000.0).unwrap_err();
    assert_eq!((e.why.english(), e.reach), ("“Axle 1” only gets to 7360°: “Axle 4” is at its limit.", Some(7360.0)));
}

#[test]
fn a_rack_and_a_belt() {
    let (mut a, _, j) = wheels(2);
    a.link(j[0], j[1], ratio::belt(20.0, 50.0), None).unwrap();
    let rack = a.part("Rack");
    let g = a.components()[0].id;
    let slide = a.tie(Kind::Sliding.between(Connector::new(g, v(40.0, -25.0, 0.0), X, Y), Connector::new(rack, Vec3::ZERO, X, Y)).name("Rack").limits(-30.0, 30.0)).unwrap();
    a.link(j[1], slide, ratio::rack(50.0), Some(0.0)).unwrap();
    assert!(a.solve().ok);
    a.drive(j[0], 90.0).unwrap();
    near(a.joint(j[1]).unwrap().now(), 36.0, 1e-12, "the belt");
    near(a.joint(slide).unwrap().now(), 36f64.to_radians() * 25.0, 1e-12, "a tenth of the rim");
    near(a.world(rack).at.x, 40.0 + 36f64.to_radians() * 25.0, 1e-12, "where the rack is");
    let r = a.range(j[0]).unwrap();
    near(r.hi.unwrap(), (30f64 / 25.0).to_degrees() * 2.5, 1e-9, "as far as the rack goes");
}

#[test]
fn a_screw_and_its_nut() {
    let mut a = Assembly::new();
    let [frame, spindle, nut] = ["Frame", "Spindle", "Nut"].map(|n| a.part(n));
    a.set_ground(frame, true).unwrap();
    let turn = a.tie(Kind::Turning.between(on(frame, 0.0, 0.0, 0.0), on(spindle, 0.0, 0.0, 0.0)).name("Motor")).unwrap();
    a.tie(Kind::Screw { pitch: 4.0 }.between(on(spindle, 0.0, 0.0, 0.0), on(nut, 0.0, 0.0, 0.0))).unwrap();
    // the nut slides on a rail beside it and cannot turn
    let rail = a.tie(Kind::Sliding.between(on(frame, 30.0, 0.0, 0.0), on(nut, 30.0, 0.0, 0.0)).name("Rail").limits(0.0, 100.0)).unwrap();
    assert!(a.solve().ok);
    assert_eq!(a.state().free, 1);
    a.set_limits(turn, None, None).unwrap();
    // turned forward the nut has to go back, so it is turned the other way
    a.drive(turn, -3600.0).unwrap();
    near(a.joint(rail).unwrap().now(), 40.0, 1e-9, "ten turns of 4 mm");
    near(a.world(nut).at.z, 40.0, 1e-9, "the nut");
    assert!(a.world(nut).angle_to(&Place::HOME) < 1e-9);
    holds(&a, 1e-9, 1e-9, "on the thread");
    let e = a.drive(turn, -9100.0).unwrap_err();
    near(e.reach.unwrap(), -9000.0, 1e-3, "to the end of the rail");
    assert_eq!(e.joints, [rail]);
    // pulled along the rail it turns the spindle
    a.set_drive(turn, None).unwrap();
    let p = v(5.0, 0.0, 40.0);
    let mut d = Drag::new(nut, p);
    for i in 0..=100 { let s = d.step(&mut a, p + Z * (f64::from(i) * 0.5)); assert!(s.ok && s.off < 0.01, "{i}: {s:?}"); }
    near(a.joint(turn).unwrap().now(), -3600.0 - 50.0 / 4.0 * 360.0, 1.0, "the spindle ran");
    holds(&a, 1e-9, 1e-9, "pulled along the thread");
}
