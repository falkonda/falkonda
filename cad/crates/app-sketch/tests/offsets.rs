//! Copies of free curves at a distance: exact, and following whatever their originals do.

mod common;
use common::*;
use app_sketch::{Drag, Follow, Shift};

/// All of `copy` lies at the distance `d` from `of`, but for what is beside a corner of it.
#[track_caller]
fn beside(s: &Sketch, of: EntityId, copy: EntityId, d: f64) {
    let (g, h) = (s.piece(of).unwrap(), s.piece(copy).unwrap());
    for i in 0..=200 {
        let p = h.at(f64::from(i) / 200.0).0;
        near(g.distance(p), d, 2e-6, &format!("{i} of {copy}, at {p:?}"));
    }
}
fn wave(s: &mut Sketch) -> EntityId { s.spline(&[[0.0, 0.0].into(), [20.0, 15.0].into(), [45.0, -5.0].into(), [70.0, 10.0].into()], false).unwrap().ents[0] }
fn points(s: &Sketch, e: EntityId) -> Vec<PointId> { s.entity(e).unwrap().points().collect() }
fn value2(s: &Sketch, a: EntityId, b: EntityId) -> f64 { s.measure(&K::Apart(a, b)).unwrap() }
fn value(s: &Sketch, k: ConId) -> f64 { s.constraint(k).unwrap().value }

#[test]
fn an_open_curve_and_its_size() {
    let mut s = Sketch::new();
    let w = wave(&mut s);
    for (d, to) in [(4.0, None), (-4.0, None), (3.0, Some(at(20.0, -30.0)))] {
        let mut s = s.clone();
        let before = s.state().free;
        let o = s.offset(&[w], d, to).unwrap();
        assert_eq!((o.ents.len(), o.pts.len(), o.help.len()), (1, 2, 0));
        let (g, h) = (s.piece(w).unwrap(), s.piece(o.ents[0]).unwrap());
        assert_eq!(g.left_of(h.at(0.4).0) > 0.0, d > 0.0 && to.is_none());
        beside(&s, w, o.ents[0], d.abs());
        // straight beside the ends
        for t in [0.0, 1.0] { let ((p, u), (q, v)) = (g.at(t), h.at(t)); near((q - p).dot(u), 0.0, 1e-9, "level"); near(u.dot(v), 1.0, 1e-9, "same way"); near(p.dist(q), d.abs(), 1e-9, "end"); }
        assert_eq!(s.state().free, before, "the copy hangs on its size alone");
        assert!(s.state().clash.is_none());
        // the size drives it
        s.set(o.size.unwrap(), 2.5).unwrap();
        beside(&s, w, o.ents[0], 2.5);
        // and the original
        let p = ends(&s, w)[1];
        let mut g = Drag::point(p);
        for i in 1..=10 { assert!(g.step(&mut s, at(70.0 + f64::from(i), 10.0 - 2.0 * f64::from(i))).ok); }
        beside(&s, w, o.ents[0], 2.5);
        assert!(s.solve().moved < 1e-9);
        back(&s);
    }
}

/// Written and read it is the same, and so is what is made of it.
#[track_caller]
fn back(s: &Sketch) {
    let t = Sketch::from_text(&s.to_text()).unwrap();
    assert_eq!(&t, s);
}

#[test]
fn closed_curves() {
    for (i, make) in [
        (|s: &mut Sketch| s.ellipse([5.0, 5.0], [35.0, 15.0], 18.0).unwrap().ents[0]) as fn(&mut Sketch) -> EntityId,
        |s| s.spline(&[[0.0, 0.0].into(), [40.0, -5.0].into(), [50.0, 30.0].into(), [10.0, 40.0].into()], true).unwrap().ents[0],
        |s| s.spline_pulled(&[[0.0, 0.0].into(), [10.0, 40.0].into(), [50.0, 40.0].into(), [60.0, -10.0].into(), [20.0, -20.0].into()], 3, true).unwrap().ents[0],
    ].into_iter().enumerate() {
        let mut s = Sketch::new();
        let e = make(&mut s);
        let (g, free) = (s.piece(e).unwrap(), s.state().free);
        let a = s.regions().list[0].area;
        for d in [3.0, -3.0] {
            let mut s = s.clone();
            let o = s.offset(&[e], d, None).unwrap();
            assert_eq!((s.state().free, o.pts.len()), (free, 0), "{i}");
            beside(&s, e, o.ents[0], 3.0);
            // Steiner: the area grows by the way round and a circle
            let b = s.piece(o.ents[0]).map(|g| app_sketch::area(std::iter::once(&g)).abs()).unwrap() / if (app_sketch::area(std::iter::once(&g)).abs() - a).abs() < 1e-6 { 1.0 } else { 2.0 };
            near(b, a + d * g.length() + std::f64::consts::PI * 9.0, 1e-4, "area");
            assert_eq!(s.regions().list.len(), 2, "a ring");
            s.set(o.size.unwrap(), 1.0).unwrap();
            beside(&s, e, o.ents[0], 1.0);
            back(&s);
        }
    }
}

