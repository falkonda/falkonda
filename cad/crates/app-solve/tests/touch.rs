//! Bodies that press on each other, slide and lift, and tightened screws, against answers from books.
use app_solve::cells::{Cells, Skin, made};
use app_solve::meet::{Between, Round, Screw};
use app_solve::strength::*;
use app_solve::system::Grip;
use std::f64::consts::PI;

const STEEL: Stuff = Stuff { e: 210000.0, nu: 0.3, density: 7.85, leads: 50.0, grows: 12.0 };
fn on(body: usize, faces: &[u32]) -> Vec<Faces> { vec![Faces { body, faces: faces.to_vec() }] }
fn see(what: &str, ours: f64, known: f64, most: f64) { println!("{what}: ours {ours:.5}, known {known:.5}, {:+.2} %", (ours / known - 1.0) * 100.0); assert!(std::env::var("SEE").is_ok() || (ours / known - 1.0).abs() <= most, "{what}: {ours} instead of {known}"); }
fn slides(body: usize, faces: &[u32]) -> Hold { Hold { on: on(body, faces), grip: Grip::Slides } }
fn rubs(a: usize, b: usize, faces: &[u32], grips: f64) -> Touch { Touch { how: Between::Rubs { grips, tight: false }, reach: 0.5, ..Touch::glued(a, b, faces.to_vec()) } }
fn run<T>(solids: &[Solid], sizes: &[f64], holds: &[Hold], loads: &[Load], touches: &[Touch], screws: &[Screw], then: impl Fn(Result<(&Answer, &Task), No>) -> T) -> T {
    let cells: Vec<Cells> = solids.iter().zip(sizes).map(|(s, h)| Cells::new(&s.skin, *h)).collect();
    let task = Task { solids, cells: &cells, holds, loads, touches, screws, calm: CALM };
    let t = std::time::Instant::now();
    let a = solve(&task, None, &mut |_| true);
    println!("  {} cells, {:.2} s, {:?}", cells.iter().map(|c| c.elems.len()).sum::<usize>(), t.elapsed().as_secs_f64(), a.as_ref().map(|a| (a.rounds, a.unrest)).map_err(|e| e.clone()));
    match &a { Ok(a) => then(Ok((a, &task))), Err(n) => then(Err(n.clone())) }
}

