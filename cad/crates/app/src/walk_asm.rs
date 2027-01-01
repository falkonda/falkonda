//! Assemblies, used the way somebody at the desk would: parts are put in, joined with two clicks, pulled with the pointer, checked and kept.
use crate::asm::{Asm, On};
use crate::walk::Desk;
use app_doc::app_joint::{CompId, Kind, Place};
use kern_math::Vec3;

impl Desk {
    fn a(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    fn comp(&self, name: &str) -> CompId { self.a().doc.mech.components().iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no {name} among {:?}", self.comps())).id }
    fn comps(&self) -> Vec<&str> { self.a().doc.mech.components().iter().map(|c| c.name.as_str()).collect() }
    /// Where a point of a component is in the assembly.
    fn of(&self, name: &str, p: [f64; 3]) -> Vec3 { self.a().doc.mech.world(self.comp(name)).transform().point(Vec3::new(p[0], p[1], p[2])) }
    fn px_of(&self, name: &str, p: [f64; 3]) -> String { let q = self.of(name, p); let s = self.on(q.x, q.y, q.z); format!("{} {}", s.x, s.y) }
    fn look(&mut self) -> &mut Self { self.go("wait 1500; key Shift F; wait 1500") }
    /// A plate with a hole at (15, 0) and a pin that fits it, in an assembly. The hole's size comes back too.
    pub fn pin_and_plate(name: &str) -> (Self, f64) {
        let mut d = Self::block(name, 60.0, 40.0, 12.0);
        d.go("key H").hit(15.0, 0.0, 12.0).go("key Enter");
        let bore = ((28800.0 - d.volume()) / 12.0 * 4.0 / std::f64::consts::PI).sqrt();
        d.go("click plus#1; click Part").tool("cylinder").go(&format!("type 30; key Tab; type {bore}; key Enter"));
        d.go("click plus#1; click Assembly with Part 2");
        assert_eq!(d.comps(), ["Part 2"], "{}", d.told());
        d.go("wait 500; key I; click Project 1#1; wait 1500").look();
        assert_eq!(d.a().pieces.len(), 2);
        (d, bore)
    }
}

#[test]
fn a_pin_goes_into_its_hole_and_turns() {
    let (mut d, bore) = Desk::pin_and_plate("asm-pin");
    let r = bore / 2.0;
    // the second one stands beside the first, not in it
    assert!(d.of("Project 1", [0.0; 3]).x > 30.0);
    d.go("key Esc");
    assert!(d.says("No part runs into another"), "{}", d.told());
    d.go("key J");
    assert!(d.says("A place on one part"));
    let (p, h) = (d.px_of("Part 2", [r * 0.6, -r * 0.8, 20.0]), d.px_of("Project 1", [15.0 + r, 0.0, 12.0]));
    d.go(&format!("move {p}; click {p}"));
    assert!(d.a().joining.as_ref().unwrap().first.is_some());
    d.go(&format!("move {h}; click {h}; wait 2000"));
    let j = d.a().doc.mech.joints().first().expect("no joint was made").clone();
    assert!(matches!(j.kind, Kind::Turning | Kind::Cylinder), "{:?}", j.kind);
    // both stand on one axis now
    let (a, b) = (d.of("Part 2", [0.0, 0.0, 0.0]), d.of("Project 1", [15.0, 0.0, 0.0]));
    assert!((a.x - b.x).hypot(a.y - b.y) < 1e-6, "{a:?} {b:?}");
    assert!(matches!(d.a().sel.first(), Some(On::Joint(_))) && d.says("Kind"));
    d.go("key Ctrl Z; wait 1000");
    assert!(d.a().doc.mech.joints().is_empty());
    d.go("key Ctrl Y; wait 1000");
    assert_eq!(d.a().doc.mech.joints().len(), 1);
}

#[test]
fn a_part_on_the_ground_joins_one_that_hangs_on_another() {
    let mut d = Desk::block("asm-hang", 10.0, 10.0, 10.0);
    // a copy, because the program saves as it goes
    let to = std::env::temp_dir().join(format!("asm-hang-{}.cad", std::process::id()));
    std::fs::write(&to, include_str!("../../../docs/guide/scenes/arm-loose.cad")).unwrap();
    d.go(&format!("open {}; wait 2500", to.display())).look();
    let grounded = |d: &Desk, n: &str| d.a().doc.mech.component(d.comp(n)).unwrap().ground;
    assert!(grounded(&d, "base") && grounded(&d, "upper"));
    let all = d.a().doc.mech.joints().len();
    d.go("key J");
    // the ends of both arms, by the edge of their holes
    let (p, h) = (d.px_of("upper", [35.0, -88.0, 40.0]), d.px_of("lower", [95.0, -10.0, 40.0]));
    d.go(&format!("move {p}; click {p}; move {h}; click {h}; wait 2000"));
    assert_eq!(d.a().doc.mech.joints().len(), all + 1, "{}", d.told());
    assert!(grounded(&d, "base") && !grounded(&d, "upper"));
    std::fs::remove_file(&to).ok();
}

#[test]
fn it_is_kept_and_opened_again() {
    let (mut d, _) = Desk::pin_and_plate("asm-keep");
    let was = d.a().doc.clone();
    let t = d.app().project().write();
    let q = app_doc::Project::read(&t).unwrap();
    let app_doc::file::What::Assembly(a) = &q.items.iter().find(|i| matches!(i.what, app_doc::file::What::Assembly(_))).unwrap().what else { panic!() };
    assert_eq!(a.mech.to_text(), was.mech.to_text());
    // leaving it and coming back changes nothing
    d.go("home; wait 500");
    assert!(d.app().here.is_none());
}

#[test]
fn a_loose_part_goes_where_it_is_pulled_and_a_clash_is_told() {
    let (mut d, _) = Desk::pin_and_plate("asm-pull");
    let from = d.of("Project 1", [0.0, 0.0, 12.0]);
    let (a, b) = (d.on(from.x, from.y, from.z), d.on(from.x - 40.0, from.y, from.z));
    d.go(&format!("drag {} {} {} {}; wait 2500", a.x, a.y, b.x - a.x, b.y - a.y));
    assert!(d.of("Project 1", [0.0, 0.0, 12.0]).x < from.x - 10.0, "it did not move: {from:?}");
    let told = |d: &Desk| d.s.f.ui.tree.n.iter().any(|e| matches!(&e.kind, app_ui::el::Kind::Text(q) if q.spans.iter().map(|s| s.text.as_str()).collect::<String>().contains(" mm into ")));
    assert!(told(&d), "the clash is not told");
    assert!(d.app().work().unwrap().past.can_undo());
    d.go("key Ctrl Z; wait 2500");
    assert!((d.of("Project 1", [0.0, 0.0, 12.0]) - from).norm() < 1e-9);
    assert!(!told(&d));
    d.go("key Esc");
    assert!(d.says("No part runs into another"));
}

/// Pins stand in a plate that has no holes for them.
fn pins_in_a_plate(name: &str, many: usize) -> Desk {
    let (mut d, _) = Desk::pin_and_plate(name);
    let (at, of) = (d.of("Project 1", [0.0; 3]), d.a().doc.comp(d.comp("Part 2")));
    d.s.f.app.asm_edit(|a| { for i in 0..many { a.insert("Pin", of.clone(), Place { at: at + Vec3::new((i % 7) as f64 * 7.5 - 24.0, (i / 7) as f64 * 7.5 - 15.0, 0.0), ..Place::HOME }); } Ok(()) });
    d.s.f.app.asm_again(false);
    d.go("wait 2500; key Shift F; wait 1500; key Esc");
    d
}
/// How many pieces are orange on the stage.
fn orange(d: &Desk) -> usize {
    let (t, w) = (d.app().t, d.app().work().unwrap());
    w.scene.items.iter().take(d.a().pieces.len()).filter(|i| i.faces.strongest()[..3] == t.orange.0[..3]).count()
}

#[test]
fn the_orange_of_overlaps_goes_off_and_stays_off() {
    let mut d = pins_in_a_plate("asm-orange", 3);
    assert_eq!((d.a().check.hits.len(), orange(&d)), (3, 4));
    d.go("click Overlaps in orange; wait 500");
    assert_eq!(orange(&d), 0);
    // what was found is still told, and the two one looks at are orange
    assert!(d.says("It is meant to") && d.says("All of them are meant to"));
    d.go("click Show; wait 1500");
    assert_eq!((d.a().sel.len(), orange(&d)), (2, 2));
    d.go("key Esc; wait 500");
    assert_eq!(orange(&d), 0);
    // a part that moves is looked at again, and nothing comes back by itself
    d.s.f.app.check_soon();
    d.go("wait 1500");
    assert_eq!((d.a().check.hits.len(), orange(&d)), (3, 0));
    assert_eq!(d.app().set.clash, crate::set::Clash::Off);
    // the same switch stands with the other looks
    d.s.f.app.looks_menu(app_ui::el::key("looks")); d.s.f.app.dirty = true;
    d.go("wait 300; click Overlaps in orange#1; wait 500");
    assert_eq!(orange(&d), 4, "{}", d.told());
}

#[test]
fn with_very_many_overlaps_nothing_is_orange_by_itself() {
    let mut d = pins_in_a_plate("asm-many", 24);
    assert_eq!((d.a().check.hits.len(), orange(&d)), (24, 0));
    d.go("click Show; wait 1500");
    assert_eq!(orange(&d), 2);
    d.go("key Esc; click Overlaps in orange; wait 500");
    assert_eq!(orange(&d), 25);
    d.go("click All of them are meant to; wait 1500");
    assert!(d.a().check.hits.is_empty() && d.says("No part runs into another") && orange(&d) == 0);
    assert!(d.told().starts_with("24 overlaps"), "{}", d.told());
    d.go("key Ctrl Z; wait 1500");
    assert_eq!((d.a().check.hits.len(), orange(&d)), (24, 25));
}

/// Only for looking: `SHOTS=folder`.
#[test]
#[ignore]
fn pictures_of_overlaps() {
    let to = std::path::PathBuf::from(std::env::var("SHOTS").unwrap());
    let mut d = pins_in_a_plate("asm-shots", 24);
    d.s.shot(&to.join("1-many.png")).unwrap();
    d.go("click Show; wait 1500");
    d.s.shot(&to.join("2-show.png")).unwrap();
    d.go("key Esc; key Shift F; wait 1000; click Overlaps in orange; wait 500");
    d.s.shot(&to.join("3-on.png")).unwrap();
    d.s.f.app.looks_menu(app_ui::el::key("looks")); d.s.f.app.dirty = true;
    d.go("wait 500");
    d.s.shot(&to.join("4-menu.png")).unwrap();
}

#[test]
fn many_of_one_are_counted_once() {
    let (mut d, _) = Desk::pin_and_plate("asm-list");
    d.go("key I; click Part 2; wait 1000");
    let l: Vec<(String, usize)> = d.app().parts_told().into_iter().map(|t| (t.name.into(), t.count)).collect();
    assert_eq!(l, [("Part 2".to_string(), 2), ("Project 1".to_string(), 1)]);
    d.go("click Parts list");
    assert!(d.a().list && d.says("Part 2"));
}

#[test]
fn pulled_apart_and_together_again() {
    let (mut d, _) = Desk::pin_and_plate("asm-apart");
    let was = d.a().doc.mech.to_text();
    d.go("click Exploded view; wait 1500");
    assert!(d.a().apart > 0.0 && d.says("Together"));
    // they stand free of each other now, and the pin went out the short way
    let box_of = |d: &Desk, n: &str| { let c = d.comp(n); let i = d.a().pieces.iter().position(|p| p.comp == c).unwrap(); d.app().work().unwrap().scene.items[i].bounds() };
    let (p, q) = (box_of(&d, "Project 1"), box_of(&d, "Part 2"));
    assert!(p.min.x > q.max.x || p.max.x < q.min.x || p.min.z > q.max.z || p.max.z < q.min.z, "{p:?} {q:?}");
    d.go("click Together; wait 1500");
    assert_eq!(d.a().apart, 0.0);
    assert_eq!(d.a().doc.mech.to_text(), was, "a look must not change where things are");
}

#[test]
fn a_part_that_changes_changes_in_the_assembly() {
    let (mut d, _) = Desk::pin_and_plate("asm-change");
    let high = |d: &Desk| d.a().bounds(Some(d.comp("Project 1"))).size().z;
    assert!((high(&d) - 12.0).abs() < 1e-6);
    let id = d.comp("Project 1");
    d.s.f.app.open_comp(id);
    d.go("wait 500");
    assert!(d.app().asm().is_none(), "the part is open");
    d.s.f.app.edit(|p| { let app_doc::steps::Does::Simple(b) = &mut std::sync::Arc::make_mut(&mut p.steps[0]).does else { panic!("{:?}", p.steps[0].does) }; b.h = "20".into(); Ok(()) }).unwrap();
    d.go("wait 1000");
    let id = d.app().works.iter().find(|w| w.asm.is_some()).unwrap().id;
    d.s.f.app.go(Some(id));
    d.go("wait 1500");
    assert!((high(&d) - 20.0).abs() < 1e-6, "{}", high(&d));
}

#[test]
fn a_group_moves_as_one() {
    let (mut d, _) = Desk::pin_and_plate("asm-group");
    let ids = [d.comp("Project 1"), d.comp("Part 2")];
    d.s.f.app.asm_pick(Some(On::Comp(ids[0])), false);
    d.s.f.app.asm_pick(Some(On::Comp(ids[1])), true);
    assert_eq!(d.a().comps().len(), 2);
    d.go("key G; wait 1000");
    assert_eq!(d.comps().len(), 3);
    let g = d.a().comp().expect("the group is picked");
    assert!(ids.iter().all(|i| d.a().doc.mech.component(*i).unwrap().holder == Some(g)));
    d.go("key Ctrl Z; wait 500");
    assert_eq!(d.comps().len(), 2);
}

#[test]
fn a_part_that_is_deleted_leaves_the_assembly() {
    let (mut d, _) = Desk::pin_and_plate("asm-delete");
    let id = d.app().works.iter().find(|w| w.part.name == "Part 2").unwrap().id;
    d.s.f.app.delete_part(id);
    d.s.f.app.dirty = true;
    d.go("wait 800; click Delete it; wait 1500");
    assert_eq!(d.app().works.len(), 2);
    assert_eq!(d.comps(), ["Project 1"]);
    assert_eq!(d.a().pieces.len(), 1);
}

#[test]
fn a_copy_of_an_assembly_is_one_too() {
    let (mut d, _) = Desk::pin_and_plate("asm-copy");
    d.s.f.app.copy_part();
    d.go("wait 1500");
    assert_eq!(d.a().pieces.len(), 2);
    assert_eq!(d.app().works.iter().filter(|w| w.asm.is_some()).count(), 2);
}

#[test]
fn an_assembly_goes_out_as_one_step_file_with_every_part_in_its_place() {
    let (mut d, _) = Desk::pin_and_plate("asm-step");
    let p = std::env::temp_dir().join(format!("asm-{}.step", std::process::id()));
    let all = d.a().bounds(None);
    d.go("key Esc; key Ctrl E; wait 800");
    d.s.f.app.dirty = true;
    d.go("click Another CAD program or a machine shop; wait 200").go(&format!("write {}; wait 1500", p.display()));
    let t = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{e}, {}, sheet {}", d.told(), d.app().export.is_some()));
    std::fs::remove_file(&p).ok();
    assert!(t.contains("'Project 1'") && t.contains("'Part 2'"));
    // read back it is as large as it was
    let mut e = Desk::empty("asm-step-back");
    e.s.f.app.edit(|q| { q.add(app_doc::steps::Does::File(app_doc::steps::File { name: "a.step".into(), data: std::sync::Arc::new(t), seen: true })); Ok(()) }).unwrap();
    e.go("wait 1500");
    let b = e.app().work().unwrap().bounds();
    assert!((b.size() - all.size()).norm() < 1e-3, "{:?} {:?}", b.size(), all.size());
}

#[test]
fn a_cut_goes_through_all_parts() {
    let (mut d, _) = Desk::pin_and_plate("asm-cut");
    d.go("key Esc; key X; wait 1500");
    let w = d.app().work().unwrap();
    assert!(w.cut.open);
    assert_eq!(d.a().pieces.len(), 2);
    assert!(w.scene.items.len() >= 2 && w.scene.items[1].visible);
}

#[test]
fn a_part_with_many_bodies_becomes_an_assembly() {
    let mut d = Desk::block("asm-bodies", 60.0, 40.0, 12.0);
    // four pins beside it, all alike, one lying
    d.s.f.app.edit(|p| {
        use app_doc::steps::{Blend, Does, On as Plane, Outline, Simple};
        for (i, x) in [50.0, 70.0, 90.0, 110.0].into_iter().enumerate() {
            p.add(Does::Simple(Simple { on: if i == 2 { Plane::Front } else { Plane::Top }, shape: Outline::Circle, x: x.into(), d: 6.0.into(), h: 20.0.into(), result: Blend::New, ..Default::default() }));
        }
        Ok(())
    }).unwrap();
    d.go("wait 1500");
    assert_eq!(d.app().work().unwrap().shown.len(), 5);
    d.go("key Esc; click Make an assembly of it; wait 2500");
    assert_eq!(d.a().pieces.len(), 5, "{}", d.told());
    let l: Vec<usize> = d.app().parts_told().into_iter().map(|t| t.count).collect();
    assert_eq!(l, [4, 1], "four pins are one thing");
    // the lying one still lies where it was
    let b = d.a().bounds(None);
    let w = &d.app().works[0];
    assert!((b.size() - w.bounds().size()).norm() < 1e-6 && (b.center() - w.bounds().center()).norm() < 1e-6, "{b:?} {:?}", w.bounds());
    // they are one line in the list, folded, and still the same parts
    let g = d.a().doc.mech.components().iter().find(|c| c.name.ends_with("(4)")).unwrap_or_else(|| panic!("no group among {:?}", d.comps())).id;
    assert!(d.a().folded.contains(&g.number()) && d.a().doc.mech.held(Some(g)).count() == 4);
    // although all stand on the ground they can be pulled apart, and the four go together
    d.go("click Exploded view; wait 1500");
    let ways = &d.a().ways;
    let far: Vec<Vec3> = d.a().pieces.iter().zip(ways).filter(|(p, _)| d.a().unit(p.comp) == g).map(|(_, w)| *w).collect();
    assert!(far.iter().all(|w| *w == far[0]) && ways.iter().any(|w| w.norm() > 1.0), "{ways:?}");
}

/// In a long list nobody should have to look for the part they have just clicked.
#[test]
fn the_list_goes_to_the_part_that_was_clicked() {
    const MANY: usize = 40;
    let mut d = Desk::empty("asm-list");
    // pins in rows of eight, each a little longer, so that none are alike and share a line
    let at = |i: usize| ((i % 8) as f64 * 15.0, (i / 8) as f64 * 15.0, 5.0 + i as f64 * 0.1);
    d.s.f.app.edit(|p| {
        use app_doc::steps::{Blend, Does, On as Plane, Outline, Simple};
        for i in 0..MANY { let (x, y, h) = at(i); p.add(Does::Simple(Simple { on: Plane::Top, shape: Outline::Circle, x: x.into(), y: y.into(), d: 10.0.into(), h: h.into(), result: Blend::New, ..Default::default() })); }
        Ok(())
    }).unwrap();
    d.go("wait 1500; key Esc; click Make an assembly of it; wait 2500; key F6; wait 1500");
    assert_eq!(d.a().pieces.len(), MANY, "{}", d.told());
    let row = |d: &Desk, c: CompId| { let t = &d.s.f.ui.tree; let n = &t.n[t.find(app_ui::el::key(("comp", c.number()))).expect("no row for a part")]; n.r.y >= n.seen.y - 0.5 && n.r.bottom() <= n.seen.bottom() + 0.5 };
    let all: Vec<CompId> = d.a().pieces.iter().map(|p| p.comp).collect();
    assert!(all.iter().any(|c| !row(&d, *c)), "the list has to be longer than the window here");
    // there and back, with both buttons
    for (i, how) in [(MANY - 1, "click"), (0, "click"), (MANY - 1, "right"), (0, "right")] {
        let (x, y, h) = at(i);
        let p = d.on(x, y, h);
        d.go(&format!("{how} {} {}; wait 300", p.x, p.y));
        let [On::Comp(c)] = d.a().sel[..] else { panic!("{how} on part {i} picked {:?}", d.a().sel) };
        assert!(row(&d, c), "after {how} the row of part {i} is out of sight");
        d.go("key Esc; key Esc");
    }
}

/// A click takes the closed group that a part is in, and each further one goes a level deeper, down to the part itself.
#[test]
fn a_further_click_goes_into_a_closed_group() {
    let mut d = Desk::empty("asm-deeper");
    // many different pins, so that the list is longer than the window, and behind them four that are alike
    let at = |i: usize| ((i % 8) as f64 * 15.0, (i / 8) as f64 * 15.0, if i < 40 { 5.0 + i as f64 * 0.1 } else { 30.0 });
    d.s.f.app.edit(|p| {
        use app_doc::steps::{Blend, Does, On as Plane, Outline, Simple};
        for i in 0..44 { let (x, y, h) = at(i); p.add(Does::Simple(Simple { on: Plane::Top, shape: Outline::Circle, x: x.into(), y: y.into(), d: 10.0.into(), h: h.into(), result: Blend::New, ..Default::default() })); }
        Ok(())
    }).unwrap();
    d.go("wait 1500; key Esc; click Make an assembly of it; wait 2500");
    let g = d.a().doc.mech.components().iter().find(|c| c.name.ends_with("(4)")).unwrap_or_else(|| panic!("no group among {:?}", d.comps())).id;
    // the group in another one, which is closed too
    let mut outer = None;
    d.s.f.app.asm_edit(|a| { let o = a.insert("Outer", app_doc::assembly::Comp::default(), app_doc::app_joint::Place::HOME); a.mech.set_ground(o, true).ok(); a.mech.nest(g, Some(o)).map_err(|e| e.why)?; outer = Some(o); Ok(()) });
    let outer = outer.expect("the group was not put into another one");
    d.s.f.app.asm_mut().unwrap().folded.insert(outer.number());
    d.go("key F6; wait 1500");
    let row = |d: &Desk, c: CompId| { let t = &d.s.f.ui.tree; t.find(app_ui::el::key(("comp", c.number()))).map(|n| { let n = &t.n[n]; (n.s.paint.ring.is_some() || n.s.paint.fill.is_some(), n.r.y >= n.seen.y - 0.5 && n.r.bottom() <= n.seen.bottom() + 0.5) }) };
    let (x, y, h) = at(42);
    let p = d.on(x, y, h);
    let click = format!("click {} {}; wait 1500", p.x, p.y);
    for c in [outer, g] {
        d.go(&click);
        assert_eq!(d.a().sel, [On::Comp(c)]);
        assert_eq!(row(&d, c), Some((true, true)), "its row is not marked or out of sight");
    }
    d.go(&click);
    let [On::Comp(c)] = d.a().sel[..] else { panic!("{:?} is picked", d.a().sel) };
    assert!(d.a().doc.mech.held(Some(g)).any(|q| q.id == c), "it is none of the four");
    assert_eq!(row(&d, c), Some((true, true)));
    // it stays the one that is picked, and a group that is closed over it says that it is in there
    d.go(&click);
    assert_eq!(d.a().sel, [On::Comp(c)]);
    d.s.f.app.asm_mut().unwrap().folded.insert(outer.number());
    d.s.f.app.dirty = true;
    d.go("wait 300");
    assert_eq!((row(&d, c), row(&d, outer).map(|r| r.0)), (None, Some(true)));
    // from the list the closed group is found as a whole, with the groups in it
    let r = { let t = &d.s.f.ui.tree; t.n[t.find(app_ui::el::key(("comp", outer.number()))).unwrap()].r };
    d.go("wheel -160; wheel -160; wheel -160; wheel -160").go(&format!("click {} {}; wait 1500", r.x + r.w * 0.5, r.y + r.h * 0.5));
    let room = d.app().work().unwrap().room;
    assert_eq!(d.a().sel, [On::Comp(outer)]);
    for i in 40..44 { let (x, y, h) = at(i); assert!(room.has(d.on(x, y, h)), "pin {i} is out of sight"); }
}

#[test]
fn an_opened_step_file_keeps_the_names_of_its_parts() {
    let (mut d, _) = Desk::pin_and_plate("asm-names");
    let p = std::env::temp_dir().join(format!("asm-names-{}.step", std::process::id()));
    d.go("key Esc; key Ctrl E; wait 800");
    d.s.f.app.dirty = true;
    d.go("click Another CAD program or a machine shop; wait 200").go(&format!("write {}; wait 1500", p.display()));
    let mut e = Desk::empty("asm-names-back");
    e.go(&format!("open {}; wait 2500", p.display()));
    std::fs::remove_file(&p).ok();
    let w = e.app().work().unwrap();
    let mut l: Vec<String> = w.shown.iter().map(|s| String::from(w.body_name(s.solid.id))).collect();
    l.sort();
    assert_eq!(l, ["Part 2", "Project 1"]);
}

#[test]
fn an_assembly_becomes_a_drawing_and_follows() {
    use app_paper::{Sheet, What};
    let (mut d, bore) = Desk::pin_and_plate("asm-paper");
    d.go("key Esc; wait 500; click Drawing; wait 500");
    let sheet = |d: &Desk| -> Sheet { (**d.app().sheet_now().unwrap_or_else(|| panic!("no sheet is open: {}", d.told()))).clone() };
    let page = |d: &Desk| d.app().paper().unwrap().drawn.clone().unwrap();
    let words = |d: &Desk| -> Vec<String> { page(d).page.items.iter().filter_map(|i| if let app_paper::Draw::Text(t) = &i.draw { Some(t.text.clone()) } else { None }).collect() };
    let s = sheet(&d);
    assert!(s.parts && s.sizes.len() == 3, "{:?}", s.sizes);
    assert!(d.says("Everything has its size") && d.says("Back to the assembly"), "{:?}", d.app().paper().unwrap().lacks);
    assert_eq!(d.s.cut(), Vec::<String>::new());
    let w = words(&d);
    assert!(["Project 1", "Part 2", "Assembly"].iter().all(|n| w.iter().any(|w| w == n)), "{w:?}");
    // the pin moves into its hole, and the drawing goes along without being laid out anew
    d.go("key Esc; wait 100");
    assert!(d.app().paper().is_none() && d.app().asm().is_some());
    let long = |d: &Desk| page(d).page.sizes.iter().map(|m| m.value).fold(0.0, f64::max);
    let was = { d.go("click Drawing; wait 300"); let l = long(&d); d.go("key Esc; wait 100"); l };
    let r = bore / 2.0;
    let (p, h) = (d.px_of("Part 2", [r * 0.6, -r * 0.8, 20.0]), d.px_of("Project 1", [15.0 + r, 0.0, 12.0]));
    d.go(&format!("key J; move {p}; click {p}; move {h}; click {h}; wait 2500; key Esc; wait 100; click Drawing; wait 500"));
    assert_eq!(sheet(&d).views.len(), s.views.len());
    assert!(long(&d) < was - 5.0, "{} {was}", long(&d));
    // laid out anew it is cut open along the pin, which stays whole until somebody wants it cut
    d.s.f.app.paper_again();
    d.go("wait 500");
    let cut = sheet(&d).views.iter().find(|v| matches!(v.what, What::Section { .. })).expect("nothing is cut").id;
    d.s.f.app.paper_select(Some(crate::paper::On::View(cut)));
    d.go("wait 100");
    assert!(d.says("Cut open"));
    let whole = |d: &Desk| page(d).cuts.iter().find(|c| c.0 == cut).unwrap().1.iter().map(|c| (c.1.clone(), c.2)).collect::<Vec<_>>();
    let now = whole(&d);
    assert_eq!(now.len(), 2, "{now:?}");
    let k = now.iter().position(|c| c.0 == "Part 2").unwrap();
    assert!(now[k].1 && !now[1 - k].1, "{now:?}");
    let no = page(&d).cuts[0].1[k].0;
    let at = d.s.f.ui.rect(app_ui::el::key(("cut", no))).expect("no switch for the pin").mid();
    d.go(&format!("click {} {}; wait 300", at.x, at.y));
    assert!(!whole(&d)[k].1);
    d.go("key Ctrl Z; wait 300");
    assert!(whole(&d)[k].1);
    d.go("key Ctrl Y; wait 300");
    assert!(!whole(&d)[k].1);
    // the file keeps it with the assembly
    let s = sheet(&d);
    let q = app_doc::Project::read(&d.app().project().write()).unwrap();
    let a = q.items.iter().find_map(|i| if let app_doc::file::What::Assembly(a) = &i.what { Some(a) } else { None }).unwrap();
    assert_eq!(*a.sheets[0], s);
}

#[test]
fn an_assembly_is_drawn_pulled_apart() {
    let (mut d, _) = Desk::pin_and_plate("asm-paper-apart");
    d.go("key Esc; wait 500; click Drawing; wait 500; click View; wait 100");
    assert!(d.says("Pulled apart"));
    d.go("click Pulled apart; wait 500");
    let sheets = |d: &Desk| d.app().work().unwrap().sheets().clone();
    assert_eq!(sheets(&d).len(), 2);
    assert!(d.says("Sheet 2, pulled apart") && d.says("Everything has its size"), "{:?}", d.app().paper().unwrap().lacks);
    let s = d.app().sheet_now().unwrap().clone();
    let v = s.views[0].id;
    assert!(s.is_apart(v) && s.views[0].numbers && s.title.page == 2);
    // both parts further apart than they stand
    let wide = |d: &Desk, v| { let p = d.app().paper().unwrap(); let q = p.drawn.as_ref().unwrap().page.views.iter().find(|x| x.view == v).unwrap().clone(); (q.on.w() + q.on.h()) / q.scale() };
    let far = wide(&d, v);
    d.s.f.app.view_set(v, |v| v.apart = false);
    d.go("wait 300");
    assert!(wide(&d, v) < far - 1.0, "{} {far}", wide(&d, v));
    d.go("key Ctrl Z; wait 300");
    assert!((wide(&d, v) - far).abs() < 1e-6);
    // laid out anew it stays what it is
    d.s.f.app.paper_again();
    d.go("wait 300");
    assert!(d.app().sheet_now().unwrap().views.iter().all(|v| v.apart));
}

#[test]
fn its_joints_move_in_a_video() {
    let (mut d, bore) = Desk::pin_and_plate("asm-film");
    let r = bore / 2.0;
    d.go("key Esc; key J");
    let (p, h) = (d.px_of("Part 2", [r * 0.6, -r * 0.8, 20.0]), d.px_of("Project 1", [15.0 + r, 0.0, 12.0]));
    d.go(&format!("move {p}; click {p}; move {h}; click {h}; wait 2000"));
    let j = d.a().doc.mech.joints().first().unwrap().id;
    // it only turns, a quarter and back
    d.s.f.app.joint_kind(j, Kind::Turning);
    d.s.f.app.asm_edit(|a| a.mech.set_limits(j, Some(0.0), Some(90.0)).map_err(|e| e.why.into())).unwrap();
    d.go("wait 500; key Esc");
    d.s.f.app.pic_most = 1;
    d.s.f.app.pic_rough = true;
    let old = d.a().doc.mech.to_text();
    d.go("click Picture; wait 500");
    assert_eq!(d.app().page().unwrap().things.len(), 2, "{}", d.told());
    // the ready film shows by itself that something turns
    d.go("click Video; wait 500");
    let at = d.app().reel_scenes().iter().position(|s| !s.drives.is_empty()).expect("nothing moves in it");
    let plate = d.comp("Project 1").number();
    let place = |d: &Desk, t: f64| { let p = d.app().page().unwrap(); let plan = p.reel.plan.as_ref().unwrap(); let i = p.things.iter().position(|q| q.name.unwrap().step == plate).unwrap(); plan.at(plan.begins(at) + t * plan.scenes()[at].long()).places[i].0 };
    let far = |a: kern_math::Transform, b: kern_math::Transform| (a.direction(Vec3::X) - b.direction(Vec3::X)).norm();
    assert!((far(place(&d, 0.0), place(&d, 0.5)) - 2f64.sqrt()).abs() < 0.02, "a quarter is {}", far(place(&d, 0.0), place(&d, 0.5)));
    assert!(far(place(&d, 0.0), place(&d, 1.0)) < 1e-6);
    // the scene says so, and it can be told to stand still
    d.s.f.app.reel_scene(at);
    d.go("wait 300");
    assert!(d.says("The joints") && d.says("Show how it moves"), "{}", d.told());
    d.go("click Show how it moves; click Stand still; wait 300");
    assert!(d.app().reel_scenes().iter().all(|s| s.drives.is_empty()));
    d.go("key Ctrl Z; wait 300");
    // a surface for one part, kept in the file
    d.go("click Picture; wait 500");
    let s = d.px_of("Project 1", [-20.0, 0.0, 12.0]);
    d.go(&format!("click {s}; wait 300"));
    assert_eq!(d.app().pic_these().map(|l| l.len()), Some(1), "{}", d.told());
    d.s.f.app.pic_coat(Some(app_doc::pic::Skin::Blue.into()));
    let kept = d.app().project();
    let q = app_doc::Project::read(&kept.write()).unwrap();
    assert_eq!(q, kept);
    // it is that of the component, not only of the picture
    let a = q.items.iter().find_map(|i| i.assembly()).unwrap();
    assert!(a.pic.bodies.is_empty() && a.comps[&plate].wear() == Some(app_doc::Wear::Coat(app_doc::pic::Skin::Blue.into())));
    // nothing of the assembly itself has changed
    d.go("key Esc; key Esc; wait 500");
    assert!(d.app().page().is_none());
    assert_eq!(d.a().doc.mech.to_text(), old);
}

#[test]
fn a_logo_and_a_ready_look_go_on_an_assembly() {
    let (mut d, _) = Desk::pin_and_plate("asm-logo");
    d.go("key Esc; key Esc");
    d.s.f.app.pic_most = 1;
    d.s.f.app.pic_rough = true;
    d.go("size 1600x3000; wait 50; click Picture; wait 500; click Electronics; click Neon; wait 500");
    let pic = |d: &Desk| d.app().pic().unwrap().clone();
    assert_eq!(app_picture::looks::Look::all().filter(|l| l.2.of(&pic(&d)).is_some()).map(|l| l.2.name).collect::<Vec<_>>(), ["Neon"]);
    let file = std::env::temp_dir().join(format!("walk-asm-logo-{}.png", std::process::id()));
    let mut e = png::Encoder::new(std::fs::File::create(&file).unwrap(), 40, 20);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&[20, 40, 160].repeat(800)).unwrap();
    // on each of the two parts, where that part has the place, wherever it stands
    for (name, at) in [("Project 1", [-20.0, 0.0, 12.0]), ("Part 2", [0.0, 0.0, 30.0])] {
        d.s.f.app.pic_label_new(file.clone());
        d.go("wait 100");
        assert!(d.says("Click the part now"), "{:?}", d.told());
        let p = d.px_of(name, at);
        d.go(&format!("click {p}; wait 300"));
        let l = pic(&d).labels.last().unwrap().clone();
        assert_eq!((l.body.step, l.front), (d.comp(name).number(), [0.0, 0.0, 1.0]), "{name}: {l:?}");
        assert!(l.at.unwrap().iter().zip(at).all(|(a, b)| (a - b).abs() < 1.0), "{name}: {l:?}");
        assert!(d.app().page().unwrap().why.is_none() && d.app().page().unwrap().hand.is_none());
    }
    std::fs::remove_file(file).unwrap();
    // lamps, logos and colours stay with the assembly in the file
    let kept = d.app().project();
    let text = kept.write();
    assert!(text.starts_with("(cad-project 11 "));
    assert_eq!(app_doc::Project::read(&text).unwrap(), kept);
}

/// Two components, one with a colour and one with a material: no ready look and no film takes that away.
#[test]
fn no_ready_look_covers_a_component() {
    let (mut d, _) = Desk::pin_and_plate("asm-covers");
    let red = d.comp("Part 2");
    d.s.f.app.wear_on(&crate::wear::On::Comps(vec![red]), Some(app_doc::Wear::Paint([192, 24, 24])));
    // the plate is made of steel, in its own tab
    let (asm, plate) = (d.app().here, d.app().works.iter().find(|w| w.asm.is_none() && w.part.name != "Part 2").unwrap().id);
    d.s.f.app.here = Some(plate);
    d.s.f.app.set_material(&[], "steel");
    d.s.f.app.here = asm;
    d.go("wait 500; key Esc; key Esc; wait 100");
    (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (1, true);
    d.go("size 1600x3000; wait 50; click Picture; wait 500");
    let l = d.looks_like();
    assert!(l.len() == 2 && l[0] != l[1], "{l:?}");
    assert!(d.app().page().unwrap().things.iter().all(|t| t.own), "{l:?}");
    assert_eq!(d.no_look_covers(), 5);
}

/// A look with a surface of its own does not paint over what has a colour, only over what has none; more only when somebody says so.
#[test]
fn a_ready_look_keeps_the_colours_of_the_parts() {
    use app_doc::pic::{Coat, Pic, Skin};
    let (mut d, _) = Desk::pin_and_plate("asm-keeps");
    let red = d.comp("Part 2");
    d.s.f.app.wear_on(&crate::wear::On::Comps(vec![red]), Some(app_doc::Wear::Paint([192, 24, 24])));
    d.go("key Esc; key Esc");
    (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (1, true);
    d.go("size 1600x3000; wait 50; click Picture; wait 500");
    let pic = |d: &Desk| d.app().pic().unwrap().clone();
    // what each of the two wears: the plate, and the red pin
    let wears = |d: &Desk| -> [Option<Skin>; 2] { let (p, red) = (pic(d), d.comp("Part 2").number()); [false, true].map(|r| { let t = d.app().page().unwrap().things.iter().find(|t| (t.name.unwrap().step == red) == r).unwrap(); p.on(&t.name.unwrap(), t.own).or(if let app_picture::Stuff::Coat(c) = t.stuff { Some(c).filter(|_| t.own) } else { None }).map(|c: Coat| c.skin) }) };
    d.go("click Online shop; click Catalogue; wait 300");
    assert_eq!(wears(&d), [Some(Skin::Blue), None]);
    assert!(d.says("1 body keeps its own colour or material."), "{:?}", d.told());
    let after = pic(&d);
    // the small picture shows it before it happens, and one step takes it back
    assert!(d.app().pic_cell(crate::picture::ALL_CELL).is_some_and(|c| !c.0.keep && c.0.coat == after.coat));
    d.go("click Replace all colours; wait 300");
    assert_eq!(wears(&d), [Some(Skin::Blue); 2]);
    assert!(d.says("Bring their own colours back") && !d.says("Replace all colours"));
    d.go("key Ctrl Z; wait 100");
    assert_eq!(pic(&d), after);
    // a file from before, in which the surface covers everything, looks the same and can be repaired
    d.s.f.app.pic_set(|p| *p = Pic { coat: Some(Skin::Blue.into()), ..Pic::default() });
    d.go("wait 100");
    assert_eq!(wears(&d), [Some(Skin::Blue); 2]);
    d.go("click Bring their own colours back; wait 100");
    assert_eq!(wears(&d), [Some(Skin::Blue), None]);
    // on what is picked, and on nothing else
    d.s.f.app.pic_set(|p| *p = Pic::default());
    let p = d.px_of("Part 2", [0.0, 0.0, 30.0]);
    d.go(&format!("click {p}; wait 100; click Catalogue; wait 300"));
    assert_eq!(wears(&d), [None, Some(Skin::Blue)]);
    assert!(pic(&d).coat.is_none());
    // and it stays so in the file
    let kept = d.app().project();
    assert_eq!(app_doc::Project::read(&kept.write()).unwrap(), kept);
    assert_eq!(d.s.cut(), Vec::<String>::new());
}

/// A click in the list goes to the part, through whatever is in the way, and one step leads back.
#[test]
fn a_click_in_the_list_finds_the_part() {
    let mut d = Desk::empty("asm-find");
    // a wide block, a pin that is all inside of a box, and one far away
    d.s.f.app.edit(|p| {
        use app_doc::steps::{Blend, Does, On as Plane, Outline, Simple};
        for (x, d, h) in [(0.0, 60.0, 40.0), (400.0, 6.0, 5.0)] { p.add(Does::Simple(Simple { on: Plane::Top, shape: Outline::Circle, x: x.into(), d: f64::into(d), h: f64::into(h), result: Blend::New, ..Default::default() })); }
        Ok(())
    }).unwrap();
    d.go("wait 1500; key Esc; click Make an assembly of it; wait 2500; key F6; wait 1500");
    let ids: Vec<CompId> = d.a().doc.mech.components().iter().map(|c| c.id).collect();
    let [big, small] = ids[..] else { panic!("{:?}", d.comps()) };
    let row = |d: &Desk, c: CompId| { let t = &d.s.f.ui.tree; let r = t.n[t.find(app_ui::el::key(("comp", c.number()))).expect("no row")].r; format!("click {} {}; wait 1500", r.x + r.w * 0.5, r.y + r.h * 0.5) };
    let cam = |d: &Desk| d.app().work().unwrap().scene.cam;
    let faint = |d: &Desk| d.app().work().unwrap().scene.items.iter().map(|i| i.faint).collect::<Vec<_>>();
    let before = cam(&d);
    assert!(!d.app().work().unwrap().can_go_back());
    // it is tiny in the view of everything: the view goes there and nothing is in the way
    d.go(&row(&d, small));
    let near = cam(&d);
    assert_eq!(d.a().sel, [On::Comp(small)]);
    assert!(near.h < before.h * 0.2 && (near.t - d.of(d.a().name(small).english(), [400.0, 0.0, 2.5])).norm() < 5.0, "{before:?} {near:?}");
    assert_eq!(((near.yaw, near.pitch), faint(&d)), ((before.yaw, before.pitch), vec![false, false]), "it turned, or something stepped back");
    // the large one, and back to where it all began, not to the stop on the way
    d.go(&row(&d, big));
    assert!(cam(&d).h > near.h * 2.0);
    d.go("key Esc; wait 1500");
    assert_eq!(cam(&d), before);
    assert!(d.a().sel.is_empty() && !d.app().work().unwrap().can_go_back());
    // now it stands inside of the large one: that turns see-through, and the pointer goes through it
    d.s.f.app.asm_edit(|a| { let mut p = a.mech.component(small).unwrap().place; p.at = p.at + Vec3::new(-400.0, 0.0, 15.0); a.mech.set_ground(small, false).ok(); a.mech.set_place(small, p).map_err(|e| e.why.into()) }).expect("it was not moved");
    d.go("wait 500; key F6; wait 1500");
    let q = |d: &Desk| { let p = d.of(d.a().name(small).english(), [400.0, 0.0, 2.5]); d.on(p.x, p.y, p.z) };
    let under = |d: &Desk| d.app().work().unwrap().comp_under(q(d)).map(|c| c.0);
    assert_eq!(under(&d), Some(big));
    d.go(&row(&d, small));
    let list: Vec<bool> = d.a().pieces.iter().map(|p| p.comp == big).collect();
    assert_eq!((faint(&d), under(&d)), (list, Some(small)));
    // hiding it makes the other solid again, and the view stays
    let at = cam(&d);
    d.go("key V; wait 500");
    assert!(d.a().doc.hidden(small) && !d.app().work().unwrap().scene.items.iter().any(|i| i.faint), "V did not hide it");
    // a hidden one shows as long as it is the one that was looked for
    let seen = |d: &Desk| d.a().pieces.iter().zip(&d.app().work().unwrap().scene.items).any(|(p, i)| p.comp == small && i.visible);
    assert!(!seen(&d));
    d.go(&row(&d, small));
    assert!(seen(&d) && cam(&d) == at);
    d.go(&row(&d, big));
    assert!(!seen(&d) && d.a().doc.hidden(small));
}

/// A component gets a surface. What is red in its part stays red, until somebody covers it, and an assembly in another looks as it does by itself.
#[test]
fn a_component_wears_what_was_chosen_for_it() {
    use crate::wear::On as Wears;
    use app_doc::{Wear, pic::Skin};
    let mut d = Desk::empty("asm-wears");
    d.go("key Ctrl K; type script; key Enter").into_line();
    d.line("b=box(60,40,10)");
    d.line("lid=box(30,20,4).at(0,0,7)");
    let (red, brass) = (Wear::Paint([200, 30, 30]), Wear::Coat(Skin::Brass.into()));
    let part = d.app().work().unwrap().part.name.clone();
    let lid = d.app().work().unwrap().shown[1].solid.id;
    d.s.f.app.wear_on(&Wears::Bodies(vec![lid]), Some(red));
    d.s.f.app.script = false;
    let id = d.app().work().unwrap().id;
    d.s.f.app.new_assembly(Some(id));
    d.go("wait 500; size 1400x1900; wait 300").look();
    let worn = |d: &Desk| d.a().pieces.iter().map(|p| d.a().worn(p).0).collect::<Vec<_>>();
    assert_eq!(worn(&d), [None, Some(red)]);
    let comp = d.comp(&part);
    d.s.f.app.asm_pick(Some(On::Comp(comp)), false);
    d.go("wait 100; click As its part; wait 100; click Brass; wait 100");
    assert_eq!(worn(&d), [Some(brass), Some(red)], "{}", d.told());
    assert!(d.says("1 body keeps its own"));
    // seen by its colour, not by the blue of what is picked
    assert!(d.app().work().unwrap().bare);
    d.go("click Replace; wait 100");
    assert_eq!(worn(&d), [Some(brass); 2]);
    d.go("click Bring back; wait 100; click Done; wait 100");
    assert_eq!(worn(&d), [Some(brass), Some(red)]);
    assert!(!d.app().work().unwrap().bare);
    // the picture shows the same, and what is chosen there for one body stays with the component
    (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (1, true);
    d.go("key Esc; click Picture; wait 300");
    let stuff = |d: &Desk| d.app().page().unwrap().things.iter().map(|t| t.stuff).collect::<Vec<_>>();
    assert_eq!(stuff(&d), [brass.into(), red.into()]);
    let p = d.px_of(&part, [0.0, 0.0, 9.0]);
    d.go(&format!("click {p}; wait 200; click Copper; wait 200"));
    let copper = Wear::Coat(Skin::Copper.into());
    assert_eq!((stuff(&d), worn(&d)), (vec![brass.into(), copper.into()], vec![Some(brass), Some(copper)]));
    assert!(d.app().pic().unwrap().bodies.is_empty());
    d.go("key Ctrl Z; wait 100");
    assert_eq!(worn(&d), [Some(brass), Some(red)]);
    d.go("key Esc; key Esc; wait 300");
    // the same inside of another assembly
    let id = d.app().work().unwrap().id;
    d.s.f.app.new_assembly(None);
    d.s.f.app.insert(id);
    d.go("wait 500");
    assert_eq!(worn(&d), [Some(brass), Some(red)], "{}", d.told());
    let kept = d.app().project();
    assert_eq!(app_doc::Project::read(&kept.write()).unwrap(), kept);
}