#[test]
fn too_tight() {
    let mut s = Sketch::new();
    let e = s.ellipse([0.0, 0.0], [40.0, 0.0], 10.0).unwrap().ents[0];
    // its tightest place has the radius b²/a = 2.5
    assert_eq!(s.offset(&[e], -2.6, None).unwrap_err().why, "A curve is too tight for this distance.");
    let o = s.offset(&[e], -2.4, None).unwrap();
    let was = s.clone();
    let no = s.set(o.size.unwrap(), 2.6).unwrap_err();
    assert!(no.why.contains("A curve is too tight for this distance."), "{}", no.why.english());
    assert_eq!(s, was);
    s.set(o.size.unwrap(), 2.0).unwrap();
    beside(&s, e, o.ents[0], 2.0);
    // a waist: both sides would run through each other long before it is too tight anywhere
    let mut s = Sketch::new();
    let l = [[0.0, 0.0], [30.0, 12.0], [60.0, 0.0], [80.0, 20.0], [60.0, 40.0], [30.0, 28.0], [0.0, 40.0], [-20.0, 20.0]].map(Into::into);
    let e = s.spline(&l, true).unwrap().ents[0];
    s.clone().offset(&[e], -7.0, None).unwrap();
    assert_eq!(s.offset(&[e], -8.5, None).unwrap_err().why, "The copy would cross itself at this distance.");
}

/// A row of a line, an arc and curves, smooth in some places and sharp in others.
#[test]
fn rows_with_corners() {
    let mut s = Sketch::new();
    // a curve with a line under it: two sharp corners
    let c = s.spline(&[[0.0, 0.0].into(), [15.0, 20.0].into(), [35.0, 18.0].into(), [50.0, 0.0].into()], false).unwrap().ents[0];
    let [a, b] = ends(&s, c);
    let l = s.line(a, b).unwrap();
    let free = s.state().free;
    // inwards both are cut where they meet
    let mut t = s.clone();
    let o = t.offset(&[c, l], -2.0, None).unwrap();
    assert_eq!((o.ents.len(), o.pts.len(), t.state().free), (2, 2, free));
    beside(&t, c, o.ents[0], 2.0);
    beside(&t, l, o.ents[1], 2.0);
    assert_eq!(t.regions().list.len(), 2);
    t.set(o.size.unwrap(), 3.0).unwrap();
    beside(&t, c, o.ents[0], 3.0);
    beside(&t, l, o.ents[1], 3.0);
    back(&t);
    // outwards the curve ends where its original does, and lines lead on to the corner
    let mut t = s.clone();
    let o = t.offset(&[c, l], 2.0, None).unwrap();
    assert_eq!((o.ents.len(), t.state().free), (4, free));
    beside(&t, c, o.ents[0], 2.0);
    assert_eq!(t.regions().list.len(), 2);
    t.set(o.size.unwrap(), 3.0).unwrap();
    beside(&t, c, o.ents[0], 3.0);
    let mut g = Drag::point(b);
    for i in 1..=10 { assert!(g.step(&mut t, at(50.0 + f64::from(i), f64::from(i))).ok); }
    beside(&t, c, o.ents[0], 3.0);
    assert_eq!(t.regions().list.len(), 2);
    back(&t);
}

