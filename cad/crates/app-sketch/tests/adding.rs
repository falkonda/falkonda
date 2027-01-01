//! Adding, changing and removing constraints, and what is said when that cannot be.

mod common;
use common::*;

const EPS: f64 = 1e-9;

#[test]
fn level_and_upright() {
    let mut s = Sketch::new();
    let l = s.line([1.0, 2.0], [30.0, 7.0]).unwrap();
    let [a, b] = ends(&s, l);
    let (level, upright) = (K::Level(Span::Line(l)), K::Upright(Span::Line(l)));
    holds(s.add(level));
    near(pt(&s, a).y, pt(&s, b).y, EPS, "level");
    assert!(refused(&mut s, level, 1, "This is already so, because of level.").already);
    refused(&mut s, upright, 1, "This does not fit with level. The line would shrink to nothing.");
    refused(&mut s, K::Square(l, X), 1, "This does not fit with level. The line would shrink to nothing.");
    assert!(refused(&mut s, K::Parallel(l, X), 1, "This is already so, because of level.").already);
    // a line that lies level turns upright and keeps its length
    let mut s = Sketch::new();
    let l = s.line([0.0, 0.0], [30.0, 0.0]).unwrap();
    let k = s.tie(K::Level(Span::Line(l))).unwrap();
    s.remove(&[], &[k]);
    holds(s.add(K::Upright(Span::Line(l))));
    let [a, b] = ends(&s, l);
    near(pt(&s, a).dist(pt(&s, b)), 30.0, EPS, "its length");
    near(pt(&s, a).x, pt(&s, b).x, EPS, "upright");
}

#[test]
fn a_size_that_is_known_already() {
    let mut s = Sketch::new();
    let (p, l) = quad(&mut s, at(10.0, 10.0), at(60.0, 40.0));
    let w = holds(s.add(K::Len(l[0]).value(50.0)));
    holds(s.add(K::Len(l[1]).value(30.0)));
    let d = K::Dist { p: p[0], q: p[2], along: None };
    let Ok(Added::Follows { id, value, by }) = s.add(d) else { panic!() };
    near(value, 50f64.hypot(30.0), EPS, "the diagonal");
    assert_eq!(by.len(), 4);
    let e = refused(&mut s, d.value(40.0), 4, "This is already 58.31, because of length 50, length 30, level and upright. Change one of them instead.");
    near(e.value.unwrap(), 50f64.hypot(30.0), EPS, "what it is");
    assert!(refused(&mut s, K::Square(l[0], l[1]), 2, "This is already so, because of level and upright.").already);
    // it follows
    s.set(w, 70.0).unwrap();
    near(s.constraint(id).unwrap().value, 70f64.hypot(30.0), EPS, "the diagonal follows");
    let before = s.clone();
    assert_eq!(s.set(id, 90.0).unwrap_err().why, "This is already 76.16, because of length 70, length 30, level and upright. Change one of them instead.");
    assert_eq!(s, before);
    // free again, it can lead
    s.remove(&[], &[w]);
    s.set(id, 90.0).unwrap();
    assert!(!s.constraint(id).unwrap().driven);
    near(s.measure(&d).unwrap(), 90.0, EPS, "it leads");
    assert_eq!(s.set(id, -5.0).unwrap_err().why, "A size has to be more than zero.");
}

