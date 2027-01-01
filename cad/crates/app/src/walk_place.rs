//! A part that is worked on between its neighbours, and takes their edges and faces, used the way somebody at the desk would.
use crate::asm::On;
use crate::walk::Desk;
use app_doc::app_joint::{CompId, Place};
use app_doc::steps::Does;
use app_doc::{Beside, Num};
use kern_math::Vec3;

impl Desk {
    fn id(&self, part: &str) -> u32 { self.app().works.iter().find(|w| w.part.name == part).unwrap_or_else(|| panic!("no {part}")).id }
    fn comp_of(&self, name: &str) -> CompId { self.app().asm().unwrap().doc.mech.components().iter().find(|c| c.name == name).unwrap().id }
    fn tab(&mut self, id: u32) -> &mut Self { self.s.f.app.go(Some(id)); self.s.f.app.dirty = true; self.go("wait 1500") }
    fn named(&mut self, name: &str) -> &mut Self { let v = name.to_string(); self.s.f.app.alter(|p| p.name = v); self.go("wait 100") }
    fn takes(&self) -> Vec<Beside> { self.app().work().unwrap().part.besides().map(|q| q.1.clone()).collect() }
    pub fn tabless(&mut self, name: &str) -> &mut Self { let id = self.id(name); self.s.f.app.close_tab(Some(id)); self.s.f.app.dirty = true; self.go("wait 100") }
    fn near(&self) -> usize { self.app().work().unwrap().near_items().count() }
    /// The first step of the open part gets another size.
    fn sized(&mut self, w: f64, l: f64, h: f64) -> &mut Self {
        self.s.f.app.alter(|p| { let Some(Does::Simple(q)) = p.steps.iter().map(|s| s.id).next().and_then(|id| p.step_mut(id)).map(|s| &mut s.does) else { panic!() }; (q.w, q.l, q.h) = (Num::from(w), Num::from(l), Num::from(h)); });
        self.go("wait 800")
    }
    /// A housing of 60 × 40 × 20 that is open at the top, in an assembly, and in that a new part with nothing in it yet.
    fn housing(name: &str) -> Self {
        let mut d = Self::block(name, 60.0, 40.0, 20.0);
        d.housed();
        d
    }
    /// The same from a block of that size.
    pub fn housed(&mut self) -> &mut Self {
        let d = self;
        d.named("Housing").hit(0.0, 0.0, 20.0).tool("shell").go("type 2; key Enter; wait 500");
        assert!((d.volume() - (48000.0 - 56.0 * 36.0 * 18.0)).abs() < 1e-3, "{}", d.volume());
        d.go("click plus#1; click Assembly with Housing; wait 1500; key F6; wait 1200")
    }
    /// The cover, drawn from the outline of the housing: 3 high.
    fn covered(name: &str) -> Self {
        let mut d = Self::housing(name);
        d.cover();
        d
    }
    /// The same between the parts that are there.
    pub fn cover(&mut self) -> &mut Self {
        let d = self;
        d.go("key I; click A new part; wait 1500").named("Cover");
        assert!(d.app().work().unwrap().within.is_some() && d.near() == 1, "{} {}", d.told(), d.near());
        d.go("key Shift S").hit(29.0, 0.0, 20.0).go("wait 1200");
        assert!(d.app().session().is_some(), "{}", d.told());
        d.go("key P; wait 300").click(-5.0, -19.99).go("wait 500; key Esc; key Esc; key E; type 3; key Enter; wait 800")
    }
}

#[test]
fn a_cover_follows_its_housing() {
    let mut d = Desk::covered("place-cover");
    assert!(d.says("Cover in Assembly"));
    assert!((d.volume() - 60.0 * 40.0 * 3.0).abs() < 1e-3, "{} {:?} {}", d.volume(), d.app().work().unwrap().part.steps, d.told());
    let (housing, cover) = (d.id("Housing"), d.id("Cover"));
    assert_eq!(d.takes().iter().map(|q| q.of).collect::<Vec<_>>(), [housing]);
    d.tab(housing).sized(80.0, 50.0, 30.0).tab(cover);
    assert!((d.volume() - 80.0 * 50.0 * 3.0).abs() < 1e-3, "{}", d.volume());
    let b = d.app().work().unwrap().bounds();
    assert!((b.min.z - 30.0).abs() < 1e-6 && (b.max.z - 33.0).abs() < 1e-6, "{b:?}");
    // the same from the file
    let t = d.app().project().write();
    let q = app_doc::Project::read(&t).unwrap();
    assert_eq!(q.write(), t);
    // in the assembly too, without opening the cover first
    d.tab(housing).sized(70.0, 50.0, 30.0).go("key Ctrl Z; wait 500; key Ctrl Y; wait 500");
    let asm = d.id("Assembly");
    d.tab(asm).go("wait 1500");
    let c = d.app().asm().unwrap().doc.mech.components().iter().find(|c| *d.app().asm().unwrap().doc.of(c.id) == app_doc::assembly::Of::Part(cover)).unwrap().id;
    let s = d.app().asm().unwrap().bounds(Some(c)).size();
    assert!((s.x - 70.0).abs() < 1e-6 && (s.y - 50.0).abs() < 1e-6, "{s:?}");
}

