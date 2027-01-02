//! The page for strength and heat, at the desk: from a bare part to an answer, and back.
use crate::trial::{Mood, verdict};
use crate::walk::Desk;
use app_doc::trial::{Asks, Finely, Grip, Push, Trial, Warmth, Way};
use app_doc::file::{Project, What};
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
    let text = crate::trial::report(d.app().work().unwrap(), &[]);
    d.go("key Ctrl S; wait 500");
    let p = d.app().file.path.clone().expect("it was not saved");
    d.go(&format!("home; wait 100; open {}; wait 300", p.display()));
    assert_eq!(d.trial(), &was);
    // the command says the same, without the page
    assert!(d.app().test().is_none());
    assert_eq!(crate::trial::report(d.app().work().unwrap(), &[]), text);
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

/// Two plates with screws between them are asked the same way as a part. What was said is kept with the assembly.
#[test]
fn a_screwed_assembly_is_asked_like_a_part() {
    use crate::walk_fasten::hole;
    use app_doc::steps::{Fit, Head};
    let at = [(-20.0, 0.0), (20.0, 0.0)];
    let mut d = Desk::pile("trial-bench", &[(20.0, vec![hole(Fit::Thread, "M5", Head::None, &at)]), (6.0, vec![hole(Fit::Clear, "M5", Head::None, &at)])]);
    d.go("key F; wait 1000; click Fill 2 holes; wait 2500; key Esc; wait 500; click Strength and heat; wait 300");
    d.s.f.app.trial_set(|t| t.finely = app_doc::trial::Finely::Quick);
    d.go("wait 100");
    let mech = d.app().asm().unwrap().doc.mech.to_text();
    assert!(d.app().test().is_some() && d.says("Nothing holds it yet"), "{}", d.told());
    // both screws are found, and what lies on each other is told before anything is asked
    assert!(d.says("2 screws are found and tightened by themselves.") && d.says("Press and rub: a screw presses them together"));
    let (low, high) = (d.on(0.0, -20.0, 10.0), d.on(0.0, -20.0, 23.0));
    d.go(&format!("click Add a hold; click {} {}; wait 100; click Done; wait 100", low.x, low.y));
    assert!(d.trial().holds[0].faces[0].comp != 0 && d.says("Nothing pulls on it yet"));
    d.go(&format!("click Add a force; click {} {}; wait 100; click Done; wait 500", high.x, high.y));
    let (mood, a) = d.answer();
    assert!(!a.rough && a.bolts.len() == 2 && a.bolts.iter().all(|b| b.held && b.grips && b.tight > 3000.0), "{:?}", a.bolts);
    let p = a.pairs.iter().find(|p| p.why == app_trial::Why::Screwed).unwrap();
    assert!(p.presses > 6000.0 && !p.slips && (p.holds / 100.0 - 1.0).abs() < 0.1, "{p:?}");
    assert!(mood == Mood::Good && d.says("Holds."), "{}", d.told());
    assert_eq!(d.s.cut(), Vec::<String>::new());
    let told = d.s.f.app.trial_report().unwrap();
    assert!(told.contains("Holds.") && told.contains("Cap screw M5") && told.contains("friction holds"), "{told}");
    // the hardest place is at a screw, between the parts: nobody could see it, so the plate in the way steps aside
    let p = d.app().trial_peak().unwrap();
    assert!(d.app().test().unwrap().inside, "{p:?}");
    d.go("click Show the weakest spot; wait 1500");
    let w = d.app().work().unwrap();
    assert!((w.cut.open || !w.aside.is_empty() && w.aside.iter().all(|i| !w.scene.items[*i].visible)) && d.says("Show everything again"), "{}", d.told());
    d.go("click Show everything again; wait 300");
    let w = d.app().work().unwrap();
    assert!(!w.cut.open && w.scene.items.iter().all(|i| i.visible) && d.says("Show the weakest spot"));
    d.go("click Show the weakest spot; wait 300");
    let was = d.trial().clone();
    d.go("click Back to the assembly; wait 300");
    assert!(d.app().test().is_none() && d.app().work().unwrap().shown.is_empty() && !d.app().work().unwrap().cut.open);
    assert_eq!(d.app().asm().unwrap().doc.mech.to_text(), mech);
    let text = d.app().project().write();
    assert!(text.starts_with("(cad-project 55 "), "{}", text.lines().next().unwrap());
    d.go("key Ctrl S; wait 500");
    let p = d.app().file.path.clone().expect("it was not saved");
    // the file holds the question, too
    let read = Project::read(&std::fs::read_to_string(p).unwrap()).unwrap();
    assert!(read.items.iter().any(|i| matches!(&i.what, What::Assembly(a) if a.trial == was)));
}

