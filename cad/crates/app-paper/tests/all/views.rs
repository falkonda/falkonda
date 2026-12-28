//! Views of small solids against what is worked out by hand.
use crate::common::*;
use app_paper::*;
use kern_math::Vec2;
use std::f64::consts::{PI, TAU};

fn see(b: &Body, l: &Look) -> std::sync::Arc<Flat> {
    let s = Solids::new(std::slice::from_ref(b));
    assert!(s.faults().is_empty(), "{:?}", s.faults());
    s.view(l, How::default())
}
fn of(f: &Flat, k: Kind) -> Vec<&Trace> { f.lines.iter().filter(|i| i.kind == k).map(|i| &i.trace).collect() }
#[track_caller]
fn has_line(l: &[&Trace], a: (f64, f64), b: (f64, f64)) {
    let (a, b) = (v2(a.0, a.1), v2(b.0, b.1));
    assert!(l.iter().any(|t| matches!(t, Trace::Line { a: p, b: q } if (p.dist(a) < 1e-9 && q.dist(b) < 1e-9) || (p.dist(b) < 1e-9 && q.dist(a) < 1e-9))), "no line from {a:?} to {b:?} in {l:#?}");
}
#[track_caller]
fn has_circle(l: &[&Trace], c: (f64, f64), r: f64) { assert!(l.iter().any(|t| matches!(t, Trace::Arc { c: p, r: q, .. } if p.dist(v2(c.0, c.1)) < 1e-9 && (q - r).abs() < 1e-9) && t.is_closed()), "no circle {r} at {c:?} in {l:#?}"); }

#[test]
fn a_block_is_a_box() {
    let b = block(30.0, 20.0, 10.0);
    for (l, w, h) in [(Look::FRONT, (0.0, 30.0), (0.0, 10.0)), (Look::ABOVE, (0.0, 30.0), (0.0, 20.0)), (Look::RIGHT, (0.0, 20.0), (0.0, 10.0)), (Look::LEFT, (-20.0, 0.0), (0.0, 10.0)), (Look::BACK, (-30.0, 0.0), (0.0, 10.0)), (Look::BELOW, (0.0, 30.0), (-20.0, 0.0))] {
        let f = see(&b, &l);
        assert_eq!(f.lines.len(), 4, "{l:?}: {:#?}", f.lines);
        let v = of(&f, Kind::Visible);
        has_line(&v, (w.0, h.0), (w.1, h.0));
        has_line(&v, (w.0, h.1), (w.1, h.1));
        has_line(&v, (w.0, h.0), (w.0, h.1));
        has_line(&v, (w.1, h.0), (w.1, h.1));
    }
    // seen from a corner: nine edges in sight and three behind
    let f = see(&b, &Look::iso());
    assert_eq!((of(&f, Kind::Visible).len(), of(&f, Kind::Hidden).len()), (9, 3));
}

#[test]
fn a_hole_is_a_circle_from_above_and_two_hidden_lines_from_the_front() {
    let b = pull(&rounded(0.0, 0.0, 40.0, 30.0, 0.0), 10.0, &[hole(15.0, 12.0, 4.0, 10.0)], TAU / 48.0);
    let f = see(&b, &Look::ABOVE);
    assert_eq!(f.lines.len(), 5, "{:#?}", f.lines);
    has_circle(&of(&f, Kind::Visible), (15.0, 12.0), 4.0);
    let f = see(&b, &Look::FRONT);
    assert_eq!(f.lines.len(), 6, "{:#?}", f.lines);
    let h = of(&f, Kind::Hidden);
    has_line(&h, (11.0, 0.0), (11.0, 10.0));
    has_line(&h, (19.0, 0.0), (19.0, 10.0));
}

