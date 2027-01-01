//! Motion links at the desk: a gearbox, a belt, a rack and a cam are put together with the pointer, and one part then drives the other.
use crate::asm::{Asm, On};
use crate::walk::Desk;
use app_doc::app_joint::{How, JointId, Kind, Link, LinkId, Val};
use kern_math::Vec3;

impl Desk {
    fn tied_up(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    fn links(&self) -> Vec<Link> { self.tied_up().doc.mech.links().to_vec() }
    /// How far a joint has gone, without the turns taken off.
    fn gone(&self, j: usize) -> f64 { self.tied_up().doc.mech.joints()[j].now() }
    fn dot(&self, name: &str, p: [f64; 3]) -> String {
        let a = self.tied_up();
        let c = a.doc.mech.components().iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no {name}")).id;
        let q = a.doc.mech.world(c).transform().point(Vec3::new(p[0], p[1], p[2]));
        let s = self.on(q.x, q.y, q.z);
        format!("{} {}", s.x, s.y)
    }
    /// Parts that are typed as lines, each one beside the other in the project: the last one is the frame that the others go on.
    fn of_lines(name: &str, parts: &[(&str, &[&str])]) -> Self {
        let mut d = Self::empty(name);
        for (i, (n, lines)) in parts.iter().enumerate() {
            if i > 0 { d.go("click plus#1; click Part; wait 300"); }
            d.go("key Ctrl K; type script; key Enter");
            for l in *lines { d.into_line(); if let crate::script::Answer::Bad(e) = d.line(l) { panic!("{n}: {l}: {e:?}"); } }
            d.go("key Esc; key Esc"); d.s.f.app.show_script(false); d.go("wait 500");
        }
        d
    }
    /// All of them in an assembly, the last one first.
    fn together(&mut self, n: usize) -> &mut Self {
        self.go(&format!("click plus#1; click Assembly with Part {n}; wait 500"));
        for i in 1..n { let name = if i == 1 { "Project 1".to_string() } else { format!("Part {i}") }; self.go(&format!("key I; click {name}#1; wait 800; key Esc")); }
        self.go("key Shift F; wait 1500")
    }
    /// J, a rim here, a rim there.
    #[track_caller]
    fn axle(&mut self, a: (&str, [f64; 3]), b: (&str, [f64; 3])) -> JointId {
        let n = self.tied_up().doc.mech.joints().len();
        self.go("key Esc; key Shift F; wait 1200; key J");
        for (name, p) in [a, b] { let s = self.dot(name, p); self.go(&format!("move {s}; click {s}; wait 300")); }
        self.go("wait 2000; key Esc; wait 100");
        let l = self.tied_up().doc.mech.joints();
        assert_eq!(l.len(), n + 1, "{a:?} {b:?} was not joined: {}", self.told());
        l[n].id
    }
    /// A joint of two edges slides along them. The part is turned over with the buttons of the joint until it stands the way it was drawn.
    fn slides(&mut self, j: JointId, name: &str) {
        if self.tied_up().doc.mech.joint(j).unwrap().kind != Kind::Sliding { self.s.f.app.joint_kind(j, Kind::Sliding); }
        for i in 0..8 {
            self.go("wait 1500");
            let a = self.tied_up();
            let t = a.doc.mech.world(a.doc.mech.components().iter().find(|c| c.name == name).unwrap().id).transform();
            if (t.direction(Vec3::X) - Vec3::X).norm() + (t.direction(Vec3::Z) - Vec3::Z).norm() < 1e-6 { return; }
            if i == 3 { self.s.f.app.joint_flip(j); } else { self.s.f.app.joint_quarter(j); }
        }
        panic!("{name} never stands upright");
    }
    /// L, the one that drives, the one it drives.
    #[track_caller]
    fn tie(&mut self, a: (&str, [f64; 3]), b: (&str, [f64; 3])) -> LinkId {
        self.go("key Esc; key Shift F; wait 1200; key L");
        assert!(self.says("Click the gear, pulley, pinion or cam that drives"), "{}", self.told());
        let s = self.dot(a.0, a.1);
        self.go(&format!("move {s}; click {s}; wait 100"));
        assert!(self.says("Now click the part it drives"));
        let s = self.dot(b.0, b.1);
        self.go(&format!("move {s}; click {s}; wait 3000"));
        let [On::Link(l)] = self.tied_up().sel[..] else { panic!("{a:?} does not drive {b:?}: {}", self.told()) };
        l
    }
    /// Types where a joint stands, the way the panel lets one.
    fn link_stand(&mut self, l: LinkId, v: f64) -> &mut Self {
        self.s.f.app.asm_pick(Some(On::Link(l)), false);
        self.go("wait 200");
        let j = self.tied_up().doc.mech.link_of(l).unwrap().from;
        let q = crate::asm::nums::ANum::Now(j.joint.number(), j.k);
        self.s.f.app.asm_set(q, v).unwrap();
        self.s.f.app.settle();
        self.go("wait 1500")
    }
    /// The project written and read again gives the same movement.
    fn kept(&self) {
        let t = self.app().project().write();
        let q = app_doc::Project::read(&t).unwrap();
        let a = q.items.iter().find_map(|i| if let app_doc::file::What::Assembly(a) = &i.what { Some(a) } else { None }).unwrap();
        let was = &self.tied_up().doc;
        assert_eq!((a.mech.to_text(), &a.drives), (was.mech.to_text(), &was.drives));
        assert_eq!(q.write(), t);
    }
    /// A picture to look at, where somebody asks for it.
    fn see(&mut self, name: &str) { if let Ok(d) = std::env::var("WALK_SHOTS") { self.go(&format!("shot {d}/{name}.png")); } }
    /// How far one and the other have come when the first one is led there.
    fn run_to(&mut self, l: LinkId, v: f64) -> (f64, f64) { self.link_stand(l, v); let l = self.tied_up().doc.mech.link_of(l).unwrap(); let of = |v: Val| self.tied_up().doc.mech.joint(v.joint).unwrap().now(); (of(l.from), of(l.to)) }
}

#[track_caller]
fn near(a: f64, b: f64, e: f64) { assert!((a - b).abs() <= e, "{a} is not {b}"); }
const TOP: f64 = 8.0;

/// Three wheels on a plate, each on its axle.
pub fn gearbox(name: &str) -> Desk {
    let mut d = Desk::of_lines(name, &[
        ("15", &["g=(gear(2,15,gap=0.1)-circle(4)).extrude(8)"]),
        ("30", &["g=(gear(2,30,gap=0.1)-circle(4)).extrude(8)"]),
        ("45", &["g=(gear(2,45,gap=0.1)-circle(4)).extrude(8)"]),
        ("Frame", &["b=box(230,110,6).at(40,0,0)", "b+=cylinder(d=8,h=10).at(0,0,6)", "b+=cylinder(d=8,h=10).at(45,0,6)", "b+=cylinder(d=8,h=10).at(120,0,6)"]),
    ]);
    d.together(4);
    d.see("gears-0");
    for (w, x) in [("Project 1", 0.0), ("Part 2", 45.0), ("Part 3", 120.0)] { d.axle((w, [4.0, 0.0, TOP]), ("Part 4", [x + 4.0, 0.0, 16.0])); }
    d.see("gears-1");
    d
}

#[test]
fn a_gearbox_with_three_wheels() {
    let mut d = gearbox("link-gears");
    let (a, b) = (d.tie(("Project 1", [9.0, 0.0, TOP]), ("Part 2", [20.0, 0.0, TOP])), d.tie(("Part 2", [20.0, 0.0, TOP]), ("Part 3", [30.0, 0.0, TOP])));
    d.see("gears-2");
    assert_eq!(d.links().iter().map(|l| l.how.clone()).collect::<Vec<_>>(), [How::Gears { a: 15.0, b: 30.0, teeth: true, inside: false }, How::Gears { a: 30.0, b: 45.0, teeth: true, inside: false }]);
    let (p, q) = d.run_to(a, 0.0);
    let last = |d: &Desk| d.gone(2);
    let r = last(&d);
    for v in [40.0, 360.0, 725.0, -10.0, -900.0, 0.0] {
        let (x, y) = d.run_to(a, v);
        near(x - p, v, 1e-6);
        near(y - q, -v / 2.0, 1e-6);
        near(last(&d) - r, v / 3.0, 1e-6);
        d.go("wait 1500; key Esc");
        assert!(d.says("No part runs into another"), "at {v}");
    }
    // the last one can be taken by hand as well, and the first goes three times as far
    let (x, z) = (d.gone(0), d.gone(2));
    d.run_to(b, 60.0);
    near((d.gone(0) - x) / (d.gone(2) - z), 3.0, 1e-6);
    d.kept();
    // undone, the link is gone, and comes back
    d.go("key Ctrl Z; key Ctrl Y; wait 1500");
    assert_eq!(d.links().len(), 2);
}

impl Desk {
    fn a_belt(name: &str) -> Self {
    let mut d = Desk::of_lines(name, &[
        ("Small", &["g=cylinder(d=20,h=8)", "g-=cylinder(d=8,h=8)"]),
        ("Large", &["g=cylinder(d=50,h=8)", "g-=cylinder(d=8,h=8)"]),
        ("Frame", &["b=box(180,80,6).at(40,0,0)", "b+=cylinder(d=8,h=10).at(0,0,6)", "b+=cylinder(d=8,h=10).at(80,0,6)"]),
    ]);
    d.together(3);
    for (w, x) in [("Project 1", 0.0), ("Part 2", 80.0)] { d.axle((w, [4.0, 0.0, TOP]), ("Part 3", [x + 4.0, 0.0, 16.0])); }
    d.tie(("Project 1", [7.0, 0.0, TOP]), ("Part 2", [15.0, 0.0, TOP]));
    d
    }
}
#[test]
fn a_belt_drive() {
    let mut d = Desk::a_belt("link-belt");
    let l = d.links()[0].id;
    d.see("belt");
    assert!(matches!(d.links()[0].how, How::Belt { crossed: false, .. }), "{:?}", d.links());
    let (p, q) = d.run_to(l, 0.0);
    for v in [90.0, 1000.0, -45.0, -720.0] { let (x, y) = d.run_to(l, v); near(x - p, v, 1e-6); near(y - q, v * 0.4, 1e-3); }
    // the belt is as long as the formula says: 2 √(c² - (R - r)²) + π (R + r) + 2 (R - r) asin((R - r) / c)
    let (c, r, s) = (80f64, 10f64, 25f64);
    near(d.tied_up().belt(l).unwrap(), 2.0 * (c * c - (s - r).powi(2)).sqrt() + std::f64::consts::PI * (r + s) + 2.0 * (s - r) * ((s - r) / c).asin(), 0.05);
    // laid crosswise it goes the other way
    d.s.f.app.link_turn(l);
    d.go("wait 1500");
    let (p, q) = d.run_to(l, 0.0);
    let (x, y) = d.run_to(l, 100.0);
    near((y - q) / (x - p), -0.4, 1e-4);
    d.kept();
}

impl Desk {
    /// A wheel with 15 teeth and a bar with 12.
    fn a_rack(name: &str) -> Self {
    // teeth of module 2 along the front of a bar, 12 of them, and a rail behind it
    let step = 2.0 * std::f64::consts::PI;
    let t = 20f64.to_radians().tan();
    let mut pts = vec!["[-50,25]".to_string(), "[-50,17.5]".into()];
    for k in -6..6 {
        let c = f64::from(k) * step + step / 2.0;
        for (x, y) in [(c - step / 4.0 - 2.5 * t + 0.05, 17.5), (c - step / 4.0 + 2.0 * t + 0.05, 13.0), (c + step / 4.0 - 2.0 * t - 0.05, 13.0), (c + step / 4.0 + 2.5 * t - 0.05, 17.5)] { pts.push(format!("[{x:.4},{y}]")); }
    }
    pts.extend(["[50,17.5]".into(), "[50,25]".into()]);
    let bar = format!("r=poly({}).extrude(8)", pts.join(","));
    let mut d = Desk::of_lines(name, &[
        ("Pinion", &["g=(gear(2,15,gap=0.1)-circle(4)).extrude(8)"]),
        ("Rack", &[&bar]),
        ("Frame", &["b=box(200,90,6)", "b+=cylinder(d=8,h=10).at(0,0,6)", "b+=box(200,8,10).at(0,29,6)"]),
    ]);
    d.together(3);
    d.axle(("Project 1", [4.0, 0.0, TOP]), ("Part 3", [4.0, 0.0, 16.0]));
    let j = d.axle(("Part 2", [0.0, 25.0, TOP]), ("Part 3", [0.0, 25.0, 16.0]));
    d.slides(j, "Part 2");
    d.see("rack-1");
    d.tie(("Project 1", [9.0, 0.0, TOP]), ("Part 2", [0.0, 22.0, TOP]));
    d
    }
}
#[test]
fn a_rack_and_its_pinion() {
    let step = 2.0 * std::f64::consts::PI;
    let mut d = Desk::a_rack("link-rack");
    let l = d.links()[0].id;
    d.see("rack-2");
    let How::Rack { turn } = d.links()[0].how else { panic!("{:?}", d.links()) };
    near(turn, 15.0 * step, 1e-3);
    let at = |d: &Desk| { let a = d.tied_up(); let c = a.doc.mech.components().iter().find(|c| c.name == "Part 2").unwrap().id; a.doc.mech.world(c).transform().point(Vec3::ZERO).x };
    let turned = |d: &Desk| { let a = d.tied_up(); let c = a.doc.mech.components().iter().find(|c| c.name == "Project 1").unwrap().id; let x = a.doc.mech.world(c).transform().direction(Vec3::X); x.y.atan2(x.x).to_degrees() };
    d.run_to(l, 0.0);
    let (zero, from) = (at(&d), turned(&d));
    // turned against the clock, the side of the wheel at the rack goes to the left
    for v in [30.0, 90.0, -60.0] { d.run_to(l, v); let w = turned(&d) - from; near(w.abs(), f64::abs(v), 1e-6); near(at(&d) - zero, -w / 360.0 * 15.0 * step, 1e-3); d.go("wait 1500; key Esc"); assert!(d.says("No part runs into another"), "at {v}"); }
    d.kept();
}

impl Desk {
    fn a_cam(name: &str) -> Self {
    let mut d = Desk::of_lines(name, &[
        ("Cam", &["c=cylinder(d=30,h=8).at(5,0,0)", "c-=cylinder(d=8,h=8)"]),
        ("Follower", &["f=box(10,40,8)"]),
        ("Frame", &["b=box(120,130,6).at(0,30,0)", "b+=cylinder(d=8,h=10).at(0,0,6)", "b+=box(8,50,10).at(9,55,6)"]),
    ]);
    d.together(3);
    d.axle(("Project 1", [4.0, 0.0, TOP]), ("Part 3", [4.0, 0.0, 16.0]));
    let j = d.axle(("Part 2", [5.0, 0.0, TOP]), ("Part 3", [5.0, 55.0, 16.0]));
    d.slides(j, "Part 2");
    d.see("cam-1");
    d.tie(("Project 1", [14.0, 0.0, TOP]), ("Part 2", [0.0, 0.0, TOP]));
    d
    }
    /// How low the follower stands.
    fn lift_low(&self) -> f64 {  let a = self.tied_up(); let c = a.doc.mech.components().iter().find(|c| c.name == "Part 2").unwrap().id; let t = a.doc.mech.world(c).transform(); [-20.0, 20.0].map(|y| t.point(Vec3::new(0.0, y, 0.0)).y).into_iter().fold(f64::MAX, f64::min)  }
    /// How high the middle of the cam stands above its axle.
    fn lift_lobe(&self) -> f64 {  let a = self.tied_up(); let c = a.doc.mech.components().iter().find(|c| c.name == "Project 1").unwrap().id; let t = a.doc.mech.world(c).transform(); let p = t.point(Vec3::new(5.0, 0.0, 0.0)) - t.point(Vec3::ZERO); p.y  }
}
#[test]
fn a_cam_and_its_follower() {
    let mut d = Desk::a_cam("link-cam");
    let l = d.links()[0].id;
    d.see("cam-2");
    assert!(matches!(d.links()[0].how, How::Cam(_)), "{:?}", d.links());
    // a round disc whose middle stands 5 beside the axle, against a flat face: 15 + 5 sin
    for v in [0.0, 33.0, 90.0, 200.0, 270.0, 400.0, -75.0] { d.run_to(l, v); near(d.lift_low(), 15.0 + d.lift_lobe(), 0.01); }
    d.kept();
}

/// In Simulate the rack falls along its rail and turns the pinion, as fast as the formula says, and the cam turns until its follower is down.
#[test]
fn they_drive_each_other_while_it_runs() {
    use app_doc::runs::Down;
    let mut d = Desk::a_rack("link-runs");
    let l = d.links()[0].clone();
    let both = |d: &Desk| (d.gone(0), d.gone(1));
    let volume = |d: &Desk, i: usize| { let id = d.app().project().items[i].id; d.app().works.iter().find(|w| w.id == id).unwrap().shown.iter().map(|s| s.solid.body.mass().unwrap().volume).sum::<f64>() };
    let (wheel, bar) = (volume(&d, 0), volume(&d, 1));
    d.s.f.app.asm_edit(|a| { a.runs.down = Down::Right; Ok(()) });
    let was = both(&d);
    d.go("click Simulate; wait 500; run 0.1");
    let now = both(&d);
    let t = d.app().run_time().unwrap().0;
    // both of one metal, the wheel as slow as a ring between its two radii
    let slow = 0.5 * (15.0f64.powi(2) + 4.0f64.powi(2)) / 15.0f64.powi(2);
    let free = 0.5 * 9806.65 * t * t * bar / (bar + wheel * slow);
    near(now.1 - was.1, free, 0.01 * free);
    near(now.1 - was.1, (now.0 - was.0) * l.ratio, 1e-6);
}
/// The spring is its own weight here: it presses the cam round until it is down, and never leaves it.
#[test]
fn a_follower_presses_its_cam_round() {
    use app_doc::runs::Down;
    let mut d = Desk::a_cam("link-cam-runs");
    d.s.f.app.asm_edit(|a| { a.runs.down = Down::Front; Ok(()) });
    let was = d.lift_low();
    d.go("click Simulate; wait 500");
    let mut least = was;
    for _ in 0..12 { d.go("run 0.02"); near(d.lift_low(), 15.0 + d.lift_lobe(), 0.02); least = least.min(d.lift_low()); }
    assert!(least < 10.6, "it only came from {was} to {least}: {}", d.told());
}

#[test]
fn poses_go_and_play_with_gears() {
    let mut d = Desk::a_belt("link-poses");
    let l = d.links()[0].id;
    d.go("key Esc");
    d.s.f.app.keep_pose();
    d.run_to(l, 150.0);
    d.s.f.app.keep_pose();
    assert_eq!(d.tied_up().doc.poses.len(), 2, "{}", d.told());
    d.s.f.app.go_pose(0);
    d.go("wait 3000");
    near(d.gone(0), 0.0, 1e-6);
    near(d.gone(1), 0.0, 1e-3);
    // over and over, there and back, so nobody may wait for it to end
    d.go("key Esc");
    d.s.f.app.play_poses();
    let mut far = 0.0f64;
    for _ in 0..40 { d.s.f.ahead += 100.0; d.s.f.tick(); near(d.gone(1), d.gone(0) * 0.4, 1e-3); far = far.max(d.gone(0)); }
    assert!(far > 100.0, "{far}");
}

#[test]
fn everything_about_a_link_is_on_the_screen() {
    let mut d = Desk::a_belt("link-panel");
    let id = d.links()[0].id;
    // a number that is typed counts, and the direction stays
    d.go("click 50#0; type 40; key Enter; wait 1500");
    assert!(matches!(d.links()[0].how, How::Belt { b: 40.0, crossed: false, .. }), "{:?} {}", d.links(), d.told());
    near(d.links()[0].ratio, 0.5, 1e-9);
    d.go("click Count them on the parts again; wait 2500");
    near(d.links()[0].ratio, 0.4, 1e-6);
    // another kind, and back
    d.go("click Belt or chain; click Any ratio; wait 1500");
    assert_eq!(d.links()[0].how, How::Plain);
    d.go("click 0.4#0; type 3; key Enter; wait 1500");
    near(d.links()[0].ratio, 3.0, 1e-9);
    d.go("click Any ratio#2; click Belt or chain; wait 2500");
    near(d.links()[0].ratio, 0.4, 1e-6);
    d.go("click The other way round; wait 1500");
    near(d.links()[0].ratio, -0.4, 1e-6);
    // off, and each one turns alone
    d.go("click Switch off; wait 1000");
    let was = d.gone(1);
    d.run_to(id, 77.0);
    near(d.gone(1), was, 1e-9);
    d.go("click Switch on; wait 1500");
    near((d.gone(1) - d.links()[0].offset) / d.gone(0), -0.4, 1e-6);
    d.go("key F2; type Main belt; key Enter; wait 200");
    assert_eq!(d.links()[0].name, "Main belt");
    assert!(d.says("Main belt"));
    // the wheel tells of it as well
    let s = d.dot("Part 2", [15.0, 0.0, TOP]);
    d.go(&format!("key Esc; key Shift F; wait 1500; click {s}; wait 200"));
    assert!(d.s.place("Main belt", 1).is_some());
    d.go("click Main belt#1; wait 200");
    d.see("chip");
    d.go("key Del; wait 500");
    assert!(d.links().is_empty() && d.tied_up().doc.drives.is_empty());
    d.go("key Ctrl Z; wait 1500");
    assert_eq!((d.links().len(), d.tied_up().doc.drives.len()), (1, 1));
}

#[test]
fn a_larger_wheel_turns_slower_by_itself() {
    let mut d = Desk::a_belt("link-grows");
    d.go("click The other way round; wait 1000");
    d.go("click 230 22; wait 500");
    d.s.f.app.show_script(true);
    d.go("wait 300").into_line();
    for l in ["g+=cylinder(d=80,h=8)", "g-=cylinder(d=8,h=8)"] { if let crate::script::Answer::Bad(e) = d.line(l) { panic!("{e:?}"); } }
    d.s.f.app.show_script(false);
    d.go("click Assembly; wait 4000");
    assert!(matches!(d.links()[0].how, How::Belt { b, .. } if (b - 80.0).abs() < 0.05), "{:?}", d.links());
    // and the way round that was chosen stays
    near(d.links()[0].ratio, -0.25, 1e-3);
}

#[test]
fn it_says_what_is_missing() {
    let mut d = Desk::of_lines("link-asks", &[("a", &["g=cylinder(d=20,h=8)", "g-=cylinder(d=8,h=8)"]), ("b", &["g=cylinder(d=50,h=8)", "g-=cylinder(d=8,h=8)"]), ("f", &["b=box(180,80,6).at(40,0,0)", "b+=cylinder(d=8,h=10).at(0,0,6)", "b+=cylinder(d=8,h=10).at(80,0,6)"])]);
    d.together(3);
    // nothing turns yet: no tool in the bar, and the key says what comes first
    assert!(!d.says("Motion link"));
    d.go("key L");
    assert!(d.told().contains("axle"), "{}", d.told());
    d.axle(("Project 1", [4.0, 0.0, TOP]), ("Part 3", [4.0, 0.0, 16.0]));
    d.axle(("Part 2", [4.0, 0.0, TOP]), ("Part 3", [84.0, 0.0, 16.0]));
    assert!(d.says("Motion link"));
    // the frame drives nothing, and both can still be chosen anew
    let (a, f, b) = (d.dot("Project 1", [7.0, 0.0, TOP]), d.dot("Part 3", [40.0, -30.0, 6.0]), d.dot("Part 2", [15.0, 0.0, TOP]));
    d.go(&format!("key L; click {f}; click {a}; wait 1500"));
    assert!(d.links().is_empty() && !d.told().is_empty());
    d.go("key Esc; key Esc");
    // both picked before
    d.go(&format!("click {a}; click {b} +shift; key L; wait 3000"));
    assert_eq!(d.links().len(), 1, "{}", d.told());
    assert!(d.tied_up().joining.is_none());
    // the same two once more make no second one
    d.go(&format!("key Esc; key L; click {b}; click {a}; wait 3000"));
    assert_eq!(d.links().len(), 1);
    // it is pulled round by hand, and the other one goes along
    let (x, y) = (d.gone(0), d.gone(1));
    let s = d.dot("Part 2", [0.0, -20.0, TOP]);
    d.go(&format!("key Esc; drag {s} 60 -10; wait 500"));
    let (x, y) = (d.gone(0) - x, d.gone(1) - y);
    assert!(y.abs() > 5.0, "it did not turn: {y}");
    near(y / x, 0.4, 1e-3);
}

#[test]
fn planets_in_a_circle_and_a_sun_with_other_teeth() {
    let mut d = Desk::of_lines("link-planets", &[
        ("15", &["g=(gear(2,15,gap=0.1)-circle(4)).extrude(8)"]),
        ("30", &["g=(gear(2,30,gap=0.1)-circle(4)).extrude(8)"]),
        ("Frame", &["b=box(170,170,6)", "b+=cylinder(d=8,h=10).at(0,0,6)", "b+=cylinder(d=8,h=10).at(45,0,6)"]),
        ("18", &["g=(gear(2,18,gap=0.1)-circle(4)).extrude(8)"]),
    ]);
    let frame = d.app().works.iter().find(|w| w.part.name == "Part 3").unwrap().id;
    d.s.f.app.go(Some(frame));
    d.go("wait 500");
    d.together(3);
    for (w, x) in [("Project 1", 0.0), ("Part 2", 45.0)] { d.axle((w, [4.0, 0.0, TOP]), ("Part 3", [x + 4.0, 0.0, 16.0])); }
    let l = d.tie(("Project 1", [9.0, 0.0, TOP]), ("Part 2", [20.0, 0.0, TOP]));
    let comp = |d: &Desk, n: &str| d.tied_up().doc.mech.components().iter().find(|c| c.name == n).unwrap().id;
    let (sun, planet) = (comp(&d, "Project 1"), comp(&d, "Part 2"));
    d.s.f.app.asm_pick(Some(On::Comp(planet)), false);
    d.go("wait 100; click Pattern; wait 1500; click Circle; wait 1500");
    let copies = |d: &Desk| -> Vec<_> { d.tied_up().doc.manys[0].copies().map(|c| c.1).collect() };
    let m = d.tied_up().doc.manys[0].id;
    d.s.f.app.asm_set(crate::asm::nums::ANum::ManyN(m), 3.0).unwrap();
    d.s.f.app.settle();
    d.go("wait 1500");
    let all: Vec<_> = std::iter::once(planet).chain(copies(&d)).collect();
    assert_eq!((all.len(), d.links().len()), (3, 3), "{}", d.told());
    let turned = |d: &Desk| -> Vec<f64> { all.iter().map(|c| { let j = d.tied_up().doc.mech.joints_of(*c).next().unwrap(); j.now() }).collect() };
    // only the one that was made by hand stands in the list
    assert!(!d.shows("Gears 2"), "{}", d.told());
    let was = turned(&d);
    d.run_to(l, 90.0);
    let (p, now) = (d.gone(0), turned(&d));
    for (a, b) in was.iter().zip(&now) { near((b - a).abs(), 45.0, 1e-6); }
    d.go("wait 1500; key Esc");
    assert!(d.says("No part runs into another"), "{p}: {}", d.told());
    d.kept();
    // a copy's link tells whose it is, and does not go by itself
    let k = d.links().iter().map(|l| l.id).find(|q| *q != l).unwrap();
    d.s.f.app.asm_pick(Some(On::Link(k)), false);
    d.go("wait 200");
    assert!(d.shows("It follows"), "{}", d.told());
    d.go("key Del; wait 300");
    assert_eq!(d.links().len(), 3);
    // another sun: its teeth are counted anew, for all three
    d.s.f.app.asm_pick(Some(On::Comp(sun)), false);
    d.go("wait 100; click Replace; wait 200; click Part 4; wait 5000");
    let how: Vec<How> = d.links().into_iter().map(|l| l.how).collect();
    assert_eq!(how, vec![How::Gears { a: 18.0, b: 30.0, teeth: true, inside: false }; 3], "{}", d.told());
    let was = turned(&d);
    d.run_to(l, 0.0);
    for (a, b) in was.iter().zip(&turned(&d)) { near((b - a).abs(), 90.0 * 18.0 / 30.0, 1e-6); }
}
