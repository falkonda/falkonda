//! Our sums against answers that are published or follow from a formula.
use app_flow::cut::Cut;
use app_flow::flow::*;
use app_flow::grid::{EDGE, Grid, Row};
use app_flow::warm::{Takes, Warm};
use app_solve::cells::{Skin, made};
use std::f64::consts::PI;

fn see(what: &str, ours: f64, known: f64, most: f64) { println!("{what}: ours {ours:.5}, known {known:.5}, {:+.2} %", (ours / known - 1.0) * 100.0); assert!(std::env::var("SEE").is_ok() || (ours / known - 1.0).abs() <= most, "{what}: {ours} instead of {known}"); }
/// Marches until nothing changes any more: `size` over `speed` is the time that counts.
fn settle(f: &mut Flow, cfl: f64, speed: f64, size: f64, most: usize, tol: f64) -> usize {
    let clock = std::time::Instant::now();
    f.calm = true;
    let mut dt = 0.0;
    let mut last = 0.0;
    for n in 0..most {
        if n % 20 == 0 { let h = f.hurry().max(speed / size); dt = if n == 0 { 0.2 * cfl / h } else { cfl / h }; }
        let m = f.step(dt, None) * size / speed / speed;
        assert!(m.is_finite(), "blew up at step {n}");
        if n % 50 == 0 && std::env::var("TELL").is_ok() { println!("  {n}: dt {dt:.1e} moved {m:.1e} rounds {:?} {:.1} s", f.rounds, clock.elapsed().as_secs_f64()); }
        last = m;
        if n > 20 && m < tol { break; }
    }
    println!("  {:?} cells, {} steps, time {:.1}, still {last:.1e}, rounds {:?}, {:.2} s", f.grid.n(), f.steps, f.time * speed / size, f.rounds, clock.elapsed().as_secs_f64());
    f.steps
}

/// A box whose lid moves (Ghia, Ghia and Shin 1982; Botella and Peyret 1998 for the extremes at Re 1000).
#[test]
fn driven_cavity() {
    for (re, n, umin, vmax, vmin) in [(100.0, 40, -0.21404, 0.17957, -0.25380), (1000.0, 80, -0.3885698, 0.3769447, -0.5270771)] {
        // closer to the walls
        let bent: Vec<f64> = (0..=n).map(|i| { let t = i as f64 / n as f64; t - 0.1 * (t * 2.0 * PI).sin() }).collect();
        let g = Grid::new([Row::new(&bent), Row::even(0.0, 0.1, 1), Row::new(&bent)]);
        let cut = Cut::new(&g, &[], 0.0);
        let mut f = Flow::new(Setup { grid: &g, cut: &cut, sides: [W, W, Side::Slip, Side::Slip, W, Side::Wall([1.0, 0.0, 0.0])], kind: vec![], gates: vec![], nu: 1.0 / re, swirl: false });
        settle(&mut f, C, 1.0, 1.0, 6000, 1e-5);
        let m = EDGE + n / 2;
        // a parabola through the highest place
        let peak = |v: Vec<f64>| -> f64 { let (i, _) = v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap(); let (a, b, c) = (v[i - 1], v[i], v[i + 1]); b + (a - c) * (a - c) / (8.0 * (2.0 * b - a - c)) };
        let u: Vec<f64> = (EDGE..EDGE + n).map(|j| f.speed(0)[g.at([m, EDGE, j])] as f64).collect();
        let v: Vec<f64> = (EDGE..EDGE + n).map(|i| f.speed(2)[g.at([i, EDGE, m])] as f64).collect();
        see(&format!("cavity Re {re}: fastest back on the middle line"), -peak(u.iter().map(|u| -u).collect()), umin, 0.02);
        see(&format!("cavity Re {re}: fastest up"), peak(v.clone()), vmax, 0.02);
        see(&format!("cavity Re {re}: fastest down"), -peak(v.iter().map(|v| -v).collect()), vmin, 0.02);
    }
}

