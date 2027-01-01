//! Surfaces at the desk: out of lines, out of faces, sewn, and made solid.
use crate::tools::Filled;
use crate::walk::Desk;
use app_doc::steps::*;
use std::f64::consts::PI;

impl Desk {
    /// How large the surfaces are together.
    fn flat(&self) -> f64 { self.app().work().unwrap().shown.iter().filter(|s| s.solid.body.sheet).map(|s| s.solid.body.mass().unwrap().area).sum() }
    #[track_caller]
    fn covers(&self, v: f64) { let is = self.flat(); assert!((is - v).abs() < 1e-3 + v * 1e-6, "{is} instead of {v}, said: {}, {:?}", self.told(), self.app().work().unwrap().part.steps.last().map(|s| &s.does)); }
    #[track_caller]
    fn fills(&self, v: f64) { let is = self.volume(); assert!((is - v).abs() < 1e-3 + v * 1e-6, "{is} instead of {v}, said: {}, {:?}", self.told(), self.app().work().unwrap().part.steps.last().map(|s| &s.does)); }
    fn made(&self) -> &Does { &self.app().work().unwrap().part.steps.last().unwrap().does }
    /// Three lines on the floor that stay open: 40, 25 and 15 long.
    fn bend(&mut self) -> &mut Self { self.go("key Shift S; key 1; key L").click(-20.0, -10.0).click(20.0, -10.0).click(20.0, 15.0).click(5.0, 15.0).go("key Esc; key Esc; key Enter") }
    fn rect(&mut self) -> &mut Self { self.go("key Shift S; key 1; key R").click(-20.0, -10.0).go("type 40; key Tab; type 20; key Enter; key Esc; key Enter") }
}

#[test]
fn lines_leave_a_surface_and_it_becomes_solid() {
    let mut d = Desk::empty("skin");
    d.bend().go("key E; click Surface; type 10");
    assert_eq!(crate::tools::filled(d.made()), Filled::Skin);
    d.covers(800.0);
    // some of its lines
    d.hit(12.0, 15.0, 0.0);
    d.covers(650.0);
    d.hit(12.0, 15.0, 0.0).go("key Enter");
    d.covers(800.0);
    assert_eq!(d.steps(), ["Sketch", "Surface"]);
    // it weighs nothing
    d.go("wait 200");
    assert!(d.says("Area") && !d.says("Mass"));
    // it is open on purpose, which is no mistake
    assert!(d.says("A surface, open and without thickness") && !d.says("The skin has gaps"));
    // the only one there is needs no click
    d.tool("thicken").go("type 2; key Enter");
    d.covers(0.0);
    d.fills(80.0 * 20.0 + 2.0 * 2.0 * 2.0 * 10.0);
    assert_eq!(d.steps(), ["Sketch", "Surface", "Thickness"]);
    d.go("step Thickness; key Enter; click Middle");
    d.fills(1600.0);
    d.go("key Enter; key Ctrl Z; key Ctrl Z; wait 300");
    d.covers(800.0);
}

#[test]
fn a_surface_turns_solid_and_back() {
    let mut d = Desk::empty("swap");
    d.rect().go("key E; type 10; key Enter");
    d.fills(8000.0);
    d.go("step Extrude; key Enter; click Surface");
    d.covers(1200.0);
    d.go("click Wall");
    d.covers(0.0);
    d.go("click Solid; key Enter");
    d.fills(8000.0);
    assert_eq!(d.steps(), ["Sketch", "Extrude"]);
    // open lines cannot be filled
    let mut d = Desk::empty("open");
    d.bend().go("key E; click Surface; click Solid");
    assert!(d.told().contains("a wall or a surface"), "{}", d.told());
    assert_eq!(crate::tools::filled(d.made()), Filled::Skin);
}

#[test]
fn a_box_is_sewn() {
    let mut d = Desk::empty("sew");
    d.tool("thicken");
    assert!(d.app().tool().is_none());
    d.rect().go("key E; click Surface; type 10; key Enter");
    // the floor out of the same shape
    let id = d.app().work().unwrap().part.steps[0].id;
    d.s.f.app.pick(crate::work::Sel::Step(id), false);
    d.tool("sheet");
    d.covers(1200.0 + 800.0);
    d.go("key Enter");
    d.tool("sew").go("key Enter");
    d.covers(2000.0);
    assert_eq!(d.app().work().unwrap().shown.len(), 1);
    d.tool("thicken").go("type 1; key Enter");
    d.fills(42.0 * 22.0 * 11.0 - 8000.0);
    assert_eq!(d.steps(), ["Sketch", "Surface", "Surface 2", "Stitched surfaces", "Thickness"]);
}

