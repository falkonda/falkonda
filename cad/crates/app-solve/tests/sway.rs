//! How things swing by themselves, and when thin ones give way, against published answers.
use app_solve::cells::{Cells, P, Skin, made};
use app_solve::strength::*;
use app_solve::sway::{Ways, gives_way, swings};
use app_solve::system::Grip;
use std::f64::consts::PI;

const STEEL: Stuff = Stuff { e: 200000.0, nu: 0.3, density: 8.0, leads: 50.0, grows: 12.0 };
fn on(body: usize, faces: &[u32]) -> Vec<Faces> { vec![Faces { body, faces: faces.to_vec() }] }
fn see(what: &str, ours: f64, known: f64, most: f64) { println!("{what}: ours {ours:.4}, known {known:.4}, {:+.2} %", (ours / known - 1.0) * 100.0); assert!(std::env::var("SEE").is_ok() || (ours / known - 1.0).abs() <= most, "{what}: {ours} instead of {known}"); }
fn held(body: usize, faces: &[u32], grip: Grip) -> Hold { Hold { on: on(body, faces), grip } }
fn swing(solids: &[Solid], cell: [f64; 3], holds: &[Hold], want: usize, then: impl Fn(&Ways)) {
    let cells: Vec<Cells> = solids.iter().map(|s| { let (a, b) = s.skin.bounds(); let n: [usize; 3] = std::array::from_fn(|k| ((b[k] - a[k]) / cell[k]).round().max(1.0) as usize); Cells::on(&s.skin, a, std::array::from_fn(|k| (b[k] - a[k]) / n[k] as f64), n) }).collect();
    let task = Task { solids, cells: &cells, holds, loads: &[], touches: &[], screws: &[], calm: CALM };
    let t = std::time::Instant::now();
    let mut rounds = 0;
    let w = swings(&task, None, want, 1e-5, &mut |_| { rounds += 1; true }).unwrap();
    println!("  {} cells, {rounds} rounds, {:.2} s, free {}, {:?}", cells.iter().map(|c| c.elems.len()).sum::<usize>(), t.elapsed().as_secs_f64(), w.free, w.ways.iter().map(|w| ((w.much * 1000.0).round() / 1000.0, w.takes.map(|t| (t * 100.0).round()))).collect::<Vec<_>>());
    then(&w);
}
fn press(solids: &[Solid], cell: [f64; 3], holds: &[Hold], loads: &[Load], want: usize, then: impl Fn(&Ways, &Answer)) {
    let cells: Vec<Cells> = solids.iter().map(|s| { let (a, b) = s.skin.bounds(); let n: [usize; 3] = std::array::from_fn(|k| ((b[k] - a[k]) / cell[k]).round().max(1.0) as usize); Cells::on(&s.skin, a, std::array::from_fn(|k| (b[k] - a[k]) / n[k] as f64), n) }).collect();
    let task = Task { solids, cells: &cells, holds, loads, touches: &[], screws: &[], calm: CALM };
    let a = solve(&task, None, &mut |_| true).unwrap();
    let t = std::time::Instant::now();
    let mut rounds = 0;
    let w = gives_way(&task, &a, want, 1e-5, f64::INFINITY, &mut |_| { rounds += 1; true }).unwrap();
    println!("  {} cells, {rounds} rounds, {:.2} s, {:?}", cells.iter().map(|c| c.elems.len()).sum::<usize>(), t.elapsed().as_secs_f64(), w.ways.iter().map(|w| w.much).collect::<Vec<_>>());
    then(&w, &a);
}

