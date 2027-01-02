//! Tolerance stack-ups, used the way somebody at the desk would: two faces are clicked, the page says how it fits, and is told what to change.
use crate::asm::Asm;
use crate::asm::stack::{Answer, Line, Page, read};
use crate::walk::Desk;
use app_doc::app_joint::{Connector, Kind, Place, Taken};
use app_doc::assembly::{Assembly, Comp, Grip, Of};
use app_doc::file::{Project, What};
use app_doc::norms::{Norm, family};
use app_doc::steps::{Does, Fit, Hole, Pick, Simple};
use app_doc::Part;
use kern_math::Vec3;
use kern_occt::show::Sits;
use std::sync::Arc;

fn block(name: &str, size: [f64; 3]) -> Part {
    let mut p = Part::new(name);
    p.material = "al6061".into();
    p.add(Does::Simple(Simple { x: 0.0.into(), y: 0.0.into(), w: size[0].into(), l: size[1].into(), h: size[2].into(), ..Simple::default() }));
    p
}
pub(crate) fn comp(of: u32) -> Comp { Comp { of: Of::Part(of), ..Comp::default() } }
/// A motor 30 high between two walls of 35, with a lid on top: 5 mm of air.
fn housing() -> Project {
    let mut p = Project::new("Housing");
    let mut a = Assembly::new("Housing");
    let floor = p.add(What::Part(block("Floor", [80.0, 60.0, 5.0])));
    let wall = p.add(What::Part(block("Wall", [80.0, 4.0, 35.0])));
    let motor = p.add(What::Part(block("Motor", [40.0, 30.0, 30.0])));
    let lid = p.add(What::Part(block("Lid", [80.0, 60.0, 3.0])));
    a.insert("Floor", comp(floor), Place::HOME);
    for y in [-28.0, 28.0] { a.insert("Wall", comp(wall), Place::shift(0.0, y, 5.0)); }
    a.insert("Motor", comp(motor), Place::shift(0.0, 0.0, 5.0));
    a.insert("Lid", comp(lid), Place::shift(0.0, 0.0, 40.0));
    p.add(What::Assembly(a));
    p
}
impl Desk {
    fn here(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    fn gap_page(&self) -> &Page { self.app().stack().expect("the page is not open") }
    fn gap_answer(&self) -> Arc<Answer> { match self.gap_page().answer() { Some(Ok(a)) => a.clone(), Some(Err(e)) => panic!("{}", e.english()), None => panic!("no answer: {}", self.told()) } }
    fn stacked(name: &str, p: &Project) -> Self {
        let mut d = Self::new(name);
        std::fs::create_dir_all(&d.home).unwrap();
        let f = d.home.join("it.cad");
        p.clone().save_to(&f).unwrap();
        d.go(&format!("open {}; wait 1500", f.display()));
        let to = d.app().works.iter().find(|w| w.asm.is_some()).map(|w| w.id);
        d.s.f.app.go(to);
        d.go("wait 1000");
        d
    }
    /// Turns the view to look from there, and clicks what is at a place.
    fn click_from(&mut self, from: Vec3, at: Vec3) {
        self.s.f.app.look_along(from);
        self.go("wait 900");
        let p = self.app().work().unwrap().seen_at(at);
        self.go(&format!("click {} {}; wait 600", p.x, p.y));
    }
}

/// The gap over the motor, which may be at most 5.2 mm and sometimes is more.
pub(crate) fn watched(name: &str) -> Desk {
    let mut d = Desk::stacked(name, &housing());
    d.go("key Ctrl K; type Tolerance stack-up; wait 200; key Enter; wait 500");
    d.click_from(Vec3::new(1.0, 0.15, 0.25), Vec3::new(18.0, 0.0, 35.0));
    d.click_from(Vec3::new(1.0, 0.15, -0.35), Vec3::new(36.0, 5.0, 40.0));
    d.go("wait 1500; click any#1; type 5.2; key Enter; wait 1500");
    d
}

#[test]
fn a_motor_under_a_lid() {
    let mut d = Desk::stacked("stack-housing", &housing());
    d.go("key Ctrl K; type Tolerance stack-up; wait 200; key Enter; wait 500");
    assert!(d.says("Between which two faces?"));
    d.click_from(Vec3::new(1.0, 0.15, 0.25), Vec3::new(18.0, 0.0, 35.0));
    assert!(d.gap_page().first.is_some(), "{}", d.told());
    d.click_from(Vec3::new(1.0, 0.15, -0.35), Vec3::new(36.0, 5.0, 40.0));
    d.go("wait 1500");
    let a = d.gap_answer();
    // 35 ±0.3 minus 30 ±0.2, as ISO 2768-m has them: 4.5 to 5.5, and ±√(0.3² + 0.2²) for nearly all
    assert!((a.chain.gap - 5.0).abs() < 1e-9 && (a.worst.0 - 4.5).abs() < 1e-9 && (a.worst.1 - 5.5).abs() < 1e-9, "{:?}", a.worst);
    assert!((a.usual.0 - (5.0 - 0.13f64.sqrt())).abs() < 1e-4, "{:?}", a.usual);
    assert_eq!(a.lines.iter().filter(|l| matches!(l, Line::Size(_))).count(), 2);
}
#[test]
fn tolerances_are_read_as_people_write_them() {
    let r = |w: &str| read(w, 20.0).map(|t| t.map(|t| (t.0, t.1)));
    assert_eq!((r("0.1"), r("±0,1"), r("+0.1 -0.05"), r("0 / -0.12"), r("")), (Ok(Some((0.1, -0.1))), Ok(Some((0.1, -0.1))), Ok(Some((0.1, -0.05))), Ok(Some((0.0, -0.12))), Ok(None)));
    assert_eq!((r("+0.14"), r("−0.06"), r("H7"), r("h6")), (Ok(Some((0.14, 0.0))), Ok(Some((0.0, -0.06))), Ok(Some((0.021, 0.0))), Ok(Some((0.0, -0.013)))));
    assert!(r("about 0.1").is_err() && r("1 2 3").is_err() && r("H77").is_err());
}
#[test]
fn made_to_fit_kept_and_told() {
    let mut d = Desk::stacked("stack-mend", &housing());
    d.go("key Ctrl K; type Tolerance stack-up; wait 200; key Enter; wait 500");
    d.click_from(Vec3::new(1.0, 0.15, 0.25), Vec3::new(18.0, 0.0, 35.0));
    // the same face again puts it down
    d.click_from(Vec3::new(1.0, 0.15, 0.25), Vec3::new(18.0, 0.0, 35.0));
    assert!(d.gap_page().first.is_none());
    d.click_from(Vec3::new(1.0, 0.15, 0.25), Vec3::new(18.0, 0.0, 35.0));
    d.click_from(Vec3::new(1.0, 0.15, -0.35), Vec3::new(36.0, 5.0, 40.0));
    d.go("wait 1500; click any#1; type 5.2; key Enter; wait 1500");
    let a = d.gap_answer();
    // half a normal spread of 0.36/3 lies under 0.2: 4.8 % are too wide
    assert!(!a.fits && (a.fails - 0.048).abs() < 0.001 && d.says("Make it fit"), "{} {}", a.fails, d.app().stack_told().unwrap());
    d.go("click Make it fit; wait 1500");
    let a = d.gap_answer();
    assert!(a.fits && a.worst.1 <= 5.2 + 1e-9 && a.worst.1 > 5.15 && a.worst.0 >= 0.0, "{:?}\n{}", a.worst, d.app().stack_told().unwrap());
    assert!(!d.here().doc.stacks.told.is_empty());
    d.go("key Ctrl Z; wait 1500");
    assert!(d.here().doc.stacks.told.is_empty() && !d.gap_answer().fits, "{}", d.app().stack_told().unwrap());
    // typed by hand, for both sizes
    d.go("click 5.2; key Ctrl A; key Del; key Enter; wait 1000; click ±0.3; key Ctrl A; type +0.1 -0.05; key Enter; wait 1000");
    let a = d.gap_answer();
    assert!((a.worst.0 - 4.75).abs() < 1e-9 && (a.worst.1 - 5.3).abs() < 1e-9, "{:?}", a.worst);
    // the table, and the file with everything in it
    let (s, w) = (d.app().stack_now().unwrap().clone(), d.gap_page().world.clone().unwrap());
    let t = crate::asm::stack_out::csv(&s, &a, &w);
    assert!(t.contains("Wall,Length,35,0.1,-0.05,1,") && t.contains("Largest,,5.3") && t.contains("Typed here"), "{t}");
    let f = d.home.join("it.cad");
    d.go("key Ctrl S; wait 800");
    let mut e = Desk::new("stack-again");
    e.go(&format!("open {}; wait 1500", f.display()));
    let to = e.app().works.iter().find(|w| w.asm.is_some()).map(|w| w.id);
    e.s.f.app.go(to);
    e.go("wait 1000; key Ctrl K; type Tolerance stack-up; wait 200; key Enter; wait 1500");
    assert_eq!(e.gap_answer().worst, a.worst);
    assert_eq!(e.here().doc.stacks, d.here().doc.stacks);
    // a place where they touch is left out: there is no other way round, and it can be taken back
    let (p, q) = a.lines.iter().find_map(|l| if let Line::Touch { a, b } = l { Some((*a, *b)) } else { None }).unwrap();
    e.s.f.app.stack_skip(p, q);
    e.go("wait 1500");
    assert!(e.says("Pick two other faces") && e.app().stack_told().unwrap().contains("Nothing leads from one to the other"));
    e.go("click Take them back; wait 1500");
    assert_eq!(e.gap_answer().worst, a.worst);
    // what moves moves the gap too
    e.go("key Esc; key Esc");
    assert!(e.app().stack().is_none());
}
#[test]
fn a_drawing_says_it() {
    let mut d = Desk::stacked("stack-paper", &housing());
    let asm = d.app().here;
    let motor = d.app().works.iter().find(|w| w.part.name == "Motor").unwrap().id;
    d.s.f.app.go(Some(motor));
    d.go("wait 500; click Drawing; wait 800; key Esc; key Esc; wait 300");
    let w = d.s.f.app.works.iter_mut().find(|w| w.id == motor).unwrap();
    for q in &mut Arc::make_mut(&mut w.part.sheets[0]).sizes { q.tolerance = app_paper::Tolerance::Limits { up: 0.07, lo: -0.02 }; }
    w.changed();
    d.s.f.app.go(asm);
    d.go("wait 1000; key Ctrl K; type Tolerance stack-up; wait 200; key Enter; wait 500");
    d.click_from(Vec3::new(1.0, 0.15, 0.25), Vec3::new(18.0, 0.0, 35.0));
    d.click_from(Vec3::new(1.0, 0.15, -0.35), Vec3::new(36.0, 5.0, 40.0));
    d.go("wait 1500");
    let a = d.gap_answer();
    assert!((a.worst.0 - 4.63).abs() < 1e-9 && (a.worst.1 - 5.32).abs() < 1e-9, "{:?}\n{}", a.worst, d.app().stack_told().unwrap());
}
/// Two plates on one dowel pin: their sides should be level.
#[test]
fn two_plates_on_a_pin() {
    let mut p = Project::new("Plates");
    let mut a = Assembly::new("Plates");
    for i in 0..2 {
        let mut q = block(if i == 0 { "Lower" } else { "Upper" }, [60.0, 40.0, 10.0]);
        q.add(Does::Hole(Hole { fit: Fit::Plain, head: app_doc::steps::Head::None, d: 6.0.into(), spots: vec![app_doc::steps::Spot::default()], flip: true, ..Hole::default() }));
        let id = p.add(What::Part(q));
        a.insert(if i == 0 { "Lower" } else { "Upper" }, comp(id), Place::shift(0.0, 0.0, 10.0 * f64::from(i)));
    }
    let mut s = Part::new("Dowel pin");
    let mut n = Norm::new(family("iso8734").unwrap());
    (n.size, n.len) = ("6".into(), 16.0.into());
    s.add(Does::Norm(n));
    let id = p.add(What::Part(s));
    a.insert("Dowel pin", comp(id), Place::shift(0.0, 0.0, 18.0));
    p.add(What::Assembly(a));
    let mut d = Desk::stacked("stack-pin", &p);
    d.go("key Ctrl K; type Tolerance stack-up; wait 200; key Enter; wait 500");
    d.click_from(Vec3::new(1.0, 0.3, 0.3), Vec3::new(30.0, 3.0, 5.0));
    d.click_from(Vec3::new(1.0, 0.3, 0.3), Vec3::new(30.0, 3.0, 15.0));
    d.go("wait 1500");
    let a = d.gap_answer();
    // 30 from face to axis is ±0.2 in both, and H7 on m6 leaves at most (12 − 4) µm of play in each hole, half to each side
    assert!(a.step && (a.worst.0 + 0.408).abs() < 2e-4 && (a.worst.1 - 0.408).abs() < 2e-4, "{:?}", a.worst);
    assert_eq!(a.lines.iter().filter(|l| matches!(l, Line::Play { .. })).count(), 2);
    assert!(a.keys.iter().any(|k| k.row.tol.fit == "H7") && d.says("lies anywhere"), "the page says where the pin lies");
}
/// A crank, a rod, how far the slider runs beside, and the angle.
const CRANK: [f64; 4] = [40.0, 120.0, 12.0, 1.1];
/// A crank, a rod and a slider with a stop, and both faces of the gap between them picked.
pub(crate) fn crank(name: &str) -> (Desk, Vec3) {
    let [r, l, off, phi] = CRANK;
    let hole = |x: f64| Does::Hole(Hole { fit: Fit::Plain, head: app_doc::steps::Head::None, d: 6.0.into(), spots: vec![app_doc::steps::Spot { x: x.into(), ..Default::default() }], flip: true, ..Hole::default() });
    let bar = |name: &str, long: f64| { let mut q = block(name, [long + 16.0, 12.0, 5.0]); q.add(hole(-long / 2.0)); q.add(hole(long / 2.0)); q };
    let mut p = Project::new("Crank");
    let mut a = Assembly::new("Crank");
    let mut frame = Part::new("Frame");
    frame.add(Does::Simple(Simple { x: 100.0.into(), w: 300.0.into(), l: 120.0.into(), h: 5.0.into(), ..Simple::default() }));
    frame.add(Does::Simple(Simple { x: 240.0.into(), w: 10.0.into(), l: 40.0.into(), h: 15.0.into(), ..Simple::default() }));
    frame.add(hole(0.0));
    let mut slider = block("Slider", [20.0, 20.0, 5.0]);
    slider.add(hole(0.0));
    let pin = Vec3::new(r * phi.cos(), r * phi.sin(), 0.0);
    let run = (l * l - (off - pin.y).powi(2)).sqrt();
    let (x, tilt) = (pin.x + run, ((off - pin.y) / run).atan());
    let v = Vec3::new;
    let turn = |x: f64, y: f64, z: f64, by: f64| Place { at: v(x, y, z), ..Place::turned(Vec3::ZERO, Vec3::Z, by.to_degrees()).unwrap() };
    let mut add = |q: Part, at: Place| { let (n, i) = (q.name.clone(), p.add(What::Part(q))); a.insert(&n, comp(i), at) };
    let (f, c, o, s) = (add(frame, Place::HOME), add(bar("Crank", r), turn(pin.x / 2.0, pin.y / 2.0, 5.0, phi)), add(bar("Rod", l), turn((pin.x + x) / 2.0, (pin.y + off) / 2.0, 10.0, tilt)), add(slider, turn(x, off, 5.0, 0.0)));
    let con = |c, p: Vec3, z: Vec3, x: Vec3| Connector { from: if z == Vec3::Z { Taken::Hole { d: 6.0 } } else { Taken::Unknown }, ..Connector::new(c, p, z, x) };
    let mut js = vec![];
    for k in [Kind::Turning.between(con(f, v(0.0, 0.0, 2.5), Vec3::Z, Vec3::X), con(c, v(-r / 2.0, 0.0, 2.5), Vec3::Z, Vec3::X)), Kind::Turning.between(con(c, v(r / 2.0, 0.0, 2.5), Vec3::Z, Vec3::X), con(o, v(-l / 2.0, 0.0, 2.5), Vec3::Z, Vec3::X)), Kind::Turning.between(con(s, v(0.0, 0.0, 2.5), Vec3::Z, Vec3::X), con(o, v(l / 2.0, 0.0, 2.5), Vec3::Z, Vec3::X)), Kind::Sliding.between(con(f, v(0.0, off, 5.0), Vec3::X, Vec3::Z), con(s, v(0.0, 0.0, 0.0), Vec3::X, Vec3::Z))] {
        // one plate on the other, so their holes are 5 mm apart
        let high = if js.len() < 3 { 5.0 } else { 0.0 };
        js.push(a.mech.tie(k.flip(false).offset(high)).unwrap());
    }
    assert!(a.mech.solve().ok);
    p.add(What::Assembly(a));
    let mut d = Desk::stacked(name, &p);
    // the holes of the joints, as picking them by hand keeps them
    let want = [[(f, v(0.0, 0.0, 2.5)), (c, v(-r / 2.0, 0.0, 2.5))], [(c, v(r / 2.0, 0.0, 2.5)), (o, v(-l / 2.0, 0.0, 2.5))], [(s, v(0.0, 0.0, 2.5)), (o, v(l / 2.0, 0.0, 2.5))]];
    let grips: Vec<(u32, [Grip; 2])> = want.iter().zip(&js).map(|(w, j)| (j.number(), w.map(|(c, at)| {
        let q = d.here().pieces.iter().find(|q| q.comp == c).unwrap();
        let sh = &q.is().shown;
        let (face, _) = sh.solid.faces.iter().zip(&sh.seen.faces).filter(|f| matches!(f.1.sits, Sits::Cylinder { .. })).min_by(|a, b| { let far = |f: &Sits| if let Sits::Cylinder { o, axis, .. } = f { let d = at - *o; (d - *axis * d.dot(*axis)).norm() } else { f64::MAX }; far(&a.1.sits).total_cmp(&far(&b.1.sits)) }).unwrap();
        Grip { body: Some(sh.solid.id), on: Some(Pick::Face(*face)), spot: 0, inner: vec![] }
    }))).collect();
    d.s.f.app.asm_edit(move |q| { q.grips.extend(grips); Ok(()) }).unwrap();
    d.s.f.app.asm_again(true);
    d.go("wait 1000; key Ctrl K; type Tolerance stack-up; wait 200; key Enter; wait 500");
    let top = |d: &Desk| d.here().doc.mech.world(s).point(v(10.0, 6.0, 2.5));
    let at = top(&d);
    d.click_from(Vec3::new(1.0, -0.6, 0.9), at);
    d.click_from(Vec3::new(-0.8, -0.5, 1.2), v(235.0, -8.0, 12.0));
    d.go("wait 3000");
    (d, at)
}
/// Held by joints that turn.
#[test]
fn a_crank_and_its_stop() {
    let [r, l, off, phi] = CRANK;
    let (d, at) = crank("stack-crank");
    let a = d.gap_answer();
    assert!(a.turns && (a.chain.gap - (225.0 + 10.0 - at.x)).abs() < 1e-6, "{}", a.chain.gap);
    // how much a longer rod and a longer crank count, from the formula
    let root = (l * l - (off - r * phi.sin()).powi(2)).sqrt();
    let (dl, dr) = (l / root, phi.cos() + (off - r * phi.sin()) * phi.sin() / root);
    let slope = |n: f64| a.lines.iter().find_map(|q| if let Line::Size(q) = q && (q.size - n).abs() < 1e-6 { Some(q.slope.abs()) } else { None }).unwrap();
    assert!((slope(l) - dl).abs() < 1e-5 && (slope(r) - dr.abs()).abs() < 1e-5, "{} {dl}, {} {dr}", slope(l), slope(r));
    assert!(!a.held.is_empty(), "the crank is held where it stands");
}
#[test]
fn a_script_says_what_to_watch() {
    let src = "floor=box(80,60,5)\nwall=box(80,4,35).at(y=28,z=5)\nmotor=box(40,30,30).at(z=5)\nlid=box(80,60,3).at(z=40)\nstackup(motor,[0,0,35],lid,[0,0,40],min=4.6,out=5,name=\"Air\")\nassembly([floor,wall,motor,lid],\"it.cad\")";
    let r = app_film::run(&mut kern_script::Runner::new(kern_occt::Occt), src, &Default::default());
    assert!(r.report.ok(), "{}", r.report);
    let mut d = Desk::stacked("stack-script", &r.saves[0].1);
    d.go("key Ctrl K; type Tolerance stack-up; wait 200; key Enter; wait 1500");
    let a = d.gap_answer();
    // 4.5 is possible, yet not 5 of 1,000 are below 4.6
    assert!((a.worst.0 - 4.5).abs() < 1e-9 && (a.worst.1 - 5.5).abs() < 1e-9 && a.fits && a.fails < 0.005 && a.fails > 0.0, "{:?} {}", a.worst, a.fails);
    assert!(d.says("Air") && d.says("All but 5 of 1,000"));
    let r = app_film::run(&mut kern_script::Runner::new(kern_occt::Occt), &src.replace("min=4.6", "min=6,max=5"), &Default::default());
    assert!(r.report.to_string().contains("min= is more than max="), "{}", r.report);
}
/// Every word can be read, in small windows too.
#[test]
fn all_of_it_can_be_read() {
    let mut bad = vec![];
    for (name, mut d) in [("gap", watched("stack-cut")), ("crank", crank("stack-cut-crank").0)] {
        // the tall one shows all of the panel at once
        for s in ["1600x940", "1280x720", "960x600", "1600x2200"] { d.go(&format!("size {s}; wait 500")); bad.extend(d.s.cut().into_iter().map(|w| format!("{name} {s}: {w}"))); }
        d.go("size 1600x940; click New gap; wait 500");
        bad.extend(d.s.cut().into_iter().map(|w| format!("{name} picking: {w}")));
    }
    bad.sort(); bad.dedup();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
