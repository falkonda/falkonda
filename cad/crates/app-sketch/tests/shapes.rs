//! Ready-made shapes, copies at a distance, cuts and mirror images.

mod common;
use common::*;
use std::f64::consts::{PI, TAU};

#[track_caller]
fn as_made(s: &Sketch, what: &str, free: usize) {
    let mut t = s.clone();
    let (r, now) = (t.solve(), s.state());
    assert!(r.ok && r.moved < 1e-6, "{what} does not hold as made: {r:?}");
    assert_eq!(now.free, free, "{what}");
    assert!(now.extra.is_empty() && now.clash.is_none(), "{what} repeats something: {now:?}");
}
/// The sketch with nothing but these.
fn just(s: &Sketch, keep: &[EntityId]) -> Sketch {
    let mut t = s.clone();
    let rest: Vec<EntityId> = s.entities().iter().map(|e| e.id).filter(|e| !keep.contains(e)).collect();
    t.remove(&rest, &[]);
    t
}

#[test]
fn ready_made_shapes() {
    let mut r = Rnd(65919313);
    for t in 0..30 {
        let (a, mut b) = (r.place(60.0), r.place(60.0));
        while (a.x - b.x).abs() < 6.0 || (a.y - b.y).abs() < 6.0 { b = r.place(60.0); }
        let mut s = Sketch::new();
        let q = s.rect(a, b).unwrap();
        let (w, h) = ((a.x - b.x).abs(), (a.y - b.y).abs());
        as_made(&s, "rect", 4);
        let round = w.min(h) * r.between(0.1, 0.49);
        let f = s.fillet(&q.pts, round).unwrap();
        as_made(&s, "rounded rect", 4);
        let area = s.regions().list[0].area;
        near(area, w * h - (4.0 - PI) * round * round, 1e-7 * w * h, "rounded rect");
        // a copy all along, outside and inside
        let ids: Vec<EntityId> = q.ents.iter().chain(&f.ents).copied().collect();
        let (d, way) = (r.between(0.5, 6.0), 2.0 * (w + h) - (8.0 - TAU) * round);
        for d in [d, -d.min(round * 0.8)] {
            let mut u = s.clone();
            let o = u.offset(&ids, d, None).unwrap();
            as_made(&u, "copy at a distance", 4);
            let inside = |u: &Sketch| { let r = u.regions(); if d > 0.0 { r.merge(&[0, 1])[0].area } else { r.list.iter().find(|r| r.ents.iter().all(|e| o.ents.contains(e))).unwrap().area } };
            near(inside(&u), area + way * d + PI * d * d, 1e-6 * w * h, "area of the copy");
            if d < 0.0 { assert!(u.clone().set(o.size.unwrap(), round * 1.2).is_err(), "a copy lies further in than its corners are round"); }
            u.set(o.size.unwrap(), d.abs() * 0.5).unwrap();
            let (d, old) = (d * 0.5, just(&u, &ids).regions().list.remove(0));
            near(inside(&u), old.area + old.outline.length() * d + PI * d * d, 1e-5 * w * h, "area of the copy after a new number");
        }
        let (mut s, a, b) = (Sketch::new(), r.place(60.0), r.place(60.0));
        let round = r.between(2.0, 9.0);
        s.slot(a, b, round).unwrap();
        as_made(&s, "slot", 5);
        near(s.regions().list[0].area, PI * round * round + 2.0 * round * a.dist(b), 1e-6 * (1.0 + round * a.dist(b)), "slot");
        let (n, flats) = (3 + t % 9, t % 2 > 0);
        let mut s = Sketch::new();
        s.polygon(a, b, n, flats).unwrap();
        as_made(&s, "polygon", 4);
        let corner = a.dist(b) / if flats { (PI / f64::from(n)).cos() } else { 1.0 };
        near(s.regions().list[0].area, f64::from(n) / 2.0 * corner * corner * (TAU / f64::from(n)).sin(), 1e-6 * corner * corner, "polygon");
        let (mut s, m) = (Sketch::new(), r.place(60.0));
        if let Ok(q) = s.arc_through(a, b, m) {
            as_made(&s, "arc", 5);
            let g = s.piece(q.ents[0]).unwrap();
            let Piece::Arc { c, r, .. } = g else { panic!() };
            assert!((0.0..1.0).contains(&g.along(m)) && (m.dist(c) - r).abs() < 1e-6 * r, "the arc misses the third place");
        }
    }
    assert_eq!(r.0, 1942939054, "not the shapes of the first version");
}

