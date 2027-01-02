//! Our sums against answers that are published or follow from a formula.
use app_solve::cells::{Cells, P, Skin, made};
use app_solve::strength::*;
use app_solve::system::Grip;
use app_solve::heat;
use std::f64::consts::PI;

const STEEL: Stuff = Stuff { e: 210000.0, nu: 0.3, density: 7.85, leads: 50.0, grows: 12.0 };
fn on(faces: &[u32]) -> Vec<Faces> { vec![Faces { body: 0, faces: faces.to_vec() }] }
fn turned(p: P) -> P { let (a, b) = (0.4f64, 0.7f64); let q = [p[0] * a.cos() - p[1] * a.sin(), p[0] * a.sin() + p[1] * a.cos(), p[2]]; [q[0], q[1] * b.cos() - q[2] * b.sin(), q[1] * b.sin() + q[2] * b.cos()] }
fn see(what: &str, ours: f64, known: f64, most: f64) { println!("{what}: ours {ours:.4}, known {known:.4}, {:+.2} %", (ours / known - 1.0) * 100.0); assert!(std::env::var("SEE").is_ok() || (ours / known - 1.0).abs() <= most, "{what}: {ours} instead of {known}"); }
fn run(skin: Skin, stuff: Stuff, size: f64, holds: &[Hold], loads: &[Load], then: impl Fn(&Answer, &Cells)) { warm(skin, stuff, size, holds, loads, None, then) }
fn warm(skin: Skin, stuff: Stuff, size: f64, holds: &[Hold], loads: &[Load], known: Option<&(dyn Fn(usize, P) -> f64 + Sync)>, then: impl Fn(&Answer, &Cells)) {
    let solids = [Solid { skin, stuff }];
    let cells = [Cells::new(&solids[0].skin, size)];
    let t = std::time::Instant::now();
    let a = solve(&Task { solids: &solids, cells: &cells, holds, loads, touches: &[], screws: &[], calm: CALM }, known.map(|k| Warm { field: Field::Known(k), calm: 0.0 }), &mut |_| true).unwrap_or_else(|e| panic!("{e:?}"));
    println!("  {} cells, {} nodes, {} rounds, {:.2} s", cells[0].elems.len(), cells[0].nodes, a.rounds, t.elapsed().as_secs_f64());
    then(&a, &cells[0]);
}

