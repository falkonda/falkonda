//! Rows, circles, mirrored copies and another part in place of one, used the way somebody at the desk would.
use crate::asm::nums::ANum;
use crate::asm::{Asm, On};
use crate::walk::Desk;
use crate::walk_norms::hole;
use app_doc::app_joint::{CompId, Kind};
use app_doc::many::Way;
use app_doc::steps::{Does, Fit, Head, Spot};
use kern_math::Vec3;

impl Desk {
    fn asm_now(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    fn called(&self, name: &str) -> CompId { self.asm_now().doc.mech.components().iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no {name} among {:?}, {}", self.asm_now().doc.mech.components().iter().map(|c| &c.name).collect::<Vec<_>>(), self.told())).id }
    /// Types a number of the panel at the right.
    fn write_number(&mut self, q: ANum, v: &str) -> &mut Self { let n = crate::asm::nums::n(q); let at = crate::num::place("panel", &n); self.s.f.app.type_into(n, at, None); self.go(&format!("wait 50; type {v}; key Enter; wait 1500")) }
    fn place_of(&self, c: CompId) -> Vec3 { self.asm_now().doc.mech.world(c).at }
    fn take_comp(&mut self, name: &str) -> &mut Self { let c = self.called(name); self.s.f.app.asm_pick(Some(On::Comp(c)), false); self.go("wait 100") }
    /// How many of each the parts list says.
    fn how_many(&self) -> Vec<(String, usize)> { self.app().parts_told().into_iter().map(|t| (t.name.english().to_string(), t.count)).collect() }
    /// The pin sits in the hole of the plate and turns there.
    fn pinned(name: &str) -> (Self, f64) {
        let (mut d, bore) = Self::pin_and_plate(name);
        let r = bore / 2.0;
        let px = |d: &Self, n: &str, p: [f64; 3]| { let q = d.asm_now().doc.mech.world(d.called(n)).transform().point(Vec3::new(p[0], p[1], p[2])); let s = d.on(q.x, q.y, q.z); format!("{} {}", s.x, s.y) };
        d.go("key Esc; key J");
        let (p, h) = (px(&d, "Part 2", [r * 0.6, -r * 0.8, 20.0]), px(&d, "Project 1", [15.0 + r, 0.0, 12.0]));
        d.go(&format!("move {h}; click {h}; move {p}; click {p}; wait 2000"));
        assert_eq!(d.asm_now().doc.mech.joints().len(), 1, "{}", d.told());
        d.go("key Esc; wait 300");
        (d, bore)
    }
    /// What the cards show: holes filled, a circle, a mirror, a copy that is picked, and a part that is replaced.
    pub fn copied(&mut self, which: usize) {
        self.bench();
        self.go("type cap; wait 100; key Enter; wait 100").fill(-15.0, 0.0, 12.0).go("key Esc; key Esc; wait 300");
        let c = self.a_norm();
        self.s.f.app.asm_pick(Some(On::Comp(c)), false);
        self.go("wait 100");
        match which {
            0 => { self.s.f.app.repeat_start(false); }
            1 => { self.s.f.app.repeat_start(false); self.go("wait 1500; click Circle"); }
            2 => { self.s.f.app.asm_pick(None, false); let p = self.asm_now().doc.mech.components()[0].id; self.s.f.app.asm_pick(Some(On::Comp(p)), false); self.s.f.app.repeat_start(true); }
            3 => { self.s.f.app.repeat_start(false); let c = self.asm_now().many().unwrap().copies().next().unwrap().1; self.s.f.app.asm_pick(Some(On::Comp(c)), false); }
            4 => { let p = self.asm_now().doc.mech.components()[0].id; self.s.f.app.swap_start(p); }
            5 => { let (n, p) = (self.called("Hex nut M5"), self.asm_now().doc.of(c).clone()); self.s.f.app.swap_to(n, p, None, vec![]); }
            _ => { self.s.f.app.asm_pick(None, false); self.s.f.app.repeat_start(true); }
        }
        self.go("wait 1500");
    }
    fn dot_click(&mut self, i: usize) -> &mut Self { let a = self.asm_now(); let m = a.many().unwrap(); let c = a.bounds(Some(CompId::new(m.of[0]))).center(); let at = a.doc.moves(m)[i].1.point(c); let p = self.on(at.x, at.y, at.z); self.go(&format!("move {0} {1}; click {0} {1}; wait 1200", p.x, p.y)) }
}

#[test]
fn a_row_keeps_its_joints_when_its_number_changes() {
    let (mut d, _) = Desk::pinned("copies-row");
    d.take_comp("Part 2").go("click Pattern; wait 1500");
    let id = d.asm_now().many().unwrap_or_else(|| panic!("no pattern: {}", d.told())).id;
    assert!(matches!(d.asm_now().doc.many(id).unwrap().way, Way::Rows(_)), "{:?}", d.asm_now().doc.many(id));
    assert!(d.shows("How many") && d.shows("Row") && d.shows("Dissolve"));
    let made = |d: &Desk| d.asm_now().doc.many(id).unwrap().copies().map(|c| c.1).collect::<Vec<_>>();
    let first = made(&d);
    assert_eq!(first.len(), 2);
    assert_eq!(d.how_many(), [("Part 2".to_string(), 3), ("Project 1".to_string(), 1)]);
    let joint = |d: &Desk, c: CompId| d.asm_now().doc.mech.joints_of(c).map(|j| (j.id, j.kind)).collect::<Vec<_>>();
    let had = joint(&d, first[0]);
    assert!(matches!(had[..], [(_, Kind::Turning | Kind::Cylinder)]), "{had:?}");
    // five instead of three: what was there is the same as before, with the same joints
    d.write_number(ANum::ManyN(id), "5");
    let now = made(&d);
    assert_eq!((now.len(), &now[..2]), (4, &first[..]), "{}", d.told());
    assert_eq!(joint(&d, first[0]), had);
    assert_eq!(d.how_many()[0].1, 5);
    // a click on a dot leaves one out, another one brings it back
    d.dot_click(1);
    assert_eq!((made(&d).len(), d.how_many()[0].1), (3, 4), "{}", d.told());
    assert!(d.shows("Fill all"));
    d.dot_click(1);
    assert_eq!(made(&d).len(), 4);
    d.go("key Ctrl Z; wait 800; key Ctrl Z; wait 800; key Ctrl Z; wait 800");
    assert_eq!(made(&d), first);
    // Del takes all of it away but the original
    d.go("key Del; wait 1000");
    assert!(d.asm_now().doc.manys.is_empty() && d.asm_now().doc.mech.components().len() == 2 && d.asm_now().doc.mech.joints().len() == 1, "{}", d.told());
}

#[test]
fn a_screw_goes_into_all_holes_that_were_made_together() {
    let mut d = Desk::plate("copies-holes", vec![hole(Fit::Clear, "M5", Head::None, &[(-20.0, 0.0), (0.0, 0.0), (20.0, 0.0)])]);
    d.go("type cap; wait 100; key Enter; wait 100").fill(-20.0, 0.0, 12.0);
    d.go("key Esc; key Esc; wait 300");
    let screw = d.a_norm();
    d.s.f.app.asm_pick(Some(On::Comp(screw)), false);
    d.go("wait 100; click Pattern; wait 1500");
    let m = d.asm_now().many().unwrap_or_else(|| panic!("no pattern: {}", d.told())).clone();
    assert!(matches!(&m.way, Way::Holes(h) if h.at.len() == 2), "{m:?}");
    assert!(m.of.len() == 2 && d.told().contains("With Hex nut M5"), "{}", d.told());
    let mut x: Vec<f64> = m.copies().filter(|c| d.app().norm_of(c.1).unwrap().of == "iso4762").map(|c| d.place_of(c.1).x).collect();
    x.sort_by(f64::total_cmp);
    assert!((x[0]).abs() < 1e-6 && (x[1] - 20.0).abs() < 1e-6, "{x:?}");
    // the plate gets a fourth hole, and a fourth screw is in it
    let here = d.app().here;
    let plate = d.app().works.iter().find(|w| w.asm.is_none() && w.part.is_norm().is_none()).unwrap().id;
    d.s.f.app.go(Some(plate));
    d.go("wait 500");
    d.s.f.app.edit(|p| { for s in &mut p.steps { if let Does::Hole(h) = &mut std::sync::Arc::make_mut(s).does { h.spots.push(Spot { x: 20.0.into(), y: 12.0.into() }); } } Ok(()) }).unwrap();
    d.go("wait 1000");
    d.s.f.app.go(here);
    d.go("wait 2000");
    let m = d.asm_now().doc.many(m.id).unwrap();
    assert_eq!(m.copies().count(), 6, "{m:?}");
    assert!(m.copies().any(|c| (d.place_of(c.1) - Vec3::new(20.0, 12.0, 12.0)).norm() < 1e-6));
    assert_eq!(d.asm_now().missing, 0);
}

#[test]
fn the_other_side_gets_a_mirrored_part_and_the_list_says_so() {
    // a plate with a hole through it is its own mirror image, wherever the hole is: turned over it is the other one
    let mut d = Desk::plate("copies-mirror", vec![hole(Fit::Clear, "M5", Head::None, &[(15.0, 8.0)])]);
    d.go("key Esc; key Esc; wait 300");
    let c = d.called("Project 1");
    d.take_comp("Project 1").go("click Mirror; wait 2500");
    let m = d.asm_now().many().unwrap_or_else(|| panic!("no mirror: {}", d.told()));
    assert!(matches!(m.way, Way::Glass(_)));
    let copy = m.copies().next().unwrap().1;
    assert!(d.shows("it is its own mirror image"), "{}", d.told());
    assert_eq!(d.how_many(), [("Project 1".to_string(), 2)]);
    let (a, b) = (d.asm_now().bounds(Some(c)), d.asm_now().bounds(Some(copy)));
    assert!((a.max.x + 10.0 - b.min.x).abs() < 1e-6 && (a.size() - b.size()).norm() < 1e-6, "{a:?} {b:?}");
    // a hole from only one side makes a left and a right one of it
    let here = d.app().here;
    let part = d.app().works.iter().find(|w| w.asm.is_none()).unwrap().id;
    d.s.f.app.go(Some(part));
    d.go("wait 500");
    d.s.f.app.edit(|p| { let Some(Does::Hole(h)) = p.steps.last().map(|s| s.does.clone()) else { panic!() }; p.add(Does::Hole(app_doc::steps::Hole { head: Head::Sunk, spots: vec![Spot { x: (-20.0).into(), y: 12.0.into() }], ..h })); Ok(()) }).unwrap();
    d.go("wait 1000");
    d.s.f.app.go(here);
    d.go("wait 3000");
    let mut l = d.how_many();
    l.sort();
    assert_eq!(l, [("Project 1".to_string(), 1), ("Project 1, mirrored".to_string(), 1)]);
    // on a sheet they are two parts as well
    d.s.f.app.open_nest();
    d.go("wait 1500");
    let flats: Vec<(&str, usize)> = d.app().nests().unwrap().flats.iter().map(|f| (f.name.english(), f.count)).collect();
    assert!(flats.len() == 2 && flats.contains(&("Project 1, mirrored", 1)) && flats.contains(&("Project 1", 1)), "{flats:?}");
    d.s.f.app.close_nest();
    // and in the instructions nobody takes the wrong one
    d.s.f.app.open_howto();
    d.go("wait 2000");
    let mut l: Vec<String> = d.app().howto().and_then(|h| h.plan.as_ref()).unwrap_or_else(|| panic!("no instructions: {}", d.told())).world.units.iter().map(|u| u.name.clone()).collect();
    l.sort();
    assert_eq!(l, ["Project 1", "Project 1, mirrored"]);
    d.s.f.app.close_howto();
    d.s.f.app.asm_pick(Some(On::Many(d.asm_now().doc.manys[0].id)), false);
    d.go("wait 300");
    assert!(d.shows("Mirrored. It is a part of its own to make"));
    // or it is the same one after all, turned over
    d.go("click Use the same part; wait 1500");
    assert_eq!(d.how_many(), [("Project 1".to_string(), 2)]);
    assert!(d.shows("The same part, turned over") && d.shows("Mirror it for real"));

}

#[test]
fn another_part_takes_the_joints_of_the_old_one() {
    let (mut d, bore) = Desk::pinned("copies-swap");
    let here = d.app().here;
    // a shorter pin with a wide foot, whose origin is somewhere else
    d.s.f.app.new_part(); d.go("wait 300").tool("cylinder").go(&format!("type 18; key Tab; type {bore}; key Enter"));
    d.s.f.app.go(here);
    d.go("wait 500");
    let was = d.called("Part 2");
    let (axis, joints) = (d.place_of(was), d.asm_now().doc.mech.joints().to_vec());
    d.take_comp("Part 2").go("click Replace; wait 200");
    assert!(d.shows("With a part of this project"), "{}", d.told());
    d.go("click Part 4; wait 2000");
    assert!(d.shows("Its joint fits"), "{}", d.told());
    let now = d.called("Part 4");
    assert_eq!(now, was, "it is the same component, with another part");
    assert!((d.place_of(now) - axis).cross(Vec3::Z).norm() < 1e-6, "{:?} {axis:?}", d.place_of(now));
    let j = d.asm_now().doc.mech.joints();
    assert_eq!((j.len(), j[0].id, j[0].on, j[0].kind), (1, joints[0].id, true, joints[0].kind));
    assert!(d.asm_now().lost.is_empty() && d.asm_now().doc.mech.state().clash.is_none());
    // one step back is the old one again
    d.go("click Done; key Ctrl Z; wait 1500");
    assert_eq!((d.called("Part 2"), d.asm_now().doc.mech.joints()[0].a, d.asm_now().doc.mech.joints()[0].b), (was, joints[0].a, joints[0].b));
}

#[test]
fn what_does_not_fit_is_switched_off_and_named() {
    let (mut d, _) = Desk::pinned("copies-swap-bad");
    let here = d.app().here;
    d.s.f.app.new_part(); d.go("wait 300").tool("block").go("type 10; key Tab; type 20; key Tab; type 20; key Enter");
    d.s.f.app.go(here);
    d.go("wait 500");
    d.take_comp("Part 2").go("click Replace; wait 200; click Part 4; wait 2000");
    assert!(d.shows("0 of 1 joints fit") && d.shows("is switched off"), "{}", d.told());
    assert!(!d.asm_now().doc.mech.joints()[0].on);
    d.go("click Show; wait 300");
    assert!(d.asm_now().joint().is_some() && d.asm_now().swap.is_none());
}

#[test]
fn an_exchanged_screw_and_its_copies_sit_where_the_old_ones_did() {
    let mut d = Desk::plate("copies-screw", vec![hole(Fit::Clear, "M5", Head::None, &[(-20.0, 0.0), (0.0, 0.0), (20.0, 0.0)])]);
    d.go("type cap; wait 100; key Enter; wait 100").fill(-20.0, 0.0, 12.0);
    d.go("key Esc; key Esc; wait 300");
    let screw = d.a_norm();
    d.s.f.app.asm_pick(Some(On::Comp(screw)), false);
    d.go("wait 100; click Pattern; wait 1500");
    let copies: Vec<CompId> = d.asm_now().many().unwrap().copies().map(|c| c.1).filter(|c| d.app().norm_of(*c).unwrap().of == "iso4762").collect();
    let was: Vec<Vec3> = copies.iter().chain([&screw]).map(|c| d.place_of(*c)).collect();
    d.s.f.app.asm_pick(Some(On::Comp(screw)), false);
    d.go("wait 100; click Replace; wait 200; click Another size or kind; wait 200; click Another kind; wait 200; type hex bolt; wait 200; key Enter; wait 2500; click Done; wait 500");
    let names: Vec<String> = d.asm_now().doc.mech.components().iter().map(|c| c.name.clone()).collect();
    assert!(names.iter().all(|n| !n.starts_with("Cap screw")), "{names:?} {}", d.told());
    for (c, p) in copies.iter().chain([&screw]).zip(&was) { assert!(d.place_of(*c).dist(*p) < 1e-6, "{:?} {p:?}", d.place_of(*c)); }
    assert_eq!(d.how_many().iter().map(|l| l.1).max(), Some(3), "{:?}", d.how_many());
}

#[test]
fn around_a_round_part_and_along_an_edge_that_is_clicked() {
    // a disc with a small block on it, off its middle
    let mut d = Desk::new("copies-ring");
    d.go("click New project; key Enter").tool("cylinder").go("type 10; key Tab; type 100; key Enter");
    d.s.f.app.new_part();
    d.go("wait 300").tool("block").go("type 8; key Tab; type 10; key Tab; type 6; key Enter; wait 500");
    let block = d.app().here.unwrap();
    let disc = d.app().works.iter().find(|w| w.id != block).unwrap().id;
    d.s.f.app.new_assembly(Some(disc));
    d.go("wait 500");
    d.s.f.app.insert(block);
    d.go("wait 1500");
    let b = d.asm_now().comp().unwrap();
    d.s.f.app.asm_edit(|a| { a.mech.set_world(b, app_doc::app_joint::Place::shift(35.0, 0.0, 10.0)).map_err(|e| e.why)?; a.mech.set_ground(b, true).map_err(|e| e.why) }).unwrap();
    d.go("wait 500; click Pattern; wait 1500");
    let id = d.asm_now().many().unwrap().id;
    // it stands on nothing by a joint, so a row is as good a guess as any. Then around the disc
    d.go("click Circle; wait 1200");
    let ring = |d: &Desk| d.asm_now().doc.many(id).unwrap().copies().map(|c| d.place_of(c.1)).collect::<Vec<_>>();
    d.write_number(ANum::ManyN(id), "8");
    assert_eq!(ring(&d).len(), 7, "{}", d.told());
    // the axis: the rim of the disc
    let p = d.on(0.0, -50.0, 5.0);
    d.go(&format!("click Pick; wait 200; move {0} {1}; wait 100; click {0} {1}; wait 1500", p.x, p.y));
    assert!(d.asm_now().want.is_none(), "{}", d.told());
    for p in ring(&d) { assert!((p.x.hypot(p.y) - 35.0).abs() < 1e-6 && (p.z - 10.0).abs() < 1e-6, "{p:?}"); }
    assert_eq!(d.how_many().iter().map(|l| l.1).max(), Some(8));
    // half a circle, and level
    d.write_number(ANum::ManyAngle(id), "180").go("click They turn with the circle; wait 1200");
    let far = d.asm_now().doc.many(id).unwrap().copies().last().unwrap().1;
    let w = d.asm_now().doc.mech.world(far);
    assert!((w.at.x + 35.0).abs() < 1e-6 && w.angle_to(&app_doc::app_joint::Place::HOME) < 1e-6, "{w:?}");
    // one of them goes its own way
    d.s.f.app.asm_pick(Some(On::Comp(far)), false);
    d.go("wait 100");
    assert!(d.shows("A copy of"));
    d.go("click On its own; wait 1200");
    assert!(d.asm_now().doc.copy_of(far).is_none() && d.asm_now().doc.mech.component(far).is_some());
    // Esc lets go of a click that is waited for, and of nothing else
    d.s.f.app.asm_pick(None, false);
    d.go("wait 100; click Mirror; wait 200");
    assert!(d.shows("Click the part to mirror"));
    d.go("key Esc; wait 100");
    assert!(d.asm_now().want.is_none() && d.asm_now().doc.manys.len() == 1);
}

#[test]
fn a_bearing_of_another_size_sits_where_the_old_one_did() {
    let mut d = Desk::plate("copies-bearing", vec![]);
    d.go("type 608; wait 100; key Enter; wait 200; click Put it beside; wait 2000; key Esc; wait 300");
    let b = d.a_norm();
    // its middle on the top of the plate
    let (on, top) = { let a = d.asm_now(); (a.doc.mech.components()[0].id, Vec3::new(5.0, 3.0, 12.0)) };
    d.s.f.app.asm_edit(|a| { let c = app_doc::app_joint::Connector::new; a.mech.add(Kind::Turning.between(c(on, top, Vec3::Z, Vec3::X), c(b, Vec3::ZERO, Vec3::Z, Vec3::X)).name("Turns").flip(false)).map(|_| ()).map_err(|e| e.why) }).unwrap();
    d.s.f.app.asm_pick(Some(On::Comp(b)), false);
    let was = d.place_of(b);
    d.go("wait 300; click Replace; wait 200; click Another size or kind; wait 200; click Another kind; wait 200; type 6204; wait 200; key Enter; wait 2500; click Done; wait 500");
    assert!(d.place_of(b).dist(was) < 1e-9 && d.asm_now().doc.mech.joints()[0].on, "{:?}", d.place_of(b));
    assert!(d.asm_now().name(b).contains("6204"), "{}", d.asm_now().name(b).english());
}

#[test]
fn a_thousand_copies_stay_quick() {
    let mut d = Desk::new("copies-many");
    d.go("click New project; key Enter").tool("block").go("type 5; key Tab; type 8; key Tab; type 8; key Enter; wait 500");
    let id = d.app().here;
    d.s.f.app.new_assembly(id);
    d.go("wait 1000");
    d.take_comp("Project 1").go("click Pattern; wait 1000; click Rows side by side; wait 500");
    let id = d.asm_now().many().unwrap().id;
    let t = std::time::Instant::now();
    let ms = |what: &str, t: std::time::Instant| { let k = t.elapsed().as_secs_f64() * 1e3; println!("{what}: {k:.0} ms"); k };
    d.s.f.app.asm_set(ANum::ManyM(id), 25.0).unwrap();
    d.s.f.app.asm_set(ANum::ManyN(id), 40.0).unwrap();
    d.s.f.app.settle();
    ms("40 × 25", t);
    assert_eq!(d.asm_now().pieces.len(), 1000);
    let t = std::time::Instant::now();
    d.s.f.app.asm_set(ANum::ManyGap(id), 12.0).unwrap();
    d.s.f.app.settle();
    let gap = ms("another distance", t);
    let t = std::time::Instant::now();
    d.go("wait 16");
    ms("one picture", t);
    let t = std::time::Instant::now();
    d.s.f.app.asm_edit(|d| { d.leave_out(id, 7); Ok(()) });
    ms("one left out", t);
    d.go("wait 1500");
    assert_eq!(d.how_many()[0].1, 999);
    assert!(gap < 2500.0, "{gap}");
}

#[test]
fn a_nut_becomes_a_cap_screw_and_all_like_it_too() {
    let mut d = Desk::plate("copies-group", vec![hole(Fit::Clear, "M5", Head::None, &[(-20.0, 0.0), (20.0, 0.0)])]);
    d.go("type cap; wait 100; key Enter; wait 100").fill(-20.0, 0.0, 12.0).fill(20.0, 0.0, 12.0);
    d.go("key Esc; key Esc; wait 300");
    let nuts: Vec<CompId> = d.asm_now().doc.mech.components().iter().filter(|c| c.name.starts_with("Hex nut")).map(|c| c.id).collect();
    assert_eq!(nuts.len(), 2, "{}", d.told());
    let was: Vec<Vec3> = nuts.iter().map(|c| d.place_of(*c)).collect();
    let on = d.asm_now().doc.mech.joints().iter().filter(|j| j.on).count();
    let screws = d.how_many().iter().find(|l| l.0.starts_with("Cap screw")).unwrap().1;
    d.s.f.app.asm_pick(Some(On::Comp(nuts[0])), false);
    d.go("wait 100; click Replace; wait 200; click Another size or kind; wait 200; click Another kind; wait 200; type cap; wait 200; key Enter; wait 2500");
    // the sheet of the standard parts makes room for what came of the joints
    assert!(d.app().norms.is_none(), "{}", d.told());
    if d.shows("Replace that one too") { d.go("click Replace that one too; wait 2500"); }
    for (c, p) in nuts.iter().zip(&was) {
        assert!(d.asm_now().name(*c).starts_with("Cap screw"), "{}", d.asm_now().name(*c).english());
        // on the same axis, against the same face
        assert!((d.place_of(*c) - *p).cross(Vec3::Z).norm() < 1e-6, "{:?} {p:?}", d.place_of(*c));
    }
    assert_eq!(d.asm_now().doc.mech.joints().iter().filter(|j| j.on).count(), on, "{}", d.told());
    assert_eq!(d.how_many().iter().filter(|l| l.0.starts_with("Cap screw")).map(|l| l.1).sum::<usize>(), screws + 2, "{:?}", d.how_many());
}

#[test]
fn a_group_goes_in_a_row_and_comes_back_from_a_file() {
    let (mut d, _) = Desk::pinned("copies-grouped");
    let (p, q) = (d.called("Part 2"), d.called("Project 1"));
    d.s.f.app.asm_pick(Some(On::Comp(p)), false);
    d.s.f.app.asm_pick(Some(On::Comp(q)), true);
    d.s.f.app.group();
    d.go("wait 1000");
    let g = d.asm_now().doc.mech.components().iter().map(|c| c.id).find(|c| *d.asm_now().doc.of(*c) == app_doc::assembly::Of::Group).expect("no group");
    d.s.f.app.asm_pick(Some(On::Comp(g)), false);
    d.go("click Pattern; wait 1500");
    let id = d.asm_now().many().unwrap_or_else(|| panic!("{}", d.told())).id;
    d.write_number(ANum::ManyN(id), "4");
    let mut l: Vec<usize> = d.how_many().iter().map(|l| l.1).collect();
    l.sort_unstable();
    assert_eq!(l, [4, 4], "{:?} {}", d.how_many(), d.told());
    let text = d.app().project().write();
    let back = app_doc::file::Project::read(&text).unwrap();
    assert_eq!(back.write(), text);
}

#[test]
fn a_mirrored_copy_never_begins_inside_its_original() {
    let (mut d, _) = Desk::pinned("copies-side");
    // the pin stands on the plate, and the plate is what gets mirrored
    d.take_comp("Project 1").go("click Mirror; wait 2000");
    let (id, plate) = (d.asm_now().many().unwrap().id, d.called("Project 1"));
    for way in ["", "click Front back; wait 1500", "click Top down; wait 1500", "click Left right; wait 1500"] {
        if !way.is_empty() { d.go(way); }
        let copy = d.asm_now().doc.many(id).unwrap().copies().next().unwrap().1;
        let (a, b) = (d.asm_now().bounds(Some(plate)), d.asm_now().bounds(Some(copy)));
        let over = |lo: f64, hi: f64, lo2: f64, hi2: f64| hi.min(hi2) - lo.max(lo2) > 1e-6;
        assert!(!(over(a.min.x, a.max.x, b.min.x, b.max.x) && over(a.min.y, a.max.y, b.min.y, b.max.y) && over(a.min.z, a.max.z, b.min.z, b.max.z)), "{way}: {a:?} {b:?}");
    }
}

#[test]
fn a_cable_goes_along_to_the_part_that_is_put_in_place() {
    let (mut d, bore) = Desk::pinned("copies-swap-cable");
    let here = d.app().here;
    d.s.f.app.new_part(); d.go("wait 300").tool("cylinder").go(&format!("type 18; key Tab; type {bore}; key Enter"));
    d.s.f.app.go(here);
    d.go("wait 500");
    let (pin, plate) = (d.called("Part 2"), d.called("Project 1"));
    // from the end of the pin to the top of the plate
    let top = d.asm_now().bounds(Some(pin)).max.z;
    let (axis, flat) = (d.asm_now().bounds(Some(pin)).center(), d.asm_now().bounds(Some(plate)));
    let (p, q) = (d.on(axis.x, axis.y, top), d.on(flat.center().x, flat.min.y + 5.0, flat.max.z));
    d.go("key Esc; key C; wait 100");
    assert!(d.says("Where it begins"), "{}", d.told());
    d.go(&format!("move {0} {1}; click {0} {1}; move {2} {3}; click {2} {3}; wait 1500", p.x, p.y, q.x, q.y));
    assert_eq!(d.asm_now().doc.cables.len(), 1, "{p:?} {q:?} {}", d.told());
    let stop = |d: &Desk| d.asm_now().doc.cables.values().next().unwrap().stops.iter().find(|s| s.on == pin.number()).unwrap().clone();
    let was = stop(&d);
    d.take_comp("Part 2").go("click Replace; wait 200; click Part 4; wait 2500");
    assert!(d.shows("Its joint fits") && !d.shows("no such place"), "{}", d.told());
    let (a, now) = (d.asm_now(), stop(&d));
    let end = a.stop_at(&now);
    assert!((end.z - a.bounds(Some(pin)).max.z).abs() < 1e-6 && (end.x - axis.x).abs() < 1e-6 && (end.y - axis.y).abs() < 1e-6, "{end:?} {:?}", a.bounds(Some(pin)));
    assert!(now.grip.on.is_some() && now.grip != was.grip && a.cables.lost.is_empty());
    d.go("click Done; key Ctrl Z; wait 1500");
    assert_eq!(stop(&d), was);
}