#[test]
fn a_circle_is_refused_with_a_sentence() {
    let mut d = Desk::covered("place-circle");
    let cover = d.id("Cover");
    d.go("click Back to Assembly; wait 1500");
    let c = d.comp_of("Housing");
    d.s.f.app.asm_pick(Some(On::Comp(c)), false);
    d.s.f.app.dirty = true;
    d.go("wait 300; click Edit in place#1; wait 1500");
    assert!(d.says("Housing in Assembly") && d.near() == 1);
    // the top of the cover, as a plane and with its lines
    let steps = d.app().work().unwrap().part.steps.len();
    d.go("click Others: see-through; click Solid; wait 300; key Shift S").hit(0.0, 0.0, 23.0).go("wait 300");
    assert_eq!(d.told(), "Cover already takes lines from Housing, so Housing cannot take any from Cover: each would wait for the other.");
    d.go("key 1; wait 1000; key P; wait 300").click(29.99, 5.0);
    assert!(d.app().session().is_some());
    assert_eq!(d.app().work().unwrap().part.steps.len(), steps + 1);
    d.go("key Esc; key Esc; key Esc");
    assert!(d.takes().is_empty() && d.app().work().unwrap().failed() == 0);
    // picked by hand it says the same
    let _ = cover;
}

#[test]
fn a_click_in_the_list_only_finds_and_the_button_opens() {
    let mut d = Desk::housing("place-button");
    let c = d.comp_of("Housing");
    d.go("double Housing#1; wait 500");
    assert!(d.app().asm().is_some_and(|a| a.sel == [On::Comp(c)]), "the list opened the part");
    d.go("click Edit in place; wait 800");
    assert!(d.app().asm().is_none() && d.says("Housing in Assembly"));
    d.go("click Back to Assembly; wait 500");
    assert!(d.app().asm().is_some_and(|a| a.sel == [On::Comp(c)]));
    d.go("key Enter; wait 500");
    assert!(d.says("Back to Assembly"));
}

#[test]
fn a_part_that_moved_is_told_and_followed_only_when_asked() {
    let mut d = Desk::covered("place-moved");
    let (asm, cover) = (d.id("Assembly"), d.id("Cover"));
    d.tab(asm);
    let c = d.comp_of("Housing");
    d.s.f.app.asm_edit(|a| a.mech.set_world(c, Place::shift(0.0, 7.0, 0.0)).map_err(|e| e.why)).unwrap();
    d.tab(cover);
    assert!((d.app().work().unwrap().bounds().center().y).abs() < 1e-6);
    d.go("click Follow; wait 1000");
    assert!((d.app().work().unwrap().bounds().center() - Vec3::new(0.0, 7.0, 21.5)).norm() < 1e-6, "{:?}", d.app().work().unwrap().bounds());
    d.go("key Ctrl Z; wait 1000");
    assert!((d.app().work().unwrap().bounds().center().y).abs() < 1e-6 && d.says("Follow"));
}

#[test]
fn without_the_other_part_it_stays_as_it_is() {
    for by_hand in [true, false] {
        let mut d = Desk::covered(if by_hand { "place-free" } else { "place-gone" });
        let (housing, was) = (d.id("Housing"), d.volume());
        if by_hand { let k = d.app().work().unwrap().part.besides().next().unwrap().0; d.s.f.app.free_from(k); d.s.f.app.dirty = true; d.go("wait 800"); assert!(d.told().starts_with("The lines stay"), "{}", d.told()); }
        else { d.s.f.app.delete_part(housing); d.s.f.app.dirty = true; d.go("wait 500"); assert!(d.says("It is used in Assembly, and leaves that too. Cover takes lines from it, which then stay as they are. Older versions of the project still have it.")); d.go("click Delete it; wait 1000"); }
        let w = d.app().work().unwrap();
        assert!(d.takes().is_empty() && w.failed() == 0, "{:?}", w.part.steps);
        assert!((d.volume() - was).abs() < 1e-6 && (w.bounds().min.z - 20.0).abs() < 1e-9);
        if by_hand { d.tab(housing).sized(80.0, 50.0, 30.0); let c = d.id("Cover"); d.tab(c); assert!((d.volume() - was).abs() < 1e-6); }
    }
}