/// NAFEMS FV32: a plate that gets narrower, held at its wide end, swinging in its own plane.
#[test]
fn nafems_fv32() {
    let s = made::warp([1, 1, 1], |q| { let x = q[0] * 10000.0; let half = 2500.0 - 2000.0 * q[0]; [x, (2.0 * q[1] - 1.0) * half, q[2] * 50.0] });
    swing(&[Solid { skin: s, stuff: STEEL }], [625.0, 500.0, 50.0], &[held(0, &[0], Grip::All), held(0, &[4], Grip::Slides)], 6, |w| {
        for (i, known) in [44.623, 130.03, 162.70, 246.05, 379.90, 391.44].iter().enumerate() { see(&format!("FV32, {}", i + 1), w.ways[i].much, *known, 0.02); }
    });
}
/// A bar in the air that nothing holds (Euler, Timoshenko's part is small), turned so that the cells do not fit.
#[test]
fn in_the_air() {
    let (l, b, h) = (400.0f64, 12.0f64, 8.0f64);
    let turn = |p: P| -> P { let (c, s) = (0.3f64.cos(), 0.3f64.sin()); [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]] };
    swing(&[Solid { skin: made::moved(made::block([0.0; 3], [l, b, h]), turn), stuff: STEEL }], [8.0; 3], &[], 4, |w| {
        assert_eq!(w.free, 6);
        let f = |k: f64, h: f64| k * k / (2.0 * PI * l * l) * (200000.0 * h * h / 12.0 / 8e-9f64).sqrt();
        for (i, known) in [f(4.73004, h), f(4.73004, b), f(7.8532, h), f(7.8532, b)].iter().enumerate() { see(&format!("bar in the air, {}", i + 1), w.ways[i].much, *known, 0.02); }
    });
}
/// A strip that is held at one end (Euler).
#[test]
fn ruler() {
    let (l, b, h) = (200.0f64, 20.0f64, 2.0f64);
    swing(&[Solid { skin: made::block([0.0; 3], [l, b, h]), stuff: Stuff { nu: 0.0, ..STEEL } }], [8.0, 7.0, 2.0], &[held(0, &[0], Grip::All)], 3, |w| {
        let f = |k: f64, h: f64| k * k / (2.0 * PI * l * l) * (200000.0 * h * h / 12.0 / 8e-9f64).sqrt();
        see("ruler, 1", w.ways[0].much, f(1.87510, h), 0.01);
        see("ruler, 2", w.ways[1].much, f(4.69409, h), 0.01);
    });
}
/// NAFEMS FV52: a thick square plate that stands on its lower edges.
#[test]
fn nafems_fv52() {
    // a rim of nothing but the edge: the outermost strip of the lower side
    let mut s = made::block([0.0, 0.0, -500.0], [10000.0, 10000.0, 500.0]);
    // a line in a book, but no solid stands on a line without sinking in: the narrower, the lower the numbers (20 wide: 5 % lower)
    let line = 60.0;
    s = rim(s, line, true);
    swing(&[Solid { skin: s, stuff: STEEL }], [1000.0, 1000.0, 500.0], &[held(0, &[6], Grip::Slides)], 7, |w| {
        for (i, known) in [45.897, 109.44, 109.44, 167.89, 193.59, 206.19, 206.19].iter().enumerate() { see(&format!("FV52, {}", i + 1), w.ways[i].much, *known, 0.05); }
    });
}
/// The lower side of a block drawn again with a rim that is face 6; not `all`: only at the far sides.
fn rim(s: Skin, wide: f64, all: bool) -> Skin {
    let (a, b) = s.bounds();
    let mut o = Skin::default();
    let mut p = s.pts.clone();
    for t in 0..s.tri.len() { if s.face[t] != 4 { o.tri.push(s.tri[t]); o.face.push(s.face[t]); } }
    let x = [a[0], a[0] + wide, b[0] - wide, b[0]];
    let y = [a[1], a[1] + wide, b[1] - wide, b[1]];
    for i in 0..3 { for j in 0..3 {
        let k = p.len() as u32;
        p.extend([[x[i], y[j], a[2]], [x[i + 1], y[j], a[2]], [x[i + 1], y[j + 1], a[2]], [x[i], y[j + 1], a[2]]]);
        for t in [[0, 2, 1], [0, 3, 2]] { o.tri.push(t.map(|v| v + k)); o.face.push(if (i == 1 || !all && i == 0) && (j == 1 || !all && j == 0) { 4 } else { 6 }); }
    } }
    o.pts = p;
    o
}

