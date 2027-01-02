//! Air and water on the page for strength and heat, at the desk: a block in the wind, and a board in its case with a fan.
use crate::air::{Show, verdict};
use crate::walk::Desk;
use app_doc::trial::{Asks, Does, Flow, Place, Trial};
use app_trial::Flowed;

impl Desk {
    #[track_caller]
    fn air(&self) -> &Trial { &self.app().work().unwrap().part.trial }
    #[track_caller]
    fn flowed(&self) -> (&Flowed, String) { let p = self.app().test().unwrap(); let q = p.question().unwrap(); let a = p.answer_to(q).unwrap_or_else(|| panic!("no answer: {:?}", p.lack_of(q))); let f = a.flowed.as_ref().unwrap(); (f, verdict(q, a, f).head.into()) }
}
/// Pictures for whoever wants to look: `SHOTS=folder`.
fn look(d: &mut Desk, name: &str) { if let Ok(s) = std::env::var("SHOTS") { d.go(&format!("shot {s}/{name}.png")); } }

#[test]
fn a_part_in_the_wind() {
    let mut d = Desk::new("air-wind");
    d.go("sample; wait 300; click Strength and heat; click Air; click Quick; wait 100");
    assert_eq!((d.air().asks, d.air().flow.place), (Asks::Flow, Place::Around));
    look(&mut d, "wind");
    let (f, head) = d.flowed();
    let one = f.drag.unwrap();
    assert!(head.starts_with("Pushed with") && (0.3..2.0).contains(&one.cd), "{head} {one:?}");
    assert!(d.says("Drag coefficient, cd") && d.says("How far to trust it"));
    // pressure on the skin
    d.go("click Pressure; wait 100");
    assert_eq!(d.app().test().unwrap().show, Show::Pressure);
    look(&mut d, "wind-pressure");
}
#[test]
fn a_fan_cools_a_board() {
    let p = std::env::temp_dir().join(format!("cad-air-{}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join("sensor.kicad_pcb"), crate::walk_case::SENSOR).unwrap();
    let mut d = Desk::new("air-case");
    d.go(&format!("open {}; wait 100", p.join("sensor.kicad_pcb").display()));
    d.s.rest().unwrap();
    // in the card of the case: slits on the left, and a fan in the lid that has to be smaller, as a button is in its way
    let pill = |d: &mut Desk, row: &str, name: &str| { let (r, mut i) = (d.s.place(row, 0).unwrap(), 0); loop { let q = d.s.place(name, i).unwrap_or_else(|| panic!("no {name} below {row}")); i += 1; if q.x > r.x - 200.0 && q.y > r.y && q.y < r.y + 60.0 { d.go(&format!("click {} {}; wait 100", q.x, q.y)); d.s.rest().unwrap(); return; } } };
    pill(&mut d, "Slits", "Left");
    look(&mut d, "case-slits");
    pill(&mut d, "Opening for a fan", "Lid");
    look(&mut d, "case-fan");
    let fit = |d: &Desk| { let w = d.app().work().unwrap(); w.fit_of(w.cases().next().unwrap().0).unwrap().1 };
    assert!(fit(&d).fan.is_none() && d.says("A fan of 25 mm"), "{:?}", fit(&d).checks);
    d.go("click A fan of 25 mm; wait 100");
    d.s.rest().unwrap();
    assert!(fit(&d).fan.is_some_and(|f| f.size == 25.0) && fit(&d).slits.len() == 9, "{:?}", fit(&d).checks);
    look(&mut d, "case-card");
    d.go("move 1440 600; wheel 300; wait 100; click Does it stay cool?; click Quick; wait 100");
    assert_eq!((d.air().asks, d.air().flow.place), (Asks::Flow, Place::Case));
    assert!(d.says("Add a fan"), "{}", d.told());
    // the fan goes into the hole the case has for it
    d.go("click Add a fan; wait 100");
    let m = d.air().flow.mouths[0].clone();
    assert!(m.does == Does::Fan && !m.inward && m.size == 4.0 && d.says("Opening for a fan"), "{m:?}");
    d.go("click Done; click Warm part; wait 50; click SW1; wait 100; click Done; wait 100");
    look(&mut d, "case");
    let cool = { let (f, head) = d.flowed(); assert!(head.starts_with("SW1 gets"), "{head}"); let q = f.mouths[0]; assert!(q.1 > 1.0 && q.1 < 4.0 && q.2 > 0.0, "{q:?}"); f.chips[0].1 };
    d.go("click Warmth; wait 100");
    look(&mut d, "case-warm");
    // without the fan it gets warmer
    let id = d.air().flow.mouths[0].id;
    d.s.f.app.trial_remove(id);
    d.go("wait 100");
    d.s.rest().unwrap();
    let warm = d.flowed().0.chips[0].1;
    assert!(cool > 30.0 && warm > cool + 5.0, "{cool} with the fan, {warm} without");
    // it stays with the project
    let w = d.app().work().unwrap().part.trial.flow.clone();
    assert_ne!(w, Flow::default());
    std::fs::remove_dir_all(&p).unwrap();
}
#[test]
fn water_through_a_bent_pipe() {
    let mut d = Desk::new("air-pipe");
    d.go("click New project; key Enter; code b=cylinder(d=20,h=40); code b+=cylinder(d=20,h=40).rotate(X,90); code b-=cylinder(d=14,h=41); code b-=cylinder(d=14,h=41).rotate(X,90); wait 100; key Esc");
    d.go("click Strength and heat; click Air; click Through it; click Water; click Quick; wait 50");
    assert!(d.says("Where does it come in?"), "{}", d.told());
    let top = d.on(-8.5, 0.0, 40.0);
    d.go(&format!("click Pick the way in; click {} {}; click Done; wait 50", top.x, top.y));
    assert!(d.says("Where does it get out?") || d.says("Pick the way out"), "{}", d.told());
    let front = d.on(-8.5, -40.0, 0.0);
    d.go(&format!("click Way out; click {} {}; click Done; wait 100", front.x, front.y));
    // the corner is open behind and below: it says so, and where
    assert!(d.says("It is not closed") && d.says("Open here"), "{}", d.told());
    d.go("click Back to the part; code b+=sphere(d=20); code b-=cylinder(d=14,h=41); code b-=cylinder(d=14,h=41).rotate(X,90); wait 100; key Esc; click Strength and heat; wait 100");
    look(&mut d, "pipe");
    let (f, head) = d.flowed();
    // 1 l/min goes in and comes out; the corner and both ends take 1 to 3 times what the water carries, 5.9 Pa
    assert!(head.starts_with("It takes") && f.mouths.len() == 2 && f.mouths.iter().all(|m| (m.1 - 1.0).abs() < 0.03), "{head} {:?}", f.mouths);
    assert!((6.0..30.0).contains(&f.fall.unwrap()), "{:?}", f.fall);
}

/// A whole assembly stands in the wind like a part, and the question is kept with it.
#[test]
fn an_assembly_in_the_wind() {
    let mut d = Desk::pile("air-bench", &[(20.0, vec![]), (6.0, vec![])]);
    d.go("key F; wait 1000; key Esc; wait 500; click Strength and heat; wait 300; click Air; click Quick; wait 300");
    assert!(d.app().work().unwrap().benched && d.air().asks == Asks::Flow);
    look(&mut d, "assembly");
    let (f, head) = d.flowed();
    let one = f.drag.unwrap();
    assert!(head.starts_with("Pushed with") && (0.3..2.5).contains(&one.cd), "{head} {one:?}");
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // one choice of how finely, not two
    assert!(d.s.place("How finely", 0).is_some() && d.s.place("How finely", 1).is_none());
    d.go("click Back to the assembly; wait 300");
    let text = d.app().project().write();
    assert!(text.starts_with("(cad-project 64 "), "{}", text.lines().next().unwrap());
    let read = app_doc::file::Project::read(&text).unwrap();
    assert!(read.items.iter().any(|i| matches!(&i.what, app_doc::file::What::Assembly(a) if a.trial.asks == Asks::Flow)));
}
