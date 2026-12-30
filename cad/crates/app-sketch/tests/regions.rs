//! Closed areas and open places. The areas are checked against a flood fill that knows nothing of edges or nodes.

mod common;
use common::*;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// Cells of a grid. Two neighbours are apart if something drawn passes between their centres.
struct Flood { n: usize, h: f64, x0: f64, y0: f64, id: Vec<u32>, size: Vec<usize> }

impl Flood {
    fn new(s: &Sketch, n: usize) -> Self {
        let all: Vec<Piece> = s.entities().iter().filter(|e| !e.help).filter_map(|e| s.piece(e.id)).collect();
        let (mut lo, mut hi) = (at(f64::INFINITY, f64::INFINITY), at(f64::NEG_INFINITY, f64::NEG_INFINITY));
        for g in &all {
            let (a, b) = match *g { Piece::Line { a, b } => (a.min(b), a.max(b)), Piece::Arc { c, r, .. } => (c - at(r, r), c + at(r, r)), Piece::Free(_) => g.bounds() };
            (lo, hi) = (lo.min(a), hi.max(b));
        }
        let h = (hi.x - lo.x).max(hi.y - lo.y) * 1.04 / n as f64;
        let x0 = (lo.x + hi.x) / 2.0 - h * n as f64 / 2.0 + h * 0.4137;
        let y0 = (lo.y + hi.y) / 2.0 - h * n as f64 / 2.0 + h * 0.5713;
        let mut wall = [vec![false; n * n], vec![false; n * n]];
        let on = |g: &Piece, x: f64, y: f64| {
            let Piece::Arc { a, b, c, full, .. } = *g else { return true };
            let way = |p: Point2| (p.y - c.y).atan2(p.x - c.x);
            full || (way(at(x, y)) - way(a)).rem_euclid(TAU) <= (way(b) - way(a)).rem_euclid(TAU) + 1e-12
        };
        for g in &all {
            for flip in [false, true] { // where it cuts each row, then each column of centres
                for j in 0..n {
                    let v = if flip { x0 } else { y0 } + j as f64 * h;
                    let mut hit = |u: f64| {
                        let k = ((u - if flip { y0 } else { x0 }) / h).floor();
                        if k >= 0.0 && k < n as f64 - 1.0 { wall[usize::from(flip)][if flip { k as usize * n + j } else { j * n + k as usize }] = true; }
                    };
                    match *g {
                        Piece::Free(_) => unreachable!("only lines and arcs are drawn here"),
                        Piece::Line { a, b } => {
                            let ((ap, aq), (bp, bq)) = if flip { ((a.x, a.y), (b.x, b.y)) } else { ((a.y, a.x), (b.y, b.x)) };
                            if (ap > v) != (bp > v) { hit(aq + (v - ap) * (bq - aq) / (bp - ap)); }
                        }
                        Piece::Arc { c, r, .. } => {
                            let d = v - if flip { c.x } else { c.y };
                            if d.abs() < r {
                                for s in [-1.0, 1.0] {
                                    let u = if flip { c.y } else { c.x } + s * (r * r - d * d).sqrt();
                                    if if flip { on(g, v, u) } else { on(g, u, v) } { hit(u); }
                                }
                            }
                        }
                    }
                }
            }
        }
        let (mut id, mut size) = (vec![u32::MAX; n * n], vec![]);
        for i in 0..n * n {
            if id[i] != u32::MAX { continue; }
            let (mut q, k, mut m) = (vec![i], size.len() as u32, 0);
            id[i] = k;
            while let Some(c) = q.pop() {
                m += 1;
                let (x, y) = (c % n, c / n);
                let mut go = |to: usize, shut: bool| if !shut && id[to] == u32::MAX { id[to] = k; q.push(to); };
                if x < n - 1 { go(c + 1, wall[0][c]); }
                if x > 0 { go(c - 1, wall[0][c - 1]); }
                if y < n - 1 { go(c + n, wall[1][c]); }
                if y > 0 { go(c - n, wall[1][c - n]); }
            }
            size.push(m);
        }
        Self { n, h, x0, y0, id, size }
    }
    fn at(&self, i: usize) -> Point2 { at(self.x0 + (i % self.n) as f64 * self.h, self.y0 + (i / self.n) as f64 * self.h) }
}

