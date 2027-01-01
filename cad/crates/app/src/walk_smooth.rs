//! Smooth surfaces at the desk: blended, spanned over lines, moved onto each other, trimmed, and looked over with stripes, colours and numbers.
use crate::joins::{self, Asks, Kind};
use crate::walk::Desk;
use app_doc::steps::*;
use app_stage::Mode;

/// Two tubes as surfaces, one above the other: 20 wide up to 10, and 12 wide from 30 to 40.
pub fn tubes(d: &mut Desk) {
    d.go("key Shift S; key 1; key C").click(0.0, 0.0).go("type 20; key Enter; key Esc; key Enter; key E; click Surface; type 10; key Enter; wait 200").tool("plane").go("type 30; key Enter; wait 200");
    let plane = d.app().work().unwrap().part.steps.last().unwrap().name.clone();
    d.go(&format!("step {plane}; key Shift S; key C")).click(0.0, 0.0).go("type 12; key Enter; key Esc; key Enter; key E; click Surface#1; type 10; key Enter; wait 200; key F6; wait 400");
}
/// Four lines in space around a field of 40 by 30, and nothing solid.
pub fn frame(d: &mut Desk) {
    for (key, at) in [("2", [0.0, -30.0]), ("3", [-20.0, 20.0])] {
        for x in at {
            let from = if key == "2" { "Front" } else { "Right" };
            d.go(&format!("click {} plane", if key == "2" { "Front" } else { "Right" })).tool("plane").go(&format!("type {x}; key Enter; wait 200"));
            let plane = d.app().work().unwrap().part.steps.last().unwrap().name.clone();
            d.go(&format!("step {plane}; key Shift S; key L"));
            let l = if from == "Front" { [(-20.0, 0.0), (20.0, 0.0)] } else { [(0.0, 0.0), (30.0, 0.0)] };
            for (x, y) in l { d.click(x, y); }
            d.go("key Esc; key Esc; key Enter; wait 200");
        }
    }
    d.go("key F6; wait 400");
}
impl Desk {
    fn skins(&self) -> usize { self.app().work().unwrap().skins().len() }
}

#[test]
fn a_blend_between_two_tubes() {
    let mut d = Desk::empty("blend");
    tubes(&mut d);
    d.tool("blendsurface").go("wait 200");
    assert!(d.says("Click the edge or the line where it begins"));
    d.hit(10.0, 0.0, 10.0).hit(6.0, 0.0, 30.0).go("wait 400");
    assert!(matches!(d.last(), Does::Span(q) if q.a.edges.len() == 1 && q.b.edges.len() == 1 && q.a.how == Joint::Bend), "{:?}", d.last());
    assert_eq!(d.skins(), 1);
    let one = d.app().work().unwrap().shown[0].solid.body.mass().unwrap().area;
    d.go("click Position; wait 300");
    assert!((d.app().work().unwrap().shown[0].solid.body.mass().unwrap().area - one).abs() > 1.0);
    // the same click takes the edge out, and another one puts it back
    d.go("click Curvature; wait 300; click Sew it in; wait 300");
    assert_eq!(d.skins(), 3);
    d.go("click Sew it in; key Enter; wait 300");
    assert_eq!(d.skins(), 1);
    assert_eq!(*d.steps().last().unwrap(), "Blend surface");
    // every join is as smooth as it says
    d.go("key Esc").tool("joins").go("wait 500");
    let c = d.app().check().unwrap();
    assert!(c.done && c.joins.iter().filter(|j| joins::kind(&j.seam) == Kind::Bend).count() >= 2, "{:?}", c.joins.iter().map(|j| (j.seam.gap, j.seam.angle, j.seam.jump)).collect::<Vec<_>>());
    let w = joins::worst(&c.joins).unwrap();
    assert!(w[0].0 < joins::GAP && w[1].0 < joins::KINK && w[2].0 < joins::JUMP, "{:?}", w.map(|w| w.0));
    d.go("key Esc; wait 200");
    assert!(d.app().check().is_none());
}

#[test]
fn a_net_sorts_its_lines() {
    let mut d = Desk::empty("net");
    frame(&mut d);
    d.go("key Esc").tool("boundary").go("wait 200");
    // around the field, one after the other
    for p in [(0.0, 0.0), (20.0, 15.0), (0.0, 30.0), (-20.0, 15.0)] { d.hit(p.0, p.1, 0.0).go("wait 200"); }
    assert!(matches!(d.last(), Does::Net(q) if q.a.len() == 2 && q.b.len() == 2), "{:?}", d.last());
    d.go("wait 300");
    let area = d.app().work().unwrap().shown[0].solid.body.mass().unwrap().area;
    assert!((area - 1200.0).abs() < 1e-3, "{area}");
    d.go("key Enter");
    assert_eq!(*d.steps().last().unwrap(), "Boundary surface");
}