#[test]
fn faces_are_copied() {
    let mut d = Desk::block("copy", 60.0, 40.0, 20.0);
    d.hit(0.0, 0.0, 20.0).tool("sheet");
    d.covers(2400.0);
    d.hit(0.0, -20.0, 10.0);
    d.covers(2400.0 + 1200.0);
    d.go("key Enter");
    assert_eq!(d.steps(), ["Box", "Surface"]);
    // the block is still there, and a print leaves the surface out
    d.fills(48000.0);
    d.go("key Ctrl E; click 3D printing; wait 500");
    assert!(d.says("The surface is left out, it has no thickness"));
    assert!(d.says("12"), "a block has twelve triangles");
}

#[test]
fn a_surface_through_lines_and_along_one() {
    let mut d = Desk::empty("through");
    d.go("key Shift S; key 1; key L").click(-20.0, 0.0).click(20.0, 0.0).go("key Esc; key Esc; key Enter");
    d.go("key Shift S; key 2; key L").click(0.0, 0.0).click(0.0, 20.0).go("key Esc; key Esc; key Enter");
    d.tool("sweep").go("wait 300");
    assert_eq!(crate::tools::filled(d.made()), Filled::Skin, "{:?}", d.made());
    d.go("key Enter");
    d.covers(800.0);
    let mut d = Desk::empty("pipe");
    d.go("key Shift S; key 1; key L").click(-20.0, 0.0).click(20.0, 0.0).go("key Esc; key Esc; key Enter");
    d.go("key Shift W; type 20; key Enter").tool("sweep").go("wait 300; click Surface");
    let Does::Sweep(e) = d.made() else { panic!("{:?}", d.made()) };
    if e.wire.is_some() { let w = d.app().work().unwrap().vals.num(e.wire.as_ref().unwrap()).unwrap(); assert!(d.flat() > PI * w); }
}

/// A cut opens a surface, it doesn't fill it: nothing hatched, no thickness and no material. A body beside it is still measured.
#[test]
fn a_cut_opens_a_surface() {
    let mut d = Desk::empty("cutsurface");
    d.go("key Shift S; key 1; key L").click(-20.0, 0.0).click(20.0, 0.0).go("key Esc; key Esc; key Enter; key E; click Surface; type 30; key Enter; key X; click Across");
    let w = d.app().work().unwrap();
    assert!(w.scene.items.iter().all(|i| i.mesh.tri.is_empty() || !i.cap), "the surface is filled");
    assert!(w.scene.items.iter().any(|i| !i.mesh.edges.is_empty() && !i.cut), "no line where it is cut");
    assert!(w.sliced.is_none());
    let mut d = Desk::block("cutboth", 60.0, 40.0, 20.0);
    d.hit(0.0, 0.0, 20.0).tool("sheet").go("key Enter; key X; click Level");
    let w = d.app().work().unwrap();
    assert_eq!(w.scene.items.iter().filter(|i| i.cut && i.cap).count(), 1);
    assert!((w.sliced.as_ref().unwrap().area - 2400.0).abs() < 1e-6);
}

/// In an assembly a surface has no weight and nothing runs into it, and a drawing shows it with both its sides.
#[test]
fn a_surface_in_an_assembly_and_on_a_drawing() {
    let mut d = Desk::block("skinasm", 60.0, 40.0, 20.0);
    d.go("key Escape; key Shift S; key 2; key L").click(-20.0, 10.0).click(20.0, 10.0).go("key Esc; key Esc; key Enter; key E; click Surface; type 30; key Enter; wait 300");
    assert_eq!(d.app().work().unwrap().shown.len(), 2);
    d.covers(1200.0);
    let g = d.app().work().unwrap().mass().unwrap().1;
    d.go("click Drawing; wait 500");
    let p = d.app().paper().unwrap().drawn.clone().unwrap();
    assert!(!p.page.items.is_empty(), "{}", d.told());
    d.go("click Back to the part; wait 300; key Esc; click Make an assembly of it; wait 2500; key Shift F; wait 1500");
    let a = d.app().asm().unwrap_or_else(|| panic!("{}", d.told()));
    assert_eq!(a.pieces.len(), 2);
    assert!((a.mass(None).1 - g).abs() < 1e-9);
    assert!(a.check.done && a.check.hits.is_empty(), "{:?}", a.check.hits);
}

