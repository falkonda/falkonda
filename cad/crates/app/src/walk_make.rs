//! "Can it be made?", at the desk: from a part to the reasons, and back to a part that can.
use crate::walk::Desk;
use app_doc::steps::{Blend, Does, Num, Shell, Simple};
use app_doc::Part;
use app_make::{About, Grade, See, Way};

fn block(w: f64, l: f64, h: f64, cut: bool) -> Does { Does::Simple(Simple { w: w.into(), l: l.into(), h: h.into(), flip: cut, result: if cut { Blend::Cut } else { Blend::Join }, ..Default::default() }) }
impl Desk {
    /// The page is open for a part of these steps.
    fn making(name: &str, material: &str, f: impl FnOnce(&mut Part)) -> Self {
        let mut d = Self::new(name);
        d.go("click New project; key Enter");
        d.s.f.app.alter(|p| { p.material = material.into(); f(p); });
        d.go("wait 300; click Can it be made?; wait 100");
        assert!(d.app().makes().is_some(), "{}", d.told());
        d
    }
    fn grade(&self, w: Way) -> Grade { self.app().makes().unwrap().verdict(w).expect("no answer").grade() }
    fn about(&self, w: Way, a: About) -> Option<Grade> { self.app().makes().unwrap().verdict(w).unwrap().points.iter().find(|p| p.about == a).map(|p| p.grade) }
}

/// A pocket with sharp corners: why it cannot be milled, where, and one click that mends it.
#[test]
fn a_pocket_is_mended_with_one_click() {
    let mut d = Desk::making("make-pocket", "al6061", |p| { p.add(block(60.0, 40.0, 20.0, false)); p.add(block(40.0, 20.0, 12.0, true)); });
    assert_eq!(d.app().make_way(), Way::Mill, "aluminium that is no sheet is milled");
    assert_eq!((d.grade(Way::Mill), d.grade(Way::Print), d.grade(Way::Sheet)), (Grade::Bad, Grade::Good, Grade::Bad));
    if std::env::var("SHOTS").is_ok() { d.go("shot /tmp/pocket.png; click Wall thickness; shot /tmp/walls.png; click Undercuts; shot /tmp/reach.png; click Problems;"); }
    for s in ["Milling", "Injection moulding", "Sheet metal", "3D printing", "Not like this.", "4 sharp corners inside", "A cutter turns, so it leaves a radius there. Give them at least 1.5 mm, a third of the depth is best.", "Clamped twice", "Thinnest wall", "8 mm", "Fillet them with 1.5 mm"] { assert!(d.says(s), "it does not say: {s}"); }
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // the point leads to its place
    let was = d.app().work().unwrap().scene.cam;
    d.go("click 4 sharp corners inside; wait 900");
    let now = d.app().work().unwrap().scene.cam;
    assert!(was.h > now.h * 1.2 && now.t.z.abs() < 12.1, "{was:?} {now:?}");
    d.go("click Fillet them with 1.5 mm; wait 500");
    assert_eq!((d.steps().len(), d.grade(Way::Mill)), (3, Grade::Good), "{}", d.told());
    assert!(d.says("Can be made as it is") && d.told().contains("filleted"), "{}", d.told());
    d.go("key Ctrl Z; wait 500");
    assert_eq!((d.steps().len(), d.grade(Way::Mill)), (2, Grade::Bad));
    d.go("key Esc; wait 100; key Esc; wait 100");
    assert!(d.app().makes().is_none() && d.app().work().unwrap().scene.items.iter().all(|i| i.mode == app_stage::Mode::Normal && !i.faint));
}

