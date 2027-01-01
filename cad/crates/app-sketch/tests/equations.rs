//! The ground everything stands on: slopes against measured ones, rank against singular values.

mod common;
use app_sketch::inside::{Equations, apart};
use common::*;

/// Every constraint kind on every kind of thing: does each equation change as fast as it says?
#[test]
fn slopes_of_every_equation() {
    let (mut r, mut most, mut count, mut checks) = (Rnd(12345), 0.0_f64, 0, 0);
    for _ in 0..40 {
        let (s, all) = zoo(&mut r);
        for ask in all {
            let mut t = s.clone();
            t.tie(ask.clone()).unwrap_or_else(|e| panic!("{ask:?}: {e:?}"));
            let mut e = Equations::new(&t);
            let its = e.of(0);
            assert!(!its.is_empty(), "no equation for {ask:?}");
            for i in its {
                count += 1;
                for (v, slope) in e.look(i).1 {
                    let (x, h) = (*e.x(v), 1e-5);
                    *e.x(v) = x + h;
                    let a = e.look(i).0;
                    *e.x(v) = x - h;
                    let b = e.look(i).0;
                    *e.x(v) = x;
                    let d = ((a - b) / (2.0 * h) - slope).abs();
                    assert!(d < 1e-6 * (1.0 + slope.abs()), "{ask:?}, equation {i}, unknown {v}: {slope} but measured {}", (a - b) / (2.0 * h));
                    most = most.max(d);
                    checks += 1;
                }
            }
        }
    }
    println!("{checks} slopes of {count} equations, largest difference {most:.1e}");
    assert_eq!((count, checks), (4440, 19320));
}

/// The singular values of some rows, each scaled to length one, by turning two rows at a time. It shares nothing with the solver.
fn singular(rows: &[Vec<f64>]) -> Vec<f64> {
    let len = |r: &[f64]| r.iter().map(|e| e * e).sum::<f64>().sqrt();
    let mut a: Vec<Vec<f64>> = rows.iter().map(|r| { let l = len(r); r.iter().map(|e| e / if l == 0.0 { 1.0 } else { l }).collect() }).collect();
    for _ in 0..60 {
        let mut off: f64 = 0.0;
        for p in 0..a.len() {
            for q in p + 1..a.len() {
                let (l, m) = a.split_at_mut(q);
                let (u, v) = (&mut l[p], &mut m[0]);
                let (x, y, c) = u.iter().zip(v.iter()).fold((0.0, 0.0, 0.0), |(x, y, c), (a, b)| (x + a * a, y + b * b, c + a * b));
                if c.abs() < 1e-15 * (x * y).sqrt() || x * y == 0.0 { continue; }
                off = off.max(c.abs() / (x * y).sqrt());
                let z = (y - x) / (2.0 * c);
                let t = if z < 0.0 { -1.0 } else { 1.0 } / (z.abs() + (1.0 + z * z).sqrt());
                let k = 1.0 / (1.0 + t * t).sqrt();
                for (a, b) in u.iter_mut().zip(v.iter_mut()) { (*a, *b) = (k * *a - k * t * *b, k * t * *a + k * *b); }
            }
        }
        if off < 1e-14 { break; }
    }
    a.iter().map(|r| len(r)).collect()
}

/// Rank and free directions of random sketches, and what repeated equations are said to be made of.
#[test]
fn rank_and_free_directions() {
    let (mut r, mut most, mut gap, mut repeats) = (Rnd(754507971), 0.0_f64, f64::INFINITY, 0);
    for t in 0..120 {
        let n = 3 + r.below(9);
        let s = random_sketch(&mut r, n, 0.55);
        let a = apart(&s).unwrap_or_else(|| panic!("{t} does not hold as built, off {}", s.off()));
        let w = singular(&a.rows);
        let rank = w.iter().filter(|&&e| e > 1e-6).count();
        assert_eq!((a.rank, a.ways.len()), (rank, a.unknowns - rank), "rank and freedoms of {t}");
        gap = w.into_iter().filter(|&e| e > 1e-6).fold(gap, f64::min);
        for d in &a.ways {
            let l = d.iter().fold(0.0, |l: f64, e| l.max(e.abs()));
            for q in &a.rows {
                let e: f64 = q.iter().zip(d).map(|(a, b)| a * b).sum();
                assert!(e.abs() < 1e-8 * l, "a free direction of {t} breaks an equation by {e}");
                most = most.max(e.abs() / l);
            }
        }
        repeats += a.repeats.len();
        for q in &a.repeats {
            let mut left: Vec<f64> = a.rows[q.eq].iter().map(|e| e / q.l).collect();
            for &(i, f) in &q.mix { for (l, e) in left.iter_mut().zip(&a.rows[i]) { *l -= f * e; } }
            assert!(left.iter().all(|e| e.abs() < 1e-6), "a repeated equation of {t} is not the sum given");
        }
    }
    println!("{repeats} repeats, largest slip {most:.1e}, smallest singular value counted {gap:.1e}");
    assert_eq!(repeats, 229);
}
