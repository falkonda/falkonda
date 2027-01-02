//! Parts whose answer is known by a formula or by looking at them.
use app_make::{About, Fix, Grade, Look, RESINS, Stuff, Verdict, mill, mould, sheet};
use kern_math::Vec3;
use kern_occt::{Body, Occt};
use kern_script::{Options, Runner};
use std::sync::atomic::AtomicBool;

fn body(src: &str) -> Body { let r = Runner::new(Occt).run(src, &Options::default()); assert!(r.ok(), "{src}\n{r}"); r.bodies.iter().find(|b| b.0 == "b").unwrap().1[0].clone() }
fn look(b: &Body) -> Look { Look::new(b, &[], &AtomicBool::new(false)).unwrap().unwrap() }
fn milled(src: &str) -> (Verdict, Look) { let mut l = look(&body(src)); (mill(&mut l, Stuff::Metal), l) }
fn moulded(src: &str) -> (Verdict, Look) { let mut l = look(&body(src)); (mould(&mut l, &RESINS[0], None), l) }
fn bent(src: &str) -> Verdict { let b = body(src); sheet(&b, &look(&b), None, None) }
fn has(v: &Verdict, a: About, g: Grade) -> bool { v.points.iter().any(|p| p.about == a && p.grade == g) }
#[track_caller]
fn thin(src: &str, want: f64) { let l = look(&body(src)); let w = l.thin.expect("a wall"); assert!((w.t - want).abs() < 1e-6, "{src}: {} instead of {want} between {:?} and {:?}", w.t, l.faces[w.faces[0]].sits, l.faces[w.faces[1]].sits); }

