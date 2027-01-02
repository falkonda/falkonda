//! Planes, axes and points to work on, holes at the points of a sketch, pipes and inches, and single copies of a pattern: all of it
//! the way somebody at the desk would do it.
use crate::asm::fitting::Choice;
use crate::walk::Desk;
use crate::walk_fasten::hole;
use app_doc::steps::*;
use app_doc::tables::{pipe, screw};
use kern_math::Vec3;
use std::f64::consts::PI;

const TOP: f64 = 12.0;
impl Desk {
    /// Whether these words stand somewhere, also inside of a longer text.
    fn has_words(&self, words: &str) -> bool { self.s.f.ui.tree.n.iter().any(|e| if let app_ui::el::Kind::Text(q) = &e.kind { q.spans.iter().map(|s| s.text.as_str()).collect::<String>().contains(words) } else { false }) }
    fn wrong(&self) -> Vec<String> { self.app().work().unwrap().built.as_ref().unwrap().steps.iter().filter_map(|s| if let app_engine::Is::Fails(f) = &s.is { Some(f.why.english().to_string()) } else { None }).collect() }
    /// Circles of ⌀4 on the top of the block, in a sketch that is finished.
    pub fn dotted(&mut self, l: &[(f64, f64)]) {
        self.go("key Shift S").hit(0.0, 0.0, TOP).go("key C");
        for (i, p) in l.iter().enumerate() { self.click(p.0, p.1); if i == 0 { self.go("type 4; key Enter"); } else { self.go("type 4; key Enter"); } }
        self.go("key Esc; key Esc; key Enter");
        assert!(self.app().session().is_none());
    }
}
fn is(d: &Desk, whole: f64, gone: f64, what: &str) { let g = whole - d.volume(); assert!((g - gone).abs() < 1e-3 * gone.abs().max(1.0), "{what}: {g} instead of {gone}, {:?}", d.wrong()); }

/// All circles of a sketch become holes at once, one is taken out again by a click, and the sketch can change later.
#[test]
fn holes_at_all_points_of_a_sketch() {
    let mut d = Desk::block("dots", 60.0, 40.0, TOP);
    let whole = d.volume();
    let at = [(-20.0, -10.0), (20.0, -10.0), (20.0, 10.0), (-20.0, 10.0)];
    d.dotted(&at);
    d.go("key H; click M5; click Simple; click Points of a sketch");
    // the sketch that was drawn last is the one that is meant, or it is picked at one of its lines
    if !matches!(d.last(), Does::Hole(h) if h.of != 0) { d.hit(22.0, 10.0, TOP); }
    let s = screw("M5").unwrap();
    let one = PI * s.clear * s.clear / 4.0 * TOP;
    is(&d, whole, 4.0 * one, "four holes");
    assert!(d.says("All of Sketch"), "the card does not count them");
    // a click on a point leaves it out, and another one takes it back
    d.hit(20.0, 10.0, TOP);
    is(&d, whole, 3.0 * one, "one left out");
    d.hit(20.0, 10.0, TOP);
    is(&d, whole, 4.0 * one, "taken back");
    // threaded for a pipe
    d.go("click Pipe");
    let Does::Hole(h) = d.last() else { panic!() };
    assert_eq!(h.fit, Fit::Pipe);
    assert_eq!(d.wrong(), Vec::<String>::new());
    d.go("key Enter");
    assert!(d.app().tool().is_none());
}

/// Inch and pipe sizes on the card, what it says about them, and that the volume is that of the drill.
#[test]
fn holes_in_inches_and_for_pipes() {
    let mut d = Desk::block("inch", 60.0, 60.0, 30.0);
    let whole = d.volume();
    let bore = |w: f64| PI * w * w / 4.0 * 30.0;
    d.go("key H; click M6; click Simple").hit(0.0, 0.0, 30.0).go("click Inch");
    let s = screw("1/4-20 UNC").unwrap();
    is(&d, whole, bore(s.clear), "1/4, through");
    d.go("click Threaded");
    is(&d, whole, bore(s.tap), "1/4, threaded");
    d.go("click All sizes");
    assert!(d.says("1/4-28 UNF") && d.says("3/8-16 UNC"));
    d.go("key Esc; click Pipe");
    let p = pipe("G 1/8").unwrap();
    assert!(d.says("G") && d.says("NPT") && d.says("Rc"));
    let Does::Hole(h) = d.last() else { panic!() };
    let q = pipe(&h.screw).unwrap();
    assert!(q.name.starts_with("G ") && q.d < p.d);
    is(&d, whole, bore(q.tap), &h.screw.clone());
    d.go("click NPT");
    let Does::Hole(h) = d.last() else { panic!() };
    assert!(h.screw.ends_with("NPT"), "{}", h.screw);
    assert_eq!(d.wrong(), Vec::<String>::new());
    // back to millimetres is something of about the same width
    d.go("click Metric");
    let Does::Hole(h) = d.last() else { panic!() };
    assert!(h.screw.starts_with('M'));
    d.go("key Esc; key Esc");
    // both are found by their names, however they are written
    for (say, name) in [("1/4-20", "1/4-20 UNC hole: ⌀7.14"), ("g1/4", "G 1/4 pipe thread"), ("1/4 npt", "1/4-18 NPT pipe thread")] {
        d.go(&format!("key Ctrl K; type {say}"));
        assert!(d.says(name), "{say} does not find {name}");
        d.go("key Esc");
    }
    for say in ["npt", "bsp", "unc", "taper pin", "datum axis", "work point", "tangent plane", "skip instance"] {
        d.go(&format!("key Ctrl K; type {say}"));
        assert!(d.has_words("Known elsewhere as"), "{say} finds nothing");
        d.go("key Esc");
    }
}

