//! Curves that bend equally where they meet, and splines whose ends say how much they bend.

mod common;
use app_sketch::Recipe;
use app_sketch::inside::Equations;
use common::*;

/// How far two things are from running on smoothly at a place: the sine between them, and the difference of their bends in 1/mm.
#[track_caller]
fn joint(s: &Sketch, a: EntityId, b: EntityId, p: Point2) -> (f64, f64) {
    let one = |e: EntityId| {
        let g = s.piece(e).unwrap();
        let t = g.nearest(p);
        let (q, w) = g.at(t);
        assert!(q.dist(p) < 1e-5, "{p:?} is not on it, but {q:?}");
        (w / w.norm(), g.bend(t))
    };
    let ((u, k), (v, l)) = (one(a), one(b));
    (u.cross(v).abs(), (k - l * u.dot(v).signum()).abs())
}
#[track_caller]
fn smooth(s: &Sketch, a: EntityId, b: EntityId, p: PointId) {
    let (w, k) = joint(s, a, b, pt(s, p));
    assert!(w < 1e-7 && k < 1e-6, "turned by {w}, bends differ by {k}\n{}", s.to_text());
    let mut t = s.clone();
    assert!(t.solve().ok && s.off() < 1e-6, "off by {}", s.off());
    assert_eq!(Sketch::from_text(&s.to_text()).unwrap(), *s, "as text");
}
fn places(l: &[[f64; 2]]) -> Vec<Place> { l.iter().map(|&p| p.into()).collect() }

/// From a line into a round and back: what every good transition is made for.
#[test]
fn a_spline_between_a_line_and_an_arc() {
    let mut s = Sketch::new();
    let l = s.line([0.0, 0.0], [20.0, 0.0]).unwrap();
    let c = s.add_point(at(60.0, 20.0)).unwrap();
    let a = sweep(&mut s, c, 15.0, 0.0, 2.0);
    let (p, q) = (ends(&s, l)[1], ends(&s, a)[0]);
    let m = s.spline(&[p.into(), [45.0, -4.0].into(), q.into()], false).unwrap();
    let (e, before) = (m.ents[0], s.clone());
    let first = holds(s.add(K::Curvature(l, e)));
    smooth(&s, l, e, p);
    holds(s.add(K::Curvature(a, e)));
    smooth(&s, l, e, p);
    smooth(&s, a, e, q);
    // only the ends of the curve gave way: they point and bend another way now
    near(moved(&before, &s), 0.0, 1e-7, "nothing that was there moved");
    // it goes on, it does not turn back
    let g = s.piece(e).unwrap();
    assert!(g.at(0.0).1.x > 0.0 && g.at(1.0).1.y > 0.0, "{g:?}");
    // the round grows, and the curve with it
    for y in [-3.0, 5.0, 12.0] {
        assert!(Drag::point(q).step(&mut s, at(80.0, 20.0 + y)).ok);
        smooth(&s, l, e, p);
        smooth(&s, a, e, q);
    }
    // a tangent is nothing new, and what it takes the place of is gone
    assert!(s.add(K::Tangent(l, e)).unwrap_err().already);
    assert!(s.add(K::Curvature(e, l)).unwrap_err().already);
    s.remove(&[], &[first]);
    holds(s.add(K::Tangent(l, e)));
    let n = s.constraints().len();
    holds(s.add(K::Curvature(l, e)));
    assert_eq!(s.constraints().len(), n, "in the place of the tangent");
    smooth(&s, l, e, p);
}

#[test]
fn two_splines_in_every_direction() {
    let mut r = Rnd(77);
    for i in 0..60 {
        let mut s = Sketch::new();
        let p = s.add_point(at(0.0, 0.0)).unwrap();
        let row = |r: &mut Rnd, x: f64, back: bool| {
            let mut l: Vec<Place> = vec![p.into()];
            for k in 1..=3 { l.push([x * 20.0 * f64::from(k), r.between(-12.0, 12.0)].into()); }
            if back { l.reverse(); }
            l
        };
        let mut one = |s: &mut Sketch, x: f64, back: bool, pulled: bool| { let l = row(&mut r, x, back); (if pulled { s.spline_pulled(&l, 3, false) } else { s.spline(&l, false) }).unwrap().ents[0] };
        let a = one(&mut s, -1.0, i & 1 > 0, i & 2 > 0);
        let b = one(&mut s, 1.0, i & 4 > 0, i & 8 > 0);

        let was = s.piece(a).unwrap();
        holds(s.add(K::Curvature(a, b)));
        smooth(&s, a, b, p);
        let now = s.piece(a).unwrap();
        for k in 0..=20 { let t = f64::from(k) / 20.0; assert!(was.at(t).0.dist(now.at(t).0) < 1e-6, "{i}: the first one stays"); }
        assert_eq!(pt(&s, p), at(0.0, 0.0));
        // pulled about it holds on
        let others = s.used();
        for _ in 0..3 {
            let q = r.pick(&others).unwrap();
            let to = pt(&s, q) + r.place(6.0);
            if q != PointId::ORIGIN && Drag::point(q).step(&mut s, to).ok { smooth(&s, a, b, p); }
        }
    }
}