#[test]
fn around_a_middle() {
    let mut s = Sketch::new();
    let r = s.rect_around([10.0, 10.0], [40.0, 30.0]).unwrap();
    as_made(&s, "rectangle about its middle", 4);
    assert_eq!((r.pts.len(), r.help.len(), r.centre), (4, 1, Some(PointId::new(1))));
    near(s.regions().list[0].area, 60.0 * 40.0, 1e-9, "its area");
    // the middle stays the middle
    let k = holds(s.add(K::Len(r.ents[0])));
    s.set(k, 80.0).unwrap();
    let p: Vec<Point2> = r.pts.iter().map(|&p| pt(&s, p)).collect();
    assert!(p[0].lerp(p[2], 0.5).dist(pt(&s, r.centre.unwrap())) < 1e-9);
}

/// What cannot be drawn is refused and leaves no trace.
#[test]
fn refused_shapes() {
    let mut s = Sketch::new();
    let a = s.add_point(at(5.0, 5.0)).unwrap();
    let before = s.clone();
    let o = PointId::ORIGIN;
    for (r, why) in [
        (s.rect(a, a), "A rectangle needs a width and a height."),
        (s.rect(a, [9.0, 5.0]), "A rectangle needs a width and a height."),
        (s.rect_around(a, [5.0, 9.0]), "A rectangle needs a width and a height."),
        (s.rect(a, [f64::NAN, 5.0]), "That is not a number."),
        (s.slot(a, a, 3.0), "Pull the two ends of the slot apart."),
        (s.slot(a, o, 0.0), "A size has to be more than zero."),
        (s.slot(a, o, f64::NAN), "That is not a number."),
        (s.polygon(o, a, 2, false), "A polygon has 3 to 64 sides."),
        (s.polygon(o, a, 65, true), "A polygon has 3 to 64 sides."),
        (s.polygon(a, a, 6, true), "Pull the corner away from the middle."),
        (s.arc_through(a, a, [1.0, 1.0]), "The two ends of an arc need some distance."),
        (s.arc_through(a, o, [10.0, 10.0]), "Three points in one line make no arc."),
        (s.arc_through(a, o, a), "Three points in one line make no arc."),
        (s.fillet(&[a], 0.0), "A radius has to be more than zero."),
        (s.fillet(&[a], f64::NAN), "That is not a number."),
        (s.fillet(&[a], 3.0), "Pick a corner where two lines meet."),
        (s.fillet(&[PointId::new(99)], 3.0), "Pick a corner where two lines meet."),
        (s.offset(&[], 3.0, None), "Pick lines, arcs and curves that run in one row."),
        (s.offset(&[EntityId::new(99), X], 3.0, None), "Pick lines, arcs and curves that run in one row."),
        (s.offset(&[], 0.0, None), "A size has to be more than zero."),
        (s.offset(&[], f64::NAN, None), "That is not a number."),
        (s.mirror(&[], X), "Pick what to mirror."),
        (s.mirror(&[X], EntityId::new(99)), "Pick a line to mirror about."),
    ] { assert_eq!(r.unwrap_err().why, why); }
    for (r, why) in [(s.trim(X, at(0.0, 0.0)), "Pick a line, a circle, an arc or a curve to cut."), (s.trim(EntityId::new(99), at(0.0, 0.0)), "Pick a line, a circle, an arc or a curve to cut.")] { assert_eq!(r.unwrap_err().why, why); }
    assert_eq!(s, before);
}

#[test]
fn rounds_that_do_not_fit() {
    let mut s = Sketch::new();
    let r = s.rect([0.0, 0.0], [60.0, 20.0]).unwrap();
    let before = s.clone();
    let e = s.fillet(&r.pts[..1], 25.0).unwrap_err();
    assert_eq!((e.why.english(), e.most), ("There is room for a radius of up to 19.99 here.", Some(19.99)));
    assert_eq!(s, before);
    s.fillet(&r.pts[..1], e.most.unwrap()).unwrap();
    // three lines at one corner
    let mut s = Sketch::new();
    let p = s.add_point(at(10.0, 10.0)).unwrap();
    for q in [[40.0, 10.0], [10.0, 40.0], [0.0, 0.0]] { s.line(p, q).unwrap(); }
    assert_eq!(s.fillet(&[p], 3.0).unwrap_err().why, "More than two lines meet here.");
    // smooth already
    let mut s = Sketch::new();
    let r = s.slot([0.0, 0.0], [40.0, 0.0], 5.0).unwrap();
    assert_eq!(s.fillet(&r.pts[2..3], 1.0).unwrap_err().why, "This corner is smooth already.");
    assert_eq!(s.offset(&r.ents, -5.0, None).unwrap_err().why, "An arc is too tight for this distance.");
}