/// A tapered hole: the wide end lies at the face, and its volume is that of the cone.
#[test]
fn a_tapered_hole() {
    let mut d = Desk::block("taper", 60.0, 40.0, TOP);
    let whole = d.volume();
    d.go("key H; click Own size; click Simple").hit(0.0, 0.0, TOP).go("click Diameter; type 10; key Tab; click Tapered; click 1:10");
    let cone = |a: f64, b: f64| PI / 3.0 * TOP * (a * a + a * b + b * b);
    is(&d, whole, cone(5.0, 5.0 - TOP / 20.0), "1:10");
    d.go("key Enter");
}

/// An axis along a round face, a point in the middle, and planes through three points and against a round face.
#[test]
fn helpers_on_the_stage() {
    let mut d = Desk::block("helpers", 60.0, 40.0, TOP);
    d.go("key H; click Own size; click Simple").hit(0.0, 0.0, TOP).go("click Diameter; type 20; key Enter");
    d.go("key Esc").tool("axis").hit(10.0, 0.0, TOP);
    let (id, l) = *d.app().work().unwrap().axles().last().expect("there is no axis");
    assert!((l[0].x.abs() + l[0].y.abs() + l[1].x.abs() + l[1].y.abs()) < 1e-6, "{l:?}");
    assert!(d.says("Axis"));
    d.go("key Enter").tool("point").go("click Between").hit(-30.0, -20.0, TOP).hit(30.0, 20.0, TOP);
    let q = d.app().work().unwrap().spots3()[0].1;
    assert!(q.dist(Vec3::new(0.0, 0.0, TOP)) < 1e-9, "{q:?}");
    d.go("key Enter").tool("plane").go("click 3 points").hit(-30.0, -20.0, TOP).hit(30.0, -20.0, TOP).hit(30.0, 20.0, 0.0);
    let f = |d: &Desk| *d.app().work().unwrap().built.as_ref().unwrap().planes.values().last().unwrap();
    let n = f(&d).z();
    for p in [Vec3::new(-30.0, -20.0, TOP), Vec3::new(30.0, -20.0, TOP), Vec3::new(30.0, 20.0, 0.0)] { assert!((p - f(&d).origin()).dot(n).abs() < 1e-9); }
    d.go("key Enter").tool("plane").go("click Tangent").hit(0.0, 10.0, 9.0);
    let g = f(&d);
    assert!((g.origin().dot(g.z()).abs() - 10.0).abs() < 1e-9, "{g:?} {:?}", d.wrong());
    d.go("key Enter");
    assert_eq!(d.wrong(), Vec::<String>::new());
    // a name is a handle: a click picks it, and what goes by it can be seen
    d.go("click Axis");
    assert!(d.app().work().unwrap().helper_on(id));
}