#[test]
fn at_an_angle_a_circle_is_an_exact_ellipse() {
    let b = pull(&rounded(0.0, 0.0, 40.0, 30.0, 0.0), 10.0, &[hole(15.0, 12.0, 4.0, 10.0)], TAU / 48.0);
    let l = Look::new(v3(0.0, -1.0, 1.0), kern_math::Vec3::Z).unwrap();
    let f = see(&b, &l);
    // the rim is in sight all around; of the lower one a crescent shows through the hole, and the rest is behind the block
    let s = 0.5f64.sqrt();
    let rim: Vec<_> = f.lines.iter().filter(|i| matches!(&i.trace, Trace::Ellipse { c, .. } if c.dist(l.at(v3(15.0, 12.0, 10.0))) < 1e-9)).collect();
    assert!(rim.len() == 1 && rim[0].kind == Kind::Visible && rim[0].trace.is_closed(), "{rim:#?}");
    assert!(matches!(&rim[0].trace, Trace::Ellipse { p, q, .. } if (p.norm() - 4.0).abs() < 1e-9 && (q.norm() - 4.0 * s).abs() < 1e-9));
    let low: Vec<_> = f.lines.iter().filter(|i| matches!(&i.trace, Trace::Ellipse { c, .. } if c.dist(l.at(v3(15.0, 12.0, 0.0))) < 1e-9)).collect();
    // both ellipses are 10 s apart upwards and cross where a circle of 4 is cut by a line 5 from its middle: not at all
    assert!(low.iter().all(|i| i.kind == Kind::Hidden), "{low:#?}");
    // a wider hole lets some of it through
    let b = pull(&rounded(0.0, 0.0, 40.0, 30.0, 0.0), 10.0, &[hole(15.0, 15.0, 8.0, 10.0)], TAU / 48.0);
    let f = see(&b, &l);
    let low: Vec<_> = f.lines.iter().filter(|i| matches!(&i.trace, Trace::Ellipse { c, .. } if c.dist(l.at(v3(15.0, 15.0, 0.0))) < 1e-9)).collect();
    let seen: Vec<_> = low.iter().filter(|i| i.kind == Kind::Visible).collect();
    assert!(seen.len() == 1 && low.len() == 2, "{low:#?}");
    // it is cut off where both rims meet on the paper: 5 mm from the middle along Y
    let Trace::Ellipse { sweep, .. } = seen[0].trace else { panic!() };
    near(sweep.abs(), 2.0 * (5.0f64 / 8.0).acos(), 1e-9, "the crescent");
}

#[test]
fn a_cylinder_from_the_side_is_a_box_and_a_ball_a_circle() {
    let f = see(&rod(6.0, 25.0), &Look::FRONT);
    assert_eq!(f.lines.len(), 4, "{:#?}", f.lines);
    let v = of(&f, Kind::Visible);
    for x in [-6.0, 6.0] { has_line(&v, (x, 0.0), (x, 25.0)); }
    for z in [0.0, 25.0] { has_line(&v, (-6.0, z), (6.0, z)); }
    for l in [Look::FRONT, Look::iso(), Look::new(v3(0.2, 0.3, -0.9), kern_math::Vec3::X).unwrap()] {
        let f = see(&ball(10.0), &l);
        assert_eq!(f.lines.len(), 1, "{:#?}", f.lines);
        has_circle(&of(&f, Kind::Visible), (0.0, 0.0), 10.0);
    }
}

#[test]
fn a_cone_shows_two_lines_to_its_tip_or_none() {
    let b = cone(10.0, 24.0);
    let f = see(&b, &Look::FRONT);
    assert_eq!(f.lines.len(), 3, "{:#?}", f.lines);
    has_line(&of(&f, Kind::Visible), (10.0, 0.0), (0.0, 24.0));
    has_line(&of(&f, Kind::Visible), (-10.0, 0.0), (0.0, 24.0));
    let f = see(&b, &Look::ABOVE);
    assert_eq!(f.lines.len(), 1, "{:#?}", f.lines);
    has_circle(&of(&f, Kind::Visible), (0.0, 0.0), 10.0);
    // half from above: the lines touch the ellipse of the foot
    let l = Look::new(v3(0.0, -2.0, 1.0), kern_math::Vec3::Z).unwrap();
    let f = see(&b, &l);
    let lines: Vec<_> = of(&f, Kind::Visible).into_iter().filter(|t| matches!(t, Trace::Line { .. })).collect();
    assert_eq!(lines.len(), 2, "{:#?}", f.lines);
    let foot: Vec<_> = f.lines.iter().filter(|i| matches!(i.trace, Trace::Ellipse { .. })).collect();
    assert_eq!(foot.len(), 2);
    let tip = l.at(v3(0.0, 0.0, 24.0));
    for t in lines { let [a, b] = t.ends(); let e = if a.dist(tip) < 1e-9 { b } else { assert!(b.dist(tip) < 1e-9); a }; assert!(foot.iter().any(|i| i.trace.ends().iter().any(|p| p.dist(e) < 1e-7)), "{e:?} {foot:#?}"); }
}