/// A flat surface goes on beyond one edge, then another, and all round; and it is taken back by the same click.
#[test]
fn a_surface_goes_on() {
    let mut d = Desk::empty("goon");
    d.tool("extend");
    assert!(d.app().tool().is_none());
    d.rect().tool("sheet").go("key Enter");
    d.covers(800.0);
    // the only surface needs no click, and one edge takes its place
    d.tool("extend").go("type 5; key Enter");
    d.covers(50.0 * 30.0);
    d.go("step Extended surface; key Enter");
    let name = { let w = d.app().work().unwrap(); w.body_name(w.bodies()[0]) };
    assert!(d.says(&format!("All edges of {}", name.english())));
    d.hit(25.0, 0.0, 0.0);
    d.covers(45.0 * 20.0);
    assert!(d.says("1 edge"));
    // an edge that lies elsewhere now, and one that did not move
    d.hit(0.0, 10.0, 0.0);
    d.covers(45.0 * 25.0);
    d.hit(25.0, 0.0, 0.0);
    d.covers(40.0 * 25.0);
    d.go("key Enter; step Extended surface; key Enter; type -5; key Enter");
    d.covers(40.0 * 15.0);
    assert_eq!(d.steps(), ["Sketch", "Surface", "Extended surface"]);
    d.go("step Extended surface; key Enter; type 2; key Enter");
    d.covers(40.0 * 22.0);
    // an edge in the hand first
    d.go("key Esc").hit(20.0, 0.0, 0.0);
    assert!(d.says("Let the surface go on"), "{:?}", d.app().work().unwrap().sel);
    d.go("click Let the surface go on; type 10; key Enter");
    d.covers(50.0 * 22.0);
}

#[test]
fn a_surface_lies_aside() {
    let mut d = Desk::block("aside", 60.0, 40.0, 20.0);
    d.hit(0.0, 0.0, 20.0).tool("sheet").hit(0.0, -20.0, 10.0).go("type 5; key Enter");
    d.covers(60.0 * 45.0 + 60.0 * 25.0);
    d.go("step Surface; key Enter; type -5; key Enter");
    d.covers(60.0 * 35.0 + 60.0 * 15.0);
}

/// Splits a block with a surface: found by itself when it is picked, clicked as what cuts, and made larger where it ends too early.
#[test]
fn a_surface_splits_a_block() {
    let mut d = Desk::block("cleave", 60.0, 40.0, 20.0);
    d.go("key Escape; key Shift S; key 2; key L").click(-20.0, 10.0).click(20.0, 10.0).go("key Esc; key Esc; key Enter; key E; click Surface; type 60; click Both; wait 300");
    d.go("key Enter; wait 200");
    let skin = d.app().work().unwrap().skins()[0];
    d.s.f.app.pick(crate::work::Sel::Body(skin), false);
    d.tool("split").go("wait 300");
    assert!(matches!(d.made(), Does::Split(s) if s.with == Some(skin)), "{:?}", d.made());
    // it ends inside the block, and says what helps
    assert!(matches!(&d.app().work().unwrap().built.as_ref().unwrap().steps.last().unwrap().is, app_engine::Is::Fails(f) if f.why.contains("ends inside") && d.says(f.why.english())));
    d.go("key Esc; wait 200");
    d.s.f.app.pick(crate::work::Sel::Body(skin), false);
    d.go("click Let it go on; type 20; key Enter; wait 200");
    // now by a click on it
    d.go("key Esc").tool("split");
    assert!(matches!(d.made(), Does::Split(s) if s.with.is_none()));
    d.hit(35.0, 0.0, 10.0).go("wait 300");
    assert!(matches!(d.made(), Does::Split(s) if s.with == Some(skin)), "{:?} {}", d.made(), d.told());
    assert_eq!(d.app().work().unwrap().shown.len(), 3);
    d.fills(48000.0);
    d.go("click One side; key Enter");
    d.fills(24000.0);
    assert_eq!(d.app().work().unwrap().shown.len(), 2);
}

