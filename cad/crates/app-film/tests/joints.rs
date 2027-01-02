//! Joints in a script: what they look up on the bodies, how they move in a film, how near things come, and the project they become.
use app_film::{Ran, run};
use kern_math::Vec3;
use kern_script::{Options, Runner};

/// An arm on a pin through the origin, and a stop that it runs into from above.
const ARM: &str = "base=box(60,60,10).at(z=-10)-cylinder(5,30).at(z=-20)\npin=cylinder(4.9,30).at(z=-15)\narm=box(90,16,8).at(x=35,z=2)-cylinder(5,20).at(z=-3)\nstop=box(10,10,20).at(x=0,y=50)\n";
fn ran(src: &str) -> Ran { run(&mut Runner::new(kern_occt::Occt), src, &Options::default()) }
#[track_caller]
fn good(more: &str) -> Ran { let r = ran(&format!("{ARM}{more}")); assert!(r.report.ok(), "{}", r.report); r }
#[track_caller]
fn wrong(more: &str, says: &str) { let r = ran(&format!("{ARM}{more}")); let t = r.report.to_string(); assert!(!r.report.ok() && t.contains(says), "{t}"); assert!(r.jobs.is_empty() && r.saves.is_empty()); }

#[test]
fn a_joint_moves_in_a_film() {
    let r = good("j=join([arm,pin],base,\"turns\",min=0,max=120)\nscene(2)\nanimate(j,to=90,end=1)\nscene(1)\nfilm([base,arm,pin,stop],\"x.mp4\")");
    let m = r.jobs[0].moves(&r.report.given).unwrap().unwrap();
    // it found its axis by itself: the pin in its hole
    let (arm, pin) = (r.jobs[0].bodies.iter().position(|b| b.name.as_deref() == Some("arm")).unwrap(), 2);
    let at = |i: usize, s: usize, t: f64, long: f64| m.motion.at(s, t, long, app_doc::Body { step: i as u32 + 1, piece: 0 });
    let p = at(arm, 0, 1.0, 2.0).unwrap().point(Vec3::new(75.0, 0.0, 5.0));
    assert!((p - Vec3::new(0.0, 75.0, 5.0)).norm() < 1e-6, "{p:?}");
    let p = at(arm, 1, 0.5, 1.0).unwrap().point(Vec3::new(75.0, 0.0, 5.0));
    assert!((p - Vec3::new(0.0, 75.0, 5.0)).norm() < 1e-6, "it stays there: {p:?}");
    assert!(at(pin, 0, 1.0, 2.0).is_some() && at(0, 0, 1.0, 2.0).is_none() && at(3, 0, 1.0, 2.0).is_none());
}

#[test]
fn a_ready_film_shows_the_movement_by_itself() {
    let r = good("j=join([arm,pin],base,\"turns\",min=0,max=60)\ndrive(j,30)\nfilm([base,arm,pin],\"x.mp4\")\npicture([base,arm,pin],\"x.png\",size=[32,32],quality=\"draft\")");
    let m = r.jobs[0].moves(&r.report.given).unwrap().unwrap();
    assert!(!m.motion.is_empty());
    // it stands where drive has put it, in the picture as well
    let p = m.stand[1].point(Vec3::new(75.0, 0.0, 5.0));
    assert!((p - Vec3::new(75.0 * 30f64.to_radians().cos(), 37.5, 5.0)).norm() < 1e-6, "{p:?}");
    assert!(r.jobs[1].begin(&r.report.given, 1, 1).is_ok());
}