/// A foot with a level side: the place inside must not be level with it, and what runs round it closes exactly.
#[test]
fn a_place_inside_beside_a_level_side() {
    let mut s = Sketch::new();
    let l = [(40.0, 0.0), (40.0, 40.0), (332.0, 469.0), (55.0, 469.0), (55.0, 516.0), (400.0, 516.0), (400.0, 473.0), (103.0, 47.0), (408.0, 47.0), (408.0, 0.0)].map(|(x, y)| s.add_point(at(x, y)).unwrap());
    for i in 0..l.len() { s.line(l[i], l[(i + 1) % l.len()]).unwrap(); }
    let r = &check(&s, "a foot", 200).list[0];
    let p = r.point_inside();
    assert!(r.sides().all(|s| s.piece.start().y != p.y), "{p:?}");
    for r in [r.outline.clone()].iter() { for (i, a) in r.sides.iter().enumerate() { assert_eq!(a.piece.trace(0.0, 1.0).last(), r.sides[(i + 1) % r.sides.len()].piece.trace(0.0, 1.0).first()); } }
}

/// Many long, flat arcs: the circles they are cut from reach far beyond the area, and there is nothing to find there.
#[test]
fn a_place_inside_flat_arcs() {
    let mut s = Sketch::new();
    let n = 40;
    let corner = |i: usize| { let w = TAU * (i % n) as f64 / n as f64; at(300.0 * w.cos() + 40.0, 200.0 * w.sin() - 10.0) };
    let ends: Vec<PointId> = (0..n).map(|i| s.add_point(corner(i)).unwrap()).collect();
    for i in 0..n {
        let (a, b) = (corner(i), corner(i + 1));
        let c = (a + b) * 0.5 + (b - a).perp() * (60.0 + i as f64);
        s.arc(c, ends[i], ends[(i + 1) % n]).unwrap();
    }
    let all = check(&s, "flat arcs", 200);
    assert_eq!(all.list.len(), 1);
    let r = &all.list[0];
    for (i, a) in r.outline.sides.iter().enumerate() { assert_eq!(a.piece.trace(0.0, 1.0).last(), r.outline.sides[(i + 1) % n].piece.trace(0.0, 1.0).first()); }
    assert!(r.contains(r.point_inside()) && r.sides().map(|s| s.piece.distance(r.point_inside())).fold(f64::INFINITY, f64::min) > 100.0);
}

fn closed(o: &Outline) -> bool { let n = o.sides.len(); n > 0 && (0..n).all(|i| o.sides[i].piece.end() == o.sides[(i + 1) % n].piece.start()) }

