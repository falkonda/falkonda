//! The page for strength and heat, at the desk: from a bare part to an answer, and back.
use crate::trial::{Mood, verdict};
use crate::walk::Desk;
use app_doc::trial::{Asks, Finely, Grip, Push, Trial, Warmth, Way};
use app_trial::Answer;

/// Places on the sample part, as it lies in a window of 1600 x 940: a pocket of a screw, the seat at the elbow, the top.
const SCREW: &str = "493 378";
const SEAT: &str = "1075 552";
const TOP: &str = "600 370";

impl Desk {
    fn at_trial(name: &str) -> Self {
        let mut d = Self::new(name);
        d.go("sample; wait 300; click Strength and heat; click Quick; wait 100");
        assert!(d.app().test().is_some(), "{}", d.told());
        d
    }
    #[track_caller]
    fn trial(&self) -> &Trial { &self.app().work().unwrap().part.trial }
    #[track_caller]
    fn answer(&self) -> (Mood, &Answer) { let p = self.app().test().unwrap(); let q = p.question().unwrap(); let a = p.answer_to(q).expect("no answer"); (verdict(q, a).mood, a) }
    fn peak(&self) -> f64 { let p = self.app().test().unwrap(); self.answer().1.strain.as_ref().unwrap().peak.stress * p.question().unwrap().ask.times() }
}

#[test]
fn a_beginner_finds_out_whether_it_holds() {
    let mut d = Desk::at_trial("trial");
    // the page says what to do first
    assert!(d.says("Nothing holds it yet") && d.says("Add a hold"));
    d.go(&format!("click Add a hold; click {SCREW}; wait 100; click Take all 6 alike; click Done; wait 100"));
    assert_eq!((d.trial().holds.len(), d.trial().holds[0].faces.len(), d.trial().holds[0].grip), (1, 6, Grip::Fixed));
    assert!(d.says("Nothing pulls on it yet"));
    d.go(&format!("click Add a force; click {SEAT}; wait 100; click Done; wait 100"));
    assert!(d.says("Holds.") && d.says("Highest stress") && d.says("How far to trust it"), "it says nothing");
    let (mood, a) = d.answer();
    assert!(mood == Mood::Good && !a.rough && a.cells > 5000);
    let one = d.peak();
    assert!((5.0..12.0).contains(&one), "{one}");
    // the colours are on the part, and the pointer reads them
    assert!(d.app().test().unwrap().on.as_ref().is_some_and(|o| o.2));
    d.go("move 760 560; wait 100");
    assert!(d.app().test().unwrap().read.is_some());
    // sixty times the load is too much. The same answer serves, only larger
    d.go("click 225 357; key Ctrl A; type 6000; key Enter; wait 100");
    assert_eq!(d.trial().cases[0].loads[0].size, 6000.0);
    assert!((d.peak() / one - 60.0).abs() < 1e-6);
    assert!(d.answer().0 == Mood::Bad && d.says("Does not hold.") && d.says("What helps"));
    d.go("key Ctrl Z; wait 100");
    assert!(d.says("Holds.") && d.trial().cases[0].loads[0].size == 100.0);
    // the weakest spot comes to the eye
    let from = d.app().work().unwrap().seen_at(kern_math::Vec3::new(0.0, 0.0, 0.0));
    d.go("key W; wait 900");
    let to = d.app().work().unwrap().seen_at(kern_math::Vec3::new(0.0, 0.0, 0.0));
    assert!((from.x - to.x).abs() + (from.y - to.y).abs() > 20.0, "it did not turn");
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // and back to the part, which has its own colour again
    d.go("click Back to the part; wait 100");
    assert!(d.app().test().is_none() && d.app().work().unwrap().tool.is_none());
}

#[test]
fn what_was_asked_is_saved_with_the_part() {
    let mut d = Desk::at_trial("trial-saved");
    d.go(&format!("key H; click {SCREW}; wait 100; click Take all 6 alike; key Enter; key T; click {SEAT}; wait 100; click Done; wait 100"));
    let was = d.trial().clone();
    assert_eq!((was.cases[0].loads[0].push, was.finely), (Push::Twist, Finely::Quick));
    let text = crate::trial::report(d.app().work().unwrap());
    d.go("key Ctrl S; wait 100");
    let p = d.app().file.path.clone().expect("it was not saved");
    d.go(&format!("home; wait 100; open {}; wait 300", p.display()));
    assert_eq!(d.trial(), &was);
    // the command says the same, without the page
    assert!(d.app().test().is_none());
    assert_eq!(crate::trial::report(d.app().work().unwrap()), text);
    assert!(text.contains("Holds") && text.contains("Highest stress") && text.contains("no promise"), "{text}");
}

#[test]
fn a_part_that_can_still_move_gets_no_answer() {
    let mut d = Desk::at_trial("trial-loose");
    // it lies on its top face and slides: the pull along that face takes it away
    d.go(&format!("key H; click {TOP}; wait 100; click Slides; click Done; key F; click {SEAT}; wait 100; click Done; wait 100"));
    assert_eq!(d.trial().holds[0].grip, Grip::Slides);
    assert!(d.says("It can still move") && d.says("Hold one more face"));
    d.go(&format!("click Hold one more face; click {SCREW}; wait 100; click Take all 6 alike; click Done; wait 100"));
    assert!(d.says("Holds."), "with screws it holds");
}

