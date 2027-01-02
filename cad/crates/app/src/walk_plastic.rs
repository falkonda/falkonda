//! Plastic parts that snap together, made by clicks as somebody at the desk would.
use crate::walk::Desk;
use app_doc::plastic::{Plastic, What};
use app_doc::steps::Does;
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Cancel, Ctx};

const W: f64 = 90.0;
const L: f64 = 60.0;
const Z: f64 = 18.0;

impl Desk {
    /// A picture to look at, if somebody asks for them with `SHOTS=folder`.
    fn plastic_shot(&mut self, name: &str) -> &mut Self { if let Ok(to) = std::env::var("SHOTS") { self.go(&format!("wait 600; shot {to}/{name}.png")); } self }
    /// A hollow box of 90 by 60 by 40 with walls of 2, cut in two at a height of 18. The plane to cut with stands on its own.
    fn two_halves(name: &str) -> Self {
        let mut d = Self::empty(name);
        d.cut_in_two();
        d
    }
    pub fn cut_in_two(&mut self) {
        let d = self;
        d.tool("block").go(&format!("type 40; key Tab; type {W}; key Tab; type {L}; key Enter; wait 200"));
        d.tool("shell").go("type 2; key Enter; wait 200");
        d.tool("plane").go(&format!("type {Z}; key Enter; wait 200"));
        let plane = d.app().work().unwrap().part.steps.last().unwrap().id;
        d.tool("split");
        d.s.f.app.give(&crate::work::Sel::Plane(app_doc::steps::On::Plane(plane)));
        d.go("key Enter; wait 300");
        assert_eq!(d.app().work().unwrap().shown.len(), 2, "{}", d.told());
    assert!(d.lower().1.bounds().unwrap().min.z > 17.99, "not cut at the plane");
    }
    fn plastic(&self) -> Plastic { match &self.app().tool_step().unwrap().does { Does::Plastic(q) => q.clone(), d => panic!("{d:?}") } }
    #[track_caller]
    fn all_fine(&self) { let w = self.app().work().unwrap(); let bad: Vec<String> = w.built.as_ref().unwrap().steps.iter().filter(|s| !matches!(s.is, app_engine::Is::Fine)).map(|s| format!("{:?}", s.is)).collect(); assert!(bad.is_empty(), "{bad:?}"); assert_eq!(w.have, w.no); }
    fn lower(&self) -> (Body, Body) { let s = &self.app().work().unwrap().shown; let z = |i: usize| s[i].solid.body.bounds().unwrap().min.z; let (a, b) = (s[0].solid.body.clone(), s[1].solid.body.clone()); if z(0) < z(1) { (a, b) } else { (b, a) } }
}
fn both(a: &Body, b: &Body) -> f64 { Occt.boolean(&Ctx::new(0, Cancel::default()), BoolOp::Intersection, &[a], &[b]).unwrap().iter().map(|b| b.mass().unwrap().volume).sum() }

/// How long a hand needs for these steps: the keystroke-level model of Card, Moran and Newell, for somebody of average speed. Each click and each
/// number is thought about first.
fn by_hand(script: &str) -> f64 {
    script.split(';').map(str::trim).map(|l| match l.split_once(' ') { Some(("click", _)) => 1.35 + 0.4 + 1.1 + 0.2, Some(("type", w)) => 1.35 + 0.4 + 0.28 * w.len() as f64, Some(("key", _)) => 0.28, _ => 0.0 }).sum()
}

/// From nothing to a case that clicks together, by clicks and keys alone, in less than two minutes.
#[test]
fn a_case_takes_less_than_two_minutes() {
    let mut d = Desk::new("snap-clock");
    let now = std::time::Instant::now();
    let mut hand = 0.0;
    let mut go = |d: &mut Desk, s: &str| { hand += by_hand(s); d.go(&s.replace(';', "; wait 300;")); d.go("wait 300"); };
    go(&mut d, "click New project; key Enter; click Sketch; key Esc; click All tools; click Box; type 40; key Tab; type 90; key Tab; type 60; key Enter");
    go(&mut d, "click Shell; type 2; key Enter; click All tools; click Plane; type 18; key Enter");
    go(&mut d, "click Split");
    d.plastic_shot("split");
    // it takes the plane that was just made, all by itself
    go(&mut d, "key Enter");
    assert_eq!(d.app().work().unwrap().shown.len(), 2, "{}", d.told());
    go(&mut d, "click Snap hooks; key Enter; click Lip and groove; key Enter");
    d.all_fine();
    let (a, b) = d.lower();
    assert!(both(&a, &b) < 1e-6);
    let all = hand + now.elapsed().as_secs_f64();
    println!("{hand:.0} s by hand, {all:.0} s with the work of the computer");
    assert!(all < 120.0, "{all}");
}

