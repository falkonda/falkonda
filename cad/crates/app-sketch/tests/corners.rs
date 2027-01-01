//! Chamfers, lines that go on, two that meet, and lines cut in two.

mod common;
use common::*;

fn whole(s: &mut Sketch) { assert!(s.off() < 1e-7, "off by {}", s.off()); assert!(s.solve().ok); assert_eq!(&Sketch::from_text(&s.to_text()).unwrap(), s); }
fn area_of(s: &Sketch) -> f64 { s.regions().list.iter().map(|r| r.area).sum() }
fn hold(s: &mut Sketch, k: impl Into<Ask>) -> ConId { holds(s.add(k)) }

#[test]
fn chamfers_all_corners_with_one_number() {
    let mut s = Sketch::new();
    let r = s.rect([0.0, 0.0], [60.0, 40.0]).unwrap();
    let (w, h) = (hold(&mut s, K::Len(r.ents[0]).value(60.0)), hold(&mut s, K::Len(r.ents[1]).value(40.0)));
    let m = s.bevel(&r.pts, Bevel::even(5.0)).unwrap();
    whole(&mut s);
    near(area_of(&s), 2400.0 - 4.0 * 12.5, 1e-6, "area");
    assert_eq!(s.regions().list.len(), 1);
    // the sizes of the whole rectangle stay, and one number changes all four
    s.set(m.size.unwrap(), 8.0).unwrap();
    near(area_of(&s), 2400.0 - 4.0 * 32.0, 1e-6, "area");
    s.set(w, 80.0).unwrap();
    s.set(h, 50.0).unwrap();
    near(area_of(&s), 4000.0 - 4.0 * 32.0, 1e-6, "area");
    whole(&mut s);
    // no new freedom: the rectangle can only be moved about
    assert_eq!(s.state().free, 2);
    assert!(s.state().extra.is_empty(), "{:?}", s.state());
}

#[test]
fn chamfers_with_two_numbers_and_with_an_angle() {
    for flip in [false, true] {
        let mut s = Sketch::new();
        let r = s.rect([0.0, 0.0], [60.0, 40.0]).unwrap();
        s.bevel(&r.pts[..1], Bevel { far: 10.0, other: Other::Far(4.0), flip }).unwrap();
        whole(&mut s);
        near(area_of(&s), 2400.0 - 20.0, 1e-6, "area");
        // the level line is the older one
        let short = ends(&s, r.ents[0]).map(|p| pt(&s, p));
        near(short[0].dist(short[1]), if flip { 56.0 } else { 50.0 }, 1e-9, "level line");
        let mut s = Sketch::new();
        let r = s.rect([0.0, 0.0], [60.0, 40.0]).unwrap();
        hold(&mut s, K::Len(r.ents[0]).value(60.0));
        hold(&mut s, K::Len(r.ents[1]).value(40.0));
        let m = s.bevel(&[r.pts[1], r.pts[2]], Bevel { far: 10.0, other: Other::Turn(30.0), flip }).unwrap();
        whole(&mut s);
        near(area_of(&s), 2400.0 - 100.0 * 30f64.to_radians().tan(), 1e-6, "area");
        s.set(m.size.unwrap(), 12.0).unwrap();
        near(area_of(&s), 2400.0 - 144.0 * 30f64.to_radians().tan(), 1e-6, "area");
        let angle = s.constraints().iter().find(|c| matches!(c.kind, K::Angle(..))).unwrap().id;
        s.set(angle, 45.0).unwrap();
        near(area_of(&s), 2400.0 - 144.0, 1e-6, "area");
    }
}