#[test]
fn a_ring_from_above_is_two_circles() {
    let f = see(&ring(20.0, 5.0), &Look::ABOVE);
    assert_eq!(f.lines.len(), 2, "{:#?}", f.lines);
    has_circle(&of(&f, Kind::Visible), (0.0, 0.0), 25.0);
    has_circle(&of(&f, Kind::Visible), (0.0, 0.0), 15.0);
    // from the side: a long box with round ends, and behind it the two inner halves of the ends
    let f = see(&ring(20.0, 5.0), &Look::FRONT);
    let v = of(&f, Kind::Visible);
    has_line(&v, (-20.0, 5.0), (20.0, 5.0));
    has_line(&v, (-20.0, -5.0), (20.0, -5.0));
    let ends: Vec<_> = v.iter().filter(|t| matches!(t, Trace::Arc { r, sweep, .. } if (r - 5.0).abs() < 1e-9 && (sweep.abs() - PI).abs() < 1e-6)).collect();
    assert_eq!((v.len(), ends.len()), (4, 2), "{:#?}", f.lines);
    assert_eq!(of(&f, Kind::Hidden).len(), 2, "{:#?}", f.lines);
}

#[test]
fn smooth_edges_are_thin_unless_they_are_the_outline() {
    // a box with rounded corners
    let b = pull(&rounded(0.0, 0.0, 40.0, 30.0, 5.0), 10.0, &[], TAU / 48.0);
    let f = see(&b, &Look::ABOVE);
    assert_eq!((of(&f, Kind::Visible).len(), f.lines.len()), (8, 8), "{:#?}", f.lines);
    let f = see(&b, &Look::FRONT);
    let t = of(&f, Kind::Thin);
    has_line(&t, (5.0, 0.0), (5.0, 10.0));
    has_line(&t, (35.0, 0.0), (35.0, 10.0));
    let v = of(&f, Kind::Visible);
    has_line(&v, (0.0, 0.0), (0.0, 10.0));
    has_line(&v, (40.0, 0.0), (40.0, 10.0));
    assert_eq!((t.len(), v.len(), f.lines.len()), (2, 4, 6), "{:#?}", f.lines);
}

#[test]
fn a_shaft_shows_every_shoulder() {
    let f = see(&shaft(), &Look::FRONT);
    let v = of(&f, Kind::Visible);
    for (r, z) in [(9.0, 0.0), (10.0, 1.0), (15.0, 30.0), (15.0, 55.0), (15.0, 58.0), (15.0, 70.0), (8.0, 100.0)] { has_line(&v, (-r, z), (r, z)); }
    for (r, a, b) in [(10.0, 1.0, 30.0), (15.0, 30.0, 55.0), (12.0, 55.0, 58.0), (15.0, 58.0, 70.0), (8.0, 72.0, 100.0)] { has_line(&v, (r, a), (r, b)); has_line(&v, (-r, a), (-r, b)); }
    has_line(&v, (9.0, 0.0), (10.0, 1.0));
    let round: Vec<_> = v.iter().filter(|t| matches!(t, Trace::Arc { c, r, .. } if (r - 2.0).abs() < 1e-9 && (c.y - 72.0).abs() < 1e-9)).collect();
    assert_eq!(round.len(), 2, "{v:#?}");
    // where the round begins on the shaft a thin line runs across, and nothing is hidden
    has_line(&of(&f, Kind::Thin), (-8.0, 72.0), (8.0, 72.0));
    assert!(of(&f, Kind::Hidden).is_empty(), "{:#?}", of(&f, Kind::Hidden));
    assert_eq!(v.len(), 7 + 10 + 2 + 2, "{v:#?}");
}

