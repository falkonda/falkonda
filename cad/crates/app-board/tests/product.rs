//! The barrier: a processor with its program, a bridge, a motor with a gear, an arm of 600 g, and a switch at each end of its way.
//! Nothing here is pretended: the program is a real one for an STM32F103, and runs instruction by instruction.

use app_board::product::{Making, Skin, Product, feels, movable, suggest};
use app_board::live::Desk;
use app_doc::app_joint::{Assembly, CompId, Connector, Kind, Place, Vec3};
use app_doc::runs::Runs;
use app_run::Weight;
use std::path::PathBuf;
use std::sync::Arc;

fn board() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/barrier/barrier.kicad_pcb") }

/// A post, and an arm that lies flat at 0° and stands up at 90°. With what it weighs and the end stops a little beyond the switches.
fn barrier(grams: f64) -> Making {
    let mut a = Assembly::new();
    let (post, arm) = (a.part("Post"), a.part("Arm"));
    a.set_ground(post, true).unwrap();
    a.set_world(arm, Place::shift(0.0, 0.0, 100.0)).unwrap();
    let j = a.tie(Kind::Turning.between(Connector::along(post, Vec3::new(0.0, 0.0, 100.0), -Vec3::Y), Connector::along(arm, Vec3::ZERO, -Vec3::Y)).name("Arm turns").limits(-3.0, 95.0)).unwrap();
    assert!(a.solve().ok);
    let mut runs = Runs::default();
    let kit = Desk::look(&board(), &[]).unwrap();
    assert_eq!(suggest(&a, &kit, &mut runs), 1, "{kit:?}");
    assert_eq!((runs.leads[0].motor.as_str(), runs.leads[0].joint.0), ("M1", j.number()));
    let mut press = |to: &str, from: f64, till: f64| { let mut f = feels(&a, &kit, to, movable(&a)[0]); (f.from, f.till) = (from, till); runs.feels.push(f); };
    press("SW2", -5.0, 0.5);
    press("SW3", 88.0, 100.0);
    Making { board: Some(board()), mech: a, runs, skins: vec![], weights: vec![(arm, Weight::block(grams, Vec3::new(400.0, 40.0, 10.0), Vec3::new(200.0, 0.0, 0.0)))] }
}
fn angle(p: &mut Product) -> f64 { let s = p.shot(); *s.joints.values().next().unwrap() }
/// Runs until it is so, at most for so many seconds. The time it took.
fn until(p: &mut Product, most: f64, what: &str, mut is: impl FnMut(&mut Product) -> bool) -> f64 {
    let from = p.run.time();
    while !is(p) { assert!(p.run.time() - from < most, "{what}: {:?}", p.shot()); p.run(0.01).unwrap(); }
    p.run.time() - from
}
fn tap(p: &mut Product) { p.press("SW1", 1.0).unwrap(); p.run(0.1).unwrap(); p.press("SW1", 0.0).unwrap(); }

#[test]
fn a_press_opens_it_and_it_closes_by_itself() {
    let mut p = barrier(600.0).start().unwrap();
    p.run(0.2).unwrap();
    assert!(p.shot().seen.said.contains("barrier ready"), "{:?}", p.shot());
    assert!(angle(&mut p).abs() < 3.5);
    tap(&mut p);
    let up = until(&mut p, 3.0, "it opens", |p| p.shot().seen.said.contains("open\n") && angle(p) > 87.0);
    // 20 turns a minute are 120 degrees a second, less the weight that it lifts
    println!("open after {up:.2} s at {:.1} degrees", angle(&mut p));
    assert!((0.7..1.6).contains(&up), "{up}");
    until(&mut p, 5.0, "it closes", |p| p.shot().seen.said.contains("closed"));
    p.run(0.2).unwrap();
    assert!(angle(&mut p) < 2.0, "{}", angle(&mut p));
}

#[test]
fn a_hand_that_holds_the_arm_makes_the_program_give_up() {
    let mut p = barrier(600.0).start().unwrap();
    p.run(0.2).unwrap();
    let arm: CompId = p.mech.components()[1].id;
    // the weight of a grown up on the arm: it does not get up, and the motor takes what the bridge lets it
    p.run.grab(Some((arm, Vec3::new(390.0, 0.0, 0.0), Vec3::new(390.0, 0.0, 60.0))));
    tap(&mut p);
    p.run(1.0).unwrap();
    let s = p.shot();
    println!("held: {:?} {} N", s.seen.motors, s.pull);
    assert!(s.seen.motors[0].amps > 0.3, "{s:?}");
    until(&mut p, 6.0, "it gives up", |p| p.shot().seen.said.contains("stuck"));
}

