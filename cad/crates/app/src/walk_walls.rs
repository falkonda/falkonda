//! Thin walls at the desk: from open lines, around shapes, turned around an axis, and pulls that begin away from their sketch.
use crate::walk::Desk;
use app_doc::steps::*;
use std::f64::consts::PI;

impl Desk {
    fn pulled(&self) -> &Extrude { self.app().work().unwrap().part.steps.iter().rev().find_map(|s| if let Does::Extrude(e) = &s.does { Some(e) } else { None }).expect("nothing is pulled") }
    /// What the part holds now, also while the tool is open.
    #[track_caller]
    fn weighs(&self, v: f64) { let is = self.volume(); assert!((is - v).abs() < 1e-3 + v * 1e-6, "{is} instead of {v}, said: {}", self.told()); }
    /// Three lines on the floor that stay open: 40, 25 and 15 long.
    fn hook(&mut self) -> &mut Self { self.go("key Shift S; key 1; key L").click(-20.0, -10.0).click(20.0, -10.0).click(20.0, 15.0).click(5.0, 15.0).go("key Esc; key Esc") }
}

#[test]
fn lines_get_a_wall() {
    let mut d = Desk::empty("lines");
    d.hook().go("click Make a wall");
    assert_eq!((d.pulled().thin.clone(), d.pulled().result.clone()), (Some(2.0.into()), Blend::New), "{}", d.told());
    d.go("type 10; key Enter");
    d.weighs(80.0 * 2.0 * 10.0);
    assert_eq!(d.steps(), ["Sketch", "Wall"]);
    // its thickness, its side and where it begins
    d.go("step Wall; key Enter; key Tab; key Tab; type 3; key Tab; type 5; key Tab");
    assert_eq!((d.pulled().start.0.as_str(), d.pulled().h.0.as_str()), ("5", "10"));
    d.weighs(80.0 * 3.0 * 10.0);
    // both corners turn left, and to the left is the inside
    d.go("click Inside");
    d.weighs((80.0 * 3.0 - 2.0 * 9.0) * 10.0);
    d.go("click Outside");
    d.weighs((80.0 * 3.0 + 2.0 * 9.0) * 10.0);
    // nothing is closed here, so it cannot be filled
    d.go("click Solid");
    assert!(d.pulled().thin.is_some() && d.told().contains("no closed shape"), "{}", d.told());
}

#[test]
fn only_some_lines() {
    let mut d = Desk::empty("some");
    d.hook().go("key Enter; key E");
    assert!(d.pulled().thin.is_some() && d.pulled().lines.is_empty());
    d.hit(12.0, 15.0, 0.0);
    assert_eq!(d.pulled().lines.len(), 2, "{}", d.told());
    d.weighs(65.0 * 2.0 * 10.0);
    // the same click brings it back
    d.hit(12.0, 15.0, 0.0);
    d.weighs(80.0 * 2.0 * 10.0);
    d.go("key Enter");
    assert_eq!(d.steps(), ["Sketch", "Wall"]);
}

#[test]
fn a_shape_becomes_a_wall_and_back() {
    let mut d = Desk::empty("shape");
    d.go("key Shift S; key 1; key R").click(-20.0, -10.0).go("type 40; key Tab; type 20; key Enter; key Esc; key E; type 10; key Enter");
    d.weighs(8000.0);
    d.go("step Extrude; key Enter; click Wall; click Inside");
    d.weighs((800.0 - 36.0 * 16.0) * 10.0);
    d.go("click Solid; key Enter");
    d.weighs(8000.0);
}

#[test]
fn turned_around_an_axis() {
    let mut d = Desk::empty("turned");
    d.go("key Shift S; key 2; key L").click(10.0, 0.0).click(10.0, 20.0).go("key Esc; key Esc; key Enter").tool("revolve");
    d.weighs(PI * (121.0 - 81.0) * 20.0);
    d.go("click Outside; key Enter");
    d.weighs(PI * (144.0 - 100.0) * 20.0);
}

/// The face of a wall is pushed: it gets thicker, and the lines stay where they are.
#[test]
fn a_wall_is_pushed_thicker() {
    let mut d = Desk::empty("push");
    d.hook().go("click Make a wall; type 10; key Enter").hit(0.0, -11.0, 5.0);
    let g = crate::tools::grips(d.app());
    assert_eq!((g.len(), g[0].gain), (1, 2.0));
}

/// A shelf bracket with a line across its corner, drawn too short on both ends.
#[test]
fn a_rib_in_a_corner() {
    let mut d = Desk::empty("rib");
    // without a line it says what to do
    d.go("key Shift S; key 2; key L").click(0.0, 0.0).click(50.0, 0.0).click(50.0, 4.0).click(4.0, 4.0).click(4.0, 40.0).click(0.0, 40.0).click(0.0, 0.0).go("key Esc; key Esc; key E; click Both; type 40; key Enter").tool("rib");
    assert!(d.told().contains("Draw a line"), "{}", d.told());
    let was = d.volume();
    d.go("key Shift S; key 2; key L").click(10.0, 28.0).click(28.0, 10.0).go("key Esc; key Esc; key Enter").tool("rib");
    // the line x + z = 38 leaves a triangle of 30 by 30
    d.weighs(was + 450.0 * 2.0);
    d.go("type 3; key Enter");
    d.weighs(was + 450.0 * 3.0);
    assert_eq!(d.steps().last(), Some(&"Rib"));
    // the other way there is no hold, and the card says so
    d.go("step Rib; key Enter; click Away from it");
    assert!(d.says("The rib runs past the part and finds no hold on this side"));
    d.go("click In the sketch; key Enter");
    d.weighs(was + 450.0 * 3.0);
}

/// A cross over the room of a box becomes a grid down to its floor.
#[test]
fn a_grid_of_ribs() {
    let mut d = Desk::empty("grid");
    d.tool("block").go("type 12; key Tab; type 60; key Tab; type 40; key Enter; key Shift S").hit(0.0, 0.0, 12.0);
    d.go("key R").click(-27.0, -17.0).go("type 54; key Tab; type 34; key Enter; key Esc; key E; type -9; key Enter; key Shift S").hit(29.0, 0.0, 12.0);
    let was = d.volume();
    d.go("key L").click(-10.0, 0.0).click(10.0, 0.0).go("key Esc; key L").click(0.0, -5.0).click(0.0, 5.0).go("key Esc; key Esc; key Enter").tool("rib");
    d.weighs(was + (54.0 + 34.0 - 2.0) * 2.0 * 9.0);
}