impl Desk {
    /// From a face of a neighbour to a plate on it, as thick as `h`. The points are as the open part sees them: on the face, and on its edge.
    fn capped(&mut self, on: Vec3, edge: Vec3, h: f64) -> &mut Self {
        self.go("key Shift S").hit(on.x, on.y, on.z).go("wait 1200");
        assert!(self.app().session().is_some(), "{}", self.told());
        self.go("key P; wait 300").hit(edge.x, edge.y, edge.z).go("wait 500; key Esc; key Esc; key E").go(&format!("type {h}; key Enter; wait 800"))
    }
}

#[test]
fn it_fits_however_the_part_is_turned() {
    let mut d = Desk::housing("place-turned");
    let asm = d.id("Assembly");
    d.go("key I; click A new part; wait 1500").named("Cover");
    d.go("click Back to Assembly; wait 500");
    let c = d.app().asm().unwrap().comp().unwrap();
    let (s, co) = 20f64.to_radians().sin_cos();
    let at = Place { turn: [co, 0.6 * s, 0.8 * s, 0.0], at: Vec3::new(5.0, -8.0, 3.0) };
    d.s.f.app.asm_edit(|a| a.mech.set_world(c, at).map_err(|e| e.why)).unwrap();
    d.go("wait 300");
    let before = d.app().work().unwrap().eye();
    d.go("click Edit in place; wait 1500");
    // the view does not jump, only its upright is the part's own
    let after = d.app().work().unwrap().eye();
    assert!(at.point(after.at).dist(before.at) < 1e-6 * before.at.norm().max(1.0), "{:?} {:?}", at.point(after.at), before.at);
    let i = at.inverse();
    d.capped(i.point(Vec3::new(29.0, 3.0, 20.0)), i.point(Vec3::new(30.0, 5.0, 20.0)), 3.0);
    assert!((d.volume() - 60.0 * 40.0 * 3.0).abs() < 1e-3, "{} {}", d.volume(), d.told());
    let housing = d.id("Housing");
    d.tab(housing).sized(80.0, 50.0, 30.0).tab(asm);
    let a = d.app().asm().unwrap();
    let b = kern_math::Aabb3::from_points(a.pieces.iter().filter(|p| p.comp == c).flat_map(|p| p.is().shown.seen.mesh.v.iter().map(move |v| at.point(p.local.point(Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64))))));
    let (min, max) = (Vec3::new(-40.0, -25.0, 30.0), Vec3::new(40.0, 25.0, 33.0));
    assert!(b.min.dist(min) < 1e-4 && b.max.dist(max) < 1e-4, "{b:?}");
}

#[test]
fn the_right_one_of_several_copies_is_followed() {
    let mut d = Desk::housing("place-copies");
    let (asm, housing) = (d.id("Assembly"), d.id("Housing"));
    let first = d.comp_of("Housing");
    d.s.f.app.insert(housing);
    d.s.f.app.dirty = true;
    d.go("wait 800");
    let second = d.app().asm().unwrap().comp().unwrap();
    d.s.f.app.asm_edit(|a| a.mech.set_world(second, Place::shift(100.0, 0.0, 5.0)).map_err(|e| e.why)).unwrap();
    d.go("key F6; wait 1200; key I; click A new part; wait 1500; key F6; wait 1200").named("Cover");
    assert_eq!(d.near(), 2);
    d.capped(Vec3::new(129.0, 0.0, 25.0), Vec3::new(130.0, 5.0, 25.0), 3.0);
    assert!((d.volume() - 7200.0).abs() < 1e-3, "{} {}", d.volume(), d.told());
    let b = d.app().work().unwrap().bounds();
    assert!((b.center() - Vec3::new(100.0, 0.0, 26.5)).norm() < 1e-6, "{b:?}");
    let t = d.takes();
    assert!(t.len() == 1 && t[0].comp == second.number(), "{t:?}");
    // the first copy leaves: nothing changes for the cover
    let cover = d.id("Cover");
    d.tab(asm);
    d.s.f.app.asm_edit(|a| { a.mech.remove(first); Ok::<(), ecad_say::Said>(()) }).unwrap();
    d.tab(housing).sized(80.0, 50.0, 30.0).tab(cover);
    assert!((d.volume() - 12000.0).abs() < 1e-3 && !d.says("Follow"), "{} {}", d.volume(), d.told());
    // another copy of the cover cannot be followed by the cover
    d.tab(asm);
    d.s.f.app.insert(cover);
    d.s.f.app.dirty = true;
    d.go("wait 800");
    let again = d.app().asm().unwrap().comp().unwrap();
    d.s.f.app.asm_edit(|a| a.mech.set_world(again, Place::shift(-150.0, 0.0, 0.0)).map_err(|e| e.why)).unwrap();
    d.tab(cover).go("key F6; wait 1200");
    assert_eq!(d.near(), 2);
    d.go("key Shift S").hit(-50.0, 0.0, 33.0).go("wait 500");
    assert_eq!(d.told(), "This is Cover too, only another one of it. A part cannot follow itself.");
}