#[test]
fn chamfers_beside_arcs_and_refuses_what_cannot_be() {
    let mut s = Sketch::new();
    let c = s.add_point(at(0.0, 0.0)).unwrap();
    let a = sweep(&mut s, c, 20.0, 0.0, std::f64::consts::PI);
    let [p, q] = ends(&s, a);
    s.line(q, p).unwrap();
    let m = s.bevel(&[p, q], Bevel::even(6.0)).unwrap();
    whole(&mut s);
    for k in [0, 3] { for e in 0..2 { near(pt(&s, m.pts[k + e]).dist(pt(&s, m.pts[k + 2])), 6.0, 1e-9, "distance"); } }
    s.set(m.size.unwrap(), 3.0).unwrap();
    whole(&mut s);

    let mut s = Sketch::new();
    let r = s.rect([0.0, 0.0], [60.0, 40.0]).unwrap();
    let before = s.clone();
    let e = s.bevel(&r.pts[..1], Bevel::even(50.0)).unwrap_err();
    assert_eq!((e.why.english(), e.most), ("There is room for a chamfer of up to 39.99 here.", Some(39.99)));
    for d in [0.0, -1.0, f64::NAN, f64::INFINITY] { assert!(s.bevel(&r.pts[..1], Bevel::even(d)).is_err()); }
    assert!(s.bevel(&r.pts[..1], Bevel { far: 5.0, other: Other::Turn(95.0), flip: false }).unwrap_err().why.contains("never reaches"));
    assert_eq!(s, before);
    let mut s = Sketch::new();
    let l = s.line([0.0, 0.0], [10.0, 0.0]).unwrap();
    s.line(ends(&s, l)[1], [20.0, 0.0]).unwrap();
    assert!(s.bevel(&ends(&s, l)[1..], Bevel::even(2.0)).unwrap_err().why.contains("smooth"));
    assert!(s.bevel(&ends(&s, l)[..1], Bevel::even(2.0)).is_err());
}

#[test]
fn a_line_goes_on_to_the_next_thing() {
    let mut s = Sketch::new();
    let l = s.line([0.0, 0.0], [10.0, 0.0]).unwrap();
    let (far, near_) = (s.line([40.0, -10.0], [40.0, 10.0]).unwrap(), s.circle([30.0, 0.0], 5.0).unwrap());
    hold(&mut s, K::Len(l).value(10.0));
    near(s.extend_preview(l, at(9.0, 0.0)).unwrap().last().unwrap().dist(at(25.0, 0.0)), 0.0, 1e-9, "preview");
    let r = s.extend(l, at(9.0, 0.0)).unwrap();
    assert_eq!(r.dropped.len(), 1);
    whole(&mut s);
    assert!(pt(&s, r.end).dist(at(25.0, 0.0)) < 1e-9);
    // once more: through the circle to its far side, then to the line
    let r = s.extend(l, at(24.0, 0.0)).unwrap();
    assert!(pt(&s, r.end).dist(at(35.0, 0.0)) < 1e-9);
    let r = s.extend(l, at(34.0, 0.0)).unwrap();
    assert!(pt(&s, r.end).dist(at(40.0, 0.0)) < 1e-9);
    assert!(s.constraints().iter().any(|c| c.kind == K::On(r.end, far)) && !s.constraints().iter().any(|c| c.kind.entities().any(|e| e == near_)));
    // it stays on it
    let p = ends(&s, far);
    s.move_point(p[0], at(50.0, -10.0)).unwrap();
    s.move_point(p[1], at(50.0, 10.0)).unwrap();
    assert!(s.solve().ok);
    whole(&mut s);
    assert_eq!(s.extend(l, at(1.0, 0.0)).unwrap_err().why, "There is nothing ahead of this end.");
}

