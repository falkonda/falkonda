//! Moulds as a step of a part: what is made, what it is called, and what is said when there is none.
use app_doc::mould::{Cast, Mould, Toward};
use app_doc::steps::{Blend, Does, Outline, Simple};
use app_doc::Part;
use app_engine::{Built, Engine, Is, Order};
use kern_occt::Body;

fn vol(b: &Body) -> f64 { b.mass().unwrap().volume }
/// A tub, 60 × 40 × 24, with walls of 3 mm, upside down. `hole`: a hole through its front.
fn tub(hole: bool) -> Part {
    let mut p = Part::new("Tub");
    p.add(Does::Simple(Simple { w: 60.0.into(), l: 40.0.into(), h: 24.0.into(), ..Simple::default() }));
    p.add(Does::Simple(Simple { w: 54.0.into(), l: 34.0.into(), h: 21.0.into(), flip: true, result: Blend::Cut, ..Simple::default() }));
    if hole { p.add(Does::Simple(Simple { shape: Outline::Circle, on: app_doc::steps::On::Front, y: 11.0.into(), d: 8.0.into(), h: 40.0.into(), result: Blend::Cut, ..Simple::default() })); }
    p
}
fn build(p: &Part) -> Built { Engine::default().build(p, &Order::default()).unwrap() }
#[track_caller]
fn fails(b: &Built) -> &app_engine::Fault { match &b.steps.last().unwrap().is { Is::Fails(f) => f, o => panic!("{o:?}") } }
#[track_caller]
fn good(b: &Built) { assert_eq!(b.failed(), 0, "{:?}", b.steps.iter().map(|s| &s.is).collect::<Vec<_>>()); let m = b.moulds.values().next().unwrap(); assert!(m.off.abs() < 1e-6 && m.hits == 0, "{m:?}"); assert!(b.steps.last().unwrap().remarks.is_empty(), "{:?}", b.steps.last().unwrap().remarks); }

#[test]
fn all_three_kinds_and_their_names() {
    for (cast, trays) in [(Cast::Inject, 0), (Cast::Silicone, 2), (Cast::Print, 0)] {
        let mut p = tub(false);
        let id = p.add(Does::Mould(Mould { cast: cast.clone(), ..Mould::default() }));
        let b = build(&p);
        good(&b);
        let m = &b.moulds[&id];
        // the part stays as it is, in its own size
        assert!((vol(&b.bodies[0].body) - (60.0 * 40.0 * 24.0 - 54.0 * 34.0 * 21.0)).abs() < 1e-6);
        assert_eq!(b.bodies.len(), 3 + trays, "{cast:?}");
        let names: Vec<String> = b.bodies[1..].iter().map(|s| m.name(s.id.piece).english().to_string()).collect();
        assert_eq!(names[..2], ["Upper half", "Lower half"]);
        if trays > 0 { assert_eq!(names[2..], ["Tray for the upper half", "Tray for the lower half"]); }
    }
}
#[test]
fn the_cavity_is_larger_by_what_the_plastic_shrinks() {
    let of = |s: f64| { let mut p = tub(false); let id = p.add(Does::Mould(Mould { shrink: Some(s.into()), pins: false, feed: false, vents: false, wall: Some(12.0.into()), over: Some(12.0.into()), ..Mould::default() })); let b = build(&p); good(&b); let m = b.moulds[&id].clone(); m.size.x * m.size.y * m.size.z - b.bodies[1..].iter().map(|s| vol(&s.body)).sum::<f64>() };
    let (a, b) = (of(0.0), of(2.0));
    let part = 60.0 * 40.0 * 24.0 - 54.0 * 34.0 * 21.0;
    assert!((a / part - 1.0).abs() < 1e-6, "{a} {part}");
    assert!((b / a * 0.98f64.powi(3) - 1.0).abs() < 1e-6, "{b} {a}");
}
#[test]
fn a_hole_in_the_side_takes_a_slide_or_says_why_not() {
    let mut p = tub(true);
    let id = p.add(Does::Mould(Mould::default()));
    let b = build(&p);
    good(&b);
    assert_eq!(b.moulds[&id].slides.len(), 1);
    assert!(b.moulds[&id].slides[0].y.abs() > 0.999);
    // without a slide it is stuck: the place is at the hole, and one click mends it
    let mut p = tub(true);
    p.add(Does::Mould(Mould { slides: 0.0.into(), open: Toward::Up, ..Mould::default() }));
    let b = build(&p);
    let f = fails(&b);
    let at = f.at.expect("no place");
    assert!(at.y.abs() > 16.0 && at.x.abs() < 5.0 && (at.z - 11.0).abs() < 5.0, "{at:?}");
    assert!(f.fixes.iter().any(|f| f.say.contains("slides")), "{f:?}");
}
#[test]
fn nothing_to_mould() {
    let mut p = Part::new("Empty");
    p.add(Does::Mould(Mould::default()));
    assert!(fails(&build(&p)).why.contains("nothing"));
    let mut p = tub(false);
    p.add(Does::Mould(Mould { shrink: Some(60.0.into()), ..Mould::default() }));
    let b = build(&p);
    assert!(fails(&b).why.contains("shrinks") && !fails(&b).fixes.is_empty());
}