#[test]
fn rows_that_run_on_smoothly() {
    let mut s = Sketch::new();
    let l = s.line([-30.0, 0.0], [0.0, 0.0]).unwrap();
    let p = ends(&s, l)[1];
    let c = s.spline(&[p.into(), [20.0, 6.0].into(), [40.0, -4.0].into()], false).unwrap().ents[0];
    holds(s.add(K::Tangent(l, c)));
    let q = ends(&s, c)[1];
    let e = s.spline(&[q.into(), [60.0, -12.0].into(), [80.0, 0.0].into()], false).unwrap().ents[0];
    holds(s.add(K::Tangent(c, e)));
    let free = s.state().free;
    for d in [3.0, -3.0] {
        let mut s = s.clone();
        let o = s.offset(&[l, c, e], d, None).unwrap();
        assert_eq!((o.ents.len(), o.pts.len(), s.state().free), (3, 4, free));
        for (a, b) in [l, c, e].into_iter().zip(&o.ents) { beside(&s, a, *b, 3.0); }
        s.set(o.size.unwrap(), 5.0).unwrap();
        for (a, b) in [l, c, e].into_iter().zip(&o.ents) { beside(&s, a, *b, 5.0); }
        let mut g = Drag::point(q);
        for i in 1..=10 { g.step(&mut s, at(40.0, -4.0 + f64::from(i))); }
        for (a, b) in [l, c, e].into_iter().zip(&o.ents) { beside(&s, a, *b, 5.0); }
    }
}

/// A copy of a copy runs beside the first curve, and both sizes hold.
#[test]
fn a_copy_of_a_copy() {
    let mut s = Sketch::new();
    let w = wave(&mut s);
    let free = s.state().free;
    let one = s.offset(&[w], 2.0, None).unwrap();
    let two = s.offset(&one.ents, 3.0, None).unwrap();
    beside(&s, w, two.ents[0], 5.0);
    s.set(one.size.unwrap(), 1.0).unwrap();
    beside(&s, w, two.ents[0], 4.0);
    beside(&s, one.ents[0], two.ents[0], 3.0);
    assert_eq!(s.state().free, free);
}

/// Cut, made longer again, split and rounded: it stays on its base.
#[test]
fn cut_and_rounded() {
    let mut s = Sketch::new();
    let w = wave(&mut s);
    let o = s.offset(&[w], 4.0, None).unwrap();
    let x = s.line([30.0, -30.0], [30.0, 40.0]).unwrap();
    let free = s.state().free;
    let mut t = s.clone();
    let cut = t.trim(o.ents[0], at(60.0, 8.0)).unwrap();
    assert_eq!(cut.ents, [o.ents[0]]);
    beside(&t, w, o.ents[0], 4.0);
    assert_eq!(t.state().free, free);
    let end = ends(&t, o.ents[0])[1];
    near(pt(&t, end).x, 30.0, 1e-7, "on the line");
    t.set(o.size.unwrap(), 2.0).unwrap();
    near(pt(&t, end).x, 30.0, 1e-7, "still on the line");
    beside(&t, w, o.ents[0], 2.0);
    // on to a line further out
    let y = t.line([50.0, -30.0], [50.0, 40.0]).unwrap();
    let e = t.extend(o.ents[0], at(29.0, 10.0)).unwrap();
    near(pt(&t, e.end).x, 50.0, 1e-7, "reaches the next line");
    beside(&t, w, o.ents[0], 2.0);
    // a round in the corner
    let mut r = t.clone();
    r.corner((o.ents[0], at(20.0, 15.0)), (y, at(50.0, -20.0))).unwrap();
    let f = r.fillet(&[ends(&r, o.ents[0])[1]], 3.0).unwrap();
    beside(&r, w, o.ents[0], 2.0);
    let (g, h) = (r.piece(o.ents[0]).unwrap(), r.piece(f.ents[0]).unwrap());
    assert!([0.0, 1.0].into_iter().any(|t| h.at(t).0.dist(g.at(1.0).0) < 1e-9 && h.at(t).1.dot(g.at(1.0).1).abs() > 1.0 - 1e-9));
    back(&r);
    // split
    let made = t.split(o.ents[0], at(20.0, 17.0)).unwrap();
    for e in [o.ents[0], made.ents[0]] { beside(&t, w, e, 2.0); }
    t.set(o.size.unwrap(), 3.0).unwrap();
    for e in [o.ents[0], made.ents[0]] { beside(&t, w, e, 3.0); }
    let _ = x;
}