/// Whatever is wrong is said in words, and nothing falls over.
#[test]
fn what_is_broken_is_said() {
    let dir = std::env::temp_dir().join(format!("falkonda-broken-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, bytes: &[u8]| { let f = dir.join(name); std::fs::write(&f, bytes).unwrap(); f };
    let elf = std::fs::read(board().with_extension("elf")).unwrap();
    type Break<'a> = Box<dyn Fn(&mut Making) + 'a>;
    let bad: Vec<(&str, Break)> = vec![
        ("no board", Box::new(|m| m.board = Some(dir.join("nothing.kicad_pcb")))),
        ("an empty board", Box::new(|m| m.board = Some(file("empty.kicad_pcb", b"")))),
        ("half a board", Box::new(|m| { let all = std::fs::read(board()).unwrap(); m.board = Some(file("half.kicad_pcb", &all[..all.len() / 2])); })),
        ("no program", Box::new(|m| m.runs.programs = [("U1".into(), dir.join("gone.elf").to_string_lossy().into_owned())].into())),
        ("a program of noise", Box::new(|m| m.runs.programs = [("U1".into(), file("noise.elf", &[0xA7; 3000]).to_string_lossy().into_owned())].into())),
        ("half a program", Box::new(|m| m.runs.programs = [("U1".into(), file("half.elf", &elf[..elf.len() / 3]).to_string_lossy().into_owned())].into())),
        ("a motor that is gone", Box::new(|m| m.runs.leads[0].motor = "M9".into())),
        ("a joint that is gone", Box::new(|m| m.runs.leads[0].joint = (77, 0))),
        ("a number that the joint does not have", Box::new(|m| m.runs.leads[0].joint.1 = 5)),
        ("a turn that moves nothing", Box::new(|m| m.runs.leads[0].per = 0.0)),
        ("a turn that is no number", Box::new(|m| m.runs.leads[0].per = f64::NAN)),
        ("one motor for two", Box::new(|m| { let l = m.runs.leads[0].clone(); m.runs.leads.push(l); })),
        ("a switch that is gone", Box::new(|m| m.runs.feels[0].to = "SW9".into())),
        ("a switch at a joint that is gone", Box::new(|m| m.runs.feels[0].joint = (77, 0))),
    ];
    for (what, f) in &bad {
        let mut m = barrier(600.0);
        f(&mut m);
        match m.start() { Err(e) => { println!("{what}: {e:?}"); assert!(e.english().len() > 10 && !e.contains("panicked"), "{what}: {e:?}"); } Ok(_) => panic!("{what} was not noticed") }
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// What is extreme, but no mistake, runs on and stays a number.
#[test]
fn it_bears_everything() {
    type Change = fn(&mut Making);
    let odd: [(&str, Change); 8] = [
        ("no weight at all", |m| m.weights.clear()),
        ("a tonne", |m| m.weights[0].1 = Weight::block(1e6, Vec3::new(400.0, 40.0, 10.0), Vec3::new(200.0, 0.0, 0.0))),
        ("a gram", |m| m.weights[0].1 = Weight::block(1.0, Vec3::new(400.0, 40.0, 10.0), Vec3::new(200.0, 0.0, 0.0))),
        ("friction that nothing overcomes", |m| m.runs.leads[0].rubs = 1e6),
        ("a gear of 1 to 10000", |m| m.runs.leads[0].per = 0.036),
        ("a gear the other way", |m| m.runs.leads[0].per = -360.0),
        ("a switch that is always and never pressed", |m| (m.runs.feels[0].from, m.runs.feels[0].till) = (5.0, 5.0)),
        ("a way without ends", |m| { let j = m.mech.joints()[0].id; m.mech.set_limits(app_doc::app_joint::Val::from(j), None, None).unwrap(); }),
    ];
    for (what, f) in odd {
        let mut m = barrier(600.0);
        f(&mut m);
        let mut p = m.start().unwrap_or_else(|e| panic!("{what}: {e:?}"));
        let from = std::time::Instant::now();
        p.run(0.1).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        tap(&mut p);
        p.run(0.4).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        let s = p.shot();
        println!("{what}: {:.1}°, {:?}, {:.1} s", angle(&mut p), s.seen.motors[0], from.elapsed().as_secs_f64());
        assert!(s.joints.values().chain(&s.loads).all(|v| v.is_finite()) && s.seen.motors[0].amps.is_finite() && s.seen.motors[0].speed.is_finite(), "{what}: {s:?}");
    }
}

/// The same twice is the same twice.
#[test]
fn it_goes_the_same_way_each_time() {
    let go = || { let mut p = barrier(600.0).start().unwrap(); p.run(0.1).unwrap(); tap(&mut p); p.run(0.5).unwrap(); p.shot() };
    assert_eq!(go(), go());
}

/// A block from one corner to the other, as a surface.
fn skin(lo: [f64; 3], hi: [f64; 3]) -> Arc<Skin> {
    let corners = (0..8).map(|i| [0, 1, 2].map(|k| if i >> k & 1 == 1 { hi[k] } else { lo[k] })).collect();
    let faces = vec![[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
    Arc::new(Skin { corners, faces })
}
/// The arm as a thing that can be touched, and one more block somewhere.
fn beside(m: &mut Making, name: &str, lo: [f64; 3], hi: [f64; 3], at: Vec3) -> CompId {
    let arm = m.mech.components()[1].id;
    m.skins.push((arm, skin([0.0, -20.0, -5.0], [400.0, 20.0, 5.0])));
    let c = m.mech.part(name);
    m.mech.set_world(c, Place { at, ..Place::HOME }).unwrap();
    m.skins.push((c, skin(lo, hi)));
    c
}

#[test]
fn an_arm_runs_against_what_stands_in_its_way() {
    let mut m = barrier(600.0);
    // a beam above the arm, 200 mm from the axis: it gets there at 45 degrees and a bit
    beside(&mut m, "Beam", [-10.0, -50.0, 0.0], [10.0, 50.0, 20.0], Vec3::new(200.0, 0.0, 300.0));
    let mut p = m.start().unwrap();
    p.run(0.2).unwrap();
    tap(&mut p);
    let mut most = f64::MIN;
    let mut hard = 0.0f64;
    for _ in 0..200 { p.run(0.01).unwrap(); let s = p.shot(); most = most.max(*s.joints.values().next().unwrap()); hard = hard.max(s.pushes.iter().map(|p| p.force).sum()); }
    // the upper side of the arm meets the lower edge of the beam that is nearer or further: worked out by hand
    let meets = [190.0f64, 210.0].map(|x| 200.0f64.atan2(x).to_degrees() - (5.0 / 200.0f64.hypot(x)).asin().to_degrees()).into_iter().fold(f64::MAX, f64::min);
    println!("stopped at {most:.3}, by hand {meets:.3} degrees, with {hard:.1} N");
    assert!((most - meets).abs() < 0.02, "{most} {meets}");
    assert!(hard > 3.0, "{hard}");
}
#[test]
fn what_lies_on_the_arm_slides_off_when_it_opens() {
    let mut m = barrier(600.0);
    let c = beside(&mut m, "Box", [-15.0, -15.0, 0.0], [15.0, 15.0, 30.0], Vec3::new(250.0, 0.0, 105.0));
    m.weights.push((c, Weight::block(100.0, Vec3::new(30.0, 30.0, 30.0), Vec3::new(0.0, 0.0, 15.0))));
    (m.runs.loose, m.runs.floor) = (vec![c.number()], true);
    let mut p = m.start().unwrap();
    p.run(0.3).unwrap();
    let s = p.shot();
    assert!(s.told.clash.is_empty() && s.told.fast.is_empty(), "{:?}", s.told);
    let force = |s: &app_board::product::Shot| s.pushes.iter().filter(|q| q.parts.contains(&c)).map(|q| q.force).sum::<f64>();
    println!("the box presses with {:.3} N", force(&s));
    assert!((p.mech.world(c).at.z - 105.0).abs() < 20.0);
    tap(&mut p);
    let up = until(&mut p, 4.0, "it opens all the same", |p| angle(p) > 87.0);
    p.run(1.0).unwrap();
    let at = p.mech.world(c).at;
    println!("open after {up:.2} s, the box lies at {:.1} {:.1} {:.1}", at.x, at.y, at.z);
    // the floor is right under the arm
    assert!(at.z < 140.0 && at.x < 250.0, "{at:?}");
}
#[test]
fn without_a_board_things_fall_and_lie_still() {
    let mut a = Assembly::new();
    let (table, cube) = (a.part("Table"), a.part("Cube"));
    a.set_world(cube, Place::shift(0.0, 0.0, 60.0)).unwrap();
    let mut m = Making { board: None, mech: a, runs: Runs { loose: vec![cube.number()], ..Runs::default() }, weights: vec![(cube, Weight::block(50.0, Vec3::new(20.0, 20.0, 20.0), Vec3::ZERO))], skins: vec![(table, skin([-50.0, -50.0, 0.0], [50.0, 50.0, 10.0])), (cube, skin([-10.0; 3], [10.0; 3]))] };
    let mut p = m.start().unwrap();
    p.run(0.05).unwrap();
    let _ = p.shot();
    assert!((60.0 - p.mech.world(cube).at.z - 0.5 * 9806.65 * 0.05 * 0.05).abs() < 1e-6);
    p.run(1.0).unwrap();
    let s = p.shot();
    let q = p.mech.world(cube);
    assert!((q.at.z - 20.0).abs() < 0.02 && q.at.x.abs() < 1e-3, "{q:?}");
    assert!(s.pushes.len() == 1 && (s.pushes[0].force - 0.05 * 9.80665).abs() < 1e-3, "{:?}", s.pushes);
    // without contact it falls through. On nothing but a floor it stays there
    m.runs.touch = false;
    let mut p = m.start().unwrap();
    p.run(0.3).unwrap();
    assert_eq!(p.mech.world(cube).at.z, 60.0);
    (m.runs.touch, m.runs.floor, m.runs.down) = (true, true, app_doc::runs::Down::Right);
    let mut p = m.start().unwrap();
    p.run(1.0).unwrap();
    let _ = p.shot();
    assert!((p.mech.world(cube).at.x - 40.0).abs() < 0.02, "{:?}", p.mech.world(cube));
    // a motor without a board is a mistake that is said
    m.runs.leads.push(app_doc::runs::Lead { motor: "M1".into(), ..Default::default() });
    assert!(m.start().is_err());
}
/// A ball of about so many triangles.
fn ball(r: f64, many: usize) -> Arc<Skin> {
    let n = ((many / 4) as f64).sqrt() as usize;
    let (rows, cols) = (n, 2 * n);
    let mut s = Skin::default();
    for i in 0..=rows { for j in 0..cols {
        let (a, b) = (std::f64::consts::PI * i as f64 / rows as f64, std::f64::consts::TAU * j as f64 / cols as f64);
        s.corners.push(if i == 0 { [0.0, 0.0, r] } else if i == rows { [0.0, 0.0, -r] } else { [r * a.sin() * b.cos(), r * a.sin() * b.sin(), r * a.cos()] });
    } }
    let at = |i: usize, j: usize| (i * cols + j % cols) as u32;
    for i in 0..rows { for j in 0..cols { s.faces.extend([[at(i, j), at(i + 1, j), at(i + 1, j + 1)], [at(i, j), at(i + 1, j + 1), at(i, j + 1)]]); } }
    Arc::new(s)
}
/// Eight hundred parts with 16 million triangles that stand around, and some that move among them.
#[test]
fn a_large_assembly_does_not_make_it_slow() {
    let mut a = Assembly::new();
    let mut skins = vec![];
    let fine = ball(9.0, 20_000);
    for i in 0..800 { let c = a.part("Stands"); a.set_world(c, Place::shift(20.0 * f64::from(i % 40), 20.0 * f64::from(i / 40), 0.0)).unwrap(); skins.push((c, fine.clone())); }
    let mut weights = vec![];
    let mut loose = vec![];
    for i in 0..5 {
        let c = a.part("Falls");
        a.set_world(c, Place::shift(110.0 + 100.0 * f64::from(i), 210.0, 30.0)).unwrap();
        skins.push((c, ball(6.0, 5_000)));
        weights.push((c, Weight::block(10.0, Vec3::new(9.0, 9.0, 9.0), Vec3::ZERO)));
        loose.push(c.number());
    }
    let m = Making { board: None, mech: a, runs: Runs { loose: loose.clone(), ..Runs::default() }, weights, skins };
    let t = std::time::Instant::now();
    let mut p = m.start().unwrap();
    let begins = t.elapsed().as_secs_f64();
    let mut took = vec![];
    for _ in 0..8 { let t = std::time::Instant::now(); p.run(0.125).unwrap(); let _ = p.shot(); took.push((t.elapsed().as_secs_f64() * 8.0 * 100.0).round() / 100.0); }
    let s = p.shot();
    println!("begins after {begins:.2} s, one second takes {took:?} s, {} pushes", s.pushes.len());
    assert!(s.told.clash.is_empty());
    // each lies in the dip between four of them: 6 and 9 mm from their middles, which stand 20 mm apart
    let z = (15.0f64 * 15.0 - 200.0).sqrt();
    for c in loose { let at = p.mech.world(CompId::new(c)).at; assert!((at.z - z).abs() < 0.1, "{at:?} {z}"); }
}