/// A part of an ellipse gives its bend, and so do a copy at a distance, a circle a curve ends on, and a conic.
#[test]
fn other_curves() {
    let mut s = Sketch::new();
    let e = s.ellipse_arc([0.0, 0.0], [30.0, 0.0], 14.0, [20.0, 9.0], [-10.0, 13.0]).unwrap().ents[0];
    let [p, q] = ends(&s, e);
    let c = s.spline(&[p.into(), [45.0, -10.0].into(), [60.0, 0.0].into()], false).unwrap().ents[0];
    let before = s.clone();
    holds(s.add(K::Curvature(e, c)));
    smooth(&s, e, c, p);
    near(moved(&before, &s), 0.0, 1e-7, "nothing moved");
    let d = s.conic(q, [-40.0, 20.0], [-50.0, -10.0], 0.4).unwrap().ents[0];
    holds(s.add(K::Curvature(e, d)));
    smooth(&s, e, d, q);
    // in the middle of a circle
    let o = s.circle([100.0, 0.0], 12.0).unwrap();
    let t = s.add_point(at(100.0, 12.0)).unwrap();
    holds(s.add(K::On(t, o)));
    let f = s.spline(&[t.into(), [80.0, 20.0].into(), [70.0, 40.0].into()], false).unwrap().ents[0];
    holds(s.add(K::Curvature(f, o)));
    smooth(&s, f, o, t);
}

#[test]
fn slopes() {
    let (mut r, mut checks) = (Rnd(99), 0);
    for _ in 0..40 {
        let mut s = Sketch::new();
        let p = s.add_point(r.place(20.0)).unwrap();
        let mut l = vec![];
        for pulled in [false, true] {
            let mut q: Vec<Place> = (0..5).map(|_| r.place(40.0).into()).collect();
            q[if r.next() < 0.5 { 0 } else { 4 }] = p.into();
            let e = (if pulled { s.spline_pulled(&q, 3, false) } else { s.spline(&q, false) }).unwrap().ents[0];
            if !pulled && r.next() < 0.7 { s.set_bend(e, p, true).unwrap(); }
            l.push(e);
        }
        l.push(s.line(p, r.place(40.0)).unwrap());
        l.push(s.arc(r.place(30.0), p, r.place(40.0)).unwrap());
        // on these it is held, not one of their own
        let whole = s.ellipse(r.place(10.0), r.place(40.0), 15.0).unwrap().ents[0];
        s.tie(K::On(p, whole)).unwrap();
        l.push(whole);
        let q: Vec<Place> = (0..4).map(|_| r.place(50.0).into()).collect();
        let long = s.spline(&q, false).unwrap().ents[0];
        if let Ok(m) = s.offset(&[long], r.between(-1.0, 1.0), None) { s.tie(K::On(p, m.ents[0])).unwrap(); l.push(m.ents[0]); }
        let n = s.constraints().len();
        for &a in &l { for &b in &l {
            if s.clone().tie(K::Curvature(a, b)).is_err() { continue; }
            let mut t = s.clone();
            t.tie(K::Curvature(a, b)).unwrap();
            let mut e = Equations::new(&t);
            for i in e.of(n) {
                for (v, slope) in e.look(i).1 {
                    let (x, h) = (*e.x(v), 1e-5);
                    let mut at = |d: f64| { *e.x(v) = x + d; e.look(i).0 };
                    let (one, two) = ((at(h) - at(-h)) / (2.0 * h), (at(2.0 * h) - at(-2.0 * h)) / (4.0 * h));
                    *e.x(v) = x;
                    e.look(i);
                    if !((one - two).abs() <= 1e-4 * (1.0 + one.abs())) { continue; }
                    assert!((one - slope).abs() < 2e-3 * (1.0 + slope.abs()), "{a} {b}, equation {i}, unknown {v}: {slope} but measured {one}\n{}", t.to_text());
                    checks += 1;
                }
            }
        } }
    }
    println!("{checks} slopes");
    assert!(checks > 5000);
}