/// Several sizes at once: each step alone would not fit, all together do.
#[test]
fn several_sizes_at_once() {
    let mut s = Sketch::new();
    let p = [(0.0, 0.0), (30.0, 0.0), (10.0, 20.0)].map(|(x, y)| s.add_point(at(x, y)).unwrap());
    let l = [0, 1, 2].map(|i| s.line(p[i], p[(i + 1) % 3]).unwrap());
    let sums = [(30.0, "a/2"), (28.0, "a - 2"), (22.0, "b")];
    let k = [0, 1, 2].map(|i| holds(s.add(K::Len(l[i]).sum(sums[i].0, sums[i].1))));
    let len = |s: &Sketch| l.map(|l| s.measure(&K::Len(l)).unwrap());
    let before = s.clone();
    assert!(s.clone().set(k[0], 300.0).is_err());
    let far = s.set_all(&[(k[0], 300.0), (k[1], 280.0), (k[2], 220.0)]).unwrap();
    for (l, v) in len(&s).into_iter().zip([300.0, 280.0, 220.0]) { near(l, v, 1e-7, "all three"); }
    near(far, moved(&s, &before), 1e-12, "how far it says it moved");
    assert_eq!(s.constraints().iter().map(|c| c.text.as_deref()).collect::<Vec<_>>(), [Some("a/2"), Some("a - 2"), Some("b")], "the sums stay");
    // what does not fit changes nothing and says who is in the way
    let before = s.clone();
    let e = s.set_all(&[(k[0], 900.0), (k[1], 100.0)]).unwrap_err();
    assert_eq!((e.why.english(), e.clash.len()), ("These do not fit together: length 900, length 220 and length 100. Change or remove one of them.", 3));
    assert_eq!(s.set_all(&[(k[0], 90.0), (k[1], f64::NAN)]).unwrap_err().why, "That is not a number.");
    assert_eq!(s.set_all(&[(k[0], 90.0), (k[1], 0.0)]).unwrap_err().why, "A size has to be more than zero.");
    assert_eq!(s, before);
    // one alone, none, and some that are not there or only follow
    s.set_all(&[(k[2], 250.0)]).unwrap();
    near(len(&s)[2], 250.0, 1e-7, "one alone");
    assert_eq!(s.constraint(k[2]).unwrap().text.as_deref(), Some("b"));
    s.let_follow(k[1]);
    let before = s.clone();
    assert_eq!(s.set_all(&[]), Ok(0.0));
    assert_eq!(s.set_all(&[(k[1], 5.0), (ConId::new(99), 5.0)]), Ok(0.0));
    assert_eq!(s, before);
}

/// A size that takes its number from another: a new number for it goes to that one, and both change.
#[test]
fn a_size_that_takes_its_number() {
    let mut s = Sketch::new();
    let l = [0.0, 20.0, 40.0].map(|y| s.line([0.0, y], [40.0, y]).unwrap());
    let k = s.tie(K::Len(l[0]).value(40.0)).unwrap();
    let f = s.tie(K::Len(l[1]).value(40.0).leader(k)).unwrap();
    assert!(s.tie(K::Len(l[2]).value(40.0).leader(f)).is_err(), "it has no number of its own to give");
    let len = |s: &Sketch| [l[0], l[1]].map(|l| s.measure(&K::Len(l)).unwrap());
    let both = |s: &Sketch, v: f64| for l in len(s) { near(l, v, 1e-9, "both"); };
    s.set(f, 55.0).unwrap();
    both(&s, 55.0);
    s.set(k, 30.0).unwrap();
    both(&s, 30.0);
    s.set_value(f, 35.0).unwrap();
    assert!(s.solve().ok);
    both(&s, 35.0);
    s.set_all(&[(k, 60.0), (f, 10.0)]).unwrap();
    both(&s, 60.0);
    assert!(s.constraints().iter().all(|c| c.value == 60.0));
    // both follow, and both hold again
    let free = s.state().free;
    assert!(s.let_follow(f) && s.constraints().iter().all(|c| c.driven));
    assert!(s.tie(K::Len(l[2]).value(40.0).leader(k)).is_err(), "it has no number of its own to give now");
    assert_eq!(s.state().free, free + 2);
    let e = ends(&s, l[1])[1];
    s.move_point(e, at(52.0, 20.0)).unwrap();
    assert!(s.solve().ok);
    let now = len(&s);
    assert!((now[0] - now[1]).abs() > 1.0, "each is free on its own: {now:?}");
    assert_eq!([0, 1].map(|i| s.constraints()[i].value), now, "and shows what it measures");
    assert_eq!(Sketch::from_text(&s.to_text()).unwrap(), s);
    s.set(k, 45.0).unwrap();
    both(&s, 45.0);
    assert!(s.constraints().iter().all(|c| !c.driven && c.value == 45.0) && s.state().free == free);
    assert_eq!(s.remove(&[], &[k]), [k, f], "without its leader it has no number");
}