#[test]
fn a_warm_part_says_how_warm() {
    let mut d = Desk::at_trial("trial-heat");
    d.go("click Heat; wait 100");
    assert!(d.trial().asks == Asks::Heat && d.says("Nothing warms it yet"));
    d.go(&format!("click Add a heat source; click {TOP}; wait 100; click Done; wait 100"));
    assert_eq!(d.trial().warms[0].kind, Warmth::Heats);
    let warm = |d: &Desk| d.answer().1.warmed.as_ref().unwrap().most.1;
    let still = warm(&d);
    assert!((35.0..60.0).contains(&still), "{still}");
    // what goes in comes out
    let out = d.answer().1.warmed.as_ref().unwrap().air;
    assert!((out - 5.0).abs() < 0.05, "{out}");
    d.go("click Fan; wait 100");
    assert!(warm(&d) < still - 5.0);
    assert_eq!(d.s.cut(), Vec::<String>::new());
}

#[test]
fn cases_stand_beside_each_other() {
    let mut d = Desk::at_trial("trial-cases");
    d.go(&format!("key H; click {SCREW}; wait 100; click Take all 6 alike; click Done; key F; click {SEAT}; wait 100; click Done; wait 100"));
    d.go(&format!("click 243 227; wait 100; key F; click {SEAT}; wait 100"));
    let id = d.trial().case().unwrap().loads[0].id;
    // the other way round it is just as strong: the part is as strong in pull as in push
    d.go("click Turn it around; wait 100");
    assert!(matches!(d.trial().push(id).unwrap().way, Way::To(_)));
    let p = d.app().test().unwrap();
    let l: Vec<f64> = p.questions().iter().map(|q| p.answer_to(q).unwrap().strain.as_ref().unwrap().holds).collect();
    assert_eq!(l.len(), 2);
    assert!((l[0] / l[1] - 1.0).abs() < 0.05, "{l:?}");
}

/// The pages for pictures, drawings and strength take turns: only one is open, and the part looks as always when all are closed.
#[test]
fn one_page_at_a_time() {
    let mut d = Desk::at_trial("trial-turns");
    let open = |d: &Desk| (d.app().test().is_some(), d.app().paper().is_some(), d.app().page().is_some());
    d.go("key Ctrl K; type drawing; key Enter; wait 100");
    assert_eq!(open(&d), (false, true, false));
    d.s.f.app.open_trial(Some(Asks::Heat));
    d.go("wait 100");
    assert_eq!(open(&d), (true, false, false));
    (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (3, true);
    d.s.f.app.open_picture();
    d.go("wait 100");
    assert_eq!(open(&d), (false, false, true));
    d.s.f.app.open_trial(None);
    d.go("wait 100; key Esc; wait 100");
    assert_eq!(open(&d), (false, false, false));
}

/// A part that was asked something can go into an assembly. Both are kept, and the assembly says where strength is found.
#[test]
fn beside_an_assembly_it_is_kept() {
    let mut d = Desk::at_trial("trial-asm");
    d.go(&format!("key H; click {SCREW}; wait 100; click Take all 6 alike; key Enter; key T; click {SEAT}; wait 100; click Done; wait 100"));
    let (was, name) = (d.trial().clone(), d.app().work().unwrap().part.name.clone());
    d.go(&format!("click 202 22; wait 300; click Assembly with {name}; wait 500"));
    let mech = d.app().asm().expect("no assembly is open").doc.mech.to_text();
    assert!(d.app().test().is_none(), "the page stayed open over the assembly");
    d.s.f.app.open_trial(None);
    d.go("wait 100");
    assert!(d.app().test().is_none() && d.told().starts_with("Open one of its parts first"), "{}", d.told());
    let text = d.app().project().write();
    assert!(text.starts_with("(cad-project 10 "), "{}", text.lines().next().unwrap());
    d.go("key Ctrl S; wait 100");
    let p = d.app().file.path.clone().expect("it was not saved");
    d.go(&format!("home; wait 100; open {}; wait 500", p.display()));
    assert_eq!(d.app().project().write(), text);
    assert_eq!(d.app().works.iter().find(|w| w.asm.is_none()).unwrap().part.trial, was);
    assert_eq!(d.app().works.iter().find_map(|w| w.asm.as_ref()).unwrap().doc.mech.to_text(), mech);
}

/// A hole and its mirror image are two steps, and are alike all the same.
#[test]
fn a_mirrored_hole_is_like_the_first() {
    let mut d = Desk::block("trial-mirror", 60.0, 60.0, 10.0);
    d.go("key H").hit(20.0, 0.0, 10.0).go("key Enter; step Screw hole; key Shift M; key Enter; key Esc; wait 300");
    d.go("click Strength and heat; wait 100; click Add a hold");
    let top = d.on(-20.0, -20.0, 10.0);
    d.go(&format!("click {} {}; wait 60", top.x, top.y));
    assert!(!d.says("alike"), "nothing is like the top");
    // the wall of the first hole in its place
    let id = d.trial().holds[0].id;
    let wall = { let w = d.app().work().unwrap(); let s = &w.shown[0]; let i = s.seen.faces.iter().position(|q| q.hollow).expect("a bore"); s.solid.faces[i] };
    d.s.f.app.trial_set(|t| if let Some(l) = t.faces_mut(id) { *l = vec![wall]; });
    d.go("wait 60; click Take all 2 alike; wait 60");
    assert_eq!(d.trial().holds[0].faces.len(), 2, "{}", d.told());
}
