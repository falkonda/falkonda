//! Snapping while drawing: by hand, and at random places.

mod common;
use app_sketch::Ref::{New, There};
use common::*;
use std::collections::HashMap;
use std::f64::consts::FRAC_1_SQRT_2;

const NEW: Span<Ref<PointId>, Ref<EntityId>> = Span::Line(New);
fn beside(p: PointId) -> Hold { K::Level(Span::Points(New, There(p))) }
fn above(p: PointId) -> Hold { K::Upright(Span::Points(New, There(p))) }
fn on(e: EntityId) -> Hold { K::On(New, There(e)) }

#[track_caller]
fn is(s: Option<Snap>, say: &str, p: Option<(f64, f64)>, cons: &[Hold]) -> Snap {
    let s = s.unwrap_or_else(|| panic!("no snap, not {say}"));
    assert_eq!(s.words(), say);
    assert_eq!(s.cons, cons, "{say}");
    if let Some((x, y)) = p { assert!(s.p.dist(at(x, y)) < 1e-6, "{say} is at {:?}", s.p); }
    s
}

#[test]
fn snapping_by_hand() {
    let mut s = Sketch::new();
    let a = s.line([10.0, 10.0], [60.0, 10.0]).unwrap();
    let [pa, pb] = ends(&s, a);
    let b = s.line(pb, [60.0, 50.0]).unwrap();
    let c = s.circle([30.0, 40.0], 12.0).unwrap();
    let d = s.line([80.0, 0.0], [110.0, 30.0]).unwrap();
    let e = s.arc([100.0, 60.0], [120.0, 60.0], [100.0, 80.0]).unwrap();
    let cc = centre(&s, c);
    let free = Pen::default();
    let go = |x: f64, y: f64| s.snap(at(x, y), 1.0, &free);
    assert_eq!(is(go(0.5, -0.4), "Origin", Some((0.0, 0.0)), &[]).join, Some(PointId::ORIGIN));
    assert_eq!(is(go(60.4, 10.3), "Corner", Some((60.0, 10.0)), &[]).join, Some(pb));
    assert_eq!(is(go(9.6, 10.3), "End", Some((10.0, 10.0)), &[]).join, Some(pa));
    assert_eq!(is(go(30.3, 39.8), "Centre", Some((30.0, 40.0)), &[]).join, Some(cc));
    is(go(35.4, 10.5), "Middle", Some((35.0, 10.0)), &[K::Middle(New, There(a))]);
    is(go(47.0, 10.6), "On the line", Some((47.0, 10.0)), &[on(a)]);
    is(go(38.9, 48.6), "On the circle", None, &[on(c)]);
    let top = is(go(30.3, 52.4), "Top of the circle", Some((30.0, 52.0)), &[on(c), above(cc)]);
    assert_eq!(top.guides, [[at(30.0, 40.0), at(30.0, 52.0)]]);
    is(go(119.6, 60.2), "End", Some((120.0, 60.0)), &[]);
    is(go(25.0, 0.3), "On the X axis", Some((25.0, 0.0)), &[on(X)]);
    is(go(0.2, 25.0), "On the Y axis", Some((0.0, 25.0)), &[on(Y)]);
    is(go(80.2, 0.3), "End", Some((80.0, 0.0)), &[]);
    let (x, y) = (100.0 + 20.0 * FRAC_1_SQRT_2, 60.0 + 20.0 * FRAC_1_SQRT_2);
    is(go(x + 0.2, y), "Middle", Some((x, y)), &[K::Middle(New, There(e))]);
    let line = is(go(-20.0, 10.4), "In line", Some((-20.0, 10.0)), &[beside(pa)]);
    assert_eq!(line.guides, [[at(10.0, 10.0), at(-20.0, 10.0)]]);
    is(go(80.3, 39.6), "In line both ways", Some((80.0, 40.0)), &[above(ends(&s, d)[0]), beside(cc)]);
    assert_eq!(go(-20.3, -33.0), None, "nothing near but a snap");
    let without = s.snap(at(60.4, 10.3), 1.0, &Pen { skip_points: &[pb], skip_ents: &[a, b], ..free });
    assert!(without.is_none_or(|s| s.join.is_none()), "a skipped point is offered");

    // with a line being drawn
    let from = |x: f64, y: f64, fx: f64, fy: f64| s.snap(at(x, y), 1.0, &Pen { from: Some(at(fx, fy)), ..free });
    is(from(-30.0, 60.4, -60.0, 60.0), "Level, 30 mm", Some((-30.0, 60.0)), &[K::Level(NEW)]);
    is(from(-59.7, 90.2, -60.0, 60.0), "Upright, 30 mm", Some((-60.0, 90.0)), &[K::Upright(NEW)]);
    let mid = s.snap(at(59.6, 30.3), 1.0, &Pen { from: Some(at(0.0, 30.0)), skip_points: &[cc], ..free });
    is(mid, "Middle", Some((60.0, 30.0)), &[K::Middle(New, There(b)), K::Level(NEW)]);
    is(from(59.6, 34.3, 0.0, 34.0), "Level, on the line", Some((60.0, 34.0)), &[K::Level(NEW), on(b)]);
    assert!(is(from(-38.6, 81.0, -60.0, 60.0), "45°, 30 mm", None, &[]).weak);
    let whole = is(from(-52.0, 107.4, -60.0, 60.0), "", None, &[]);
    assert!(whole.weak);
    near(whole.p.dist(at(-60.0, 60.0)), 48.0, 1e-9, "a whole length");
    let w = (12.0_f64 / 40.0).acos();
    let t = (30.0 + 12.0 * w.cos(), 40.0 - 12.0 * w.sin());
    is(from(t.0 + 0.3, t.1 - 0.2, 70.0, 40.0), "Tangent", Some(t), &[on(c), K::Tangent(New, There(c))]);
    is(from(90.3, 10.4, 77.0, 23.0), "Square", Some((90.0, 10.0)), &[on(d), K::Square(New, There(d))]);
    let on_from = |x: f64, y: f64, fx: f64, fy: f64, chain: EntityId| s.snap(at(x, y), 1.0, &Pen { from: Some(at(fx, fy)), chain: Some(chain), ..free });
    is(on_from(93.3, 46.8, 110.0, 30.0, d), "Square", None, &[K::Square(There(d), New)]);
    is(on_from(127.2, 46.6, 110.0, 30.0, d), "In a row", None, &[K::Inline(There(d), New)]);
    is(on_from(89.6, 80.3, 100.0, 80.0, e), "Tangent, 10 mm", Some((90.0, 80.0)), &[K::Tangent(There(e), New)]);
    let both = is(from(10.3, 60.2, 60.0, 60.0), "Level, in line", Some((10.0, 60.0)), &[K::Level(NEW), above(pa)]);
    assert_eq!(both.guides, [[at(10.0, 10.0), at(10.0, 60.0)]]);
    assert_eq!(is(from(10.3, 9.9, 10.0, 60.0), "End", Some((10.0, 10.0)), &[K::Upright(NEW)]).join, Some(pa));

    // a rectangle, and circles
    let r = s.snap(at(-20.4, 23.2), 1.0, &Pen { draw: Draw::Rect, from: Some(at(-60.0, 3.0)), skip_points: &[pa, pb], ..free }).unwrap();
    assert!(r.weak && r.p.dist(at(-20.0, 23.0)) < 1e-9, "round width and height: {r:?}");
    let round = |x: f64, y: f64, fx: f64, fy: f64| s.snap(at(x, y), 1.0, &Pen { draw: Draw::Circle, from: Some(at(fx, fy)), ..free });
    let r = is(round(-39.8, 60.2, -60.0, 60.0), "⌀40", None, &[]);
    assert_eq!((r.r, r.weak), (Some(20.0), true));
    let r = is(round(35.0, 10.3, 35.0, 25.0), "Tangent", Some((35.0, 10.0)), &[K::Tangent(New, There(a))]);
    assert_eq!(r.r, Some(15.0));
    let r = is(round(59.8, 10.1, 20.0, 0.0), "Through this point", Some((60.0, 10.0)), &[K::On(There(pb), New)]);
    assert_eq!(r.join, Some(pb));
    // the circle then keeps to it
    let mut t = s.clone();
    let c = t.circle([35.0, 25.0], 15.0).unwrap();
    let o = centre(&t, c);
    assert_eq!(t.hold(&round(35.0, 10.3, 35.0, 25.0).unwrap().cons, o, Some(c)).len(), 1);
    assert_eq!(t.state().clash, None);
}