/// What the task asks for, with nothing but the tools from the bar.
#[test]
fn a_case_snaps_together() {
    let mut d = Desk::two_halves("snap-case");
    d.plastic_shot("1-halves");
    for s in ["Snap hooks", "Lip and groove", "Screw boss"] { assert!(d.says(s), "{s} is not in the bar"); }
    d.go("click Snap hooks; wait 500").plastic_shot("2-hooks");
    assert_eq!(d.plastic().seats.len(), 4, "{}", d.told());
    d.all_fine();
    assert!(d.says("Push to close") && d.says("Stretches its root by"));
    d.go("key Enter; wait 300; click Lip and groove; wait 500").plastic_shot("3-lip");
    d.all_fine();
    d.go("key Enter; wait 300").plastic_shot("4-case");
    d.all_fine();
    let (a, b) = d.lower();
    assert!(both(&a, &b) < 1e-6);
    assert!((a.bounds().unwrap().max.z - Z) > 2.0);
}

/// Hooks come and go by clicks on the seam, line up with the middle, and follow the pointer.
#[test]
fn hooks_go_where_they_are_put() {
    let mut d = Desk::two_halves("snap-hooks");
    d.tool("snapfit").go("wait 300");
    let n = |d: &Desk| d.plastic().seats.len();
    let along = |d: &Desk, i: usize| d.plastic().seats[i].along.0.parse::<f64>().unwrap();
    assert_eq!(n(&d), 4);
    // the seam in front, seen from outside
    d.hit(25.0, -L / 2.0, Z).go("wait 300");
    assert_eq!(n(&d), 5, "{}", d.told());
    assert!((along(&d, 4).abs() - 25.0).abs() < 2.6, "{}", along(&d, 4));
    d.all_fine();
    d.go("key Del; wait 300");
    assert_eq!(n(&d), 4);
    // the wall below the seam means the same place
    d.hit(-25.0, -L / 2.0, 6.0).go("wait 300");
    assert_eq!(n(&d), 5, "{}", d.told());
    d.all_fine();
    d.plastic_shot("hooks-5");
    // taken along to another place
    let (p, q) = (d.on(along(&d, 4).signum() * 0.0 - 25.0, -L / 2.0 + 2.0, Z), d.on(-12.0, -L / 2.0 + 2.0, Z));
    let was = along(&d, 4);
    d.go(&format!("drag {} {} {} {}; wait 300", p.x, p.y, q.x - p.x, q.y - p.y));
    assert_eq!(n(&d), 5);
    assert!((was.abs() - along(&d, 4).abs() - 12.0).abs() < 4.0, "{was} {}", along(&d, 4));
    d.go("click One on each side; wait 300");
    assert_eq!(n(&d), 4);
    // a size that is typed stays, and can follow by itself again
    d.go("move 1470 600; wheel 600; wait 300").plastic_shot("hooks-low").go("click Window; wait 300");
    d.all_fine();
    d.go("move 1470 600; wheel -4000; wait 300; click Opens again; wait 300; key Enter; wait 300");
    d.all_fine();
}