/// A round pipe across the cells: a thick wall with a bore.
fn pipe(r: f64, out: f64, z: [f64; 2]) -> Skin { made::warp([1, 96, 1], |q| { let (a, w) = (r + q[0] * (out - r), q[1] * 2.0 * PI); let w = if q[1] == 1.0 { 0.0 } else { w }; [a * w.cos(), a * w.sin(), z[0] + q[2] * (z[1] - z[0])] }) }
/// Water in a round pipe (Hagen and Poiseuille): the pressure it takes.
#[test]
fn round_pipe() {
    for n in [12usize, 24] {
        let (r, l) = (1.0, 24.0);
        let row = || Row::even(-1.1, 1.1, n);
        let g = Grid::new([row(), row(), Row::even(0.0, l, 48)]);
        let s = pipe(r, 2.0, [-1.0, l + 1.0]);
        let cut = Cut::new(&g, &[&s], 0.0);
        let w = Side::Wall([0.0; 3]);
        let mut f = Flow::new(Setup { grid: &g, cut: &cut, sides: [w, w, w, w, Side::In([0.0, 0.0, 1.0]), Side::Open], kind: vec![], gates: vec![], nu: 1.0 / 20.0, swirl: false });
        f.begin([0.0, 0.0, 1.0]);
        settle(&mut f, 1.0, 1.0, 1.0, 3000, 1e-4);
        let at = |k: usize| -> f64 { let (mut s, mut n) = (0.0, 0.0); for i in g.inside().filter(|i| i[2] == k) { let i = g.at(i); if f.live[i] && cut.body[i] == 0 { s += f.p[i] as f64; n += 1.0; } } s / n };
        let (a, b) = (EDGE + 28, EDGE + 44);
        let layer: Vec<usize> = g.inside().filter(|i| i[2] == a).map(|i| g.at(i)).collect();
        let q = f.flows(2, &layer);
        // pressure per length = 8 nu Q / (pi r^4)
        see(&format!("pipe with {n} cells across: pressure"), (at(a) - at(b)) / (g.row[2].c[b] - g.row[2].c[a]), 8.0 / 20.0 * q / (PI * r.powi(4)), 0.05);
        let top = g.inside().filter(|i| i[2] == a).map(|i| f.speed(2)[g.at(i)] as f64).fold(0.0, f64::max);
        see("  fastest in the middle", top, 2.0 * q / PI, 0.05);
    }
}

/// The flat walls of the box and nothing in it.
/// How many cells the fluid passes in one step.
const C: f64 = 5.0;
fn cfl() -> f64 { std::env::var("CFL").map_or(C, |v| v.parse().unwrap()) }
const W: Side = Side::Wall([0.0; 3]);
/// A step down into a channel twice as high (Gartling 1990, Re 800; Armaly 1983 and many sums for less): where the flow lies down again.
#[test]
fn step_down() { step(&[(100.0, 12.0, 2.922, 0.05), (400.0, 20.0, 8.237, 0.05)]); }
/// It hardly ever comes to rest, so this takes three minutes.
#[test]
#[ignore = "three minutes"]
fn step_down_fast() { step(&[(800.0, 30.0, 12.19, 0.05)]); }
fn step(list: &[(f64, f64, f64, f64)]) {
    // heights of the channel: 1, the upper half comes in with a parabola; Re = mean speed × twice the inlet's height / nu
    for &(re, long, known, most) in list {
        let nz = if re > 500.0 { 60 } else { 40 };
        // the first cells hold the step: a block one inlet height long
        let g = Grid::new([Row::even(-1.0, long / 2.0, (long * 12.0 * nz as f64 / 40.0) as usize + 24 * nz / 40), Row::even(0.0, 0.1, 1), Row::even(0.0, 1.0, nz)]);
        let s = made::block([-2.0, -1.0, -1.0], [0.0, 1.0, 0.5]);
        let cut = Cut::new(&g, &[&s], 0.0);
        let mut f = Flow::new(Setup { grid: &g, cut: &cut, sides: [Side::In([1.0, 0.0, 0.0]), Side::Open, Side::Slip, Side::Slip, W, W], kind: vec![], gates: vec![], nu: 1.0 / re, swirl: false });
        f.shape(0, |p| if p[2] > 0.5 { 6.0 * (p[2] - 0.5) * (1.0 - p[2]) * 4.0 } else { 0.0 });
        settle(&mut f, cfl(), 1.0, 1.0, if re > 500.0 { 4500 } else { 1500 }, if re > 500.0 { 2e-5 } else { 1e-4 });
        // along the floor: where the lowest speed turns forward
        let row = |i: usize| f.speed(0)[g.at([i, EDGE, EDGE])] as f64;
        let first = EDGE + 24 * nz / 40;
        let i = (first + 4..EDGE + g.n()[0]).find(|i| row(*i) < 0.0 && row(i + 1) >= 0.0).unwrap();
        let (a, b) = (row(i), row(i + 1));
        let x = g.row[0].f[i] + (g.row[0].f[i + 1] - g.row[0].f[i]) * -a / (b - a);
        see(&format!("step Re {re}: lies down again, in heights of the step"), x / 0.5, known, most);
    }
}

