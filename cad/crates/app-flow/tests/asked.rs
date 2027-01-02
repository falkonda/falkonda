//! Whole questions, as the window asks them, against what is known.
use app_flow::P;
use app_flow::run::*;
use app_flow::warm::Takes;
use app_solve::cells::{Skin, made};
use std::f64::consts::PI;

fn see(what: &str, ours: f64, known: f64, most: f64) { println!("{what}: ours {ours:.5}, known {known:.5}, {:+.2} %", (ours / known - 1.0) * 100.0); assert!(std::env::var("SEE").is_ok() || (ours / known - 1.0).abs() <= most, "{what}: {ours} instead of {known}"); }
const STEEL: Takes = Takes { leads: 50.0, stores: 3.9e6 };
fn solid(skin: Skin) -> Solid { Solid { skin, takes: STEEL, watt: 0.0, kept: None, shines: 0.0, shown: false } }
fn ball(r: f64, n: usize) -> Skin { made::warp([n; 3], |q| { let p = q.map(|v| 2.0 * v - 1.0); let m = p.iter().fold(0.0f64, |a, b| a.max(b.abs())); let l = p.iter().map(|v| v * v).sum::<f64>().sqrt(); if l == 0.0 { [0.0; 3] } else { p.map(|v| r * v * m / l) } }) }
fn pipe(r: f64, out: f64, z: [f64; 2]) -> Skin { made::warp([1, 96, 1], |q| { let (a, w) = (r + q[0] * (out - r), if q[1] == 1.0 { 0.0 } else { q[1] * 2.0 * PI }); [a * w.cos(), a * w.sin(), z[0] + q[2] * (z[1] - z[0])] }) }
fn ring(mid: P, r: f64, axis: usize) -> Vec<P> { (0..48).map(|i| { let a = i as f64 / 48.0 * 2.0 * PI; let mut p = mid; p[(axis + 1) % 3] += r * a.cos(); p[(axis + 2) % 3] += r * a.sin(); p }).collect() }
fn cells(n: f64) -> f64 { std::env::var("CELLS").map_or(n, |v| v.parse().unwrap()) }
fn go(ask: &Ask) -> Answer {
    let mut last = 0.0;
    let a = run(ask, &mut |p| { if p > last + 0.2 { last = p; } true }).unwrap_or_else(|e| panic!("{e:?}"));
    println!("  {:?} = {} cells of {:.2} mm, {} steps, {:.1} s, Re {:.0}, whirls {}, sways {:.3?}, leaves {:.3} W, force {:.4?}, mouths {:.4?}", a.grid.n(), a.cells, a.finest, a.steps, a.seconds, a.re, a.whirls, a.sway, a.leaves, a.force, a.mouths);
    a
}
fn drag(a: &Answer, w: P, s: Stuff, area: f64) -> f64 { let v2: f64 = w.iter().map(|v| v * v).sum(); (0..3).map(|c| (a.force[0][c] + a.force[1][c]) * w[c]).sum::<f64>() / v2.sqrt() / (0.5 * s.density * v2 * area * 1e-6) }
fn windy(skin: Skin, w: P, stuff: Stuff, n: f64) -> Answer { go(&Ask { solids: &[solid(skin)], mouths: &[], place: Where::Around(w), stuff, fresh: 20.0, spots: &[], down: [0.0, 0.0, -1.0], cells: cells(n) }) }

