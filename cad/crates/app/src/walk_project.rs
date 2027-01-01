//! Projecting at the desk: a sketch onto a round part, as lines, engraved and raised, and a part into a sketch.
use crate::walk::Desk;
use app_doc::app_sketch::Point2;
use app_doc::steps::{Does, Print, Project};
use std::f64::consts::PI;

impl Desk {
    fn project(&self) -> Project { let w = self.app().work().unwrap(); w.part.steps.iter().rev().find_map(|s| if let Does::Project(p) = &s.does { Some(p.clone()) } else { None }).expect("a projection") }
    fn trails(&self) -> usize { self.app().work().unwrap().built.as_ref().unwrap().trails.values().map(|l| l.len()).sum() }
    fn pen(&self, x: f64, y: f64) -> String { let p = self.app().flat().unwrap().px(Point2::new(x, y)); format!("{} {}", p.x, p.y) }
}
/// A shaft of 40 mm that lies along Y, and a circle of 12 mm in the plane through its middle.
fn shaft(name: &str) -> Desk {
    let mut d = Desk::empty(name);
    d.go("key Shift S; key 2; key C").click(0.0, 0.0).go("type 40; key Enter; key Esc; key E; click Both; type 60; key Enter");
    d.holds(PI * 400.0 * 60.0);
    d.go("key Shift S; key 1; key C").click(0.0, 0.0).go("type 12; key Enter; key Esc; key Enter");
    d
}

#[test]
fn a_circle_goes_onto_a_shaft() {
    let mut d = shaft("project");
    // the sketch is there and the part is there, so the tool has all it needs at once
    d.go("key Shift P; wait 300");
    assert!(d.says("What it meets first") && d.says("Lines"), "{}", d.told());
    assert_eq!((d.project().how, d.trails()), (Print::Lines, 1));
    d.go("key Enter; wait 300");
    d.holds(PI * 400.0 * 60.0);
    assert_eq!(d.steps().last().copied(), Some("Projected lines"));
    // opened again it becomes an engraving, and then something raised
    d.go("step Projected lines; key Enter; click Engraved; type 2; wait 300; key Enter; wait 300");
    assert_eq!((d.project().how, d.trails()), (Print::In, 0));
    assert!((d.volume() - PI * (400.0 * 60.0 - 36.0 * 2.0)).abs() < 0.05, "{}", d.volume());
    assert_eq!(d.steps().last().copied(), Some("Engraving"));
    d.go("step Engraving; key Enter; click Embossed; wait 300; key Enter; wait 300");
    assert!((d.volume() - PI * (400.0 * 60.0 + 36.0 * 2.0)).abs() < 0.05, "{}", d.volume());
    // how it was made last is how the next one begins
    assert_eq!(d.app().last.project.how, Print::Out);
}

/// Faces that are clicked are the only ones that take it.
#[test]
fn a_face_is_asked_for() {
    let mut d = Desk::block("project-face", 60.0, 40.0, 10.0);
    d.hit(0.0, 0.0, 10.0).go("key Shift S; key C").click(0.0, 0.0).go("type 12; key Enter; key Esc; key Enter");
    d.go("key Shift P; wait 300").hit(-20.0, 10.0, 10.0);
    assert_eq!(d.project().onto.len(), 1, "{}", d.told());
    assert!(d.says("1 face"));
    d.go("wait 300");
    assert_eq!(d.trails(), 1);
    d.go("key Esc");
    // without a solid there is nothing to project onto
    let mut d = Desk::sketch("project-nothing");
    d.go("key C").click(0.0, 0.0).go("type 12; key Enter; key Esc; key Enter; key Shift P");
    assert!(d.told().contains("there is nothing solid yet"), "{}", d.told());
}

/// Into a sketch: a click inside a face takes all of its edges, one on a line of another sketch takes that.
#[test]
fn faces_and_sketches_go_into_a_sketch() {
    let mut d = Desk::block("project-in", 60.0, 40.0, 10.0);
    d.hit(0.0, 0.0, 10.0).go("key Shift S; key C").click(-20.0, 10.0).go("type 8; key Enter; key Esc; key Enter");
    d.tool("plane").go("type 30; key Enter");
    let plane = d.app().work().unwrap().part.steps.last().unwrap().name.clone();
    d.go(&format!("step {plane}; key Shift S; key P"));
    let p = d.pen(12.0, 3.0);
    d.go(&format!("click {p}"));
    let n = |d: &Desk| { let s = d.app().session().unwrap(); (s.base().entities().len(), s.ties.len()) };
    assert_eq!(n(&d), (4, 4), "{}", d.told());
    let p = d.pen(-16.0, 10.0);
    d.go(&format!("click {p}"));
    assert_eq!(n(&d), (5, 5), "{}", d.told());
}