/// A column that is held at its foot (Euler).
#[test]
fn column() {
    let (l, b, h) = (200.0f64, 12.0f64, 5.0f64);
    let turn = |p: P| -> P { let (c, s) = (0.2f64.cos(), 0.2f64.sin()); [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]] };
    let f = 1000.0;
    press(&[Solid { skin: made::moved(made::block([0.0; 3], [l, b, h]), turn), stuff: STEEL }], [5.0; 3], &[held(0, &[0], Grip::All)], &[Load::Push { on: on(0, &[1]), force: turn([-f, 0.0, 0.0]) }], 2, |w, _| {
        let e = |i: f64| PI * PI * 200000.0 * i / (4.0 * l * l);
        see("column, thin way", w.ways[0].much * f, e(b * h.powi(3) / 12.0), 0.01);
        see("column, wide way", w.ways[1].much * f, e(h * b.powi(3) / 12.0), 0.02);
    });
}
/// A square plate pressed at two sides, all four sides kept in the plane (Timoshenko: k = 4).
#[test]
fn pressed_plate() {
    let (a, t) = (200.0f64, 2.0f64);
    // a quarter of it, kept in the plane along lines: thin strips of the lower side, as a wide one would keep it from turning
    let s = rim(made::block([0.0; 3], [a / 2.0, a / 2.0, t]), 0.03, false);
    let sigma = 10.0;
    let holds = [held(0, &[6], Grip::Slides), held(0, &[0], Grip::Slides), held(0, &[2], Grip::Slides)];
    press(&[Solid { skin: s, stuff: STEEL }], [10.0, 10.0, 2.0], &holds, &[Load::Pressure { on: on(0, &[1]), much: sigma }], 1, |w, _| {
        see("pressed plate", w.ways[0].much * sigma, 4.0 * PI * PI * 200000.0 / 12.0 / 0.91 * (t / a).powi(2), 0.05);
    });
}
/// A tall thin strip, held at one end and pushed down at the other, tips over sideways (Timoshenko and Gere: 4.013).
#[test]
fn tips_over() {
    let (l, h, t) = (900.0f64, 30.0f64, 2.0f64);
    let f = 10.0;
    press(&[Solid { skin: made::block([0.0; 3], [l, t, h]), stuff: STEEL }], [10.0, 2.0, 7.5], &[held(0, &[0], Grip::All)], &[Load::Push { on: on(0, &[1]), force: [0.0, 0.0, -f] }], 1, |w, _| {
        let (ei, gj) = (200000.0 * h * t.powi(3) / 12.0, 200000.0 / 2.6 * h * t.powi(3) / 3.0 * (1.0 - 0.63 * t / h));
        see("strip tips over", w.ways[0].much * f, 4.013 * (ei * gj).sqrt() / l / l, 0.05);
    });
}
/// What is only pulled never gives way.
#[test]
fn pulled() {
    press(&[Solid { skin: made::block([0.0; 3], [100.0, 5.0, 2.0]), stuff: Stuff { nu: 0.0, ..STEEL } }], [5.0, 5.0, 2.0], &[held(0, &[0], Grip::All)], &[Load::Push { on: on(0, &[1]), force: [100.0, 0.0, 0.0] }], 1, |w, _| assert!(w.ways.first().is_none_or(|w| w.much > 1000.0), "{:?}", w.ways.first().map(|w| w.much)));
}
/// Two bars on top of each other, pressed together by a load, swing as one; without friction they swing apart from each other, half as fast.
#[test]
fn two_bars() {
    use app_solve::meet::Between;
    let (l, b, h) = (200.0f64, 12.0f64, 4.0f64);
    let s = [0.0, h].map(|z| Solid { skin: made::block([0.0, 0.0, z], [l, b, z + h]), stuff: Stuff { nu: 0.0, ..STEEL } });
    let cells: Vec<Cells> = s.iter().map(|s| Cells::new(&s.skin, 4.0)).collect();
    let holds = [held(0, &[0], Grip::All), held(1, &[0], Grip::All)];
    let loads = [Load::Pressure { on: on(1, &[5]), much: 0.1 }, Load::Pressure { on: on(0, &[4]), much: 0.1 }];
    let f = |h: f64| 1.87510f64.powi(2) / (2.0 * PI * l * l) * (200000.0 * h * h / 12.0 / 8e-9f64).sqrt();
    for (grips, known) in [(0.3, f(2.0 * h)), (0.0, f(h))] {
        let touches = [Touch { how: Between::Rubs { grips, tight: false }, ..Touch::glued(0, 1, vec![5]) }];
        let task = Task { solids: &s, cells: &cells, holds: &holds, loads: &loads, touches: &touches, screws: &[], calm: CALM };
        let a = solve(&task, None, &mut |_| true).unwrap();
        let w = swings(&task, Some(&a), 2, 1e-5, &mut |_| true).unwrap();
        see(&format!("two bars, friction {grips}"), w.ways[0].much, known, 0.01);
    }
}
