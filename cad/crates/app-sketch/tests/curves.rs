//! Free curves: ellipses, their arcs, conics and splines, held by constraints, cut, closed, dragged and kept.

mod common;
use app_sketch::inside::Equations;
use common::*;
use std::f64::consts::PI;

const EPS: f64 = 1e-6;

fn places(l: &[[f64; 2]]) -> Vec<Place> { l.iter().map(|&p| p.into()).collect() }
fn through(s: &mut Sketch, l: &[[f64; 2]], closed: bool) -> Made { s.spline(&places(l), closed).unwrap() }
fn free(s: &Sketch, e: EntityId) -> Free { match s.piece(e).unwrap() { Piece::Free(f) => f, g => panic!("{g:?} is not a free curve") } }
/// How far the direction of a curve at a place is from another one, as the sine.
#[track_caller]
fn slant(s: &Sketch, e: EntityId, p: Point2, d: Point2) -> f64 { let g = s.piece(e).unwrap(); let (q, w) = g.at(g.nearest(p)); assert!(q.dist(p) < 1e-4, "{p:?} is not on the curve, but {q:?}"); (w.cross(d) / (w.norm() * d.norm())).abs() }
/// Solves, and holds as well when solved again.
#[track_caller]
fn good(s: &Sketch) { let mut t = s.clone(); assert!(t.solve().ok, "does not hold"); assert!(s.off() < 1e-6, "off by {}", s.off()); }

/// One of each curve, at random.
fn some(s: &mut Sketch, r: &mut Rnd) -> Vec<EntityId> {
    let mut l = vec![];
    let p = |r: &mut Rnd| Place::from(r.place(40.0));
    let (c, a) = (r.place(20.0), r.place(40.0));
    let half = r.between(4.0, 30.0);
    l.push(s.ellipse(c, a, half).unwrap().ents[0]);
    let (c, a) = (r.place(20.0), r.place(40.0));
    l.push(s.ellipse_arc(c, a, 12.0, r.place(40.0), r.place(40.0)).unwrap().ents[0]);
    for closed in [false, true] {
        let q: Vec<Place> = (0..5).map(|_| p(r)).collect();
        let m = s.spline(&q, closed).unwrap();
        s.set_handle(m.ents[0], m.pts[2], true).unwrap();
        l.push(m.ents[0]);
        let q: Vec<Place> = (0..6).map(|_| p(r)).collect();
        l.push(s.spline_pulled(&q, 3, closed).unwrap().ents[0]);
    }
    l.push(s.conic(p(r), p(r), p(r), 0.6).unwrap().ents[0]);
    // one that ends where it begins, with a corner there
    let (a, b, c) = (s.add_point(r.place(40.0)).unwrap(), p(r), p(r));
    l.push(s.nurbs(&[a.into(), b, c, p(r), a.into()], 3, &[0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0, 2.0], &[]).unwrap().ents[0]);
    l
}

#[test]
fn slopes_of_equations_with_curves() {
    let (mut r, mut checks, mut worst) = (Rnd(4711), 0, 0.0_f64);
    for _ in 0..12 {
        let mut s = Sketch::new();
        let l = some(&mut s, &mut r);
        let (a, b) = (r.place(40.0), r.place(40.0));
        let line = s.line(a, b).unwrap();
        let circle = s.circle(r.place(40.0), r.between(4.0, 20.0)).unwrap();
        let o = s.add_point(r.place(40.0)).unwrap();
        let mut all: Vec<Ask> = vec![];
        for (i, &e) in l.iter().enumerate() {
            all.extend([K::On(o, e).into(), K::Gap(o, e).value(5.0), K::Tangent(line, e).into(), K::Tangent(e, X).into()]);
            for side in [1, -1] { all.push(Ask::from(K::Tangent(e, circle)).side(side)); }
            all.push(K::Tangent(e, l[(i + 1) % l.len()]).into());
        }
        for ask in all {
            let mut t = s.clone();
            t.tie(ask.clone()).unwrap_or_else(|e| panic!("{ask:?}: {e:?}"));
            let mut e = Equations::new(&t);
            let its = e.of(0);
            assert!(!its.is_empty(), "no equation for {ask:?}");
            for i in its {
                let x0: Vec<(usize, f64)> = e.look(i).1;
                for (v, slope) in x0 {
                    let (x, h) = (*e.x(v), 1e-5);
                    let mut at = |d: f64| { *e.x(v) = x + d; e.look(i).0 };
                    let one = (at(h) - at(-h)) / (2.0 * h);
                    let two = (at(2.0 * h) - at(-2.0 * h)) / (4.0 * h);
                    *e.x(v) = x;
                    e.look(i);
                    // where the nearest place jumps, there is no slope to measure
                    if !((one - two).abs() <= 1e-4 * (1.0 + one.abs())) { continue; }
                    let d = (one - slope).abs() / (1.0 + slope.abs());
                    worst = worst.max(d);
                    assert!(d < 1e-3, "{ask:?}, equation {i}, unknown {v}: {slope} but measured {one}");
                    checks += 1;
                }
            }
        }
    }
    println!("{checks} slopes, largest difference {worst:.1e}");
    assert!(checks > 5000);
}