/// The original gets another shape or other ends.
#[test]
fn the_original_changes() {
    let mut s = Sketch::new();
    let w = wave(&mut s);
    let o = s.offset(&[w], 3.0, None).unwrap();
    let inner = points(&s, w)[1];
    let mut t = s.clone();
    t.set_handle(w, inner, true).unwrap();
    t.solve();
    beside(&t, w, o.ents[0], 3.0);
    t.insert_point(w, t.piece(w).unwrap().at(0.7).0).unwrap();
    t.solve();
    beside(&t, w, o.ents[0], 3.0);
    t.drop_point(w, inner).unwrap();
    t.solve();
    beside(&t, w, o.ents[0], 3.0);
    // cut in the middle: the copy goes on beside what is left of it
    let mut t = s.clone();
    let x = t.line([30.0, -10.0], [30.0, 40.0]).unwrap();
    t.trim(w, at(60.0, 5.0)).unwrap();
    beside(&t, w, o.ents[0], 3.0);
    let (g, h) = (t.piece(w).unwrap(), t.piece(o.ents[0]).unwrap());
    near(g.at(1.0).0.dist(h.at(1.0).0), 3.0, 1e-9, "level with the new end");
    t.remove(&[x], &[]);
    // without it the copy stays as it is, and its distance is loose
    let was = t.piece(o.ents[0]).unwrap();
    t.remove(&[w], &[]);
    assert!(t.solve().ok);
    for k in 0..=10 { assert!(was.at(f64::from(k) / 10.0).0.dist(t.piece(o.ents[0]).unwrap().at(f64::from(k) / 10.0).0) < 1e-9); }
    back(&t);
    // a circle round a closed one that is opened
    let mut t = Sketch::new();
    let e = t.ellipse([0.0, 0.0], [30.0, 0.0], 20.0).unwrap().ents[0];
    let o = t.offset(&[e], 4.0, None).unwrap();
    t.line([0.0, 0.0], [32.0, 0.0]).unwrap();
    t.line([0.0, 0.0], [0.0, 22.0]).unwrap();
    t.trim(e, at(21.0, 14.0)).unwrap();
    beside(&t, e, o.ents[0], 4.0);
    assert!(t.entity(o.ents[0]).unwrap().ends().is_some());
}

#[test]
fn moved_mirrored_and_copied() {
    let mut s = Sketch::new();
    let w = wave(&mut s);
    let o = s.offset(&[w], 3.0, None).unwrap();
    for (m, k) in [(Shift::by(100.0, 5.0), 1.0), (Shift { turn: 30.0, ..Shift::default() }, 1.0), (Shift { size: 2.0, ..Shift::default() }, 2.0)] {
        // both, only the first with its copy behind it, and a copy of both
        for (ids, copy) in [(vec![w, o.ents[0]], false), (vec![w], false), (vec![w, o.ents[0]], true)] {
            let mut t = s.clone();
            let r = t.shift(&ids, &m, copy).unwrap();
            let to = |e| r.all.iter().find(|a| a.0 == e).unwrap().1;
            beside(&t, to(w), to(o.ents[0]), 3.0 * k);
            near(t.piece(w).unwrap().at(0.0).0.dist(at(0.0, 0.0)) , if copy { 0.0 } else { m.at(at(0.0, 0.0)).dist(at(0.0, 0.0)) }, 1e-6, "where it went");
            back(&t);
        }
        // the copy alone stands for itself then
        let mut t = s.clone();
        t.shift(&o.ents, &m, false).unwrap();
        let (g, h) = (s.piece(o.ents[0]).unwrap(), t.piece(o.ents[0]).unwrap());
        assert!(m.at(g.at(0.5).0).dist(h.at(0.5).0) < 1e-6);
    }
    let axis = s.line([0.0, -40.0], [80.0, -30.0]).unwrap();
    for ids in [vec![w, o.ents[0]], vec![o.ents[0]]] {
        let mut t = s.clone();
        let m = t.mirror(&ids, axis).unwrap();
        if let [a, b] = m.ents[..] { beside(&t, a, b, 3.0); }
        t.set(o.size.unwrap(), 5.0).unwrap();
        beside(&t, w, o.ents[0], 5.0);
        if let [a, b] = m.ents[..] { beside(&t, a, b, 5.0); }
        let (g, h) = (t.piece(o.ents[0]).unwrap(), t.piece(*m.ents.last().unwrap()).unwrap());
        near(g.length(), h.length(), 1e-6, "as long");
        back(&t);
    }
}