/// Everything one can ask of the areas of a sketch. `n` is how many cells the flood fill has on a side.
fn check(s: &Sketch, what: &str, n: usize) -> Regions {
    let all = s.regions();
    let f = Flood::new(s, n);
    for r in &all.list {
        assert!(r.area > 0.0 && r.outline.area > 0.0 && r.holes.iter().all(|h| h.area < 0.0), "{what}: an outline runs the wrong way");
        assert!(closed(&r.outline) && r.holes.iter().all(closed), "{what}: an outline is open");
        near(r.area, r.outline.area + r.holes.iter().map(|h| h.area).sum::<f64>(), 1e-9 * (1.0 + r.area), "area");
        let p = r.point_inside();
        assert!(r.contains(p) && r.sides().all(|s| s.piece.distance(p) > 0.0), "{what}: {p:?} is not inside");
        for side in r.sides() {
            // each piece lies on what it was drawn with, and the area is on its left
            let on = |id: EntityId, t: f64| s.piece(id).unwrap().distance(side.piece.at(t).0) < 1e-6 * 200.0;
            assert!([0.0, 0.31, 0.77, 1.0].iter().all(|&t| on(side.from, t)) && r.ents.contains(&side.from), "{what}: a side is not where {} is", side.from);
            for &id in &side.also { assert!(r.ents.contains(&id) && (0..=100).any(|t| on(id, f64::from(t) / 100.0)), "{what}: {id} is not on this side"); }
            let (p, v) = side.piece.at(0.43);
            let step = 1e-6 * side.piece.length().min(1.0);
            assert!(r.contains(p + v.perp() * step) && !r.contains(p - v.perp() * step) || side.piece.length() < 1e-3, "{what}: the area is not on the left");
        }
    }
    let (mut count, mut sum) = (HashMap::new(), vec![0.0; all.list.len()]);
    for i in 0..n * n {
        let k = all.at(f.at(i));
        *count.entry((f.id[i], k)).or_insert(0) += 1;
        if let Some(k) = k { sum[k] += f.h * f.h; }
    }
    // each flooded patch belongs to one area, and what the flood reaches from outside belongs to none
    let mut best: HashMap<u32, usize> = HashMap::new();
    for (&(a, k), &c) in &count { if k.is_some() { let b = best.entry(a).or_default(); *b = c.max(*b); } }
    let wrong: usize = count.iter().filter(|&(&(a, k), _)| f.size[a as usize] >= 8 && (k.is_some() || a != f.id[0])).map(|(&(a, k), &c)| if a != f.id[0] && k.is_some() { 0 } else { c }).sum::<usize>()
        + count.iter().filter(|&(&(a, k), _)| f.size[a as usize] >= 8 && k.is_some() && a != f.id[0]).map(|(_, &c)| c).sum::<usize>()
        - best.iter().filter(|&(&a, _)| f.size[a as usize] >= 8 && a != f.id[0]).map(|(_, &b)| b).sum::<usize>();
    if wrong > 2 && n < 700 { return check(s, what, n * 5); } // a gap thinner than a cell: look closer
    assert!(wrong <= 2, "{what}: {wrong} cells lie in the wrong area");
    for (r, sum) in all.list.iter().zip(&sum) {
        let l: f64 = r.sides().map(|s| s.piece.length()).sum();
        assert!((sum - r.area).abs() < 0.5 * l * f.h + 2.0 * f.h * f.h, "{what}: area {} counted {sum}", r.area);
    }
    let picked: Vec<usize> = (0..all.list.len()).collect();
    let (one, total) = (all.merge(&picked), all.list.iter().map(|r| r.area).sum::<f64>());
    near(one.iter().map(|r| r.area).sum(), total, 1e-6 * total.max(1.0), "everything merged");
    for r in &one { assert!(closed(&r.outline) && r.holes.iter().all(closed), "{what}: a merged outline is open"); }
    all
}

fn some_shapes(r: &mut Rnd) -> Sketch {
    let mut s = Sketch::new();
    for _ in 0..3 + r.below(7) {
        let k = r.next();
        let two = |r: &mut Rnd| (r.place(50.0), r.place(50.0));
        if k < 0.25 { let (a, b) = two(r); s.line(a, b).unwrap(); }
        else if k < 0.45 { let c = r.place(50.0); s.circle(c, r.between(4.0, 35.0)).unwrap(); }
        else if k < 0.6 { loose_arc(&mut s, r); }
        else if k < 0.75 { let (a, b) = two(r); s.rect(a, b).unwrap(); }
        else if k < 0.85 { let (a, b) = two(r); s.slot(a, b, r.between(3.0, 12.0)).unwrap(); }
        else { let (a, b) = two(r); s.polygon(a, b, 3 + r.below(5) as u32, false).unwrap(); }
    }
    s
}

#[test]
fn areas_against_a_flood_fill() {
    let mut r = Rnd(1868034224);
    let all: Vec<Sketch> = (0..70).map(|_| some_shapes(&mut r)).collect();
    assert_eq!(r.0, 65919313, "not the sketches of the first version");
    let (areas, holes) = std::thread::scope(|t| {
        let l: Vec<_> = all.chunks(18).enumerate().map(|(i, l)| t.spawn(move || l.iter().enumerate().map(|(k, s)| {
            let r = check(s, &format!("random {}", 18 * i + k), 150);
            (r.list.len(), r.list.iter().map(|r| r.holes.len()).sum())
        }).fold((0, 0), |a: (usize, usize), b: (usize, usize)| (a.0 + b.0, a.1 + b.1)))).collect();
        l.into_iter().map(|t| t.join().unwrap()).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
    });
    println!("{areas} areas, {holes} holes");
    assert_eq!((areas, holes), (794, 7));
}