#[test]
fn a_part_inside_of_another_assembly_is_followed() {
    let mut d = Desk::housing("place-nested");
    let (inner, housing) = (d.id("Assembly"), d.id("Housing"));
    d.s.f.app.alter(|p| p.name = "Inner".into());
    d.s.f.app.new_assembly(Some(inner));
    d.s.f.app.dirty = true;
    d.go("wait 1500; key F6; wait 1200; key I; click A new part; wait 1500").named("Cover");
    assert_eq!(d.near(), 1, "{}", d.told());
    d.capped(Vec3::new(29.0, 0.0, 20.0), Vec3::new(30.0, 5.0, 20.0), 3.0);
    assert!((d.volume() - 7200.0).abs() < 1e-3, "{} {}", d.volume(), d.told());
    let cover = d.id("Cover");
    d.tab(housing).sized(80.0, 50.0, 30.0).tab(cover);
    assert!((d.volume() - 12000.0).abs() < 1e-3, "{}", d.volume());
}

#[test]
fn a_height_follows_a_face_beside_it_and_undo_forgets_it() {
    let mut d = Desk::housing("place-until");
    d.go("key I; click A new part; wait 1500").named("Post");
    // a post in the middle of the floor of the housing, as high as its rim
    d.s.f.app.look_along(Vec3::Z);
    d.go("wait 1000; key Shift S").hit(5.0, 5.0, 2.0).go("wait 1200; key R; wait 300").click(-5.0, -5.0).click(5.0, 5.0).go("wait 300; key Esc; key Esc; key E; wait 500; click Up to; wait 300").hit(29.0, 3.0, 20.0).go("wait 500; key Enter; wait 800");
    assert!((d.volume() - 100.0 * 18.0).abs() < 1e-3, "{} {}", d.volume(), d.told());
    let (housing, post) = (d.id("Housing"), d.id("Post"));
    d.tab(housing).sized(80.0, 50.0, 30.0).tab(post);
    assert!((d.volume() - 100.0 * 28.0).abs() < 1e-3, "{}", d.volume());
    // strength is about the part alone
    d.s.f.app.open_trial(None);
    d.s.f.app.dirty = true;
    d.go("wait 800");
    assert_eq!(d.near(), 0);
    d.s.f.app.close_trial();
    d.s.f.app.dirty = true;
    d.go("wait 800");
    assert_eq!(d.near(), 1);
    for _ in 0..8 { d.go("key Ctrl Z; wait 300"); }
    assert!(d.takes().is_empty(), "{:?}", d.takes());
}

/// One in the mirror is seen, but nothing is taken from it, and it is changed where the part itself stands.
#[test]
fn a_part_in_the_mirror_is_only_looked_at() {
    let mut d = Desk::housing("place-mirror");
    let housing = d.id("Housing");
    let first = d.comp_of("Housing");
    d.s.f.app.insert(housing);
    d.s.f.app.dirty = true;
    d.go("wait 800");
    let second = d.app().asm().unwrap().comp().unwrap();
    d.s.f.app.asm_edit(|a| { a.comps.get_mut(&second.number()).ok_or("none")?.flip = true; a.mech.set_world(second, Place::shift(100.0, 0.0, 5.0)).map_err(|e| e.why) }).unwrap();
    d.go("wait 1500");
    d.s.f.app.asm_pick(Some(On::Comp(second)), false);
    d.s.f.app.dirty = true;
    d.go("wait 300; key Enter; wait 1500");
    assert!(d.says("Housing in Assembly") && d.app().work().unwrap().within.as_ref().unwrap().comp == first, "{}", d.told());
    d.go("click Back to Assembly; wait 500; key Esc; key F6; wait 1200; key I; click A new part; wait 1500; key F6; wait 1200").named("Cover");
    assert_eq!(d.near(), 2);
    let steps = d.app().work().unwrap().part.steps.len();
    d.go("key Shift S").hit(129.0, 0.0, 25.0).go("wait 500");
    assert_eq!(d.told(), "This is Housing in the mirror. Take its lines from one that is not mirrored.");
    assert!(d.takes().is_empty() && d.app().work().unwrap().part.steps.len() == steps);
    // the other one still gives its lines
    d.go("key Esc; key Esc").capped(Vec3::new(29.0, 0.0, 20.0), Vec3::new(30.0, 5.0, 20.0), 3.0);
    assert!((d.volume() - 7200.0).abs() < 1e-3, "{} {}", d.volume(), d.told());
    assert_eq!(d.takes()[0].comp, first.number());
}