#[test]
fn arcs_ellipses_and_splines_go_on() {
    let mut s = Sketch::new();
    let c = s.add_point(at(0.0, 0.0)).unwrap();
    let a = sweep(&mut s, c, 10.0, 0.2, 1.0);
    s.line([-20.0, 5.0], [0.0, 5.0]).unwrap();
    s.line([0.0, -5.0], [20.0, -5.0]).unwrap();
    let r = s.extend(a, at(5.0, 8.0)).unwrap();
    assert!(pt(&s, r.end).dist(at(-75f64.sqrt(), 5.0)) < 1e-9);
    let r = s.extend(a, at(10.0, 1.0)).unwrap();
    assert!(pt(&s, r.end).dist(at(75f64.sqrt(), -5.0)) < 1e-9);
    whole(&mut s);

    let mut s = Sketch::new();
    let e = s.ellipse_arc([0.0, 0.0], [20.0, 0.0], 10.0, [20.0, 0.0], [0.0, 10.0]).unwrap().ents[0];
    s.line([-10.0, -30.0], [-10.0, 30.0]).unwrap();
    let r = s.extend(e, at(0.0, 10.0)).unwrap();
    assert!(pt(&s, r.end).dist(at(-10.0, 75f64.sqrt())) < 1e-6);
    let r = s.extend(e, at(20.0, 0.0)).unwrap();
    assert!(pt(&s, r.end).dist(at(-10.0, -75f64.sqrt())) < 1e-6);
    whole(&mut s);

    // on a spline that is a parabola the way on is known: y = x² / 20
    for through in [false, true] {
        let mut s = Sketch::new();
        let l: Vec<Place> = [[0.0, 0.0], [5.0, 0.0], [10.0, 5.0]].map(Place::from).to_vec();
        let e = if through { s.spline(&l, false) } else { s.spline_pulled(&l, 2, false) }.unwrap().ents[0];
        s.line([14.0, -5.0], [14.0, 30.0]).unwrap();
        s.line([-6.0, -25.0], [-6.0, 30.0]).unwrap();
        let old = s.piece(e).unwrap();
        for p in [at(10.0, 5.0), at(0.0, 0.0)] {
            let r = s.extend(e, p).unwrap();
            let q = pt(&s, r.end);
            near(q.x, if p.x > 5.0 { 14.0 } else { -6.0 }, 1e-9, "x");
            if !through { near(q.y, q.x * q.x / 20.0, 1e-9, "on the parabola"); }
        }
        let new = s.piece(e).unwrap();
        for i in 0..=50 { assert!(new.distance(old.at(f64::from(i) / 50.0).0) < 1e-9, "the old part is as it was"); }
        whole(&mut s);
    }
    let mut s = Sketch::new();
    let c = s.circle([0.0, 0.0], 5.0).unwrap();
    assert!(s.extend(c, at(5.0, 0.0)).is_err() && s.extend(X, at(5.0, 0.0)).is_err());
}

#[test]
fn two_things_meet_in_a_corner() {
    // one is too short, the other too long
    let mut s = Sketch::new();
    let (l, m) = (s.line([0.0, 0.0], [10.0, 0.0]).unwrap(), s.line([20.0, -10.0], [20.0, 30.0]).unwrap());
    let shown = s.corner_preview((l, at(5.0, 0.0)), (m, at(20.0, 20.0))).unwrap();
    assert!(shown[0].last().unwrap().dist(at(20.0, 0.0)) < 1e-9 && shown[1][0].dist(at(20.0, 0.0)) < 1e-9);
    let r = s.corner((l, at(5.0, 0.0)), (m, at(20.0, 20.0))).unwrap();
    whole(&mut s);
    assert_eq!((ends(&s, l)[1], ends(&s, m)[0]), (r.end, r.end));
    assert!(pt(&s, r.end).dist(at(20.0, 0.0)) < 1e-9 && pt(&s, ends(&s, m)[1]).dist(at(20.0, 30.0)) < 1e-9);
    assert_eq!(s.corner((l, at(5.0, 0.0)), (m, at(20.0, 20.0))).unwrap_err().why, "These two meet here already.");
    // of two that cross, the picked arms stay
    for (p, q) in [(-5.0, -5.0), (-5.0, 5.0), (5.0, -5.0), (5.0, 5.0)] {
        let mut s = Sketch::new();
        let (l, m) = (s.line([-10.0, 0.0], [10.0, 0.0]).unwrap(), s.line([0.0, -10.0], [0.0, 10.0]).unwrap());
        s.corner((l, at(p, 0.0)), (m, at(0.0, q))).unwrap();
        for (e, w) in [(l, at(p * 2.0, 0.0)), (m, at(0.0, q * 2.0))] { assert!(ends(&s, e).iter().any(|&x| pt(&s, x).dist(w) < 1e-9)); near(s.piece(e).unwrap().length(), 10.0, 1e-9, "half is left"); }
        whole(&mut s);
    }
    // a line and an arc, and one that ends on the other
    let mut s = Sketch::new();
    let c = s.add_point(at(0.0, 0.0)).unwrap();
    let a = sweep(&mut s, c, 10.0, 0.5, 2.0);
    let l = s.line([20.0, 6.0], [15.0, 6.0]).unwrap();
    let r = s.corner((a, at(0.0, 10.0)), (l, at(16.0, 6.0))).unwrap();
    assert!(pt(&s, r.end).dist(at(8.0, 6.0)) < 1e-9);
    whole(&mut s);
    let mut s = Sketch::new();
    let l = s.line([0.0, 0.0], [30.0, 0.0]).unwrap();
    let m = s.line([20.0, 0.0], [20.0, 9.0]).unwrap();
    let p = ends(&s, m)[0];
    hold(&mut s, K::On(p, l));
    s.corner((l, at(5.0, 0.0)), (m, at(20.0, 5.0))).unwrap();
    assert_eq!(ends(&s, l)[1], ends(&s, m)[0]);
    assert!(s.state().extra.is_empty());
    whole(&mut s);
    let mut s = Sketch::new();
    let (l, m) = (s.line([0.0, 0.0], [30.0, 0.0]).unwrap(), s.line([0.0, 5.0], [30.0, 5.0]).unwrap());
    assert_eq!(s.corner((l, at(5.0, 0.0)), (m, at(20.0, 5.0))).unwrap_err().why, "These two never meet.");
}