/// One copy of a pattern is left out, one is moved, one is larger.
#[test]
fn single_copies() {
    let mut d = Desk::block("copies", 100.0, 40.0, TOP);
    let whole = d.volume();
    d.go("key H; click Own size; click Simple").hit(-40.0, 0.0, TOP).go("click Diameter; type 6; key Enter; step Hole; key P; wait 200");
    let one = PI * 9.0 * TOP;
    if let Does::Pattern(p) = d.last() { assert!(!p.what.is_empty()); } else { d.hit(-37.0, 0.0, TOP); }
    d.s.f.app.alter_tool(|x| if let Does::Pattern(p) = x { p.how = Array::Grid(Grid { n: 5.0.into(), gap: 18.0.into(), ..Grid::default() }); });
    d.go("wait 300");
    let l = d.app().work().unwrap().copies();
    assert_eq!(l.len(), 4, "{l:?} {:?}", d.wrong());
    is(&d, whole, 5.0 * one, "five holes");
    let at = |i: usize| l[i].1;
    d.hit(at(2).x, at(2).y, at(2).z).go("click Leave it out");
    is(&d, whole, 4.0 * one, "one left out");
    d.hit(at(3).x, at(3).y, at(3).z).go("click Its own size");
    assert!(d.says("Diameter"), "the numbers of the hole are not in the menu");
    d.go("click Diameter; type 10; key Tab; wait 300");
    is(&d, whole, 3.0 * one + PI * 25.0 * TOP, "one is larger");
    crate::walk_cards::press(&mut d, "Make all alike again");
    is(&d, whole, 5.0 * one, "all alike");
}

/// Fasten takes screws in inches for holes in inches, and says of a pipe thread that no screw goes there.
#[test]
fn fasten_knows_inches_and_pipes() {
    let q = "1/4-20 UNC";
    let l = [(-15.0, -8.0), (15.0, 8.0)];
    let mut d = Desk::pile("fasten-inch", &[(20.0, vec![hole(Fit::Thread, q, Head::None, &l), hole(Fit::Pipe, "G 1/4", Head::None, &[(0.0, 0.0)])]), (6.35, vec![hole(Fit::Clear, q, Head::None, &l)])]);
    d.go("key F; wait 1500");
    let e = &d.app().asm().unwrap().fast.empty;
    let good: Vec<_> = e.iter().filter_map(|e| e.plan.as_ref().ok()).collect();
    assert_eq!(good.len(), 2, "{e:?}");
    for p in &good { assert_eq!((p.items.len(), p.items[0].norm.of.as_str(), p.items[0].norm.size.as_str()), (1, "b18.3", q)); assert!(p.say().ends_with("in"), "{}", p.say().english()); }
    assert!(d.says("G 1/4 is a pipe thread. No screw goes in, it takes a pipe fitting."), "{:?}", e.iter().map(|e| e.plan.as_ref().err()).collect::<Vec<_>>());
    // each kind of screw, pointed at the hole by hand, turns into the one that fits
    let w = d.app().work().unwrap();
    let known = d.app().known();
    let field = w.asm.as_ref().unwrap().field(&known);
    let aim = e.iter().find(|e| e.plan.is_ok()).unwrap().aim;
    for (of, gets) in [("iso4762", "b18.3"), ("iso10642", "b18.3f"), ("iso7089", "b18.21.1"), ("b18.3", "b18.3")] {
        let c = Choice { norm: Norm::new(app_doc::norms::family(of).unwrap()), len: 0.0, auto: true, washer: true, nut: Some("iso4032") };
        let p = field.fit(&aim, &c).unwrap_or_else(|e| panic!("{of}: {}", e.english()));
        assert_eq!(p.items[0].norm.of, gets, "{of}");
        if gets == "b18.3" { assert_eq!((p.items.len(), p.items[1].norm.of.as_str(), p.items[1].norm.size.as_str()), (2, "b18.21.1", "1/4")); }
    }
    d.go("click Fasten; wait 500");
}
/// A hole from another program says nothing about itself. Its width tells inches from millimetres.
#[test]
fn fasten_tells_inches_by_the_width_of_a_hole() {
    for (q, of) in [("1/4-20 UNC", "b18.3"), ("3/8-16 UNC", "b18.3"), ("M5", "iso4762"), ("M6", "iso4762"), ("M8", "iso4762")] {
        let l = [(-15.0, -8.0)];
        let mut d = Desk::pile("fasten-width", &[(25.0, vec![hole(Fit::Thread, q, Head::None, &l)]), (8.0, vec![hole(Fit::Clear, q, Head::None, &l)])]);
        d.go("key F; wait 1500");
        let a = d.app().work().unwrap().asm.as_ref().unwrap();
        let aim = a.fast.empty.iter().find(|e| e.plan.is_ok()).unwrap().aim;
        let c = Choice { norm: Norm::new(app_doc::norms::family("iso4762").unwrap()), len: 0.0, auto: true, washer: false, nut: None };
        let p = a.field(&Default::default()).fit(&aim, &c).unwrap_or_else(|e| panic!("{q}: {}", e.english()));
        assert_eq!((p.items[0].norm.of.as_str(), p.items[0].norm.size.as_str()), (of, q));
    }
}
use app_doc::norms::Norm;