#[test]
fn a_triangle_that_cannot_close() {
    let mut s = Sketch::new();
    let p = [(0.0, 0.0), (30.0, 0.0), (10.0, 20.0)].map(|(x, y)| s.add_point(at(x, y)).unwrap());
    let l = [0, 1, 2].map(|i| s.line(p[i], p[(i + 1) % 3]).unwrap());
    holds(s.add(K::Len(l[0]).value(20.0)));
    holds(s.add(K::Len(l[1]).value(30.0)));
    refused(&mut s, K::Len(l[2]).value(80.0), 2, "This is out of reach with length 20 and length 30.");
    holds(s.add(K::Len(l[2]).value(49.99))); // nearly flat
}

#[test]
fn a_minus_is_the_other_side() {
    let mut s = Sketch::new();
    let l = s.line([0.0, 0.0], [40.0, 0.0]).unwrap();
    let p = s.add_point(at(10.0, 5.0)).unwrap();
    s.dot(p).unwrap();
    for e in ends(&s, l) { s.tie(K::Fix(e)).unwrap(); }
    let g = holds(s.add(K::Gap(p, l).value(8.0)));
    near(pt(&s, p).y, 8.0, EPS, "above");
    s.set(g, -8.0).unwrap();
    near(pt(&s, p).y, -8.0, EPS, "a minus turns the side");
    s.set(g, 3.0).unwrap();
    near(pt(&s, p).y, -3.0, EPS, "and it stays there");
    // angles
    let mut s = Sketch::new();
    let a = s.line(PointId::ORIGIN, [40.0, 0.0]).unwrap();
    let b = s.line(PointId::ORIGIN, [30.0, 20.0]).unwrap();
    let q = ends(&s, b)[1];
    let way = |s: &Sketch| { let p = pt(s, q); p.y.atan2(p.x).to_degrees() };
    holds(s.add(K::Level(Span::Line(a))));
    let g = holds(s.add(K::Angle(a, b).value(60.0)));
    near(way(&s), 60.0, 1e-7, "60 degrees");
    s.set(g, 300.0).unwrap();
    near(way(&s), -60.0, 1e-7, "300 degrees");
    s.set(g, -170.0).unwrap();
    near(way(&s), 170.0, 1e-7, "a minus turns it once more");
}

#[test]
fn circles() {
    let mut s = Sketch::new();
    let (a, b) = (s.circle([0.0, 0.0], 10.0).unwrap(), s.circle([30.0, 0.0], 5.0).unwrap());
    holds(s.add(K::Tangent(a, b)));
    let r = |s: &Sketch, e| s.radius(e).unwrap();
    near(pt(&s, centre(&s, a)).dist(pt(&s, centre(&s, b))), r(&s, a) + r(&s, b), EPS, "touching");
    holds(s.add(K::Equal(a, b)));
    holds(s.add(K::Rad(a).value(7.0)));
    near(r(&s, b), 7.0, EPS, "both");
    refused(&mut s, K::Dia(b).value(20.0), 2, "This is already 14, because of radius 7 and equal sizes. Change one of them instead.");
    let Ok(Added::Follows { value, .. }) = s.add(K::Dia(b)) else { panic!() };
    near(value, 14.0, EPS, "the diameter is known");
}