/// A ball pressed onto a plate (Hertz), a quarter of both.
#[test]
fn hertz_ball() {
    let (r, f) = (10.0f64, 2000.0f64);
    let ball = made::warp([1, 60, 120], |q| { let (t, w) = (q[1] * PI / 2.0, (1.0 - q[2]).powi(2) * PI / 2.0); let l = 1.0 + q[0] * (r - 1.0); [l * w.sin() * t.sin(), l * w.sin() * t.cos(), r - l * w.cos()] });
    let solids = [Solid { skin: ball, stuff: STEEL }, Solid { skin: made::block([0.0, 0.0, -8.0], [10.0, 10.0, 0.0]), stuff: STEEL }];
    let e = 210000.0 / 2.0 / (1.0 - 0.09);
    let (a, p) = ((0.75 * f * r / e).cbrt(), (6.0 * f * e * e / (PI.powi(3) * r * r)).cbrt());
    println!("  half as wide as {a:.3} mm");
    // the top of the half ball is the end of q2 = 0, its inside q0 = 0
    let holds = [slides(0, &[2, 3]), slides(1, &[0, 2]), Hold { on: on(1, &[4]), grip: Grip::All }];
    run(&solids, &[0.8, 0.8], &holds, &[Load::Push { on: on(0, &[4]), force: [0.0, 0.0, -f / 4.0] }], &[rubs(0, 1, &[1], 0.0)], &[], |r| { let (r, task) = r.map_err(|e| format!("{e:?}")).unwrap();
        see("force that arrives", -r.told[0].force[2], f / 4.0, 0.002);
        let near = r.closer(task, [0.0; 3], 2.0, 0.2, &mut |_| true, |c, _| {
            let most = c.meets.iter().filter(|m| { let q = m.bond.a.1.place; q[0].hypot(q[1]) < 0.35 * a }).map(|m| (m.press * m.bond.a.1.area, m.bond.a.1.area * (1.0 - m.bond.a.1.place[0].hypot(m.bond.a.1.place[1]).powi(2) / a / a).sqrt())).fold((0.0, 0.0), |s, v| (s.0 + v.0, s.1 + v.1));
            let shut: f64 = c.meets.iter().filter(|m| m.shut()).map(|m| m.bond.a.1.area).sum();
            (most.0 / most.1, (shut * 4.0 / PI).sqrt(), c.told[0].force[2])
        }).unwrap();
        println!("  force there {:.2}", near.2);
        see("ball, highest pressure", near.0, p, 0.03);
        // the cells there are 0.2 wide, so its edge is only known to about half of one
        see("ball, half width", near.1, a, 0.1);
    });
}
/// A roller on a plate, a slice of it that can't get wider (Hertz).
#[test]
fn hertz_roller() {
    let (r, f) = (10.0f64, 3000.0f64);
    let s = made::warp([1, 1, 400], |q| { let w = (1.0 - q[2]).powi(2) * PI / 2.0; let l = 1.0 + q[0] * (r - 1.0); [l * w.sin(), 1.0 - q[1], r - l * w.cos()] });
    let solids = [Solid { skin: s, stuff: STEEL }, Solid { skin: made::block([0.0, 0.0, -10.0], [10.0, 1.0, 0.0]), stuff: STEEL }];
    let e = 210000.0 / 2.0 / (1.0 - 0.09);
    let b = (4.0 * f * r / PI / e).sqrt();
    println!("  half as wide as {b:.3} mm");
    let holds = [slides(0, &[2, 3]), slides(1, &[0, 2, 3]), Hold { on: on(1, &[4]), grip: Grip::Slides }];
    // the cut through the middle of the roller is the last side of q2
    let mut holds = holds.to_vec();
    holds.push(slides(0, &[5]));
    run(&solids, &[0.5, 0.5], &holds, &[Load::Push { on: on(0, &[4]), force: [0.0, 0.0, -f / 2.0] }], &[rubs(0, 1, &[1], 0.0)], &[], |r| { let (r, task) = r.map_err(|e| format!("{e:?}")).unwrap();
        see("force that arrives", -r.told[0].force[2], f / 2.0, 0.002);
        let near = r.closer(task, [0.0, 0.5, 0.0], 1.2, 0.1, &mut |_| true, |c, _| {
            let l = c.meets.iter().filter(|m| m.bond.a.1.place[0] < 0.35 * b).map(|m| (m.press * m.bond.a.1.area, m.bond.a.1.area * (1.0 - (m.bond.a.1.place[0] / b).powi(2)).sqrt())).fold((0.0, 0.0), |s, v| (s.0 + v.0, s.1 + v.1));
            (l.0 / l.1, c.meets.iter().filter(|m| m.shut()).map(|m| m.bond.a.1.area).sum::<f64>())
        }).unwrap();
        see("roller, highest pressure", near.0, 2.0 * f / PI / b, 0.03);
        see("roller, half width", near.1, b, 0.07);
    });
}
fn ring(a: f64, b: f64, h: f64) -> Skin { made::warp([1, 120, 1], |q| { let (l, w) = (a + q[0] * (b - a), q[1] * PI / 2.0); [l * w.cos(), l * w.sin(), q[2] * h] }) }
/// A ring that is pressed onto a hollow shaft with 0.03 mm too little room (Lamé).
#[test]
fn pressed_ring() {
    let (a, b, c, d) = (10.0f64, 20.0f64, 32.0f64, 0.015f64);
    let solids = [Solid { skin: ring(a, b + d, 6.0), stuff: STEEL }, Solid { skin: ring(b, c, 6.0), stuff: Stuff { e: 70000.0, nu: 0.33, ..STEEL } }];
    let round = |r, hollow| Round { o: [0.0; 3], axis: [0.0, 0.0, 1.0], r, hollow };
    let t = Touch { how: Between::Rubs { grips: 0.0, tight: true }, rounds: Some((round(b + d, false), round(b, true))), reach: 0.1, ..Touch::glued(0, 1, vec![1]) };
    let holds = [slides(0, &[2, 3, 4]), slides(1, &[2, 3, 4])];
    let (kc, ks) = (((c * c + b * b) / (c * c - b * b) + 0.33) / 70000.0, ((b * b + a * a) / (b * b - a * a) - 0.3) / 210000.0);
    let p = d / b / (kc + ks);
    run(&solids, &[2.0, 2.0], &holds, &[], &[t], &[], |r| { let (r, _) = r.map_err(|e| format!("{e:?}")).unwrap();
        see("pressed ring, pressure", r.told[0].presses / r.told[0].area, p, 0.01);
        let q = [b * 0.6, b * 0.8, 3.0];
        let s = r.at(1, q, [-0.6, -0.8, 0.0]).1;
        see("pressed ring, pull in the outer one", s[0] * 0.64 + s[1] * 0.36 - 0.96 * s[3], p * (c * c + b * b) / (c * c - b * b), 0.03);
    });
}
/// A block on a table is pushed: friction holds it, or it slides away.
#[test]
fn friction() {
    let solids = [Solid { skin: made::block([0.0, 0.0, 0.0], [20.0, 20.0, 5.0]), stuff: STEEL }, Solid { skin: made::block([-10.0, -10.0, -10.0], [40.0, 30.0, 0.0]), stuff: STEEL }];
    let holds = [Hold { on: on(1, &[4]), grip: Grip::All }];
    for push in [0.5, 0.95, 1.1] {
        let loads = [Load::Push { on: on(0, &[5]), force: [0.0, 0.0, -10000.0] }, Load::Push { on: on(0, &[0]), force: [2000.0 * push, 0.0, 0.0] }];
        run(&solids, &[4.0, 6.0], &holds, &loads, &[rubs(0, 1, &[4], 0.2)], &[], |r| match r {
            Ok((r, _)) => { println!("  {:?}", r.told[0]); assert!(push < 1.0); see("friction", r.told[0].force[0], 2000.0 * push, 0.005); }
            Err(e) => { println!("  {e:?}"); let No::Loose { body: 0, slides, .. } = e else { panic!("{e:?}") }; assert!(push > 1.0 && slides[0] > 0.9); }
        });
    }
}
/// A plate lies on two others and is lifted at one end: it opens there.
#[test]
fn it_lifts() {
    let solids = [Solid { skin: made::block([0.0, 0.0, 0.0], [60.0, 10.0, 4.0]), stuff: STEEL }, Solid { skin: made::block([0.0, 0.0, -10.0], [60.0, 10.0, 0.0]), stuff: STEEL }];
    let loads = [Load::Push { on: on(0, &[5]), force: [0.0, 0.0, -6000.0] }, Load::Push { on: on(0, &[1]), force: [0.0, 0.0, 500.0] }];
    // in the middle 6000 N at 30, at the end 500 N at 60: as a stiff body it would press from 60 mm * ... on the whole
    run(&solids, &[3.0, 4.0], &[Hold { on: on(1, &[4]), grip: Grip::All }], &loads, &[rubs(0, 1, &[4], 0.1)], &[], |r| { let (r, _) = r.map_err(|e| format!("{e:?}")).unwrap(); println!("  {:?}", r.told[0]); see("what presses", r.told[0].presses, 5500.0, 0.005); assert!(r.told[0].area < 600.0); });
}
/// A screw with head and nut through two plates. How much of a pull the screw takes: the stiffness of the plates by Wileman (1991).
#[test]
fn tightened_screw() {
    let (d, grip, wide) = (10.0f64, 40.0f64, 30.0f64);
    // quarter: plates with a hole of 11, screw as a turned body of 10 with a head and a nut of 15 (the washer face)
    let plate = |z0: f64, z1: f64| made::warp([1, 48, 1], |q| { let w = q[1] * PI / 2.0; let far = (wide / w.cos().max(1e-9)).min(wide / w.sin().max(1e-9)); let l = 5.0 + q[0] * (far - 5.0); [(l * w.cos()).min(wide), (l * w.sin()).min(wide), z0 + q[2] * (z1 - z0)] });
    let line = |t: f64| -> [f64; 2] { let k = [[7.5, -6.4], [7.5, 0.0], [5.0, 0.0], [5.0, grip], [7.5, grip], [7.5, grip + 8.0]]; let i = ((t * 5.0) as usize).min(4); let f = t * 5.0 - i as f64; [k[i][0] + f * (k[i + 1][0] - k[i][0]), k[i][1] + f * (k[i + 1][1] - k[i][1])] };
    let mut screw = made::warp([1, 48, 5], |q| { let (p, w) = (line(q[2]), q[1] * PI / 2.0); let l = 0.02 + q[0] * (p[0] - 0.02); [l * w.cos(), l * w.sin(), p[1]] });
    // the rings under head and nut as faces of their own
    for t in 0..screw.tri.len() { if screw.face[t] == 1 { let z: Vec<f64> = screw.corners(t).iter().map(|p| p[2]).collect(); if z.iter().all(|z| z.abs() < 1e-9) { screw.face[t] = 6; } else if z.iter().all(|z| (z - grip).abs() < 1e-9) { screw.face[t] = 7; } } }
    let solids = [Solid { skin: plate(0.0, 20.0), stuff: STEEL }, Solid { skin: plate(20.0, 40.0), stuff: STEEL }, Solid { skin: screw, stuff: STEEL }];
    let f = 20000.0;
    let holds = [slides(0, &[2, 3]), slides(1, &[2, 3]), slides(2, &[2, 3])];
    let screws = [Screw { body: 2, o: [0.0; 3], z: [0.0, 0.0, 1.0], from: 8.0, to: 32.0, force: f / 4.0 }];
    let touches = [rubs(0, 1, &[5], 0.2), rubs(2, 0, &[6], 0.2), rubs(2, 1, &[7], 0.2)];
    let pull = 4000.0;
    // the plates are pulled apart right under head and nut, as in the book
    let loads = [Load::Push { on: on(2, &[6]), force: [0.0, 0.0, -pull / 4.0] }, Load::Push { on: on(2, &[7]), force: [0.0, 0.0, pull / 4.0] }];
    let mut h = holds.to_vec();
    h.push(Hold { on: on(0, &[1]), grip: Grip::All });
    run(&solids, &[2.5, 2.5, 2.0], &h, &loads, &touches, &screws, |r| { let (r, _) = r.map_err(|e| format!("{e:?}")).unwrap();
        println!("  tight {:?}, under the load {:?}, {:?}", r.tight, r.pulls, r.told);
        see("tightened to", r.tight[0] * 4.0, f, 0.003);
        let km = 210000.0 * d * 0.78715 * (0.62873 * d / grip).exp();
        // head and nut each give way like 0.4 d more of the shank (VDI 2230)
        let kb = 210000.0 * PI * 25.0 / (grip + 0.8 * d);
        see("how far the screw is turned down", r.screws[0].1, f / kb + f / km, 0.03);
        // the book takes the pull to arrive in one point; here it bends the head a little, which costs 2 % of the pull
        see("share of the pull in the screw", (r.pulls[0] - r.tight[0]) * 4.0 / pull, kb / (kb + km), 0.15);
    });
}