/// How it swings: in the air, held, and with a motor on it.
#[test]
fn a_beginner_finds_out_how_it_swings() {
    let mut d = Desk::at_trial("trial-swing");
    d.go("click Vibration; wait 100");
    assert!(d.trial().asks == Asks::Swing && d.says("Click one to see it move. It is shown much larger and slower than it is."));
    let first = |d: &Desk| d.answer().1.swung.as_ref().map(|s| (s.ways[0].hz, s.free)).unwrap();
    let free = first(&d);
    assert!(free.1 == 6 && free.0 > 100.0, "{free:?}");
    d.go(&format!("key H; click {SCREW}; wait 100; click Take all 6 alike; click Done; wait 100"));
    let held = first(&d);
    assert!(held.1 == 0 && held.0 > 100.0, "{held:?}");
    let hz = crate::trial::hertz(d.answer().1.swung.as_ref().unwrap().ways[1].hz);
    let p = d.s.spot(&[hz.english()]).unwrap();
    d.go(&format!("click {} {}; wait 300", p.x, p.y));
    assert_eq!(d.app().test().unwrap().way, 1);
    // just as fast as it swings by itself
    d.s.f.app.trial_number(0, "shakes", held.0.round());
    d.s.f.app.settle();
    d.go("wait 300");
    assert!(d.answer().0 == Mood::Bad && d.says("Too close.") && d.says("What helps"));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    assert!(d.s.f.app.trial_report().unwrap().contains("Vibration: Too close."));
}

/// A part that was asked something can go into an assembly. Both are kept, and the assembly can be asked, too.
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
    assert!(d.app().test().is_some() && d.says("Nothing holds it yet"), "{}", d.told());
    d.go("key Esc; wait 100");
    assert!(d.app().test().is_none());
    let text = d.app().project().write();
    assert!(text.starts_with("(cad-project 10 "), "{}", text.lines().next().unwrap());
    d.go("key Ctrl S; wait 500");
    let p = d.app().file.path.clone().expect("it was not saved");
    d.go(&format!("home; wait 100; open {}; wait 500", p.display()));
    assert_eq!(d.app().project().write(), text);
    assert_eq!(d.app().works.iter().find(|w| w.asm.is_none()).unwrap().part.trial, was);
    assert_eq!(d.app().works.iter().find_map(|w| w.asm.as_ref()).unwrap().doc.mech.to_text(), mech);
}