/// Pulled, its distance follows the pointer while nothing sets it. What touches it goes on touching it.
#[test]
fn pulled_and_touched() {
    let mut s = Sketch::new();
    let w = wave(&mut s);
    let o = s.offset(&[w], 3.0, None).unwrap();
    let e = o.ents[0];
    let c = s.circle([30.0, 30.0], 5.0).unwrap();
    holds(s.add(K::Tangent(e, c)));
    let l = s.line([0.0, 60.0], [70.0, 50.0]).unwrap();
    holds(s.add(K::Tangent(l, e)));
    let d = s.dot([50.0, 0.0]).unwrap();
    let p = s.entity(d).unwrap().points().next().unwrap();
    holds(s.add(K::On(p, e)));
    s.set(o.size.unwrap(), 4.0).unwrap();
    let test = |s: &Sketch, d: f64| {
        let (g, h) = (s.piece(w).unwrap(), s.piece(e).unwrap());
        beside(s, w, e, d);
        near(g.left_of(pt(s, p)), d, 1e-7, "the point");
        let (r, m) = (s.radius(c).unwrap(), pt(s, centre(s, c)));
        near(h.distance(m), r, 1e-6, "the circle");
        let k = s.piece(l).unwrap();
        near((0..=2000).map(|i| k.left_of(h.at(f64::from(i) / 2000.0).0).abs()).fold(f64::INFINITY, f64::min), 0.0, 1e-3, "the line");
    };
    test(&s, 4.0);
    s.remove(&[], &[o.size.unwrap()]);
    let from = s.piece(e).unwrap().at(0.5).0;
    let mut g = Drag::entity(e, from);
    let u = s.piece(w).unwrap().at(s.piece(w).unwrap().nearest(from)).1.perp();
    for i in 1..=10 { assert!(g.step(&mut s, from + u * (0.2 * f64::from(i))).ok); }
    let d = value2(&s, w, e);
    near(d, 6.0, 1e-3, "at the pointer");
    test(&s, d);
}

/// The ways it can still move lead along what holds it.
#[test]
fn ways_of_a_loose_copy() {
    let mut s = Sketch::new();
    let w = wave(&mut s);
    let o = s.offset(&[w], 3.0, None).unwrap();
    for p in points(&s, w) { s.set_fixed(p, true); }
    assert_eq!(s.state().free, 0);
    s.remove(&[], &[o.size.unwrap()]);
    assert_eq!(s.state().free, 1);
    let ways = s.ways();
    assert_eq!(ways.len(), 1, "{ways:?}");
    let mut f = Follow::new(&s, &ways[0]);
    for x in [1.0, -1.0] { let t = f.to(x).0.clone(); assert!(t.off() < 1e-6); let d = t.measure(&K::Apart(w, o.ents[0])).unwrap(); assert!((d - 3.0).abs() > 0.1, "{d}"); beside(&t, w, o.ents[0], d); }
    let mut t = s.clone();
    let k = holds(t.add(K::Apart(w, o.ents[0])));
    near(value(&t, k), 3.0, 1e-9, "read off");
}

