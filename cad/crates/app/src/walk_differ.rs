//! Two versions against each other, the way somebody at the desk would do it: what changed, one thing brought back, a file from a
//! supplier, and the work of two people put together.
use crate::differ::page::{Other, Page, Show};
use crate::walk::Desk;
use app_doc::app_joint::Place;
use app_doc::assembly::{Assembly, Comp, Of};
use app_doc::file::{Project, What};
use app_doc::steps::{Blend, Does, Outline, Simple};
use app_doc::{Param, Part};
use app_ui::geom::Pt;
use std::path::PathBuf;

/// A plate with a bore at the left and, if wanted, one at the right.
fn bored(thick: f64, d: f64, more: bool) -> Part {
    let mut q = Part::new("Plate");
    q.params.push(Param { id: "thick".into(), v: thick.into(), note: String::new() });
    q.params.push(Param { id: "bore".into(), v: d.into(), note: String::new() });
    q.add(Does::Simple(Simple { w: 120.0.into(), l: 60.0.into(), h: "thick".into(), ..Simple::default() }));
    let hole = |x: f64, d: &str| Does::Simple(Simple { shape: Outline::Circle, x: x.into(), d: d.into(), h: 60.0.into(), flip: true, result: Blend::Cut, ..Simple::default() });
    q.add(hole(-35.0, "bore"));
    if more { q.add(hole(35.0, "8")); }
    q.now = q.steps.len();
    q
}
fn alone(name: &str, q: Part) -> Project { let mut p = Project::new(name); p.add(What::Part(q)); p }
impl Desk {
    /// Writes a project, as another program or person would have.
    fn put_file(&self, name: &str, p: &Project) -> PathBuf { std::fs::create_dir_all(&self.home).unwrap(); let f = self.home.join(name); p.save_to(&f).unwrap(); f }
    fn comparing(name: &str, p: &Project) -> Self {
        let mut d = Self::new(name);
        let f = d.put_file("mine.cad", p);
        d.go(&format!("open {}; wait 900", f.display()));
        d
    }
    fn two(&self) -> &Page { self.app().differs().expect("the page is open") }
    fn compare_to(&mut self, f: PathBuf, newer: bool) -> &mut Self {
        if self.app().differs().is_none() { self.s.f.app.start("differ"); }
        self.s.f.app.differ_with(Other::File(f));
        self.go("wait 400");
        if self.two().newer != newer { self.go("click Swap the two; wait 400"); }
        assert!(self.two().no.is_none(), "{:?}", self.two().no);
        self
    }
    /// The lines of the list: what it is, and what about it.
    fn changes(&self) -> Vec<String> { self.two().list().iter().map(|(_, c)| format!("{}, {}: {}", c.kind.name().english(), c.name.english(), c.words.english())).collect() }
    fn shows_words(&self, words: &str) -> bool { self.s.f.ui.tree.n.iter().any(|e| matches!(&e.kind, app_ui::el::Kind::Text(q) if q.spans.iter().map(|s| s.text.as_str()).collect::<String>().contains(words))) }
    /// How many things on the stage are red, and how many green.
    fn red_green(&self) -> (usize, usize) {
        let of = |red: bool| self.app().work().unwrap().scene.items.iter().filter(|i| { let c = i.surface.color; i.visible && if red { c[0] > 2.0 * c[1] } else { c[1] > 1.6 * c[0] && c[1] > 1.6 * c[2] } }).count();
        (of(true), of(false))
    }
    fn press_at(&mut self, p: Pt) -> &mut Self { self.go(&format!("click {} {}; wait 500", p.x, p.y)) }
    fn part_now(&self) -> &Part { &self.app().work().unwrap().part }
}