/// A beam held at one end, at an angle to the cells, thinner than one cell.
#[test]
fn beam() {
    for size in [6.0, 2.0] {
        let beam = made::moved(made::warp([1, 1, 1], |p| [p[0] * 100.0, p[1] * 6.0, p[2] * 4.0]), turned);
        let dir = { let (a, b) = (turned([0.0, 0.0, 1.0]), turned([0.0; 3])); [a[0] - b[0], a[1] - b[1], a[2] - b[2]] };
        run(beam, Stuff { nu: 0.0, ..STEEL }, size, &[Hold { on: on(&[0]), grip: Grip::All }], &[Load::Push { on: on(&[1]), force: dir.map(|v| v * 100.0) }], |a, _| {
            let (u, _) = a.at(0, turned([100.0, 3.0, 2.0]), turned([1.0, 0.0, 0.0]));
            let i = 6.0 * 64.0 / 12.0;
            see("end of the beam", (0..3).map(|c| u[c] * dir[c]).sum(), 100.0 * 1e6 / 3.0 / 210000.0 / i + 100.0 * 100.0 / (5.0 / 6.0 * 24.0 * 105000.0), 0.005);
            let (_, s) = a.at(0, turned([50.0, 3.0, 4.0]), turned([0.0, 0.0, 1.0]));
            see("its stress half way", mises(&s), 100.0 * 50.0 * 2.0 / i, 0.02);
            println!("  taken {:?}", a.taken);
            for c in 0..3 { assert!((a.taken[0].0[c] - dir[c] * 100.0).abs() < 1e-3); }
        });
    }
}
/// A thick pipe with pressure inside (Lamé), a quarter of it.
#[test]
fn pipe() {
    let (ri, ro, p) = (10.0f64, 20.0f64, 50.0);
    for size in [4.0, 2.0, 1.0] {
        let s = made::warp([1, 160, 1], |q| { let (r, w) = (ri + q[0] * (ro - ri), q[1] * PI / 2.0); [r * w.cos(), r * w.sin(), q[2] * 5.0] });
        run(s, STEEL, size, &[Hold { on: on(&[2, 3, 4, 5]), grip: Grip::Slides }], &[Load::Pressure { on: on(&[0]), much: p }], |a, cells| {
            let k = p * ri * ri / (ro * ro - ri * ri);
            let (mut most, mut raw) = (0.0f64, 0.0f64);
            for w in [0.1, 0.4, 0.7, 1.1, 1.5f64] {
                let (c, s) = (w.cos(), w.sin());
                let hoop = |t: Stress| t[0] * s * s + t[1] * c * c - 2.0 * t[3] * s * c;
                let (_, t) = a.at(0, [ri * c, ri * s, 2.5], [-c, -s, 0.0]);
                let (e, at) = { cells.find([ri * c, ri * s, 2.5], [-c, -s, 0.0]) };
                most = most.max((hoop(t) / (k * (1.0 + ro * ro / ri / ri)) - 1.0).abs());
                raw = raw.max((hoop(a.raw(0, e, at)) / (k * (1.0 + ro * ro / ri / ri)) - 1.0).abs());
            }
            println!("  worst stress around the bore: evened {:.2} %, raw {:.2} %", most * 100.0, raw * 100.0);
            let u = a.at(0, [ri * 0.8, ri * 0.6, 2.5], [-0.8, -0.6, 0.0]).0;
            // held along its length
            see("bore grows", u[0] * 0.8 + u[1] * 0.6, 1.3 * k * ri / 210000.0 * (0.4 + ro * ro / ri / ri), 0.005);
        });
    }
}