#[test]
fn a_bend_by_hand() {
    let mut s = Sketch::new();
    let m = s.spline(&places(&[[0.0, 0.0], [20.0, 10.0], [45.0, 0.0]]), false).unwrap();
    let (e, was) = (m.ents[0], s.clone());
    let same = |s: &Sketch, w: &Sketch, tol: f64| { let (g, h) = (s.piece(e).unwrap(), w.piece(e).unwrap()); for k in 0..=20 { let p = g.at(f64::from(k) / 20.0).0; assert!(h.distance(p) < tol, "{p:?} is {} off", h.distance(p)); } };
    // it changes nothing, at both ends, and is kept
    let one = s.set_bend(e, m.pts[0], true).unwrap().unwrap();
    s.set_bend(e, m.pts[2], true).unwrap().unwrap();
    same(&s, &was, 1e-9);
    assert!(s.to_text().starts_with("sketch 4 "));
    assert_eq!(Sketch::from_text(&s.to_text()).unwrap(), s);
    let Some(Entity::Spline(c)) = s.entity(e) else { panic!() };
    let [_, h, b] = c.bends().next().unwrap();
    assert_eq!(s.set_bend(e, m.pts[0], true).unwrap(), Some(one), "a second time gives the same");
    // pulled it only bends there, the direction stays
    let way = s.piece(e).unwrap().at(0.0).1;
    let to = pt(&s, b) + at(0.0, 9.0);
    assert!(Drag::point(b).step(&mut s, to).ok);
    let g = s.piece(e).unwrap();
    assert!(g.at(0.0).1.cross(way).abs() < 1e-9 * way.norm2() && g.bend(0.0) > 0.0, "{}", g.bend(0.0));
    // the end takes all of it along
    let (d, f) = (pt(&s, h), pt(&s, b));
    let to = pt(&s, m.pts[0]) + at(-5.0, 3.0);
    assert!(Drag::point(m.pts[0]).step(&mut s, to).ok);
    near(pt(&s, h).dist(d + at(-5.0, 3.0)) + pt(&s, b).dist(f + at(-5.0, 3.0)), 0.0, 1e-6, "goes along");
    // more points and fewer: the ends stay as they are
    let k = s.piece(e).unwrap().bend(0.0);
    let q = s.insert_point(e, at(12.0, 9.0)).unwrap();
    near(s.piece(e).unwrap().bend(0.0) / k, 1.0, 0.5, "about as much");
    s.drop_point(e, q).unwrap();
    assert_eq!(Sketch::from_text(&s.to_text()).unwrap(), s);
    // the line of the bend taken away takes only that, the one of the direction both
    let mut t = s.clone();
    t.remove(&[one], &[]);
    let Some(Entity::Spline(c)) = t.entity(e) else { panic!() };
    assert_eq!((c.bends().count(), c.handles().count()), (1, 2));
    s.set_handle(e, m.pts[0], false).unwrap();
    let Some(Entity::Spline(c)) = s.entity(e) else { panic!() };
    assert_eq!((c.bends().count(), c.handles().count()), (1, 1));
    assert!(matches!(&c.recipe, Recipe::Through { n: 3, bend: [None, Some(4)], .. }), "{:?}", c.recipe);
    assert_eq!(Sketch::from_text(&s.to_text()).unwrap(), s);
    s.remove(&[e], &[]);
    assert!(s.entities().is_empty(), "nothing of it is left: {}", s.to_text());
}

#[test]
fn what_cannot_be() {
    const WHY: &str = "Pick two curves that meet at an end. One of them has to be a free curve, like a spline.";
    let mut s = Sketch::new();
    let l = s.line([0.0, 0.0], [20.0, 0.0]).unwrap();
    let p = ends(&s, l)[1];
    let a = s.arc([20.0, 10.0], p, [30.0, 10.0]).unwrap();
    let far = s.spline(&places(&[[50.0, 0.0], [60.0, 10.0], [70.0, 0.0]]), false).unwrap();
    let e = far.ents[0];
    refused(&mut s, K::Curvature(l, a), 0, WHY);
    refused(&mut s, K::Curvature(l, e), 0, WHY);
    refused(&mut s, K::Curvature(e, e), 0, WHY);
    assert!(s.set_bend(e, far.pts[1], true).is_err() && s.set_bend(l, p, true).is_err());
    // joined by a rule; once that goes, they only touch
    let k = holds(s.add(K::Together(p, far.pts[0])));
    let c = holds(s.add(K::Curvature(l, e)));
    smooth(&s, l, e, p);
    s.remove(&[], &[k]);
    assert!(matches!(s.constraint(c).unwrap().kind, K::Tangent(..)));
    assert!(s.solve().ok);
    // an ellipse is nowhere as straight as a line
    let o = s.ellipse_arc([100.0, 0.0], [130.0, 0.0], 14.0, [120.0, 9.0], [90.0, 13.0]).unwrap().ents[0];
    let m = s.line(ends(&s, o)[0], [150.0, 30.0]).unwrap();
    let before = s.clone();
    assert!(s.add(K::Curvature(m, o)).is_err());
    assert_eq!(s, before);
}