#[test]
fn what_makes_no_sense() {
    let mut s = Sketch::new();
    let a = s.line([0.0, 0.0], [10.0, 1.0]).unwrap();
    let b = s.line([0.0, 5.0], [9.0, 9.0]).unwrap();
    let c = s.circle([3.0, 3.0], 2.0).unwrap();
    let (p, o) = (ends(&s, a)[0], centre(&s, c));
    for (ask, why) in [
        (Ask::from(K::Tangent(a, b)), "Two lines can only be in a row. Tangent needs a circle or an arc."),
        (K::Level(Span::Line(c)).into(), "Pick a line or two points."),
        (K::Level(Span::Points(p, p)).into(), "Pick a line or two points."),
        (K::Len(a).value(0.0), "A size has to be more than zero."),
        (K::Len(a).value(-3.0), "A size has to be more than zero."),
        (K::Len(a).value(f64::NAN), "That is not a number."),
        (K::Len(a).value(f64::INFINITY), "That is not a number."),
        (K::Len(a).value(2e6), "That is too far."),
        (K::On(o, c).into(), "The centre of a circle cannot lie on the circle."),
        (K::Middle(p, a).into(), "An end of a line cannot be its middle."),
        (K::Level(Span::Line(X)).into(), "The axes stay where they are."),
        (K::Parallel(X, Y).into(), "The axes stay where they are."),
        (K::Len(EntityId::new(77)).into(), "One of the things picked is not there any more."),
        (K::Together(p, p).into(), "Pick two different points."),
        (K::Together(p, PointId::new(77)).into(), "Pick two different points."),
        (K::Fix(PointId::new(77)).into(), "Pick a point."),
        (K::On(PointId::new(77), a).into(), "Pick a point and a line or a circle."),
        (K::Parallel(a, c).into(), "Pick two lines."),
        (K::Equal(a, c).into(), "Pick two lines, or two circles."),
        (K::Concentric(a, c).into(), "Pick two circles or arcs."),
        (K::Alike(p, o, c).into(), "Pick two points and the line between them."),
        (K::Len(X).into(), "Pick a line."),
        (K::Gap(p, c).into(), "Pick a point and a line, or two lines."),
        (K::Apart(a, c).into(), "Pick a point and a line, or two lines."),
        (K::Dia(a).into(), "Pick a circle or an arc."),
        (K::Angle(X, Y).into(), "Pick two lines."),
    ] { refused(&mut s, ask, 0, why); }
    // the same goes for drawing
    for (e, why) in [
        (s.line(p, p), "A line needs two different ends."),
        (s.line(p, [f64::NAN, 0.0]), "That is not a number."),
        (s.line(p, [f64::INFINITY, 0.0]), "That is not a number."),
        (s.line(p, [0.0, 1e7]), "That is too far."),
        (s.line(p, PointId::new(77)), "One of the things picked is not there any more."),
        (s.circle([0.0, 0.0], 0.0), "A size has to be more than zero."),
        (s.circle([0.0, 0.0], f64::NAN), "That is not a number."),
        (s.arc(p, p, [3.0, 3.0]), "The centre of a circle cannot lie on the circle."),
    ] { assert_eq!(e.unwrap_err().why, why); }
}

#[test]
fn removing_takes_what_needs_it() {
    let mut s = Sketch::new();
    let a = s.line([0.0, 0.0], [10.0, 1.0]).unwrap();
    let b = s.line([0.0, 5.0], [9.0, 9.0]).unwrap();
    s.circle([3.0, 3.0], 2.0).unwrap();
    holds(s.add(K::Parallel(a, b)));
    holds(s.add(K::Len(b).value(12.0)));
    holds(s.add(K::Apart(a, b).value(6.0)));
    assert_eq!(s.remove(&[b], &[]).len(), 3);
    assert_eq!((s.constraints().len(), s.entities().len(), s.points().len()), (0, 2, 6));
}

/// A held point stays where it is, also when what is new starts somewhere else.
#[test]
fn fixed_points_stay() {
    let mut s = Sketch::new();
    let (a, b) = (s.circle([0.0, 0.0], 10.0).unwrap(), s.circle([30.0, 0.0], 5.0).unwrap());
    let o = centre(&s, b);
    s.tie(K::Fix(o)).unwrap();
    holds(s.add(K::Concentric(a, b)));
    assert_eq!((pt(&s, o), pt(&s, centre(&s, a))), (at(30.0, 0.0), at(30.0, 0.0)));
    for k in [|l| K::Level(Span::Line(l)), |l| K::Upright(Span::Line(l)), |l| K::Parallel(X, l), |l| K::Square(Y, l)] {
        let mut s = Sketch::new();
        let l = s.line([5.0, 5.0], [40.0, 30.0]).unwrap();
        let p = ends(&s, l)[1];
        s.tie(K::Fix(p)).unwrap();
        holds(s.add(k(l)));
        assert!(pt(&s, p).dist(at(40.0, 30.0)) < EPS);
    }
}