#[test]
fn a_spline_that_leaves_a_line_smoothly() {
    let mut s = Sketch::new();
    let l = s.line([0.0, 0.0], [20.0, 0.0]).unwrap();
    let q = ends(&s, l)[1];
    let c = s.spline(&[q.into(), [35.0, 12.0].into(), [50.0, 0.0].into()], false).unwrap();
    holds(s.add(K::Tangent(l, c.ents[0])));
    good(&s);
    // no point gave way, only the direction
    near(pt(&s, c.pts[1]).dist(at(35.0, 12.0)), 0.0, 1e-9, "the middle point stays");
    let [a, b] = ends(&s, l).map(|p| pt(&s, p));
    assert!(slant(&s, c.ents[0], b, b - a) < 1e-9);
    // and it goes on, it does not turn back
    let g = s.piece(c.ents[0]).unwrap();
    assert!(g.at(0.0).1.dot(b - a) > 0.0);
    // turning the line turns the curve with it
    let mut d = Drag::point(ends(&s, l)[0]);
    for y in [2.0, 6.0, 14.0] { assert!(d.step(&mut s, at(0.0, y)).ok); }
    let [a, b] = ends(&s, l).map(|p| pt(&s, p));
    assert!((a.y - 14.0).abs() < 0.1 && slant(&s, c.ents[0], b, b - a) < 1e-7);
}

#[test]
fn an_ellipse_fully_held() {
    let mut s = Sketch::new();
    let m = s.ellipse([3.0, 2.0], [23.0, 5.0], 8.0).unwrap();
    let (e, [c, a, b]) = (m.ents[0], [m.pts[0], m.pts[1], m.pts[2]]);
    assert_eq!(s.state().free, 5, "place, turn and both sizes");
    holds(s.add(K::Together(c, PointId::ORIGIN)));
    holds(s.add(K::Level(Span::Points(c, a))));
    holds(s.add(K::Dist { p: c, q: a, along: None }.value(20.0)));
    holds(s.add(K::Dist { p: c, q: b, along: None }.value(8.0)));
    assert_eq!(s.state().free, 0);
    let list = s.regions().list;
    assert_eq!(list.len(), 1);
    near(list[0].area, PI * 160.0, 1e-6, "its area");
    let Exact::Ellipse { c, u, v, .. } = free(&s, e).exact() else { panic!() };
    near(c.norm() + (u.norm() - 20.0).abs() + (v.norm() - 8.0).abs() + u.dot(v).abs(), 0.0, 1e-6, "as given");
    // a point on it, 12 to the right: the ellipse says how high
    let p = s.add_point(at(11.0, 9.0)).unwrap();
    holds(s.add(K::On(p, e)));
    holds(s.add(K::Dist { p: PointId::ORIGIN, q: p, along: Some(Axis::X) }.value(12.0)));
    near(pt(&s, p).y, 8.0 * (1.0f64 - 0.36).sqrt(), EPS, "on the ellipse");
    assert_eq!(s.state().free, 0);
    good(&s);
}