/// What was measured to a sharp corner still means the sharp corner after it was rounded.
#[test]
fn a_rounded_corner_keeps_its_sizes() {
    let mut s = Sketch::new();
    let r = s.rect([10.0, 10.0], [70.0, 40.0]).unwrap();
    let w = holds(s.add(K::Len(r.ents[0])));
    s.fillet(&r.pts, 6.0).unwrap();
    assert_eq!(s.constraint(w).unwrap().value, 60.0);
    assert!(matches!(s.constraint(w).unwrap().kind, K::Dist { .. }));
    as_made(&s, "rounded", 3);
    s.set(w, 100.0).unwrap();
    near(s.regions().list[0].area, 3000.0 - (4.0 - PI) * 36.0, 1e-6, "a hundred wide now");
}

fn dist_to(g: &Piece, p: Point2) -> f64 {
    if let Piece::Arc { c, r, full: true, .. } = *g { return (p.dist(c) - r).abs(); }
    g.at(g.along(p).clamp(0.0, 1.0)).0.dist(p)
}

#[test]
fn cutting() {
    let mut r = Rnd(1942939054);
    let (mut cuts, mut two, mut gone, mut arcs, mut refused) = (0, 0, 0, 0, 0);
    let length = |s: &Sketch| -> f64 { s.entities().iter().filter(|e| !e.help).filter_map(|e| s.piece(e.id)).map(|g| g.length()).sum() };
    for _ in 0..150 {
        let n = 3 + r.below(5);
        let mut s = clutter(&mut r, n);
        for _ in 0..6 {
            if s.entities().is_empty() { break; }
            let l: Vec<Drawn> = s.entities().iter().filter(|e| !matches!(e.what, Entity::Dot { .. })).cloned().collect();
            let Some(e) = r.pick(&l) else { break };
            let (g, u) = (s.piece(e.id).unwrap(), r.next());
            let side = g.at(u).0 + at(r.between(-0.4, 0.4), r.between(-0.4, 0.4));
            let before = s.clone();
            let dry = s.trim_preview(e.id, side).unwrap();
            let (l0, circle) = (length(&s), matches!(e.what, Entity::Circle { .. }));
            let cut = match s.trim(e.id, side) { Ok(c) => c, Err(e) => { refused += 1; assert_eq!(s, before, "refused but changed: {e:?}"); continue; } };
            cuts += 1;
            gone += usize::from(cut.ents.is_empty());
            two += usize::from(s.entities().len() > before.entities().len());
            arcs += usize::from(circle && !cut.ents.is_empty());
            assert_eq!(dry, cut.piece, "the preview showed another piece");
            assert_eq!(cut.dropped, before.constraints().iter().map(|c| c.id).filter(|&c| s.constraint(c).is_none()).collect::<Vec<_>>());
            let l: f64 = cut.piece.windows(2).map(|w| w[0].dist(w[1])).sum();
            if !e.help { near(l0 - length(&s), l, 4e-4 * l + 1e-6, "what was cut away"); }
            let v = s.clone().solve();
            assert!(v.ok && v.moved < 1e-7, "after a cut something moves: {v:?}");
            let mid = cut.piece[cut.piece.len() / 2];
            for &q in &cut.ents {
                let h = s.piece(q).unwrap();
                if l > 0.5 && cut.piece.len() > 2 { assert!(dist_to(&h, mid) > 1e-3 * l.min(1.0), "the middle of the piece is still there"); }
                for w in [0.0, 0.3, 0.7, 1.0] { assert!(dist_to(&g, h.at(w).0) < 1e-6 * 200.0, "what is left is not on what was there"); }
            }
            assert!(s.constraints().iter().all(|c| c.kind.entities().all(|e| s.entity(e).is_some())), "a constraint without its thing");
            assert!(s.state().clash.is_none(), "a cut made a clash");
        }
    }
    println!("{cuts} cuts: {two} into two, {arcs} circles to arcs, {gone} whole things, {refused} refused");
    assert_eq!((cuts, two, arcs, gone, refused), (848, 53, 48, 498, 0));
    assert_eq!(r.0, 1149597721, "not the cuts of the first version");
}

