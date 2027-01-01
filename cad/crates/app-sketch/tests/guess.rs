//! Guessing what was meant by rough drawings.

mod common;
use common::*;
use std::time::Duration;

fn said(l: &[Guess]) -> String {
    let mut l: Vec<&str> = l.iter().map(|g| g.say.english()).collect();
    l.sort();
    l.join(", ")
}
/// Adds what was guessed. None of it may be refused, repeat something or clash. Gives how many freedoms are left.
#[track_caller]
fn take(s: &mut Sketch, l: &[Guess]) -> usize {
    for g in l { holds(s.add(g.kind)); }
    let t = s.state();
    assert!(t.extra.is_empty() && t.clash.is_none(), "guesses repeat or clash: {t:?}");
    t.free
}
fn ring(s: &mut Sketch, p: [(f64, f64); 4]) -> [EntityId; 4] {
    let p = p.map(|(x, y)| s.add_point(at(x, y)).unwrap());
    [0, 1, 2, 3].map(|i| s.line(p[i], p[(i + 1) % 4]).unwrap())
}

#[test]
fn guessing_by_hand() {
    let mut s = Sketch::new();
    let l = ring(&mut s, [(0.4, 0.3), (80.0, 1.6), (81.5, 42.0), (-0.7, 40.5)]);
    let g = s.guess(&l, None);
    assert_eq!(said(&g), "Level, Level, Upright, Upright", "rough rectangle");
    assert_eq!(take(&mut s, &g), 4);

    // three loose lines: the first end meets the origin
    let mut s = Sketch::new();
    let l = [([0.0, 0.2], [60.0, -0.4]), ([60.3, 0.0], [59.8, 41.0]), ([60.0, 41.2], [-0.3, 40.6])].map(|(a, b)| s.line(a, b).unwrap());
    let g = s.guess(&l, Some(1.0));
    assert_eq!(said(&g), "Joined, Joined, Joined, Level, Level, Upright");
    take(&mut s, &g);

    let mut s = Sketch::new();
    let [a, b, c, d] = [(20.0, 10.0), (70.0, 10.5), (70.4, 30.0), (20.3, 30.2)].map(|(x, y)| s.add_point(at(x, y)).unwrap());
    let l = [s.line(a, b).unwrap(), s.arc([70.0, 20.2], b, c).unwrap(), s.line(c, d).unwrap(), s.arc([20.0, 20.0], d, a).unwrap()];
    let g = s.guess(&l, None);
    assert!(g.iter().filter(|g| matches!(g.kind, K::Tangent(..))).count() == 4 && g.iter().any(|g| matches!(g.kind, K::Level(_))), "rough slot: {}", said(&g));
    assert!(take(&mut s, &g) <= 4, "the rough slot is still loose");

    let mut s = Sketch::new();
    let [_, b, c] = [([20.0, 20.0], 6.0), ([60.0, 20.0], 6.1), ([60.2, 20.1], 11.0)].map(|(c, r)| s.circle(c, r).unwrap());
    let g = s.guess(&[b, c], None);
    assert_eq!(said(&g), "Same centre, Same size");
    take(&mut s, &g);

    let mut s = Sketch::new();
    s.line([0.0, 5.0], [60.0, 25.0]).unwrap();
    let b = s.circle([22.0, 23.6], 10.6).unwrap();
    let g = s.guess(&[b], None);
    assert_eq!(said(&g), "Tangent", "a circle beside a line");
    take(&mut s, &g);

    let mut s = Sketch::new();
    let l = ring(&mut s, [(5.0, 5.0), (60.0, 40.0), (36.0, 78.5), (-19.0, 43.0)]);
    let g = s.guess(&l, None);
    assert_eq!(g.iter().filter(|g| matches!(g.kind, K::Square(..))).count(), 3, "slanted rectangle: {}", said(&g));
    assert_eq!(take(&mut s, &g), 5);

    let mut s = Sketch::new();
    let l = [([0.5, 40.0], [60.0, 52.0]), ([100.0, 0.0], [130.0, 50.0])].map(|(a, b)| s.line(a, b).unwrap());
    assert_eq!(s.guess(&l, None), [], "nothing was meant");
    assert_eq!(s.guess(&[], None), []);
    assert_eq!(s.guess(&[EntityId::new(99), X], Some(f64::NAN)), []);
}

#[test]
fn guessing_at_random() {
    let (mut r, mut n) = (Rnd(318399312), 0);
    for _ in 0..40 {
        let mut s = clutter(&mut r, 3);
        assert!(s.solve().ok);
        for i in 1..s.points().len() as u32 {
            let p = PointId::new(i);
            let q = pt(&s, p) + at(r.between(-0.15, 0.15), r.between(-0.15, 0.15));
            s.move_point(p, q).unwrap();
        }
        let mut s = only(&s, &[]);
        let before = s.clone();
        let ids: Vec<EntityId> = s.entities().iter().map(|e| e.id).collect();
        let g = s.guess(&ids, None);
        assert_eq!(s, before, "guess changed the sketch");
        // the same in small bites
        let mut job = GuessJob::new(&s, &ids, None);
        let mut at = 0.0;
        while job.result().is_none() { let now = job.step(Duration::ZERO); assert!(now > at && now <= 1.0); at = now; }
        assert_eq!(job.result(), Some(&g[..]));
        assert_eq!(job.step(Duration::ZERO), 1.0);
        let free = s.state().free;
        assert!(take(&mut s, &g) < free || g.is_empty(), "guesses hold nothing");
        n += g.len();
        assert!(moved(&before, &s) < 0.06 * 120.0, "guesses move the sketch by {}", moved(&before, &s));
    }
    println!("{n} guesses in 40 rough sketches");
    assert_eq!((n, r.0), (142, 1720385454), "not the guesses of the first version");
}