#[test]
fn an_edge_is_moved_and_a_hole_comes_back() {
    let mut d = Desk::empty("match");
    tubes(&mut d);
    let was = d.app().work().unwrap().shown.iter().map(|s| s.solid.body.mass().unwrap().area).sum::<f64>();
    d.tool("matchedge").go("wait 200").hit(6.0, 0.0, 30.0).hit(10.0, 0.0, 10.0).go("wait 500");
    assert!(matches!(d.last(), Does::Match(q) if q.edges.len() == 1 && q.to.edges.len() == 1), "{:?}", d.last());
    assert!(d.app().work().unwrap().shown.iter().map(|s| s.solid.body.mass().unwrap().area).sum::<f64>() > was + 100.0);
    d.go("click Sew them together; key Enter; wait 400");
    assert_eq!(d.skins(), 1);
    // a hole is cut with a sketch, and brought back
    let mut d = Desk::empty("untrim");
    d.go("key Shift S; key 1; key R").click(-20.0, -10.0).go("type 40; key Tab; type 20; key Enter; key Esc; key Enter").tool("sheet").go("key Enter; wait 200; key Shift S; key 1; key C").click(0.0, 0.0).go("type 10; key Enter; key Esc; key Enter; wait 200");
    let area = |d: &Desk| d.app().work().unwrap().shown.iter().map(|s| s.solid.body.mass().unwrap().area).sum::<f64>();
    let hole = 25.0 * std::f64::consts::PI;
    d.tool("trim").go("wait 400");
    assert!(matches!(d.last(), Does::Split(q) if q.of != 0 && q.one), "{:?}", d.last());
    if area(&d) < 400.0 { d.go("click The other side; wait 300"); }
    assert!((area(&d) - 800.0 + hole).abs() < 1e-3, "{}", area(&d));
    d.go("key Enter; wait 200").tool("untrim").go("wait 300");
    assert!((area(&d) - 800.0).abs() < 1e-3, "{}", area(&d));
    // only the hole
    d.go("key Esc; wait 200").tool("untrim").go("wait 200");
    d.go("key Enter; wait 200");
    assert!((area(&d) - 800.0).abs() < 1e-3);
}

#[test]
fn a_patch_can_bend_alike() {
    let mut d = Desk::empty("bendpatch");
    d.go("key Shift S; key 1; key R").click(-20.0, -10.0).go("type 40; key Tab; type 20; key Enter; key Esc; key Enter; key E; click Surface; type 10; key Enter; wait 200");
    d.tool("patch").hit(20.0, 0.0, 10.0).go("wait 200; click Each edge its own way; wait 300");
    assert!(matches!(d.last(), Does::Patch(q) if q.odd.len() == 4), "{:?}", d.last());
    d.go("click Position#1; wait 400");
    assert!(matches!(d.last(), Does::Patch(q) if q.odd.iter().filter(|o| o.1 == Joint::Flow).count() == 1), "{:?}", d.last());
    d.go("click Position; wait 300");
}

/// Zebra stripes, lines that stay, colours and numbers: from the search, from the menu, and off again.
#[test]
fn surfaces_are_looked_over() {
    let mut d = Desk::empty("looks");
    d.tool("bends");
    assert!(d.app().check().is_none(), "nothing is there yet");
    let mut d = Desk::block("looked", 60.0, 40.0, 20.0);
    d.go("key F").hit(30.0, 0.0, 20.0).go("type 5; key Enter; wait 200");
    d.tool("bends").go("wait 400");
    let c = d.app().check().unwrap();
    assert!(c.asks == Asks::Bends && c.done && (c.top - 0.2).abs() < 1e-6, "{}", c.top);
    assert!(d.says("Outwards R 5") && d.says("Hollow R 5"));
    let w = d.app().work().unwrap();
    assert_eq!(w.scene.items[0].mode, Mode::Values);
    d.go("click Weakest bend; wait 200");
    // nothing is left behind by the next look
    d.tool("joins").go("wait 400");
    let w = d.app().work().unwrap();
    assert_eq!(w.scene.items[0].mode, Mode::Normal);
    assert_eq!(w.scene.items[0].mesh.id, w.shown[0].seen.mesh.id);
    let c = d.app().check().unwrap();
    let n = |k: Kind| c.joins.iter().filter(|j| joins::kind(&j.seam) == k).count();
    assert_eq!((n(Kind::Flow), n(Kind::Open)), (2, 0));
    d.tool("reflect").go("wait 200");
    assert!(d.app().check().is_none() && d.app().work().unwrap().scene.mode == Mode::Lines);
    d.go("click Y; wait 100");
    assert_eq!(d.app().work().unwrap().scene.lamps, 1);
    // a new step goes on under them
    d.go("key Esc; wait 100");
    assert_eq!(d.app().work().unwrap().scene.mode, Mode::Normal);
    // and one edge says it by itself
    d.go("key Esc").tool("joins").go("wait 300").hit(30.0, 0.0, 15.0).go("wait 300");
    assert!(d.says("Join"), "{:?}", d.app().work().unwrap().sel);
}