/// Things that touch or lie on each other on purpose.
#[test]
fn touching_shapes() {
    let mut s = Sketch::new();
    for (x, r) in [(0.0, 20.0), (12.0, 8.0), (-30.0, 10.0)] { s.circle([x, 0.0], r).unwrap(); }
    for (a, b) in [([-40.0, 20.0], [40.0, 20.0]), ([-40.0, 20.0], [-40.0, -20.0]), ([-40.0, -20.0], [40.0, -20.0]), ([40.0, -20.0], [40.0, 20.0])] { s.line(a, b).unwrap(); }
    assert_eq!(check(&s, "touching circles in a box", 400).list.len(), 6);

    let mut s = Sketch::new();
    for (a, b) in [([0.0, 0.0], [40.0, 20.0]), ([40.0, 5.0], [60.0, 15.0]), ([10.0, 20.0], [30.0, 30.0]), ([0.0, 0.0], [40.0, 20.0])] { s.rect(a, b).unwrap(); }
    s.line([10.0, 0.0], [10.0, 20.0]).unwrap();
    assert_eq!(check(&s, "sides on sides", 150).list.len(), 4);

    let mut s = Sketch::new();
    for r in [20.0, 20.0] { s.circle([0.0, 0.0], r).unwrap(); }
    s.arc([0.0, 0.0], [20.0, 0.0], [0.0, 20.0]).unwrap();
    s.circle([0.0, 0.0], 10.0).unwrap();
    s.line([10.0, 0.0], [20.0, 0.0]).unwrap();
    let r = check(&s, "circle on circle", 150);
    assert_eq!((r.list.len(), r.list[0].holes.len()), (2, 1));

    let mut s = Sketch::new();
    let c = s.polygon([0.0, 0.0], [30.0, 0.0], 8, false).unwrap();
    for p in c.pts { s.line(PointId::ORIGIN, p).unwrap(); }
    assert_eq!(check(&s, "pie", 150).list.len(), 8);
}

#[test]
fn the_two_examples() {
    let r = check(&sample(), "sample", 400);
    assert_eq!((r.list.len(), r.list[0].holes.len(), r.gaps.len()), (1, 0, 0));
    let s = sample_loose();
    let r = check(&s, "sample_loose", 400);
    assert_eq!((r.list.len(), r.list[0].holes.len(), r.gaps.len()), (4, 3, 0));
    let plate = &r.list[0];
    let (round, slot) = ((4.0 - PI) * 81.0, 400.0 + 25.0 * PI);
    near(plate.outline.area, 120.0 * 64.0 - round, 1e-6, "the plate without its holes");
    near(plate.area, 120.0 * 64.0 - round - PI * (36.0 + 20.25) - slot, 1e-6, "the plate");
    // the plate and its slot as one: the slot is no hole any more
    let slot = r.at(at(58.0, 18.0)).unwrap();
    let one = r.merge(&[0, slot]);
    assert_eq!((one.len(), one[0].holes.len()), (1, 2));
    assert_eq!(r.merge(&[slot]).len(), 1);
    assert!(r.merge(&[]).is_empty() && r.merge(&[99]).is_empty());
}

/// Two boxes side by side, merged: the wall between them goes, and the sides that run on become one again.
#[test]
fn merged_sides_run_on() {
    let mut s = Sketch::new();
    let a = s.rect([0.0, 0.0], [30.0, 20.0]).unwrap();
    s.rect([30.0, 0.0], [50.0, 20.0]).unwrap();
    let r = s.regions();
    let one = r.merge(&[0, 1]);
    assert_eq!((r.list.len(), one.len(), one[0].outline.sides.len()), (2, 1, 4));
    near(one[0].area, 1000.0, 1e-9, "both");
    let wall = a.ents[1];
    assert!(r.list.iter().all(|r| r.ents.contains(&wall) || r.ents.len() == 4) && !one[0].ents.contains(&wall));
    assert!(one[0].outline.sides.iter().any(|s| s.also.len() == 1));
    // a circle cut in two halves and put together again
    let mut s = Sketch::new();
    let c = s.circle([0.0, 0.0], 10.0).unwrap();
    s.line([-15.0, 0.0], [15.0, 0.0]).unwrap();
    let r = s.regions();
    let one = r.merge(&[0, 1]);
    assert_eq!((r.list.len(), one.len(), one[0].outline.sides.len(), &one[0].ents[..]), (2, 1, 1, &[c][..]));
    assert!(one[0].outline.sides[0].piece.is_full());
    near(one[0].area, 100.0 * PI, 1e-9, "the whole circle");
}