#[test]
fn tangents_between_all_kinds() {
    let mut r = Rnd(99);
    let (mut done, mut all) = (0, 0);
    for _ in 0..12 {
        let mut s = Sketch::new();
        let l = some(&mut s, &mut r);
        let line = s.line([-50.0, 45.0], [50.0, 47.0]).unwrap();
        let circle = s.circle([70.0, 0.0], 9.0).unwrap();
        for (i, &e) in l.iter().enumerate() {
            if i == 1 { continue; } // a part of an ellipse touches with the rest of it as well, like an arc
            for f in [line, circle] {
                let mut t = s.clone();
                all += 1;
                if t.add(K::Tangent(f, e)).is_err() { continue; }
                done += 1;
                good(&t);
                // they touch
                let (g, h) = (t.piece(e).unwrap(), t.piece(f).unwrap());
                let near = match h { Piece::Arc { c, r, .. } => (0..=4000).map(|i| (g.at(f64::from(i) / 4000.0).0.dist(c) - r).abs()).fold(f64::INFINITY, f64::min),
                    Piece::Line { a, b } => (0..=4000).map(|i| ((g.at(f64::from(i) / 4000.0).0 - a).cross(b - a) / a.dist(b)).abs()).fold(f64::INFINITY, f64::min), Piece::Free(_) => unreachable!() };
                assert!(near < 1e-2, "{e} does not touch {f}: {near}");
            }
        }
    }
    println!("{done} of {all}");
    assert!(done * 10 >= all * 9, "only {done} of {all}");
}

#[test]
fn areas_with_curves() {
    // a drop: one closed spline through three points, cut by a line
    let mut s = Sketch::new();
    let c = through(&mut s, &[[0.0, 0.0], [30.0, 10.0], [30.0, -10.0]], true);
    let whole = s.regions().list;
    assert_eq!(whole.len(), 1);
    s.line([20.0, -40.0], [20.0, 40.0]).unwrap();
    let two = s.regions().list;
    assert_eq!(two.len(), 2);
    near(two.iter().map(|r| r.area).sum::<f64>(), whole[0].area, 1e-6, "both parts are the whole");
    // against a sum over many small steps
    let f = free(&s, c.ents[0]);
    let g = Piece::Free(f);
    let n = 200_000;
    let sum: f64 = (0..n).map(|i| { let [a, b] = [i, i + 1].map(|i| g.at(f64::from(i) / f64::from(n)).0); a.cross(b) / 2.0 }).sum();
    near(sum.abs(), whole[0].area, 1e-5, "its area");

    // an eight crosses itself: two areas
    let mut s = Sketch::new();
    through(&mut s, &[[-20.0, 10.0], [20.0, -10.0], [20.0, 10.0], [-20.0, -10.0]], true);
    let l = s.regions().list;
    assert_eq!(l.len(), 2);
    near(l[0].area, l[1].area, 1e-6, "both the same");

    // an ellipse with a hole of the same form, and a circle that touches it from inside at both ends
    let mut s = Sketch::new();
    s.ellipse([0.0, 0.0], [30.0, 0.0], 20.0).unwrap();
    s.circle([0.0, 0.0], 20.0).unwrap();
    let mut a: Vec<f64> = s.regions().list.iter().map(|r| r.area).collect();
    a.sort_by(f64::total_cmp);
    assert_eq!(a.len(), 3, "{a:?}");
    near(a[0], PI * 100.0, 1e-3, "left"); near(a[1], PI * 100.0, 1e-3, "right"); near(a[2], PI * 400.0, 1e-3, "the circle");

    // half an ellipse closed by a line
    let mut s = Sketch::new();
    let m = s.ellipse_arc([0.0, 0.0], [30.0, 0.0], 20.0, [30.0, 0.0], [-30.0, 0.0]).unwrap();
    s.line(m.pts[3], m.pts[4]).unwrap();
    let l = s.regions().list;
    assert_eq!(l.len(), 1);
    near(l[0].area, PI * 300.0, 1e-6, "half of it");
}