/// A plate with two screws and a hole where something hangs, with its question asked already.
fn hanger() -> app_doc::Part {
    use app_doc::steps::*;
    use app_doc::trial::{Case, Comes, Hold, Load};
    let mut p = app_doc::Part::new("Hanger");
    p.add(Does::Simple(Simple { w: 100.0.into(), l: 50.0.into(), h: 6.0.into(), ..Default::default() }));
    let faces = |p: &app_doc::Part, f: &dyn Fn(&kern_occt::show::ShownFace) -> bool| -> Vec<app_doc::Face> {
        let e = app_engine::Engine::default();
        let b = e.build(p, &Default::default()).unwrap();
        let s = e.seen(&b.bodies[0], app_engine::fine_for(100.0)).unwrap();
        b.bodies[0].faces.iter().zip(&s.faces).filter(|q| f(q.1)).map(|q| *q.0).collect()
    };
    let top = On::Face(faces(&p, &|q| q.out.z > 0.9)[0]);
    p.add(Does::Hole(Hole { on: top, spots: [[-42.0, 17.0], [-42.0, -17.0], [42.0, 0.0]].iter().map(|q: &[f64; 2]| Spot { x: q[0].into(), y: q[1].into() }).collect(), fit: Fit::Plain, head: Head::None, d: 6.0.into(), ..Default::default() }));
    let bore = |p: &app_doc::Part, left: bool| faces(p, &|q| matches!(q.sits, kern_occt::show::Sits::Cylinder { o, .. } if q.hollow && (o.x < 0.0) == left));
    let (held, pin) = (bore(&p, true), bore(&p, false));
    p.trial.finely = Finely::Quick;
    p.trial.holds = vec![Hold { id: 1, faces: held, grip: Grip::Fixed }];
    p.trial.cases = vec![Case { id: 3, name: "Pull".into(), loads: vec![Load { id: 2, faces: pin, push: app_doc::trial::Push::Force, size: 400.0, way: app_doc::trial::Way::To([-90.0, 0.0]), even: false }], weight: false, comes: Comes::Once, often: 1e6 }];
    p
}
/// Makes it lighter with the mouse, looks through the answers, and goes back.
#[test]
fn a_beginner_makes_it_lighter() {
    let mut d = Desk::new("lighter");
    let at = std::env::temp_dir().join(format!("cad-walk-{}-lighter", std::process::id())).join("hanger.cad");
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    let mut f = app_doc::Project::new("Hanger");
    f.add(app_doc::What::Part(hanger()));
    f.save_to(&at).unwrap();
    d.go(&format!("open {}; wait 300; click Strength and heat; wait 100", at.display()));
    // it holds many times over, so the answer itself offers it
    assert!(d.says("Holds.") && d.says("More than enough?"));
    let steps = d.app().work().unwrap().part.steps.len();
    d.go("click Make it lighter; wait 100");
    assert!(d.says("How it is made") && d.says("What stays") && d.s.cut().is_empty(), "{:?}", d.s.cut());
    d.go("click Find lighter shapes; wait 100");
    let (p, l) = (d.app().test().unwrap(), d.app().light().unwrap());
    assert!(l.why.is_none(), "{}", d.told());
    println!("{}", crate::lighter::report(p, Some(1)));
    assert!(l.list.len() >= 3 && l.at(&d.app().work().unwrap().part) == Some(1));
    // the lightest is on the part, as steps like any others, and the page answers the same for it
    let (was, now) = (l.list[0].grams, l.list[1].grams);
    let holds = l.list[1].holds;
    assert!(now < 0.9 * was && holds >= 2.0, "{was} {now} {holds}");
    let part = &d.app().work().unwrap().part;
    assert!(part.steps.len() >= steps + 2 && part.steps.last().unwrap().name.starts_with("Lighter, cut"));
    let page = { let p = d.app().test().unwrap(); let q = p.question().unwrap(); crate::trial::ends(q, p.answer_to(q).unwrap())[0].1 };
    assert!((page / holds - 1.0).abs() < 1e-6, "{page} {holds}");
    let (first, own) = { let l = d.app().light().unwrap(); (crate::lighter::weighs(l, 1), crate::lighter::weighs(l, 0)) };
    assert!(d.says(first.english()) && d.says(own.english()) && d.s.cut().is_empty(), "{:?}", d.s.cut());
    // a click shows the next one, another the part as it was, and undo goes the same way back
    d.go(&format!("click {}; wait 200", own.english()));
    assert_eq!(d.app().work().unwrap().part.steps.len(), steps);
    d.go("key Ctrl Z; wait 200");
    assert!(d.app().work().unwrap().part.steps.len() > steps);
    d.go("click Keep this one; wait 200");
    assert!(d.app().light().is_none() && d.says("Holds."));
    // what the command `--lighter new.cad` does at its end
    let new = at.with_file_name("new.cad");
    d.go(&format!("save {}; wait 300", new.display()));
    assert_eq!(app_doc::Project::open(&new).unwrap().items.iter().find_map(|i| i.part()).unwrap().steps, d.app().work().unwrap().part.steps);
}

/// The instructions and the strength of an assembly are never open at the same time, and each leaves the assembly whole.
#[test]
fn instructions_and_strength_take_turns() {
    use crate::walk_fasten::hole;
    use app_doc::steps::{Fit, Head};
    let at = [(0.0, 0.0)];
    let mut d = Desk::pile("trial-howto", &[(20.0, vec![hole(Fit::Thread, "M5", Head::None, &at)]), (6.0, vec![hole(Fit::Clear, "M5", Head::None, &at)])]);
    let whole = |d: &Desk| d.app().work().unwrap().scene.items.iter().filter(|i| i.visible).count();
    d.go("key Esc; wait 500");
    let all = whole(&d);
    d.go("click Assembly instructions; wait 800");
    assert!(d.app().howto().is_some());
    d.s.f.app.open_trial(None);
    d.go("wait 300");
    assert!(d.app().howto().is_none() && d.app().test().is_some() && whole(&d) == all, "{}", d.told());
    d.s.f.app.open_howto();
    d.go("wait 300");
    assert!(d.app().howto().is_some() && d.app().test().is_none() && d.app().work().unwrap().mounts().is_some());
    d.go("click Close; wait 1500");
    assert!(d.app().howto().is_none() && whole(&d) == all);
    // every tool of the assembly puts the page away, also one out of the search
    let tools: [fn(&mut crate::app::App); 5] = [|a| a.repeat_start(false), |a| a.join_start(), |a| a.link_start(), |a| a.show_list(true), |a| a.cable_start(app_doc::cables::Sort::Cable)];
    for start in tools {
        d.s.f.app.open_trial(None);
        d.go("wait 300");
        assert!(d.app().test().is_some());
        let a = d.app().asm().unwrap();
        assert!(a.want.is_none() && a.joining.is_none() && a.swap.is_none() && a.cables.making.is_none() && !a.list, "nothing half done stays behind the page");
        start(&mut d.s.f.app);
        d.go("wait 300");
        assert!(d.app().test().is_none() && d.app().work().unwrap().mounts().is_some());
    }
}