/// Slopes against differences, for every rule that can speak about a copy.
#[test]
fn everything_about_ellipses() {
    // a part of one, drawn clockwise and not: both ends stay level, and a cut one is on the copy
    for left in [true, false] {
        let mut s = Sketch::new();
        let e = s.ellipse_arc([0.0, 0.0], [40.0, 0.0], 20.0, [30.0, 10.0], [-30.0, 10.0]).unwrap().ents[0];
        let e = if left { e } else { let m = s.mirror(&[e], X).unwrap().ents[0]; s.remove(&[e], &[]); m };
        let free = s.state().free;
        for d in [3.0, -3.0] {
            let mut t = s.clone();
            let o = t.offset(&[e], d, None).unwrap();
            assert_eq!(t.state().free, free);
            beside(&t, e, o.ents[0], 3.0);
            let a = ends(&t, e)[0];
            let mut g = Drag::point(a);
            for i in 1..=10 { let to = pt(&t, a) + kern_math::Vec2::new(0.3, -0.5 * f64::from(i % 3)); assert!(g.step(&mut t, to).ok); }
            beside(&t, e, o.ents[0], 3.0);
            back(&t);
        }
        // closed by a line, with both kinds of corner
        let [a, b] = ends(&s, e);
        let l = s.line(a, b).unwrap();
        for d in [3.0, -3.0] {
            let mut t = s.clone();
            let o = t.offset(&[e, l], d, None).unwrap();
            assert_eq!(t.state().free, free);
            assert_eq!(t.regions().list.len(), 2);
            t.set(o.size.unwrap(), 4.0).unwrap();
            assert_eq!(t.regions().list.len(), 2);
        }
    }
}
/// Whatever is done to them, copies stay exactly beside their originals, and nothing falls over.
#[test]
fn anything_at_all() {
    let (mut made, mut done) = (0, [0; 9]);
    for seed in 1..=400 {
        let mut r = Rnd(seed * 7919);
        let mut s = Sketch::new();
        let n = 3 + r.below(4);
        let way = r.below(5);
        let l: Vec<Place> = (0..n).map(|i| {
            let w = i as f64 / n as f64 * std::f64::consts::TAU;
            if way == 1 { at((30.0 + r.between(0.0, 15.0)) * w.cos(), (30.0 + r.between(0.0, 15.0)) * w.sin()) } else { at(25.0 * i as f64, r.between(-12.0, 12.0)) }.into()
        }).collect();
        let mut row = match way {
            0 | 1 => s.spline(&l, way == 1).unwrap().ents,
            2 => s.spline_pulled(&l, 2.min(n - 1), false).unwrap().ents,
            3 => s.ellipse([0.0, 0.0], r.place(60.0), r.between(15.0, 40.0)).map(|m| m.ents).unwrap_or_default(),
            _ => s.ellipse_arc([0.0, 0.0], [r.between(30.0, 60.0), 0.0], r.between(15.0, 40.0), r.place(40.0), r.place(40.0)).map(|m| m.ents).unwrap_or_default(),
        };
        if row.is_empty() { continue; }
        if r.next() < 0.5 && let Some([a, b]) = s.entity(row[0]).unwrap().ends() { row.push(s.line(if r.next() < 0.5 { a } else { b }, r.place(60.0)).unwrap()); }
        let d = r.between(0.5, 6.0) * if r.next() < 0.5 { 1.0 } else { -1.0 };
        let Ok(o) = s.offset(&row, d, None) else { continue };
        made += 1;
        assert!(s.solve().ok, "{seed}: {}", s.to_text());
        for _ in 0..6 {
            let e = r.pick(&o.ents).unwrap();
            let k = r.below(9);
            let p = r.place(70.0);
            let ok = match k {
                0 => s.trim(e, p).is_ok(),
                1 => s.split(e, p).is_ok(),
                2 => s.set(o.size.unwrap(), r.between(0.5, 6.0)).is_ok(),
                3 => { let q = r.pick(&s.used()).unwrap(); let mut g = Drag::point(q); let a = pt(&s, q); (1..=5).all(|i| g.step(&mut s, a.lerp(p, 0.04 * f64::from(i))).ok) }
                4 => { let a = s.piece(e).map_or(p, |g| g.at(0.4).0); let mut g = Drag::entity(e, a); (1..=5).all(|i| g.step(&mut s, a.lerp(p, 0.04 * f64::from(i))).ok) }
                5 => { s.line(p, r.place(70.0)).unwrap(); true }
                6 => { let p = r.pick(&s.used()).unwrap(); s.fillet(&[p], r.between(0.5, 4.0)).is_ok() }
                7 => s.extend(e, p).is_ok(),
                _ => s.trim(row[0], p).is_ok(),
            };
            done[k] += usize::from(ok);
            back(&s);
            if !s.solve().ok { continue; }
            for x in s.entities() {
                let Some(b) = x.what.beside() else { continue };
                let (g, h) = (s.piece(x.id).unwrap(), Sketch::piece(&s, b.of.filter(|&o| s.entity(o).is_some()).unwrap_or(x.id)).unwrap());
                if b.of.is_none_or(|o| s.entity(o).is_none()) || b.base.recipe == Recipe::Ellipse && !h.is_full() { continue; }
                for i in 0..=20 {
                    let q = g.at(f64::from(i) / 20.0).0;
                    // where the original was cut away its copy is measured from what it was
                    let t = h.nearest(q);
                    if !h.is_full() && !(1e-9..1.0 - 1e-9).contains(&t) { continue; }
                    let off = h.distance(q);
                    // on the inside of a waist another part can be nearer
                    assert!(off < b.r.abs() + 1e-5, "{seed} after {k}: {off} instead of {} at {q:?}\n{}", b.r, s.to_text());
                }
            }
        }
    }
    assert!(made > 150 && done.iter().all(|&d| d > 5), "{made} {done:?}");
}