#[test]
fn a_conic_is_what_it_says() {
    // a quarter of a circle is the conic with rho √2 - 1, and a half gives the parabola
    let mut s = Sketch::new();
    let m = s.conic([10.0, 0.0], [10.0, 10.0], [0.0, 10.0], 2f64.sqrt() - 1.0).unwrap();
    let g = s.piece(m.ents[0]).unwrap();
    for i in 0..=20 { near(g.at(f64::from(i) / 20.0).0.norm(), 10.0, 1e-9, "a circle"); }
    s.set_rho(m.ents[0], 0.5).unwrap();
    near(s.rho(m.ents[0]).unwrap(), 0.5, 1e-12, "rho");
    let g = s.piece(m.ents[0]).unwrap();
    near(g.at(0.5).0.dist(at(7.5, 7.5)), 0.0, 1e-9, "half way to the tip");
    assert!(s.set_rho(m.ents[0], 1.0).is_err());
}

#[test]
fn cutting_curves() {
    // a spline cut by two lines leaves its outer parts, exactly where they were
    let mut s = Sketch::new();
    let c = through(&mut s, &[[0.0, 0.0], [15.0, 12.0], [30.0, -8.0], [45.0, 5.0]], false);
    let old = s.piece(c.ents[0]).unwrap();
    for x in [10.0, 35.0] { s.line([x, -30.0], [x, 30.0]).unwrap(); }
    s.trim(c.ents[0], at(22.0, 3.0)).unwrap();
    good(&s);
    let left: Vec<EntityId> = s.entities().iter().filter(|e| matches!(e.what, Entity::Spline(_))).map(|e| e.id).collect();
    assert_eq!(left.len(), 2);
    for e in left {
        let g = s.piece(e).unwrap();
        for i in 0..=50 { let p = g.at(f64::from(i) / 50.0).0; let d = old.at(old.nearest(p)).0.dist(p); assert!(d < 1e-6, "moved by {d}"); assert!(p.x < 10.0 + 1e-6 || p.x > 35.0 - 1e-6); }
    }
    // an ellipse opens
    let mut s = Sketch::new();
    let m = s.ellipse([0.0, 0.0], [30.0, 0.0], 20.0).unwrap();
    s.line([-50.0, 0.0], [50.0, 0.0]).unwrap();
    s.trim(m.ents[0], at(0.0, -20.0)).unwrap();
    good(&s);
    let g = s.piece(m.ents[0]).unwrap();
    assert!(!g.is_full() && (0..=20).all(|i| g.at(f64::from(i) / 20.0).0.y > -1e-6));
    assert_eq!(s.regions().list.len(), 1);
    // a loop is taken off at the place where the curve crosses itself
    let mut s = Sketch::new();
    let c = through(&mut s, &[[0.0, 0.0], [30.0, 20.0], [15.0, 40.0], [0.0, 20.0], [30.0, 0.0]], false);
    assert_eq!(s.regions().list.len(), 1);
    s.trim(c.ents[0], at(15.0, 40.0)).unwrap();
    assert_eq!(s.regions().list.len(), 0);
    good(&s);
}

#[test]
fn a_rounded_corner_with_a_curve() {
    let mut s = Sketch::new();
    let c = through(&mut s, &[[0.0, 0.0], [20.0, 6.0], [40.0, 0.0]], false);
    let l = s.line(c.pts[2], [40.0, 40.0]).unwrap();
    let f = s.fillet(&[c.pts[2]], 5.0).unwrap();
    good(&s);
    let arc = s.entities().iter().find(|e| matches!(e.what, Entity::Arc { .. })).unwrap().id;
    near(s.radius(arc).unwrap(), 5.0, EPS, "its radius");
    let [a, b] = ends(&s, arc).map(|p| pt(&s, p));
    let o = pt(&s, centre(&s, arc));
    let (on, other) = if (a.x - 40.0).abs() < 1e-6 { (a, b) } else { (b, a) };
    assert!(((on - o).normalized().unwrap().x.abs() - 1.0).abs() < 1e-6, "square to the line");
    assert!(slant(&s, c.ents[0], other, (other - o).perp()) < 1e-6, "and to the curve");
    let _ = (f, l);
}