/// One surface cuts another one: the disc within a tube, or what is around it.
#[test]
fn a_surface_is_trimmed() {
    let mut d = Desk::empty("trim");
    d.rect().tool("sheet").go("key Enter");
    d.go("key Shift S; key 1; key C").click(0.0, 0.0).go("type 10; key Enter; key Esc; key Enter; key E");
    d.s.f.app.fill(Filled::Skin);
    d.go("type 10; click Both; key Enter; wait 200");
    let tube = d.flat() - 800.0;
    let all = d.app().work().unwrap().skins();
    assert_eq!(all.len(), 2, "{} {:?} {:?}", d.told(), d.steps(), d.made());
    d.s.f.app.pick(crate::work::Sel::Body(all[1]), false);
    d.tool("split").go("wait 200");
    assert_eq!(d.app().work().unwrap().shown.len(), 3, "{} {:?}", d.told(), d.made());
    d.covers(800.0 + tube);
    d.go("click One side");
    let one = d.flat() - tube;
    d.go("click The other side");
    let other = d.flat() - tube;
    let (big, small) = (one.max(other), one.min(other));
    assert!((small - 25.0 * PI).abs() < 1e-3 && (big + small - 800.0).abs() < 1e-3, "{big} {small}");
}

/// A tube without ends gets a lid and a floor, one opening by one click, or both by a click on the surface; and a dome.
#[test]
fn openings_are_closed() {
    let mut d = Desk::empty("lids");
    d.tool("patch");
    assert!(d.app().tool().is_none());
    d.rect().go("key E; click Surface; type 10; key Enter; wait 200");
    let wall = 120.0 * 10.0;
    d.covers(wall);
    // the whole opening comes along with one edge, and goes again by the same click
    d.tool("patch").go("wait 200").hit(20.0, 0.0, 10.0);
    assert!(d.says("4 edges"), "{:?}", d.made());
    d.covers(wall + 800.0);
    d.hit(20.0, 0.0, 10.0);
    assert!(matches!(d.made(), Does::Patch(p) if p.edges.is_empty()), "{:?}", d.made());
    d.hit(20.0, 0.0, 10.0).go("key Enter; wait 200");
    d.covers(wall + 800.0);
    assert_eq!(d.app().work().unwrap().shown.len(), 1);
    // the floor closes it
    let skin = d.app().work().unwrap().skins()[0];
    d.s.f.app.pick(crate::work::Sel::Body(skin), false);
    d.go("wait 200; click Close its openings; wait 300");
    assert!(d.says("All openings of ") || matches!(d.made(), Does::Patch(p) if p.bodies == [skin]), "{:?}", d.made());
    d.go("key Enter; wait 200");
    d.fills(8000.0);
    assert_eq!(d.steps(), ["Sketch", "Surface", "Patch", "Patch 2"]);
    // both by a click on the wall, then as bodies of their own
    d.go("key Ctrl Z; key Ctrl Z; wait 300");
    d.covers(wall);
    d.tool("patch").hit(20.0, 0.0, 5.0).go("wait 300");
    assert!(matches!(d.made(), Does::Patch(p) if p.bodies.len() == 1), "{:?}", d.made());
    d.go("click Sew it in; wait 300");
    assert_eq!(d.app().work().unwrap().shown.len(), 3);
    d.covers(wall + 1600.0);
    d.go("click Sew it in; key Enter; wait 200");
    d.fills(8000.0);
}

#[test]
fn a_dome_on_a_pipe() {
    let mut d = Desk::empty("dome");
    d.go("key Shift S; key 1; key C").click(0.0, 0.0).go("type 20; key Enter; key Esc; key Enter; key E; click Surface; type 10; key Enter; wait 200");
    let wall = 200.0 * std::f64::consts::PI;
    d.covers(wall);
    d.tool("patch").hit(10.0, 0.0, 10.0).go("wait 200");
    assert!(d.says("1 edge"));
    d.go("click Tangent; wait 300");
    let dome = d.flat() - wall;
    assert!((dome - wall).abs() < 0.03 * wall, "{dome} for half a ball of {wall}");
    // the edge between them is smooth now, and still takes the patch back
    d.go("type 50; wait 300");
    assert!(d.flat() - wall < 0.85 * dome, "{}", d.flat() - wall);
    d.hit(10.0, 0.0, 10.0).go("wait 200");
    assert!(matches!(d.made(), Does::Patch(p) if p.edges.is_empty()), "{:?}", d.made());
}