/// A click on the floor through the upper half, and a screw that reaches from one half to the other.
#[test]
fn bosses_stand_on_the_floor() {
    let mut d = Desk::two_halves("bosses");
    d.tool("boss").go("wait 200");
    assert!(d.says(crate::plastic::asks(&What::Boss).english()));
    d.hit(0.0, 0.0, 2.0).go("wait 300");
    assert_eq!(d.plastic().spots.len(), 1, "{}", d.told());
    d.all_fine();
    d.plastic_shot("boss-1");
    d.go("click One in each corner; wait 400");
    assert_eq!(d.plastic().spots.len(), 4, "{}", d.told());
    d.all_fine();
    d.plastic_shot("boss-4");
    let (a, b) = d.lower();
    assert!(both(&a, &b) < 1e-6);
    d.go("click M4; wait 300; click The plastic itself; wait 300");
    d.all_fine();
    d.go("key Enter; wait 300");
    assert_eq!(d.app().work().unwrap().failed(), 0);
}

/// The other three, each with one click or none.
#[test]
fn vents_feet_and_a_hinge() {
    let mut d = Desk::two_halves("vents");
    d.tool("feet").go("wait 400").plastic_shot("feet");
    assert!(matches!(d.plastic().on, app_doc::steps::On::Face(_)));
    d.all_fine();
    d.go("click Stick-on; wait 300");
    d.all_fine();
    d.go("click Of the same plastic; wait 300; key Enter; wait 200");
    d.tool("vent").hit(0.0, 0.0, 40.0).go("wait 400").plastic_shot("vent");
    d.all_fine();
    for k in ["Round", "Honeycomb"] { d.go(&format!("click {k}; wait 500")); d.all_fine(); }
    d.plastic_shot("vent-hex").go("key Enter; wait 200");
    let mut d = Desk::block("living", 80.0, 40.0, 2.0);
    d.tool("livinghinge").hit(0.0, 0.0, 2.0).go("wait 300").plastic_shot("hinge");
    d.all_fine();
    assert!(d.says("Lasts"));
    d.go("key Enter; wait 200");
    assert_eq!(d.app().work().unwrap().failed(), 0);
}

/// Without two halves the tools say what is missing, and every kind has its place in the table.
#[test]
fn what_is_missing_is_said() {
    let mut d = Desk::block("lonely", 40.0, 30.0, 20.0);
    d.tool("snapfit");
    assert!(d.told().contains("Cut the part in two first"), "{}", d.told());
    assert!(d.app().tool().is_none());
    for (id, what) in crate::plastic::TOOLS { let t = crate::table::tool(id); assert_eq!((t.id, t.group.english(), t.name.english(), t.icon), (id, "Plastic parts", Plastic::new(what.clone()).name(), Plastic::new(what).icon())); }
    assert!(!crate::table::strip(&crate::table::Has { body: true, ..Default::default() }).concat().contains(&"boss"));
}

/// Round cases and those with round corners get their hooks as well, and both halves of every one can be the one in front.
#[test]
fn round_cases_and_round_corners() {
    for round in [true, false] {
        let mut d = Desk::empty(if round { "snap-round" } else { "snap-corners" });
        if round { d.tool("cylinder").go("type 40; key Tab; type 80; key Enter; wait 200"); } else {
            d.tool("block").go("type 40; key Tab; type 220; key Tab; type 70; key Enter; wait 200");
            for (x, y) in [(110.0, -35.0), (-110.0, -35.0)] { d.hit(x, y, 20.0); if x < 0.0 { break; } }
            d.go("key F; type 12; key Enter; wait 200");
        }
        d.tool("shell").go("type 2.5; key Enter; wait 200").tool("plane").go("type 20; key Enter; wait 200");
        let plane = d.app().work().unwrap().part.steps.last().unwrap().id;
        d.tool("split");
        d.s.f.app.give(&crate::work::Sel::Plane(app_doc::steps::On::Plane(plane)));
        d.go("key Enter; wait 300").tool("snapfit").go("wait 400").plastic_shot(if round { "round-hooks" } else { "long-hooks" });
        d.all_fine();
        // three around a circle; on a long side more than one
        assert_eq!(d.plastic().seats.len(), if round { 3 } else { 6 }, "{}", d.told());
        d.go("key Enter; wait 200").tool("lip").go("wait 300");
        d.all_fine();
        d.go("key Enter; wait 200");
        let (a, b) = d.lower();
        assert!(both(&a, &b) < 1e-6);
        assert!(d.app().work().unwrap().scene.items.iter().all(|i| !i.faint), "a half is still see-through");
    }
}