/// From the menu to the one change that was not wanted, and back.
#[test]
fn what_changed_is_seen_and_brought_back() {
    let mut d = Desk::comparing("differ-back", &alone("mine", bored(10.0, 12.0, true)));
    let whole = d.volume();
    // nothing was kept yet: the page says so and offers a file
    d.go("click File; click Compare versions; wait 300");
    assert!(d.says("Compare with what?") && d.says("Choose a file"), "nothing to compare with yet");
    d.go("key Esc; wait 300");
    assert!(d.app().differs().is_none());
    let old = d.put_file("old.cad", &alone("old", bored(8.0, 10.0, false)));
    d.compare_to(old, false);
    let l = d.changes();
    assert!(l.iter().any(|l| l == "Parameters, thick: Value 8 → 10") && l.iter().any(|l| l == "Parameters, bore: Value 10 → 12"), "{l:#?}");
    assert!(l.iter().any(|l| l.starts_with("Steps, ")) && l.iter().any(|l| l.starts_with("Shape, ")), "{l:#?}");
    assert!(!l.iter().any(|l| l.contains("Name")), "another name of the file is no change: {l:#?}");
    assert!(d.shows_words("120 × 60 × 8 mm → 120 × 60 × 10 mm") && d.says("Weight"), "sizes and weight stand over the list");
    let (red, green) = d.red_green();
    assert!(red > 0 && green > 0, "{red} red, {green} green");
    // only one of both
    d.go("key B; wait 300");
    assert!(d.two().show == Show::Before && d.red_green().1 == 0 && d.red_green().0 > 0);
    d.go("key A; wait 300");
    assert!(d.two().show == Show::After && d.red_green().0 == 0 && d.red_green().1 > 0);
    d.go("key Esc; wait 300");
    assert!(d.two().show == Show::Both);
    // a press on a green face: its line is picked, and nothing else stays coloured than what belongs to it
    let at = d.on(0.0, 20.0, 10.0);
    d.press_at(at);
    let c = d.two().change().expect("the face leads to its change").clone();
    assert!(d.two().list().iter().any(|(_, q)| q.at == c.at), "{c:?}");
    // one after the other, all around
    let n = d.two().list().len();
    d.go("key Esc; wait 200");
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..n { d.go("key W; wait 60"); seen.insert(d.two().pick.unwrap()); }
    assert_eq!(seen.len(), n, "every change is shown once");
    // the bore as it was, the thickness stays
    d.go("key Esc; click bore; wait 400");
    d.go("click Bring this back; wait 900");
    assert_eq!((d.param("bore"), d.param("thick")), (10.0, 10.0));
    assert!(!d.changes().iter().any(|l| l.contains("bore")), "{:#?}", d.changes());
    d.go("key Ctrl Z; wait 900");
    assert_eq!(d.param("bore"), 12.0);
    assert!(d.changes().iter().any(|l| l.contains("bore")));
    d.go("key Esc; wait 200; key Esc; wait 900");
    assert!(d.app().differs().is_none());
    assert!((d.volume() - whole).abs() < 1e-6 && d.app().work().unwrap().scene.items.len() == 1, "the part stands there as before");
    // and its own undo goes on working
    assert!(d.s.f.app.file.failed.is_none());
}

/// A part goes to a supplier as STEP and comes back.
#[test]
fn a_step_file_that_came_back() {
    let mut d = Desk::comparing("differ-step", &alone("mine", bored(10.0, 12.0, true)));
    let write = |d: &Desk, n: &str| { let b = crate::export::step(&crate::export::bodies(d.app().work().unwrap())).unwrap(); let f = d.home.join(n); std::fs::write(&f, b).unwrap(); f };
    let same = write(&d, "same.step");
    d.compare_to(same, true);
    assert!(d.says("No difference") && d.changes().is_empty(), "{:#?}", d.changes());
    assert_eq!(d.red_green(), (0, 0));
    // the supplier made one bore larger
    let mut e = Desk::comparing("differ-step-2", &alone("theirs", { let mut q = bored(10.0, 12.0, true); q.params[1].v = 13.0.into(); q }));
    let other = write(&e, "back.step");
    e.go("wait 10");
    // dropped onto the page, it is compared and not opened
    d.s.f.dropped(other);
    d.go("wait 900");
    assert_eq!(d.app().works.len(), 1);
    let l = d.changes();
    assert_eq!(l.len(), 1, "{l:#?}");
    assert!(l[0].contains("⌀12 → ⌀13"), "{l:#?}");
    assert!(d.says("After, green") && d.shows_words("back.step") && !d.says("Put both together"));
    d.go("key W; wait 300");
    assert!(d.two().pick.is_some() && !d.says("Take this over") && !d.says("Bring this back"), "a shape alone has no steps to take");
}