fn open_box(x: f64, y: f64) -> Sketch {
    let mut s = Sketch::new();
    let p = [(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)].map(|(x, y)| s.add_point(at(x, y)).unwrap());
    for i in 0..3 { s.line(p[i], p[i + 1]).unwrap(); }
    s.line(p[3], [x, y]).unwrap();
    s
}

#[test]
fn open_places() {
    for (x, y, open) in [(0.0, 0.0, None), (0.4, 0.0, None), (0.0, 0.5, Some(0.5)), (0.3, 0.4, Some(0.5)), (0.3, -0.4, None), (-0.3, 0.4, Some(0.5)), (0.0, -1.5, None), (0.0, 12.0, Some(12.0))] {
        let s = open_box(x, y);
        let r = s.regions();
        assert_eq!(r.gaps.len(), usize::from(open.is_some()), "open by {x} {y}");
        assert_eq!(r.list.len(), usize::from(y <= 0.0), "areas when open by {x} {y}");
        if let Some(d) = open {
            let g = &r.gaps[0];
            near(g.width, d, 1e-6, "how far it is open");
            let (a, b) = (PointId::new(1), PointId::new(5));
            assert!([(a, Some(b)), (b, Some(a))].contains(&(g.end, g.other)), "{g:?}");
            assert_eq!((g.a, g.ents.len()), (pt(&s, g.end), 2));
        }
    }
    let mut s = open_box(0.0, 0.0);
    let l = s.line([30.0, 5.0], [30.0, 39.6]).unwrap();
    let g = s.gaps();
    assert_eq!((g.len(), g[0].other, g[0].end, g[0].to_string().as_str()), (1, None, ends(&s, l)[1], "The outline is open here."));
    near(g[0].width, 0.4, 1e-9, "short of a line");
    assert_eq!(g[0].b, at(30.0, 40.0));
    // a line that sticks out on both sides divides, it opens nothing
    let mut s = open_box(0.0, 0.0);
    s.line([30.0, -1.0], [30.0, 41.0]).unwrap();
    let r = s.regions();
    assert_eq!((r.gaps.len(), r.list.len()), (0, 2));
    // short of a circle that nothing else meets
    let mut s = Sketch::new();
    let c = s.circle([0.0, 0.0], 20.0).unwrap();
    let l = s.line([-19.7, 0.0], [20.0, 0.0]).unwrap();
    let g = s.gaps();
    assert_eq!((g.len(), g[0].ents.clone()), (1, vec![c, l]));
    near(g[0].width, 0.3, 1e-9, "short of a circle");
}

/// The same areas, whichever way a sketch is turned or moved, and however large it is.
#[test]
fn turned_and_scaled() {
    let mut r = Rnd(77);
    for t in 0..60 {
        let s = some_shapes(&mut r);
        let list = s.regions().list;
        let (w, k, d) = (r.between(0.0, TAU), 10f64.powf(r.between(-1.0, 2.0)), r.place(30.0));
        let mut m = Sketch::new();
        let go = |p: Point2| at((p.x * w.cos() - p.y * w.sin()) * k + d.x, (p.x * w.sin() + p.y * w.cos()) * k + d.y);
        let p: Vec<PointId> = s.points().iter().map(|&p| m.add_point(go(p)).unwrap()).collect();
        for e in s.entities().iter().filter(|e| !e.help) {
            let p = |q: PointId| p[q.number() as usize];
            match e.what { Entity::Line { a, b } => m.line(p(a), p(b)), Entity::Circle { c, r } => m.circle(p(c), r * k), Entity::Arc { c, a, b } => m.arc(p(c), p(a), p(b)), _ => continue }.unwrap();
        }
        let other = m.regions().list;
        // very thin slivers may go
        let (a, b): (Vec<f64>, Vec<f64>) = (list.iter().map(|r| r.area).filter(|&a| a > 1e-3).collect(), other.iter().map(|r| r.area / k / k).filter(|&a| a > 1e-3).collect());
        assert_eq!(a.len(), b.len(), "sketch {t} turned by {w}, scaled by {k}");
        for (a, b) in a.iter().zip(&b) { near(*a, *b, 1e-6 * a.max(1.0), "area"); }
    }
}
