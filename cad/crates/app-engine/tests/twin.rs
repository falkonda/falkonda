//! Parts in the mirror: which ones are their own mirror image, and what the others come to.
use app_doc::Part;
use app_doc::names::Side;
use app_doc::steps::*;
use app_engine::twin::{Look, even, mirrored};
use app_engine::{Engine, Order, Solid};
use app_sketch::{Point2, Sketch as Paper};
use kern_math::{Transform, Vec3};
use kern_occt::Occt;
use kern_script::Kernel;

fn build(p: &Part) -> Vec<Solid> { let b = Engine::default().build(p, &Order::default()).unwrap(); for s in &b.steps { assert!(!matches!(s.is, app_engine::Is::Fails(_)), "{:?}", s.is); } b.bodies }
fn is_even(l: &[Solid]) -> Option<Transform> {
    let e = Engine::default();
    let fine = e.fine(60.0, 20);
    let seen: Vec<_> = l.iter().map(|s| e.seen(s, fine).unwrap()).collect();
    even(&l.iter().zip(&seen).map(|(solid, seen)| Look { solid, seen, fine, all: 0, faces: &|_| 0 }).collect::<Vec<_>>())
}
/// A plate of any outline, 8 thick, with holes: where, how wide, and how deep.
fn plate(outline: &[[f64; 2]], holes: &[(f64, f64, f64, f64)]) -> Part {
    let mut p = Part::new("t");
    let mut s = Paper::new();
    for i in 0..outline.len() { let (a, b) = (outline[i], outline[(i + 1) % outline.len()]); s.line(Point2::new(a[0], a[1]), Point2::new(b[0], b[1])).unwrap(); }
    let of = p.add(Does::Sketch(Sketch { draw: Drawing(s), ..Default::default() }));
    p.add(Does::Extrude(Extrude { of, h: 8.0.into(), ..Default::default() }));
    for (x, y, d, deep) in holes {
        let mut s = Paper::new();
        s.circle([*x, *y], d / 2.0).unwrap();
        let of = p.add(Does::Sketch(Sketch { draw: Drawing(s), ..Default::default() }));
        p.add(Does::Extrude(Extrude { of, h: (*deep).into(), result: Blend::Cut, flip: true, ..Default::default() }));
    }
    p
}
const BOX: [[f64; 2]; 4] = [[0.0, 0.0], [50.0, 0.0], [50.0, 30.0], [0.0, 30.0]];
/// No two sides alike.
const ODD: [[f64; 2]; 5] = [[0.0, 0.0], [50.0, 0.0], [40.0, 30.0], [11.0, 37.0], [0.0, 20.0]];

fn slanted() -> Transform { Transform::rotation(Vec3::new(3.0, 4.0, 5.0), Vec3::new(1.0, 2.0, 0.7), 0.9).unwrap().then(&Transform::translation(Vec3::new(100.0, -40.0, 7.0))) }

#[test]
fn most_parts_are_their_own_mirror_image() {
    for (what, p, yes) in [
        ("a box", plate(&BOX, &[]), true),
        ("an odd plate turned over", plate(&ODD, &[(20.0, 10.0, 5.0, 8.0), (12.0, 25.0, 7.0, 8.0)]), true),
        ("two blind holes left and right", plate(&BOX, &[(10.0, 10.0, 5.0, 3.0), (40.0, 10.0, 5.0, 3.0)]), true),
        ("two blind holes across, along the diagonal", plate(&[[0.0, 0.0], [30.0, 0.0], [30.0, 30.0], [0.0, 30.0]], &[(5.0, 12.0, 4.0, 3.0), (12.0, 5.0, 4.0, 3.0)]), true),
        ("one blind hole in the corner", plate(&BOX, &[(10.0, 10.0, 5.0, 3.0)]), false),
        ("two blind holes on a half turn", plate(&BOX, &[(10.0, 10.0, 5.0, 3.0), (40.0, 20.0, 5.0, 3.0)]), false),
        ("two that differ by a tenth", plate(&BOX, &[(10.0, 10.0, 5.0, 3.0), (40.0, 10.0, 5.1, 3.0)]), false),
        ("two that stand a tenth off", plate(&BOX, &[(10.0, 10.0, 5.0, 3.0), (40.1, 10.0, 5.0, 3.0)]), false),
        ("an odd plate with a blind hole", plate(&ODD, &[(20.0, 10.0, 5.0, 3.0)]), false),
    ] {
        let l = build(&p);
        // and the same standing somewhere askew
        let turned = mirrored(&l, &slanted()).unwrap();
        for (how, l) in [("", &l), (", askew", &turned)] {
            let e = is_even(l);
            assert_eq!(e.is_some(), yes, "{what}{how}");
            // and it is true: put on itself it takes up the same room
            if let Some(t) = e {
                let m = mirrored(l, &t).unwrap();
                let both = Occt.boolean(&kern_script::kernel::Ctx::new(1, Default::default()), kern_script::kernel::BoolOp::Intersection, &[&l[0].body], &[&m[0].body]).unwrap();
                let (a, b) = (Occt.mass(&l[0].body).unwrap().volume, both.iter().map(|b| Occt.mass(b).unwrap().volume).sum::<f64>());
                assert!((a - b).abs() < 1e-5 * a, "{what}{how}: {a} and {b}");
            }
        }
    }
}

#[test]
fn round_things_and_threads() {
    let mut p = Part::new("t");
    let rod = p.add(Does::Simple(Simple { shape: Outline::Circle, d: 6.0.into(), h: 12.0.into(), ..Default::default() }));
    let l = build(&p);
    assert!(is_even(&l).is_some());
    let on = *l[0].faces.iter().find(|f| f.step == rod && matches!(f.side, Side::Wall(_))).unwrap();
    let t = p.add(Does::Thread(Thread { on: vec![on], ..Default::default() }));
    assert!(is_even(&build(&p)).is_some(), "a drawn thread");
    if let Does::Thread(q) = &mut p.step_mut(t).unwrap().does { q.real = true; }
    assert!(is_even(&build(&p)).is_none(), "a cut one is a left-hand thread in the mirror");
}

#[test]
fn what_is_mirrored_keeps_its_names() {
    let l = build(&plate(&ODD, &[(20.0, 10.0, 5.0, 3.0)]));
    let t = Transform::mirror(Vec3::ZERO, Vec3::X).unwrap();
    let m = mirrored(&l, &t).unwrap();
    let c = Occt.check(&m[0].body).unwrap();
    assert!(c.is_empty(), "{c:?}");
    let (a, b) = (Occt.mass(&l[0].body).unwrap(), Occt.mass(&m[0].body).unwrap());
    assert!((a.volume - b.volume).abs() < 1e-6 * a.volume && t.point(a.center).dist(b.center) < 1e-6);
    let (f, g) = (l[0].body.faces().unwrap(), m[0].body.faces().unwrap());
    assert_eq!((l[0].faces.clone(), l[0].id), (m[0].faces.clone(), m[0].id));
    for (f, g) in f.iter().zip(g) { assert!((f.area - g.area).abs() < 1e-6 && t.point(f.mid).dist(g.mid) < 1e-6 && f.convex == g.convex, "{f:?}\n{g:?}"); }
    // twice is once too often
    let back = mirrored(&m, &t).unwrap();
    assert!(Occt.mass(&back[0].body).unwrap().center.dist(a.center) < 1e-6);
}