/// An angle to an axis means the same corner whether it is measured or asked for.
#[test]
fn angles_to_an_axis() {
    let mut r = Rnd(5);
    for _ in 0..500 {
        let (a, w) = (r.place(200.0), r.between(0.0, 6.2));
        for axis in [X, Y] {
            for swap in [false, true] {
                let mut s = Sketch::new();
                let l = s.line([a.x, a.y], [a.x + 30.0 * w.cos(), a.y + 30.0 * w.sin()]).unwrap();
                let k = if swap { K::Angle(l, axis) } else { K::Angle(axis, l) };
                let v = s.measure(&k).unwrap();
                if !(1.0..179.0).contains(&v) { continue; }
                let before = s.clone();
                holds(s.add(k.value(v)));
                assert!(s.points().iter().zip(before.points()).all(|(p, q)| p.dist(*q) < 1e-6), "{v} at {a:?} towards {w}");
                // a little more turns it a little
                holds(s.clone().add(K::Len(l)));
                let id = s.constraints()[0].id;
                let moved = s.set(id, v + 0.5).unwrap();
                assert!(moved < 1.0, "{v} at {a:?} towards {w} moved by {moved}");
            }
        }
    }
}

/// Random asks: what is taken holds, what is refused changes nothing, and nobody is named who is not in the way.
#[test]
fn adding_at_random() {
    let mut r = Rnd(545578354);
    let (mut yes, mut no, mut known, mut small) = (0, 0, 0, 0);
    for _ in 0..60 {
        let n = 3 + r.below(6);
        let s = random_sketch(&mut r, n, 0.5);
        let keep: Vec<ConId> = s.constraints().iter().take(4).map(|c| c.id).collect();
        let mut s = only(&s, &keep);
        let ids: Vec<EntityId> = s.entities().iter().map(|e| e.id).collect();
        let pts = s.used();
        for _ in 0..9 {
            let kind = r.below(16);
            let [e, a, b] = [0; 3].map(|_| r.pick(&ids).unwrap());
            let [p, q] = [0; 2].map(|_| r.pick(&pts).unwrap());
            let k = match kind {
                0 => K::Level(Span::Line(e)), 1 => K::Upright(Span::Line(e)), 2 | 3 => K::Len(e), 4 => K::Dist { p, q, along: None }, 5 => K::Angle(a, b), 6 => K::Parallel(a, b), 7 => K::Square(a, b),
                8 => K::Equal(a, b), 9 => K::Tangent(a, b), 10 => K::Gap(p, e), 11 => K::Dia(e), 12 => K::On(p, e), 13 => K::Together(p, q), 14 => K::Middle(p, e), _ => K::Alike(p, q, e),
            };
            let mut ask = Ask::from(k);
            if k.is_size() {
                // the first version measured the chord of an arc here, and then refused it: that took random numbers too
                let chords: Vec<_> = k.entities().filter(|_| !matches!(k, K::Dia(_))).map(|e| s.entity(e).unwrap().ends()).collect();
                let chord = match chords[..] { [Some(ends)] => if matches!(k, K::Gap(p, _) if ends.contains(&p)) { 0.0 } else { 1.0 }, [Some([a, b]), Some([p, q])] if [a, b] != [p, q] && [a, b] != [q, p] => 1.0, _ => 0.0 };
                let now = s.measure(&k).unwrap_or(chord);
                if now.is_nan() || now <= 0.0 { continue; }
                ask = k.value(if r.next() < 0.3 { now } else { now * r.between(0.4, 1.8) });
            }
            let before = s.clone();
            match s.add(ask.clone()) {
                Ok(a) => {
                    yes += 1;
                    known += usize::from(matches!(a, Added::Follows { .. }));
                    assert!(s.off() < 1e-6, "after {ask:?} something is off by {}", s.off());
                }
                Err(e) => {
                    no += 1;
                    assert_eq!(s, before, "refused but changed");
                    if e.clash.is_empty() || e.clash.len() > 6 || e.already || e.why.contains("shrink") { continue; }
                    // without any one of them the new one fits, with all of them it does not
                    let ask = if e.why.contains("already") { Ask { value: None, ..ask.clone() } } else { ask.clone() };
                    let fits = |l: &[ConId]| matches!(only(&s, l).add(ask.clone()), Ok(Added::Holds { .. }));
                    small += 1;
                    assert!(!fits(&e.clash), "this is no quarrel: {ask:?}, {e:?}");
                    for d in &e.clash {
                        let rest: Vec<ConId> = e.clash.iter().copied().filter(|c| c != d).collect();
                        assert!(fits(&rest), "{d} is not needed: {ask:?}, {e:?}");
                    }
                }
            }
        }
    }
    println!("{yes} taken ({known} known already), {no} refused, {small} sets checked for being smallest");
    assert_eq!((yes, known, no, small), (222, 8, 260, 36));
}