/// Two people changed the same file.
#[test]
fn the_work_of_two_people() {
    let base = alone("mine", bored(10.0, 12.0, false));
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    let set = |p: &mut Project, i: usize, v: f64| { let What::Part(q) = &mut p.items[0].what else { panic!() }; q.params[i].v = v.into(); };
    // one made it thicker, the other chose a material; both changed the bore
    set(&mut mine, 0, 14.0);
    set(&mut mine, 1, 15.0);
    set(&mut theirs, 1, 20.0);
    if let What::Part(q) = &mut theirs.items[0].what { q.material = "steel".into(); }
    let mut d = Desk::comparing("differ-two", &mine);
    let (b, t) = (d.put_file("base.cad", &base), d.put_file("theirs.cad", &theirs));
    d.compare_to(t, true);
    d.go("click Put both together; wait 500");
    assert!(d.told().contains("No earlier version"), "{}", d.told());
    assert_eq!(d.param("bore"), 15.0);
    d.s.f.app.differ_join(Some(b));
    d.go("wait 1200");
    assert_eq!((d.param("thick"), d.param("bore"), d.part_now().material.as_str()), (14.0, 15.0, "steel"));
    assert!(d.says("Keep yours") && d.shows_words("You both changed 1 thing") && d.shows_words("Yours: 15") && d.shows_words("Theirs: 20"));
    d.go("click Take theirs; wait 900");
    assert_eq!((d.param("thick"), d.param("bore"), d.part_now().material.as_str()), (14.0, 20.0, "steel"));
    assert!(d.shows_words("Nobody has seen both together yet"));
    // both steps back
    d.go("key Ctrl Z; wait 600; key Ctrl Z; wait 900");
    assert_eq!((d.param("thick"), d.param("bore"), d.part_now().material.is_empty() || d.part_now().material != "steel"), (14.0, 15.0, true));
    // what is in the window is what is in the file
    d.go("click Put both together; wait 300; key Esc; wait 2500");
    let p = Project::read(&std::fs::read_to_string(d.home.join("mine.cad")).unwrap()).unwrap();
    assert_eq!(p.items, d.app().project().items);
}

/// The program keeps earlier versions by itself, and the page begins with the last one.
#[test]
fn it_begins_with_the_last_version() {
    let mut d = Desk::comparing("differ-kept", &alone("mine", bored(10.0, 12.0, true)));
    d.s.f.app.edit(|p| p.set_text(&app_doc::At::Param("thick".into()), "16")).unwrap();
    d.go("wait 4000");
    d.s.f.app.start("differ");
    d.go("wait 900");
    assert!(matches!(d.two().other, Some(Other::Kept(..))), "{:?}", d.two().other);
    assert!(d.changes().iter().any(|l| l == "Parameters, thick: Value 10 → 16"), "{:#?}", d.changes());
    assert!(d.says("Bring this back") || { d.go("click thick; wait 300"); d.says("Bring this back") });
}

/// A part of an assembly stands elsewhere, and another one is gone.
#[test]
fn an_assembly_shows_what_moved() {
    let make = |x: f64, more: bool| {
        let mut p = Project::new("mine");
        let block = |n: &str, w: f64| { let mut q = Part::new(n); q.add(Does::Simple(Simple { w: w.into(), ..Simple::default() })); q.now = 1; q };
        let (a, b) = (p.add(What::Part(block("Base", 80.0))), p.add(What::Part(block("Arm", 40.0))));
        let mut q = Assembly::new("Robot");
        q.insert("Base", Comp { of: Of::Part(a), ..Comp::default() }, Place::HOME);
        q.insert("Arm", Comp { of: Of::Part(b), ..Comp::default() }, Place::shift(x, 0.0, 0.0));
        if more { q.insert("Arm 2", Comp { of: Of::Part(b), ..Comp::default() }, Place::shift(0.0, 200.0, 0.0)); }
        p.add(What::Assembly(q));
        p
    };
    let mut d = Desk::comparing("differ-asm", &make(160.0, false));
    assert!(d.app().asm().is_some());
    let n = d.app().work().unwrap().scene.items.len();
    let old = d.put_file("old.cad", &make(120.0, true));
    d.compare_to(old, false);
    let l = d.changes();
    assert!(l.iter().any(|l| l.starts_with("Components, Arm:")) && l.iter().any(|l| l.starts_with("Components, Arm 2")), "{l:#?}");
    assert_eq!(d.red_green(), (2, 1), "two are gone from where they stood, one is at a new place");
    d.go("key Esc; wait 900");
    assert!(d.app().asm().is_some() && d.app().differs().is_none());
    assert_eq!(d.app().work().unwrap().scene.items.len(), n);
}
