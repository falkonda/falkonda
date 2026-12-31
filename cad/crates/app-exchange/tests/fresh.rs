//! Parts made here, written as Fusion files and opened again.
use app_doc::steps::*;
use app_doc::{Does, Part, part::Param};
use app_engine::{Engine, Is, Order};
use app_exchange::{Kind, open, save, solid::Measure};
use app_sketch::{ConKind, Point2, Sketch as Paper};
use kern_occt::Occt;
use kern_script::Kernel;

fn q(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
fn measures(p: &Part) -> Vec<Measure> {
    let b = Engine::default().build(p, &Order::default()).unwrap();
    for (d, s) in b.steps.iter().zip(&p.steps) { assert!(matches!(d.is, Is::Fine | Is::Off), "{}: {:?}", s.name, d.is); }
    b.bodies.iter().map(|b| Measure::of(&b.body).unwrap()).collect()
}
fn volume(p: &Part) -> f64 { Engine::default().build(p, &Order::default()).unwrap().bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn same(a: &Part, b: &Part) { let (a, b) = (measures(a), measures(b)); assert_eq!(a.len(), b.len()); assert!(a.iter().all(|a| b.iter().any(|b| a.same(b)))); }

/// A plate with a hole, lying off the middle so that no turn or mirror image goes unnoticed. Its width is a parameter.
fn plate(at: Point2) -> Paper {
    let mut s = Paper::new();
    let c = [at, q(at.x + 40.0, at.y), q(at.x + 40.0, at.y + 25.0), q(at.x, at.y + 25.0)].map(|p| s.add_point(p).unwrap());
    let l = [0, 1, 2, 3].map(|i| s.line(c[i], c[(i + 1) % 4]).unwrap());
    for (i, l) in l.iter().enumerate() { s.add(if i % 2 == 0 { ConKind::Level(app_sketch::Span::Line(*l)) } else { ConKind::Upright(app_sketch::Span::Line(*l)) }).unwrap(); }
    s.add(ConKind::Len(l[0]).sum(40.0, "width")).unwrap();
    s.add(ConKind::Len(l[1]).value(25.0)).unwrap();
    let r = s.circle(q(at.x + 10.0, at.y + 9.0), 4.0).unwrap();
    s.add(ConKind::Dia(r).value(8.0)).unwrap();
    s
}
fn part(on: On, flip: bool) -> Part {
    let mut p = Part::new("Plate");
    p.params.push(Param { id: "width".into(), v: 40.0.into(), note: "How wide it is".into() });
    p.params.push(Param { id: "thick".into(), v: Num("width / 8".into()), note: String::new() });
    let s = p.add(Does::Sketch(Sketch { on, draw: Drawing(plate(q(3.0, 7.0))), ..Default::default() }));
    p.add(Does::Extrude(Extrude { of: s, h: Num("thick".into()), flip, ..Default::default() }));
    p
}

#[test]
fn a_plate_stays_a_sketch_and_an_extrude_on_every_plane() {
    for on in [On::Top, On::Front, On::Right] { for flip in [false, true] {
        let p = part(on.clone(), flip);
        let w = save(&p, Kind::Fusion).unwrap_or_else(|e| panic!("{on:?} {flip}: {e}"));
        assert!(w.notes.is_empty(), "{on:?} {flip}: {:?}", w.notes);
        let o = open(&w.bytes, "Plate").unwrap_or_else(|e| panic!("{on:?} {flip}: {e}"));
        assert!(o.report.exact, "{}", o.report);
        same(&p, &o.part);
        assert!(o.part.steps.iter().any(|s| matches!(s.does, Does::Sketch(_)) && !s.off) && o.part.steps.iter().any(|s| matches!(s.does, Does::Extrude(_)) && !s.off), "{on:?} {flip}: {}", o.report);
        // It is still one part with a width: change it, and all follows.
        let (mut a, mut b) = (p, o.part);
        for p in [&mut a, &mut b] { p.params.iter_mut().find(|p| p.id == "width").expect("the parameter is there").v = 56.0.into(); }
        assert!((volume(&a) - volume(&b)).abs() < 1e-4 * volume(&a), "{on:?} {flip}: {} and {}", volume(&a), volume(&b));
    } }
}

#[test]
fn what_has_no_match_becomes_one_exact_solid() {
    let mut p = part(On::Top, false);
    p.add(Does::Simple(Simple { w: 10.0.into(), l: 10.0.into(), h: 30.0.into(), x: 25.0.into(), y: 20.0.into(), ..Default::default() }));
    let w = save(&p, Kind::Fusion).unwrap();
    assert!(!w.notes.is_empty());
    same(&p, &open(&w.bytes, "Plate").unwrap().part);
}

#[test]
fn an_empty_part_is_refused() { assert!(save(&Part::new("Nothing"), Kind::Fusion).is_err()); }

/// A spring, a cone and a pipe through points go out as exact bodies and come back with the same size.
#[test]
fn what_goes_along_a_curve_in_space_goes_out() {
    let at = |p: &[[f64; 3]]| p.iter().map(|p| Stop { x: p[0].into(), y: p[1].into(), z: p[2].into(), ..Default::default() }).collect();
    let pipe: Vec<Stop> = at(&[[0.0, 0.0, 0.0], [20.0, 0.0, 5.0], [30.0, 20.0, 15.0], [10.0, 40.0, 20.0]]);
    for (c, wall) in [(Curve::default(), None), (Curve { d2: Some(12.0.into()), ..Default::default() }, None), (Curve { how: Bow::Through, stops: pipe[..3].to_vec(), ..Default::default() }, None), (Curve { how: Bow::Through, stops: pipe, ..Default::default() }, Some(0.5))] {
        let mut p = Part::new("Led");
        let along = p.add(Does::Curve(c));
        p.add(Does::Sweep(Sweep { along, wire: Some(3.0.into()), wall: wall.map(Into::into), ..Default::default() }));
        assert!(volume(&p) > 1.0);
        for kind in [Kind::SolidWorks, Kind::Fusion] {
            let w = save(&p, kind).unwrap();
            assert!(!w.notes.is_empty());
            same(&p, &open(&w.bytes, "Led").unwrap().part);
        }
    }
}

/// Walls and pulls that begin away from their sketch have no step in the new file yet, and must not turn into something else.
#[test]
fn walls_and_late_starts_go_out_as_solids() {
    let ex = |e: Extrude| { let mut p = part(On::Top, false); let id = p.steps[1].id; if let Does::Extrude(x) = &mut p.step_mut(id).unwrap().does { *x = Extrude { of: x.of, h: x.h.clone(), result: x.result.clone(), ..e }; } p };
    for e in [Extrude { thin: Some(2.0.into()), ..Default::default() }, Extrude { start: 7.0.into(), ..Default::default() }] {
        let p = ex(e);
        for kind in [Kind::SolidWorks, Kind::Fusion] { let l = save(&p, kind).unwrap().notes; assert!(l.iter().any(|n| n.contains("exact solid")), "{l:?}"); }
    }
}

/// A surface has no match in these files, so it stays behind, and that is said.
#[test]
fn surfaces_stay_behind() {
    let mut p = part(On::Top, false);
    let s = p.add(Does::Sketch(Sketch { draw: Drawing({ let mut s = Paper::new(); s.line(q(-30.0, 0.0), q(-30.0, 20.0)).unwrap(); s }), ..Default::default() }));
    p.add(Does::Extrude(Extrude { of: s, result: Blend::Skin, ..Default::default() }));
    let w = save(&p, Kind::Fusion).unwrap();
    assert!(w.notes.iter().any(|n| n.contains("One surface")), "{:?}", w.notes);
    let o = open(&w.bytes, "Plate").unwrap();
    assert!((volume(&o.part) - volume(&p)).abs() < 1e-6 * volume(&p));
    p.steps.drain(1..2);
    p.now = p.steps.len();
    assert!(save(&p, Kind::Fusion).err().unwrap().to_string().contains("Give them a thickness"));
}