#[test]
fn walls_equal_their_formulas() {
    thin("b=box(60,40,20).shell(2.35,bottom)", 2.35);
    // a hole beside a side: what is left of the distance after the radius
    thin("b=box(60,40,20)-cylinder(3,60).at(0,-16.2,-10)", 0.8);
    // a tube whose hole is out of the middle
    thin("b=cylinder(10,40)-cylinder(8,60).at(1.1,0,-10)", 0.9);
    // two balls inside each other, and two that are not in one middle
    thin("b=sphere(20)-sphere(18.4)", 1.6);
    thin("b=sphere(20)-sphere(17).at(1,1,1)", 3.0 - 3f64.sqrt());
    // two cones a little shifted: square to their side
    let half = (10.0f64 / 40.0).atan();
    thin("b=cone(20,10,40)-cone(18,8,40)", 2.0 * half.cos());
    // two holes beside each other
    thin("b=box(60,40,20)-cylinder(5,60).at(-6,0,-10)-cylinder(6,60).at(5.7,0,-10)", 0.7);
    // two holes that cross at a distance
    thin("b=box(80,80,60)-cylinder(5,200).at(0,0,-100).rotate(X,90).at(0,0,20)-cylinder(4,200).at(0,0,-100).rotate(Y,90).at(0,0,30.4)", 1.4);
}
#[test]
fn a_ball_says_how_thick_it_is() {
    let l = look(&body("b=box(60,40,20)"));
    let most = l.ball.iter().copied().fold(0.0, f64::max);
    assert!((most - 20.0).abs() < 0.3, "{most}");
    let l = look(&body("b=cylinder(6,80)"));
    let most = l.ball.iter().copied().fold(0.0, f64::max);
    assert!((most - 12.0).abs() < 0.2, "{most}");
}
#[test]
fn a_mill() {
    let (v, _) = milled("b=box(60,40,20)");
    assert_eq!((v.grade(), v.from.len()), (Grade::Good, 2));
    // a square pocket: its four upright corners, and nothing else
    let (v, l) = milled("b=box(60,40,20)-box(40,20,30).at(z=8)");
    let p = v.points.iter().find(|p| p.grade == Grade::Bad).unwrap();
    assert_eq!((p.about, p.edges.len(), v.points.iter().filter(|p| p.grade != Grade::Good).count()), (About::Corner, 4, 1));
    assert!(p.edges.iter().all(|e| (l.edges[*e].len - 12.0).abs() < 1e-9));
    let Some(Fix::Fillet { r, .. }) = p.fix else { panic!() };
    // that fillet mends it
    let (v, _) = milled(&format!("b=box(60,40,20)-box(40,20,30).at(z=8).fillet({r},Z)"));
    assert_eq!(v.grade(), Grade::Good, "{:?}", v.points);
    // open at one end two corners stay, and those are cut from the open side
    assert_eq!(milled("b=box(60,40,20)-box(60,20,30).at(20,0,8)").0.grade(), Grade::Good);
    // a step has none
    assert_eq!(milled("b=box(60,40,20)-box(60,40,20).at(30,0,8)").0.grade(), Grade::Good);
    // a hole inside of the material
    let (v, _) = milled("b=box(60,40,20)-box(20,20,10).at(z=5)");
    assert!(has(&v, About::Undercut, Grade::Bad));
    // a hexagon stays a hexagon only if something pulls it through
    assert!(has(&milled("b=cylinder(8,8)-ngon(6,5).extrude(20).at(z=4)").0, About::Corner, Grade::Warn), "a hexagon is pressed in");
    assert!(has(&milled("b=cylinder(8,8)-box(8,8,20).at(z=4)").0, About::Corner, Grade::Bad), "a square hole is not");
}
#[test]
fn a_mill_with_other_tools() {
    // a slot that is wider at its ground, closed at both ends
    let (v, _) = milled("b=box(80,40,20)-slot(50,8).extrude(20).at(z=8)-slot(58,16).extrude(5).at(z=8)");
    assert!(has(&v, About::Side, Grade::Warn) && v.grade() == Grade::Warn, "{:?}", v.points);
    // a groove inside of a bush
    let (v, _) = milled("b=cylinder(12,60)-cylinder(5,80).at(z=-1)-cylinder(8,5).at(z=30)");
    assert!(has(&v, About::Lathe, Grade::Warn), "{:?}", v.points);
    // fins too close for their depth
    let (v, _) = milled("b=box(80,60,40)\nfor i in range(7): b-=box(1.5,100,60).at(-30+10*i,0,6)");
    assert!(has(&v, About::Deep, Grade::Warn), "{:?}", v.points);
    // a long thin hole
    let (v, _) = milled("b=box(40,40,60)-cylinder(1.5,80).at(z=-10)");
    assert!(has(&v, About::Hole, Grade::Warn), "{:?}", v.points);
    // a pocket whose corners ask for a cutter 12 times as long as wide
    let (v, _) = milled("b=box(80,60,60)-box(40,30,60).fillet(2,Z).at(z=12)");
    let p = v.points.iter().find(|p| p.about == About::Deep).unwrap();
    assert_eq!((p.grade, p.fix.clone().map(|f| matches!(f, Fix::Radius { r, .. } if r == 6.0))), (Grade::Warn, Some(true)));
}
#[test]
fn a_mould() {
    let cup = "b=box(60,40,20).shell(2,bottom)";
    let (v, l) = moulded(cup);
    assert!(v.from[0].dot(Vec3::Z).abs() > 0.999 && has(&v, About::Undercut, Grade::Good));
    let p = v.points.iter().find(|p| p.about == About::Draft).unwrap();
    assert_eq!(p.faces.len(), 8);
    assert!(p.faces.iter().all(|f| (l.faces[*f].out.z).abs() < 1e-9));
    // with sides that lean it says nothing about them any more
    let (v, _) = moulded("b=box(60,40,20).draft(3,front,back,left,right,pull=Z).shell(2,bottom)");
    assert!(has(&v, About::Draft, Grade::Good), "{:?}", v.points);
    // a hole in the side needs a slide, one that is closed all around can't be
    assert!(has(&moulded("b=box(60,40,20).shell(2,bottom)-cylinder(4,20).rotate(Y,90).at(20,0,10)").0, About::Side, Grade::Warn));
    assert!(!has(&moulded("b=box(60,40,20).shell(2,bottom)-cylinder(4,20).rotate(Y,90).at(20,0,10)").0, About::Undercut, Grade::Bad));
    assert!(has(&moulded("b=box(60,40,20)-box(20,20,10).at(z=5)").0, About::Undercut, Grade::Bad));
    // a solid block shrinks
    let (v, _) = moulded("b=box(60,40,20)");
    let p = v.points.iter().find(|p| p.about == About::Thick).unwrap();
    assert!(p.grade == Grade::Bad && matches!(p.fix, Some(Fix::Shell { .. })));
    // thin and wide does not fill
    assert!(has(&moulded("b=box(160,140,20).shell(0.4,bottom)").0, About::Wall, Grade::Bad));
}
#[test]
fn a_sheet() {
    assert_eq!(bent("b=box(100,60,2).hole(5,at=[20,20])").grade(), Grade::Good);
    assert!(has(&bent("b=box(100,60,2).hole(1,at=[20,20])"), About::Hole, Grade::Warn));
    assert!(has(&bent("b=box(60,40,20)"), About::Kind, Grade::Bad));
    // an angle with bends that are round, and one with plain corners
    let l = |r: f64| format!("p=poly([0,0],[40,0],[40,2],[2,2],[2,30],[0,30])\nb=p.extrude(50){}", if r > 0.0 { ".fillet(2,near([2,2,25])).fillet(4,near([0,0,25]))" } else { "" });
    let v = bent(&l(2.0));
    assert!(v.facts.contains(&("Bends".into(), "1".into())) && v.grade() == Grade::Good, "{:?} {:?}", v.facts, v.points);
    assert!(has(&bent(&l(0.0)), About::Bend, Grade::Warn));
}
