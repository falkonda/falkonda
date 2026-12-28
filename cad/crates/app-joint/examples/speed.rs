//! How long things take. `cargo run --release --example speed`, and with a word behind `--` only the rows that have it.
//!
//! It is the time on one core. What other programs take of it in between does not count, but they still make it slower.

#[path = "../tests/common/clock.rs"]
mod clock;
#[path = "../tests/common/made.rs"]
mod made;
use app_joint::*;
use clock::now;

/// The lowest median and 99th percentile of several rounds, in ms: other programs only ever make it longer.
fn clock(rounds: usize, calls: usize, mut f: impl FnMut(usize)) -> (f64, f64) {
    let mut best = (f64::INFINITY, f64::INFINITY);
    for _ in 0..rounds {
        let mut t: Vec<f64> = (0..calls).map(|i| { let s = now(); f(i); now() - s }).collect();
        t.sort_by(f64::total_cmp);
        best = (best.0.min(t[calls / 2]), best.1.min(t[(calls * 99 / 100).min(calls - 1)]));
    }
    best
}
fn row(what: &str, a: &Assembly, t: (f64, f64)) { println!("{what:<46}{:>7}{:>7}{:>10.3}{:>10.3}", a.components().len(), a.joints().len(), t.0, t.1); }

/// Pulls a point of a component around a circle in space and back.
fn drag(what: &str, mut a: Assembly, c: CompId, wide: f64, rounds: usize) {
    if !a.solve().ok { println!("{what}: does not hold"); return; }
    let p = a.world(c).at;
    let mut d = Drag::new(c, p);
    let mut worst = 0.0f64;
    let n = 240;
    let t = clock(rounds, n, |i| {
        let t = i as f64 / n as f64 * std::f64::consts::TAU;
        let s = d.step(&mut a, p + Vec3::new(wide * t.sin(), wide * (1.0 - t.cos()), wide * 0.5 * (2.0 * t).sin()));
        assert!(s.ok);
        if s.off.is_finite() { worst = worst.max(s.off); }
    });
    row(what, &a, t);
}

fn main() {
    let only = std::env::args().nth(1).unwrap_or_default();
    println!("load {}", std::fs::read_to_string("/proc/loadavg").unwrap_or_default().trim());
    println!("{:<46}{:>7}{:>7}{:>10}{:>10}", "ms", "parts", "joints", "median", "99 %");
    let run = |w: &str| only.is_empty() || w.contains(&only);
    if run("drag an arm by its gripper") { let (a, c, _) = made::arm(); drag("drag an arm by its gripper", a, c[4], 60.0, 20); }
    if run("drag a tower of eleven four-bars") { let (a, c) = made::tower(); drag("drag a tower of eleven four-bars", a, c, 60.0, 8); }
    if run("drag a scissor lift") { let (a, c, _) = made::scissor(24); drag("drag a scissor lift", a, c, 60.0, 5); }
    if run("drag a platform on six legs") { let (a, c, _) = made::stewart(); drag("drag a platform on six legs", a, c, 30.0, 8); }
    if run("drag a chain of 100") { let (a, c) = made::chain(100, true); drag("drag a chain of 100", a, c, 100.0, 5); }
    if run("drag a chain of 500") { let (a, c) = made::chain(500, true); drag("drag a chain of 500", a, c, 100.0, 2); }
    if run("drag 500 plates in a grid") { let (a, c) = made::squares(25, 20); let l = c[c.len() - 1]; drag("drag 500 plates in a grid", a, l, 20.0, 1); }
    if run("drag a net of 500") { let (a, c) = made::net(25, 20); let l = c[c.len() - 1]; drag("drag a net of 500", a, l, 20.0, 1); }
    // everything else on the tower of 50 parts and 60 joints
    let (mut a, _) = made::tower();
    a.solve();
    let j = a.joints()[0].id;
    let v = a.joint(j).map_or(0.0, Joint::now);
    let other = |what: &str, calls: usize, f: &mut dyn FnMut(&mut Assembly, usize)| if run(what) { let mut b = a.clone(); let t = clock(5, calls, |i| f(&mut b, i)); row(what, &a, t); };
    other("solve, nothing to do", 40, &mut |a, _| assert!(a.solve().ok));
    other("solve, one motor set 1° further", 40, &mut |a, i| { a.set_drive(j, Some(v + (i % 10) as f64)).unwrap(); assert!(a.solve().ok); });
    other("take hold of a part", 40, &mut |a, _| { let c = a.components()[49].id; let p = a.world(c).at; assert!(Drag::new(c, p).step(a, p).ok); });
    other("what is loose", 40, &mut |a, _| assert!(a.state().free > 0));
    other("every way in words", 10, &mut |a, _| assert!(!a.ways().is_empty()));
    other("written down and read again", 40, &mut |a, _| assert!(Assembly::from_text(&a.to_text()).is_ok()));
    // from the base to the tip, first where the tip is and then far out of its reach
    let tip = |a: &Assembly, by: f64| { let (g, c) = (a.components()[0].id, a.components()[49].id); let f = a.world(c).frame().unwrap(); Kind::Ball.between(Connector::new(g, f.origin() * (1.0 + by), f.z(), f.x()), Connector::along(c, Vec3::ZERO, Vec3::Z)) };
    other("add a joint", 10, &mut |a, _| { let j = a.add(tip(a, 0.0)).unwrap(); a.remove_joint(j.id); });
    other("refuse a joint and say why", 5, &mut |a, _| assert!(a.add(tip(a, 5.0)).is_err()));
    let (arm, c, _) = made::arm();
    if run("reach for a place with an arm") { let t = clock(5, 40, |i| { let mut b = arm.clone(); assert!(b.reach(&Aim::new(c[4], Vec3::new(87.0, 0.0, 0.0), Vec3::new(200.0, 5.0 * i as f64, 100.0))).unwrap().ok); }); row("reach for a place with an arm", &arm, t); }
}
