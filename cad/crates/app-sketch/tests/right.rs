//! What the first version of the solver got wrong. Each test says what it did, and holds this one to doing it right.

mod common;
use common::*;
use std::f64::consts::PI;

/// It took the centre of a circle for a place on the circle. Lines that begin there did not cut out a slice, and a cut left an arc
/// that ended at the centre.
#[test]
fn a_centre_is_not_on_the_circle() {
    let mut s = Sketch::new();
    let c = s.circle(PointId::ORIGIN, 10.0).unwrap();
    s.line(PointId::ORIGIN, [15.0, 0.0]).unwrap();
    s.line(PointId::ORIGIN, [0.0, 15.0]).unwrap();
    let r = s.regions();
    assert_eq!(r.list.len(), 2);
    near(r.list[0].area, 75.0 * PI, 1e-9, "the rest");
    near(r.list[1].area, 25.0 * PI, 1e-9, "the slice");
    assert_eq!(r.at(at(3.0, 3.0)), Some(1));
    let cut = s.trim(c, at(7.0, 7.0)).unwrap();
    let [a, b] = ends(&s, cut.ents[0]).map(|p| pt(&s, p));
    assert!(a.dist(at(0.0, 10.0)) < 1e-9 && b.dist(at(10.0, 0.0)) < 1e-9, "from {a:?} to {b:?}");
    let list = s.regions().list;
    assert_eq!(list.len(), 1);
    near(list[0].area, 75.0 * PI, 1e-9, "the slice is gone");
}

/// It only watched lines: a circle or an arc could shrink to nothing.
#[test]
fn nothing_shrinks_to_nothing() {
    let mut s = Sketch::new();
    let c = s.circle([0.0, 0.0], 10.0).unwrap();
    let p = s.dot([5.0, 5.0]).unwrap();
    let (o, p) = (centre(&s, c), s.entity(p).unwrap().points().next().unwrap());
    holds(s.add(K::Fix(p)));
    holds(s.add(K::On(p, c)));
    refused(&mut s, K::Together(p, o), 1, "This does not fit with a point on a circle. The circle would shrink to nothing.");
    let mut s = Sketch::new();
    let a = s.arc([0.0, 0.0], [10.0, 0.0], [0.0, 10.0]).unwrap();
    let (c, [p, _]) = (centre(&s, a), ends(&s, a));
    refused(&mut s, K::Together(c, p), 0, "The arc would shrink to nothing.");
}