fn slides(faces: &[u32]) -> Hold { Hold { on: on(faces), grip: Grip::Slides } }
/// NAFEMS LE10: a thick plate with an oval hole under pressure. The stress at the end of the hole is published.
#[test]
fn nafems_le10() {
    // held in the middle of its height only: there is a narrow face of its own
    let z = [0.0, 0.48, 0.52, 1.0];
    let mut s = made::warp([1, 200, 3], |q| { let w = q[1] * PI / 2.0; let (a, b) = (2.0 + 1.25 * q[0], 1.0 + 1.75 * q[0]); [a * w.cos(), b * w.sin(), 0.6 * z[(q[2] * 3.0).round() as usize]] });
    for t in 0..s.tri.len() { if s.face[t] == 1 { let m: f64 = s.corners(t).iter().map(|p| p[2]).sum::<f64>() / 1.8; if (0.48..0.52).contains(&m) { s.face[t] = 6; } } }
    let holds = [slides(&[2]), slides(&[3]), Hold { on: on(&[1]), grip: Grip::Along([0.0, 0.0, 1.0]) }, Hold { on: on(&[6]), grip: Grip::All }];
    for (size, most) in [(0.3, 0.12), (0.15, 0.08), (0.075, 0.03)] { run(s.clone(), STEEL, size, &holds, &[Load::Pressure { on: on(&[5]), much: 1.0 }], |a, _| see("LE10, stress at D", a.at(0, [2.0, 0.0, 0.6], [-0.5, -0.5, 0.7]).1[1], -5.38, most)); }
}
/// NAFEMS LE11: a ball, a cone and a pipe in one, warm from the inside to the outside and upwards.
#[test]
fn nafems_le11() {
    let line = |s: f64| -> ([f64; 2], [f64; 2]) {
        let mix = |a: [f64; 2], b: [f64; 2], t: f64| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
        let r = 0.5f64.sqrt();
        if s <= 0.5 { let (a, b) = (s * PI / 2.0, s * PI / 3.0); ([a.cos(), a.sin()], [1.4 * b.cos(), 1.4 * b.sin()]) }
        else if s <= 0.75 { let t = (s - 0.5) * 4.0; (mix([r, r], [r, 1.39], t), mix([1.4 * (PI / 6.0).cos(), 0.7], [1.0, 1.39], t)) }
        else { let t = (s - 0.75) * 4.0; (mix([r, 1.39], [r, 1.79], t), mix([1.0, 1.39], [1.0, 1.79], t)) }
    };
    let s = made::warp([1, 96, 96], |q| { let ((a, b), w) = (line(q[2]), q[1] * PI / 2.0); let p = [a[0] + q[0] * (b[0] - a[0]), a[1] + q[0] * (b[1] - a[1])]; [p[0] * w.cos(), p[0] * w.sin(), p[1]] });
    let stuff = Stuff { grows: 230.0, ..STEEL };
    for (size, most) in [(0.2, 0.05), (0.1, 0.015), (0.05, 0.01)] {
        warm(s.clone(), stuff, size, &[slides(&[2, 3, 4, 5])], &[], Some(&|_, p| p[0].hypot(p[1]) + p[2]), |a, _| see("LE11, stress at A", a.at(0, [0.5f64.sqrt(), 0.5f64.sqrt(), 0.0], [-0.5, -0.5, -0.5]).1[2], -105.0, most));
    }
}
/// A strip with a round hole half as wide as itself, pulled (Howland): 2.16 times the stress beside the hole.
#[test]
fn hole_in_a_strip() {
    let (r, w, l) = (5.0, 10.0, 30.0);
    // a quarter: from the hole to the outline
    let s = made::warp([1, 160, 1], |q| { let a = q[1] * PI / 2.0; let (c, n) = (a.cos(), a.sin()); let far = (l / c.max(1e-9)).min(w / n.max(1e-9)); let o = [(far * c).min(l), (far * n).min(w)]; [r * c + q[0] * (o[0] - r * c), r * n + q[0] * (o[1] - r * n), q[2] * 2.0] });
    let mut s = s;
    for t in 0..s.tri.len() { if s.face[t] == 1 && s.corners(t).iter().all(|p| p[0] > l - 1e-6) { s.face[t] = 6; } }
    let pull = 100.0;
    let end = s.area(&[6]);
    for (size, most) in [(1.0, 0.065), (0.5, 0.03)] { run(s.clone(), STEEL, size, &[slides(&[2, 3, 4, 5])], &[Load::Push { on: on(&[6]), force: [pull * end, 0.0, 0.0] }], |a, _| {
        see("beside the hole", a.at(0, [0.0, r, 1.0], [0.0, -1.0, 0.0]).1[0] / (pull * end / (w - r) / 2.0), 2.157, most);
    }); }
}
/// A square bar twisted (Saint-Venant): how far it turns, and the stress in the middle of its sides.
#[test]
fn twisted_bar() {
    let (a, l, m) = (10.0, 60.0, 50000.0);
    run(made::moved(made::block([-5.0, -5.0, 0.0], [5.0, 5.0, l]), turned), STEEL, 2.0, &[Hold { on: on(&[4]), grip: Grip::All }], &[Load::Twist { on: on(&[5]), at: turned([0.0; 3]), along: turned([0.0, 0.0, 1.0]), much: m }], |r, _| {
        let g = 210000.0 / 2.6;
        let turn = |z: f64| { let u = r.at(0, turned([5.0, 0.0, z]), turned([1.0, 0.0, 0.0])).0; let y = turned([0.0, 1.0, 0.0]); (0..3).map(|c| u[c] * y[c]).sum::<f64>() / 5.0 };
        see("turn between 20 and 40 mm", turn(40.0) - turn(20.0), m * 20.0 / (g * 0.1406 * a * a * a * a), 0.005);
        see("stress in the side", mises(&r.at(0, turned([5.0, 0.0, 30.0]), turned([1.0, 0.0, 0.0])).1) / 3f64.sqrt(), m / (0.208 * a * a * a), 0.01);
    });
}
/// A hollow ball with pressure inside (Lamé), an eighth of it. Looks at the stress everywhere on the inside, and for the worst place.
#[test]
fn hollow_ball() {
    let (a, b, p) = (2.5f64, 10.0f64, 100.0);
    let dir = |u: f64, v: f64| -> P { let (t, f) = (u * PI / 2.0, v * PI / 2.0); [t.cos() * f.cos(), t.sin() * f.cos(), f.sin()] };
    let s = made::warp([1, 90, 90], |q| dir(q[1], q[2]).map(|d| d * (a + q[0] * (b - a))));
    let known = p / 2.0 * (b.powi(3) + 2.0 * a.powi(3)) / (b.powi(3) - a.powi(3));
    for (size, most) in [(1.0, 0.085), (0.5, 0.03)] { run(s.clone(), STEEL, size, &[slides(&[2, 3, 4])], &[Load::Pressure { on: on(&[0]), much: p }], |r, _| {
        let (mut off, mut sum, mut n) = (0.0f64, 0.0, 0.0);
        for i in 0..=20 { for j in 0..20 {
            let d = dir(i as f64 / 20.0, j as f64 / 20.0);
            let t = r.at(0, d.map(|d| d * a), d.map(|d| -d)).1;
            let m = main(&t);
            for v in [m[0], m[1]] { off = off.max((v / known - 1.0).abs()); sum += (v / known - 1.0).powi(2); n += 1.0; }
        } }
        println!("  worst place {:.2} %, usual {:.2} %", off * 100.0, 100.0 * (sum / n).sqrt());
        see("usual stress", 1.0 + (sum / n).sqrt(), 1.0, most);
    }); }
}
/// A coarse answer and then a closer look at the hardest place: the hollow ball again.
#[test]
fn closer_look() {
    let (a, b, p) = (2.5f64, 10.0f64, 100.0);
    let s = made::warp([1, 90, 90], |q| { let (t, f) = (q[1] * PI / 2.0, q[2] * PI / 2.0); [t.cos() * f.cos(), t.sin() * f.cos(), f.sin()].map(|d| d * (a + q[0] * (b - a))) });
    let solids = [Solid { skin: s, stuff: STEEL }];
    let known = p / 2.0 * (b.powi(3) + 2.0 * a.powi(3)) / (b.powi(3) - a.powi(3)) + p;
    let (holds, loads) = ([slides(&[2, 3, 4])], [Load::Pressure { on: on(&[0]), much: p }]);
    for size in [2.5, 1.25] {
        let cells = [Cells::new(&solids[0].skin, size)];
        let task = Task { solids: &solids, cells: &cells, holds: &holds, loads: &loads, touches: &[], screws: &[], calm: CALM };
        let r = solve(&task, None, &mut |_| true).unwrap();
        let (_, at, _, _, t) = r.hardest(&solids, None, |_, _, t| mises(t)).unwrap();
        println!("  coarse {:.2} at {at:.2?}, known {known:.2}", mises(&t));
        let clock = std::time::Instant::now();
        let near = |at: P, d: f64| Some((at.map(|v| v - d), at.map(|v| v + d)));
        let (one, two, n) = r.closer(&task, at, size * 2.0, size / 4.0, &mut |_| true, |r, hear| {
            let (_, at, _, _, t) = r.hardest(&solids, near(at, size), |_, _, t| mises(t)).unwrap();
            let n = r.cells(0).elems.len();
            let two = r.closer(&task, at, size * 0.6, size / 12.0, hear, |r, _| { let t = r.hardest(&solids, near(at, size * 0.3), |_, _, t| mises(t)).unwrap(); mises(&t.4) }).unwrap();
            (mises(&t), two, (n, r.rounds))
        }).unwrap();
        println!("  closer {one:.2}, closer still {two:.2}, {n:?}, {:.2} s", clock.elapsed().as_secs_f64());
        see("closer still", two, known, 0.02);
    }
}
/// A round bar with a step and a round of 2.5 mm, pulled (Peterson's chart; later calculations found up to 24 per cent more than it says).
#[test]
fn stepped_shaft() {
    let (big, small, f) = (15.0, 10.0, 2.5);
    let line = |t: f64| -> [f64; 2] { if t < 0.25 { [small, 40.0 - (40.0 - 0.0) * 0.0 - t * 4.0 * (17.5)] } else if t < 0.5 { let a = (t - 0.25) * 4.0 * PI / 2.0; [small + f - f * a.cos(), 22.5 - f * a.sin()] } else if t < 0.75 { [small + f + (t - 0.5) * 4.0 * (big - small - f), 20.0] } else { [big, 20.0 - (t - 0.75) * 4.0 * 20.0] } };
    // a quarter; its axis is a very thin bore
    let s = made::warp([1, 60, 80], |q| { let (p, a) = (line(1.0 - q[2]), q[1] * PI / 2.0); let z = if q[2] == 0.0 { 0.0 } else { p[1] }; let r = 0.01 + q[0] * (p[0] - 0.01); [r * a.cos(), r * a.sin(), z] });
    let end = s.area(&[5]);
    for size in [2.0, 1.0] { run(s.clone(), STEEL, size, &[slides(&[2, 3, 4])], &[Load::Push { on: on(&[5]), force: [0.0, 0.0, 100.0 * end] }], |r, _| {
        let most = (0..90).map(|i| { let a = f64::from(i) * PI / 180.0; let d = [a.cos(), a.sin()]; let (rad, z) = (small + f - f * d[0], 22.5 - f * d[1]); let c = 0.5f64.sqrt(); main(&r.at(0, [rad * c, rad * c, z], [d[0] * c, d[0] * c, d[1]]).1)[0] }).fold(0.0, f64::max);
        if std::env::var("SEE").is_ok() { for i in (0..=90).step_by(6) { let a = f64::from(i) * PI / 180.0; let d = [a.cos(), a.sin()]; let (rad, z) = (small + f - f * d[0], 22.5 - f * d[1]); print!(" {i}:"); for w in [0.2, 0.5, 0.9f64] { print!("{:.0}/", main(&r.at(0, [rad * w.cos(), rad * w.sin(), z], [d[0] * w.cos(), d[0] * w.sin(), d[1]]).1)[0]); } } println!(); }
        see("in the round", most / 100.0, 1.75 * 1.12, 0.12);
    }); }
}
/// A bar that hangs from its end stretches by its own weight.
#[test]
fn own_weight() {
    run(made::block([0.0; 3], [10.0, 10.0, 200.0]), Stuff { nu: 0.0, ..STEEL }, 5.0, &[Hold { on: on(&[5]), grip: Grip::All }], &[Load::Weight { pull: [0.0, 0.0, -9.81] }], |a, _| {
        see("lower end", -a.at(0, [5.0, 5.0, 0.0], [0.0, 0.0, -1.0]).0[2], 7850.0 * 9.81 * 0.04 / 2.0 / 210e9 * 1000.0, 0.001);
        see("weight", -a.taken[0].0[2], 7.85e-6 * 20000.0 * 9.81, 1e-6);
    });
}
/// A pin in a bore leans on one side only, and all of its force arrives at the hold.
#[test]
fn nothing_gets_lost() {
    // a ring around a bore; the cut where its two ends meet is taken out
    let mut s = made::warp([1, 96, 1], |q| { let (a, r) = (q[1] * 2.0 * PI, 5.0 + 7.0 * q[0]); [r * a.cos(), r * a.sin(), q[2] * 8.0] });
    let keep: Vec<usize> = (0..s.tri.len()).filter(|t| !matches!(s.face[*t], 2 | 3)).collect();
    (s.tri, s.face) = (keep.iter().map(|t| s.tri[*t]).collect(), keep.iter().map(|t| s.face[*t]).collect());
    run(s, STEEL, 2.0, &[Hold { on: on(&[1]), grip: Grip::All }], &[Load::Pin { on: on(&[0]), force: [2400.0, 1800.0, 0.0] }], |a, _| {
        see("along", a.taken[0].0[0], 2400.0, 1e-3);
        see("across", a.taken[0].0[1], 1800.0, 1e-3);
        let pushed = |x: f64| { let t = a.at(0, [4.0 * x, 3.0 * x, 4.0], [-0.8 * x, -0.6 * x, 0.0]).1; -(0.64 * t[0] + 0.36 * t[1] + 0.96 * t[3]) };
        see("pressed where it leans most", pushed(1.0), 3000.0 / (PI / 2.0 * 5.0 * 8.0), 0.1);
        assert!(pushed(-1.0).abs() < 2.0, "{}", pushed(-1.0));
    });
}
/// Without enough holds it says how the body can move.
#[test]
fn loose() {
    let solids = [Solid { skin: made::block([0.0; 3], [10.0; 3]), stuff: STEEL }];
    let cells = [Cells::new(&solids[0].skin, 4.0)];
    let no = solve(&Task { solids: &solids, cells: &cells, holds: &[slides(&[0]), slides(&[2])], loads: &[], touches: &[], screws: &[], calm: CALM }, None, &mut |_| true);
    let Err(No::Loose { slides, turns, .. }) = no else { panic!() };
    assert!(slides[2].abs() > 0.99 && turns.iter().all(|t| t.abs() < 1e-6), "{slides:?} {turns:?}");
}
/// Two blocks of different material side by side, pulled: both stretch by what they are.
#[test]
fn two_materials() {
    let stuff = |e| Stuff { e, nu: 0.0, ..STEEL };
    let solids = [Solid { skin: made::moved(made::block([0.0; 3], [20.0, 10.0, 10.0]), turned), stuff: stuff(210000.0) }, Solid { skin: made::moved(made::block([20.0, 0.0, 0.0], [50.0, 10.0, 10.0]), turned), stuff: stuff(3000.0) }];
    let cells = [Cells::new(&solids[0].skin, 4.0), Cells::new(&solids[1].skin, 2.7)];
    let x = turned([1.0, 0.0, 0.0]);
    let a = solve(&Task { solids: &solids, cells: &cells, holds: &[Hold { on: vec![Faces { body: 0, faces: vec![0] }], grip: Grip::All }], loads: &[Load::Push { on: vec![Faces { body: 1, faces: vec![1] }], force: x.map(|v| v * 1000.0) }], touches: &[Touch::glued(0, 1, vec![1])], screws: &[], calm: CALM }, None, &mut |_| true).map_err(|e| format!("{e:?}")).unwrap();
    println!("  {} rounds", a.rounds);
    let u = a.at(1, turned([50.0, 5.0, 5.0]), x).0;
    see("end", (0..3).map(|c| u[c] * x[c]).sum(), 10.0 * 20.0 / 210000.0 + 10.0 * 30.0 / 3000.0, 0.001);
    let u = a.at(0, turned([20.0, 5.0, 5.0]), x).0;
    see("joint", (0..3).map(|c| u[c] * x[c]).sum(), 10.0 * 20.0 / 210000.0, 0.02);
}
fn hot(skin: Skin, stuff: Stuff, size: f64, sources: &[heat::Source], then: impl Fn(&heat::Answer)) {
    let solids = [Solid { skin, stuff }];
    let cells = [Cells::new(&solids[0].skin, size)];
    let a = heat::solve(&heat::Task { solids: &solids, cells: &cells, sources, touches: &[], joint: 0.0 }, &mut |_| true).unwrap_or_else(|e| panic!("{e:?}"));
    println!("  {} cells, {} rounds, W in {:.4?}, left over {:.1e}", cells[0].elems.len(), a.rounds, a.into, a.into.iter().sum::<f64>());
    then(&a);
}
/// NAFEMS T4: a wall that is warm at one side and cooled at two others.
#[test]
fn nafems_t4() {
    use heat::{Air, Source};
    let s = made::moved(made::block([0.0; 3], [600.0, 1000.0, 50.0]), turned);
    let sources = [Source::Kept { on: on(&[2]), at: 100.0 }, Source::Cools { on: on(&[1, 3]), air: Air::Known(750.0), at: 0.0, shines: 0.0 }];
    // the exact sum of the series, checked against the published 18.25
    let (a, l, h) = (0.6f64, 1.0f64, 750.0 / 52.0f64);
    let exact = |x: f64, y: f64| -> f64 { (0..200).map(|n| {
        let (mut lo, mut hi) = (n as f64 * PI / a + 1e-12, (n as f64 + 0.5) * PI / a - 1e-12);
        for _ in 0..100 { let m = (lo + hi) / 2.0; if m * (m * a).tan() < h { lo = m; } else { hi = m; } }
        let b = lo;
        let (p, q) = ((-b * y).exp(), (-b * (2.0 * l - y)).exp());
        2.0 * h / (((b * b + h * h) * a + h) * (b * a).cos()) * (b * x).cos() * ((b + h) * p + (b - h) * q) / ((b + h) + (b - h) * (-2.0 * b * l).exp())
    }).sum::<f64>() * 100.0 };
    println!("  series {:.4}", exact(0.6, 0.2));
    assert!((exact(0.6, 0.2) - 18.25).abs() < 0.02);
    for (size, most) in [(100.0, 0.05), (50.0, 0.01)] { hot(s.clone(), Stuff { leads: 52.0, ..STEEL }, size, &sources, |t| {
        see("T4, warmth at E", t.at(0, turned([600.0, 200.0, 25.0]), turned([1.0, 0.0, 0.0])), exact(0.6, 0.2), most);
        see("and further in", t.at(0, turned([300.0, 200.0, 50.0]), turned([0.0, 0.0, 1.0])), exact(0.3, 0.2), 0.005);
    }); }
}
/// A pipe that makes heat inside itself, and one that is heated from inside.
#[test]
fn warm_pipe() {
    use heat::{Air, Source};
    let (ri, ro, k) = (10.0f64, 20.0f64, 0.2);
    let s = made::warp([1, 160, 1], |q| { let (r, w) = (ri + q[0] * (ro - ri), q[1] * PI / 2.0); [r * w.cos(), r * w.sin(), q[2] * 5.0] });
    let stuff = Stuff { leads: k * 1000.0, ..STEEL };
    hot(s.clone(), stuff, 2.0, &[Source::Face { on: on(&[0]), watt: 100.0 }, Source::Cools { on: on(&[1]), air: Air::Known(500.0), at: 20.0, shines: 0.0 }], |t| {
        let out = 100.0 / (PI / 2.0 * 20.0 * 5.0) / 500e-6;
        see("outside", t.at(0, [ro, 0.0, 2.5], [1.0, 0.0, 0.0]) - 20.0, out, 0.001);
        see("inside", t.at(0, [ri, 0.0, 2.5], [-1.0, 0.0, 0.0]) - 20.0, out + 100.0 / (PI / 2.0 * 5.0 * k) * 2f64.ln(), 0.002);
    });
    // radiation alone: a black pipe at room temperature all around
    hot(s, stuff, 2.0, &[Source::Body { body: 0, watt: 1.0 }, Source::Cools { on: on(&[1]), air: Air::Known(0.0), at: 20.0, shines: 1.0 }], |t| {
        let m2 = PI / 2.0 * 20.0 * 5.0 * 1e-6;
        see("black pipe", t.at(0, [ro, 0.0, 2.5], [1.0, 0.0, 0.0]) + 273.15, (1.0 / m2 / 5.670374e-8 + 293.15f64.powi(4)).powf(0.25), 0.001);
    });
}

/// How long a large one takes. `cargo test --release -p app-solve --test known large -- --ignored --nocapture`
#[test]
#[ignore]
fn large() {
    for size in [4.0, 2.0, 1.4] {
        run(made::moved(made::block([0.0; 3], [100.0, 60.0, 40.0]), turned), STEEL, size, &[Hold { on: on(&[0]), grip: Grip::All }], &[Load::Pressure { on: on(&[5]), much: 1.0 }], |_, _| {});
        run(made::block([0.0; 3], [100.0, 60.0, 40.0]), STEEL, size, &[Hold { on: on(&[0]), grip: Grip::All }], &[Load::Pressure { on: on(&[5]), much: 1.0 }], |_, _| {});
    }
}