fn round(r: f64, y: [f64; 2]) -> Skin { made::warp([48, 1, 48], |q| { let p = [2.0 * q[0] - 1.0, 2.0 * q[2] - 1.0]; let m = p[0].abs().max(p[1].abs()); let l = p[0].hypot(p[1]); let k = if l == 0.0 { 0.0 } else { r * m / l }; [p[0] * k, y[0] + q[1] * (y[1] - y[0]), p[1] * k] }) }
fn wind(n: f64, box_: [f64; 6], half: [f64; 3], thin: bool) -> Grid {
    let want = |a: usize| app_flow::grid::Want { from: box_[2 * a], to: box_[2 * a + 1], planes: vec![(-half[a], 1.0), (half[a], 1.0)], near: vec![(-half[a], half[a])], body: (-half[a], half[a]), longest: 1.0, tight: false, grow: 0.08, least: 2 };
    let row = |a: usize| if a == 1 && thin { Row::even(0.0, 0.2, 1) } else { Row::new(&want(a).row(1.0 / n)) };
    Grid::new([row(0), row(1), row(2)])
}
/// A round rod across the wind. Re 40: steady (drag 1.52 to 1.54, Dennis and Chang; Fornberg). Re 100: it sheds whirls (drag 1.33 to 1.35, St 0.164 to 0.166).
#[test]
fn rod_across() {
    for (re, cd, n) in [(40.0, 1.53, 32.0), (100.0, 1.34, 32.0)] {
        let g = wind(n, [-15.0, 30.0, 0.0, 0.2, -20.0, 20.0], [0.5; 3], true);
        let s = round(0.5, [-1.0, 1.0]);
        let cut = Cut::new(&g, &[&s], 0.0);
        let mut f = Flow::new(Setup { grid: &g, cut: &cut, sides: [Side::In([1.0, 0.0, 0.0]), Side::Open, Side::Slip, Side::Slip, Side::Slip, Side::Slip], kind: vec![], gates: vec![], nu: 1.0 / re, swirl: false });
        // a little askew, so that it begins to shed
        f.begin([1.0, 0.0, if re > 50.0 { 0.2 } else { 0.0 }]);
        let clock = std::time::Instant::now();
        let dt = if re > 50.0 { 0.025 } else { 0.04 };
        let end = if re > 50.0 { 130.0 } else { 50.0 };
        let (mut drag, mut lift, mut t) = (vec![], vec![], vec![]);
        while f.time < end { f.step(if f.steps < 20 { dt * 0.2 } else { dt }, None); if f.time > end * 0.6 && f.steps % 4 == 0 { let [p, r] = f.force(); drag.push((p[0] + r[0]) * 2.0 / 0.2); lift.push((p[2] + r[2]) * 2.0 / 0.2); t.push(f.time); } }
        let mean = drag.iter().sum::<f64>() / drag.len() as f64;
        let (lo, hi) = (g.find([-1.0, 0.0, -1.0]), g.find([1.5, 0.0, 1.0]));
        println!("  {:?} cells, {} steps, {:.1} s; around it {:.4}, pressure {:.4} friction {:.4}", g.n(), f.steps, clock.elapsed().as_secs_f64(), f.force_around([lo[0], EDGE, lo[2]], [hi[0], EDGE + 1, hi[2]])[0] * 10.0, f.force()[0][0] * 10.0, f.force()[1][0] * 10.0);
        see(&format!("rod Re {re}: drag"), mean, cd, 0.05);
        if re > 50.0 {
            let ups: Vec<f64> = (1..lift.len()).filter(|i| lift[i - 1] < 0.0 && lift[*i] >= 0.0).map(|i| t[i]).collect();
            see("  whirls: Strouhal", (ups.len() - 1) as f64 / (ups[ups.len() - 1] - ups[0]), 0.165, 0.05);
        }
    }
}
fn ball(r: f64) -> Skin { made::warp([32; 3], |q| { let p = q.map(|v| 2.0 * v - 1.0); let m = p.iter().fold(0.0f64, |a, b| a.max(b.abs())); let l = p.iter().map(|v| v * v).sum::<f64>().sqrt(); if l == 0.0 { [0.0; 3] } else { p.map(|v| r * v * m / l) } }) }
/// A ball in the wind (Johnson and Patel 1999; Clift, Grace and Weber): drag 1.09 at Re 100, 0.775 at Re 200.
#[test]
fn ball_in_the_wind() {
    for (re, cd, n) in [(100.0, 1.09, 16.0), (200.0, 0.775, 20.0)] {
        let g = wind(n, [-6.0, 12.0, -6.0, 6.0, -6.0, 6.0], [0.5; 3], false);
        let s = ball(0.5);
        let cut = Cut::new(&g, &[&s], 0.0);
        let mut f = Flow::new(Setup { grid: &g, cut: &cut, sides: [Side::In([1.0, 0.0, 0.0]), Side::Open, Side::Slip, Side::Slip, Side::Slip, Side::Slip], kind: vec![], gates: vec![], nu: 1.0 / re, swirl: false });
        f.begin([1.0, 0.0, 0.0]);
        settle(&mut f, C, 1.0, 1.0, 400, 1e-3);
        let [p, r] = f.force();
        let (lo, hi) = (g.find([-1.0; 3]), g.find([1.5, 1.0, 1.0]));
        println!("  around it {:.4}, pressure {:.4} friction {:.4}", f.force_around(lo, hi)[0] * 8.0 / PI, p[0] * 8.0 / PI, r[0] * 8.0 / PI);
        see(&format!("ball Re {re}: drag"), (p[0] + r[0]) * 8.0 / PI, cd, 0.05);
    }
}

