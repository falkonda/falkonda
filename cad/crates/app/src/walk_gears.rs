//! Gears at the desk: a beginner says torque and ratio, puts the set in, turns it, and changes its numbers afterwards.
use crate::asm::{Asm, On};
use crate::walk::Desk;
use app_doc::app_joint::JointId;
use app_doc::assembly::Of;
use app_doc::gears::Gear;
use app_doc::sets::{GearSet, Style};
use app_doc::steps::{Does, Hole, Num};
use kern_math::Vec3;

impl Desk {
    fn geared(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    fn gear_sets(&self) -> Vec<GearSet> { self.geared().doc.gears.values().cloned().collect() }
    fn gear_sheet(&self) -> &crate::asm::gearing::Gears { self.app().gears.as_ref().expect("the sheet of gears is not open") }
    fn place(&self, c: u32) -> Vec3 { let a = self.geared(); a.doc.mech.world(app_doc::app_joint::CompId::new(c)).point(Vec3::ZERO) }
    /// Everything stands where the numbers say, and every part that should be there is built.
    #[track_caller]
    fn fits(&mut self, parts: usize) -> GearSet {
        self.go("wait 1500");
        for _ in 0..200 { if self.geared().missing == 0 && self.geared().pieces.len() == parts { break; } self.go("wait 300"); }
        let a = self.geared();
        assert_eq!((a.pieces.len(), a.missing), (parts, 0), "{}", self.told());
        let g = self.gear_sets()[0].clone();
        assert!(a.doc.mech.clone().solve().ok);
        g
    }
}
fn part_gear(d: &Desk, c: u32) -> Gear { let Of::Part(p) = d.geared().doc.comps[&c].of else { panic!() }; d.app().works.iter().find(|w| w.id == p).unwrap().part.steps.iter().find_map(|s| if let Does::Gear(g) = &s.does { Some(g.clone()) } else { None }).unwrap() }

#[test]
fn a_pair_from_nothing() {
    let mut d = Desk::empty("gear-pair");
    d.tool("gear").go("wait 300");
    assert!(d.says("Say what they have to do") && d.says("How well it holds") && d.says("Put it in"), "{}", d.told());
    let was = d.gear_sheet().now.clone();
    // more torque makes it larger by itself
    d.s.f.app.own_set("gear torque", 40.0);
    d.go("wait 300");
    assert!(d.gear_sheet().now.m * f64::from(d.gear_sheet().now.z[0]) > was.m * f64::from(was.z[0]), "{:?}", d.gear_sheet().now);
    d.go("click Why these numbers?; wait 200");
    assert!(d.says("Hide the reasons") && d.says(&d.gear_sheet().why()[0].english()), "{:?}", d.gear_sheet().why());
    d.go("click Put it in");
    let g = d.fits(3);
    assert!(d.app().gears.is_none());
    let a = g.set().apart().unwrap();
    assert!((d.place(g.comps[2]) - d.place(g.comps[1])).norm() - a < 1e-6);
    // the first joint is picked: turned by hand, the other gear follows
    assert_eq!(d.geared().sel, [On::Joint(JointId::new(g.joints[0]))]);
    d.s.f.app.asm_set(crate::asm::nums::ANum::Now(g.joints[0], 0), 90.0).unwrap();
    d.s.f.app.settle();
    let now = |d: &Desk, j: usize| d.geared().doc.mech.joint(JointId::new(d.gear_sets()[0].joints[j])).unwrap().now();
    assert!((now(&d, 1) + 90.0 * f64::from(g.z[0]) / f64::from(g.z[1])).abs() < 1e-6, "{}", now(&d, 1));
    // it is written and read again
    let t = d.app().project().write();
    assert!(t.starts_with("(falkonda") || t.contains(" 71 "), "{}", &t[..60]);
    let q = app_doc::Project::read(&t).unwrap();
    assert_eq!(q.write(), t);

    // changed afterwards: more teeth, and the distance follows, pins and all
    d.s.f.app.asm_pick(Some(On::Comp(app_doc::app_joint::CompId::new(g.comps[1]))), false);
    d.go("wait 300");
    assert!(d.says("Belongs to a gear pair"));
    d.go("click Change the gears; wait 300");
    d.s.f.app.own_set("gear z2", f64::from(g.z[1] + 7));
    let h = d.fits(3);
    let b = h.set().apart().unwrap();
    assert!(b > a + 1.0 && ((d.place(h.comps[2]) - d.place(h.comps[1])).norm() - b).abs() < 1e-6, "{a} {b}");
    assert!((part_gear(&d, h.comps[0]).pegs[1].at[0] - b).abs() < 1e-9);
    assert_eq!((h.comps.clone(), h.joints.clone()), (g.comps.clone(), g.joints.clone()), "nothing was put in anew");
    // a distance that is given: the teeth are shifted to it
    d.s.f.app.own_set("gear apart", b + 0.6);
    let k = d.fits(3);
    assert!(((d.place(k.comps[2]) - d.place(k.comps[1])).norm() - b - 0.6).abs() < 1e-6 && k.z == h.z);
    d.go("click Done; wait 200; key Ctrl Z; wait 600");
    assert_eq!(d.gear_sets()[0], h);
    d.go("key Ctrl Z; wait 600");
    assert_eq!(d.gear_sets()[0].z, g.z);
}

#[test]
fn what_was_added_to_a_gear_stays() {
    let mut d = Desk::empty("gear-own");
    d.tool("gear").go("wait 200; click Put it in");
    let g = d.fits(3);
    let c = g.comps[2];
    let Of::Part(p) = d.geared().doc.comps[&c].of else { panic!() };
    // somebody drills the large gear
    let w = d.s.f.app.works.iter_mut().find(|w| w.id == p).unwrap();
    w.part.add(Does::Hole(Hole { on: app_doc::steps::On::Top, spots: vec![app_doc::steps::Spot { x: 12.0.into(), y: 0.0.into() }], d: 4.0.into(), flip: true, ..Hole::default() }));
    w.changed();
    d.s.f.app.open_gears(Some(1));
    d.s.f.app.own_set("gear wide", 20.0);
    let h = d.fits(3);
    let Of::Part(q) = d.geared().doc.comps[&c].of else { panic!() };
    assert_eq!(p, q, "the same part");
    assert_eq!((part_gear(&d, c).wide, d.app().works.iter().find(|w| w.id == p).unwrap().part.steps.len()), (Num::from(20.0), 2));
    assert_eq!(h.wide[0], 20.0);
    // and its bore goes through the wider gear
    let m = d.geared().pieces.iter().find(|p| p.comp.number() == c).unwrap().is().shown.solid.body.mass().unwrap();
    assert!(m.center.x < -0.01 && (m.center.z - 10.0).abs() < 0.1, "{:?}", m.center);
    // one step back takes both back
    d.go("click Done; wait 200; key Ctrl Z; wait 800");
    assert_eq!(part_gear(&d, c).wide, Num::from(g.wide[1]));
}

#[test]
fn planets_and_worms() {
    let mut d = Desk::empty("gear-planets");
    d.tool("gear").go("wait 200; click Planetary; wait 300; click Put it in");
    let g = d.fits(6);
    assert_eq!((g.style, g.planets), (Style::Planets, 3));
    // a fourth planet comes and goes again
    d.s.f.app.open_gears(Some(1));
    let (z, n) = (g.z, |d: &mut Desk, n: u32| { let a = &mut d.s.f.app; if let Some(s) = &mut a.gears { s.now.few = n; s.hand = false; } a.gears_propose(); });
    n(&mut d, 4);
    let h = d.fits(7);
    assert_eq!((h.planets, h.comps[..3].to_vec()), (4, g.comps[..3].to_vec()));
    assert_eq!((h.z[0] + h.z[2]) % 4, 0);
    n(&mut d, 3);
    assert_eq!(d.fits(6).z, z);
    let mut d = Desk::empty("gear-worm");
    d.tool("gear").go("wait 200; click Worm; wait 300");
    assert!(d.says("How well it holds") && d.says("Wheel gets"));
    d.go("click Put it in");
    let g = d.fits(3);
    d.s.f.app.asm_set(crate::asm::nums::ANum::Now(g.joints[0], 0), 360.0).unwrap();
    let to = d.geared().doc.mech.joint(JointId::new(g.joints[1])).unwrap().now();
    assert!((to.abs() - 360.0 * f64::from(g.z[0]) / f64::from(g.z[1])).abs() < 1e-6, "{to}");
}

#[test]
fn a_single_gear_in_a_part() {
    let mut d = Desk::block("gear-step", 60.0, 40.0, 12.0);
    d.tool("gear").go("wait 1500");
    assert!(d.says("Make a set of gears") && d.says("Teeth"), "{}", d.told());
    let one = d.volume();
    d.go("click Ring; wait 1500");
    assert!(d.volume() > one);
    d.go("click Worm wheel; wait 15000; click Gear; wait 2000; key Enter; wait 500");
    assert!(matches!(d.app().work().unwrap().part.steps.last().unwrap().does, Does::Gear(_)));
}

/// In Simulate the heavy side of the large gear falls down and up again, and takes the small one through more than a round. Nowhere do the
/// real teeth stand in each other.
#[test]
fn they_turn_in_simulate() {
    use app_doc::runs::Down;
    use kern_occt::{Body, Occt};
    use kern_script::Kernel;
    use kern_script::kernel::{Cancel, Ctx};
    let mut d = Desk::empty("gear-runs");
    d.tool("gear").go("wait 200; click Put it in");
    let g = d.fits(3);
    let Of::Part(p) = d.geared().doc.comps[&g.comps[2]].of else { panic!() };
    let w = d.s.f.app.works.iter_mut().find(|w| w.id == p).unwrap();
    w.part.add(Does::Hole(Hole { on: app_doc::steps::On::Top, spots: vec![app_doc::steps::Spot { x: 14.0.into(), y: 0.0.into() }], d: 9.0.into(), flip: true, ..Hole::default() }));
    w.changed();
    d.go("wait 1500");
    d.fits(3);
    d.s.f.app.asm_edit(|a| { a.runs.down = Down::Front; Ok(()) });
    let body = |d: &Desk, i: usize| -> Body { d.geared().pieces.iter().find(|p| p.comp.number() == g.comps[i]).unwrap().is().shown.solid.body.clone() };
    let (a, b) = (body(&d, 1), body(&d, 2));
    let at = |d: &Desk, i: usize| d.geared().doc.mech.joint(JointId::new(g.joints[i])).unwrap().now();
    d.go("click Simulate; wait 500");
    let (mut lo, mut hi, mut least, mut most) = (0.0f64, 0.0f64, f64::MAX, 0.0f64);
    for _ in 0..24 {
        d.go("run 0.05");
        let (x, y) = (at(&d, 0), at(&d, 1));
        assert!((x * f64::from(g.z[0]) + y * f64::from(g.z[1])).abs() < 1e-3, "{x} {y}: {}", d.told());
        (lo, hi) = (lo.min(x), hi.max(x));
        let moved = |q: &Body, i: usize| { let t = d.geared().doc.mech.world(app_doc::app_joint::CompId::new(g.comps[i])).transform(); let mut l: Vec<u32> = q.face_tags.iter().chain(&q.edge_tags).flatten().copied().collect(); l.sort_unstable(); l.dedup(); Occt.transform(&Ctx::new(1, Cancel::new()), q, &t, &l.iter().map(|f| (*f, *f)).collect::<Vec<_>>()).unwrap() };
        let gap = Occt.distance(&Ctx::new(1, Cancel::new()), &moved(&a, 1), &moved(&b, 2)).unwrap();
        (least, most) = (least.min(gap), most.max(gap));
    }
    println!("turned from {lo:.0} to {hi:.0} degrees, the teeth {least:.4} to {most:.4} mm apart, play {}", g.play);
    assert!(hi - lo > 360.0, "{lo} {hi}: {:?}", d.app().run_told());
    assert!(least > 0.2 * g.play && most < 0.75 * g.play, "{least} {most}");
}

/// Hands that change whatever is there, in any order. Everything stands where the numbers say, and what is saved comes back.
#[test]
fn it_bears_rough_hands() {
    let mut r = 77u64;
    let mut any = |n: usize| { r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((r >> 33) % n as u64) as usize };
    let mut d = Desk::empty("gear-rough");
    d.tool("gear").go("wait 200");
    let mut put = 0;
    for turn in 0..260 {
        let open = d.app().gears.as_ref().map(|g| g.edit);
        let n = d.gear_sets().len();
        let what = any(20);
        let did = match (what, open) {
            (0..=5, Some(_)) => { let (k, v) = [("gear torque", [0.01, 3.0, 900.0]), ("gear speed", [1.0, 300.0, 20000.0]), ("gear ratio", [0.3, 4.0, 60.0]), ("gear hours", [1.0, 800.0, 150_000.0])][any(4)]; let v = v[any(3)]; d.s.f.app.own_set(k, v); format!("{k} {v}") }
            (6..=12, Some(_)) => { let (k, v) = [("gear m", [0.3, 1.25, 8.0]), ("gear z1", [1.0, 17.0, 90.0]), ("gear z2", [9.0, 31.0, 200.0]), ("gear z3", [20.0, 60.0, 131.0]), ("gear lean", [-30.0, 0.0, 12.0]), ("gear x1", [-0.7, 0.1, 1.1]), ("gear x2", [-0.5, 0.0, 0.9]), ("gear wide", [1.0, 12.0, 70.0]), ("gear play", [0.0, 0.1, 2.0]), ("gear apart", [5.0, 40.0, 200.0]), ("gear bore1", [0.0, 5.0, 90.0]), ("gear bore2", [0.0, 8.0, 90.0]), ("gear q", [6.0, 10.0, 25.0]), ("gear long", [3.0, 30.0, 300.0])][any(14)]; let v = v[any(3)]; d.s.f.app.own_set(k, v); format!("{k} {v}") }
            (13, Some(_)) => { d.s.f.app.gears_propose(); "propose".into() }
            (14, Some(None)) => { let s = [Style::Pair, Style::Planets, Style::Worm][any(3)]; d.s.f.app.gears_style(s); format!("{s:?}") }
            (15..=16, Some(None)) if n < 4 => { d.s.f.app.gears_put(); put += usize::from(d.gear_sets().len() > n); "put".into() }
            (17, _) => { d.go("key Ctrl Z"); "undo".into() }
            (18, _) => { d.go("key Ctrl Y"); "redo".into() }
            (19, Some(_)) => { d.s.f.app.close_gears(); "close".into() }
            (_, None) if n > 0 && any(3) > 0 => { let l: Vec<u32> = d.geared().doc.gears.keys().copied().collect(); d.s.f.app.open_gears(Some(l[any(l.len())])); "change".into() }
            (0..=2, None) if n > 0 => { let s = d.gear_sets()[any(n)].clone(); let c = s.comps[any(s.comps.len())]; d.s.f.app.asm_pick(Some(On::Comp(app_doc::app_joint::CompId::new(c))), false); d.go("key Del"); "delete one".into() }
            (_, None) => { d.s.f.app.open_gears(None); "open".into() }
            _ => continue,
        };
        if std::env::var_os("LOUD").is_some() { println!("{turn} {did}: {}", d.told()); }
        let a = &d.geared().doc;
        for s in a.gears.values() {
            let plan = s.plan().unwrap_or_else(|e| panic!("{turn} {did}: {} {s:?}", e.english()));
            assert_eq!((plan.parts.len(), plan.joints.len(), plan.links.len()), (s.comps.len(), s.joints.len(), s.links.len()), "{turn} {did}");
            for (m, c) in plan.parts.iter().zip(&s.comps) { let Of::Part(p) = a.comps[c].of else { panic!() }; let w = d.app().works.iter().find(|w| w.id == p).unwrap_or_else(|| panic!("{turn} {did}: part {p} is gone")); assert_eq!(w.part.is_gear().map(|g| g.1), Some(&m.gear), "{turn} {did}"); }
            let far = (d.place(s.comps[1]) - d.place(s.comps[2])).norm();
            if s.style == Style::Pair { assert!((far - s.set().apart().unwrap()).abs() < 1e-6, "{turn} {did}: {far}"); }
        }
        assert!(a.mech.clone().solve().ok, "{turn} {did}");
        let t = d.app().project().write();
        assert_eq!(app_doc::Project::read(&t).unwrap().write(), t, "{turn} {did}");
    }
    assert!(put > 3, "only {put} sets were put in");
}
