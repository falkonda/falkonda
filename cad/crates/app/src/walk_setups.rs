//! Variants of an assembly, and the same assembly twice in another one, each in a position of its own.
use crate::asm::{Asm, On};
use crate::walk::Desk;
use app_doc::Part;
use app_doc::app_joint::{CompId, Connector, Kind, Place, Vec3};
use app_doc::assembly::{Assembly, Comp, Of};
use app_doc::steps::*;

fn bar(name: &str, h: f64) -> Part { let mut p = Part::new(name); p.add(Does::Simple(Simple { w: 8.0.into(), l: 8.0.into(), h: h.into(), ..Default::default() })); p }
fn of(part: u32) -> Comp { Comp { of: Of::Part(part), ..Comp::default() } }

impl Desk {
    fn put_up(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    fn comp_named(&self, name: &str) -> CompId { self.put_up().doc.mech.components().iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no {name}")).id }
    fn grams(&self) -> f64 { self.put_up().mass(None).1 }
    /// A foot with an arm that turns on it, and two poses.
    fn with_arm(name: &str) -> (Self, u32, u32) {
        let mut d = Self::empty(name);
        let app = &mut d.s.f.app;
        let (foot, arm) = (app.add_work(bar("Foot", 10.0)), app.add_work(bar("Long", 60.0)));
        let mut a = Assembly::new("Arm");
        let f = a.insert("Foot", of(foot), Place::HOME);
        let l = a.insert("Long", of(arm), Place::shift(0.0, 0.0, 20.0));
        a.mech.tie(Kind::Turning.between(Connector::new(f, Vec3::new(0.0, 0.0, 20.0), Vec3::Y, Vec3::X), Connector::new(l, Vec3::ZERO, Vec3::Y, Vec3::X)).flip(false).name("Elbow").limits(-90.0, 90.0)).unwrap();
        a.poses.push(app_doc::assembly::Pose { name: "Up".into(), ..a.pose("") });
        let j = a.mech.joints()[0].id;
        let mut down = a.pose("Down");
        down.at.insert((j.number(), 0), 90.0);
        a.poses.push(down);
        let id = app.add_assembly(a);
        (d, id, j.number())
    }
    /// Where the top of an arm is in the world: that of the long piece in this component.
    fn top(&self, c: CompId) -> Vec3 {
        let a = self.put_up();
        let p = a.pieces.iter().find(|p| p.comp == c && p.path == [2]).expect("no long piece");
        p.local.then(&a.doc.mech.world(c).transform()).point(Vec3::new(0.0, 0.0, 60.0))
    }
}

#[test]
fn each_copy_stands_in_its_own_position() {
    let (mut d, arm, j) = Desk::with_arm("setups-stand");
    let app = &mut d.s.f.app;
    let ball = app.add_work(bar("Hand", 5.0));
    let mut a = Assembly::new("Robot");
    let nest = Comp { of: Of::Assembly(arm), ..Comp::default() };
    let (l, r) = (a.insert("Left arm", nest.clone(), Place::HOME), a.insert("Right arm", nest, Place::shift(100.0, 0.0, 0.0)));
    a.mech.set_ground(r, true).unwrap();
    a.insert("Hand", of(ball), Place::shift(0.0, 50.0, 0.0));
    let id = app.add_assembly(a);
    app.go(Some(id));
    d.go("wait 1500; key Shift F; wait 1500");
    let near = |p: Vec3, x: f64, y: f64, z: f64| assert!(p.dist(Vec3::new(x, y, z)) < 1e-6, "{p:?}, not {x} {y} {z}");
    near(d.top(l), 0.0, 0.0, 80.0);
    near(d.top(r), 100.0, 0.0, 80.0);

    // the hand is joined to the end of the left arm, with the pointer
    let (up, hand) = (d.on(0.0, 0.0, 80.0), d.on(0.0, 50.0, 5.0));
    d.go(&format!("key J; move {} {}; click {} {}; wait 300; move {} {}; click {} {}; wait 2000; key Esc; wait 300", up.x, up.y, up.x, up.y, hand.x, hand.y, hand.x, hand.y));
    let h = d.comp_named("Hand");
    assert_eq!(d.put_up().doc.mech.joints().len(), 1, "{}", d.told());
    assert!(d.put_up().doc.grips.values().next().unwrap().iter().any(|g| g.inner == [2]), "{:?}", d.put_up().doc.grips);
    let on_it = |d: &Desk| { let q = d.put_up().doc.mech.world(h).transform(); d.top(l).dist(q.point(Vec3::new(0.0, 0.0, 5.0))).min(d.top(l).dist(q.point(Vec3::ZERO))) };
    assert!(on_it(&d) < 1e-6, "{}", on_it(&d));

    // the panel of the arm has the poses of the arm
    d.s.f.app.asm_pick(Some(On::Comp(l)), false);
    d.go("wait 100");
    assert!(d.says("Position") && d.says("Elbow"));
    d.go("click As in Arm; click Down; wait 800");
    near(d.top(l), 60.0, 0.0, 20.0);
    near(d.top(r), 100.0, 0.0, 80.0);
    assert!(on_it(&d) < 1e-6, "the hand does not come along: {}", on_it(&d));
    assert!(d.says("Down"));
    // a number of its own, and further than it can go
    d.s.f.app.stand_in(l.number(), j, 0, -30.0).unwrap();
    d.s.f.app.settle();
    d.go("wait 300");
    assert!(d.says("Its own") && on_it(&d) < 1e-6);
    near(d.top(l), -30.0, 0.0, 20.0 + 60.0 * 30f64.to_radians().cos());
    d.s.f.app.stand_in(l.number(), j, 0, -200.0).unwrap();
    d.s.f.app.settle();
    near(d.top(l), -60.0, 0.0, 20.0);
    d.go("key Ctrl Z; key Ctrl Z; wait 300");
    near(d.top(l), 60.0, 0.0, 20.0);
    assert!(on_it(&d) < 1e-6);
    // moving the arm by itself moves only the copy that goes along with it
    d.s.f.app.go(Some(arm));
    d.s.f.app.go_pose(1);
    d.go("wait 2500");
    d.s.f.app.go(Some(id));
    d.go("wait 800");
    near(d.top(r), 160.0, 0.0, 20.0);
    // and it is all there in the file
    let t = d.app().project().write();
    assert!(t.starts_with("(cad-project 67 "));
    assert_eq!(app_doc::file::Project::read(&t).unwrap(), d.app().project());
}

#[test]
fn a_variant_leaves_parts_out_and_changes_sizes() {
    let (mut d, arm, _) = Desk::with_arm("setups-variants");
    let app = &mut d.s.f.app;
    let mut post = bar("Post", 30.0);
    post.add_variant(None);
    let post = app.add_work(post);
    let mut a = Assembly::new("Stand");
    a.insert("Base", of(post), Place::HOME);
    a.insert("Cover", of(post), Place::shift(40.0, 0.0, 0.0));
    a.insert("Arm", Comp { of: Of::Assembly(arm), ..Comp::default() }, Place::shift(-40.0, 0.0, 0.0));
    let id = app.add_assembly(a);
    app.go(Some(id));
    d.go("wait 1500; key Shift F; wait 1500");
    let all = d.put_up().pieces.len();
    assert_eq!(all, 4);
    let heavy = d.grams();
    // found on the screen: the plus beside Variants, then a part is left out with the right button
    assert!(d.says("Variants"));
    d.s.f.app.setup_add(None);
    d.go("wait 100; type Without cover; key Enter; wait 100");
    assert_eq!(d.put_up().doc.setups.iter().map(|s| s.name.clone()).collect::<Vec<_>>(), ["Standard", "Without cover"]);
    d.go("right Cover; click Leave out of this variant; wait 500");
    assert_eq!(d.put_up().pieces.len(), all - 1, "{}", d.told());
    assert!(d.says("left out") && d.says("without 1"));
    assert!(heavy == 0.0 || d.grams() < heavy);
    assert_eq!(d.app().asm_lines().iter().map(|l| l.count).sum::<usize>(), 3);
    // and the base has another size in it
    let base = d.comp_named("Base");
    d.s.f.app.asm_pick(Some(On::Comp(base)), false);
    d.go("wait 100; click As the part; click Variant 2; wait 800");
    assert_eq!(d.put_up().doc.comp(base).row, Some(1));
    // the other one still has the cover and the usual base
    d.go("key Esc; click Standard; wait 500");
    assert_eq!(d.put_up().doc.comp(base).row, None);
    assert_eq!((d.put_up().pieces.len(), d.app().asm_lines().iter().map(|l| l.count).sum::<usize>()), (all, 4));
    d.go("key Ctrl Z; wait 500");
    assert_eq!((d.put_up().pieces.len(), d.put_up().doc.comp(base).row), (all - 1, Some(1)));
    d.go("key Ctrl Z; key Ctrl Z; wait 500");
    assert_eq!(d.put_up().pieces.len(), all);
    d.go("key Ctrl Y; key Ctrl Y; wait 500");

    // around it stands another assembly, which shows one of each
    let mut b = Assembly::new("Hall");
    let one = b.insert("One", Comp { of: Of::Assembly(id), setup: Some(1), ..Comp::default() }, Place::HOME);
    b.insert("Two", Comp { of: Of::Assembly(id), setup: Some(2), ..Comp::default() }, Place::shift(0.0, 100.0, 0.0));
    let b = d.s.f.app.add_assembly(b);
    d.s.f.app.go(Some(b));
    d.go("wait 1500");
    let n = |d: &Desk, c: CompId| d.put_up().pieces.iter().filter(|p| p.comp == c).count();
    let two = d.comp_named("Two");
    assert_eq!((n(&d, one), n(&d, two)), (4, 3));
    assert_eq!(d.app().asm_lines().iter().map(|l| l.count).sum::<usize>(), 7);
    d.s.f.app.asm_pick(Some(On::Comp(one)), false);
    d.go("wait 100; click Standard; click Without cover; wait 500");
    assert_eq!((n(&d, one), n(&d, two)), (3, 3));
}

#[test]
fn hidden_parts_are_built_last() {
    let mut d = Desk::empty("setups-last");
    let app = &mut d.s.f.app;
    let ids: Vec<u32> = (0..30).map(|i| app.add_work(bar(&format!("B{i}"), 10.0 + f64::from(i)))).collect();
    let mut a = Assembly::new("Box");
    for (i, p) in ids.iter().enumerate() { a.insert(&format!("B{i}"), Comp { hide: i < 20, out: i == 29, ..of(*p) }, Place::shift(i as f64 * 20.0, 0.0, 0.0)); }
    let id = app.add_assembly(a);
    app.go(Some(id));
    let have = |d: &Desk, r: std::ops::Range<usize>| ids[r].iter().filter(|p| d.app().shapes.done.contains_key(&(**p, None, false))).count();
    let mut seen = false;
    for _ in 0..3000 {
        let _ = d.s.f.tick();
        if have(&d, 20..29) < 9 { assert!(have(&d, 0..20) <= 8, "hidden ones came first"); } else { seen = true; if have(&d, 0..20) == 20 { break; } }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(seen && have(&d, 0..20) == 20 && have(&d, 29..30) == 0);
    assert!(d.app().shapes_ready());
}