/// A rectangle drawn with four clicks holds together by itself.
#[test]
fn four_clicks() {
    let mut s = Sketch::new();
    let first = s.place(&at(5.0, 7.0).into(), None, false).unwrap().p;
    let (mut p, mut chain) = (first, None);
    for (x, y) in [(65.6, 6.2), (64.3, 48.0), (4.2, 47.5), (5.7, 7.9)] {
        let q = s.snap(at(x, y), 2.0, &Pen { from: Some(pt(&s, p)), chain, ..Pen::default() }).unwrap();
        let q = s.place(&q, Some(p), false).unwrap();
        (p, chain) = (q.p, q.line);
    }
    assert!(p == first && s.entities().len() == 4, "the last click does not close it");
    assert_eq!(s.state().free, 4);
    let r = s.regions();
    assert_eq!(r.list.len(), 1);
    near(r.list[0].area, 60.0 * 41.0, 1e-6, "area of the drawn rectangle");
    // a line back to where it begins is none
    let before = s.clone();
    let here = Snap { join: Some(p), ..at(0.0, 0.0).into() };
    assert_eq!(s.place(&here, Some(p), false).unwrap_err().why, "A line needs two different ends.");
    assert_eq!(s.place(&Snap { join: Some(PointId::new(99)), ..at(0.0, 0.0).into() }, None, false).unwrap_err().why, "One of the things picked is not there any more.");
    assert_eq!(s.place(&at(f64::NAN, 0.0).into(), Some(p), false).unwrap_err().why, "That is not a number.");
    assert_eq!(s, before);
}