const AIR: Takes = Takes { leads: 1.0 / 0.71, stores: 1.0 };
/// A thin warm plate along the wind (Pohlhausen): Nu = 0.664 Re^½ Pr^⅓, and its friction (Blasius) 1.328 / Re^½.
#[test]
fn warm_plate() {
    let re = 10000.0;
    let nu = 1.0 / re;
    let planes = |n: usize, first: f64, grow: f64, to: f64| { let (mut v, mut h) = (vec![0.0], first); while v.len() < n * 10 && v[v.len() - 1] < to { v.push(v[v.len() - 1] + h); h *= grow; } v };
    // the plate from 0 to 1 is the floor; before it the floor is a mirror
    let up = planes(60, 0.0015, 1.08, 1.5);
    let mut x: Vec<f64> = planes(60, 0.004, 1.15, 1.0).iter().rev().map(|v| -v).collect();
    x.extend(planes(60, 0.004, 1.06, 0.45).iter().skip(1));
    let last = x[x.len() - 1];
    x.extend((1..=24).map(|i| last + (1.0 - last) * i as f64 / 24.0));
    let g = Grid::new([Row::new(&x), Row::even(0.0, 0.1, 1), Row::new(&up)]);
    let cut = Cut::new(&g, &[], 0.0);
    let mut f = Flow::new(Setup { grid: &g, cut: &cut, sides: [Side::In([1.0, 0.0, 0.0]), Side::Open, Side::Slip, Side::Slip, Side::Slip, Side::Open], kind: vec![], gates: vec![], nu, swirl: false });
    f.wall_on(4, |p| p[0] > 0.0);
    f.begin([1.0, 0.0, 0.0]);
    settle(&mut f, C, 1.0, 1.0, 400, 1e-3);
    restless(&mut f, 0.018);
    let rub: f64 = g.inside().filter(|q| q[2] == EDGE && g.row[0].c[q[0]] > 0.0).map(|q| nu * f.mid(g.at(q))[0] / (0.5 * g.row[2].wide(EDGE)) * g.row[0].wide(q[0])).sum();
    // a plate that ends rubs a little more than an endless one (Kuo)
    see("plate: friction", rub * 2.0, 1.328 / re.sqrt() + 4.12 / re, 0.05);
    let mut w = Warm::new(app_flow::warm::Setup { grid: &g, cut: &cut, fluid: Takes { leads: AIR.leads * nu, stores: 1.0 }, bodies: &[], joint: 0.0, fresh: 0.0, makes: vec![0.0; g.all], kept: vec![], walls: [None, None, None, None, Some(1.0), None], quick: true }, &f);
    w.wall_only(|p| p[0] > 0.0);
    for k in 0..60 { let m = w.step(0.1, &f); if k % 10 == 0 { println!("  heat {k}: moved {:.1e}, {} rounds, {:.3}", m, w.rounds, w.wall(4) / 0.1 / (AIR.leads * nu)); } }
    see("plate: heat", w.wall(4) / 0.1 / (AIR.leads * nu), 0.664 * re.sqrt() * 0.71f64.cbrt(), 0.05);
}
/// Air in a box with a warm and a cold side (de Vahl Davis 1983): it turns by itself, and this much heat goes over.
#[test]
fn warm_side_cold_side() {
    for (ra, n, known) in [(1e4, 32, 2.243), (1e6, 64, 8.800)] {
        let bent: Vec<f64> = (0..=n).map(|i| { let t = i as f64 / n as f64; t - 0.12 * (t * 2.0 * PI).sin() }).collect();
        let g = Grid::new([Row::new(&bent), Row::even(0.0, 0.1, 1), Row::new(&bent)]);
        let cut = Cut::new(&g, &[], 0.0);
        // speed counted so that it is about one: nu = sqrt(Pr / Ra)
        let nu = (0.71 / ra as f64).sqrt();
        let mut f = Flow::new(Setup { grid: &g, cut: &cut, sides: [W, W, Side::Slip, Side::Slip, W, W], kind: vec![], gates: vec![], nu, swirl: false });
        let mut w = Warm::new(app_flow::warm::Setup { grid: &g, cut: &cut, fluid: Takes { leads: nu / 0.71, stores: 1.0 }, bodies: &[], joint: 0.0, fresh: 0.0, makes: vec![0.0; g.all], kept: vec![], walls: [Some(0.5), Some(-0.5), None, None, None, None], quick: true }, &f);
        let clock = std::time::Instant::now();
        let mut dt = 0.02;
        let mut old = 0.0;
        for k in 0..6000 { if k % 50 == 49 { dt = (1.0 / f.hurry().max(1.0)).min(0.05); let q = w.wall(0); if (q / old - 1.0f64).abs() < 1e-5 && (w.wall(1) / q + 1.0).abs() < 1e-3 { break; } old = q; } f.step(dt, Some((&w.now, [0.0, 0.0, 1.0]))); w.step(dt, &f); }
        println!("  {} steps, time {:.0}, {:.1} s, cold side {:.4}", f.steps, f.time, clock.elapsed().as_secs_f64(), -w.wall(1) / 0.1 / (nu / 0.71));
        see(&format!("box Ra {ra:.0e}: heat"), w.wall(0) / 0.1 / (nu / 0.71), known, 0.03);
    }
}
/// Where a flow is restless: for looking, not a check.
fn restless(f: &mut Flow, dt: f64) {
    for c in [0, 2] {
        let a = f.speed(c).to_vec();
        f.step(dt, None);
        let mut l: Vec<(f32, usize)> = f.speed(c).iter().zip(&a).enumerate().map(|(i, (x, y))| ((x - y).abs(), i)).collect();
        l.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (d, i) in l.iter().take(6) { println!("  {c}: {d:.1e} at {:.3?} speed {:.4}", f.place(*i), f.speed(c)[*i]); }
    }
}