#[test]
fn distances_on_the_way_are_found() {
    let r = good("j=join([arm,pin],base,\"turns\")\nclearance(j,60,what=[base,arm,pin,stop],steps=60)");
    let t = r.report.to_string();
    // the arm's upper side is 8 above its middle, the stop's corner at (5,45): so far it may turn
    let free = 45f64.atan2(5.0).to_degrees() - (8.0 / 45f64.hypot(5.0)).asin().to_degrees();
    assert!(free > 60.0 && t.contains("nothing touches"), "{t}");
    let d = { let (s, c) = 60f64.to_radians().sin_cos(); 45.0 * c - 5.0 * s - 8.0 };
    assert!(t.contains(&format!("arm and stop: {} mm at 60°", (d * 100.0).round() / 100.0)), "{d} {t}");
    let t = good("j=join([arm,pin],base,\"turns\")\nclearance(j,90,what=[base,arm,pin,stop])").report.to_string();
    assert!(t.contains("1 pair run into each other") && t.contains("arm runs") && t.contains("into stop"), "{t}");
    wrong("j=join([arm,pin],base,\"turns\")\nclearance(j,90,what=[base,arm,stop],gap=1)", "come nearer than 1 mm");
}

#[test]
fn gears_follow_each_other() {
    let r = ran("base=box(100,40,4).at(z=-4)\na=cylinder(10,5)\nb=cylinder(20,5).at(x=30)\nj=join(a,base,\"turns\",at=[0,0,0])\nk=join(b,base,\"turns\",at=[30,0,0])\ncouple(j,k,-0.5)\nscene(1)\nanimate(j,to=180)\nfilm([base,a,b],\"x.mp4\")");
    assert!(r.report.ok(), "{}", r.report);
    let m = r.jobs[0].moves(&r.report.given).unwrap().unwrap();
    let p = m.motion.at(0, 1.0, 1.0, app_doc::Body { step: 3, piece: 0 }).unwrap().point(Vec3::new(50.0, 0.0, 0.0));
    assert!((p - Vec3::new(30.0, -20.0, 0.0)).norm() < 1e-6, "{p:?}");
}

#[test]
fn it_becomes_a_project_that_the_app_opens() {
    let r = good("screws=[cylinder(2,12).at(p[0],p[1],-12) for p in [[-25,-25],[25,-25],[25,25]]]\nlook(arm,\"blue anodised\")\nj=join([arm,pin],base,\"turns\",min=0,max=90,name=\"Hinge\")\njoin(screws,base)\ndrive(j,45)\nassembly([base,arm,pin,screws],\"arm.cad\")");
    let (file, p) = &r.saves[0];
    assert_eq!((&**file, &*p.name), ("arm.cad", "Arm"));
    let p = &app_doc::Project::read(&p.write()).unwrap();
    // three screws are one part that is there three times
    assert_eq!(p.items.iter().filter_map(|i| i.part()).map(|q| &*q.name).collect::<Vec<_>>(), ["base", "arm", "pin", "screws"]);
    let a = p.items.iter().find_map(|i| i.assembly()).unwrap();
    // the arm with its pin, and the screws, are one thing each
    assert_eq!((a.mech.components().len(), a.pic.bodies.len(), a.mech.joints().len()), (8, 1, 2));
    let screws: Vec<_> = a.mech.components().iter().filter(|c| c.name.starts_with("screws_")).collect();
    let far = |i: usize| a.mech.world(screws[i].id).at;
    assert!((far(1) - far(0) - Vec3::new(50.0, 0.0, 0.0)).norm() < 1e-6 && (far(2) - far(0) - Vec3::new(50.0, 50.0, 0.0)).norm() < 1e-6);
    let h = a.mech.joints().iter().find(|j| j.name == "Hinge").unwrap();
    assert!((h.now() - 45.0).abs() < 1e-6 && h.values()[0].hi == Some(90.0));
    let mut m = a.mech.clone();
    assert!(m.solve().ok && m.solve().moved < 1e-6);
    // the parts are real solids
    for i in p.items.iter().filter_map(|i| i.part()) { assert_eq!((i.steps.len(), i.now), (1, 1)); }
    assert_eq!(p.items.iter().find(|i| i.name() == "pin").unwrap().part().unwrap().material, "steel");
}

