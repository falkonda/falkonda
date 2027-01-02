//! Sizes that leave the paper as something said about faces, and come back onto another sheet.
use crate::common::*;
use app_paper::*;
use kern_math::Vec3;

const X: Vec3 = Vec3::X;
const Z: Vec3 = Vec3::Z;

fn dist(a: Ref, b: Ref) -> Measure { Measure::Distance { a, b, along: Along::Straight } }

#[test]
fn what_is_said_of_faces_comes_back_onto_a_sheet() {
    let b = drilled();
    let all = Solids::new(std::slice::from_ref(&b));
    let mut s = Sheet::new(Paper::A2, false);
    let above = s.add(What::From(Look::ABOVE), v2(200.0, 200.0));
    let front = s.add(What::From(Look::FRONT), v2(400.0, 200.0));
    let round = round_at(&b, 5.0, v3(15.0, 15.0, 0.0));
    let mut add = |v, m, t| { let i = s.measure(v, m); s.get_mut(i).unwrap().tolerance = t; };
    add(above, dist(plane(&b, -X, 0.0), plane(&b, X, 80.0)), Tolerance::Both(0.1));
    add(above, dist(plane(&b, -X, 0.0), round), Tolerance::Limits { up: 0.05, lo: 0.0 });
    add(above, Measure::Diameter { of: round }, Tolerance::Fit { code: "H7".into(), limits: false });
    // the length of an edge is the way between the faces at its ends, and the same thing twice is said once
    add(front, dist(edge_at(&b, v3(0.0, 0.0, 10.0)), edge_at(&b, v3(0.0, 0.0, 10.0))), Tolerance::None);
    add(front, dist(plane(&b, Z, 20.0), plane(&b, -Z, 0.0)), Tolerance::Both(0.2));
    add(front, Measure::Datum { of: plane(&b, -Z, 0.0), letter: 'A' }, Tolerance::None);
    add(front, Measure::Frame { of: plane(&b, Z, 20.0), form: Form::Parallel, value: 0.05, round: false, most: false, to: vec!['A'] }, Tolerance::None);
    let (l, left) = carried(&[&s], &all);
    assert_eq!((l.len(), left), (6, 0), "{l:?}");
    let of = |v: f64| l.iter().find(|t| t.is == Is::Distance && t.value.is_some_and(|x| (x - v).abs() < 1e-9)).unwrap_or_else(|| panic!("{v}: {l:?}"));
    assert_eq!((of(80.0).tolerance.clone(), of(15.0).tolerance.clone(), of(20.0).tolerance.clone()), (Tolerance::Both(0.1), Tolerance::Limits { up: 0.05, lo: 0.0 }, Tolerance::Both(0.2)));
    assert!(l.iter().any(|t| t.is == Is::Diameter && t.tolerance == Tolerance::Fit { code: "H7".into(), limits: false }));

    // onto a sheet that has the views only
    let mut to = vec![Sheet::new(Paper::A2, false)];
    to[0].add(What::From(Look::ABOVE), v2(200.0, 200.0));
    to[0].add(What::From(Look::FRONT), v2(400.0, 200.0));
    assert_eq!(take(&mut to, &all, &l), Taken { there: 6, left: 0, other: 0 });
    let (again, _) = carried(&[&to[0]], &all);
    assert_eq!(again.len(), 6);
    for t in &l { assert!(again.iter().any(|u| u.is == t.is && u.tolerance == t.tolerance && u.value.zip(t.value).is_none_or(|(a, b)| (a - b).abs() < 1e-9)), "{t:?} is not in {again:?}"); }
    // a second time nothing comes twice, only tolerances
    let n = to[0].sizes.len();
    let mut l = l;
    l[0].tolerance = Tolerance::Both(0.3);
    assert_eq!(take(&mut to, &all, &l).there, 6);
    assert_eq!((to[0].sizes.len(), carried(&[&to[0]], &all).0.iter().filter(|t| t.tolerance == Tolerance::Both(0.3)).count()), (n, 1));
}

#[test]
fn what_cannot_be_shown_is_counted() {
    let b = block(30.0, 20.0, 10.0);
    let all = Solids::new(std::slice::from_ref(&b));
    let mut s = Sheet::new(Paper::A2, false);
    let v = s.add(What::From(Look::FRONT), v2(290.0, 180.0));
    let x = [plane(&b, -X, 0.0), plane(&b, X, 30.0)];
    s.measure(v, dist(x[0], x[1]));
    let (mut l, _) = carried(&[&s], &all);
    // the file says another size than the shape has
    l[0].value = Some(31.0);
    let bare = || { let mut t = Sheet::new(Paper::A2, false); t.add(What::From(Look::FRONT), v2(290.0, 180.0)); vec![t] };
    assert_eq!(take(&mut bare(), &all, &l), Taken { there: 1, left: 0, other: 1 });
    // faces that are not there, of bodies that are not there
    for a in [vec![(0, 99)], vec![(7, 0)], vec![]] { let t = Told { is: Is::Diameter, value: Some(1.0), tolerance: Tolerance::None, a, b: vec![] }; assert_eq!(take(&mut bare(), &all, &[t]), Taken { there: 0, left: 1, other: 0 }); }
    assert_eq!(take(&mut [], &all, &l), Taken { there: 0, left: 1, other: 0 });
}