/// A closed curve through points, drawn from any of them, gets its copy to both sides.
#[test]
fn a_closed_curve_through_points() {
    let ring = [Point2::new(-20.0, 0.0), Point2::new(0.0, -15.0), Point2::new(25.0, 0.0), Point2::new(0.0, 15.0)];
    for turn in 0..4 { for d in [2.0, -2.0, 0.5, 6.0] { for back in [false, true] {
        let mut s = Sketch::new();
        let mut p = ring; p.rotate_left(turn); if back { p.reverse(); }
        let l = s.spline(&p.map(Into::into), true).unwrap_or_else(|e| panic!("{}", e.why.english()));
        let id = l.ents[0];
        if let Err(e) = s.offset(&[id], d, None) { panic!("{turn} {d} {back}: {}", e.why.english()); }
    } } }
}

/// The same ring with points as a hand puts them, a hair beside round places.
#[test]
fn a_closed_curve_a_hair_beside() {
    let s = Sketch::from_text("sketch 2 last 5\np1 -19.99999792668271 0\np2 0 -14.999998617788476\np3 25.000001622596148 0\np4 0 14.999998137019222\ne5 through 4 closed p1 p2 p3 p4\nend\n").unwrap();
    let id = s.entities()[0].id;
    for d in [3.0, 2.0, 10.0, 5.0, -2.0] { let mut t = s.clone(); t.offset(&[id], d, None).unwrap_or_else(|e| panic!("{d}: {}", e.why.english())); }
    // and a thousand others
    let mut n = 1u64;
    let mut hair = || { n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (n >> 33) as f64 / 2f64.powi(31) - 0.5 };
    for k in 0..1000 {
        let far = 10f64.powi(-(k % 12));
        let l = [[-20.0, 0.0], [0.0, -15.0], [25.0, 0.0], [0.0, 15.0]].map(|[x, y]| Point2::new(x + far * hair(), y + far * hair()).into());
        let mut t = Sketch::new();
        let id = t.spline(&l, true).unwrap().ents[0];
        let d = [3.0, 1.0, -2.0, 7.0][k as usize % 4];
        t.offset(&[id], d, None).unwrap_or_else(|e| panic!("{k} {d}: {:?} {}", e.why, t.to_text()));
    }
}

/// Just before a copy would get a point, all of its places are still at their distance.
#[test]
fn nearly_too_tight() {
    let mut s = Sketch::new();
    let e = s.ellipse([0.0, 0.0], [25.0, 0.0], 14.0).unwrap().ents[0];
    let tight = 14.0 * 14.0 / 25.0;
    for d in [7.8, 7.83, tight - 1e-4] {
        let mut t = s.clone();
        t.offset(&[e], -d, None).unwrap_or_else(|e| panic!("{d}: {}", e.why.english()));
        let c = t.entities().iter().find(|e| e.what.beside().is_some()).unwrap().id;
        let (a, g) = (t.piece(e).unwrap(), t.piece(c).unwrap());
        for i in 0..=400 { let p = g.at(f64::from(i) / 400.0).0; assert!((a.distance(p) - d).abs() < 1e-6, "{d}: {} at {p:?}", a.distance(p)); }
    }
    assert!(s.offset(&[e], -tight - 1e-4, None).is_err());
}
