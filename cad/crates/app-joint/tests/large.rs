//! Five hundred parts in a chain, in a grid and in a net.

mod common;
#[path = "common/clock.rs"]
mod clock;
use app_joint::*;
use common::made::*;
use common::*;

/// Pulls at something until it comes to rest and gives where it ended. `took` gets the time of every single step.
fn pull(a: &mut Assembly, d: &mut Drag, to: Vec3, took: &mut Vec<f64>) -> Dragged {
    for _ in 0..40 {
        let t = clock::now();
        let s = d.step(a, to);
        took.push(clock::now() - t);
        if s.rest || !s.ok { return s; }
    }
    panic!("it does not come to rest");
}
/// Pulls at one part in a circle that begins along `u` and turns towards `w`, everything holding all the time.
fn pulled(what: &str, a: &mut Assembly, c: CompId, [u, w]: [Vec3; 2], wide: f64, steps: usize, near_by: f64) {
    let p = a.world(c).at;
    let (mut d, mut took) = (Drag::new(c, p), vec![]);
    for i in 1..=steps {
        let t = i as f64 / steps as f64 * std::f64::consts::TAU;
        let s = pull(a, &mut d, p + (u * t.sin() + w * (1.0 - t.cos())) * wide, &mut took);
        assert!(s.ok && s.off < near_by, "{what}, step {i}: {s:?}");
        if i % 5 == 0 { holds(a, 1e-8, 1e-8, &format!("{what}, step {i}")); }
    }
    told(what, steps, took);
}
fn told(what: &str, steps: usize, mut took: Vec<f64>) {
    took.sort_by(f64::total_cmp);
    println!("{what}: {steps} places in {} steps of {:.2} ms, the longest {:.1}", took.len(), took[took.len() / 2], took[took.len() - 1]);
}
fn timed<T>(what: &str, f: impl FnOnce() -> T) -> T { let t = clock::now(); let r = f(); println!("{what}: {:.1} ms", clock::now() - t); r }

#[test]
fn a_chain() {
    let (mut a, tip) = chain(500, true);
    assert_eq!(a.components().len(), 500);
    assert_eq!(timed("chain, what is loose", || a.state()).free, 499);
    pulled("chain", &mut a, tip, [X, Y], 200.0, 40, 1e-3);
    // far away it hangs in one line
    let s = timed("chain, stretched", || { let mut d = Drag::new(tip, a.world(tip).at); let mut s = Dragged::default(); for _ in 0..60 { s = d.step(&mut a, v(2e4, 3e3, 0.0)); if s.rest && s.moved < 1e-3 { break; } } s });
    assert!(s.ok);
    holds(&a, 1e-7, 1e-7, "stretched");
    near(a.world(tip).at.norm(), 498.0 * 20.0, 1.0, "nearly all its length");
}

#[test]
fn a_grid() {
    let (mut a, c) = squares(25, 20);
    assert!(timed("grid, solved", || a.solve()).ok);
    assert_eq!(timed("grid, what is loose", || a.state()).free, 1);
    // out of place by up to half a mm, all at once
    let mut rnd = Rnd(5);
    for &c in &c[1..] { let p = a.world(c); a.set_world(c, Place { at: p.at + v(rnd.between(-0.5, 0.5), rnd.between(-0.5, 0.5), 0.0), ..p }).unwrap(); }
    assert!(timed("grid, shaken and solved", || a.solve()).ok);
    holds(&a, 1e-8, 1e-8, "the grid");
    // all of it folds with one plate. The first one stands still, so while every plate turns by `t` against the net, the net turns back
    let middle = |x: usize, y: usize, t: f64| { let d = 20.0 * 2f64.sqrt() * (20.0 + t).to_radians().cos(); let (s, c) = (-t).to_radians().sin_cos(); v(d * (x as f64 * c - y as f64 * s), d * (x as f64 * s + y as f64 * c), 0.0) };
    let at = |a: &Assembly, t: f64| for (i, &c) in c.iter().enumerate() { close(a.world(c).at, middle(i % 25, i / 25, t), 1e-6, "a plate by hand"); };
    let t0 = -a.joints()[0].now() / 2.0 - 20.0;
    assert!(t0.abs() < 1.0);
    at(&a, t0);
    let (mut d, mut took) = (Drag::new(c[499], a.world(c[499]).at), vec![]);
    // at 25 degrees all the holes are closed, and from there each could open again in two ways: past that, and back
    for i in (1..=25).chain((0..25).rev()) {
        let t = t0 + 1.2 * f64::from(i);
        let s = pull(&mut a, &mut d, middle(24, 19, t), &mut took);
        assert!(s.ok && s.off < 1e-6, "{i}: {s:?}");
        at(&a, t);
        if i % 10 == 0 { holds(&a, 1e-8, 1e-8, "folding"); }
    }
    told("grid", 50, took);
}

#[test]
fn a_net() {
    let (mut a, c) = net(25, 20);
    assert!(timed("net, solved", || a.solve()).ok);
    let mut rnd = Rnd(6);
    for &c in &c[1..] { let p = a.world(c); a.set_world(c, Place { at: p.at + rnd.vec(0.5), ..p }).unwrap(); }
    assert!(timed("net, shaken and solved", || a.solve()).ok);
    holds(&a, 1e-8, 1e-8, "the net");
    // up and towards the corner that stands still, for flat as it is it goes no further out
    let p = a.world(c[499]).at;
    pulled("net", &mut a, c[499], [Z, p / -p.norm()], 60.0, 40, 1e-2);
    // pulled outwards it stays about where it is, and does not take for ever
    let (mut d, mut took) = (Drag::new(c[499], a.world(c[499]).at), vec![]);
    for i in 1..=5 {
        let s = pull(&mut a, &mut d, p * (1.0 + 0.02 * f64::from(i)), &mut took);
        assert!(s.ok && a.world(c[499]).at.dist(p) < 15.0, "{i}: {s:?}");
        holds(&a, 1e-8, 1e-8, "a stretched net");
    }
    told("net, pulled where it cannot go", 5, took);
}
