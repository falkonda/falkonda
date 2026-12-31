//! The barrier: a processor with its program, a bridge, a motor with a gear, an arm of 600 g, and a switch at each end of its way.
//! Nothing here is pretended: the program is a real one for an STM32F103, and runs instruction by instruction.

use app_board::product::{Making, Product, feels, movable, suggest};
use app_board::live::Desk;
use app_doc::app_joint::{Assembly, CompId, Connector, Kind, Place, Vec3};
use app_doc::runs::Runs;
use app_run::Weight;
use std::path::PathBuf;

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
    Making { board: board(), mech: a, runs, weights: vec![(arm, Weight::block(grams, Vec3::new(400.0, 40.0, 10.0), Vec3::new(200.0, 0.0, 0.0)))] }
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
        ("no board", Box::new(|m| m.board = dir.join("nothing.kicad_pcb"))),
        ("an empty board", Box::new(|m| m.board = file("empty.kicad_pcb", b""))),
        ("half a board", Box::new(|m| { let all = std::fs::read(board()).unwrap(); m.board = file("half.kicad_pcb", &all[..all.len() / 2]); })),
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
        match m.start() { Err(e) => { println!("{what}: {e}"); assert!(e.len() > 10 && !e.contains("panicked"), "{what}: {e}"); } Ok(_) => panic!("{what} was not noticed") }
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
        let mut p = m.start().unwrap_or_else(|e| panic!("{what}: {e}"));
        let from = std::time::Instant::now();
        p.run(0.1).unwrap_or_else(|e| panic!("{what}: {e}"));
        tap(&mut p);
        p.run(0.4).unwrap_or_else(|e| panic!("{what}: {e}"));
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