/// Both ends of a slot about one centre: that only holds with its sides shrunk to nothing. On the way there the constraints hold well
/// enough long before. It took a side of 0.0002 mm for an answer, and from then on nothing could be dragged.
#[test]
fn as_good_as_gone_is_gone() {
    let mut s = Sketch::from_text("sketch 1 last 14
p1 -0.8056111819136975 -3.9071344234548198
p2 -30.786977899137675 -0.07675219036308155
p3 -42.70371605584537 -6.6703201579737295
p4 -32.670075820165145 3.3266228803965037
p5 -44.58681397687284 -3.2669450872141437
p6 -40.8206181348179 -10.073695228733314
p7 -28.9038799781102 -3.4801272611226675
p8 -62.49527599489005 12.288471574186469
p9 17.073500491620532 -36.10804217996089
e1 circle p1 14.734633773441722
e2 line p4 p5
e3 arc p3 p5 p6
e4 line p6 p7
e5 arc p2 p7 p4
e11 line p8 p9
k6 tangent e2 e3 side 1
k7 tangent e3 e4 side 1
k8 tangent e4 e5 side 1
k9 tangent e5 e2 side 1
k10 equal e3 e5
k12 dia e3 = 7.779208096572763
k13 alike p6 p4 e11
k14 fix p1
end
").unwrap();
    let before = s.clone();
    let e = s.add(K::Concentric(EntityId::new(3), EntityId::new(5))).unwrap_err();
    assert!(e.why.ends_with("The line would shrink to nothing."), "{e:?}");
    assert_eq!(s, before);
}

/// A point in the middle of an arc from the far side of the circle: it ended up over there, where no arc is.
#[test]
fn the_middle_of_an_arc_is_on_the_arc() {
    for sweep in [20.0, 90.0, 180.0, 200.0, 300.0, 355.0_f64] {
        for w in 0..24 {
            let mut s = Sketch::new();
            let on = |r: f64, w: f64| { let (y, x) = w.to_radians().sin_cos(); at(5.0 + r * x, 3.0 + r * y) };
            let e = s.arc([5.0, 3.0], on(10.0, 40.0), on(10.0, 40.0 + sweep)).unwrap();
            let p = s.add_point(on(8.0, 15.0 * f64::from(w) + 1.0)).unwrap();
            holds(s.add(K::Middle(p, e)));
            assert!(pt(&s, p).dist(s.piece(e).unwrap().at(0.5).0) < 1e-9, "sweep {sweep}, from {}: {:?}", 15 * w + 1, pt(&s, p));
            // and it stays there while an end is pulled
            let [_, b] = ends(&s, e);
            let (mut d, from) = (Drag::point(b), pt(&s, b));
            for i in 1..=30 {
                assert!(d.step(&mut s, from + at(f64::from(i), -0.7 * f64::from(i))).ok);
                assert!(pt(&s, p).dist(s.piece(e).unwrap().at(0.5).0) < 1e-6, "sweep {sweep}, frame {i}");
            }
        }
    }
}

/// When the ends of an arc lay on each other, nothing held the point in its middle any more. The solver liked to pull them together for
/// that. The middle of an arc that goes all the way round is across from its ends.
#[test]
fn the_middle_of_a_closed_arc() {
    let mut s = Sketch::new();
    let e = s.arc([0.0, 0.0], [10.0, 0.0], [8.0, -6.0]).unwrap();
    let p = s.add_point(at(-3.0, 9.0)).unwrap();
    holds(s.add(K::Middle(p, e)));
    let [a, b] = ends(&s, e);
    holds(s.add(K::Together(a, b)));
    let (o, a, p) = (pt(&s, centre(&s, e)), pt(&s, a), pt(&s, p));
    assert!(p.dist(o * 2.0 - a) < 1e-6, "{p:?} is not across from {a:?} about {o:?}");
}

/// Sizes of almost nothing were taken: what they made had no direction, and later on nothing fitted any more.
#[test]
fn almost_nothing_is_nothing() {
    let mut s = Sketch::new();
    let l = s.line([20.0, 10.0], [40.0, 20.0]).unwrap();
    let zero = "A size has to be more than zero.";
    for d in [5e-309, 1e-12, 9e-7] {
        assert_eq!(s.slot([0.0, 0.0], [10.0, 0.0], d).unwrap_err().why, zero);
        assert_eq!(s.circle([0.0, 0.0], d).unwrap_err().why, zero);
        for d in [d, -d] { assert_eq!(s.offset(&[l], d, None).unwrap_err().why, zero); }
        assert_eq!(s.add(K::Len(l).value(d)).unwrap_err().why, zero);
        assert_eq!(s.add(K::Gap(PointId::ORIGIN, l).value(-d)).unwrap_err().why, zero);
    }
    // a copy needs more than that: a distance that can be seen beside the size of the sketch
    assert_eq!(s.offset(&[l], 2e-6, None).unwrap_err().why, zero);
    s.offset(&[l], 0.001, None).unwrap();
}

/// Two rims a set distance apart: the younger one gives way. It did that until its radius was -71 mm, and called that solved. It cannot
/// shrink to less than nothing, so then the older one grows.
#[test]
fn only_one_gives_way() {
    for older_is_small in [false, true] {
        let mut s = Sketch::new();
        let mut round = |r: f64| s.circle([r, 0.0], r).unwrap();
        let (large, small) = if older_is_small { let b = round(14.5); (round(27.0), b) } else { let a = round(27.0); (a, round(14.5)) };
        let k = holds(s.add(K::Apart(large, small).value(12.5)));
        for (v, l, m) in [(20.0, if older_is_small { 34.5 } else { 27.0 }, if older_is_small { 14.5 } else { 7.0 }), (98.0, 112.5, 14.5)] {
            let mut t = s.clone();
            t.set(k, v).unwrap();
            near(t.radius(large).unwrap(), l, 1e-6, "the large one");
            near(t.radius(small).unwrap(), m, 1e-6, "the small one");
        }
        // with the large one held there is no way, and that is what is in the way
        let d = holds(s.add(K::Rad(large).value(27.0)));
        let e = s.set(k, 98.0).unwrap_err();
        assert_eq!((e.clash.as_slice(), e.why.english()), ([d].as_slice(), "This does not fit with radius 27. The circle would shrink to nothing."));
    }
}

/// Both ends of a level line, asked to be upright. On the shortest way they meet in the middle, so it said that the line would shrink
/// to nothing. But the line can turn.
#[test]
fn two_ends_turn_their_line() {
    for (from, to) in [(at(10.0, 20.0), at(50.0, 20.0)), (at(50.0, 20.0), at(10.0, 20.0)), (at(30.0, 0.0), at(30.0, 40.0))] {
        let mut s = Sketch::new();
        let l = s.line(from, to).unwrap();
        let [p, q] = ends(&s, l);
        let span = Span::Points(p, q);
        holds(s.add(if from.x == to.x { K::Level(span) } else { K::Upright(span) }));
        near(s.measure(&K::Len(l)).unwrap(), 40.0, 1e-9, "its length");
        assert!(pt(&s, p).lerp(pt(&s, q), 0.5).dist(from.lerp(to, 0.5)) < 1e-9, "it turns about its middle");
    }
}

/// An angle between two lines, where the number was put into one of the four corners. It looked at the place again whenever it tried
/// something, and often ended up with another corner.
#[test]
fn the_picked_corner_stays() {
    let mut r = Rnd(424242);
    let mut n = 0;
    for _ in 0..400 {
        let l = [0; 2].map(|_| [r.place(50.0), r.place(50.0)]);
        let (u, v) = (l[0][1] - l[0][0], l[1][1] - l[1][0]);
        let area = u.cross(v);
        if u.norm() < 5.0 || v.norm() < 5.0 || area.abs() < 0.1 * u.norm() * v.norm() { continue; }
        let o = l[0][0] + u * ((l[1][0] - l[0][0]).cross(v) / area);
        // the place seen from where they cross, in steps along both lines: the signs say which corner it is in
        let place = o + r.place(30.0);
        let steps = at((place - o).cross(v) / area, u.cross(place - o) / area);
        if steps.x.abs() < 1e-3 || steps.y.abs() < 1e-3 { continue; }
        let (i, j) = (steps.x.signum(), steps.y.signum());
        let mut s = Sketch::new();
        let e = l.map(|[a, b]| s.line(a, b).unwrap());
        let goal = r.between(10.0, 170.0);
        let id = holds(s.add(K::Angle(e[0], e[1]).value(goal).at(place)));
        let [u1, v1] = e.map(|e| { let [a, b] = ends(&s, e).map(|p| pt(&s, p)); b - a });
        let turn = (u1 * i).cross(v1 * j).atan2((u1 * i).dot(v1 * j)).to_degrees();
        near(turn, goal * (area * i * j).signum(), 1e-6, "the picked corner");
        near(s.measure(&K::Angle(e[0], e[1])).unwrap_or(0.0), s.constraint(id).unwrap().value, 180.0, "");
        n += 1;
    }
    assert!(n > 300, "only {n} tried");
}

/// It let a held point move, up to some mm, whenever a drag or a new constraint had to try something else.
#[test]
fn a_held_point_never_moves() {
    let mut r = Rnd(99);
    let (mut adds, mut frames) = (0, 0);
    for _ in 0..60 {
        let mut s = random_sketch(&mut r, 6, 0.6);
        let l: Vec<PointId> = s.used().into_iter().filter(|&p| p != PointId::ORIGIN).collect();
        let held: Vec<(PointId, Point2)> = (0..2).filter_map(|_| r.pick(&l)).map(|p| (p, pt(&s, p))).collect();
        for &(p, _) in &held { let _ = s.add(K::Fix(p)); }
        let all: Vec<EntityId> = s.entities().iter().map(|e| e.id).collect();
        for _ in 0..8 {
            let (a, b) = (r.pick(&all).unwrap(), r.pick(&all).unwrap());
            let k = r.pick(&[K::Parallel(a, b), K::Equal(a, b), K::Tangent(a, b), K::Concentric(a, b), K::Level(Span::Line(a)), K::Square(a, b)]).unwrap();
            adds += usize::from(matches!(s.add(k), Ok(Added::Holds { .. })));
        }
        for &(p, was) in &held { assert!(pt(&s, p).dist(was) < 1e-6, "{p} moved while something was added"); }
        let still: Vec<Point2> = held.iter().map(|h| pt(&s, h.0)).collect();
        let p = r.pick(&l).unwrap();
        let (mut d, from) = (Drag::point(p), pt(&s, p));
        for i in 1..=60 {
            let u = f64::from(i) / 10.0;
            assert!(d.step(&mut s, from + at(30.0 * u.sin(), 40.0 * (1.3 * u).sin())).ok);
            frames += 1;
        }
        for (&(p, _), was) in held.iter().zip(still) { assert!(pt(&s, p).dist(was) < 1e-6, "{p} was pulled away"); }
    }
    assert!(adds > 40 && frames == 3600, "{adds} added");
}

/// Pulling the rim of an arc whose ends are free may move its centre. It did that with the origin, too, and with points that are
/// taken over from somewhere else and never move.
#[test]
fn the_origin_stays() {
    let mut s = Sketch::new();
    let a = s.arc(PointId::ORIGIN, [20.0, 0.0], [0.0, 20.0]).unwrap();
    let c = s.add_point(at(50.0, 0.0)).unwrap();
    s.set_fixed(c, true);
    let b = s.arc(c, [70.0, 0.0], [50.0, 20.0]).unwrap();
    for (e, from) in [(a, at(0.0, 0.0)), (b, at(50.0, 0.0))] {
        let rim = at(200f64.sqrt(), 200f64.sqrt());
        let mut d = Drag::entity(e, from + rim);
        for i in 1..=20 {
            assert!(d.step(&mut s, from + rim * (1.0 + 0.03 * f64::from(i))).ok);
            assert_eq!([pt(&s, PointId::ORIGIN), pt(&s, c)], [at(0.0, 0.0), at(50.0, 0.0)], "frame {i}");
        }
        near(s.radius(e).unwrap(), 32.0, 0.05, "the rim is at the pointer");
    }
}

/// A drag that began with a frame at the very place where it took hold took an arc with a set radius for one that can bend. For the
/// rest of the drag its ends stayed behind.
#[test]
fn a_drag_may_begin_without_a_pull() {
    let mut s = Sketch::new();
    let a = s.arc([20.0, 10.0], [30.0, 10.0], [20.0, 20.0]).unwrap();
    holds(s.add(K::Rad(a).value(10.0)));
    let (from, before) = (s.piece(a).unwrap().at(0.5).0, s.clone());
    for first in [0.0, 1e-12, 1e-6] {
        let mut s = before.clone();
        let mut d = Drag::entity(a, from);
        assert!(d.step(&mut s, from + at(first, 0.0)).ok);
        for i in 1..=10 {
            let way = at(0.6, 0.8) * f64::from(i);
            assert!(d.step(&mut s, from + way).ok);
            for (p, q) in s.points().iter().zip(before.points()).skip(1) { assert!(p.dist(*q + way) < 1e-6, "{p:?} does not come along, first {first}"); }
        }
    }
}

/// An arc whose ends lie on each other has no clear direction. It gave up on the whole sketch for that, also on parts that have
/// nothing to do with it: both ends of a line moved by half, and nothing could be dragged well.
#[test]
fn one_odd_arc_stops_nobody_else() {
    let mut s = Sketch::new();
    let odd = s.arc([100.0, 100.0], [110.0, 100.0], [110.0, 100.0]).unwrap();
    let [a, b] = ends(&s, odd);
    s.tie(K::Together(a, b)).unwrap();
    let l = s.line([0.0, 0.0], [30.0, 0.0]).unwrap();
    let [p, q] = ends(&s, l);
    let k = holds(s.add(K::Len(l).value(50.0)));
    assert!(pt(&s, p).dist(at(0.0, 0.0)) < 1e-9 && pt(&s, q).dist(at(50.0, 0.0)) < 1e-9, "only one end moves");
    s.set(k, 40.0).unwrap();
    let mut d = Drag::point(q);
    for i in 1..=50 {
        let to = at(40.0 + f64::from(i), f64::from(i));
        assert!(d.step(&mut s, to).ok);
        assert!(pt(&s, q).dist(to) < 1e-3, "the pointer is {} away", pt(&s, q).dist(to));
        near(s.measure(&K::Len(l)).unwrap(), 40.0, 1e-7, "its length");
    }
}

/// The copies of two lines in a row were tied with a tangent. Between two lines it means a circle round the origin, so the
/// originals moved.
#[test]
fn a_copy_of_lines_in_a_row() {
    for d in [3.0, -3.0] {
        let mut s = Sketch::new();
        let p = [(20.0, 10.0), (40.0, 20.0), (60.0, 30.0), (60.0, 60.0)].map(|(x, y)| s.add_point(at(x, y)).unwrap());
        let l = [0, 1, 2].map(|i| s.line(p[i], p[i + 1]).unwrap());
        let (before, free) = (s.clone(), s.state().free);
        let o = s.offset(&l, d, None).unwrap();
        for p in p { assert!(pt(&s, p).dist(pt(&before, p)) < 1e-9, "{p} of the first ones moved"); }
        assert_eq!(s.state().free, free, "the copy is not held");
        let gap = |s: &Sketch, i: usize| s.measure(&K::Apart(l[i], o.ents[i])).unwrap();
        for i in 0..3 { near(gap(&s, i), 3.0, 1e-9, "its distance"); }
        s.set(o.size.unwrap(), 5.0).unwrap();
        for i in 0..3 { near(gap(&s, i), 5.0, 1e-7, "its new distance"); }
        for p in p { assert!(pt(&s, p).dist(pt(&before, p)) < 1e-6, "{p} of the first ones moved with the distance"); }
        // pull the corner in the middle: the copy goes along
        let mut e = Drag::point(p[1]);
        for i in 1..=30 { assert!(e.step(&mut s, at(40.0 - 0.3 * f64::from(i), 20.0 + 0.4 * f64::from(i))).ok); }
        for i in 0..3 { near(gap(&s, i), 5.0, 1e-6, "its distance after a drag"); }
    }
}

/// An arc that goes all the way round could not be copied at a distance.
#[test]
fn a_copy_of_a_full_arc() {
    let mut s = Sketch::new();
    let p = s.add_point(at(30.0, 20.0)).unwrap();
    let a = s.arc([20.0, 20.0], p, p).unwrap();
    for (d, r) in [(3.0, 13.0), (-3.0, 7.0)] {
        let mut t = s.clone();
        let o = t.offset(&[a], d, None).unwrap();
        near(t.radius(o.ents[0]).unwrap(), r, 1e-9, "its radius");
        near(t.radius(a).unwrap(), 10.0, 1e-9, "the first one");
        assert!(t.piece(o.ents[0]).unwrap().is_full());
        assert_eq!(t.state().free, s.state().free);
    }
}

/// 370 degrees came out as 10 degrees the other way round.
#[test]
fn full_turns_change_nothing() {
    let mut s = Sketch::new();
    let a = s.line(PointId::ORIGIN, [40.0, 0.0]).unwrap();
    let b = s.line(PointId::ORIGIN, [30.0, 20.0]).unwrap();
    let q = ends(&s, b)[1];
    holds(s.add(K::Level(Span::Line(a))));
    let k = holds(s.add(K::Angle(a, b).value(60.0)));
    let way = |s: &Sketch| { let p = pt(s, q); p.y.atan2(p.x).to_degrees() };
    for (v, w) in [(10.0, 10.0), (370.0, 10.0), (730.0, 10.0), (270.0, -90.0), (-90.0, 90.0), (-370.0, -10.0)] {
        s.set(k, v).unwrap();
        near(way(&s), w, 1e-7, &format!("{v} degrees"));
    }
}

/// Points on a circle or an axis were called points on lines.
#[test]
fn who_is_in_the_way() {
    let mut s = Sketch::new();
    let (c, d) = (s.circle([0.0, 0.0], 10.0).unwrap(), s.circle([50.0, 0.0], 5.0).unwrap());
    let p = [[10.0, 0.0], [45.0, 0.0]].map(|p| { let e = s.dot(p).unwrap(); s.entity(e).unwrap().points().next().unwrap() });
    for (k, v) in [(K::Rad(c), 10.0), (K::Rad(d), 5.0)] { holds(s.add(k.value(v))); }
    for k in [K::Fix(centre(&s, c)), K::Fix(centre(&s, d)), K::On(p[0], c), K::On(p[1], d)] { holds(s.add(k)); }
    refused(&mut s, K::Dist { p: p[0], q: p[1], along: None }.value(200.0), 6, "This is out of reach with the other sizes.");
    refused(&mut s, K::Together(p[0], p[1]), 6, "This does not fit with radius 10, radius 5, fixed points and points on circles.");
    let mut s = Sketch::new();
    let l = s.line([5.0, 0.0], [30.0, 0.0]).unwrap();
    let [a, b] = ends(&s, l);
    for p in [a, b] { holds(s.add(K::On(p, X))); }
    assert_eq!(s.add(K::Level(Span::Line(l))).unwrap_err().why, "This is already so, because of points on an axis.");
}

/// Copies of arcs that go on into each other about one centre: nothing held the new points where they meet.
#[test]
fn a_copy_of_a_circle_in_pieces() {
    let mut s = Sketch::new();
    let c = s.circle([50.0, 40.0], 20.0).unwrap();
    let l = s.line([20.0, 30.0], [80.0, 50.0]).unwrap();
    let m = s.line([45.0, 40.0], [55.0, 80.0]).unwrap();
    let arc = s.trim(c, at(70.0, 40.0)).unwrap().ents[0];
    s.remove(&[l, m], &[]);
    // the rest of the circle as a second arc between the same ends
    let ([a, b], o) = (ends(&s, arc), centre(&s, arc));
    let rest = s.arc(o, b, a).unwrap();
    let free = s.state().free;
    let copy = s.offset(&[arc, rest], 4.0, None).unwrap();
    assert_eq!(s.state().free, free, "the copy is not held");
    for e in copy.ents { near(s.radius(e).unwrap(), 24.0, 1e-9, "its radius"); }
    s.set(copy.size.unwrap(), 6.0).unwrap();
    near(s.radius(arc).unwrap(), 20.0, 1e-6, "the first one keeps its size");
    near(s.regions().list[0].area + s.regions().list[1].area, 26.0 * 26.0 * PI, 1e-3, "the whole");
}

/// A line without a length anywhere in the sketch, or an odd arc, let no drag and no way go on.
#[test]
fn odd_things_do_not_stop_the_ways() {
    let mut s = Sketch::new();
    let l = s.line([10.0, 10.0], [40.0, 10.0]).unwrap();
    holds(s.add(K::Len(l).value(30.0)));
    let way = |s: &Sketch| s.ways().into_iter().find(|w| w.ents.contains(&l)).unwrap();
    let went = |s: &Sketch| { let w = way(s); Follow::new(s, &w).to(5.0).1 };
    near(went(&s), 5.0, 1e-9, "a line alone");
    let a = s.add_point(at(80.0, 80.0)).unwrap();
    let b = s.add_point(at(80.0, 80.0)).unwrap();
    s.line(a, b).unwrap();
    near(went(&s), 5.0, 1e-9, "with a line without a length");
    s.arc([0.0, 90.0], [10.0, 90.0], [10.0, 90.0]).unwrap();
    near(went(&s), 5.0, 1e-9, "with an arc that ends where it begins");
    let q = ends(&s, l)[1];
    let mut d = Drag::point(q);
    for i in 1..=20 { assert!(d.step(&mut s, at(40.0, 10.0 + f64::from(i))).ok); }
    assert!(pt(&s, q).dist(at(40.0, 30.0)) < 1e-2);
}

/// The new end of something that was cut off, went on or was cut in two let go of the line it ends on, and stayed behind when that moved.
#[test]
fn a_new_end_stays_on_what_it_ends_on() {
    let forms: [fn(&mut Sketch) -> EntityId; 4] = [
        |s| s.line([0.0, 0.0], [30.0, 0.0]).unwrap(),
        |s| s.circle([10.0, 0.0], 15.0).unwrap(),
        |s| s.arc([15.0, -40.0], [30.0, 2.7200187], [0.0, 2.7200187]).unwrap(),
        |s| s.spline(&[[0.0, 0.0].into(), [10.0, 4.0].into(), [30.0, 0.0].into()], false).unwrap().ents[0],
    ];
    for (i, form) in forms.into_iter().enumerate() {
        for how in 0..3 {
            let mut s = Sketch::new();
            let id = form(&mut s);
            let far = if how == 2 { 34.0 } else { 20.0 };
            if how == 2 && i == 1 { continue; }
            let by = s.line([far, -20.0], [far, 20.0]).unwrap();
            let g = s.piece(id).unwrap();
            let there = g.foot(at(far, 5.0));
            match how {
                0 => { s.trim(id, at(25.0, 1.0)).unwrap(); }
                1 => { let x = s.crossed_at(id)[0]; s.split(id, x).unwrap(); }
                _ => { s.extend(id, there).unwrap(); }
            }
            let on = s.constraints().iter().filter(|c| matches!(c.kind, ConKind::On(_, e) if e == by)).count();
            assert_eq!(on, if i == 1 && how == 0 { 2 } else { 1 }, "form {i}, way {how}");
        }
    }
}