#[test]
fn a_line_is_cut_in_two() {
    let mut s = Sketch::new();
    let r = s.rect([0.0, 0.0], [60.0, 40.0]).unwrap();
    let w = hold(&mut s, K::Len(r.ents[0]).value(60.0));
    hold(&mut s, K::Len(r.ents[1]).value(40.0));
    let free = s.state().free;
    let m = s.split(r.ents[0], at(20.0, 0.0)).unwrap();
    whole(&mut s);
    // the new point can slide along it, and that is all
    assert_eq!((m.ents.len(), s.state().free), (1, free + 1));
    assert!(s.state().extra.is_empty());
    s.set(w, 70.0).unwrap();
    near(area_of(&s), 2800.0, 1e-6, "area");
    near(pt(&s, m.pts[0]).y, pt(&s, r.pts[0]).y, 1e-9, "in one line");
    whole(&mut s);
    assert!(s.split(r.ents[1], pt(&s, r.pts[1])).unwrap_err().why.contains("ends here"));

    // where another line ends on it, that end is taken
    let mut s = Sketch::new();
    let (l, o) = (s.line([0.0, 0.0], [30.0, 0.0]).unwrap(), s.line([10.0, 0.0], [10.0, 9.0]).unwrap());
    let x = s.line([20.0, -5.0], [20.0, 9.0]).unwrap();
    let p = ends(&s, o)[0];
    hold(&mut s, K::On(p, l));
    let mut c = s.crossed_at(l);
    c.sort_by(|p, q| p.x.total_cmp(&q.x));
    c.dedup_by(|p, q| p.dist(*q) < 1e-9);
    assert_eq!(c, [at(10.0, 0.0), at(20.0, 0.0)]);
    let two = s.split(l, at(10.0, 0.0)).unwrap();
    assert!(two.pts.is_empty() && ends(&s, l)[1] == ends(&s, o)[0]);
    let q = s.split(two.ents[0], at(20.0, 0.0)).unwrap();
    assert!(s.constraints().iter().any(|c| c.kind == K::On(q.pts[0], x)) && s.state().extra.is_empty());
    whole(&mut s);
}