#[test]
fn mistakes_say_what_to_do() {
    wrong("join(arm,base,\"wobbles\")", "there is no joint \"wobbles\"");
    wrong("join(arm,arm,\"turns\")", "is on both sides");
    wrong("j=join(arm,base)\ndrive(j,10)", "is fixed");
    wrong("j=join(arm,base,\"turns\",max=30)\ndrive(j,40)", "only goes from anywhere to 30");
    wrong("j=join(arm,base,\"turns\",min=10,max=30)", "that has to be allowed");
    wrong("j=join(arm,base,\"screw\")", "a screw needs its pitch");
    wrong("j=join(arm,base,\"turns\")\nscene(1)\nanimate(j,x=5)", "a joint knows its way");
    wrong("j=join(stop,base,\"turns\")\nfilm([base,stop],\"x.mp4\")", "say where it turns with at=[x,y,z]");
    wrong("j=join(arm,base,\"turns\")\nassembly([base,arm],\"arm.step\")", "is not a name for this file");
}

/// Two bars that are joined to a leg which turns about another axis: hinge, hinge, slide and ball close a chain.
#[test]
fn a_closed_chain_comes_out_as_worked_out_by_hand() {
    let r = ran("frame=box(20,20,20).at(x=90,z=30)\nupper=box(10,10,150).at(x=195,z=2)\nlower=box(10,10,100).at(x=190,z=-130)\nslider=box(6,6,80).at(x=185,z=-220)\nthigh=box(60,60,300).at(x=90,z=-200)\nhip=join(upper,frame,at=[195,0,80])\nknee=join(lower,upper,\"turns\",at=[190,0,-76],axis=-Y,name=\"Lower\")\nrun=join(slider,lower,\"slides\",axis=Z,min=-55,max=55,name=\"Run\")\nball=join(slider,thigh,\"ball\",at=[184.8,0,-262],name=\"Ball\")\nleg=join(thigh,frame,\"turns\",at=[90,0,0],axis=-Y,min=0,max=30,name=\"Leg\")\ndrive(leg,20)\nassembly([frame,upper,lower,slider,thigh],\"leg.cad\")");
    assert!(r.report.ok(), "{}", r.report);
    let a = r.saves[0].1.items.iter().find_map(|i| i.assembly()).unwrap();
    let now = |n: &str| a.mech.joints().iter().find(|j| j.name == n).unwrap().values().iter().map(|v| v.now).collect::<Vec<_>>();
    // where the ball is once the thigh has turned, and how far from the lower hinge
    let (s, c) = 20f64.to_radians().sin_cos();
    let (x, z) = (90.0 + 94.8 * c + 262.0 * s - 190.0, 94.8 * s - 262.0 * c + 76.0);
    let down = (x * x + z * z - 5.2 * 5.2).sqrt();
    let turn = (x.atan2(-z) + 5.2f64.atan2(down)).to_degrees();
    assert!((now("Leg")[0] - 20.0).abs() < 1e-6 && (now("Lower")[0] - turn).abs() < 1e-4 && (now("Run")[0] - (186.0 - down)).abs() < 1e-4, "{:?} {:?} instead of {turn} {}", now("Lower"), now("Run"), 186.0 - down);
    let tilt = now("Ball").iter().map(|v| v * v).sum::<f64>().sqrt();
    assert!((tilt - (turn - 20.0)).abs() < 1e-3, "{tilt} instead of {}", turn - 20.0);
}
#[test]
fn a_script_makes_a_robot_for_a_simulator() {
    // two arms alike, one of them turned: they share a mesh
    let r = good("two=arm.rotate(Z,180)\nlook(arm,\"steel\")\nlook(two,\"steel\")\nlook(base,\"steel\")\nlook(pin,\"steel\")\nj=join([arm,pin],base,\"turns\",min=0,max=120)\nk=join(two,base,\"turns\",at=[0,0,0],axis=Z)\nrobot([base,arm,pin,two],\"swing.xml\",free=True)\nrobot([base,arm,pin,two],\"gate.urdf\")");
    assert_eq!(r.robots.iter().map(|r| (r.0.as_str(), r.1)).collect::<Vec<_>>(), [("swing.xml", app_robot::Form::Mjcf), ("gate.urdf", app_robot::Form::Urdf)]);
    let b = &r.robots[0].2;
    assert_eq!((b.name.as_str(), b.links.len(), b.joints.iter().filter(|j| j.free() == 1).count(), b.loose.len(), r.robots[1].2.loose.len()), ("Swing", 3, 2, 1, 0));
    let steel = app_doc::tables::material("steel");
    let volume = 36000.0 - std::f64::consts::PI * 250.0 + 2.0 * (90.0 * 16.0 * 8.0 - std::f64::consts::PI * 200.0) + std::f64::consts::PI * 4.9 * 4.9 * 30.0;
    assert!((b.mass() * 1000.0 - steel.grams(volume)).abs() < 1e-6 * steel.grams(volume), "{} instead of {}", b.mass() * 1000.0, steel.grams(volume));
    // the second arm hangs to the other side
    let at = b.places(&b.zero());
    let far = |i: usize| at[i].point(b.links[i].heavy.unwrap().middle).x;
    let arms: Vec<f64> = (0..3).map(far).filter(|x| x.abs() > 0.02).collect();
    assert!(arms.len() == 2 && arms[0] * arms[1] < 0.0, "{arms:?}");
    wrong("j=join(arm,base,\"turns\")\nrobot([base,arm],\"arm.step\")", "such as \"part.urdf\"");
}