#[test]
fn mirrored_curves_follow() {
    let mut s = Sketch::new();
    let c = through(&mut s, &[[5.0, 0.0], [15.0, 12.0], [30.0, -8.0]], false);
    s.set_handle(c.ents[0], c.pts[0], true).unwrap();
    let e = s.ellipse_arc([30.0, 30.0], [45.0, 32.0], 8.0, [45.0, 32.0], [30.0, 40.0]).unwrap();
    let m = s.mirror(&[c.ents[0], e.ents[0]], Y).unwrap();
    good(&s);
    let same = |s: &Sketch| {
        let new: Vec<Piece> = m.ents.iter().filter(|&&e| s.entity(e).is_some_and(|e| e.is_curve())).map(|&e| s.piece(e).unwrap()).collect();
        assert_eq!(new.len(), 2);
        for (old, new) in [c.ents[0], e.ents[0]].iter().zip(new) {
            let g = s.piece(*old).unwrap();
            for i in 0..=30 { let p = g.at(f64::from(i) / 30.0).0; let q = at(-p.x, p.y); let d = new.at(new.nearest(q)).0.dist(q); assert!(d < 1e-5, "{d} beside"); }
        }
    };
    same(&s);
    let mut d = Drag::point(c.pts[1]);
    assert!(d.step(&mut s, at(18.0, 20.0)).ok);
    same(&s);
}

#[test]
fn pulling_curves() {
    // a point takes the curve along, the others stay
    let mut s = Sketch::new();
    let c = through(&mut s, &[[0.0, 0.0], [15.0, 12.0], [30.0, 0.0]], false);
    let mut d = Drag::point(c.pts[1]);
    assert!(d.step(&mut s, at(16.0, 30.0)).ok);
    near(pt(&s, c.pts[1]).dist(at(16.0, 30.0)), 0.0, 1e-2, "at the pointer");
    near(pt(&s, c.pts[2]).dist(at(30.0, 0.0)), 0.0, 1e-6, "stays");
    // the curve itself goes as a whole, form and all
    let was: Vec<Point2> = c.pts.iter().map(|&p| pt(&s, p)).collect();
    let g = s.piece(c.ents[0]).unwrap().at(0.3).0;
    let mut d = Drag::entity(c.ents[0], g);
    for i in 1..=5 { assert!(d.step(&mut s, g + at(4.0, -2.0) * f64::from(i)).ok); }
    for (&p, w) in c.pts.iter().zip(was) { near(pt(&s, p).dist(w + at(20.0, -10.0)), 0.0, 1e-2, "all goes along"); }
    // the middle of an ellipse too
    let mut s = Sketch::new();
    let m = s.ellipse([0.0, 0.0], [30.0, 0.0], 20.0).unwrap();
    let mut d = Drag::point(m.pts[0]);
    assert!(d.step(&mut s, at(7.0, 9.0)).ok);
    near(pt(&s, m.pts[1]).dist(at(37.0, 9.0)) + pt(&s, m.pts[2]).dist(at(7.0, 29.0)), 0.0, 1e-2, "both ends");
    good(&s);
}

#[test]
fn points_and_handles_come_and_go() {
    let mut s = Sketch::new();
    let c = through(&mut s, &[[0.0, 0.0], [15.0, 12.0], [30.0, 0.0], [45.0, 9.0]], false);
    let e = c.ents[0];
    let g = s.piece(e).unwrap();
    // a new handle lies where the curve goes already
    s.set_handle(e, c.pts[1], true).unwrap().unwrap();
    let h = s.piece(e).unwrap();
    for i in 0..=30 { let t = f64::from(i) / 30.0; near(g.at(t).0.dist(h.at(t).0), 0.0, 1e-9, "the form"); }
    let p = s.insert_point(e, at(22.0, 6.0)).unwrap();
    assert!(g.at(g.nearest(pt(&s, p))).0.dist(pt(&s, p)) < 1e-6);
    let Some(Entity::Spline(l)) = s.entity(e) else { panic!() };
    assert_eq!((l.count(), l.pts.len(), l.pts[2]), (5, 6, p));
    s.drop_point(e, c.pts[1]).unwrap();
    let Some(Entity::Spline(l)) = s.entity(e) else { panic!() };
    assert_eq!((l.count(), l.pts.len()), (4, 4), "its handle went too");
    assert!(s.entities().iter().all(|e| !e.help), "and the line along it");
    for p in [c.pts[0], c.pts[2]] { s.drop_point(e, p).unwrap(); }
    assert_eq!(s.drop_point(e, p).unwrap_err().why, "A curve needs two points.");
    good(&s);
}