/// On a solid the edges of a bore take a patch, which is a surface of its own.
#[test]
fn a_patch_over_a_bore() {
    let mut d = Desk::block("borelid", 60.0, 40.0, 20.0);
    d.tool("hole").hit(0.0, 0.0, 20.0).go("key Enter; wait 200").tool("patch");
    let r = d.app().work().unwrap().shown[0].seen.mesh.edges.iter().flat_map(|e| &e.pts).filter(|p| (p.z - 20.0).abs() < 1e-6).map(|p| p.x.hypot(p.y)).fold(f64::MAX, f64::min);
    assert!(r > 1.0);
    d.hit(r, 0.0, 20.0).go("wait 200");
    d.covers(r * r * std::f64::consts::PI);
    d.go("key Enter; wait 200");
    assert_eq!(d.app().work().unwrap().shown.len(), 2);
}

/// A flange around a block, by one click on its lid: level, upright, from the other face and along a direction.
#[test]
fn strips_around_a_block() {
    let mut d = Desk::empty("strip");
    d.tool("ruled");
    assert!(d.app().tool().is_none());
    let mut d = Desk::block("strips", 60.0, 40.0, 20.0);
    d.tool("ruled").hit(0.0, 0.0, 20.0).go("wait 200");
    assert!(d.says("4 edges") && d.says("Take the other face") && !d.says("Sew it on"), "{:?}", d.made());
    d.covers(80.0 * 60.0 - 60.0 * 40.0);
    d.go("type 5; wait 200");
    d.covers(70.0 * 50.0 - 60.0 * 40.0);
    // the same click takes them out, one edge goes alone
    d.hit(0.0, 0.0, 20.0).go("wait 200");
    assert!(matches!(d.made(), Does::Ruled(q) if q.edges.is_empty()), "{:?}", d.made());
    d.hit(0.0, -20.0, 20.0).go("wait 200");
    assert!(d.says("1 edge"), "{:?}", d.made());
    d.covers(300.0);
    d.hit(0.0, -20.0, 20.0).hit(0.0, 0.0, 20.0).go("click Take the other face; wait 200");
    let top = |d: &Desk| d.app().work().unwrap().shown.iter().filter(|s| s.solid.body.sheet).map(|s| s.seen.mesh.bounds.max.z).fold(f64::MIN, f64::max);
    d.covers(1000.0);
    assert!((top(&d) - 25.0).abs() < 1e-6, "{}", top(&d));
    d.go("click Take the other face; click A direction; wait 200");
    assert!(d.says("Z axis, upright"), "{:?}", d.made());
    d.covers(1000.0);
    // the direction by an edge of the block
    d.hit(0.0, -20.0, 0.0).go("wait 200");
    assert!(matches!(d.made(), Does::Ruled(q) if matches!(q.dir, Some(Axis::Edge(_)))), "{:?}", d.made());
    d.go("click The face; key Enter; wait 200");
    d.covers(1100.0);
    assert_eq!(d.steps(), ["Box", "Ruled surface"]);
    d.fills(48000.0);
}

/// On a surface the strip belongs to it, and both can be made solid at once.
#[test]
fn a_flange_on_a_pipe() {
    let mut d = Desk::empty("flange");
    d.go("key Shift S; key 1; key C").click(0.0, 0.0).go("type 20; key Enter; key Esc; key Enter; key E; click Surface; type 10; key Enter; wait 200");
    let wall = 200.0 * std::f64::consts::PI;
    d.tool("ruled").hit(10.0, 0.0, 10.0).go("type 4; wait 200");
    assert!(d.says("Sew it on") && !d.says("Take the other face"));
    d.covers(1.4 * wall);
    assert_eq!(d.app().work().unwrap().shown.len(), 1);
    d.go("click Sew it on; wait 200");
    assert_eq!(d.app().work().unwrap().shown.len(), 2);
    d.go("click Sew it on; wait 200");
    // the arrow stands at its far side
    let g = crate::tools::grips(d.app());
    assert!(g.len() == 1 && (g[0].at.z - 14.0).abs() < 1e-6 && g[0].dir.z > 0.999, "{g:?}");
    let skin = d.app().work().unwrap().skins()[0];
    d.go("key Enter; wait 200");
    d.s.f.app.pick(crate::work::Sel::Body(skin), false);
    d.tool("thicken").go("type 1; key Enter; wait 200");
    d.covers(0.0);
    assert!(d.volume() > 1.0);
}