/// A case with a lid at its back, and a board on each. A script asks for a cable and gets its length, or what is wrong with it.
const BOX: &str = "case=box(120,80,40)-box(116,76,40).at(z=2)\nlid=box(120,80,2).at(z=40)\nlow=box(6,6,6).at(z=2)\nup=box(6,6,6).at(x=-15,y=10,z=34)\nh=join(lid,case,\"turns\",at=[0,40,41],axis=[-1,0,0],min=0,max=110)\njoin(low,case)\njoin(up,lid)\n";
#[test]
fn a_cable_follows_the_lid() {
    let ran = |more: &str| run(&mut Runner::new(kern_occt::Occt), &format!("{BOX}{more}"), &Options::default());
    let r = ran("cable(low,[0,0,8],up,[-15,10,34],kind=\"bundle\",wires=3,name=\"Loom\")\nassembly([case,lid,low,up],\"box.cad\")");
    let t = r.report.to_string();
    println!("{t}");
    assert!(r.report.ok() && r.checked && t.contains("Loom: ") && t.contains("positions of lid on case"), "{t}");
    // in the project it runs between the same places
    let p = app_doc::Project::read(&r.saves[0].1.write()).unwrap();
    let a = p.items.iter().find_map(|i| i.assembly()).unwrap();
    let c = &a.cables[&1];
    let at = |i: usize| a.mech.world(app_doc::app_joint::CompId::new(c.stops[i].on)).transform().point(c.stops[i].p());
    assert!(at(0).dist(Vec3::new(0.0, 0.0, 8.0)) < 1e-6 && at(1).dist(Vec3::new(-15.0, 10.0, 34.0)) < 1e-6, "{:?} {:?}", at(0), at(1));
    assert_eq!((c.name.as_str(), c.wires.len()), ("Loom", 3));
    for (more, says) in [
        ("cable(low,[0,0,8],up,[-15,10,34],kind=\"bundle\",wires=3,long=50)", "too short with lid on case at"),
        ("cable(low,[0,0,8],up,[-15,10,34],kind=\"pipe\",d=4)", "A pipe can't follow that"),
        ("cable(low,[0,0,30],up,[-15,10,34])", "it begins more than 5 mm away from low"),
        ("cable(low,[0,0,8],up,[-15,10,34],kind=\"rope\")", "there is no kind \"rope\""),
    ] { let r = ran(more); let t = r.report.to_string(); assert!(!r.report.ok() && t.contains(says), "{more}: {t}"); }
}