#[test]
fn round_and_free_things_are_cut_in_two() {
    let mut s = Sketch::new();
    let c = s.circle([5.0, 5.0], 10.0).unwrap();
    hold(&mut s, K::Dia(c).value(20.0));
    let m = s.split(c, at(15.5, 5.0)).unwrap();
    whole(&mut s);
    assert_eq!((m.pts.len(), m.ents.len(), s.regions().list.len()), (2, 1, 1));
    near(area_of(&s), std::f64::consts::PI * 100.0, 1e-6, "area");
    let a = s.split(c, at(5.0, 15.0)).unwrap();
    whole(&mut s);
    near(s.piece(c).unwrap().length(), s.piece(a.ents[0]).unwrap().length(), 1e-6, "halves");
    near(area_of(&s), std::f64::consts::PI * 100.0, 1e-6, "area");

    let shapes: [fn(&mut Sketch) -> EntityId; 5] = [
        |s| s.ellipse([0.0, 0.0], [20.0, 0.0], 10.0).unwrap().ents[0],
        |s| s.ellipse_arc([0.0, 0.0], [20.0, 0.0], 10.0, [20.0, 0.0], [0.0, -10.0]).unwrap().ents[0],
        |s| s.spline(&[[0.0, 0.0], [10.0, 8.0], [25.0, -3.0], [30.0, 10.0]].map(Place::from), false).unwrap().ents[0],
        |s| s.spline(&[[0.0, 0.0], [10.0, -8.0], [25.0, 3.0], [12.0, 20.0]].map(Place::from), true).unwrap().ents[0],
        |s| s.spline_pulled(&[[0.0, 0.0], [10.0, 8.0], [25.0, -3.0], [30.0, 10.0], [40.0, 0.0]].map(Place::from), 3, false).unwrap().ents[0],
    ];
    for (k, f) in shapes.into_iter().enumerate() {
        for i in 1..8 {
            let mut s = Sketch::new();
            let e = f(&mut s);
            let g = s.piece(e).unwrap();
            let x = g.at(f64::from(i) / 8.0).0;
            let m = s.split(e, x).unwrap();
            whole(&mut s);
            let parts = [s.piece(e).unwrap(), s.piece(m.ents[0]).unwrap()];
            near(parts[0].length() + parts[1].length(), g.length(), 1e-6, "as long as before");
            for i in 0..=40 { let p = g.at(f64::from(i) / 40.0).0; assert!(parts[0].distance(p).min(parts[1].distance(p)) < 1e-7, "shape {k}"); }
            assert!(s.state().extra.is_empty(), "shape {k}");
        }
    }
}

/// Many corners at any angle, between lines and arcs: a chamfer always is what it says, or says how much room there is.
#[test]
fn chamfers_on_random_corners() {
    let mut r = Rnd(77);
    let mut made = 0;
    for _ in 0..400 {
        let mut s = Sketch::new();
        let p = s.add_point(r.place(40.0)).unwrap();
        for _ in 0..2 {
            if r.next() < 0.5 { let q = s.add_point(r.place(40.0)).unwrap(); s.line(p, q).unwrap(); continue; }
            let c = s.add_point(r.place(40.0)).unwrap();
            let (o, x) = (pt(&s, c), pt(&s, p));
            let (w, l) = ((x - o).y.atan2((x - o).x) + r.between(0.5, 5.0), x.dist(o));
            s.arc(c, p, at(o.x + l * w.cos(), o.y + l * w.sin())).unwrap();
        }
        let d = r.between(0.5, 30.0);
        let k = r.between(5.0, 80.0);
        let how = Bevel { far: d, other: [Other::Same, Other::Far(d * 0.6), Other::Turn(k)][r.below(3)], flip: r.next() < 0.5 };
        let before = s.clone();
        match s.bevel(&[p], how) {
            Ok(m) => {
                made += 1;
                whole(&mut s);
                near(pt(&s, m.pts[0]).dist(pt(&before, p)), d, 1e-7, "first distance");
                assert!(s.state().extra.is_empty(), "{how:?}");
            }
            Err(e) => { assert_eq!(s, before); if let Some(m) = e.most { let mut s = before.clone(); assert!(m < d); s.bevel(&[p], Bevel { far: m, other: if let Other::Far(e) = how.other { Other::Far(e * m / d) } else { how.other }, ..how }).unwrap(); } }
        }
    }
    assert!(made > 150, "{made}");
}