/// A cup out of plastic: its sides get draft, its thin wall gets thicker, and both stay as numbers of the part.
#[test]
fn a_cup_for_a_mould() {
    let mut d = Desk::making("make-cup", "absm", |p| { p.add(block(60.0, 40.0, 20.0, false)); });
    assert_eq!(d.app().make_way(), Way::Mould);
    assert!(d.says("It is solid: up to 20 mm thick"), "a block is too thick");
    d.go("click Hollow it out, walls of 2.5 mm; wait 500");
    assert_eq!(d.about(Way::Mould, About::Thick), None, "{}", d.told());
    let id = d.app().work().unwrap().part.steps.last().unwrap().id;
    let full = d.volume();
    assert_eq!(d.about(Way::Mould, About::Draft), Some(Grade::Warn));
    d.go("click Lean them by 1°; wait 500");
    assert_eq!(d.about(Way::Mould, About::Draft), Some(Grade::Good), "{} {:?}", d.told(), d.app().work().unwrap().built.as_ref().unwrap().steps.iter().map(|s| &s.is).collect::<Vec<_>>());
    assert_eq!(d.about(Way::Mould, About::Undercut), Some(Grade::Good), "they lean the wrong way");
    if std::env::var("SHOTS").is_ok() { d.go("click Wall thickness; shot /tmp/cup.png; click Undercuts; shot /tmp/cup2.png; click Problems"); }
    // inner and outer sides lean alike, so the wall keeps its thickness and the volume almost does, too
    assert!((d.volume() / full - 1.0).abs() < 0.05, "{} {full}", d.volume());
    // too thin
    d.s.f.app.alter(|p| if let Does::Shell(Shell { t, .. }) = &mut p.step_mut(id).unwrap().does { *t = Num::from(0.8); });
    d.go("wait 500");
    assert!(d.says("A wall is only 0.8 mm thick"));
    d.go("click Make it 1.2 mm thick; wait 500");
    assert!(matches!(&d.app().work().unwrap().part.step(id).unwrap().does, Does::Shell(q) if q.t.0 == "1.2"), "{}", d.told());
    assert_ne!(d.about(Way::Mould, About::Wall), Some(Grade::Warn));
    // another plastic wants thicker walls or thinner ones
    d.go("click ABS; wait 100; click Polypropylene (PP); wait 300");
    assert_eq!(d.app().make_resin().id, "pp");
}

/// The colours say what the pointer reads.
#[test]
fn colours_can_be_read() {
    let mut d = Desk::making("make-colours", "al6061", |p| { p.add(block(60.0, 40.0, 20.0, false)); p.add(block(40.0, 20.0, 12.0, true)); });
    d.go("click Wall thickness; wait 100");
    let p = d.on(0.0, 0.0, 20.0);
    d.go(&format!("move {} {}; wait 100", p.x, p.y));
    assert_eq!(d.app().makes().unwrap().read.as_ref().map(ecad_say::Said::english), Some("8 mm thick"));
    d.go("click Undercuts; wait 100");
    d.go(&format!("move {} {}; wait 100", p.x + 1.0, p.y));
    assert_eq!((d.app().makes().unwrap().see, d.app().makes().unwrap().read.as_ref().map(ecad_say::Said::english)), (See::Reach, Some("Cut straight")));
    d.go("click Inner fillets; wait 100; click Section; wait 100");
    assert!(d.app().makes().is_some() && d.app().work().unwrap().cut.open, "the page stays while the part is cut open");
    d.go("key Esc; wait 100");
    d.go("click Sheet metal; wait 100");
    assert!(!d.says("Undercuts"), "a sheet has no undercuts to show");
    assert!(d.app().makes().unwrap().verdict(Way::Sheet).unwrap().points.iter().any(|p| p.say.contains("too thick for sheet metal")), "{}", d.told());
    assert_eq!(d.s.cut(), Vec::<String>::new());
    let text = crate::make::report(d.app()).unwrap();
    assert!(text.contains("Milling: Not like this") && text.contains("Thinnest wall: 8 mm"), "{text}");
}

/// The cut says how stiff a beam with it is.
#[test]
fn a_section_has_its_numbers() {
    let mut d = Desk::new("section-numbers");
    d.go("click New project; key Enter");
    d.s.f.app.alter(|p| { p.add(block(60.0, 40.0, 12.0, false)); });
    d.go("wait 300; key X; wait 100; click Along; wait 100; click Across; wait 100");
    for s in ["As the section of a beam", "5,760 mm⁴", "64,000 mm⁴", "960 mm³", "3,200 mm³"] { let s = s.replace(',', "\u{202f}"); assert!(d.says(&s), "it does not say {s}"); }
    assert_eq!(d.s.cut(), Vec::<String>::new());
}

/// Moments of inertia against the formula of a block, with its material.
#[test]
fn how_hard_a_block_is_to_turn() {
    let mut d = Desk::new("inertia");
    d.go("click New project; key Enter");
    d.s.f.app.alter(|p| { p.material = "al6061".into(); p.add(block(60.0, 40.0, 12.0, false)); });
    d.go("wait 300; click Inertia; wait 100");
    let i = d.app().work().unwrap().inertia().expect("it is not worked out");
    let m = 60.0 * 40.0 * 12.0 * 2.70e-3;
    for (a, (x, y)) in i.around.into_iter().zip([(40.0, 12.0), (60.0, 12.0), (60.0, 40.0f64)]) { let want = m / 12.0 * (x * x + y * y); assert!((a / want - 1.0).abs() < 1e-9, "{a} {want}"); }
    for s in ["Around X", "Around Y", "Around Z"] { assert!(d.says(s)); }
    assert_eq!(d.s.cut(), Vec::<String>::new());
}