/// What a wheel, a belt, a bar or a cam does is read off the bodies where the script says no number.
#[test]
fn links_are_read_off_the_shapes() {
    let at = |src: &str, body: u32, p: Vec3, s: f64| { let r = ran(src); assert!(r.report.ok(), "{}", r.report); let m = r.jobs[0].moves(&r.report.given).unwrap().unwrap(); m.motion.at(0, s, 1.0, app_doc::Body { step: body, piece: 0 }).unwrap().point(p) };
    let end = |j: &str, to: f64, all: &str| format!("scene(1)\nanimate({j},to={to})\nfilm([{all}],\"x.mp4\")");
    let gears = "base=box(100,40,4).at(z=-4)\na=(gear(2,15,gap=0.1)-circle(4)).extrude(8)\nb=(gear(2,30,gap=0.1)-circle(4)).extrude(8).rotate(Z,6).at(45)\nj=join(a,base,\"turns\",at=[0,0,0])\nk=join(b,base,\"turns\",at=[45,0,0])\n";
    for (say, how) in [("couple(j,k)", 1.0), ("couple(j,k,\"gears\")", 1.0)] {
        let p = at(&format!("{gears}{say}\n{}", end("j", 180.0 * how, "base,a,b")), 3, Vec3::new(65.0, 0.0, 0.0), 1.0);
        assert!((p - Vec3::new(45.0, -20.0, 0.0)).norm() < 1e-6, "{say}: {p:?}");
    }
    let belt = "base=box(100,40,4).at(z=-4)\na=cylinder(d=20,h=8)-cylinder(d=4,h=8)\nb=(cylinder(d=40,h=8)-cylinder(d=4,h=8)).at(60)\nj=join(a,base,\"turns\",at=[0,0,0])\nk=join(b,base,\"turns\",at=[60,0,0])\ncouple(j,k,\"belt\")\n";
    let p = at(&format!("{belt}{}", end("j", 180.0, "base,a,b")), 3, Vec3::new(80.0, 0.0, 0.0), 1.0);
    assert!((p - Vec3::new(60.0, 20.0, 0.0)).norm() < 1e-3, "{p:?}");
    // a disc whose middle is 5 beside its axle, and a bar that begins 1 mm away from it: the gap stays
    let cam = "base=box(100,100,4).at(z=-4)\nc=cylinder(d=30,h=8).at(5)-cylinder(d=8,h=8)\nf=box(10,40,8).at(0,36,0)\nj=join(c,base,\"turns\",at=[0,0,0])\nk=join(f,base,\"slides\",axis=Y)\ncouple(j,k,\"cam\")\n";
    for v in [90.0f64, 210.0, -40.0] {
        let p = at(&format!("{cam}{}", end("j", v, "base,c,f")), 3, Vec3::new(0.0, 16.0, 0.0), 1.0);
        assert!((p.y - 16.0 - 5.0 * v.to_radians().sin()).abs() < 1e-3, "{v}: {p:?}");
    }
    let no = ran(&format!("{gears}couple(j,k,\"rack\")\nfilm([base,a,b],\"x.mp4\")"));
    let told = no.report.to_string() + &no.jobs.first().and_then(|j| j.moves(&no.report.given).err()).unwrap_or_default();
    assert!(told.contains("rack do") || told.contains("they are no rack"), "{told}");
    // the project that comes of it knows what they were read off
    let r = ran(&format!("{gears}couple(j,k)\nassembly([base,a,b],\"x.cad\")"));
    assert!(r.report.ok(), "{}", r.report);
    let p = app_doc::Project::read(&r.saves[0].1.write()).unwrap();
    let a = p.items.iter().find_map(|i| i.assembly()).unwrap();
    assert_eq!((a.drives.len(), a.mech.links()[0].ratio), (1, -0.5));
}