#[test]
fn kept_as_text() {
    let mut r = Rnd(31);
    for _ in 0..20 {
        let mut s = Sketch::new();
        some(&mut s, &mut r);
        let text = s.to_text();
        assert!(text.starts_with("sketch 2 "));
        let t = Sketch::from_text(&text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
        assert_eq!(s, t);
        assert_eq!(text, t.to_text());
    }
    // damage is told, and never makes a curve that cannot be
    let mut s = Sketch::new();
    let l = places(&[[0.0, 0.0], [10.0, 5.0], [20.0, 0.0], [30.0, 4.0]]);
    s.nurbs(&l, 3, &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0], &[1.0, 2.0, 0.5, 1.0]).unwrap();
    let good = s.to_text();
    for (a, b) in [("degree 3", "degree 0"), ("degree 3", "degree 4"), ("by 0.5", "by 0"), ("by 0.5", "by -1"), (" by 0.5", ""), ("knots 0", "knots 9"), ("pulled 4", "pulled 99999999"), ("pulled 4", "pulled 0"), ("knots 0 0 0 0 1", "knots 0 0 0 0 nan")] {
        let bad = good.replacen(a, b, 1);
        assert_ne!(bad, good, "{a}");
        assert!(Sketch::from_text(&bad).is_err(), "{bad}");
    }
}

#[test]
fn curves_that_cannot_be() {
    let mut s = Sketch::new();
    let before = s.clone();
    assert!(s.ellipse([0.0, 0.0], [0.0, 0.0], 5.0).is_err());
    assert!(s.ellipse([0.0, 0.0], [9.0, 0.0], 0.0).is_err());
    assert!(s.ellipse_arc([0.0, 0.0], [9.0, 0.0], 5.0, [9.0, 0.0], [12.0, 0.0]).is_err());
    assert!(s.spline(&places(&[[0.0, 0.0]]), false).is_err());
    assert!(s.spline(&places(&[[0.0, 0.0], [0.0, 0.0], [5.0, 5.0]]), false).is_err());
    assert!(s.spline(&places(&[[0.0, 0.0], [5.0, 5.0]]), true).is_err());
    assert!(s.spline_pulled(&places(&[[1.0, 1.0], [1.0, 1.0]]), 3, false).is_err());
    assert!(s.conic([0.0, 0.0], [5.0, 5.0], [9.0, 0.0], 1.5).is_err());
    assert_eq!(s, before, "nothing is left behind");
    let c = through(&mut s, &[[0.0, 0.0], [15.0, 12.0], [30.0, 0.0]], false);
    let l = s.line([0.0, 50.0], [9.0, 50.0]).unwrap();
    for k in [K::On(c.pts[1], c.ents[0]), K::Middle(c.pts[0], c.ents[0]), K::Equal(c.ents[0], l), K::Parallel(c.ents[0], l), K::Len(c.ents[0]), K::Rad(c.ents[0]), K::Concentric(c.ents[0], c.ents[0])] {
        assert!(s.add(k).is_err(), "{k:?}");
    }
}

