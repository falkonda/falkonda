//! Shafts, bearings, bolted joints and springs, the way somebody at the desk would do it: say what it has to do, put it in, and see what is weak.
use crate::asm::Asm;
use crate::asm::duty::Thing;
use crate::asm::machines::What;
use crate::walk::Desk;
use crate::walk_fasten::hole;
use app_doc::app_joint::{CompId, Connector, Kind, Place};
use app_doc::assembly::{Comp, Of};
use app_doc::machine::Asks;
use app_doc::steps::{Fit, Head};
use kern_math::Vec3;

impl Desk {
    fn machines(name: &str) -> Self { let mut d = Self::new(name); d.go("click New project; key Enter; wait 300"); d }
    fn mach(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    fn does_it(&self) -> Option<bool> { self.mach().mach_told().expect("nothing is asked").holds() }
    /// Whether these words stand somewhere in view, within others too.
    fn words_show(&self, words: &str) -> bool { self.s.f.ui.tree.n.iter().any(|e| !e.r.meet(e.seen).is_empty() && matches!(&e.kind, app_ui::el::Kind::Text(q) if q.spans.iter().map(|s| s.text.as_str()).collect::<String>().contains(words))) }
    /// The words of a page, to find out what went wrong.
    fn reasons(&self) -> String { format!("{:?} {}", self.mach().mach_told().map(|t| t.rows.iter().map(|r| format!("{}: {}", r.name.english(), r.value.english())).chain(t.none.iter().map(|n| n.english().to_string())).collect::<Vec<_>>()), self.told()) }
    fn thing(&self, n: usize) -> Thing { let a = self.mach(); self.app().thing_of(a.doc.mech.components()[n].id) }
    fn put_in(&mut self, k: &'static str, i: u8, v: f64) -> &mut Self { self.s.f.app.mach_set(k, i, v).unwrap(); self.s.f.app.settle(); self.go("wait 300") }
}

/// Both bearings of a shaft lie on their seats and fit there.
fn on_their_seats(d: &Desk) {
    let a = d.mach();
    let Thing::Bar(bar, _) = d.thing(0) else { panic!() };
    for c in &a.doc.mech.components()[1..] {
        let Thing::Norm(n, _) = d.app().thing_of(c.id) else { panic!("no standard part") };
        let b = app_bear::bearing::find(&n.size).unwrap();
        let z = a.bounds(Some(c.id));
        let mid = (z.min.z + z.max.z) / 2.0;
        assert!(z.min.z > -0.01 && z.max.z < bar.long() + 0.01, "{} reaches from {} to {}", n.size, z.min.z, z.max.z);
        for at in [z.min.z + 0.1, mid, z.max.z - 0.1] { assert!((bar.at(at).unwrap().d - b.bore).abs() < 1e-9, "{} sits on ⌀{} at {at}", n.size, bar.at(at).unwrap().d); }
    }
}

#[test]
fn a_shaft_with_its_bearings_from_nothing() {
    let mut d = Desk::machines("mach-shaft");
    d.s.f.app.start("shaft");
    d.go("wait 500");
    assert!(d.says("What it has to do") && d.says("Proposed") && d.says("By these sums it does what you ask"), "{}", d.reasons());
    d.go("click Put it in; wait 2500");
    assert_eq!(d.mach().pieces.len(), 1, "{}", d.told());
    assert!(matches!(d.thing(0), Thing::Bar(..)));
    assert_eq!(d.does_it(), Some(true), "{}", d.reasons());
    // both bearings at once, each on its place and turning
    d.go("click Add bearings; wait 4000");
    let a = d.mach();
    assert_eq!(a.doc.mech.components().len(), 3, "{}", d.reasons());
    assert_eq!(a.doc.mech.joints().iter().filter(|j| j.kind == Kind::Turning).count(), 2);
    assert_eq!(a.doc.duties.len(), 3);
    assert!(!a.doc.mech.components()[0].ground && a.doc.mech.components()[1..].iter().all(|c| c.ground), "the shaft turns, and its bearings stand");
    assert!(a.mach.weak.is_empty(), "{:?}", a.mach.weak);
    on_their_seats(&d);
    // all of it is one step back, and one forward
    d.go("key Ctrl Z; wait 1500");
    assert_eq!((d.mach().doc.mech.components().len(), d.mach().doc.mech.components()[0].ground), (1, true));
    d.go("key Ctrl Y; wait 1500");
    assert_eq!((d.mach().doc.mech.components().len(), d.mach().doc.mech.components()[0].ground), (3, false));
    d.go("wait 1500");
    assert!(d.mach().check.hits.is_empty(), "{:?}", d.mach().check.hits);
    // ten times the load: the shaft and what it turns in get marked, and the page says why
    d.put_in("across", 1, 30_000.0);
    assert_eq!(d.does_it(), Some(false));
    assert!(d.words_show("Too weak"), "{}", d.reasons());
    assert_eq!(d.mach().mach.weak.len(), 3, "bearings take their loads from the shaft: {:?}", d.mach().mach.weak);
    d.go("click Done; wait 500; key Esc; wait 500");
    assert!(d.says("Look at it") && d.words_show("Shaft is too weak"), "the checks of the assembly don't say it");
    d.go("click Look at it; wait 500");
    assert!(d.says("Does it hold?"));
    // what is thick enough instead
    let id = d.mach().mach.page.as_ref().unwrap().of.unwrap();
    assert_eq!(What::of(&d.mach().duty(id).unwrap().asks), What::Shaft);
    let was = d.thing(0);
    let sizes = |d: &Desk| (1..3).map(|n| { let Thing::Norm(q, _) = d.thing(n) else { panic!() }; q.size }).collect::<Vec<_>>();
    let rings = sizes(&d);
    d.go("click Make it hold; wait 4000");
    // its bearings go along: as wide inside as the shaft is there, and in their place
    assert!(d.mach().mach.weak.is_empty(), "{:?} {}", d.mach().mach.weak, d.reasons());
    on_their_seats(&d);
    assert_eq!(d.does_it(), Some(true), "{}", d.reasons());
    assert_ne!(d.thing(0), was);
    d.go("key Ctrl Z; wait 2000");
    assert_eq!(d.thing(0), was, "one step back takes the part back too");
    assert_eq!(sizes(&d), rings, "and its bearings");
    on_their_seats(&d);
    assert_eq!(d.does_it(), Some(false));
}

#[test]
fn a_bearing_a_spring_and_what_else_would_do() {
    let mut d = Desk::machines("mach-rolls");
    d.s.f.app.start("bearing");
    d.go("wait 500");
    assert_eq!(d.does_it(), Some(true));
    let small = d.mach().mach_told().unwrap().is.clone();
    d.put_in("across", 0, 4_000.0);
    assert_ne!(d.mach().mach_told().unwrap().is, small, "a larger one for more load");
    assert_eq!(d.does_it(), Some(true), "{}", d.reasons());
    d.go("click Put it in; wait 3500");
    assert!(matches!(d.thing(0), Thing::Norm(..)) && !d.mach().pieces.is_empty(), "{:?} {}", d.thing(0), d.told());
    d.go("click Done; wait 300; key Esc; wait 300");
    for (k, w) in ["To push", "To pull", "To twist"].into_iter().enumerate() {
        d.s.f.app.start("spring");
        d.go(&format!("wait 400; click {w}; wait 400"));
        assert_eq!(d.does_it(), Some(true), "{w}: {}", d.reasons());
        d.go("click Put it in; wait 5000");
        assert_eq!(d.mach().doc.mech.components().len(), k + 2, "{w}: {}", d.told());
        assert!(matches!(d.thing(k + 1), Thing::Coil(..)));
        assert_eq!(d.does_it(), Some(true), "{w} as it stands: {}", d.reasons());
        d.go("click Done; wait 300; key Esc; wait 300");
    }
    assert_eq!(d.mach().missing, 0);
    // another wire goes into the part that is there, and asks for it too
    let c = d.mach().doc.mech.components()[1].id;
    let k = d.mach().duty_of(c, None).unwrap();
    d.s.f.app.open_duty(k);
    d.go("wait 300");
    let p = d.mach().mach_told().unwrap().picks.iter().find(|p| !p.on).cloned().unwrap();
    d.s.f.app.mach_take(&p);
    d.go("wait 2500");
    assert_eq!(d.does_it(), Some(true), "{}: {}", p.name.english(), d.reasons());
    assert_eq!(d.thing(1), p.thing);
    // and what was asked is in the file
    let text = d.app().project().write();
    assert_eq!(text.matches("(duty ").count(), 4, "{text}");
}

#[test]
fn screws_that_hold_plates_are_looked_at() {
    let at = [(-20.0, 0.0), (20.0, 0.0)];
    let mut d = Desk::pile("mach-bolts", &[(20.0, vec![hole(Fit::Thread, "M5", Head::None, &at)]), (6.0, vec![hole(Fit::Clear, "M5", Head::None, &at)])]);
    d.go("key F; wait 1000; click Fill 2 holes; wait 2500; key Esc; wait 500");
    let c = d.mach().doc.mech.components().iter().map(|c| c.id).find(|c| d.app().norm_of(*c).is_some()).unwrap();
    d.s.f.app.asm_pick(Some(crate::asm::On::Comp(c)), false);
    d.go("wait 300; click Does it hold?; wait 500");
    let Some(Asks::Bolt(q)) = d.mach().asked().cloned() else { panic!("no bolted joint") };
    assert_eq!(q.layers[0].of, "6082", "the plates are of aluminium");
    assert_eq!((q.count, q.circle, q.nut), (2, 40.0, false), "{q:?}");
    assert!(q.layers.len() == 1 && (q.layers[0].thick - 6.0).abs() < 0.01 && (q.layers[0].outer - 40.0).abs() < 0.5, "{:?}", q.layers);
    d.put_in("pull", 0, 1000.0);
    // an M5 of 8.8 presses harder than soft aluminium bears: nothing else is wrong
    assert_eq!(d.mach().mach_told().unwrap().rows.iter().filter(|r| r.mood == crate::kit::Mood::Bad).map(|r| r.name.english()).collect::<Vec<_>>(), ["Head does not dig in"], "{}", d.reasons());
    d.go("click Look after it; wait 500");
    d.put_in("pull", 0, 60_000.0);
    assert_eq!(d.mach().mach.weak.len(), 2, "both screws are marked");
}

#[test]
fn bolts_that_are_asked_for_go_in_by_fasten() {
    let at = [(-20.0, 0.0), (20.0, 0.0)];
    let mut d = Desk::pile("mach-fill", &[(20.0, vec![hole(Fit::Thread, "M6", Head::None, &at)]), (8.0, vec![hole(Fit::Clear, "M6", Head::None, &at)])]);
    d.s.f.app.start("boltjoint");
    d.go("wait 400");
    d.put_in("count", 0, 2.0).put_in("pull", 0, 2000.0);
    d.go("click Put them in; wait 1000");
    assert!(d.says("Fill 2 holes"), "{}", d.told());
    d.go("click Fill 2 holes; wait 3000");
    let a = d.mach();
    assert_eq!(a.doc.duties.len(), 1, "{}", d.told());
    assert_eq!(a.doc.duties.values().next().unwrap().on.len(), 2);
}

/// A crank that pushes: what a shaft feels is taken from the run.
#[test]
fn loads_come_from_what_ran() {
    let mut d = Desk::machines("mach-felt");
    d.s.f.app.start("shaft");
    d.go("wait 300; click Put it in; wait 2000");
    assert!(!d.app().mach_ran());
    let c = d.mach().doc.mech.components()[0].id;
    let other = CompId::new(99);
    // as the engine for movement would tell it: 800 N across at the middle, a twist of 12 Nm and 90 N along
    let (at, push) = (Vec3::new(0.0, 0.0, 40.0), Vec3::new(800.0, 0.0, 90.0));
    let turn = at.cross(push) + Vec3::new(0.0, 0.0, 12_000.0);
    for i in 0..50 {
        let a = f64::from(i) * 0.1;
        let p = Place { turn: [(a / 2.0).cos(), 0.0, 0.0, (a / 2.0).sin()], ..Place::HOME };
        d.s.f.app.asm_mut().unwrap().mach.feel(crate::asm::machines::Felt { time: f64::from(i) * 0.001, pushes: vec![app_board::product::Press { parts: [other, c], force: push.norm(), push: push * (f64::from(i) / 49.0), turn: turn * (f64::from(i) / 49.0) }], at: vec![(c, p)] });
    }
    d.s.f.app.dirty = true;
    d.go("wait 300; click Loads from Simulate; wait 500");
    let Some(Asks::Shaft(q)) = d.mach().asked() else { panic!() };
    let s = &q.seats[1];
    assert!((s.across - 800.0).abs() < 0.1 && (s.along - 90.0).abs() < 0.1 && (s.twist - 12.0).abs() < 0.01, "{s:?} {}", d.told());
    assert!((q.speed - 955.0).abs() < 2.0, "{}", q.speed);
}

/// What is fixed to a shaft is read: where it sits, how wide it is, what it weighs.
#[test]
fn what_sits_on_it_is_read() {
    let mut d = Desk::machines("mach-read");
    d.s.f.app.start("shaft");
    d.go("wait 300; click Put it in; wait 2000");
    let mut p = app_doc::Part::new("Wheel");
    p.material = "steel".into();
    p.add(app_doc::Does::Simple(app_doc::steps::Simple { shape: app_doc::steps::Outline::Circle, d: 80.0.into(), h: 18.0.into(), ..Default::default() }));
    let id = d.s.f.app.add_work(p);
    d.s.f.app.asm_edit(|a| {
        let s = a.mech.components()[0].id;
        let c = a.insert("Wheel", Comp { of: Of::Part(id), ..Comp::default() }, Place { at: Vec3::new(0.0, 0.0, 31.0), ..Place::HOME });
        a.mech.tie(Kind::Rigid.between(Connector::new(s, Vec3::new(0.0, 0.0, 31.0), Vec3::Z, Vec3::X), Connector::new(c, Vec3::ZERO, Vec3::Z, Vec3::X)).flip(false).start(0.0)).map_err(|e| e.why)?;
        Ok(())
    }).unwrap();
    d.go("wait 2500; click Read from the assembly; wait 500");
    let Some(Asks::Shaft(q)) = d.mach().asked() else { panic!() };
    let s = q.seats.iter().find(|s| s.mass > 0.0).unwrap_or_else(|| panic!("{} {:?}", d.told(), q.seats));
    assert!((s.at - 40.0).abs() < 0.01 && (s.wide - 18.0).abs() < 0.01 && (s.mass - 0.71).abs() < 0.01, "{s:?}");
    assert_eq!(s.across, 500.0, "what acts there stays");
}

/// A beginner looks for it under what goes in, however narrow the window is.
#[test]
fn they_stand_under_insert_too() {
    let mut d = Desk::machines("mach-insert");
    d.go("size 960x600");
    d.s.f.app.new_assembly(None);
    d.go("wait 500");
    assert!(d.says("Machine parts"), "an empty assembly shows first what can begin it");
    d.go("click Insert; wait 300; click A shaft, bearing, bolt or spring; wait 300; click Bearing; wait 500");
    assert!(matches!(d.mach().asked(), Some(Asks::Bearing(_))), "{}", d.told());
}

/// In a part both are steps like others, with their own cards.
#[test]
fn they_are_steps_of_a_part_too() {
    let mut d = Desk::machines("mach-part");
    d.s.f.app.start("shaft");
    d.go("wait 300; click Put it in; wait 2000; click Done; wait 200");
    let c = d.mach().doc.mech.components()[0].id;
    d.s.f.app.open_comp(c);
    d.go("wait 1000");
    let id = d.app().work().unwrap().part.steps[0].id;
    d.s.f.app.edit_step(id);
    d.go("wait 500");
    assert!(d.says("Its pieces, from left to right") && d.says("Does it hold?"), "{}", d.told());
    let was = d.volume();
    d.s.f.app.bar_set("bar d 0", 6.0);
    d.go("wait 1500");
    assert!(d.volume() < was, "{} {was}", d.volume());
    d.go("click Does it hold?; wait 1000");
    assert!(d.app().asm().is_some() && d.mach().mach.page.is_some(), "{}", d.told());
}

/// The pages for the eye: `SHOTS=folder`.
#[test]
#[ignore]
fn pictures() {
    let Ok(to) = std::env::var("SHOTS") else { return };
    let mut d = Desk::machines("mach-shots");
    d.s.f.app.start("shaft");
    d.go(&format!("wait 600; shot {to}/shaft-asked.png; click Put it in; wait 2500; shot {to}/shaft-first.png; move 1450 500; wheel 560; wait 200; shot {to}/shaft-mid.png; click Add bearings; wait 5000; wheel -4000; wait 200; shot {to}/shaft-in.png; move 1450 500; wheel 700; wait 300; shot {to}/shaft-down.png; wheel 700; wait 300; shot {to}/shaft-end.png"));
    d.put_in("across", 1, 30_000.0);
    d.go(&format!("wait 500; click Done; key Esc; wait 500; shot {to}/shaft-weak.png"));
    let mut d = Desk::machines("mach-shots-2");
    for (w, n) in [("bearing", "bearing"), ("boltjoint", "bolt"), ("spring", "spring")] {
        d.s.f.app.start(w);
        d.go(&format!("wait 600; shot {to}/{n}.png; move 1450 500; wheel 700; wait 300; shot {to}/{n}-down.png; key Esc; wait 300"));
    }
    d.go(&format!("click Machine parts; wait 400; shot {to}/menu.png"));
}