#[test]
fn mirroring() {
    let (mut r, mut n) = (Rnd(1149597721), 0);
    for _ in 0..60 {
        let k = 2 + r.below(3);
        let mut s = clutter(&mut r, k);
        let (a, b) = (r.between(-20.0, 20.0), r.between(-20.0, 20.0));
        let l = s.line([a, -60.0], [b, 60.0]).unwrap();
        let axis = r.pick(&[X, Y, l]).unwrap();
        let ids: Vec<EntityId> = s.entities().iter().filter(|e| e.id != axis && !e.help).map(|e| e.id).collect();
        let free = s.state().free;
        let m = s.mirror(&ids, axis).unwrap();
        assert_eq!(m.ents.len(), ids.len());
        n += ids.len();
        as_made(&s, "a mirror image", free);
        let image = |s: &Sketch, p: Point2| {
            let (o, u) = match axis { X => (at(0.0, 0.0), at(1.0, 0.0)), Y => (at(0.0, 0.0), at(0.0, 1.0)), l => { let [a, b] = ends(s, l).map(|p| pt(s, p)); (a, (b - a) / a.dist(b)) } };
            (o + u * (p - o).dot(u)) * 2.0 - p
        };
        let same = |s: &Sketch, what: &str| for (&id, &m) in ids.iter().zip(&m.ents) {
            let (a, b) = (s.piece(id).unwrap(), s.piece(m).unwrap());
            for w in [0.1, 0.5, 0.8] { assert!(dist_to(&b, image(s, a.at(w).0)) < 1e-6 * 200.0, "{what}: not the mirror image"); }
            near(a.length(), b.length(), 1e-6 * 200.0, "its length");
        };
        same(&s, "made");
        let p = match s.entity(ids[0]).unwrap() { Entity::Circle { c, .. } => c, e => e.ends().unwrap()[0] };
        let to = pt(&s, p) + at(r.between(-15.0, 15.0), r.between(-15.0, 15.0));
        assert!(Drag::point(p).step(&mut s, to).ok, "dragging a mirrored thing");
        assert!(pt(&s, p).dist(to) < 0.01, "the dragged point is not there");
        same(&s, "dragged");
    }
    assert_eq!((n, r.0), (364, 1259343441), "not the things of the first version");
}

/// Mirror images of things that lie on the mirror line, and of half circles that end on it.
#[test]
fn mirrored_onto_itself() {
    let mut s = Sketch::new();
    let on = s.line([5.0, 0.0], [25.0, 0.0]).unwrap();
    let c = s.circle([60.0, 0.0], 8.0).unwrap();
    let half = s.arc([0.0, 0.0], [10.0, 0.0], [-10.0, 0.0]).unwrap();
    let m = s.mirror(&[on, c, half], X).unwrap();
    assert_eq!((m.ents.len(), m.pts.len()), (1, 0));
    let r = s.regions();
    near(r.merge(&(0..r.list.len()).collect::<Vec<_>>()).iter().map(|r| r.area).sum(), 100.0 * PI + 64.0 * PI, 1e-9, "a whole circle and the other one");
}

/// Copies of open rows, of one thing alone, and of circles.
#[test]
fn copies_at_a_distance() {
    for (d, side) in [(3.0, 1.0), (-3.0, -1.0)] {
        let mut s = Sketch::new();
        let l = s.line([0.0, 0.0], [40.0, 0.0]).unwrap();
        let o = s.offset(&[l], d, None).unwrap();
        assert_eq!(s.piece(l), Some(Piece::Line { a: at(0.0, 0.0), b: at(40.0, 0.0) }), "the first one moved");
        assert_eq!(s.piece(o.ents[0]), Some(Piece::Line { a: at(0.0, 3.0 * side), b: at(40.0, 3.0 * side) }));
        s.set(o.size.unwrap(), 5.0).unwrap();
        near(pt(&s, o.pts[0]).y, 5.0 * side, 1e-9, "a new distance");
        let c = s.arc([0.0, 50.0], [10.0, 50.0], [0.0, 60.0]).unwrap();
        let o = s.offset(&[c], d, None).unwrap();
        near(s.radius(o.ents[0]).unwrap(), 10.0 - 3.0 * side, 1e-9, "an arc alone");
        assert_eq!(s.state().extra, []);
    }
    // the side is picked by a place
    let mut s = Sketch::new();
    let p = [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0)].map(|(x, y)| s.add_point(at(x, y)).unwrap());
    let l = [s.line(p[0], p[1]).unwrap(), s.line(p[1], p[2]).unwrap()];
    let mut t = s.clone();
    let o = t.offset(&l, 2.0, Some(at(45.0, 10.0))).unwrap();
    assert!(pt(&t, o.pts[1]).dist(at(42.0, -2.0)) < 1e-9);
    let o = s.offset(&l, 2.0, Some(at(35.0, 10.0))).unwrap();
    assert!(pt(&s, o.pts[1]).dist(at(38.0, 2.0)) < 1e-9);
    let mut s = Sketch::new();
    let c = s.circle([20.0, 20.0], 10.0).unwrap();
    let o = s.offset(&[c], 3.0, None).unwrap();
    near(s.radius(o.ents[0]).unwrap(), 13.0, 1e-9, "outside");
    assert!(matches!(s.constraint(o.size.unwrap()).unwrap().kind, K::Apart(..)));
    s.set(o.size.unwrap(), 5.0).unwrap();
    near(s.radius(o.ents[0]).unwrap(), 15.0, 1e-9, "further outside");
    let o = s.offset(&[c], 2.0, Some(at(20.0, 21.0))).unwrap();
    near(s.radius(o.ents[0]).unwrap(), 8.0, 1e-9, "inside");
    assert_eq!(s.offset(&[c], -10.0, None).unwrap_err().why, "That is more than the circle has inside.");
}
