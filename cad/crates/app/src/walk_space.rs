//! Curves in space at the desk: springs, spirals and pipes, from the first click to the body.
use crate::walk::Desk;
use app_doc::steps::*;
use kern_math::Vec3;
use std::f64::consts::PI;

impl Desk {
    fn coil(&self) -> &Curve { self.app().work().unwrap().part.steps.iter().rev().find_map(|s| if let Does::Curve(c) = &s.does { Some(c) } else { None }).expect("there is no curve") }
    fn led(&self) -> &Sweep { self.app().work().unwrap().part.steps.iter().rev().find_map(|s| if let Does::Sweep(c) = &s.does { Some(c) } else { None }).expect("there is no sweep") }
    fn stops(&self) -> Vec<Vec3> { self.app().work().unwrap().stops(self.coil()) }
    fn drags(&mut self, a: Vec3, b: Vec3) -> &mut Self { let (p, q) = (self.on(a.x, a.y, a.z), self.on(b.x, b.y, b.z)); self.go(&format!("drag {} {} {} {}", p.x, p.y, q.x - p.x, q.y - p.y)) }
}
/// How long a helix is that begins at `r` and grows by `grow` with each turn.
fn long(r: f64, pitch: f64, turns: f64, grow: f64) -> f64 { (0..50_000).map(|i| (2.0 * PI * (r + grow * turns * (i as f64 + 0.5) / 5e4)).hypot(pitch).hypot(grow) * turns / 5e4).sum() }

#[test]
fn a_spring() {
    let mut d = Desk::empty("spring");
    d.go("key Shift W; type 24; key Tab; type 40; key Tab; type 8; key Enter");
    assert_eq!((d.steps(), d.volume()), (vec!["Helix"], 0.0), "{}", d.told());
    let c = d.coil().clone();
    assert_eq!((c.d.0.as_str(), c.h.0.as_str(), c.pitch.0.as_str()), ("24", "40", "8"));
    // sweep finds the curve by itself and leads a wire along it
    d.go("key W");
    assert_eq!(d.led().wire, Some(3.0.into()));
    d.go("type 2; key Enter");
    d.holds(PI * long(12.0, 8.0, 5.0, 0.0));
    // a tube in place of the wire, and back
    d.go("step Wire").go("key Enter").go("click Tube");
    assert_eq!(d.led().wall, Some(0.3.into()));
    d.go("key Enter");
    d.holds(PI * (1.0 - 0.49) * long(12.0, 8.0, 5.0, 0.0));
    assert_eq!(d.steps(), ["Helix", "Tube"]);
}

#[test]
fn a_cone_and_a_spiral() {
    let mut d = Desk::empty("cone");
    d.go("key Shift W; click Cone; click Turns; type 5; key Enter");
    let c = d.coil().clone();
    assert!(c.counted && c.d2 == Some(10.0.into()), "{c:?}");
    d.go("key Shift W; click Spiral");
    assert_eq!(d.coil().how, Bow::Spiral);
    d.go("click Winds to the left; key Enter");
    assert!(d.coil().left);
    assert_eq!(d.steps(), ["Helix", "Spiral"]);
}

#[test]
fn a_pipe_through_points() {
    let mut d = Desk::empty("pipe");
    d.go("key Shift W; click Points").hit(-30.0, 0.0, 0.0).hit(0.0, 20.0, 0.0).hit(30.0, 0.0, 0.0);
    assert_eq!(d.stops(), [Vec3::new(-30.0, 0.0, 0.0), Vec3::new(0.0, 20.0, 0.0), Vec3::new(30.0, 0.0, 0.0)], "{}", d.told());
    // the last one is chosen: its arrow lifts it, and a drag moves it in its own height
    let g = crate::tools::grips(d.app());
    assert_eq!(g.len(), 3);
    let m = d.s.f.ui.rect(app_ui::el::key(("grip", g[2].place))).expect("the arrow is not in the view").mid();
    let by = d.on(30.0, 0.0, 15.0) - d.on(30.0, 0.0, 0.0);
    d.go(&format!("drag {} {} {} {}", m.x, m.y, by.x, by.y));
    let z = d.stops()[2].z;
    assert!((z - 15.0).abs() < 1.01 && (d.stops()[2].x, d.stops()[2].y) == (30.0, 0.0), "{:?}", d.stops());
    d.drags(Vec3::new(30.0, 0.0, z), Vec3::new(40.0, -10.0, z));
    assert!(d.stops()[2].dist(Vec3::new(40.0, -10.0, z)) < 1.01 && d.stops()[2].z == z, "{:?}", d.stops());
    // a further one goes on level with it, and Del takes it out again
    d.hit(50.0, 10.0, z);
    assert!(d.stops().len() == 4 && d.stops()[3].z == z, "{:?}", d.stops());
    d.go("key Del");
    assert_eq!(d.stops().len(), 3);
    // straight, with round corners, and a wire along it
    d.go("click Straight; key Enter; key W; type 3; key Enter");
    assert!(d.volume() > 0.0, "{}", d.told());
    let w = d.app().work().unwrap();
    let l = app_engine::length(w.built.as_ref().unwrap().steps[0].did.way.as_ref().unwrap());
    d.holds(PI * 2.25 * l);
}

#[test]
fn a_ring_through_points_closes_on_its_first() {
    let mut d = Desk::empty("ring");
    d.go("key Shift W; click Points").hit(-20.0, 0.0, 0.0).hit(0.0, -20.0, 0.0).hit(20.0, 0.0, 0.0).hit(0.0, 20.0, 0.0).hit(-20.0, 0.0, 0.0);
    assert!(d.coil().closed && d.stops().len() == 4, "{:?}", d.coil());
    // opened again; a click on a point that is not the last one only chooses it
    d.go("click Closed");
    assert!(!d.coil().closed);
    d.hit(0.0, -20.0, 0.0).hit(-20.0, 0.0, 0.0);
    assert!(!d.coil().closed && d.stops().len() == 4);
    d.go("click Closed");
    assert!(d.coil().closed);
    d.go("key Enter; key W; type 4; key Enter");
    let w = d.app().work().unwrap();
    let l = app_engine::length(w.built.as_ref().unwrap().steps[0].did.way.as_ref().unwrap());
    d.holds(PI * 4.0 * l);
}

/// A sketch that lies anywhere is put at the start of a curve.
#[test]
fn a_sketch_goes_along_a_curve() {
    let mut d = Desk::sketch("band");
    d.go("key R").click(-1.5, -0.5).go("type 3; key Tab; type 1; key Enter; key Esc; key Enter");
    d.go("key Shift W; key Enter");
    d.go("key W");
    assert!(d.led().put && d.led().wire.is_none(), "{:?}", d.led());
    d.go("key Enter");
    assert!(d.volume() > 0.0, "{}", d.told());
}

#[test]
fn on_a_block() {
    let mut d = Desk::block("block", 60.0, 40.0, 12.0);
    // corners, faces and the space beside it
    d.go("key Shift W; click Points").hit(30.0, -20.0, 12.0).hit(0.0, 0.0, 12.0);
    assert_eq!(d.stops(), [Vec3::new(30.0, -20.0, 12.0), Vec3::new(0.0, 0.0, 12.0)]);
}