/// Wherever the pointer is: an offer is near, it holds, and it moves nothing.
#[test]
fn snapping_at_random() {
    let (mut r, mut said, mut n, mut none) = (Rnd(1259343441), HashMap::<String, usize>::new(), 0, 0);
    for _ in 0..120 {
        let k = 3 + r.below(6);
        let mut s = clutter(&mut r, k);
        assert!(s.solve().ok);
        for _ in 0..25 {
            let pts = in_order(&s);
            let e = r.pick(s.entities()).unwrap();
            let g = s.piece(e.id);
            let tol = r.between(0.5, 3.0);
            let base = match g { Some(g) if r.next() < 0.7 => g.at(r.next()).0, Some(_) => r.place(60.0), None => { r.next(); r.place(60.0) } };
            let here = base + at(r.between(-1.0, 1.0), r.between(-1.0, 1.0)) * tol;
            let from = if r.next() < 0.7 { r.pick(&pts) } else { None };
            let chain = from.and_then(|p| s.entities().iter().find(|e| e.what.ends().is_some_and(|l| l.contains(&p)))).map(|e| e.id);
            let draw = if from.is_some() && r.next() < 0.1 { Draw::Rect } else { Draw::Line };
            n += 1;
            let Some(q) = s.snap(here, tol, &Pen { draw, from: from.map(|p| pt(&s, p)), chain, ..Pen::default() }) else { none += 1; continue };
            let word: String = q.words().english().split(' ').map(|w| if w.starts_with(|c: char| c.is_ascii_digit()) { "n" } else { w }).collect::<Vec<_>>().join(" ");
            *said.entry(word).or_default() += 1;
            assert!(q.p.dist(here) <= 1.2 * tol, "{} goes {} tol away", q.words().english(), q.p.dist(here) / tol);
            assert!(q.p.is_finite() && q.join.is_none_or(|j| pt(&s, j) == q.p && pts.contains(&j)));
            if draw == Draw::Rect { continue; }
            assert!(q.join.is_none() || q.join != from, "offers the beginning of the line");
            let mut t = s.clone();
            let made = t.place(&q, from, false).unwrap();
            assert_eq!(t.entities().len(), s.entities().len() + usize::from(from.is_some()));
            assert!(moved(&s, &t) < 1e-6 && pt(&t, made.p).dist(q.p) < 1e-6, "{} moves the sketch", q.words().english());
            for c in &q.cons {
                let c = c.map(|p| Some(match p { New => made.p, There(p) => p }), |e| match e { New => made.line, There(e) => Some(e) }).unwrap();
                match t.add(c) { Ok(Added::Holds { moved, .. }) => assert!(moved < 1e-6, "{}: {c:?} moves something", q.words().english()), Ok(_) => {} Err(e) => assert!(e.already, "{}: {c:?} does not hold: {e:?}", q.words().english()) }
            }
        }
    }
    let mut said: Vec<_> = said.into_iter().collect();
    said.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    println!("{n} places, {none} without an offer; {said:?}");
    assert_eq!((n, none, r.0), (3000, 161, 318399312), "not the places of the first version");
}