/// Cutting and copying keeps it where the joint is.
#[test]
fn changed_afterwards() {
    let mut s = Sketch::new();
    let l = s.line([0.0, 0.0], [20.0, 0.0]).unwrap();
    let p = ends(&s, l)[1];
    let m = s.spline(&[p.into(), [35.0, 12.0].into(), [60.0, 0.0].into()], false).unwrap();
    holds(s.add(K::Curvature(l, m.ents[0])));
    let count = |s: &Sketch| s.constraints().iter().filter(|c| matches!(c.kind, K::Curvature(..))).count();
    let wall = s.line([45.0, -20.0], [45.0, 40.0]).unwrap();
    let mut t = s.clone();
    t.trim(m.ents[0], at(58.0, 2.0)).unwrap();
    assert_eq!(count(&t), 1);
    smooth(&t, l, m.ents[0], p);
    let mut t = s.clone();
    t.mirror(&[l, m.ents[0]], wall).unwrap();
    assert_eq!(count(&t), 1);
    assert!(t.solve().ok);
    let list = s.regions();
    assert!(list.list.is_empty());
}

/// Whatever is done to rows of curves that bend equally: what is refused changes nothing, and what is left holds.
#[test]
fn anything_with_joints() {
    let (mut ok, mut no, mut kept) = ([0; 9], [0; 9], 0);
    for seed in 1..=120 {
        let mut r = Rnd(seed * 104_729);
        let mut s = Sketch::new();
        let mut p = s.add_point(r.place(5.0)).unwrap();
        let mut row: Vec<EntityId> = vec![];
        for i in 1..=4 {
            let o = at(25.0 * f64::from(i), 0.0);
            let q = s.add_point(o + r.place(8.0)).unwrap();
            let (a, b) = (pt(&s, p), pt(&s, q));
            let mid = |r: &mut Rnd, f: f64| Place::from(a + (b - a) * f + r.place(7.0));
            let mut l = vec![Place::from(p), mid(&mut r, 0.35), mid(&mut r, 0.7), q.into()];
            if r.next() < 0.5 { l.reverse(); }
            let e = match r.below(5) {
                0 => s.line(p, q).unwrap(),
                1 | 2 => s.spline(&l, false).unwrap().ents[0],
                3 => s.spline_pulled(&l, 3, false).unwrap().ents[0],
                _ => { let c = (a + b) / 2.0 + (b - a).perp() * r.between(0.5, 2.0); s.arc(c, p, q).unwrap() }
            };
            // whether it can be asked depends on what they are
            if let Some(&d) = row.last() { let _ = s.add(K::Curvature(d, e)); }
            row.push(e);
            p = q;
        }
        for _ in 0..12 {
            let all: Vec<EntityId> = s.entities().iter().map(|e| e.id).collect();
            let (Some(e), Some(f)) = (r.pick(&all), r.pick(&row)) else { break };
            let p = PointId::new(1 + r.below(s.points().len() - 1) as u32);
            let before = s.clone();
            let what = r.below(9);
            let done = match what {
                0 => s.add(K::Curvature(f, r.pick(&row).unwrap())).is_ok(),
                1 => s.trim(e, r.place(60.0)).is_ok(),
                2 => s.add(if r.next() < 0.5 { K::Fix(p) } else { K::On(p, f) }).is_ok(),
                3 => s.mirror(&[f], Y).is_ok(),
                4 | 5 => { let mut d = Drag::point(p); let o = pt(&s, p); let (a, b) = (o + r.place(9.0), o + r.place(9.0)); d.step(&mut s, a).ok && d.step(&mut s, b).ok }
                6 => s.set_bend(f, p, r.next() < 0.5).is_ok(),
                7 => { let o = s.piece(e).unwrap().at(r.next()).0; s.insert_point(e, o).is_ok() }
                _ => { let k: Vec<ConId> = s.constraints().iter().map(|c| c.id).collect(); if let Some(k) = r.pick(&k) { s.remove(&[], &[k]); } true }
            };
            if done { ok[what] += 1; } else { no[what] += 1; }
            if !done && !(4..6).contains(&what) { assert_eq!(s, before, "{seed}: refused, but it changed something"); }
            assert!(s.off() < 1e-4, "{seed}: off by {} after {what} {e} {f} {p}\n{}\n{}", s.off(), before.to_text(), s.to_text());
            assert_eq!(Sketch::from_text(&s.to_text()).unwrap(), s, "{seed}: as text");
            s.state();
        }
        kept += s.constraints().iter().filter(|c| matches!(c.kind, K::Curvature(..))).count();
    }
    println!("done {ok:?}, refused {no:?}, {kept} joints left");
    assert!(kept > 50);
}