#[test]
fn seams_are_left_out() {
    let mut b = rod(6.0, 25.0);
    let wall = b.faces.iter().position(|f| matches!(f.sits, Sits::Cylinder { .. })).unwrap();
    for t in [0.0, 0.9f64] { b.edges.push(Edge { id: 9, pts: vec![v3(6.0 * t.cos(), 6.0 * t.sin(), 0.0), v3(6.0 * t.cos(), 6.0 * t.sin(), 25.0)], curve: Curve::Line, faces: [wall, wall], bend: Bend::Seam }); }
    for l in [Look::FRONT, Look::iso()] { assert_eq!(see(&b, &l).lines, see(&rod(6.0, 25.0), &l).lines); }
}

#[test]
fn a_cylinder_split_into_halves_looks_like_a_whole_one() {
    // as other programs save it: two faces, with smooth edges between them, right where the outline runs
    let half = [Seg::Arc { c: v2(0.0, 0.0), r: 6.0, from: 0.0, sweep: PI }, Seg::Arc { c: v2(0.0, 0.0), r: 6.0, from: PI, sweep: PI }];
    let b = pull(&half, 25.0, &[], TAU / 48.0);
    assert_eq!(b.edges.len(), 6);
    for l in [Look::FRONT, Look::iso(), Look::ABOVE, Look::RIGHT] {
        let (a, c) = (see(&b, &l), see(&rod(6.0, 25.0), &l));
        assert_eq!(a.lines.len(), c.lines.len(), "{l:?}: {:#?} {:#?}", a.lines, c.lines);
        let lens = |f: &Flat| { let mut v: Vec<(Kind, i64)> = f.lines.iter().map(|i| (i.kind, (i.trace.len() * 1e5).round() as i64)).collect(); v.sort(); v };
        assert_eq!(lens(&a), lens(&c), "{l:?}");
    }
}

#[test]
fn what_stands_in_front_hides_what_is_behind() {
    // a small block in front of the middle of a large one
    let far = block(40.0, 10.0, 30.0);
    let mut small = block(10.0, 5.0, 40.0);
    small.place = Some(kern_math::Transform::translation(v3(12.0, -20.0, 5.0)));
    small.id = 2;
    let s = Solids::new(&[far, small]);
    let f = s.view(&Look::FRONT, How::default());
    let (v, h) = (of(&f, Kind::Visible), of(&f, Kind::Hidden));
    has_line(&v, (0.0, 30.0), (12.0, 30.0));
    has_line(&v, (22.0, 30.0), (40.0, 30.0));
    has_line(&h, (12.0, 30.0), (22.0, 30.0));
    has_line(&v, (12.0, 5.0), (12.0, 45.0));
    assert_eq!((v.len(), h.len()), (3 + 2 + 4, 1), "{:#?}", f.lines);
    // without hidden lines only what is in sight is left
    assert_eq!(s.view(&Look::FRONT, How { hidden: false, crumb: 0.0 }).lines.len(), 9);
}

#[test]
fn the_order_of_the_numbers_does_not_matter() {
    // the same part turned and moved gives the same picture when one looks at it the same way
    let t = kern_math::Transform::rotation(v3(3.0, 4.0, 5.0), v3(0.3, -0.7, 0.5), 0.9).unwrap();
    for (name, b) in zoo() {
        for l in [Look::FRONT, Look::iso()] {
            let m = Look { right: t.direction(l.right), up: t.direction(l.up), to: t.direction(l.to) };
            let (a, c) = (see(&b, &l), see(&tilted(b.clone()), &m));
            for k in [Kind::Visible, Kind::Hidden, Kind::Thin] {
                let sum = |f: &Flat| of(f, k).iter().map(|t| t.len()).sum::<f64>();
                near(sum(&a), sum(&c), 1e-3 * sum(&a).max(1.0), &format!("{name} {k:?}"));
            }
            assert_eq!(a.lines.len(), c.lines.len(), "{name}");
        }
    }
}

#[test]
fn nothing_there_gives_nothing() {
    assert!(Solids::new(&[]).view(&Look::FRONT, How::default()).lines.is_empty());
    assert!(Solids::new(&[Body::default()]).view(&Look::iso(), How::default()).lines.is_empty());
    assert_eq!(Vec2::ZERO, v2(0.0, 0.0));
}
