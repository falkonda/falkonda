//! Against answers that others have published.
use app_lighter::grow::*;

/// A flat plate of `n` boxes, one mm each, 1 N/mm², as the papers have it. `power` 3, no clear edges.
fn plate(n: [usize; 2], held: Vec<([f64; 2], [f64; 2])>, forces: Vec<([f64; 2], [f64; 2])>, gone: impl Fn(usize, usize) -> bool, wall: f64) -> Setup {
    let big = n.map(app_lighter::multi::even);
    let mut fill = vec![0.0; big[0] * big[1]];
    for y in 0..n[1] { for x in 0..n[0] { if !gone(x, y) { fill[x + big[0] * y] = 1.0; } } }
    let boxes = Boxes { from: [0.0; 3], h: [1.0; 3], n: [big[0], big[1], 1], fill };
    let field = Field { axis: 2, from: 0, to: 1, stays: vec![false; big[0] * big[1]] };
    let both = |p: [f64; 2]| [[p[0], p[1], 0.0], [p[0], p[1], 1.0]];
    let mut h: Vec<Held> = held.into_iter().flat_map(|(p, k)| both(p).map(|at| Held { at, k: [[k[0] * 500.0, 0.0, 0.0], [0.0, k[1] * 500.0, 0.0], [0.0; 3]] })).collect();
    // nothing holds a plate sideways in the papers
    h.push(Held { at: [n[0] as f64 / 2.0, n[1] as f64 / 2.0, 0.5], k: [[0.0; 3], [0.0; 3], [0.0, 0.0, 1e-3]] });
    for x in 0..=n[0] { for y in 0..=n[1] { h.push(Held { at: [x as f64, y as f64, 0.0], k: [[0.0; 3], [0.0; 3], [0.0, 0.0, 1e-4]] }); } }
    let forces = forces.into_iter().flat_map(|(p, f)| both(p).map(|at| (at, [f[0] / 2.0, f[1] / 2.0, 0.0]))).collect();
    Setup { boxes, fields: vec![field], pulls: vec![Pull { forces, weight: [0.0; 3], counts: 1.0 }], held: h, e: 1.0, nu: 0.3, wall }
}
fn show(s: &Shape, n: [usize; 2], big: usize) { for y in (0..n[1]).rev().step_by(4) { println!("{}", (0..n[0]).step_by(2).map(|x| { let v = s.hard[0][x + big * y]; if v > 0.75 { '#' } else if v > 0.4 { '+' } else if v > 0.15 { '.' } else { ' ' } }).collect::<String>()); } }
/// One force over the sides of three boxes.
fn three(at: impl Fn(f64) -> [f64; 2], way: [f64; 2]) -> Vec<([f64; 2], [f64; 2])> { [(0.0, 1.0), (1.0, 2.0), (2.0, 2.0), (3.0, 1.0)].map(|(t, w)| (at(t), way.map(|v| v * w / 6.0))).into() }

/// Works one out, shows it, and gives the force times the movement. Everything that is left has a clear edge.
fn best(name: &str, set: Setup, n: [usize; 2], share: f64) -> f64 {
    let big = set.boxes.n[0];
    let t = std::time::Instant::now();
    let s = Grow::new(set, Way { bends: false, sharp: true, rounds: 80, power: 3.0, eps: 2e-3 }).run(share, None, &mut |_, _| true).unwrap();
    show(&s, n, big);
    println!("{name}: {:.2}, {:.3} left, {:.1} s", s.gives[0], s.left, t.elapsed().as_secs_f64());
    let grey = s.hard[0].iter().filter(|v| **v > 0.1 && **v < 0.9).count() as f64 / s.hard[0].iter().filter(|v| **v >= 0.9).count() as f64;
    assert!((s.left - share).abs() < 0.01 && grey < 0.15, "{} {grey}", s.left);
    s.gives[0]
}
fn side(x: f64, l: usize, k: [f64; 2]) -> Vec<([f64; 2], [f64; 2])> { (0..=l).map(move |y| ([x, y as f64], k)).collect() }
/// Biyikli and To, "Proportional topology optimization", 2015, have 35 % left too. Theirs keep a little grey at the edges, so ours may be
/// somewhat better, but not by much, and never worse.
fn as_published(name: &str, got: f64, known: f64) { println!("{name}: published {known}, {:+.1} %", (got / known - 1.0) * 100.0); assert!(got < 1.01 * known && got > 0.93 * known, "{got} {known}"); }

#[test]
fn beam_on_two_supports() {
    let mut held = side(0.0, 40, [1.0, 0.0]);
    held.push(([120.0, 0.0], [0.0, 1.0]));
    as_published("beam", best("beam", plate([120, 40], held, three(|t| [t, 40.0], [0.0, -1.0]), |_, _| false, 2.0), [120, 40], 0.35), 266.61);
}
#[test]
fn cantilever() { as_published("cantilever", best("cantilever", plate([120, 60], side(0.0, 60, [1.0, 1.0]), three(|t| [120.0, 28.5 + t], [0.0, -1.0]), |_, _| false, 2.0), [120, 60], 0.35), 88.54); }
#[test]
fn bracket_like_an_l() {
    let held = (0..=40).map(|x| ([x as f64, 100.0], [1.0, 1.0])).collect();
    as_published("bracket", best("bracket", plate([100, 100], held, three(|t| [97.0 + t, 40.0], [0.0, -1.0]), |x, y| x >= 40 && y >= 40, 2.0), [100, 100], 0.35), 235.25);
}
/// Michell, 1904: a force in the middle between two fixed supports, with room above, needs bars that weigh (1/2 + π/4) P L / stress.
/// So with the volume V the movement times the force is at least ((1/2 + π/4) P L)² / (E V), and only endlessly many thin bars get there.
#[test]
fn bridge() {
    let n = [120, 66];
    let feet = (0..=3).flat_map(|x| [[x as f64, 0.0], [120.0 - x as f64, 0.0]]).map(|p| (p, [1.0, 1.0])).collect();
    let share = 0.15;
    let got = best("bridge", plate(n, feet, three(|t| [58.5 + t, 0.0], [0.0, -1.0]), |_, _| false, 2.0), n, share);
    let long = 117.0;
    let least = ((0.5 + std::f64::consts::FRAC_PI_4) * long).powi(2) / (share * (n[0] * n[1]) as f64);
    println!("bridge: least possible {least:.2}, {:+.1} %", (got / least - 1.0) * 100.0);
    assert!(got > least && got < 1.3 * least);
}