#[test]
fn slow_ball_askew() {
    // Re 100 in a thick fluid, from an odd direction
    let s = Stuff { nu: 1e-4, ..Stuff::air(20.0) };
    let w = [0.6, 0.64, 0.48];
    let a = windy(ball(5.0, 24), w, s, 40_000.0);
    see("ball Re 100, wind askew: drag", drag(&a, w, s, PI * 25.0), 1.09, 0.05);
}
#[test]
fn cube_in_the_wind() {
    let st = Stuff::air(20.0);
    let w = [10.0, 0.0, 0.0];
    let a = windy(made::block([-25.0; 3], [25.0; 3]), w, st, 40_000.0);
    let c = |x: f64| { let mut s = 0.0; for i in 0..20 { for j in 0..20 { s += a.press_at([x * 25.0, -23.75 + 2.5 * i as f64, -23.75 + 2.5 * j as f64], [x, 0.0, 0.0]).unwrap(); } } s / 400.0 / (0.5 * st.density * 100.0) };
    println!("  pressure in front {:.3}, behind {:.3}, side {:.3}", c(-1.0), c(1.0), a.press_at([0.0, 25.0, 0.0], [0.0, 1.0, 0.0]).unwrap() / 0.5 / st.density / 100.0);
    see("cube, face to the wind: drag", drag(&a, w, st, 2500.0), 1.05, 0.12);
}
#[test]
fn ball_in_the_wind() {
    let s = Stuff::air(20.0);
    let w = [0.0, 6.0, 0.0];
    let a = windy(ball(25.0, 32), w, s, 40_000.0);
    see("ball Re 20,000: drag", drag(&a, w, s, PI * 625.0), 0.44, 0.25);
}
#[test]
fn disc_in_the_wind() {
    let s = Stuff::air(20.0);
    let w = [0.0, 0.0, -10.0];
    let a = windy(made::block([-25.0, -25.0, -1.0], [25.0, 25.0, 1.0]), w, s, 40_000.0);
    see("square plate across the wind: drag", drag(&a, w, s, 2500.0), 1.17, 0.15);
}
fn through(re: f64, long: f64, n: f64) -> (Answer, f64, Stuff) {
    let s = Stuff::water(20.0);
    let d = 0.01;
    let v = re * s.nu / d;
    let m = [Mouth { rim: ring([0.0, 0.0, 0.0], 5.0, 2), along: [0.0, 0.0, -1.0], does: Does::In(v * PI * d * d / 4.0) }, Mouth { rim: ring([0.0, 0.0, long], 5.0, 2), along: [0.0, 0.0, 1.0], does: Does::Out }];
    (go(&Ask { solids: &[solid(pipe(5.0, 7.0, [0.0, long]))], mouths: &m, place: Where::Through, stuff: s, fresh: 20.0, spots: &[], down: [0.0, 0.0, -1.0], cells: cells(n) }), v, s)
}
fn falls(a: &Answer, z: [f64; 2]) -> f64 { let p = |z: f64| (0..16).map(|i| { let w = i as f64 / 16.0 * 2.0 * PI; a.press_at([3.0 * w.cos(), 3.0 * w.sin(), z], [0.0; 3]).unwrap() }).sum::<f64>() / 16.0; (p(z[0]) - p(z[1])) / (z[1] - z[0]) * 1e3 }
#[test]
fn water_in_a_pipe() {
    let (a, v, s) = through(500.0, 400.0, 40_000.0);
    see("pipe Re 500: pressure per metre", falls(&a, [300.0, 380.0]), 32.0 * s.nu * s.density * v / 1e-4, 0.05);
}
#[test]
fn fast_water_in_a_pipe() {
    // Blasius for smooth pipes
    for re in [10_000.0, 50_000.0f64] { let (a, v, s) = through(re, 300.0, 40_000.0); see(&format!("pipe Re {re}: pressure per metre"), falls(&a, [200.0, 280.0]), 0.3164 / re.powf(0.25) / 0.01 * 0.5 * s.density * v * v, 0.2); }
}
/// A box with a fan in one wall, a hole in the other, and something warm in it.
fn case(fan: Does, watt: f64, n: f64) -> Answer {
    // walls 2 mm: 100 x 80 x 40 outside, round holes of 30 mm at both ends
    let wall = |x0: f64, x1: f64| { let mut s = made::warp([1, 1, 64], |q| { // a square plate with a round hole: from the rim of the hole to the outline
        let a = if q[2] == 1.0 { 0.0 } else { q[2] * 2.0 * PI };
        let (c, n) = (a.cos(), a.sin());
        let far = (40.0 / c.abs().max(1e-9)).min(20.0 / n.abs().max(1e-9));
        let r = 15.0 + q[1] * (far - 15.0);
        [x0 + q[0] * (x1 - x0), r * c, r * n + 20.0]
    }); if s.volume() < 0.0 { for t in &mut s.tri { t.swap(1, 2); } } s };
    let b = |a: P, c: P| made::block(a, c);
    let mut l: Vec<Solid> = vec![b([-48.0, -40.0, 0.0], [48.0, 40.0, 2.0]), b([-48.0, -40.0, 38.0], [48.0, 40.0, 40.0]), b([-48.0, -40.0, 2.0], [48.0, -38.0, 38.0]), b([-48.0, 38.0, 2.0], [48.0, 40.0, 38.0]), wall(-50.0, -48.0), wall(48.0, 50.0)].into_iter().map(|s| Solid { takes: Takes { leads: 0.2, stores: 1.5e6 }, ..solid(s) }).collect();
    l.push(Solid { skin: b([-10.0, -10.0, 2.0], [10.0, 10.0, 8.0]), takes: Takes { leads: 150.0, stores: 2.4e6 }, watt, kept: None, shines: 0.0, shown: false });
    let s = Stuff::air(25.0);
    let m = [Mouth { rim: ring([-49.0, 0.0, 20.0], 15.0, 0), along: [1.0, 0.0, 0.0], does: fan }, Mouth { rim: ring([49.0, 0.0, 20.0], 15.0, 0), along: [1.0, 0.0, 0.0], does: Does::Out }];
    let m = if matches!(fan, Does::Fan(q, _) if q > 0.0) { &m[..] } else { &m[1..] };
    go(&Ask { solids: &l, mouths: m, place: Where::Case, stuff: s, fresh: 25.0, spots: &[], down: [0.0, 0.0, -1.0], cells: cells(n) })
}
#[test]
fn a_fan_cools_a_case() {
    let q = 5.0 / 3600.0;
    let a = case(Does::Fan(q, None), 1.0, 40_000.0);
    let s = Stuff::air(25.0);
    // what goes in comes out, and takes the heat along
    see("air that leaves", a.mouths[1].0, q, 0.08);
    see("heat the air carries away", a.leaves, 1.0, 0.05);
    println!("  through the hole {:.2} W", a.mouths[1].2 * s.density * s.stores * q);
    println!("  chip {:.1} °C above the air", a.warm_at([0.0, 0.0, 5.0], Some(6)).unwrap());
}
#[test]
fn warm_cube_in_still_air() {
    // a cube of 50 mm kept 40 °C warmer (Yovanovich 1987, with the root of its surface as length)
    let s = Stuff::air(45.0);
    let l = [Solid { kept: Some(65.0), ..solid(made::block([-25.0; 3], [25.0; 3])) }];
    let a = go(&Ask { solids: &l, mouths: &[], place: Where::Case, stuff: s, fresh: 25.0, spots: &[], down: [0.0, 0.0, -1.0], cells: cells(40_000.0) });
    let pr = s.nu * s.density * s.stores / s.leads;
    let l = (6.0f64 * 0.0025).sqrt();
    let ra = 9.81 * s.grows * 40.0 * l.powi(3) / s.nu / (s.nu / pr);
    let nu = 3.388 + 0.951 * 0.67 * ra.powf(0.25) / (1.0 + (0.492 / pr).powf(9.0 / 16.0)).powf(4.0 / 9.0);
    see("warm cube: W", a.gives[0], nu * s.leads / l * 6.0 * 0.0025 * 40.0, 0.12);
}
/// A black plate hung up in still air gives off as much by rays as the law of Stefan and Boltzmann says.
#[test]
fn rays() {
    let l = [Solid { kept: Some(65.0), shines: 1.0, ..solid(made::block([-25.0; 3], [25.0; 3])) }];
    let bare = [Solid { shines: 0.0, ..l[0].clone() }];
    let w = |l: &[Solid]| go(&Ask { solids: l, mouths: &[], place: Where::Case, stuff: Stuff::air(45.0), fresh: 25.0, spots: &[], down: [0.0, 0.0, -1.0], cells: 4000.0 }).gives[0];
    let law = 5.67e-8 * (338.15f64.powi(4) - 298.15f64.powi(4)) * 6.0 * 0.0025;
    see("black cube: W of rays", w(&l) - w(&bare), law, 0.05);
}

/// A pipe with both ends open, and only one of them named: the other end is where it says, not somewhere in front of it.
#[test]
fn an_end_that_was_forgotten_is_shown() {
    // the way out is a hole that is not there, so only the far end is left
    for (z, s) in [(0.0, -1.0), (60.0, 1.0)] {
        let m = [Mouth { rim: ring([0.0, 0.0, z], 6.0, 2), along: [0.0, 0.0, s], does: Does::In(1e-5) }];
        let solids = [solid(pipe(6.0, 8.0, [0.0, 60.0]))];
        let e = run(&Ask { solids: &solids, mouths: &m, place: Where::Through, stuff: Stuff::water(20.0), fresh: 20.0, spots: &[], down: [0.0, 0.0, -1.0], cells: 9000.0 }, &mut |_| true).err();
        let Some(No::Leaks(p)) = e else { panic!("{e:?}") };
        assert!((p[2] - (60.0 - z)).abs() < 3.0 && p[0].hypot(p[1]) < 6.0, "{z}: {p:?}");
    }
}
