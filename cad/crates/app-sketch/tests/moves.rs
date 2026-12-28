//! Who moves when a number changes, and sketches that were shaken and solved again.

mod common;
use common::*;

/// Sets a size and looks at who moved.
#[track_caller]
fn go(s: &mut Sketch, id: ConId, v: f64, stay: &[PointId], count: usize) {
    let s0 = s.clone();
    s.set(id, v).unwrap();
    assert!(s.off() < 1e-7);
    let m = movers(s, &s0);
    assert!(!m.iter().any(|p| stay.contains(p)) && m.len() == count, "{m:?} moved");
}

#[test]
fn who_moves() {
    let mut s = Sketch::new();
    let l = s.line([10.0, 10.0], [40.0, 50.0]).unwrap();
    let k = holds(s.add(K::Len(l)));
    go(&mut s, k, 80.0, &[PointId::new(1)], 1);
    go(&mut s, k, 20.0, &[PointId::new(1)], 1);

    let mut s = Sketch::new();
    let r = s.rect([10.0, 10.0], [70.0, 40.0]).unwrap();
    let (w, h) = (holds(s.add(K::Len(r.ents[0]))), holds(s.add(K::Len(r.ents[1]))));
    go(&mut s, w, 90.0, &[r.pts[0], r.pts[3]], 2);
    go(&mut s, h, 20.0, &[r.pts[0], r.pts[1]], 2);

    let mut s = Sketch::new();
    let r = s.rect([10.0, 10.0], [70.0, 40.0]).unwrap();
    s.fillet(&r.pts, 5.0).unwrap();
    let w = holds(s.add(K::Len(r.ents[0])));
    let all: Vec<PointId> = s.used().into_iter().filter(|&p| p != PointId::ORIGIN).collect();
    let left: Vec<PointId> = all.iter().copied().filter(|&p| pt(&s, p).x < 30.0).collect();
    go(&mut s, w, 70.0, &left, all.len() - left.len());

    let mut s = Sketch::new();
    let (c, d) = (s.circle([20.0, 20.0], 10.0).unwrap(), s.circle([60.0, 25.0], 5.0).unwrap());
    let (p, q) = (centre(&s, c), centre(&s, d));
    let k = holds(s.add(K::Dist { p, q, along: None }));
    go(&mut s, k, 60.0, &[p], 1);
    near(s.radius(c).unwrap(), 10.0, 1e-9, "the first keeps its size");
    near(s.radius(d).unwrap(), 5.0, 1e-9, "the second keeps its size");

    // the first outline stays when the distance of its copy changes
    for n in [4, 3] {
        for v in [5.0, 2.0, 7.5] {
            let mut s = Sketch::new();
            let p = [(0.0, 5.0), (50.0, 0.0), (70.0, 35.0), (20.0, 45.0)].map(|(x, y)| s.add_point(at(x, y)).unwrap());
            let l: Vec<EntityId> = (0..n).map(|i| s.line(p[i], p[(i + 1) % 4]).unwrap()).collect();
            let o = s.offset(&l, 3.0, None).unwrap();
            let s0 = s.clone();
            s.set(o.size.unwrap(), v).unwrap();
            assert!(p.iter().all(|&q| pt(&s, q).dist(pt(&s0, q)) < 1e-6));
        }
    }

    let s = sample_loose();
    let (mut n, mut most) = (0, 0);
    for c in s.constraints().iter().filter(|c| c.kind.is_size() && !c.driven) {
        let mut t = s.clone();
        if t.set(c.id, c.value * 1.1).is_ok() { n += 1; most = most.max(movers(&t, &s).len()); }
    }
    println!("{n} sizes of the plate changed, at most {most} of {} points moved", s.used().len());
    assert_eq!((n, most, s.used().len()), (9, 13, 22));
}

#[test]
fn shaken_and_solved() {
    let (mut r, mut n, mut home, mut refused, mut most, mut blown) = (Rnd(33290823), 0, 0, 0, 0.0_f64, 0);
    for shake in [0.01, 0.05, 0.2, 0.5] {
        for t in 0..120 {
            let mut s = if t % 3 > 0 { let n = 3 + r.below(9); random_sketch(&mut r, n, 0.6) } else {
                let mut s = Sketch::new();
                match (t / 3) % 5 {
                    0 => s = sample(),
                    1 => s = sample_loose(),
                    2 => { let q = s.rect([10.0, 10.0], [70.0, 40.0]).unwrap(); s.fillet(&q.pts, 5.0).unwrap(); }
                    3 => { s.polygon([30.0, 30.0], [50.0, 30.0], 6, false).unwrap(); }
                    _ => { s.slot([10.0, 10.0], [50.0, 25.0], 6.0).unwrap(); }
                }
                s
            };
            if !s.solve().ok { continue; }
            let s0 = s.clone();
            for p in in_order(&s) {
                if s.fixed().contains(&p) { continue; }
                let to = pt(&s, p) + at(r.between(-1.0, 1.0) * shake * 20.0, r.between(-1.0, 1.0) * shake * 20.0);
                s.move_point(p, to).unwrap();
            }
            for e in s.entities().to_vec() { if let Entity::Circle { r: q, .. } = e.what { s.set_radius(e.id, q * (1.0 + r.between(-0.5, 0.5) * shake)).unwrap(); } }
            let start = s.clone();
            n += 1;
            if s.solve().ok {
                let o = s.off();
                most = most.max(o);
                assert!(o < 1e-6, "shaken by {shake}, {t}: it says ok but is off by {o}");
                let far = moved(&s, &s0);
                if !s.points().iter().all(|p| p.is_finite()) || far > 40.0 * 80.0 { blown += 1; }
                if s0.state().free == 0 && far < 1e-5 { home += 1; }
            } else {
                refused += 1;
                assert_eq!(s.points(), start.points(), "a refused one was moved");
            }
        }
    }
    println!("{n} shaken, {refused} not solved, {home} back home, largest leftover {most:.1e}");
    assert_eq!((n, refused, blown, r.0), (480, 0, 0, 895607720));
}