/// Whatever is done to random curves: nothing breaks, what is refused changes nothing, and what is left holds.
#[test]
fn anything_with_curves() {
    let (mut ok, mut no) = ([0; 7], [0; 7]);
    for seed in 1..=60 {
        let mut r = Rnd(seed * 7919);
        let mut s = Sketch::new();
        let l = some(&mut s, &mut r);
        let keep = [r.below(8), r.below(8)];
        let gone: Vec<EntityId> = l.iter().enumerate().filter(|(i, _)| !keep.contains(i)).map(|e| *e.1).collect();
        s.remove(&gone, &[]);
        s.line(r.place(50.0), r.place(50.0)).unwrap();
        s.circle(r.place(30.0), r.between(5.0, 25.0)).unwrap();
        for _ in 0..14 {
            let all: Vec<EntityId> = s.entities().iter().map(|e| e.id).collect();
            let (Some(e), Some(f)) = (r.pick(&all), r.pick(&all)) else { break };
            let p = PointId::new(1 + r.below(s.points().len() - 1) as u32);
            let q = PointId::new(1 + r.below(s.points().len() - 1) as u32);
            let before = s.clone();
            let what = r.below(7);
            let mut said = String::new();
            let done = match what {
                0 => { let k: Ask = match r.below(9) { 6.. => K::Curvature(e, f).into(), 0 => K::On(p, e).into(), 1 => K::Together(p, q).into(), 2 => K::Concentric(e, f).into(), 3 => K::Gap(p, e).value(r.between(2.0, 20.0)), _ => K::Tangent(e, f).into() }; said = format!("{k:?}"); s.add(k).is_ok() }
                1 => s.trim(e, r.place(40.0)).is_ok(),
                2 => s.fillet(&[p], r.between(1.0, 6.0)).is_ok(),
                3 => s.mirror(&[e], if r.next() < 0.5 { X } else { f }).is_ok(),
                4 => { let mut d = if r.next() < 0.5 { Drag::point(p) } else { let g = s.piece(e).unwrap().at(r.next()).0; Drag::entity(e, g) }; let (a, b) = (r.place(50.0), r.place(50.0)); d.step(&mut s, a).ok && d.step(&mut s, b).ok }
                5 => s.set_bend(e, p, r.next() < 0.8).is_ok(),
                _ => { s.remove(&[e], &[]); true }
            };
            if done { ok[what] += 1; } else { no[what] += 1; }
            if !done && what != 4 { assert_eq!(s, before, "{seed}: refused, but it changed something"); }
            assert!(s.off() < 1e-4, "{seed}: off by {} after {what} {said}\n{}\n{}", s.off(), before.to_text(), s.to_text());
            assert_eq!(Sketch::from_text(&s.to_text()).unwrap_or_else(|e| panic!("{seed}: {e:?} after {what} {e:?} {f:?}\n{}\n{}", before.to_text(), s.to_text())), s, "{seed}: as text");
            let list = s.regions().list;
            assert!(list.iter().all(|r| r.area.is_finite() && r.area > 0.0), "{seed}: areas");
            s.state();
        }
        s.guess(&l, None);
        s.ways();
    }
    println!("done {ok:?}, refused {no:?}");
}

/// What a sketch gives away it can also take in, also the other way round, turned and larger.
#[test]
fn exact_curves_come_and_go() {
    let mut r = Rnd(5);
    for _ in 0..40 {
        let mut s = Sketch::new();
        for e in some(&mut s, &mut r) {
            let Some(g @ Piece::Free(_)) = s.piece(e) else { continue };
            let turn = |p: Point2| Point2::new(3.0 - 2.0 * p.y, 1.0 + 2.0 * p.x);
            for g in [g.clone(), g.flip(), g.moved(2.0, turn), g.flip().moved(2.0, turn)] {
                let Piece::Free(f) = &g else { panic!() };
                let h = f.exact().piece();
                let mut t = Sketch::new();
                let made = t.free_piece(&f.exact(), f.a, f.b).unwrap_or_else(|e| panic!("{:?} {:?}", e.why, f.exact()));
                let k = t.piece(made.ents[0]).unwrap();
                assert_eq!((h.is_full(), k.is_full()), (g.is_full(), g.is_full()), "{g:?}");
                for i in 0..=20 {
                    let (p, u) = g.at(f64::from(i) / 20.0);
                    let (q, v) = h.at(f64::from(i) / 20.0);
                    assert!(p.dist(q) < 1e-9 && u.dist(v) < 1e-6, "{p:?} {q:?}");
                    assert!(k.distance(p) < 1e-7, "{p:?} is {} off", k.distance(p));
                }
                if g.is_full() { assert!(!t.regions().list.is_empty()); }
            }
        }
    }
}
